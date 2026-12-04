import 'package:meta/meta.dart';
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/accounts/account_product_rules.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/entities/entity_realtime_notifier.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/transactions/transaction_writer.dart';
import 'package:serverpod/serverpod.dart';

/// Owns each account's product and agreed terms.
///
/// One row per account at most. Every read and write crosses
/// [EntityAccess]; a write locks the account first, so it orders with
/// balance writes on the same account.
abstract final class AccountTermsService {
  /// The highest rate accepted, in basis points (9,999.99%), which covers
  /// short-term lending's four-figure APRs.
  static const maxRateBps = 999999;

  /// The longest agreement accepted, in months.
  static const maxTermMonths = 600;

  /// The longest lender name accepted.
  static const maxLenderLength = 120;

  static EntityChangePublisher _publisher = EntityRealtimeNotifier.notify;

  @visibleForTesting
  static EntityChangePublisher get debugPublisher => _publisher;

  @visibleForTesting
  static set debugPublisher(EntityChangePublisher publisher) {
    _publisher = publisher;
  }

  @visibleForTesting
  static void resetForTests() {
    _publisher = EntityRealtimeNotifier.notify;
  }

  /// The terms stored for one owned account, if any.
  static Future<AccountTerms?> get(
    Session session,
    UuidValue accountId,
  ) async {
    final account = await _owned(session, accountId);
    return AccountTerms.db.findFirstRow(
      session,
      where: (t) => t.accountId.equals(account.id),
    );
  }

  /// The terms of every account of one owned entity, for its lists and its
  /// payoff plan.
  static Future<List<AccountTerms>> listForEntity(
    Session session,
    UuidValue entityId,
  ) async {
    await EntityAccess.requireOwned(session, entityId);
    final accounts = await Account.db.find(
      session,
      where: (t) => t.entityId.equals(entityId),
    );
    if (accounts.isEmpty) return const [];
    return AccountTerms.db.find(
      session,
      where: (t) => t.accountId.inSet({for (final a in accounts) a.id!}),
      orderBy: (t) => t.accountId,
    );
  }

  /// Stores [input] as the account's terms, replacing any stored before.
  static Future<AccountTerms> set(
    Session session,
    UuidValue accountId,
    AccountTermsInput input,
  ) async {
    final (terms, entityId) = await TransactionWriter.inTransaction(
      session,
      (tx) async {
        final account = await _lockWritable(session, accountId, tx);
        final terms = await setInTransaction(session, tx, account, input);
        return (terms, account.entityId);
      },
    );
    await _publisher(
      session,
      entityId,
      ChangeScope.accounts,
      accountId: accountId,
    );
    return terms;
  }

  /// Stores terms inside the caller's transaction, after the caller has
  /// locked [account]. The caller publishes the change after commit.
  static Future<AccountTerms> setInTransaction(
    Session session,
    Transaction tx,
    Account account,
    AccountTermsInput input,
  ) async {
    final checked = validate(account.kind, input);
    final now = DateTime.now().toUtc();
    final existing = await AccountTerms.db.findFirstRow(
      session,
      where: (t) => t.accountId.equals(account.id),
      transaction: tx,
    );
    final row = _row(account.id!, checked, now);
    if (existing == null) {
      return AccountTerms.db.insertRow(session, row, transaction: tx);
    }
    return AccountTerms.db.updateRow(
      session,
      row.copyWith(id: existing.id, createdAt: existing.createdAt),
      transaction: tx,
    );
  }

  /// Removes the account's terms. The account keeps its kind.
  static Future<void> clear(Session session, UuidValue accountId) async {
    final entityId = await TransactionWriter.inTransaction(session, (
      tx,
    ) async {
      final account = await _lockWritable(session, accountId, tx);
      await AccountTerms.db.deleteWhere(
        session,
        where: (t) => t.accountId.equals(accountId),
        transaction: tx,
      );
      return account.entityId;
    });
    await _publisher(
      session,
      entityId,
      ChangeScope.accounts,
      accountId: accountId,
    );
  }

