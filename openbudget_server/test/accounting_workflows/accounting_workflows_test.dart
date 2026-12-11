import 'dart:convert';

import 'package:archive/archive.dart';
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_endpoint.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/budget/budget_endpoint.dart';
import 'package:openbudget_server/src/entities/entity_realtime_notifier.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/tax/export/tax_export_zip.dart';
import 'package:openbudget_server/src/tax/tax_endpoint.dart';
import 'package:openbudget_server/src/tax/tax_summary_service.dart';
import 'package:openbudget_server/src/transaction_rules/transaction_rule_endpoint.dart';
import 'package:openbudget_server/src/transactions/transaction_endpoint.dart';
import 'package:serverpod/serverpod.dart';
import 'package:test/test.dart';

import '../support/budget_test_book.dart';
import '../support/ledger_test_book.dart';
import '../support/pg_test_server.dart';

final DateTime _day = civilDate(2026, 6, 12);
final DateTime _nextDay = civilDate(2026, 6, 13);
const _startYear = 2026;
const _planMonth = 202606;
const _officeTaxCode = 'gb.se.phone_office';

void main() {
  PgTestServer? server;
  late BudgetTestBook book;
  late Session session;
  late UuidValue entityId;
  late Account checking;
  final transactions = TransactionEndpoint();
  final rules = TransactionRuleEndpoint();
  final agent = AgentEndpoint();
  final budget = BudgetEndpoint();
  final tax = TaxEndpoint();

  setUpAll(() async {
    server = await PgTestServer.start();
  });
  tearDownAll(() async {
    await server?.stop();
  });

  setUp(() async {
    // The financial writes and reads run normally. No event consumer is needed.
    EntityRealtimeNotifier.debugPublisher = LedgerTestBook.ignoreEvent;
    addTearDown(EntityRealtimeNotifier.resetForTests);

    final testSession = server!.anonymousSession();
    addTearDown(testSession.close);
    book = await BudgetTestBook.create(
      testSession,
      kind: EntityKind.soleTrader,
    );
    session = book.session;
    entityId = book.entity.id!;
    checking = await book.addAccount();
    addTearDown(book.expectBalancesConsistent);
  });

  TransactionInput entry(
    int amountMinor,
    String description, {
    UuidValue? payeeId,
    List<TransactionLineInput> lines = const [],
  }) => TransactionInput(
    accountId: checking.id!,
    date: _day,
    amountMinor: amountMinor,
    description: description,
    payeeId: payeeId,
    lines: lines,
  );

  Future<TransactionView> reload(TransactionView view) =>
      transactions.get(session, view.transaction.id!);

  Future<List<TransactionView>> register({
    bool uncategorizedOnly = false,
  }) async => (await transactions.list(
    session,
    TransactionQuery(
      entityId: entityId,
      accountId: checking.id,
      uncategorizedOnly: uncategorizedOnly,
    ),
  )).items;

  Future<List<TransactionView>> transfer(
    Account destination,
    int amountMinor, {
    String? memo,
  }) => transactions.createTransfer(
    session,
    TransferInput(
      fromAccountId: checking.id!,
      toAccountId: destination.id!,
      date: _day,
      fromAmountMinor: amountMinor,
      status: TransactionStatus.cleared,
      memo: memo,
    ),
  );

  Future<Map<String, Object?>> tool(
    String name,
    Map<String, Object?> args,
  ) async {
    final result = await const AgentToolRegistry().call(
      AgentToolContext(
        session: session,
        userId: book.userId,
        canPropose: true,
        entityId: entityId,
      ),
      name,
      args,
    );

    final response = jsonDecode(result) as Map<String, Object?>;
    expect(
      response,
      isNot(contains('error')),
      reason: '$name returned $result',
    );
    return response;
  }

  Future<(Envelope, Envelope)> fundPlan() async {
    final office = await book.addEnvelope(name: 'Office');
    final reserve = await book.addEnvelope(name: 'Reserve');
    await transactions.create(session, entry(13000, 'Synthetic plan funding'));
    await budget.setAllocations(session, entityId, _planMonth, [
      AllocationInput(envelopeId: office.id!, allocatedMinor: 10000),
      AllocationInput(envelopeId: reserve.id!, allocatedMinor: 1000),
    ]);
    return (office, reserve);
  }

  Future<UuidValue> proposeMove(Envelope from, Envelope to) async {
    final result = await tool('propose_move_money', {
      'entityId': entityId.toString(),
      'fromEnvelopeId': from.id.toString(),
      'toEnvelopeId': to.id.toString(),
      'amountMinor': 2500,
      'month': _planMonth,
      'reason': 'Set aside more of the existing office funding.',
    });
    expect(result['status'], 'pending');
    return UuidValue.fromString(result['proposalId']! as String);
  }

  Future<Map<UuidValue, int>> planAllocations() async {
    final view = await budget.getMonth(session, entityId, _planMonth);
    expect(view.summary.allocatedMinor, 11000);
    expect(view.summary.readyToAssignMinor, 2000);
    return {
      for (final row in view.envelopes) row.envelope.id!: row.allocatedMinor,
    };
  }

  Future<TaxSummaryView> summary() =>
      tax.getSummary(session, entityId, startYear: _startYear);

  test(
    'statement ties out after a missing line and a duplicate are resolved',
    () async {
      final savings = await book.addAccount(name: 'Savings');
      final opening = await transactions.create(
        session,
        entry(
          100000,
          'Opening deposit',
        ).copyWith(status: TransactionStatus.cleared),
      );
      final [outgoing, incoming] = await transfer(savings, 20000);
      final pending = await transactions.create(
        session,
        entry(-1800, 'Pending card purchase'),
      );
      final known = ImportRow(
        date: _day,
        amountMinor: -12500,
        description: 'Workshop supplies',
        externalId: 'statement-01',
      );
      final first = await transactions.importRows(session, checking.id!, [
        known,
      ]);
      expect(first.insertedCount, 1);
      expect(first.skippedDuplicateCount, 0);
      expect(first.errors, isEmpty);
      final imported = (await register()).singleWhere(
        (row) => row.transaction.externalId == known.externalId,
      );
      expect(imported.transaction.status, TransactionStatus.uncleared);
      expect(
        await transactions.setStatus(session, [
          imported.transaction.id!,
        ], TransactionStatus.cleared),
        1,
      );

      Future<ReconcileResult> reconcile() =>
          transactions.reconcile(session, checking.id!, _nextDay, 65000, false);

      expect(await book.cachedBalanceMinor(checking), 65700);
      final shortStatement = await reconcile();
      expect(shortStatement.clearedBalanceMinor, 67500);
      expect(shortStatement.differenceMinor, -2500);
      expect(shortStatement.reconciledCount, 0);
      expect(shortStatement.adjustmentTransactionId, isNull);
      expect(
        (await reload(opening)).transaction.status,
        TransactionStatus.cleared,
      );
      expect((await book.reload(checking)).reconciledThroughDate, isNull);

      final missing = ImportRow(
        date: _nextDay,
        amountMinor: -2500,
        description: 'Missing service fee',
        externalId: 'statement-02',
      );
      final duplicate = known.copyWith(externalId: 'overlap-01');
      final retry = await transactions.importRows(session, checking.id!, [
        known,
        missing,
        duplicate,
      ]);
      expect(retry.insertedCount, 2);
      expect(retry.skippedDuplicateCount, 1);
      expect(retry.errors, isEmpty);

      final registerRows = await register();
      final missingRow = registerRows.singleWhere(
        (row) => row.transaction.externalId == missing.externalId,
      );
      final duplicateRow = registerRows.singleWhere(
        (row) => row.transaction.externalId == duplicate.externalId,
      );
      expect(
        await transactions.setStatus(
          session,
          [missingRow.transaction.id!, duplicateRow.transaction.id!],
          TransactionStatus.cleared,
        ),
        2,
      );
      final overcount = await reconcile();
      expect(overcount.clearedBalanceMinor, 52500);
      expect(overcount.differenceMinor, 12500);
      expect(overcount.reconciledCount, 0);
      expect(overcount.adjustmentTransactionId, isNull);
      expect(await book.cachedBalanceMinor(checking), 50700);

      final candidates = await transactions.findDuplicates(
        session,
        checking.id!,
        _day,
        -12500,
      );
      expect(
        candidates.map((row) => row.transaction.id),
        unorderedEquals([imported.transaction.id, duplicateRow.transaction.id]),
      );
      await transactions.delete(session, duplicateRow.transaction.id!);

      final tiedOut = await reconcile();
      expect(tiedOut.clearedBalanceMinor, 65000);
      expect(tiedOut.differenceMinor, 0);
      expect(tiedOut.reconciledCount, 4);
      expect(tiedOut.adjustmentTransactionId, isNull);
      final closingRows = await register();
      expect(
        {
          for (final row in closingRows)
            row.transaction.id: row.transaction.status,
        },
        {
          for (final row in [opening, imported, missingRow, outgoing])
            row.transaction.id: TransactionStatus.reconciled,
          pending.transaction.id: TransactionStatus.uncleared,
        },
      );
      expect((await book.reload(checking)).reconciledThroughDate, _nextDay);
      expect(await book.cachedBalanceMinor(checking), 63200);

      final peer = await reload(incoming);
      expect(peer.transaction.amountMinor, 20000);
      expect(peer.transaction.status, TransactionStatus.cleared);
      expect(peer.transferPeer?.transactionId, outgoing.transaction.id);
      expect(peer.transferPeer?.amountMinor, -20000);
      expect((await book.reload(savings)).reconciledThroughDate, isNull);
      expect(await book.cachedBalanceMinor(savings), 20000);
      expect((await reconcile()).reconciledCount, 0);
    },
  );

  test(
    'explicit payee feedback changes the next import without rewriting history',
    () async {
      final payee = await book.addPayee(name: 'Fixture Stationery');
      final general = await book.addEnvelope(name: 'General expenses');
      final office = await book.addEnvelope(name: 'Office supplies');
      final rule = await rules.create(
        session,
        entityId,
        payee.id!,
        general.id!,
      );
      final historical = await transactions.create(
        session,
        entry(-500, 'Earlier receipt', payeeId: payee.id),
      );
      final input = entry(-1200, 'Reviewed receipt', payeeId: payee.id);
      final reviewed = await transactions.create(session, input);
      expect(historical.lines.single.envelopeId, general.id);
      expect(reviewed.lines.single.envelopeId, general.id);
      expect(await book.cachedBalanceMinor(checking), -1700);

      await transactions.update(
        session,
        reviewed.transaction.id!,
        input.copyWith(
          lines: [
            TransactionLineInput(amountMinor: -1200, envelopeId: office.id),
          ],
        ),
      );
      await rules.update(session, rule.id!, envelopeId: office.id);

      final savedRules = await rules.list(session, entityId);
      expect(savedRules.single.id, rule.id);
      expect(savedRules.single.envelopeId, office.id);
      expect(savedRules.single.enabled, isTrue);
      expect((await reload(reviewed)).lines.single.envelopeId, office.id);
      expect((await reload(historical)).lines.single.envelopeId, general.id);
      expect(await book.cachedBalanceMinor(checking), -1700);

      final repeat = await transactions.importRows(session, checking.id!, [
        ImportRow(
          date: _nextDay,
          amountMinor: -800,
          description: 'New receipt from same payee',
          payeeName: payee.name,
          externalId: 'repeat-receipt',
        ),
      ]);
      expect(repeat.insertedCount, 1);
      expect(repeat.errors, isEmpty);
      final rows = await register();
      expect(rows, hasLength(3));
      final next = rows.singleWhere(
        (row) => row.transaction.externalId == 'repeat-receipt',
      );
      expect(next.transaction.payeeId, payee.id);
      expect(next.lines.single.envelopeId, office.id);
      expect(next.lines.single.amountMinor, -800);
      expect(await book.cachedBalanceMinor(checking), -2500);
    },
  );

  test(
    'ambiguous outflow stays uncategorised while the user is asked',
    () async {
      final unclear = await transactions.create(
        session,
        entry(-4875, 'Marketplace payment'),
      );
      final before = await reload(unclear);
      expect(before.lines.single.envelopeId, isNull);
      expect(before.lines.single.taxCategoryCode, isNull);
      expect(
        await agent.listProposals(session, entityId, pendingOnly: false),
        isEmpty,
      );
      expect(await rules.list(session, entityId), isEmpty);

      final search = await tool('search_transactions', {
        'entityId': entityId.toString(),
        'query': 'Marketplace payment',
      });
      expect(search['count'], 1);
      final matches = search['transactions']! as List<Object?>;
      final matched = matches.single! as Map<String, Object?>;
      expect(matched['id'], unclear.transaction.id.toString());
      expect(matched['amountMinor'], -4875);
      expect(matched['currencyCode'], 'GBP');

      const question =
          'Was this Marketplace payment for business or personal use?';
      final result = await tool('ask_budget_question', {
        'question': question,
        'document': '<Button action="ask" value="business">Business</Button><Button action="ask" value="personal">Personal</Button>',
        'textFallback': 'Tell me whether the payment was business or personal.',
      });
      final view = result['view']! as Map<String, Object?>;
      expect(view['dataset'], 'budget_question');
      expect(view['question'], question);

      final queue = await register(uncategorizedOnly: true);
      expect(queue.single.transaction.id, unclear.transaction.id);
      expect(queue.single.transaction.toJson(), before.transaction.toJson());
      expect(queue.single.lines.single.toJson(), before.lines.single.toJson());
      expect(
        await agent.listProposals(session, entityId, pendingOnly: false),
        isEmpty,
      );
      expect(await rules.list(session, entityId), isEmpty);
      expect(await book.cachedBalanceMinor(checking), -4875);
    },
  );

  test('approval moves assigned money exactly once', () async {
    final (office, reserve) = await fundPlan();
    final original = {office.id!: 10000, reserve.id!: 1000};
    expect(await planAllocations(), original);

    final pendingId = await proposeMove(office, reserve);
    final pending = (await agent.listProposals(session, entityId)).single;
    expect(pending.id, pendingId);
    expect(pending.kind, AgentProposalKind.moveMoney);
    expect(pending.status, AgentProposalStatus.pending);
    expect(pending.resolvedAt, isNull);
    expect(await planAllocations(), original);

    final applied = await agent.applyProposal(session, pendingId);
    expect(applied.id, pendingId);
    expect(applied.status, AgentProposalStatus.applied);
    expect(applied.resolvedAt, isNotNull);
    expect(await agent.listProposals(session, entityId), isEmpty);
    final moved = {office.id!: 7500, reserve.id!: 3500};
    expect(await planAllocations(), moved);

    await expectLater(
      agent.applyProposal(session, pendingId),
      throwsA(isA<ValidationException>()),
    );
    final stored = (await agent.listProposals(
      session,
      entityId,
      pendingOnly: false,
    )).single;
    expect(stored.status, AgentProposalStatus.applied);
    expect(stored.resolvedAt, applied.resolvedAt);
    expect(await planAllocations(), moved);
    expect(await book.cachedBalanceMinor(checking), 13000);
    expect(await register(), hasLength(1));
  });

  test(
    'dismissal keeps the allocations and rejects a later approval',
    () async {
      final (office, reserve) = await fundPlan();
      final original = {office.id!: 10000, reserve.id!: 1000};
      final pendingId = await proposeMove(office, reserve);
      final pending = (await agent.listProposals(session, entityId)).single;
      expect(pending.id, pendingId);
      expect(pending.status, AgentProposalStatus.pending);
      expect(pending.resolvedAt, isNull);
      expect(await planAllocations(), original);

      final dismissed = await agent.dismissProposal(session, pendingId);
      expect(dismissed.id, pendingId);
      expect(dismissed.status, AgentProposalStatus.dismissed);
      expect(dismissed.resolvedAt, isNotNull);
      expect(await agent.listProposals(session, entityId), isEmpty);
      await expectLater(
        agent.applyProposal(session, pendingId),
        throwsA(isA<ValidationException>()),
      );

      final stored = (await agent.listProposals(
        session,
        entityId,
        pendingOnly: false,
      )).single;
      expect(stored.status, AgentProposalStatus.dismissed);
      expect(stored.resolvedAt, dismissed.resolvedAt);
      expect(await planAllocations(), original);
      expect(await book.cachedBalanceMinor(checking), 13000);
      expect(await register(), hasLength(1));
    },
  );

  test('tax preparation exports exact totals and identifies the artifact as a summary', () async {
    final savings = await book.addAccount(name: 'Tax reserve');
    await transactions.create(
      session,
      entry(
        240000,
        'Synthetic services invoice payment',
        lines: [
          TransactionLineInput(
            amountMinor: 240000,
            taxCategoryCode: 'gb.se.turnover',
          ),
        ],
      ),
    );
    final expense = await transactions.create(
      session,
      entry(-12500, 'Office equipment'),
    );
    await transfer(savings, 50000, memo: 'Internal reserve transfer');
    final before = await summary();
    expect(before.totalIncomeMinor, 240000);
    expect(before.totalExpenseMinor, 0);
    expect(before.uncategorizedCount, 1);

    await tax.setLineTax(
      session,
      expense.lines.single.id!,
      taxCategoryCode: _officeTaxCode,
      businessUsePercent: 80,
    );
    final savedExpense = await reload(expense);
    final toolSummary = await tool('get_tax_summary', {
      'entityId': entityId.toString(),
      'startYear': _startYear,
    });
    expect(toolSummary['currencyCode'], 'GBP');
    expect(toolSummary['totalIncomeMinor'], 240000);
    expect(toolSummary['totalExpenseMinor'], 10000);
    expect(toolSummary['uncategorizedCount'], 0);

    final computation = await TaxSummaryService.buildForExport(
      session,
      entityId: entityId,
      startYear: _startYear,
    );
    final archive = ZipDecoder().decodeBytes(TaxExportZip.build(computation));
    expect(
      archive.files.map((file) => file.name),
      unorderedEquals(['summary.csv', 'lines.csv', 'README.txt']),
    );
    String contents(String name) =>
        utf8.decode(archive.findFile(name)!.content);

    expect(contents('summary.csv'), contains('totals,income,,,2400.00,GBP,'));
    expect(contents('summary.csv'), contains('totals,expenses,,,100.00,GBP,'));
    final lines = contents('lines.csv').trimRight().split('\n');
    expect(lines, hasLength(3));
    expect(lines, contains(contains('Office equipment,-125.00,GBP,100.00')));
    expect(
      contents('README.txt'),
      contains('OpenBudget does not file anything.'),
    );

    final after = await summary();
    expect(after.totalIncomeMinor, 240000);
    expect(after.totalExpenseMinor, 10000);
    expect(after.expenseTotals.single.entryCount, 1);
    expect(after.uncategorizedCount, 0);
    expect(await book.cachedBalanceMinor(checking), 177500);
    expect(await book.cachedBalanceMinor(savings), 50000);
    expect(
      (await reload(expense)).transaction.toJson(),
      savedExpense.transaction.toJson(),
    );
    expect(
      (await reload(expense)).lines.single.toJson(),
      savedExpense.lines.single.toJson(),
    );
    expect(
      await agent.listProposals(session, entityId, pendingOnly: false),
      isEmpty,
    );
  });
}
