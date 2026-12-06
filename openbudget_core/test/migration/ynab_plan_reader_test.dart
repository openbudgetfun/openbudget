import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

/// A constructed `GET /plans/{plan_id}` body in the shape of YNAB's OpenAPI
/// spec. Not real YNAB output.
Map<String, Object?> _plan({int decimals = 2, String iso = 'USD'}) => {
  'data': {
    'server_knowledge': 42,
    'plan': {
      'id': 'plan-1',
      'name': 'Household',
      'currency_format': {'iso_code': iso, 'decimal_digits': decimals},
      'accounts': [
        {
          'id': 'chk',
          'name': 'Checking',
          'type': 'checking',
          'on_budget': true,
          'closed': false,
          'balance': 1234560,
          'deleted': false,
        },
        {
          'id': 'card',
          'name': 'Visa',
          'type': 'creditCard',
          'on_budget': true,
          'closed': false,
          'balance': -50000,
          'deleted': false,
        },
        {
          'id': 'home',
          'name': 'Mortgage',
          'type': 'mortgage',
          'on_budget': false,
          'closed': false,
          'balance': -200000000,
          'deleted': false,
        },
        {
          'id': 'gone',
          'name': 'Old',
          'type': 'checking',
          'on_budget': true,
          'closed': true,
          'balance': 0,
          'deleted': true,
        },
      ],
      'payees': [
        {'id': 'p-shop', 'name': 'Corner Shop', 'deleted': false},
        {'id': 'p-boss', 'name': 'Employer', 'deleted': false},
      ],
      'category_groups': [
        {
          'id': 'g-int',
          'name': 'Internal Master Category',
          'hidden': false,
          'internal': true,
          'deleted': false,
        },
        {
          'id': 'g-cc',
          'name': 'Credit Card Payments',
          'hidden': false,
          'internal': false,
          'deleted': false,
        },
        {
          'id': 'g-bills',
          'name': 'Bills',
          'hidden': false,
          'internal': false,
          'deleted': false,
        },
      ],
      'categories': [
        {
          'id': 'c-rta',
          'category_group_id': 'g-int',
          'category_group_name': 'Internal Master Category',
          'name': 'Inflow: Ready to Assign',
          'internal': true,
          'hidden': false,
          'deleted': false,
        },
        {
          'id': 'c-visa',
          'category_group_id': 'g-cc',
          'name': 'Visa',
          'internal': false,
          'hidden': false,
          'deleted': false,
        },
        {
          'id': 'c-rent',
          'category_group_id': 'g-bills',
          'name': 'Rent',
          'internal': false,
          'hidden': false,
          'deleted': false,
          'goal_type': 'MF',
          'goal_target': 1000000,
        },
        {
          'id': 'c-food',
          'category_group_id': 'g-bills',
          'name': 'Groceries',
          'internal': false,
          'hidden': false,
          'deleted': false,
          'goal_type': 'TBD',
          'goal_target': 300000,
          'goal_target_date': '2027-03-01',
          'note': 'Weekly shop',
        },
        {
          'id': 'c-home',
          'category_group_id': 'g-bills',
          'name': 'Mortgage payment',
          'internal': false,
          'hidden': true,
          'deleted': false,
          'goal_type': 'DEBT',
          'goal_target': 150000,
        },
      ],
      'months': [
        {
          'month': '2026-11-01',
          'categories': [
            {'id': 'c-rent', 'budgeted': 1000000, 'deleted': false},
            {'id': 'c-food', 'budgeted': 0, 'deleted': false},
            {'id': 'c-visa', 'budgeted': 50000, 'deleted': false},
          ],
        },
      ],
      'transactions': [
        {
          'id': 't-pay',
          'date': '2026-11-01',
          'amount': 3000000,
          'account_id': 'chk',
          'payee_id': 'p-boss',
          'category_id': 'c-rta',
          'cleared': 'reconciled',
          'deleted': false,
        },
        {
          'id': 't-split',
          'date': '2026-11-03',
          'amount': -75500,
          'account_id': 'card',
          'payee_id': 'p-shop',
          'category_id': null,
          'cleared': 'cleared',
          'memo': 'Weekly shop',
          'deleted': false,
        },
        {
          'id': 't-out',
          'date': '2026-11-05',
          'amount': -50000,
          'account_id': 'chk',
          'transfer_account_id': 'card',
          'transfer_transaction_id': 't-in',
          'cleared': 'cleared',
          'deleted': false,
        },
        {
          'id': 't-in',
          'date': '2026-11-05',
          'amount': 50000,
          'account_id': 'card',
          'transfer_account_id': 'chk',
          'transfer_transaction_id': 't-out',
          'cleared': 'uncleared',
          'deleted': false,
        },
        {
          'id': 't-mortgage',
          'date': '2026-11-06',
          'amount': -150000,
          'account_id': 'chk',
          'category_id': 'c-home',
          'transfer_account_id': 'home',
          'transfer_transaction_id': 't-mortgage-in',
          'cleared': 'cleared',
          'deleted': false,
        },
        {
          'id': 't-mortgage-in',
          'date': '2026-11-06',
          'amount': 150000,
          'account_id': 'home',
          'transfer_account_id': 'chk',
          'transfer_transaction_id': 't-mortgage',
          'cleared': 'cleared',
          'deleted': false,
        },
        {
          'id': 't-zero',
          'date': '2026-11-07',
          'amount': 0,
          'account_id': 'chk',
          'deleted': false,
        },
        {
          'id': 't-deleted',
          'date': '2026-11-07',
          'amount': -1000,
          'account_id': 'chk',
          'deleted': true,
        },
      ],
      'subtransactions': [
        {
          'id': 's1',
          'transaction_id': 't-split',
          'amount': -50500,
          'category_id': 'c-food',
          'deleted': false,
        },
        {
          'id': 's2',
          'transaction_id': 't-split',
          'amount': -25000,
          'category_id': 'c-rent',
          'memo': 'Key cut',
          'deleted': false,
        },
      ],
      'scheduled_transactions': [
        {'id': 'sch', 'deleted': false},
      ],
    },
  },
};

