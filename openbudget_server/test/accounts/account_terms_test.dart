
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/accounts/account_endpoint.dart';
import 'package:openbudget_server/src/accounts/account_product_rules.dart';
import 'package:openbudget_server/src/accounts/account_service.dart';
import 'package:openbudget_server/src/accounts/account_terms_service.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/fx_rates/fx_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/generated/transactions/transaction.dart'
    as model;
import 'package:openbudget_server/src/transactions/transaction_writer.dart';
import 'package:serverpod/serverpod.dart';
import 'package:test/test.dart';

import '../support/budget_test_book.dart';
import '../support/pg_test_server.dart';

/// Products, terms and charges: the facts that make a card a store card and
/// a loan a PCP, and the fees added to them.
void main() {
  group('AccountProductRules', () {
    test('every product belongs to one kind with the Rust mapping', () {
      // Mirrors `Product::kind` in openbudget_kit/crates/debt.
      const expected = {
        AccountProduct.current: AccountKind.checking,
        AccountProduct.savings: AccountKind.savings,
        AccountProduct.cash: AccountKind.cash,
        AccountProduct.creditCard: AccountKind.creditCard,
        AccountProduct.storeCard: AccountKind.creditCard,
        AccountProduct.chargeCard: AccountKind.creditCard,
        AccountProduct.buyNowPayLater: AccountKind.creditCard,
        AccountProduct.lineOfCredit: AccountKind.creditCard,
        AccountProduct.personalLoan: AccountKind.loan,
        AccountProduct.autoLoan: AccountKind.loan,
        AccountProduct.hirePurchase: AccountKind.loan,
        AccountProduct.personalContractPurchase: AccountKind.loan,
        AccountProduct.vehicleLease: AccountKind.loan,
        AccountProduct.retailFinance: AccountKind.loan,
        AccountProduct.studentLoan: AccountKind.loan,
        AccountProduct.mortgage: AccountKind.mortgage,
        AccountProduct.familyLoan: AccountKind.loan,
        AccountProduct.otherDebt: AccountKind.otherLiability,
      };
      expect(expected.keys, containsAll(AccountProduct.values));
      for (final product in AccountProduct.values) {
        expect(product.kind, expected[product], reason: product.name);
      }
    });

    test('validation checks the product against the kind and the ranges', () {
      AccountTermsInput pcp({
        int? rateBps = 990,
        int? annualDistance,
        DistanceUnit? unit,
        int? promoRateBps,
        bool deferred = false,
        int? paymentDay,
      }) => AccountTermsInput(
        product: AccountProduct.personalContractPurchase,
        lender: '  Black Horse  ',
        rateBps: rateBps,
        annualDistance: annualDistance,
        distanceUnit: unit,
        promoRateBps: promoRateBps,
        deferredInterest: deferred,
        minimumPlusInterest: false,
        paymentDay: paymentDay,
      );

      final checked = AccountTermsService.validate(AccountKind.loan, pcp());
      expect(checked.lender, 'Black Horse');
      expect(
        () => AccountTermsService.validate(AccountKind.creditCard, pcp()),
        throwsA(isA<ValidationException>()),
      );
      for (final bad in [
        pcp(rateBps: -1),
        pcp(rateBps: 1000000),
        pcp(annualDistance: 8000),
        pcp(deferred: true),
        pcp(paymentDay: 32),
      ]) {
        expect(
          () => AccountTermsService.validate(AccountKind.loan, bad),
          throwsA(isA<ValidationException>()),
        );
      }
      expect(
        AccountTermsService.validate(
          AccountKind.loan,
          pcp(annualDistance: 8000, unit: DistanceUnit.miles),
        ).annualDistance,
        8000,
      );
    });
  });

  group('with a database', () {
    late PgTestServer server;
    late BudgetTestBook book;
    late AccountEndpoint endpoint;
    late List<(ChangeScope, UuidValue?)> events;
    var serverStarted = false;

    setUpAll(() async {
      server = await PgTestServer.start();
      serverStarted = true;
    });

    tearDownAll(() async {
      if (serverStarted) await server.stop();
    });

    setUp(() async {
      events = [];
      Future<void> record(
        Session session,
        UuidValue entityId,
        ChangeScope scope, {
        int? month,
        UuidValue? accountId,
      }) async => events.add((scope, accountId));

      AccountService.debugPublisher = record;
      AccountTermsService.debugPublisher = record;
      TransactionWriter.debugPublisher = record;
      FxService.configure(
        apiKey: null,
        baseUrl: null,
        backfillScheduler: (_, _) async {},
      );
      await server.clearRates();
      book = await BudgetTestBook.create(server.anonymousSession());
      endpoint = AccountEndpoint();
      addTearDown(book.expectBalancesConsistent);
    });

    tearDown(() {
      AccountService.resetForTests();
      AccountTermsService.resetForTests();
      TransactionWriter.resetForTests();
      FxService.resetForTests();
    });

    DateTime today() => EntityClock.today(book.entity);

    AccountTermsInput pcpTerms() => AccountTermsInput(
      product: AccountProduct.personalContractPurchase,
      lender: 'Black Horse',
      rateBps: 990,
      scheduledPaymentMinor: 28900,
      termMonths: 48,
      finalPaymentMinor: 745000,
      distanceUnit: DistanceUnit.miles,
      annualDistance: 8000,
      excessDistanceMilliMinor: 8000,
      deferredInterest: false,
      minimumPlusInterest: false,
    );

    test('an account is created with its terms in one write', () async {
      final account = await endpoint.create(
        book.session,
        book.entity.id!,
        'Golf',
        AccountKind.loan,
        book.entity.baseCurrencyCode,
        openingBalanceMinor: -1650000,
        openingDate: today(),
        terms: pcpTerms(),
      );
      final terms = await endpoint.getTerms(book.session, account.id!);
      expect(terms, isNotNull);
      expect(terms!.product, AccountProduct.personalContractPurchase);
      expect(terms.finalPaymentMinor, 745000);
      expect(terms.excessDistanceMilliMinor, 8000);
      expect(account.balanceMinor, -1650000);
      expect(
        await endpoint.listTerms(book.session, book.entity.id!),
        hasLength(1),
      );
    });

    test('creating with a product of another kind writes nothing', () async {
      await expectLater(
        endpoint.create(
          book.session,
          book.entity.id!,
          'Golf',
          AccountKind.creditCard,
          book.entity.baseCurrencyCode,
          terms: pcpTerms(),
        ),
        throwsA(isA<ValidationException>()),
      );
      expect(
        await Account.db.count(
          book.session,
          where: (t) => t.entityId.equals(book.entity.id),
        ),
        0,
      );
    });

    test('setting terms replaces them and publishes the account', () async {
      final account = await book.addAccount(
        name: 'Barclaycard',
        kind: AccountKind.creditCard,
      );
      await endpoint.setTerms(
        book.session,
        account.id!,
        AccountTermsInput(
          product: AccountProduct.creditCard,
          creditLimitMinor: 500000,
          rateBps: 2490,
          deferredInterest: false,
          minimumPlusInterest: true,
          minimumPercentBps: 100,
          minimumFloorMinor: 2500,
        ),
      );
      final changed = await endpoint.setTerms(
        book.session,
        account.id!,
        AccountTermsInput(
          product: AccountProduct.storeCard,
          creditLimitMinor: 750000,
          deferredInterest: false,
          minimumPlusInterest: false,
        ),
      );
      expect(changed.product, AccountProduct.storeCard);
      expect(changed.creditLimitMinor, 750000);
      expect(changed.rateBps, isNull);
      expect(
        await AccountTerms.db.count(
          book.session,
          where: (t) => t.accountId.equals(account.id),
        ),
        1,
      );
      expect(events, contains((ChangeScope.accounts, account.id)));

      await endpoint.clearTerms(book.session, account.id!);
      expect(await endpoint.getTerms(book.session, account.id!), isNull);
    });

    test('another owner can neither read nor write terms', () async {
      final account = await book.addAccount(kind: AccountKind.loan);
      final stranger = await BudgetTestBook.create(server.anonymousSession());
      await expectLater(
        endpoint.setTerms(stranger.session, account.id!, pcpTerms()),
        throwsA(anything),
      );
      await expectLater(
        endpoint.getTerms(stranger.session, account.id!),
        throwsA(anything),
      );
    });

    test('a charge adds to what is owed and its delete reverses it', () async {
      final account = await book.addAccount(
        name: 'Golf',
        kind: AccountKind.loan,
        onBudget: false,
      );
      final charge = await endpoint.addCharge(
        book.session,
        account.id!,
        AccountChargeKind.missedPayment,
        1200,
        today(),
        memo: 'October payment bounced',
      );
      expect(charge.amountMinor, 1200);
      expect(charge.description, 'Missed payment fee');
      expect(
        (await Account.db.findById(book.session, account.id!))!.balanceMinor,
        -1200,
      );

      await endpoint.addCharge(
        book.session,
        account.id!,
        AccountChargeKind.damage,
        35000,
        today().subtract(const Duration(days: 3)),
      );
      final charges = await endpoint.listCharges(book.session, account.id!);
      expect(charges.map((c) => c.kind), [
        AccountChargeKind.missedPayment,
        AccountChargeKind.damage,
      ]);

      await endpoint.deleteCharge(book.session, charge.id);
      expect(
        await endpoint.listCharges(book.session, account.id!),
        hasLength(1),
      );
      final rows = await model.Transaction.db.find(
        book.session,
        where: (t) => t.accountId.equals(account.id),
      );
      expect(rows.map((row) => row.amountMinor), [-35000]);
      expect(
        (await Account.db.findById(book.session, account.id!))!.balanceMinor,
        -35000,
      );
    });

    test('a charge must be a positive amount', () async {
      final account = await book.addAccount(kind: AccountKind.creditCard);
      for (final amount in [0, -5, maxSafeMinor + 1]) {
        await expectLater(
          endpoint.addCharge(
            book.session,
            account.id!,
            AccountChargeKind.latePayment,
            amount,
            today(),
          ),
          throwsA(isA<ValidationException>()),
        );
      }
    });
  });
}
