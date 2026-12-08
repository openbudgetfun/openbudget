/// Reads a YNAB plan from the API's full-plan response.
///
/// `GET https://api.ynab.com/v1/plans/{plan_id}` returns the whole plan in
/// one response: accounts, payees, category groups, categories with their
/// goals, months with each category's assigned amount, transactions and
/// subtransactions (https://api.ynab.com/, OpenAPI spec in
/// github.com/ynab/ynab-sdk-js `open_api_spec.yaml`, read 2026-12-06).
/// Amounts are milliunits (thousandths of a currency unit), converted here to
/// the plan currency's minor units without rounding: a figure that does not
/// divide exactly is left out and noted.
library;

import 'package:openbudget_core/src/generated/account_kind.dart';
import 'package:openbudget_core/src/migration/migration_bundle.dart';

/// Turns a YNAB `PlanDetailResponse` into a [MigrationBundle].
abstract final class YnabPlanReader {
  /// The group YNAB uses for Ready to Assign and Uncategorized.
  static const internalGroupName = 'Internal Master Category';

  /// The group YNAB keeps one payment category per card in.
  static const cardPaymentsGroupName = 'Credit Card Payments';

  /// Reads [response], the decoded JSON body. Accepts either the whole
  /// response (`{"data": {"plan": ...}}`) or the plan object itself, and the
  /// older `budget` key.
  static MigrationBundle read(Map<String, Object?> response) {
    final plan = _planOf(response);
    final notes = MigrationNotes();

    final currency = _map(plan['currency_format']);
    final currencyCode = (currency?['iso_code'] as String?)?.toUpperCase();
    final decimals = (currency?['decimal_digits'] as num?)?.toInt() ?? 2;
    if (decimals < 0 || decimals > 3) {
      throw MigrationFormatException(
        'This plan uses $decimals decimal places, which OpenBudget '
        "can't hold exactly.",
      );
    }
    final factor = _pow10(3 - decimals);
    int? minor(Object? milliunits) {
      if (milliunits is! num) return null;
      final value = milliunits.toInt();
      if (value % factor != 0) return null;
      return value ~/ factor;
    }

    final accounts = <MigrationAccount>[];
    final accountById = <String, MigrationAccount>{};
    for (final raw in _list(plan['accounts'])) {
      if (raw['deleted'] == true) continue;
      final id = raw['id']! as String;
      final type = raw['type'] as String? ?? 'checking';
      final ynabOnBudget = raw['on_budget'] == true;
      final kind = _kindFor(type, onBudget: ynabOnBudget);
      final budgetable = _budgetable(kind);
      if (ynabOnBudget && !budgetable) {
        notes.add(
          'accountOffBudget',
          'Loan and asset accounts sit outside the plan in OpenBudget, '
              'so they come over as tracking accounts.',
        );
      }
      final account = MigrationAccount(
        sourceId: id,
        name: (raw['name'] as String? ?? '').trim(),
        kind: kind,
        onBudget: ynabOnBudget && budgetable,
        closed: raw['closed'] == true,
        currencyCode: currencyCode,
        note: _text(raw['note']),
        balanceMinor: minor(raw['balance']),
      );
      accounts.add(account);
      accountById[id] = account;
    }

    final groups = <MigrationCategoryGroup>[];
    final skippedGroups = <String>{};
    for (final raw in _list(plan['category_groups'])) {
      if (raw['deleted'] == true) continue;
      final id = raw['id']! as String;
      final name = (raw['name'] as String? ?? '').trim();
      if (raw['internal'] == true ||
          name == internalGroupName ||
          name == cardPaymentsGroupName) {
        skippedGroups.add(id);
        continue;
      }
      groups.add(
        MigrationCategoryGroup(
          sourceId: id,
          name: name,
          hidden: raw['hidden'] == true,
        ),
      );
    }
    final groupIds = {for (final group in groups) group.sourceId};

    final envelopes = <MigrationEnvelope>[];
    final goals = <MigrationGoal>[];
    final envelopeIds = <String>{};
    var cardCategories = 0;
    for (final raw in _list(plan['categories'])) {
      if (raw['deleted'] == true) continue;
      final id = raw['id']! as String;
      final groupId = raw['category_group_id'] as String? ?? '';
      if (raw['internal'] == true || skippedGroups.contains(groupId)) {
        if (!_internalGroup(raw) && raw['internal'] != true) cardCategories++;
        continue;
      }
      if (!groupIds.contains(groupId)) continue;
      envelopes.add(
        MigrationEnvelope(
          sourceId: id,
          groupSourceId: groupId,
          name: (raw['name'] as String? ?? '').trim(),
          hidden: raw['hidden'] == true,
          note: _text(raw['note']),
        ),
      );
      envelopeIds.add(id);
      final goal = _goalFor(raw, id, minor, notes);
      if (goal != null) goals.add(goal);
    }
    if (cardCategories > 0) {
      notes.add(
        'cardPayments',
        "YNAB's credit card payment categories aren't envelopes in "
            'OpenBudget. Card spending keeps its envelopes and payments come '
            'over as transfers.',
      );
    }

    final allocations = <MigrationAllocation>[];
    var skippedAllocations = 0;
    for (final month in _list(plan['months'])) {
      if (month['deleted'] == true) continue;
      final key = _monthKey(month['month'] as String?);
      if (key == null) continue;
      for (final raw in _list(month['categories'])) {
        if (raw['deleted'] == true) continue;
        final id = raw['id'] as String?;
        final amount = minor(raw['budgeted']);
        if (id == null || amount == null || amount == 0) continue;
        if (!envelopeIds.contains(id)) {
          skippedAllocations++;
          continue;
        }
        allocations.add(
          MigrationAllocation(
            envelopeSourceId: id,
            month: key,
            amountMinor: amount,
          ),
        );
      }
    }
    if (skippedAllocations > 0) {
      notes.add(
        'allocationsSkipped',
        'Money assigned to card payment categories stays in Ready to Assign.',
      );
    }

    final payeeNames = <String, String>{};
    for (final raw in _list(plan['payees'])) {
      if (raw['deleted'] == true) continue;
      final name = _text(raw['name']);
      if (name != null) payeeNames[raw['id']! as String] = name;
    }

    final subsByParent = <String, List<Map<String, Object?>>>{};
    final subIds = <String>{};
    for (final raw in _list(plan['subtransactions'])) {
      if (raw['deleted'] == true) continue;
      subIds.add(raw['id']! as String);
      subsByParent
          .putIfAbsent(raw['transaction_id']! as String, () => [])
          .add(raw);
    }

    final live = <String, Map<String, Object?>>{};
    for (final raw in _list(plan['transactions'])) {
      if (raw['deleted'] == true) continue;
      live[raw['id']! as String] = raw;
    }

    String? envelopeOf(Object? categoryId) =>
        categoryId is String && envelopeIds.contains(categoryId)
        ? categoryId
        : null;

    final transactions = <MigrationTransaction>[];
    final transfers = <MigrationTransfer>[];
    final pairedTransfers = <String>{};
    for (final raw in live.values) {
      final id = raw['id']! as String;
      final accountId = raw['account_id'] as String?;
      if (accountId == null || !accountById.containsKey(accountId)) continue;
      final date = _date(raw['date'] as String?);
      final amount = minor(raw['amount']);
      if (date == null || amount == null) {
        notes.add(
          'rowUnreadable',
          "Some transactions had a date or amount OpenBudget couldn't read "
              'exactly, so they were left out.',
        );
        continue;
      }
      if (amount == 0) {
        notes.add(
          'zeroAmount',
          'Transactions for nothing (0.00) were left out.',
        );
        continue;
      }
      final clearing = _clearing(raw['cleared'] as String?);
      final memo = _text(raw['memo']);
      final subs = subsByParent[id] ?? const [];

      final transferAccount = raw['transfer_account_id'] as String?;
      final transferId = raw['transfer_transaction_id'] as String?;
      if (subs.isEmpty &&
          transferAccount != null &&
          accountById.containsKey(transferAccount)) {
        final counterpart = transferId == null ? null : live[transferId];
        if (counterpart != null && !subIds.contains(transferId)) {
          final pairKey = ([id, transferId!]..sort()).join('+');
          if (!pairedTransfers.add(pairKey)) continue;
          final outgoing = amount < 0;
          final from = outgoing ? raw : counterpart;
          final fromAmount = amount.abs();
          transfers.add(
            MigrationTransfer(
              sourceId: 'transfer:$pairKey',
              fromAccountSourceId: from['account_id']! as String,
              toAccountSourceId: outgoing ? transferAccount : accountId,
              date: date,
              fromAmountMinor: fromAmount,
              toAmountMinor: fromAmount,
              envelopeSourceId:
                  envelopeOf(raw['category_id']) ??
                  envelopeOf(counterpart['category_id']),
              memo: _text(from['memo']),
              clearing: _clearing(from['cleared'] as String?),
            ),
          );
          continue;
        }
        if (transferId != null && subIds.contains(transferId)) {
          notes.add(
            'splitTransfer',
            'Transfers inside split transactions came over as plain '
                'transactions on each account.',
          );
        }
      }

      final lines = <MigrationLine>[];
      if (subs.isEmpty) {
        lines.add(
          MigrationLine(
            amountMinor: amount,
            envelopeSourceId: envelopeOf(raw['category_id']),
          ),
        );
      } else {
        var unreadable = false;
        for (final sub in subs) {
          final part = minor(sub['amount']);
          if (part == null) {
            unreadable = true;
            break;
          }
          if (part == 0) continue;
          if (sub['transfer_account_id'] != null) {
            notes.add(
              'splitTransfer',
              'Transfers inside split transactions came over as plain '
                  'transactions on each account.',
            );
          }
          lines.add(
            MigrationLine(
              amountMinor: part,
              envelopeSourceId: envelopeOf(sub['category_id']),
              memo: _text(sub['memo']),
            ),
          );
        }
        final sum = lines.fold<int>(
          0,
          (total, line) => total + line.amountMinor,
        );
        if (unreadable || lines.isEmpty || sum != amount) {
          notes.add(
            'splitMismatch',
            "Some split transactions' parts didn't add up, so they came over "
                'as one uncategorised amount.',
          );
          lines
            ..clear()
            ..add(MigrationLine(amountMinor: amount));
        }
      }

      final payeeId = raw['payee_id'] as String?;
      transactions.add(
        MigrationTransaction(
          sourceId: id,
          accountSourceId: accountId,
          date: date,
          amountMinor: amount,
          lines: lines,
          payeeName: payeeId == null ? null : payeeNames[payeeId],
          memo: memo,
          clearing: clearing,
        ),
      );
    }

    final scheduled = _list(
      plan['scheduled_transactions'],
    ).where((raw) => raw['deleted'] != true).length;
    if (scheduled > 0) {
      notes.add(
        'scheduledSkipped',
        "Scheduled transactions don't come over yet. Add them under "
            'Recurring after the import.',
      );
    }

    transactions.sort(_byDate);
    transfers.sort((a, b) => a.date.compareTo(b.date));
    return MigrationBundle(
      source: MigrationSource.ynabApi,
      scope: plan['id'] as String? ?? '',
      currencyCode: currencyCode,
      accounts: accounts,
      groups: groups,
      envelopes: envelopes,
      transactions: transactions,
      transfers: transfers,
      allocations: allocations,
      goals: goals,
      notes: notes.toList(),
    );
  }

