import 'dart:convert';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/accounts/account_service.dart';
import 'package:openbudget_server/src/agent/agent_proposal_service.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/budget/budget_service.dart';
import 'package:openbudget_server/src/categories/category_service.dart';
import 'package:openbudget_server/src/envelope_goals/envelope_goal_service.dart';
import 'package:openbudget_server/src/envelopes/envelope_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/payees/payee_service.dart';
import 'package:openbudget_server/src/recurring_transactions/recurring_transaction_service.dart';
import 'package:openbudget_server/src/tax/tax_service.dart';
import 'package:openbudget_server/src/transactions/transaction_service.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// One tool an outside AI app can call, with the facts MCP clients need to
/// decide when to ask the person first.
class AgentToolSpec {
  const AgentToolSpec({
    required this.name,
    required this.title,
    required this.description,
    required this.properties,
    required this.level,
    this.required = const [],
    this.destructive = false,
    this.idempotent = false,
  });

  final String name;

  /// A short human title, shown by Claude, ChatGPT and Gemini.
  final String title;
  final String description;
  final Map<String, Object?> properties;
  final List<String> required;

  /// The access the tool needs: read tools never change anything.
  final AgentAccessLevel level;

  /// Whether the change may be hard to undo, such as a delete.
  final bool destructive;

  /// Whether repeating the call with the same arguments changes nothing more.
  final bool idempotent;

  bool get readOnly => level == AgentAccessLevel.read;

  Map<String, Object?> get inputSchema => {
    'type': 'object',
    'properties': properties,
    'required': required,
    'additionalProperties': false,
  };
}

/// The tools that give an outside AI app full control of a person's
/// budgets: accounts, transactions, the envelope plan, goals, schedules, tax
/// coding and proposals.
///
/// Every tool runs through the same services the app calls, in a session
/// that already carries the connection owner's identity, so ownership,
/// validation, period locks and balance invariants are enforced exactly as
/// they are for the person tapping in the app.
class AgentControlTools {
  const AgentControlTools();

  static final _log = ObLogger('AgentControlTools');

  /// Every tool this class serves.
  static final List<AgentToolSpec> specs = _specs();

  static final Map<String, AgentToolSpec> _byName = {
    for (final spec in specs) spec.name: spec,
  };

  /// Whether [name] is one of these tools.
  static bool handles(String name) => _byName.containsKey(name);

  /// The spec for [name], or null.
  static AgentToolSpec? spec(String name) => _byName[name];

  /// Runs [name] and returns compact JSON. Failures come back as
  /// `{"error": "..."}` so the model can correct itself.
  Future<String> call(
    AgentToolContext context,
    String name,
    Map<String, Object?> args,
  ) async {
    try {
      final result = await _dispatch(context.session, name, args);
      return jsonEncode(_clean(result));
    } on ValidationException catch (error) {
      return _error(error.message);
    } on NotFoundException catch (error) {
      return _error(error.message);
    } on ForbiddenException catch (error) {
      return _error(error.message);
    } on FxRateUnavailableException catch (error) {
      return _error(error.message);
    } on TaxRulesUnavailableException catch (error) {
      return _error(error.message);
    } on FormatException catch (error) {
      return _error('The arguments were not valid: ${error.message}');
    } on Object catch (error, stackTrace) {
      _log.severe('Control tool $name failed', error, stackTrace);
      return _error('The tool failed unexpectedly.');
    }
  }