void main() {
  test('reads accounts, envelopes, goals and assigned money', () {
    final bundle = YnabPlanReader.read(_plan());

    expect(bundle.source, MigrationSource.ynabApi);
    expect(bundle.scope, 'plan-1');
    expect(bundle.linkScope, 'ynab:plan-1');
    expect(bundle.currencyCode, 'USD');

    expect(bundle.accounts.map((a) => a.name), [
      'Checking',
      'Visa',
      'Mortgage',
    ]);
    final mortgage = bundle.accounts.last;
    expect(mortgage.kind, AccountKind.mortgage);
    expect(mortgage.onBudget, isFalse);
    expect(mortgage.balanceMinor, -20000000);
    expect(bundle.accounts[1].kind, AccountKind.creditCard);
    expect(bundle.accounts[1].onBudget, isTrue);

    expect(bundle.groups.map((g) => g.name), ['Bills']);
    expect(bundle.envelopes.map((e) => e.name), [
      'Rent',
      'Groceries',
      'Mortgage payment',
    ]);
    expect(bundle.envelopes[1].note, 'Weekly shop');
    expect(bundle.envelopes[2].hidden, isTrue);

    expect(bundle.goals, hasLength(2));
    expect(bundle.goals.first.kind, MigrationGoalKind.monthlyFunding);
    expect(bundle.goals.first.amountMinor, 100000);
    expect(bundle.goals.last.kind, MigrationGoalKind.targetByDate);
    expect(bundle.goals.last.targetDate, DateTime.utc(2027, 3));

    expect(bundle.allocations, hasLength(1));
    expect(bundle.allocations.single.month, 202611);
    expect(bundle.allocations.single.amountMinor, 100000);

    final codes = bundle.notes.map((n) => n.code).toSet();
    expect(
      codes,
      containsAll([
        'cardPayments',
        'allocationsSkipped',
        'debtGoal',
        'scheduledSkipped',
        'zeroAmount',
      ]),
    );
  });

  test('keeps income in Ready to Assign and splits by envelope', () {
    final bundle = YnabPlanReader.read(_plan());
    final pay = bundle.transactions.firstWhere((t) => t.sourceId == 't-pay');
    expect(pay.amountMinor, 300000);
    expect(pay.lines.single.envelopeSourceId, isNull);
    expect(pay.payeeName, 'Employer');
    expect(pay.clearing, MigrationClearing.reconciled);

    final split = bundle.transactions.firstWhere(
      (t) => t.sourceId == 't-split',
    );
    expect(split.lines.map((l) => l.amountMinor), [-5050, -2500]);
    expect(split.lines.map((l) => l.envelopeSourceId), ['c-food', 'c-rent']);
    expect(split.lines.last.memo, 'Key cut');
    expect(
      bundle.transactions.map((t) => t.sourceId),
      isNot(contains('t-zero')),
    );
    expect(
      bundle.transactions.map((t) => t.sourceId),
      isNot(contains('t-deleted')),
    );
  });

  test('pairs transfers once and keeps the envelope of money leaving', () {
    final bundle = YnabPlanReader.read(_plan());
    expect(bundle.transfers, hasLength(2));
    final card = bundle.transfers.first;
    expect(card.fromAccountSourceId, 'chk');
    expect(card.toAccountSourceId, 'card');
    expect(card.fromAmountMinor, 5000);
    expect(card.envelopeSourceId, isNull);

    final mortgage = bundle.transfers.last;
    expect(mortgage.toAccountSourceId, 'home');
    expect(mortgage.envelopeSourceId, 'c-home');
    expect(mortgage.sourceId, 'transfer:t-mortgage+t-mortgage-in');
  });

  test('converts milliunits without rounding', () {
    final bundle = YnabPlanReader.read(_plan(decimals: 0, iso: 'JPY'));
    // -75.5 yen cannot be held exactly, so the transaction is left out.
    expect(
      bundle.transactions.map((t) => t.sourceId),
      isNot(contains('t-split')),
    );
    final pay = bundle.transactions.firstWhere((t) => t.sourceId == 't-pay');
    expect(pay.amountMinor, 3000);
    expect(bundle.notes.map((n) => n.code), contains('rowUnreadable'));
  });

  test('round-trips through JSON', () {
    final bundle = YnabPlanReader.read(_plan());
    final copy = MigrationBundle.fromJson(bundle.toJson());
    expect(copy.toJson(), bundle.toJson());
    expect(copy.transactions.first.date.isUtc, isTrue);
  });

  test('lists plans and refuses something else', () {
    expect(
      YnabPlanReader.plans({
        'data': {
          'plans': [
            {'id': 'a', 'name': 'Home', 'last_modified_on': '2026-12-01'},
          ],
        },
      }).single.name,
      'Home',
    );
    expect(
      () => YnabPlanReader.read({'data': <String, Object?>{}}),
      throwsA(isA<MigrationFormatException>()),
    );
  });
}
