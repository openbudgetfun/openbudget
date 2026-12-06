import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/notices/notice_reminder.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;
import 'package:test/test.dart';

void main() {
  Notice notice({NoticeKind kind = NoticeKind.councilPcn, int full = 7000}) {
    final schedule = defaultNoticeSchedule(
      kind: kind,
      issuedOn: DateTime.utc(2026, 12),
      fullAmountMinor: full,
    );
    return Notice(
      entityId: UuidValue.fromString('0193a1b2-0000-7000-8000-000000000001'),
      kind: kind,
      issuer: 'Hackney Council',
      reference: 'HK1',
      currencyCode: 'GBP',
      fullAmountMinor: full,
      issuedOn: DateTime.utc(2026, 12),
      stages: schedule.stages,
      deadlines: schedule.deadlines,
    );
  }

  test('three days out it names the date, the amount and the cost of '
      'missing it', () {
    final message = NoticeReminder.compose(
      notice(),
      today: DateTime.utc(2026, 12, 11),
    )!;
    expect(
      message.subject,
      'Pay the reduced amount by Mon 14 Dec 2026: Hackney Council',
    );
    expect(message.text, contains('Pay the reduced amount in 3 days'));
    expect(message.text, contains('Due now: 35.00 GBP.'));
    expect(
      message.text,
      contains('it becomes 70.00 GBP: missing the date costs 35.00 GBP.'),
    );
    expect(message.text, contains('Reference: HK1.'));
    expect(message.text, contains('guidance, not legal advice'));
  });

  test('on a day without a reminder it stays quiet', () {
    expect(
      NoticeReminder.compose(notice(), today: DateTime.utc(2026, 12, 9)),
      isNull,
    );
  });

  test('a challenge reminder says paying ends the challenge', () {
    final message = NoticeReminder.compose(
      notice(),
      today: DateTime.utc(2026, 12, 21),
    )!;
    expect(message.subject, startsWith('Challenge or appeal by Mon 28 Dec'));
    expect(message.text, contains('Paying ends a challenge'));
  });

  test('a speeding notice warns about the Section 172 offence', () {
    final message = NoticeReminder.compose(
      notice(kind: NoticeKind.speedingNotice, full: 0),
      today: DateTime.utc(2026, 12, 27),
    )!;
    expect(message.text, contains('Return the Section 172 notice tomorrow'));
    expect(message.text, contains('6 penalty points'));
    expect(message.text, isNot(contains('Due now')));
  });
}