  Future<Object?> _dispatch(
    Session session,
    String name,
    Map<String, Object?> a,
  ) async {
    switch (name) {
      // Reads ------------------------------------------------------------
      case 'list_accounts':
        final entityId = _uuid(a, 'entityId');
        final accounts = await AccountService.list(session, entityId);
        final includeClosed = a['includeClosed'] == true;
        return {
          'accounts': [
            for (final account in accounts)
              if (includeClosed || account.closedAt == null) _account(account),
          ],
        };
      case 'get_account':
        final accountId = _uuid(a, 'accountId');
        final account = await AccountService.get(session, accountId);
        final balances = await AccountService.getBalances(session, accountId);
        return {'account': _account(account), 'balances': balances.toJson()};
      case 'list_categories':
        final entityId = _uuid(a, 'entityId');
        final categories = await CategoryService.list(
          session,
          entityId: entityId,
        );
        final envelopes = await EnvelopeService.list(
          session,
          entityId: entityId,
        );
        return {
          'categories': [
            for (final category in categories)
              {
                'id': category.id,
                'name': category.name,
                'isHidden': category.isHidden,
                'envelopes': [
                  for (final envelope in envelopes)
                    if (envelope.categoryId == category.id)
                      {
                        'id': envelope.id,
                        'name': envelope.name,
                        'isHidden': envelope.isHidden,
                        'note': ?envelope.note,
                        'taxCategoryCode': ?envelope.taxCategoryCode,
                      },
                ],
              },
          ],
        };
      case 'list_payees':
        final payees = await PayeeService.list(
          session,
          entityId: _uuid(a, 'entityId'),
        );
        return {
          'payees': [
            for (final payee in payees) {'id': payee.id, 'name': payee.name},
          ],
        };
      case 'get_transaction':
        return (await TransactionService.get(
          session,
          _uuid(a, 'transactionId'),
        )).toJson();
      case 'list_goals':
        final goals = await EnvelopeGoalService.list(
          session,
          entityId: _uuid(a, 'entityId'),
        );
        return {
          'goals': [for (final goal in goals) goal.toJson()],
        };
      case 'list_recurring':
        final schedules = await RecurringTransactionService.list(
          session,
          entityId: _uuid(a, 'entityId'),
        );
        return {
          'recurring': [for (final schedule in schedules) schedule.toJson()],
        };
      case 'list_proposals':
        final proposals = await AgentProposalService.list(
          session,
          entityId: _uuid(a, 'entityId'),
          pendingOnly: a['pendingOnly'] != false,
        );
        return {
          'proposals': [
            for (final proposal in proposals)
              {
                'id': proposal.id,
                'kind': proposal.kind.name,
                'summary': proposal.summary,
                'status': proposal.status.name,
                'createdAt': proposal.createdAt.toIso8601String(),
              },
          ],
        };

      // Proposals ----------------------------------------------------------
      case 'dismiss_proposal':
        final proposal = await AgentProposalService.dismiss(
          session,
          proposalId: _uuid(a, 'proposalId'),
        );
        return {'id': proposal.id, 'status': proposal.status.name};
      case 'apply_proposal':
        final proposal = await AgentProposalService.apply(
          session,
          proposalId: _uuid(a, 'proposalId'),
        );
        return {
          'id': proposal.id,
          'status': proposal.status.name,
          'summary': proposal.summary,
        };

      // Transactions -------------------------------------------------------
      case 'create_transaction':
        final view = await TransactionService.create(
          session,
          _transactionInput(a, accountId: _uuid(a, 'accountId')),
        );
        return {'created': view.toJson()};
      case 'update_transaction':
        final transactionId = _uuid(a, 'transactionId');
        final current = await TransactionService.get(session, transactionId);
        final view = await TransactionService.update(
          session,
          transactionId,
          _mergeTransaction(current, a),
        );
        return {'updated': view.toJson()};
      case 'delete_transaction':
        await TransactionService.delete(session, _uuid(a, 'transactionId'));
        return {'deleted': true};
      case 'set_transaction_status':
        final status = TransactionStatus.fromJson(_string(a, 'status'));
        final count = await TransactionService.setStatus(
          session,
          _uuidList(a, 'transactionIds'),
          status,
        );
        return {'updated': count};
      case 'create_transfer':
        final legs = await TransactionService.createTransfer(
          session,
          TransferInput(
            fromAccountId: _uuid(a, 'fromAccountId'),
            toAccountId: _uuid(a, 'toAccountId'),
            date: _date(a, 'date'),
            fromAmountMinor: _int(a, 'amountMinor'),
            toAmountMinor: _optionalInt(a, 'toAmountMinor'),
            useMarketRate: a['useMarketRate'] == true,
            envelopeId: _optionalUuid(a, 'envelopeId'),
            memo: _optionalString(a, 'memo'),
          ),
        );
        return {
          'created': [for (final leg in legs) leg.toJson()],
        };

      // Accounts -----------------------------------------------------------
      case 'create_account':
        final kind = AccountKind.fromJson(_string(a, 'kind'));
        final account = await AccountService.create(
          session,
          _uuid(a, 'entityId'),
          _string(a, 'name'),
          kind,
          _string(a, 'currencyCode').toUpperCase(),
          balanceSource: a['balanceSource'] == null
              ? null
              : AccountBalanceSource.fromJson(_string(a, 'balanceSource')),
          onBudget: a['onBudget'] as bool?,
          openingBalanceMinor: _optionalInt(a, 'openingBalanceMinor'),
          openingDate: _optionalDate(a, 'openingDate'),
          note: _optionalString(a, 'note'),
        );
        return {'created': _account(account)};
      case 'update_account':
        final account = await AccountService.update(
          session,
          _uuid(a, 'accountId'),
          name: _optionalString(a, 'name'),
          kind: a['kind'] == null
              ? null
              : AccountKind.fromJson(_string(a, 'kind')),
          onBudget: a['onBudget'] as bool?,
          note: _optionalString(a, 'note'),
        );
        return {'updated': _account(account)};
      case 'close_account':
        return {
          'closed': _account(
            await AccountService.close(session, _uuid(a, 'accountId')),
          ),
        };
      case 'reopen_account':
        return {
          'reopened': _account(
            await AccountService.reopen(session, _uuid(a, 'accountId')),
          ),
        };
      case 'set_account_valuation':
        final valuation = await AccountService.setValuation(
          session,
          _uuid(a, 'accountId'),
          _date(a, 'date'),
          _int(a, 'valueMinor'),
          note: _optionalString(a, 'note'),
        );
        return {'valuation': valuation.toJson()};

      // Plan ---------------------------------------------------------------
      case 'create_category':
        final category = await CategoryService.create(
          session,
          entityId: _uuid(a, 'entityId'),
          name: _string(a, 'name'),
        );
        return {
          'created': {'id': category.id, 'name': category.name},
        };
      case 'create_envelope':
        final envelope = await EnvelopeService.create(
          session,
          categoryId: _uuid(a, 'categoryId'),
          name: _string(a, 'name'),
          note: _optionalString(a, 'note'),
        );
        return {'created': _envelope(envelope)};
      case 'update_envelope':
        final envelope = await EnvelopeService.update(
          session,
          envelopeId: _uuid(a, 'envelopeId'),
          name: _optionalString(a, 'name'),
          categoryId: _optionalUuid(a, 'categoryId'),
          note: _optionalString(a, 'note'),
          isHidden: a['isHidden'] as bool?,
        );
        return {'updated': _envelope(envelope)};
      case 'delete_envelope':
        await EnvelopeService.delete(
          session,
          envelopeId: _uuid(a, 'envelopeId'),
          reassignToEnvelopeId: _optionalUuid(a, 'reassignToEnvelopeId'),
        );
        return {'deleted': true};
      case 'assign_money':
        final rows = a['allocations'];
        if (rows is! List || rows.isEmpty) {
          throw const FormatException(
            'allocations must list at least one envelope.',
          );
        }
        final month = await BudgetService.setAllocations(
          session,
          entityId: _uuid(a, 'entityId'),
          month: _int(a, 'month'),
          allocations: [
            for (final row in rows)
              if (row is Map<String, Object?>)
                AllocationInput(
                  envelopeId: _uuid(row, 'envelopeId'),
                  allocatedMinor: _int(row, 'assignedMinor'),
                )
              else
                throw const FormatException(
                  'Each allocation must be an object.',
                ),
          ],
        );
        return _monthSummary(month);
      case 'move_money':
        final month = await BudgetService.moveMoney(
          session,
          entityId: _uuid(a, 'entityId'),
          month: _int(a, 'month'),
          fromEnvelopeId: _optionalUuid(a, 'fromEnvelopeId'),
          toEnvelopeId: _optionalUuid(a, 'toEnvelopeId'),
          amountMinor: _int(a, 'amountMinor'),
        );
        return _monthSummary(month);
      case 'set_envelope_goal':
        final goal = await EnvelopeGoalService.upsert(
          session,
          envelopeId: _uuid(a, 'envelopeId'),
          kind: EnvelopeGoalKind.fromJson(_string(a, 'kind')),
          amountMinor: _int(a, 'amountMinor'),
          targetDate: _optionalDate(a, 'targetDate'),
        );
        return {'goal': goal.toJson()};
      case 'delete_envelope_goal':
        await EnvelopeGoalService.delete(session, goalId: _uuid(a, 'goalId'));
        return {'deleted': true};

      // Schedules ----------------------------------------------------------
      case 'create_recurring':
        final schedule = await RecurringTransactionService.create(
          session,
          accountId: _uuid(a, 'accountId'),
          description: _string(a, 'description'),
          amountMinor: _int(a, 'amountMinor'),
          frequency: RecurrenceFrequency.fromJson(_string(a, 'frequency')),
          nextDate: _date(a, 'nextDate'),
          envelopeId: _optionalUuid(a, 'envelopeId'),
          memo: _optionalString(a, 'memo'),
          endDate: _optionalDate(a, 'endDate'),
        );
        return {'created': schedule.toJson()};
      case 'delete_recurring':
        await RecurringTransactionService.delete(
          session,
          recurringTransactionId: _uuid(a, 'recurringId'),
        );
        return {'deleted': true};

      // Tax coding ---------------------------------------------------------
      case 'set_transaction_tax_category':
        final code = _optionalString(a, 'code');
        final view = await TaxService.setLineTax(
          session,
          transactionLineId: _uuid(a, 'transactionLineId'),
          taxCategoryCode: code,
          clearTaxCategoryCode: code == null,
          businessUsePercent: _optionalInt(a, 'businessUsePercent'),
        );
        return {'updated': view.toJson()};
      case 'set_envelope_tax_category':
        final envelope = await TaxService.setEnvelopeTaxCategory(
          session,
          envelopeId: _uuid(a, 'envelopeId'),
          code: _optionalString(a, 'code'),
        );
        return {'updated': _envelope(envelope)};
    }
    throw FormatException('Unknown tool "$name".');
  }

