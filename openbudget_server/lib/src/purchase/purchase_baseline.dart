import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/budget/budget_month_service.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/reports/report_service.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// The household as the ledger shows it, ready for a purchase plan.
class PurchaseBaseline {
  PurchaseBaseline({
    required this.baseline,
    required this.envelopeIds,
    required this.monthlyRentMinor,
    required this.rentLines,
    required this.notes,
  });

  final Baseline baseline;

  /// Envelope ids by spending-line name, so cuts can point at envelopes.
  final Map<String, UuidValue> envelopeIds;

  /// Rent read from envelopes named like rent.
  final int monthlyRentMinor;

  /// The names of those envelopes.
  final List<String> rentLines;

  /// What the baseline was read from, for the person to check.
  final List<String> notes;

  int get essentialsMinor => baseline.spending
      .where((l) => l.essential && !rentLines.contains(l.name))
      .fold(0, (sum, l) => sum + l.monthlyMinor);

  int get flexibleMinor => baseline.spending
      .where((l) => !l.essential && !rentLines.contains(l.name))
      .fold(0, (sum, l) => sum + l.monthlyMinor);
}

/// Reads today's household from the ledger: cash, average income and
/// spending over the last three complete months, debts and other assets.
abstract final class PurchaseBaselineReader {
  /// Months averaged for income and spending.
  static const int months = 3;

  static final RegExp _rent = RegExp(r'\brent\b', caseSensitive: false);

  /// Words that mark an envelope as a bill or need. A guess, shown to the
  /// person and overridable per envelope.
  static final RegExp _essential = RegExp(
    r'\b(rent|mortgage|council tax|utilit|energy|electric|gas|water|'
    'grocer|food shop|supermarket|insurance|phone|mobile|broadband|'
    'internet|transport|travel card|commute|fuel|petrol|childcare|'
    'nursery|school|medic|prescription|loan|card payment|debt|tax|'
    'pension|tv licen)',
    caseSensitive: false,
  );

  static const Set<AccountKind> _cashKinds = {
    AccountKind.cash,
    AccountKind.checking,
    AccountKind.savings,
  };

  static Future<PurchaseBaseline> read(
    Session session,
    Entity entity, {
    int? cashOverrideMinor,
    int? takeHomeOverrideMinor,
    List<UuidValue> essentialEnvelopeIds = const [],
    List<UuidValue> flexibleEnvelopeIds = const [],
  }) async {
    final entityId = entity.id!;
    final currency = entity.baseCurrencyCode;
    final notes = <String>[];

    final accounts = await Account.db.find(
      session,
      where: (t) => t.entityId.equals(entityId) & t.closedAt.equals(null),
    );
    var cash = 0;
    var otherAssets = 0;
    final debts = <BaselineDebt>[];
    final skipped = <String>{};
    for (final account in accounts) {
      if (account.currencyCode != currency) {
        if (account.balanceMinor != 0) skipped.add(account.currencyCode);
        continue;
      }
      if (account.kind.isLiability) {
        final owed = -account.balanceMinor;
        if (owed > 0) {
          debts.add(
            BaselineDebt(
              name: account.name,
              balanceMinor: owed,
              // Payments already show in the envelopes' spending.
              monthlyPaymentMinor: 0,
            ),
          );
        }
      } else if (account.onBudget && _cashKinds.contains(account.kind)) {
        cash += account.balanceMinor;
      } else {
        otherAssets += account.balanceMinor;
      }
    }
    if (skipped.isNotEmpty) {
      notes.add(
        'Accounts in ${(skipped.toList()..sort()).join(', ')} are left out: '
        'the plan works in $currency only.',
      );
    }
    if (cashOverrideMinor != null) {
      cash = cashOverrideMinor;
      notes.add('Cash is the figure given, not the account balances.');
    } else {
      notes.add('Cash is the balance of on-budget cash and bank accounts.');
    }

    final monthKeys = _completeMonths(entity, months);
    final summaries = await BudgetMonthService.summaries(
      session,
      entityId: entityId,
      fromMonth: monthKeys.first,
      toMonth: monthKeys.last,
    );
    var income = 0;
    for (final summary in summaries) {
      income += summary.incomeMinor;
    }
    income = income ~/ months;
    if (takeHomeOverrideMinor != null) {
      income = takeHomeOverrideMinor;
      notes.add('Take-home pay is the figure given.');
    } else {
      notes.add(
        'Income is the average money in over the last $months complete '
        'months.',
      );
    }

    final rows = await ReportService.spending(
      session,
      entityId,
      monthKeys.first,
      monthKeys.last,
      ReportGrouping.envelope,
      false,
    );
    final essentialIds = essentialEnvelopeIds.map((id) => id.uuid).toSet();
    final flexibleIds = flexibleEnvelopeIds.map((id) => id.uuid).toSet();
    final lines = <SpendingLine>[];
    final ids = <String, UuidValue>{};
    final rentLines = <String>[];
    var rent = 0;
    for (final row in rows) {
      final monthly = -row.outflowMinor ~/ months;
      if (monthly <= 0) continue;
      final id = row.groupId;
      final key = id?.uuid;
      final essential =
          (key != null && essentialIds.contains(key)) ||
          (!(key != null && flexibleIds.contains(key)) &&
              _essential.hasMatch(row.name));
      lines.add(
        SpendingLine(
          id: key,
          name: row.name,
          monthlyMinor: monthly,
          essential: essential,
        ),
      );
      if (id != null) ids[row.name] = id;
      if (_rent.hasMatch(row.name)) {
        rent += monthly;
        rentLines.add(row.name);
      }
    }
    notes.add(
      'Spending is the average of each envelope over the last $months '
      'complete months. Bills and needs are guessed from envelope names.',
    );

    return PurchaseBaseline(
      baseline: Baseline(
        currencyCode: currency,
        cashMinor: cash,
        monthlyIncomeMinor: income,
        spending: lines,
        debts: debts,
        otherAssetsMinor: otherAssets,
      ),
      envelopeIds: ids,
      monthlyRentMinor: rent,
      rentLines: rentLines,
      notes: notes,
    );
  }

  /// The [count] complete months before this one, oldest first, as yyyymm.
  static List<int> _completeMonths(Entity entity, int count) {
    final today = EntityClock.today(entity);
    final result = <int>[];
    var year = today.year;
    var month = today.month;
    for (var index = 0; index < count; index++) {
      month -= 1;
      if (month == 0) {
        month = 12;
        year -= 1;
      }
      result.add(year * 100 + month);
    }
    return result.reversed.toList();
  }
}
