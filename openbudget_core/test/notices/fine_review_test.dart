import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

DateTime d(int year, int month, int day) => DateTime.utc(year, month, day);

FeePayment pay(DateTime date, int minor, String text, {String c = 'GBP'}) =>
    (date: date, amountMinor: minor, currencyCode: c, text: text);

void main() {
  group('classifyFeeText', () {
    test('reads council, private, police, court and bank wording', () {
      expect(classifyFeeText('LB CAMDEN PCN PAYMENT'), NoticeKind.councilPcn);
      expect(
        classifyFeeText('TfL Congestion  Charge penalty'),
        NoticeKind.councilPcn,
      );
      expect(
        classifyFeeText('PARKINGEYE LTD'),
        NoticeKind.privateParkingCharge,
      );
      expect(
        classifyFeeText('Euro Car Parks'),
        NoticeKind.privateParkingCharge,
      );
      expect(classifyFeeText('Fixed Penalty Office'), NoticeKind.fixedPenalty);
      expect(classifyFeeText('HMCTS FINES'), NoticeKind.courtFine);
      expect(
        classifyFeeText('UNARRANGED OVERDRAFT INTEREST'),
        NoticeKind.overdraftCharge,
      );
      expect(classifyFeeText('LATE PAYMENT FEE'), NoticeKind.latePaymentFee);
      expect(classifyFeeText('Refused payment fee'), NoticeKind.bankCharge);
      expect(classifyFeeText('Returned direct debit'), NoticeKind.bankCharge);
    });

    test('leaves ordinary spending alone', () {
      expect(classifyFeeText('TESCO STORES'), isNull);
      expect(classifyFeeText('NCP car park ticket'), isNull);
      expect(classifyFeeText('Council tax'), isNull);
    });
  });

  group('reviewFinesAndFees', () {
    final from = d(2025, 12, 1);
    final to = d(2026, 11, 30);

    test('adds up what each kind cost and what on-time action could keep', () {
      final reviews = reviewFinesAndFees(
        payments: [
          pay(d(2026, 2, 3), 7000, 'LB HACKNEY PCN'),
          pay(d(2026, 5, 9), 10000, 'PARKINGEYE LTD'),
          pay(d(2026, 6, 1), 1200, 'LATE PAYMENT FEE'),
          pay(d(2026, 7, 1), 1200, 'LATE PAYMENT FEE'),
          pay(d(2026, 8, 1), 2345, 'OVERDRAFT INTEREST'),
          pay(d(2026, 8, 2), 500, 'TESCO'),
          // Outside the window.
          pay(d(2025, 11, 30), 7000, 'PCN'),
        ],
        notices: const [],
        from: from,
        to: to,
      );
      final gbp = reviews.single;
      expect(gbp.currencyCode, 'GBP');
      expect(gbp.spentMinor, 7000 + 10000 + 2400 + 2345);
      expect(gbp.lines[NoticeKind.councilPcn]!.savingUpToMinor, 3500);
      expect(gbp.lines[NoticeKind.privateParkingCharge]!.savingUpToMinor, 4000);
      expect(gbp.lines[NoticeKind.latePaymentFee]!.count, 2);
      expect(gbp.lines[NoticeKind.latePaymentFee]!.savingUpToMinor, 2400);
      expect(gbp.lines[NoticeKind.overdraftCharge]!.savingUpToMinor, isNull);
      expect(gbp.couldHaveSavedUpToMinor, 3500 + 4000 + 2400);
      expect(gbp.monthlyUpToMinor(12), 9900 ~/ 12);
      expect(gbp.hasSavedMinor, 0);
    });

    test('keeps currencies apart and rounds savings down', () {
      final reviews = reviewFinesAndFees(
        payments: [
          pay(d(2026, 3, 1), 7001, 'PCN'),
          pay(d(2026, 3, 2), 5000, 'Late fee', c: 'EUR'),
        ],
        notices: const [],
        from: from,
        to: to,
      );
      expect(reviews.map((r) => r.currencyCode), ['EUR', 'GBP']);
      expect(reviews.last.couldHaveSavedUpToMinor, 3500);
      expect(reviews.first.couldHaveSavedUpToMinor, 5000);
    });

    test('a tracked notice counts what it kept and is not a missed saving', () {
      final reviews = reviewFinesAndFees(
        payments: [pay(d(2026, 3, 10), 3500, 'LB HACKNEY PCN')],
        notices: [
          (
            kind: NoticeKind.councilPcn,
            status: NoticeStatus.paid,
            currencyCode: 'GBP',
            fullAmountMinor: 7000,
            paidMinor: 3500,
            issuedOn: d(2026, 3, 1),
            paidOn: d(2026, 3, 10),
          ),
          (
            kind: NoticeKind.privateParkingCharge,
            status: NoticeStatus.cancelled,
            currencyCode: 'GBP',
            fullAmountMinor: 10000,
            paidMinor: null,
            issuedOn: d(2026, 4, 1),
            paidOn: null,
          ),
          (
            kind: NoticeKind.councilPcn,
            status: NoticeStatus.open,
            currencyCode: 'GBP',
            fullAmountMinor: 7000,
            paidMinor: null,
            issuedOn: d(2026, 11, 1),
            paidOn: null,
          ),
        ],
        from: from,
        to: to,
      );
      final gbp = reviews.single;
      expect(gbp.spentMinor, 3500);
      expect(gbp.couldHaveSavedUpToMinor, 0);
      expect(gbp.hasSavedMinor, 3500 + 10000);
    });
  });
}