  // Shapes ---------------------------------------------------------------

  static Map<String, Object?> _account(Account account) => {
    'id': account.id,
    'name': account.name,
    'kind': account.kind.name,
    'currencyCode': account.currencyCode,
    'balanceMinor': account.balanceMinor,
    'balanceSource': account.balanceSource.name,
    'onBudget': account.onBudget,
    'note': ?account.note,
    'closed': account.closedAt != null,
  };

  static Map<String, Object?> _envelope(Envelope envelope) => {
    'id': envelope.id,
    'categoryId': envelope.categoryId,
    'name': envelope.name,
    'note': ?envelope.note,
    'isHidden': envelope.isHidden,
    'taxCategoryCode': ?envelope.taxCategoryCode,
  };

  static Map<String, Object?> _monthSummary(BudgetMonthView view) => {
    'month': view.month,
    'currencyCode': view.currencyCode,
    'readyToAssignMinor': view.summary.readyToAssignMinor,
    'assignedMinor': view.summary.allocatedMinor,
    'envelopes': [
      for (final row in view.envelopes)
        {
          'id': row.envelope.id,
          'name': row.envelope.name,
          'assignedMinor': row.allocatedMinor,
          'availableMinor': row.availableMinor,
        },
    ],
  };

  static TransactionInput _transactionInput(
    Map<String, Object?> a, {
    required UuidValue accountId,
  }) {
    final amount = _int(a, 'amountMinor');
    return TransactionInput(
      accountId: accountId,
      date: _date(a, 'date'),
      amountMinor: amount,
      fxRate: _optionalString(a, 'fxRate'),
      payeeId: _optionalUuid(a, 'payeeId'),
      payeeName: _optionalString(a, 'payeeName'),
      description: _optionalString(a, 'description') ?? '',
      memo: _optionalString(a, 'memo'),
      status: a['status'] == null
          ? TransactionStatus.uncleared
          : TransactionStatus.fromJson(_string(a, 'status')),
      flag: a['flag'] == null
          ? null
          : TransactionFlag.fromJson(_string(a, 'flag')),
      lines: _lines(a, amount),
    );
  }

