import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

void main() {
  group('borrowing against drawing income', () {
    test('the UK worked case: a fall to the basic dividend rate', () {
      // £20,000 in hand; higher dividend rate 35.75% now, basic 10.75%
      // next year; a year's loan at an illustrative 8%.
      final result = compareBorrowVersusDraw(
        netNeedMinor: 2000000,
        marginalRateNowBps: 3575,
        marginalRateLaterBps: 1075,
        loanRateBps: 800,
        months: 12,
      );
      expect(result.grossNowMinor, 3112841);
      expect(result.taxNowMinor, 1112841);
      expect(result.interestMinor, 160000);
      expect(result.grossLaterIfRateFallsMinor, 2420169);
      expect(result.taxLaterIfRateFallsMinor, 260169);
      // About £6,900 if the band room is really there next year.
      expect(result.differenceIfRateFallsMinor, 692672);
      // A loss if it is not: the interest and the tax on funding it.
      expect(result.differenceIfRateStaysMinor, -249027);
    });

    test('with no fall in rate, borrowing never comes out ahead', () {
      for (final rate in [0, 2000, 4000, 4500]) {
        final result = compareBorrowVersusDraw(
          netNeedMinor: 500000,
          marginalRateNowBps: rate,
          marginalRateLaterBps: rate,
          loanRateBps: 500,
          months: 6,
        );
        expect(result.differenceIfRateStaysMinor, lessThanOrEqualTo(0));
        expect(
          result.differenceIfRateFallsMinor,
          result.differenceIfRateStaysMinor,
        );
      }
    });

    test('gross for net rounds up and rejects impossible rates', () {
      expect(grossForNet(100, 0), 100);
      expect(grossForNet(100, 2000), 125);
      expect(grossForNet(1, 3333), 2);
      expect(() => grossForNet(100, 10000), throwsArgumentError);
    });
  });

  group('owner loan benchmarks', () {
    test('the UK s455 rate follows the date the loan was made', () {
      String? s455On(DateTime day) => ownerLoanBenchmarksOn(
        'gb',
        day,
      ).where((b) => b.id == 'gb.s455').map((b) => '${b.rateBps}').singleOrNull;
      expect(s455On(DateTime.utc(2026, 4, 5)), '3375');
      expect(s455On(DateTime.utc(2026, 4, 6)), '3575');
      expect(
        ownerLoanBenchmarksOn(
          'GB',
          DateTime.utc(2026, 12, 4),
        ).singleWhere((b) => b.id == 'gb.official-rate').rateBps,
        375,
      );
    });

    test('an unknown period answers nothing rather than a stale rate', () {
      expect(ownerLoanBenchmarksOn('US', DateTime.utc(2027, 1, 15)), isEmpty);
      expect(ownerLoanBenchmarksOn('NG', DateTime.utc(2026, 12, 4)), isEmpty);
    });

    test('every benchmark is sourced, graded and ordered in time', () {
      for (final benchmark in ownerLoanBenchmarks) {
        expect(
          benchmark.sourceUrl,
          startsWith('https://'),
          reason: benchmark.id,
        );
        expect(benchmark.mechanism, isNotEmpty);
        if (benchmark.until case final until?) {
          expect(until.isBefore(benchmark.from), isFalse, reason: benchmark.id);
        }
        expect(
          benchmark.mechanism.toLowerCase(),
          isNot(anyOf(contains('you should'), contains('recommend'))),
        );
      }
      // Periods of one rule never overlap.
      final byId = <String, List<OwnerLoanBenchmark>>{};
      for (final benchmark in ownerLoanBenchmarks) {
        byId.putIfAbsent(benchmark.id, () => []).add(benchmark);
      }
      for (final periods in byId.values) {
        for (final a in periods) {
          for (final b in periods) {
            if (identical(a, b)) continue;
            expect(a.appliesOn(b.from), isFalse, reason: a.id);
          }
        }
      }
    });
  });
}
