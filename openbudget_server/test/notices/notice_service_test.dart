import 'dart:convert';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/generated/transactions/transaction.dart'
    as model;
import 'package:openbudget_server/src/notices/notice_endpoint.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;
import 'package:test/test.dart';

import '../support/budget_test_book.dart';
import '../support/pg_test_server.dart';

void main() {
  late PgTestServer server;
  var serverStarted = false;
  final endpoint = NoticeEndpoint();

  setUpAll(() async {
    server = await PgTestServer.start();
    serverStarted = true;
  });

  tearDownAll(() async {
    if (serverStarted) await server.stop();
  });

  Future<BudgetTestBook> newBook() async {
    final session = server.anonymousSession();
    addTearDown(session.close);
    return BudgetTestBook.create(session);
  }

  NoticeDraft pcn({
    DateTime? issuedOn,
    List<NoticeDeadline> deadlines = const [],
    String currencyCode = 'GBP',
    String? reference = 'HK12345678',
    String issuer = 'London Borough of Hackney',
  }) => NoticeDraft(
    kind: NoticeKind.councilPcn,
    issuer: issuer,
    reference: reference,
    currencyCode: currencyCode,
    fullAmountMinor: 8000,
    reducedAmountMinor: 4000,
    issuedOn: issuedOn ?? DateTime.utc(2026, 12),
    stages: const [],
    deadlines: deadlines,
  );

  group('Given a tracked council PCN', () {
    test('when created then the default stages and deadlines are filled and '
        'printed dates win', () async {
      final book = await newBook();
      final notice = await endpoint.create(
        book.session,
        book.entity.id!,
        pcn(
          deadlines: [
            NoticeDeadline(
              action: NoticeAction.payReduced,
              dueOn: DateTime.utc(2026, 12, 15),
            ),
          ],
        ),
      );
      expect(notice.status, NoticeStatus.open);
      expect(notice.remindByEmail, isTrue);
      expect(
        [for (final s in notice.stages) s.amountMinor],
        [
          4000,
          8000,
          12000,
        ],
      );
      final reduced = notice.deadlines.firstWhere(
        (d) => d.action == NoticeAction.payReduced,
      );
      expect(reduced.dueOn, DateTime.utc(2026, 12, 15));
      expect(reduced.fromLetter, isTrue);

      final listed = await endpoint.list(book.session, book.entity.id!);
      expect(listed.single.id, notice.id);
      // Stages and deadlines survive the JSON column.
      expect(listed.single.deadlines.length, notice.deadlines.length);
    });

    test('when the same letter is read again then the tracked notice is '
        'updated, not repeated', () async {
      final book = await newBook();
      final first = await endpoint.create(book.session, book.entity.id!, pcn());
      await endpoint.update(book.session, first.id!, remindByEmail: false);
      final again = await endpoint.create(
        book.session,
        book.entity.id!,
        pcn().copyWith(
          reference: ' hk12345678 ',
          steps: ['Pay online with the PCN number.'],
        ),
      );
      expect(again.id, first.id);
      expect(again.steps, ['Pay online with the PCN number.']);
      expect(again.remindByEmail, isFalse);

      // Without a reference, the issuer and date of notice match.
      final unreferenced = pcn(reference: null, issuer: 'Camden Council');
      final a = await endpoint.create(
        book.session,
        book.entity.id!,
        unreferenced,
      );
      final b = await endpoint.create(
        book.session,
        book.entity.id!,
        unreferenced,
      );
      expect(b.id, a.id);
      final c = await endpoint.create(
        book.session,
        book.entity.id!,
        unreferenced.copyWith(issuedOn: DateTime.utc(2026, 12, 2)),
      );
      expect(c.id, isNot(a.id));
      expect(await endpoint.list(book.session, book.entity.id!), hasLength(3));
    });

    test('when the letter gives steps then they are kept trimmed and too '
        'many are refused', () async {
      final book = await newBook();
      final notice = await endpoint.create(
        book.session,
        book.entity.id!,
        pcn().copyWith(
          steps: ['  Pay online with the PCN number.  ', 'Keep the receipt.'],
        ),
      );
      expect(notice.steps, [
        'Pay online with the PCN number.',
        'Keep the receipt.',
      ]);
      await expectLater(
        endpoint.create(
          book.session,
          book.entity.id!,
          pcn().copyWith(steps: List.filled(9, 'A step.')),
        ),
        throwsA(isA<ValidationException>()),
      );
    });

    test('when paid at the reduced amount then it leaves the open list and '
        'counts as kept', () async {
      final book = await newBook();
      final today = EntityClock.today(book.entity);
      final issued = DateTime.utc(today.year, today.month, today.day - 20);
      final notice = await endpoint.create(
        book.session,
        book.entity.id!,
        pcn(issuedOn: issued),
      );
      await expectLater(
        endpoint.update(book.session, notice.id!, status: NoticeStatus.paid),
        throwsA(isA<ValidationException>()),
      );
      await endpoint.update(
        book.session,
        notice.id!,
        status: NoticeStatus.paid,
        paidMinor: 4000,
        paidOn: DateTime.utc(today.year, today.month, today.day - 15),
      );
      expect(await endpoint.list(book.session, book.entity.id!), isEmpty);
      final all = await endpoint.list(
        book.session,
        book.entity.id!,
        includeClosed: true,
      );
      expect(all.single.paidMinor, 4000);

      final review = await endpoint.review(book.session, book.entity.id!);
      expect(review.currencies.single.hasSavedMinor, 4000);
    });

    test('when the input is not a calendar date, an unknown currency or a '
        'negative amount then it is refused', () async {
      final book = await newBook();
      await expectLater(
        endpoint.create(
          book.session,
          book.entity.id!,
          pcn(issuedOn: DateTime.utc(2026, 12, 1, 9)),
        ),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        endpoint.create(
          book.session,
          book.entity.id!,
          pcn(currencyCode: 'XXX'),
        ),
        throwsA(isA<ValidationException>()),
      );
      await expectLater(
        endpoint.create(
          book.session,
          book.entity.id!,
          pcn().copyWith(fullAmountMinor: -1),
        ),
        throwsA(isA<ValidationException>()),
      );
    });

    test('when another person asks then the notice is not theirs', () async {
      final owner = await newBook();
      final notice = await endpoint.create(
        owner.session,
        owner.entity.id!,
        pcn(),
      );
      final stranger = await newBook();
      await expectLater(
        endpoint.list(stranger.session, owner.entity.id!),
        throwsA(isA<ForbiddenException>()),
      );
      await expectLater(
        endpoint.delete(stranger.session, notice.id!),
        throwsA(isA<ForbiddenException>()),
      );
    });
  });

  group('Given past payments', () {
    Future<void> seed(
      BudgetTestBook book,
      Account account,
      DateTime date,
      int amountMinor,
      String description,
    ) async {
      await model.Transaction.db.insertRow(
        book.session,
        model.Transaction(
          id: const Uuid().v7obj(),
          entityId: book.entity.id!,
          accountId: account.id!,
          date: date,
          amountMinor: amountMinor,
          baseAmountMinor: amountMinor,
          fxRate: '1',
          fxRateDate: date,
          fxRateSource: FxRateSource.identity,
          description: description,
        ),
      );
    }

    test('when reviewed then fines and fees are totalled per currency with '
        'their ceilings', () async {
      final book = await newBook();
      final gbp = await book.addAccount();
      final eur = await book.addAccount(name: 'Euro', currencyCode: 'EUR');
      final today = EntityClock.today(book.entity);
      DateTime ago(int days) =>
          DateTime.utc(today.year, today.month, today.day - days);
      await seed(book, gbp, ago(30), -7000, 'LB HACKNEY PCN');
      await seed(book, gbp, ago(60), -1200, 'LATE PAYMENT FEE');
      await seed(book, gbp, ago(61), -1999, 'OVERDRAFT INTEREST');
      await seed(book, gbp, ago(62), -5000, 'TESCO STORES');
      await seed(book, eur, ago(10), -2500, 'Late fee');
      // Older than the window and money coming in are ignored.
      await seed(book, gbp, ago(400), -7000, 'PCN');
      await seed(book, gbp, ago(5), 7000, 'PCN refund');

      final review = await endpoint.review(book.session, book.entity.id!);
      expect(review.months, 12);
      expect(review.to, today);
      expect(review.currencies.map((c) => c.currencyCode), ['EUR', 'GBP']);
      final pounds = review.currencies.last;
      expect(pounds.spentMinor, 7000 + 1200 + 1999);
      expect(pounds.couldHaveSavedUpToMinor, 3500 + 1200);
      expect(pounds.monthlyUpToMinor, 4700 ~/ 12);
      final overdraft = pounds.lines.firstWhere(
        (l) => l.kind == NoticeKind.overdraftCharge,
      );
      expect(overdraft.savingUpToMinor, isNull);
      expect(review.currencies.first.couldHaveSavedUpToMinor, 2500);
      expect(review.assumptions, isNotEmpty);

      await expectLater(
        endpoint.review(book.session, book.entity.id!, months: 0),
        throwsA(isA<ValidationException>()),
      );
    });

    test('when the Money guide asks then the tools return the notices and '
        'the review with guidance', () async {
      final book = await newBook();
      final today = EntityClock.today(book.entity);
      await endpoint.create(
        book.session,
        book.entity.id!,
        pcn(issuedOn: DateTime.utc(today.year, today.month, today.day - 3)),
      );
      const registry = AgentToolRegistry();
      final context = AgentToolContext(
        session: book.session,
        userId: book.userId,
        canPropose: false,
        entityId: book.entity.id,
      );
      final listed = jsonDecode(
        await registry.call(context, 'list_notices', {
          'entityId': book.entity.id.toString(),
        }),
      ) as Map<String, Object?>;
      final notice = (listed['notices']! as List).single as Map;
      expect(notice['dueNow'], '40.00 GBP');
      expect(notice['missingThatDateCosts'], '40.00 GBP');
      expect(notice['stepsReadFromLetter'], isEmpty);
      expect(listed['guidance'], isA<Map<String, Object?>>());

      final reviewed = jsonDecode(
        await registry.call(context, 'review_fines_and_fees', {
          'entityId': book.entity.id.toString(),
          'months': 6,
        }),
      ) as Map<String, Object?>;
      expect(reviewed['months'], 6);
      expect(reviewed['assumptions'], isNotEmpty);

      final stranger = await newBook();
      final refused = jsonDecode(
        await registry.call(
          AgentToolContext(
            session: stranger.session,
            userId: stranger.userId,
            canPropose: false,
            entityId: stranger.entity.id,
          ),
          'list_notices',
          {'entityId': book.entity.id.toString()},
        ),
      ) as Map<String, Object?>;
      expect(refused['error'], isNotNull);
    });
  });
}
