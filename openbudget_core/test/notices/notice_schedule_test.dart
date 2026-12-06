import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

DateTime d(int year, int month, int day) => DateTime.utc(year, month, day);

void main() {
  group('defaultNoticeSchedule', () {
    test('a council PCN on the vehicle halves for 14 days and rises by half '
        'after 28', () {
      final schedule = defaultNoticeSchedule(
        kind: NoticeKind.councilPcn,
        issuedOn: d(2026, 12, 1),
        fullAmountMinor: 7000,
      );
      expect(
        [for (final s in schedule.stages) (s.amountMinor, s.until)],
        [(3500, d(2026, 12, 14)), (7000, d(2026, 12, 28)), (10500, null)],
      );
      expect(
        [for (final x in schedule.deadlines) (x.action, x.dueOn)],
        [
          (NoticeAction.payReduced, d(2026, 12, 14)),
          (NoticeAction.challenge, d(2026, 12, 28)),
          (NoticeAction.pay, d(2026, 12, 28)),
        ],
      );
      expect(schedule.deadlines.every((x) => !x.fromLetter), isTrue);
    });

    test('a council PCN by post keeps its reduction for 21 days', () {
      final schedule = defaultNoticeSchedule(
        kind: NoticeKind.councilPcn,
        issuedOn: d(2026, 12, 1),
        fullAmountMinor: 16000,
        byPost: true,
      );
      expect(schedule.stages.first.amountMinor, 8000);
      expect(schedule.stages.first.until, d(2026, 12, 21));
    });

    test('odd amounts round up, so a cost is never understated', () {
      final schedule = defaultNoticeSchedule(
        kind: NoticeKind.councilPcn,
        issuedOn: d(2026, 1, 31),
        fullAmountMinor: 7001,
      );
      expect(
        [for (final s in schedule.stages) s.amountMinor],
        [
          3501,
          7001,
          10502,
        ],
      );
      // Day counts cross a month end.
      expect(schedule.stages.first.until, d(2026, 2, 13));
    });

    test('a private parking charge is 40% off for 14 days', () {
      final schedule = defaultNoticeSchedule(
        kind: NoticeKind.privateParkingCharge,
        issuedOn: d(2026, 12, 1),
        fullAmountMinor: 10000,
      );
      expect(
        [for (final s in schedule.stages) (s.amountMinor, s.until)],
        [(6000, d(2026, 12, 14)), (10000, null)],
      );
      expect(schedule.deadlines.map((x) => x.action), [
        NoticeAction.payReduced,
        NoticeAction.challenge,
      ]);
      expect(schedule.deadlines.last.dueOn, d(2026, 12, 28));
    });

    test('a speeding notice asks for the driver within 28 days', () {
      final schedule = defaultNoticeSchedule(
        kind: NoticeKind.speedingNotice,
        issuedOn: d(2026, 12, 1),
        fullAmountMinor: 0,
      );
      expect(schedule.stages, isEmpty);
      expect(schedule.deadlines.single.action, NoticeAction.nameDriver);
      expect(schedule.deadlines.single.dueOn, d(2026, 12, 28));
    });

    test('a fixed penalty rises by half after 28 days', () {
      final schedule = defaultNoticeSchedule(
        kind: NoticeKind.fixedPenalty,
        issuedOn: d(2026, 12, 1),
        fullAmountMinor: 10000,
      );
      expect([for (final s in schedule.stages) s.amountMinor], [10000, 15000]);
    });

    test('dates printed on the letter win over the defaults', () {
      final schedule = defaultNoticeSchedule(
        kind: NoticeKind.councilPcn,
        issuedOn: d(2026, 12, 1),
        fullAmountMinor: 7000,
        reducedAmountMinor: 3500,
        letterStages: [
          NoticeStage(amountMinor: 7000, until: d(2026, 12, 29)),
          NoticeStage(amountMinor: 3500, until: d(2026, 12, 15)),
        ],
        letterDeadlines: [
          NoticeDeadline(
            action: NoticeAction.payReduced,
            dueOn: d(2026, 12, 15),
          ),
        ],
      );
      expect(
        [for (final s in schedule.stages) s.until],
        [
          d(2026, 12, 15),
          d(2026, 12, 29),
        ],
      );
      final reduced = schedule.deadlines.firstWhere(
        (x) => x.action == NoticeAction.payReduced,
      );
      expect(reduced.dueOn, d(2026, 12, 15));
      expect(reduced.fromLetter, isTrue);
      // Actions the letter does not date keep their default.
      expect(
        schedule.deadlines.map((x) => x.action),
        containsAll([NoticeAction.challenge, NoticeAction.pay]),
      );
    });

    test('a fee with a printed reduction and no date keeps it open', () {
      final schedule = defaultNoticeSchedule(
        kind: NoticeKind.other,
        issuedOn: d(2026, 12, 1),
        fullAmountMinor: 5000,
        reducedAmountMinor: 2500,
      );
      expect(schedule.stages.single.amountMinor, 2500);
      expect(schedule.deadlines, isEmpty);
    });
  });

  group('noticeOutlook', () {
    final schedule = defaultNoticeSchedule(
      kind: NoticeKind.councilPcn,
      issuedOn: d(2026, 12, 1),
      fullAmountMinor: 7000,
    );

    NoticeOutlook on(DateTime today) => noticeOutlook(
      stages: schedule.stages,
      deadlines: schedule.deadlines,
      today: today,
    );

    test('inside the reduced period, missing it costs the difference', () {
      final outlook = on(d(2026, 12, 10));
      expect(outlook.dueNowMinor, 3500);
      expect(outlook.priceHoldsUntil, d(2026, 12, 14));
      expect(outlook.nextAmountMinor, 7000);
      expect(outlook.missCostMinor, 3500);
      expect(outlook.nextDeadline!.action, NoticeAction.payReduced);
      expect(outlook.daysLeft, 4);
    });

    test('the last day of a stage still owes that stage', () {
      final outlook = on(d(2026, 12, 14));
      expect(outlook.dueNowMinor, 3500);
      expect(outlook.daysLeft, 0);
    });

    test('after the full period the increased charge is owed', () {
      final outlook = on(d(2027, 1, 5));
      expect(outlook.dueNowMinor, 10500);
      expect(outlook.priceHoldsUntil, isNull);
      expect(outlook.missCostMinor, isNull);
      expect(outlook.nextDeadline, isNull);
      expect(outlook.daysLeft, isNull);
    });

    test('a notice without stages still has a next deadline', () {
      final outlook = noticeOutlook(
        stages: const [],
        deadlines: [
          NoticeDeadline(
            action: NoticeAction.nameDriver,
            dueOn: d(2026, 12, 28),
          ),
        ],
        today: d(2026, 12, 21),
      );
      expect(outlook.dueNowMinor, isNull);
      expect(outlook.missCostMinor, isNull);
      expect(outlook.daysLeft, 7);
    });
  });

  test('reminders fall 7, 3 and 1 days before and on the day', () {
    final deadlines = [
      NoticeDeadline(action: NoticeAction.pay, dueOn: d(2026, 12, 28)),
    ];
    final days = [
      for (var day = 15; day <= 29; day++)
        if (remindersDue(
          deadlines: deadlines,
          today: d(2026, 12, day),
        ).isNotEmpty)
          day,
    ];
    expect(days, [21, 25, 27, 28]);
  });
}
