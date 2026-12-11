import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/money_guide/money_guide_prompt.dart';
import 'package:openbudget_server/src/money_guide/search_knowledge.dart';
import 'package:openbudget_server/src/tax/tax_summary_service.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;
import 'package:test/test.dart';

void main() {
  group('company fiscal periods without a tax pack', () {
    final entity = Entity(
      ownerId: UuidValue.fromString('00000000-0000-0000-0000-000000000001'),
      name: 'Synthetic AE company',
      kind: EntityKind.company,
      countryCode: 'AE',
      baseCurrencyCode: 'AED',
      timeZone: 'Asia/Dubai',
      fiscalYearEndMonth: 12,
      fiscalYearEndDay: 31,
    );

    test('a calendar fiscal year starts January 1 in the entity time zone', () {
      expect(
        TaxSummaryService.currentPeriodFor(
          entity,
          now: DateTime.utc(2026, 12, 11),
        ),
        (
          startYear: 2026,
          label: '2026',
          start: DateTime.utc(2026),
          lastDay: DateTime.utc(2026, 12, 31),
        ),
      );
      expect(
        TaxSummaryService.startYearFor(
          entity,
          now: DateTime.utc(2026, 12, 31, 20),
        ),
        2027,
      );
    });

    test('a June 30 closing day belongs to the year ending on that day', () {
      final juneClose = entity.copyWith(
        fiscalYearEndMonth: 6,
        fiscalYearEndDay: 30,
      );
      expect(
        TaxSummaryService.currentPeriodFor(
          juneClose,
          now: DateTime.utc(2026, 6, 30),
        ),
        (
          startYear: 2025,
          label: '2025/26',
          start: DateTime.utc(2025, 7),
          lastDay: DateTime.utc(2026, 6, 30),
        ),
      );
    });

    test('a February 29 year-end uses the last day of each February', () {
      final februaryClose = entity.copyWith(
        fiscalYearEndMonth: 2,
        fiscalYearEndDay: 29,
      );
      expect(
        TaxSummaryService.currentPeriodFor(
          februaryClose,
          now: DateTime.utc(2024, 2, 29),
        ),
        (
          startYear: 2023,
          label: '2023/24',
          start: DateTime.utc(2023, 3),
          lastDay: DateTime.utc(2024, 2, 29),
        ),
      );
      expect(
        TaxSummaryService.currentPeriodFor(
          februaryClose,
          now: DateTime.utc(2024, 3),
        ),
        (
          startYear: 2024,
          label: '2024/25',
          start: DateTime.utc(2024, 3),
          lastDay: DateTime.utc(2025, 2, 28),
        ),
      );
    });

    test('the brief and default UAE VAT search include the 2026 card', () {
      final now = DateTime.utc(2026, 12, 11);
      final previous = TaxSummaryService.clock;
      TaxSummaryService.clock = () => now;
      addTearDown(() => TaxSummaryService.clock = previous);

      const id = 'ae-vat-output-input-reconciliation';
      const query = 'UAE VAT';
      expect(
        MoneyGuidePrompt.brief(entity: entity, now: now),
        contains('- $id:'),
      );

      final defaultYear = searchKnowledgeResult(
        entity: entity,
        args: {'query': query},
      );
      final explicitYear = searchKnowledgeResult(
        entity: entity,
        args: {'query': query, 'taxYear': 2026},
      );
      expect(defaultYear, explicitYear);
      expect(defaultYear['cards'], contains(containsPair('citeAs', id)));
    });
  });

  group('TaxSummaryService.startYearFor', () {
    test('matches a far-east local date across the GB tax-year boundary', () {
      final entity = Entity(
        ownerId: UuidValue.fromString('00000000-0000-0000-0000-000000000001'),
        name: 'Test',
        kind: EntityKind.individual,
        countryCode: 'GB',
        baseCurrencyCode: 'GBP',
        timeZone: 'Asia/Tokyo',
        fiscalYearEndMonth: 12,
        fiscalYearEndDay: 30,
      );

      // UTC 2026-04-05 20:00 is 2026-04-06 05:00 in Tokyo, i.e. the first
      // day of the GB tax year starting 2026, while the UTC date is still
      // the previous day.
      final now = DateTime.utc(2026, 4, 5, 20);
      expect(TaxSummaryService.startYearFor(entity, now: now), 2026);
    });

    test('a non-pack country falls back to the calendar year', () {
      final entity = Entity(
        ownerId: UuidValue.fromString('00000000-0000-0000-0000-000000000001'),
        name: 'Test',
        kind: EntityKind.individual,
        countryCode: 'KE',
        baseCurrencyCode: 'KES',
        timeZone: 'Africa/Nairobi',
        fiscalYearEndMonth: 12,
        fiscalYearEndDay: 30,
      );
      final now = DateTime.utc(2026, 7);
      expect(TaxSummaryService.startYearFor(entity, now: now), 2026);
    });
  });

  group('TaxSummaryService.currentYearLastDayFor', () {
    test('KE entity pinned to 2026-07-01 gives 2026-12-31', () {
      final previous = TaxSummaryService.clock;
      TaxSummaryService.clock = () => DateTime.utc(2026, 7);
      try {
        final entity = Entity(
          ownerId: UuidValue.fromString(
            '00000000-0000-0000-0000-000000000001',
          ),
          name: 'Test',
          kind: EntityKind.individual,
          countryCode: 'KE',
          baseCurrencyCode: 'KES',
          timeZone: 'Africa/Nairobi',
          fiscalYearEndMonth: 12,
          fiscalYearEndDay: 30,
        );
        expect(
          TaxSummaryService.currentYearLastDayFor(entity),
          DateTime.utc(2026, 12, 31),
        );
      } finally {
        TaxSummaryService.clock = previous;
      }
    });

    test('GB individual pinned to 2026-07-01 gives 2027-04-05', () {
      final previous = TaxSummaryService.clock;
      TaxSummaryService.clock = () => DateTime.utc(2026, 7);
      try {
        final entity = Entity(
          ownerId: UuidValue.fromString(
            '00000000-0000-0000-0000-000000000001',
          ),
          name: 'Test',
          kind: EntityKind.individual,
          countryCode: 'GB',
          baseCurrencyCode: 'GBP',
          timeZone: 'Europe/London',
          fiscalYearEndMonth: 4,
          fiscalYearEndDay: 5,
        );
        expect(
          TaxSummaryService.currentYearLastDayFor(entity),
          DateTime.utc(2027, 4, 5),
        );
      } finally {
        TaxSummaryService.clock = previous;
      }
    });
  });
}