  /// Reads the plan list from `GET /plans` as (id, name, last modified).
  static List<({String id, String name, String? lastModifiedOn})> plans(
    Map<String, Object?> response,
  ) {
    final data = _map(response['data']) ?? response;
    final list = _list(data['plans'] ?? data['budgets']);
    return [
      for (final plan in list)
        (
          id: plan['id']! as String,
          name: plan['name'] as String? ?? '',
          lastModifiedOn: plan['last_modified_on'] as String?,
        ),
    ];
  }

  static bool _internalGroup(Map<String, Object?> category) =>
      category['category_group_name'] == internalGroupName;

  static MigrationGoal? _goalFor(
    Map<String, Object?> raw,
    String envelopeId,
    int? Function(Object?) minor,
    MigrationNotes notes,
  ) {
    final type = raw['goal_type'] as String?;
    if (type == null) return null;
    final target = minor(raw['goal_target']);
    final targetDate = _date(
      raw['goal_target_date'] as String? ?? raw['goal_target_month'] as String?,
    );
    if (type == 'DEBT') {
      notes.add(
        'debtGoal',
        'Debt payoff targets stay in YNAB for now; set them on the loan '
            'account in OpenBudget.',
      );
      return null;
    }
    if (target == null || target <= 0) return null;
    switch (type) {
      case 'TB':
        return MigrationGoal(
          envelopeSourceId: envelopeId,
          kind: MigrationGoalKind.targetBalance,
          amountMinor: target,
        );
      case 'TBD':
        if (targetDate == null) {
          return MigrationGoal(
            envelopeSourceId: envelopeId,
            kind: MigrationGoalKind.targetBalance,
            amountMinor: target,
          );
        }
        return MigrationGoal(
          envelopeSourceId: envelopeId,
          kind: MigrationGoalKind.targetByDate,
          amountMinor: target,
          targetDate: targetDate,
        );
      case 'MF':
        return MigrationGoal(
          envelopeSourceId: envelopeId,
          kind: MigrationGoalKind.monthlyFunding,
          amountMinor: target,
        );
      case 'NEED':
        final cadence = (raw['goal_cadence'] as num?)?.toInt();
        final every = (raw['goal_cadence_frequency'] as num?)?.toInt() ?? 1;
        if ((cadence == 1 && every == 1) || cadence == null || cadence == 0) {
          if (cadence == 0 && targetDate != null) {
            return MigrationGoal(
              envelopeSourceId: envelopeId,
              kind: MigrationGoalKind.targetByDate,
              amountMinor: target,
              targetDate: targetDate,
            );
          }
          return MigrationGoal(
            envelopeSourceId: envelopeId,
            kind: MigrationGoalKind.monthlyFunding,
            amountMinor: target,
          );
        }
        notes.add(
          'goalApproximated',
          'Weekly, yearly and every-few-months targets came over as a '
              'target balance, since OpenBudget repeats targets monthly.',
        );
        return MigrationGoal(
          envelopeSourceId: envelopeId,
          kind: MigrationGoalKind.targetBalance,
          amountMinor: target,
        );
    }
    return null;
  }