  static List<TransactionLineInput> _lines(Map<String, Object?> a, int amount) {
    final lines = a['lines'];
    if (lines is List && lines.isNotEmpty) {
      return [
        for (final line in lines)
          if (line is Map<String, Object?>)
            TransactionLineInput(
              amountMinor: _int(line, 'amountMinor'),
              envelopeId: _optionalUuid(line, 'envelopeId'),
              taxCategoryCode: _optionalString(line, 'taxCategoryCode'),
              businessUsePercent: _optionalInt(line, 'businessUsePercent'),
              memo: _optionalString(line, 'memo'),
            )
          else
            throw const FormatException('Each line must be an object.'),
      ];
    }
    final envelopeId = _optionalUuid(a, 'envelopeId');
    if (envelopeId == null) return const [];
    return [TransactionLineInput(amountMinor: amount, envelopeId: envelopeId)];
  }

  /// The existing transaction with the named fields replaced.
  static TransactionInput _mergeTransaction(
    TransactionView current,
    Map<String, Object?> a,
  ) {
    final t = current.transaction;
    final amount = _optionalInt(a, 'amountMinor') ?? t.amountMinor;
    List<TransactionLineInput> lines;
    if (a['lines'] is List || a.containsKey('envelopeId')) {
      lines = _lines(a, amount);
    } else if (amount != t.amountMinor && current.lines.length == 1) {
      final line = current.lines.single;
      lines = [
        TransactionLineInput(
          amountMinor: amount,
          envelopeId: line.envelopeId,
          ledgerAccountId: line.ledgerAccountId,
          taxCategoryCode: line.taxCategoryCode,
          businessUsePercent: line.businessUsePercent,
          salesTaxMinor: line.salesTaxMinor,
          memo: line.memo,
        ),
      ];
    } else {
      lines = [
        for (final line in current.lines)
          TransactionLineInput(
            amountMinor: line.amountMinor,
            envelopeId: line.envelopeId,
            ledgerAccountId: line.ledgerAccountId,
            taxCategoryCode: line.taxCategoryCode,
            businessUsePercent: line.businessUsePercent,
            salesTaxMinor: line.salesTaxMinor,
            memo: line.memo,
          ),
      ];
    }
    final payeeName = _optionalString(a, 'payeeName');
    return TransactionInput(
      accountId: t.accountId,
      date: _optionalDate(a, 'date') ?? t.date,
      amountMinor: amount,
      fxRate: _optionalString(a, 'fxRate'),
      payeeId: payeeName != null
          ? null
          : _optionalUuid(a, 'payeeId') ?? t.payeeId,
      payeeName: payeeName,
      description: _optionalString(a, 'description') ?? t.description,
      memo: a.containsKey('memo') ? _optionalString(a, 'memo') : t.memo,
      status: a['status'] == null
          ? t.status
          : TransactionStatus.fromJson(_string(a, 'status')),
      flag: a.containsKey('flag')
          ? (a['flag'] == null
                ? null
                : TransactionFlag.fromJson(_string(a, 'flag')))
          : t.flag,
      lines: lines,
    );
  }

  /// Drops Serverpod's class markers from a JSON tree.
  static Object? _clean(Object? value) {
    if (value is Map) {
      return {
        for (final entry in value.entries)
          if (entry.key != '__className__')
            entry.key.toString(): _clean(entry.value),
      };
    }
    if (value is List) return [for (final item in value) _clean(item)];
    if (value is UuidValue) return value.toString();
    if (value is DateTime) return value.toIso8601String();
    return value;
  }

