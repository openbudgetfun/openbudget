import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

ProjectJson flow(
  String date,
  String kind,
  int amount, {
  bool optional = false,
  int months = 1,
}) => {
  'phase': 'Move',
  'label': kind,
  'date': '2027-$date',
  'kind': kind,
  'amountMinor': amount,
  'months': months,
  'optional': optional,
};

ProjectJson run(
  List<ProjectJson> flows, {
  ProjectJson? terms,
  int buffer = 0,
}) => ProjectForecast.calculate({
  'title': 'Move',
  'currency': 'GBP',
  'scenario': 'Overlap',
  'start': '2027-01-01',
  'openingMinor': 230000,
  'bufferMinor': buffer,
  'flows': flows,
  'deferred': ?terms,
}, 'GBP');

void main() {
  test('a positive close does not hide a gap before payday', () {
    final result = run([
      flow('01-28', 'income', 200000),
      flow('01-08', 'cost', 85000),
      flow('01-08', 'deposit', 98000),
      flow('01-12', 'cost', 60000, optional: true),
      flow('02-05', 'refund', 50000),
    ]);
    final path = result['staged']! as ProjectJson;
    expect(path['lowMinor'], -13000);
    expect(path['lowDate'], '2027-01-12');
    expect(path['gapMinor'], 13000);
    expect(path['closes'], {'2027-01': 187000, '2027-02': 237000});
    expect((result['baseline']! as ProjectJson)['lowMinor'], 47000);
  });
  test('monthly anchors, same-day outflows first, buffer and first breach', () {
    final p =
        run([
              flow('01-31', 'cost', 100000, months: 3),
              flow('02-28', 'income', 120000),
            ], buffer: 60000)['staged']!
            as ProjectJson;
    expect(p['lowDate'], '2027-02-28');
    expect(p['gapMinor'], 30000);
    expect((p['rows']! as List<ProjectJson>).last['date'], '2027-03-31');
  });
  test('replaces stages once and charges rounded simple overdue interest', () {
    final stages = [
      flow('01-10', 'stage', 60000),
      flow('01-30', 'stage', 40000),
    ];
    const terms = {
      'due': '2027-02-01',
      'clear': '2027-02-11',
      'feeMinor': 500,
      'lateBps': 3650,
    };
    final result = run(stages, terms: terms);
    final p = result['deferred']! as ProjectJson;
    expect(p['payoffMinor'], 101500);
    expect(p['endMinor'], 128500);
    expect(p['interestMinor'], 1000);
    expect(p['rows'], hasLength(1));
    expect((result['cash']! as ProjectJson)['lowDate'], '2027-01-10');
    expect((result['staged']! as ProjectJson)['lowDate'], '2027-01-30');
    expect(
      (run(stages, terms: {...terms, 'clear': '2027-02-01'})['deferred']!
          as ProjectJson)['interestMinor'],
      0,
    );
    final partial = run(stages, terms: {'feeMinor': 0});
    expect(partial, isNot(contains('deferred')));
    expect(partial['warning'], contains('unavailable'));
    expect(
      () => run(stages, terms: {...terms, 'clear': '2027-01-03'}),
      throwsFormatException,
    );
  });
  test('rejects invalid or unbounded input', () {
    for (final bad in [
      flow('02-30', 'income', 1),
      flow('01-01', 'credit', 1),
      flow('01-01', 'income', -1),
      flow('01-01', 'cost', 1, months: 61),
      {...flow('01-01', 'income', 1), 'amountMinor': 1.25},
      {...flow('01-01', 'cost', 1), 'userId': 'spoof'},
    ]) {
      expect(() => run([bad]), throwsFormatException);
    }
  });
}