  static AccountKind _kindFor(String type, {required bool onBudget}) =>
      switch (type) {
        'checking' => AccountKind.checking,
        'savings' => AccountKind.savings,
        'cash' => AccountKind.cash,
        'creditCard' => AccountKind.creditCard,
        'lineOfCredit' =>
          onBudget ? AccountKind.creditCard : AccountKind.otherLiability,
        'mortgage' => AccountKind.mortgage,
        'autoLoan' ||
        'studentLoan' ||
        'personalLoan' ||
        'medicalDebt' => AccountKind.loan,
        'otherDebt' || 'otherLiability' => AccountKind.otherLiability,
        'otherAsset' => AccountKind.otherAsset,
        _ => onBudget ? AccountKind.checking : AccountKind.otherAsset,
      };

  static bool _budgetable(AccountKind kind) => switch (kind) {
    AccountKind.cash ||
    AccountKind.checking ||
    AccountKind.savings ||
    AccountKind.creditCard => true,
    _ => false,
  };

  static Map<String, Object?> _planOf(Map<String, Object?> response) {
    final data = _map(response['data']);
    final plan =
        _map(data?['plan']) ??
        _map(data?['budget']) ??
        _map(response['plan']) ??
        _map(response['budget']) ??
        (response.containsKey('accounts') ? response : null);
    if (plan == null) {
      throw const MigrationFormatException(
        "This isn't a YNAB plan. Choose a plan and try again.",
      );
    }
    return plan;
  }