  // Arguments ------------------------------------------------------------

  static String _error(String message) => jsonEncode({'error': message});

  static String _string(Map<String, Object?> a, String key) {
    final value = a[key];
    if (value is! String || value.trim().isEmpty) {
      throw FormatException('$key is required.');
    }
    return value.trim();
  }

  static String? _optionalString(Map<String, Object?> a, String key) {
    final value = a[key];
    if (value == null) return null;
    if (value is! String) throw FormatException('$key must be a string.');
    final trimmed = value.trim();
    return trimmed.isEmpty ? null : trimmed;
  }

  static int _int(Map<String, Object?> a, String key) {
    final value = _optionalInt(a, key);
    if (value == null) throw FormatException('$key is required.');
    return value;
  }

  static int? _optionalInt(Map<String, Object?> a, String key) {
    final value = a[key];
    if (value == null) return null;
    if (value is int) return value;
    if (value is double && value == value.roundToDouble()) {
      return value.toInt();
    }
    throw FormatException('$key must be a whole number.');
  }

  static UuidValue _uuid(Map<String, Object?> a, String key) {
    final value = _optionalUuid(a, key);
    if (value == null) throw FormatException('$key is required.');
    return value;
  }

  static UuidValue? _optionalUuid(Map<String, Object?> a, String key) {
    final value = a[key];
    if (value == null) return null;
    if (value is! String) throw FormatException('$key must be an id.');
    try {
      return UuidValue.withValidation(value.trim());
    } on Object {
      throw FormatException('$key must be an id.');
    }
  }

  static List<UuidValue> _uuidList(Map<String, Object?> a, String key) {
    final value = a[key];
    if (value is! List || value.isEmpty || value.length > 200) {
      throw FormatException('$key must list 1 to 200 ids.');
    }
    return [
      for (final id in value) _uuid({'id': id}, 'id'),
    ];
  }

  static DateTime _date(Map<String, Object?> a, String key) {
    final value = _optionalDate(a, key);
    if (value == null) throw FormatException('$key is required.');
    return value;
  }

  static DateTime? _optionalDate(Map<String, Object?> a, String key) {
    final value = _optionalString(a, key);
    if (value == null) return null;
    final match = RegExp(r'^(\d{4})-(\d{2})-(\d{2})$').firstMatch(value);
    if (match == null) throw FormatException('$key must be a YYYY-MM-DD date.');
    return DateTime.utc(
      int.parse(match.group(1)!),
      int.parse(match.group(2)!),
      int.parse(match.group(3)!),
    );
  }

  // Specs ----------------------------------------------------------------

  static Map<String, Object?> _id(String description) => {
    'type': 'string',
    'format': 'uuid',
    'description': description,
  };

  static Map<String, Object?> _text(String description) => {
    'type': 'string',
    'description': description,
  };

  static Map<String, Object?> _whole(String description, {int? minimum}) => {
    'type': 'integer',
    'description': description,
    'minimum': ?minimum,
  };

  static Map<String, Object?> _day(String description) => {
    'type': 'string',
    'pattern': r'^\d{4}-\d{2}-\d{2}$',
    'description': description,
  };

  static Map<String, Object?> _choice(
    List<String> values,
    String description,
  ) => {'type': 'string', 'enum': values, 'description': description};

  static const String _minorNote =
      'Amounts are integer minor units of the account currency: 1250 is '
      '12.50. Spending is negative, income and refunds positive.';