  /// Checks [input] against an account of [kind] and returns it normalised:
  /// a trimmed lender, and nothing a product cannot have.
  static AccountTermsInput validate(AccountKind kind, AccountTermsInput input) {
    final product = input.product;
    if (product.kind != kind) {
      throw ValidationException(
        message:
            'A ${product.label} belongs to a ${product.kind.name} account, '
            'not a ${kind.name} account',
      );
    }
    final lender = input.lender?.trim();
    if (lender != null && lender.length > maxLenderLength) {
      throw ValidationException(message: 'lender is too long');
    }
    _range(input.rateBps, 0, maxRateBps, 'rateBps');
    _range(input.promoRateBps, 0, maxRateBps, 'promoRateBps');
    _range(input.minimumPercentBps, 0, 10000, 'minimumPercentBps');
    _range(input.paymentDay, 1, 31, 'paymentDay');
    _range(input.statementDay, 1, 31, 'statementDay');
    _range(input.termMonths, 1, maxTermMonths, 'termMonths');
    _range(input.annualDistance, 1, 1000000, 'annualDistance');
    for (final (value, name) in [
      (input.creditLimitMinor, 'creditLimitMinor'),
      (input.minimumFloorMinor, 'minimumFloorMinor'),
      (input.scheduledPaymentMinor, 'scheduledPaymentMinor'),
      (input.principalMinor, 'principalMinor'),
      (input.depositMinor, 'depositMinor'),
      (input.finalPaymentMinor, 'finalPaymentMinor'),
      (input.excessDistanceMilliMinor, 'excessDistanceMilliMinor'),
      (input.distanceAtStart, 'distanceAtStart'),
      (input.distanceNow, 'distanceNow'),
    ]) {
      _range(value, 0, maxSafeMinor, name);
    }
    for (final (date, name) in [
      (input.promoEndsOn, 'promoEndsOn'),
      (input.firstPaymentOn, 'firstPaymentOn'),
      (input.distanceNowOn, 'distanceNowOn'),
    ]) {
      if (date != null && (!isCivilDate(date) || date.year < 1900)) {
        throw ValidationException(message: '$name must be a UTC calendar date');
      }
    }
    if (input.promoEndsOn != null && input.promoRateBps == null) {
      throw ValidationException(
        message: 'A promotion end date needs a promotional rate',
      );
    }
    if (input.deferredInterest && input.promoRateBps == null) {
      throw ValidationException(
        message: 'Deferred interest needs a promotional rate',
      );
    }
    final distances = [
      input.annualDistance,
      input.excessDistanceMilliMinor,
      input.distanceAtStart,
      input.distanceNow,
    ].any((value) => value != null);
    if (distances && input.distanceUnit == null) {
      throw ValidationException(message: 'Mileage needs a distance unit');
    }
    if (input.distanceNowOn != null && input.distanceNow == null) {
      throw ValidationException(
        message: 'An odometer date needs an odometer reading',
      );
    }
    return input.copyWith(
      lender: lender == null || lender.isEmpty ? null : lender,
    );
  }

  static void _range(int? value, int min, int max, String name) {
    if (value != null && (value < min || value > max)) {
      throw ValidationException(message: '$name must be $min to $max');
    }
  }

  static AccountTerms _row(
    UuidValue accountId,
    AccountTermsInput input,
    DateTime now,
  ) => AccountTerms(
    accountId: accountId,
    product: input.product,
    lender: input.lender,
    rateBps: input.rateBps,
    promoRateBps: input.promoRateBps,
    promoEndsOn: input.promoEndsOn,
    deferredInterest: input.deferredInterest,
    creditLimitMinor: input.creditLimitMinor,
    minimumPercentBps: input.minimumPercentBps,
    minimumPlusInterest: input.minimumPlusInterest,
    minimumFloorMinor: input.minimumFloorMinor,
    paymentDay: input.paymentDay,
    statementDay: input.statementDay,
    scheduledPaymentMinor: input.scheduledPaymentMinor,
    principalMinor: input.principalMinor,
    depositMinor: input.depositMinor,
    termMonths: input.termMonths,
    firstPaymentOn: input.firstPaymentOn,
    finalPaymentMinor: input.finalPaymentMinor,
    distanceUnit: input.distanceUnit,
    annualDistance: input.annualDistance,
    excessDistanceMilliMinor: input.excessDistanceMilliMinor,
    distanceAtStart: input.distanceAtStart,
    distanceNow: input.distanceNow,
    distanceNowOn: input.distanceNowOn,
    createdAt: now,
    updatedAt: now,
  );

  static Future<Account> _owned(Session session, UuidValue accountId) async {
    final account = await Account.db.findById(session, accountId);
    if (account == null) {
      throw NotFoundException(message: 'Account not found');
    }
    await EntityAccess.requireOwned(session, account.entityId);
    return account;
  }

  static Future<Account> _lockWritable(
    Session session,
    UuidValue accountId,
    Transaction tx,
  ) async {
    final account = await Account.db.findById(
      session,
      accountId,
      transaction: tx,
      lockMode: LockMode.forUpdate,
    );
    if (account == null) {
      throw NotFoundException(message: 'Account not found');
    }
    final entity = await EntityAccess.requireOwned(
      session,
      account.entityId,
      transaction: tx,
    );
    if (entity.archivedAt != null) {
      throw ValidationException(
        message: 'An archived entity rejects account changes',
      );
    }
    return account;
  }
}