  static int _byDate(MigrationTransaction a, MigrationTransaction b) {
    final byDate = a.date.compareTo(b.date);
    return byDate != 0 ? byDate : a.sourceId.compareTo(b.sourceId);
  }

  static MigrationClearing _clearing(String? value) => switch (value) {
    'cleared' => MigrationClearing.cleared,
    'reconciled' => MigrationClearing.reconciled,
    _ => MigrationClearing.uncleared,
  };

  static DateTime? _date(String? value) {
    if (value == null) return null;
    final match = RegExp(r'^(\d{4})-(\d{2})-(\d{2})').firstMatch(value);
    if (match == null) return null;
    final date = DateTime.utc(
      int.parse(match.group(1)!),
      int.parse(match.group(2)!),
      int.parse(match.group(3)!),
    );
    return date.day == int.parse(match.group(3)!) ? date : null;
  }

  static int? _monthKey(String? value) {
    final date = _date(value);
    return date == null ? null : date.year * 100 + date.month;
  }

  static String? _text(Object? value) {
    if (value is! String) return null;
    final trimmed = value.trim();
    return trimmed.isEmpty ? null : trimmed;
  }

  static int _pow10(int exponent) {
    var result = 1;
    for (var i = 0; i < exponent; i++) {
      result *= 10;
    }
    return result;
  }

  static Map<String, Object?>? _map(Object? value) =>
      value is Map ? value.cast<String, Object?>() : null;

  static List<Map<String, Object?>> _list(Object? value) => [
    if (value is List)
      for (final item in value)
        if (item is Map) item.cast<String, Object?>(),
  ];
}