  static List<AgentToolSpec> _specs() {
    final kinds = [for (final kind in AccountKind.values) kind.name];
    final line = {
      'type': 'object',
      'properties': {
        'amountMinor': _whole('Signed minor units; lines sum to the total.'),
        'envelopeId': _id('The envelope this part comes out of or goes to.'),
        'taxCategoryCode': _text('Optional tax category code.'),
        'businessUsePercent': _whole(
          'Business-use share, 0 to 100.',
          minimum: 0,
        ),
        'memo': _text('Optional note for this part.'),
      },
      'required': ['amountMinor'],
      'additionalProperties': false,
    };
    final transactionFields = {
      'date': _day('The transaction date, YYYY-MM-DD.'),
      'amountMinor': _whole('The signed total. $_minorNote'),
      'payeeName': _text(
        'Who was paid or paid you. An existing payee with this exact name is '
        'reused; otherwise one is created.',
      ),
      'payeeId': _id('An existing payee id, instead of payeeName.'),
      'description': _text('What it was for, as on the statement.'),
      'memo': _text('A private note.'),
      'envelopeId': _id(
        'The envelope for the whole amount. Use lines instead to split it.',
      ),
      'lines': {
        'type': 'array',
        'items': line,
        'maxItems': 50,
        'description':
            'Split the amount across envelopes. Lines must sum to amountMinor.',
      },
      'status': _choice(
        ['uncleared', 'cleared'],
        'cleared once it shows on the statement.',
      ),
      'flag': _choice(
        [for (final flag in TransactionFlag.values) flag.name],
        'An optional colour flag.',
      ),
      'fxRate': _text(
        'A manual exchange rate (base per one account-currency unit) as an '
        'exact decimal string. Omit to use the market rate for the date.',
      ),
    };

    return [
      // Reads.
      AgentToolSpec(
        name: 'list_accounts',
        title: 'List accounts',
        description:
            "List a budget's accounts (current, savings, credit cards, loans, "
            'mortgages, investments, property and more) with balances in '
            'minor units of each account currency, and whether each is on the '
            'envelope plan.',
        properties: {
          'entityId': _id('The budget to read.'),
          'includeClosed': {
            'type': 'boolean',
            'description': 'Include closed accounts.',
          },
        },
        required: const ['entityId'],
        level: AgentAccessLevel.read,
      ),
      AgentToolSpec(
        name: 'get_account',
        title: 'Read an account',
        description:
            'Read one account with its working, cleared and uncleared '
            'balances, the last reported bank balance and how far it is '
            'reconciled.',
        properties: {'accountId': _id('The account to read.')},
        required: const ['accountId'],
        level: AgentAccessLevel.read,
      ),
      AgentToolSpec(
        name: 'list_categories',
        title: 'List categories and envelopes',
        description:
            "List a budget's categories with their envelopes and ids. Use the "
            'ids to file transactions, assign money and set goals.',
        properties: {'entityId': _id('The budget to read.')},
        required: const ['entityId'],
        level: AgentAccessLevel.read,
      ),
      AgentToolSpec(
        name: 'list_payees',
        title: 'List payees',
        description: "List a budget's payees with their ids.",
        properties: {'entityId': _id('The budget to read.')},
        required: const ['entityId'],
        level: AgentAccessLevel.read,
      ),
      AgentToolSpec(
        name: 'get_transaction',
        title: 'Read a transaction',
        description:
            'Read one transaction with its lines, envelopes, tax coding and '
            'any transfer it belongs to.',
        properties: {'transactionId': _id('The transaction to read.')},
        required: const ['transactionId'],
        level: AgentAccessLevel.read,
      ),
      AgentToolSpec(
        name: 'list_goals',
        title: 'List envelope goals',
        description: "List a budget's envelope goals and targets.",
        properties: {'entityId': _id('The budget to read.')},
        required: const ['entityId'],
        level: AgentAccessLevel.read,
      ),
      AgentToolSpec(
        name: 'list_recurring',
        title: 'List scheduled transactions',
        description: "List a budget's scheduled (recurring) transactions in due-date order.",
        properties: {'entityId': _id('The budget to read.')},
        required: const ['entityId'],
        level: AgentAccessLevel.read,
      ),
      AgentToolSpec(
        name: 'list_proposals',
        title: 'List suggested changes',
        description:
            'List the changes the Money guide or a connected app suggested for '
            'a budget, pending ones by default.',
        properties: {
          'entityId': _id('The budget to read.'),
          'pendingOnly': {
            'type': 'boolean',
            'description': 'Defaults to true.',
          },
        },
        required: const ['entityId'],
        level: AgentAccessLevel.read,
      ),

      // Proposals.
      AgentToolSpec(
        name: 'dismiss_proposal',
        title: 'Dismiss a suggested change',
        description: 'Dismiss a pending suggestion without changing anything.',
        properties: {'proposalId': _id('The suggestion to dismiss.')},
        required: const ['proposalId'],
        level: AgentAccessLevel.propose,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'apply_proposal',
        title: 'Apply a suggested change',
        description:
            'Apply a pending suggestion, exactly as the Apply button in '
            'OpenBudget does. Only when the person asked for it.',
        properties: {'proposalId': _id('The suggestion to apply.')},
        required: const ['proposalId'],
        level: AgentAccessLevel.write,
      ),

      // Transactions.
      AgentToolSpec(
        name: 'create_transaction',
        title: 'Add a transaction',
        description:
            'Record money in or out of one account. File it to an envelope '
            'with envelopeId, or split it with lines. $_minorNote',
        properties: {
          'accountId': _id('The account the money moved in.'),
          ...transactionFields,
        },
        required: const ['accountId', 'date', 'amountMinor'],
        level: AgentAccessLevel.write,
      ),
      AgentToolSpec(
        name: 'update_transaction',
        title: 'Edit a transaction',
        description:
            'Change a transaction. Only the fields you pass change; passing '
            'envelopeId or lines replaces its split. Reconciled transactions '
            'and locked periods refuse edits.',
        properties: {
          'transactionId': _id('The transaction to edit.'),
          ...transactionFields,
        },
        required: const ['transactionId'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'delete_transaction',
        title: 'Delete a transaction',
        description:
            'Delete a transaction, or both sides of a transfer. This cannot be '
            'undone; confirm with the person first.',
        properties: {'transactionId': _id('The transaction to delete.')},
        required: const ['transactionId'],
        level: AgentAccessLevel.write,
        destructive: true,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'set_transaction_status',
        title: 'Mark transactions cleared',
        description:
            'Mark up to 200 transactions cleared or uncleared. Reconcile in the '
            'app, which checks the statement balance.',
        properties: {
          'transactionIds': {
            'type': 'array',
            'items': {'type': 'string', 'format': 'uuid'},
            'minItems': 1,
            'maxItems': 200,
          },
          'status': _choice(['uncleared', 'cleared'], 'The new status.'),
        },
        required: const ['transactionIds', 'status'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'create_transfer',
        title: 'Move money between accounts',
        description:
            'Record a transfer between two accounts, such as paying a credit '
            'card or a loan from a current account. Both sides are written '
            'together. Across currencies pass toAmountMinor or useMarketRate.',
        properties: {
          'fromAccountId': _id('Where the money left.'),
          'toAccountId': _id('Where it arrived.'),
          'date': _day('The transfer date, YYYY-MM-DD.'),
          'amountMinor': _whole(
            'What left, positive, in the from-account minor units.',
            minimum: 1,
          ),
          'toAmountMinor': _whole(
            'What arrived, positive, in the to-account minor units.',
            minimum: 1,
          ),
          'useMarketRate': {'type': 'boolean'},
          'envelopeId': _id(
            'Only when money leaves the plan: the envelope it comes out of.',
          ),
          'memo': _text('A private note.'),
        },
        required: const ['fromAccountId', 'toAccountId', 'date', 'amountMinor'],
        level: AgentAccessLevel.write,
      ),

      // Accounts.
      AgentToolSpec(
        name: 'create_account',
        title: 'Add an account',
        description:
            'Add an account to a budget with its opening balance. Debts '
            '(creditCard, loan, mortgage, otherLiability) take a negative '
            'opening balance. Property, vehicles and investments can track '
            'valuations instead of transactions.',
        properties: {
          'entityId': _id('The budget to add it to.'),
          'name': _text('The account name, such as "Barclays current".'),
          'kind': _choice(kinds, 'What kind of account it is.'),
          'currencyCode': _text('ISO 4217 code, such as GBP.'),
          'openingBalanceMinor': _whole('The balance today in minor units.'),
          'openingDate': _day('The date of the opening balance.'),
          'onBudget': {
            'type': 'boolean',
            'description': 'Whether spending from it comes out of envelopes. Defaults by kind.',
          },
          'balanceSource': _choice(
            ['transactions', 'valuations'],
            'How its balance is kept.',
          ),
          'note': _text('A private note.'),
        },
        required: const ['entityId', 'name', 'kind', 'currencyCode'],
        level: AgentAccessLevel.write,
      ),
      AgentToolSpec(
        name: 'update_account',
        title: 'Edit an account',
        description:
            'Rename an account, change its kind, plan membership or note.',
        properties: {
          'accountId': _id('The account to edit.'),
          'name': _text('A new name.'),
          'kind': _choice(kinds, 'A new kind.'),
          'onBudget': {'type': 'boolean'},
          'note': _text('A new note.'),
        },
        required: const ['accountId'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'close_account',
        title: 'Close an account',
        description:
            'Close an account. It keeps its history and can be reopened.',
        properties: {'accountId': _id('The account to close.')},
        required: const ['accountId'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'reopen_account',
        title: 'Reopen an account',
        description: 'Reopen a closed account.',
        properties: {'accountId': _id('The account to reopen.')},
        required: const ['accountId'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'set_account_valuation',
        title: 'Record a valuation',
        description:
            'Record what a valued account (a house, car or investment) was '
            'worth on a date, in minor units.',
        properties: {
          'accountId': _id('The valued account.'),
          'date': _day('The valuation date.'),
          'valueMinor': _whole('The value in minor units.'),
          'note': _text('Where the value came from.'),
        },
        required: const ['accountId', 'date', 'valueMinor'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),

      // Plan.
      AgentToolSpec(
        name: 'create_category',
        title: 'Add a category',
        description: 'Add a category (a group of envelopes) to a budget.',
        properties: {
          'entityId': _id('The budget.'),
          'name': _text('The category name.'),
        },
        required: const ['entityId', 'name'],
        level: AgentAccessLevel.write,
      ),
      AgentToolSpec(
        name: 'create_envelope',
        title: 'Add an envelope',
        description: 'Add an envelope to a category.',
        properties: {
          'categoryId': _id('The category it belongs to.'),
          'name': _text('The envelope name.'),
          'note': _text('A private note.'),
        },
        required: const ['categoryId', 'name'],
        level: AgentAccessLevel.write,
      ),
      AgentToolSpec(
        name: 'update_envelope',
        title: 'Edit an envelope',
        description: 'Rename, move, hide or annotate an envelope.',
        properties: {
          'envelopeId': _id('The envelope.'),
          'name': _text('A new name.'),
          'categoryId': _id('Move it to this category.'),
          'note': _text('A new note.'),
          'isHidden': {'type': 'boolean'},
        },
        required: const ['envelopeId'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'delete_envelope',
        title: 'Delete an envelope',
        description:
            'Delete an envelope. Pass reassignToEnvelopeId to move its '
            'transactions, money and goal first. Confirm with the person.',
        properties: {
          'envelopeId': _id('The envelope to delete.'),
          'reassignToEnvelopeId': _id('Where its history and money go.'),
        },
        required: const ['envelopeId'],
        level: AgentAccessLevel.write,
        destructive: true,
      ),
      AgentToolSpec(
        name: 'assign_money',
        title: 'Assign money to envelopes',
        description:
            'Set how much is assigned to envelopes in one month, from Ready to '
            'Assign. Each amount is the new total for that envelope in base '
            'currency minor units; 0 removes the assignment.',
        properties: {
          'entityId': _id('The budget.'),
          'month': _whole('The plan month as yyyymm, such as 202612.'),
          'allocations': {
            'type': 'array',
            'minItems': 1,
            'maxItems': 200,
            'items': {
              'type': 'object',
              'properties': {
                'envelopeId': _id('The envelope.'),
                'assignedMinor': _whole('The new monthly total.', minimum: 0),
              },
              'required': ['envelopeId', 'assignedMinor'],
              'additionalProperties': false,
            },
          },
        },
        required: const ['entityId', 'month', 'allocations'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'move_money',
        title: 'Move money between envelopes',
        description:
            'Move money between two envelopes, or to or from Ready to Assign '
            'when one side is omitted, in one month.',
        properties: {
          'entityId': _id('The budget.'),
          'month': _whole('The plan month as yyyymm.'),
          'fromEnvelopeId': _id(
            'Take from this envelope. Omit for Ready to Assign.',
          ),
          'toEnvelopeId': _id(
            'Give to this envelope. Omit for Ready to Assign.',
          ),
          'amountMinor': _whole('How much, in base minor units.', minimum: 1),
        },
        required: const ['entityId', 'month', 'amountMinor'],
        level: AgentAccessLevel.write,
      ),
      AgentToolSpec(
        name: 'set_envelope_goal',
        title: 'Set an envelope goal',
        description:
            'Set or replace an envelope goal: a target balance, a monthly '
            'amount, or a total by a date.',
        properties: {
          'envelopeId': _id('The envelope.'),
          'kind': _choice(
            [for (final kind in EnvelopeGoalKind.values) kind.name],
            'targetBalance, monthlyFunding or targetByDate.',
          ),
          'amountMinor': _whole(
            'The goal amount in base minor units.',
            minimum: 1,
          ),
          'targetDate': _day('Required for targetByDate.'),
        },
        required: const ['envelopeId', 'kind', 'amountMinor'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'delete_envelope_goal',
        title: 'Remove an envelope goal',
        description: 'Remove one envelope goal.',
        properties: {'goalId': _id('The goal.')},
        required: const ['goalId'],
        level: AgentAccessLevel.write,
        destructive: true,
        idempotent: true,
      ),

      // Schedules.
      AgentToolSpec(
        name: 'create_recurring',
        title: 'Schedule a transaction',
        description:
            'Schedule a repeating transaction, such as rent or a salary. '
            '$_minorNote',
        properties: {
          'accountId': _id('The account it posts to.'),
          'description': _text('What it is.'),
          'amountMinor': _whole('The signed amount.'),
          'frequency': _choice(
            [for (final f in RecurrenceFrequency.values) f.name],
            'How often it repeats.',
          ),
          'nextDate': _day('The next date it is due.'),
          'endDate': _day('The last date, if it ends.'),
          'envelopeId': _id('The envelope it is filed to.'),
          'memo': _text('A private note.'),
        },
        required: const [
          'accountId',
          'description',
          'amountMinor',
          'frequency',
          'nextDate',
        ],
        level: AgentAccessLevel.write,
      ),
      AgentToolSpec(
        name: 'delete_recurring',
        title: 'Stop a scheduled transaction',
        description: 'Delete a schedule. Transactions it already posted stay.',
        properties: {'recurringId': _id('The schedule.')},
        required: const ['recurringId'],
        level: AgentAccessLevel.write,
        destructive: true,
        idempotent: true,
      ),

      // Tax coding.
      AgentToolSpec(
        name: 'set_transaction_tax_category',
        title: 'Code a transaction for tax',
        description:
            "Set or clear one transaction line's tax category directly. "
            'list_tax_categories gives the codes; get_transaction gives the '
            'line ids.',
        properties: {
          'transactionLineId': _id('The line to code.'),
          'code': _text('The tax category code. Omit to clear it.'),
          'businessUsePercent': _whole(
            'Business-use share, 0 to 100.',
            minimum: 0,
          ),
        },
        required: const ['transactionLineId'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),
      AgentToolSpec(
        name: 'set_envelope_tax_category',
        title: "Set an envelope's tax category",
        description:
            "Set or clear the tax category an envelope's spending defaults to.",
        properties: {
          'envelopeId': _id('The envelope.'),
          'code': _text('The tax category code. Omit to clear it.'),
        },
        required: const ['envelopeId'],
        level: AgentAccessLevel.write,
        idempotent: true,
      ),
    ];
  }
}
