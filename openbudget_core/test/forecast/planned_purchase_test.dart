import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

void main() {
  ProjectJson payment(
    String kind,
    String due,
    int amount, {
    int? interest = 0,
    String? date,
  }) => {
    'kind': kind,
    'due': due,
    'date': date ?? due,
    'principalMinor': amount,
    'feeMinor': 0,
    'interestMinor': ?interest,
  };
  const start = '2027-04-01';
  const later = '2027-05-02';
  ProjectJson plan(String id, String kind, List<ProjectJson> payments) => {
    'planId': id,
    'kind': kind,
    'purchaseDate': start,
    'payments': payments,
  };
  final offer = <String, Object?>{
    'productId': 'desk',
    'product': 'Desk',
    'variantId': 'desk-oak',
    'model': 'Studio',
    'size': '120 cm',
    'colour': 'Oak',
    'spec': 'Adjustable',
    'offerId': 'spring',
    'seller': 'Studio Example',
    'capturedAt': '2027-03-01T09:00:00Z',
    'url': 'https://example.org/desk?finish=oak',
    'currency': 'GBP',
    'priceMinor': 49000,
    'shippingMinor': 1000,
    'plans': [
      plan('cash', 'upfront', [payment('payoff', start, 50000)]),
      plan('split', 'instalments', [
        payment('deposit', start, 10000),
        payment('instalment', later, 40000, interest: 1200),
      ]),
      plan('promo', 'storeCredit', [
        payment('payoff', later, 50000, interest: null),
      ]),
      plan('credit', 'card', [
        payment('payoff', later, 50000, date: '2027-05-03', interest: 2300),
      ]),
    ],
  };
  final decision = <String, Object?>{
    'title': 'Desk',
    'currency': 'GBP',
    'ceilingMinor': 51000,
    'offers': [offer],
  };
  final standalone = <String, Object?>{
    ...decision,
    'start': start,
    'openingMinor': 45000,
    'bufferMinor': 5000,
  };
  test(
    'standalone compares exclusive paths and refuses to price unknown terms',
    () {
      final result = PurchaseForecast.compare(standalone, 'GBP');
      final options = result['options']! as List<ProjectJson>;
      expect(options[0]['lowMinor'], -5000);
      expect(options[0]['gapMinor'], 10000);
      expect(options[1]['upfrontMinor'], 10000);
      expect(options[1]['totalMinor'], 51200);
      expect(options[1]['overMinor'], 200);
      expect(options[1]['lowDate'], later);
      expect(options[1]['lowMinor'], -6200);
      expect(options[2].containsKey('totalMinor'), isFalse);
      expect(options[2].containsKey('flows'), isFalse);
      expect(options[2]['verified'], isFalse);
      expect(options[3]['nextDue'], later);
      expect(options[3]['lowDate'], '2027-05-03');
      expect(options[3]['late'], isTrue);
    },
  );
  test(
    'scenario costs precede same-day receipts and each path starts fresh',
    () {
      final result = PurchaseForecast.compare(
        {...decision, 'projectId': 'a', 'phase': 'Office'},
        'GBP',
        project: {
          'title': 'Office',
          'scenario': 'Move',
          'currency': 'GBP',
          'start': start,
          'openingMinor': 45000,
          'bufferMinor': 5000,
          'flows': [
            {
              'date': start,
              'amountMinor': 10000,
              'kind': 'cost',
              'months': 1,
              'phase': 'Setup',
              'label': 'Chair',
              'optional': true,
            },
            {
              'date': start,
              'amountMinor': 60000,
              'kind': 'income',
              'months': 1,
              'phase': 'Work',
              'label': 'Pay',
              'optional': false,
            },
          ],
        },
      );
      final options = result['options']! as List<ProjectJson>;
      expect(options[0]['lowMinor'], -15000);
      expect(options[1]['lowMinor'], 25000);
      expect(options[1]['gapMinor'], 0);
      expect(options[1]['endMinor'], 43800);
    },
  );
  test('rejects unsupported, inconsistent and unsafe inputs', () {
    for (final patch in <ProjectJson>[
      {'currency': 'EUR'},
      {'priceMinor': 49001},
      {'url': 'javascript:alert(1)'},
      {'seller': '<script>'},
      {'capturedAt': '2027-02-30T00:00:00Z'},
      {'shippingMinor': -1},
      {'size': ''},
      {
        'plans': [
          plan('late', 'card', [payment('payoff', '2027-02-01', 50000)]),
        ],
      },
      {
        'plans': [
          plan('bad', 'upfront', [payment('payoff', later, 50000)]),
        ],
      },
      {
        'plans': [
          plan('x', 'card', [payment('payoff', later, 50000, interest: -1)]),
        ],
      },
    ]) {
      expect(
        () => PurchaseForecast.compare({
          ...standalone,
          'offers': [
            {...offer, ...patch},
          ],
        }, 'GBP'),
        throwsFormatException,
        reason: patch.toString(),
      );
    }
  });
}
