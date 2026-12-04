import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/accounts/account_product_rules.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/generated/transactions/transaction.dart'
    as model;
import 'package:openbudget_server/src/transactions/transaction_writer.dart';
import 'package:serverpod/serverpod.dart';

/// Records fees and charges on an account: a missed-payment fee on a car
/// finance agreement, damage when a lease car goes back, a card's late fee.
///
/// A charge is an ordinary transaction that takes its amount from the
/// account (adding to what a debt owes), written by [TransactionWriter] so
/// balances, FX and change events behave like any other, plus an
/// `AccountCharge` row saying why. Deleting the transaction deletes the
/// charge.
abstract final class AccountChargeService {
  /// The longest memo accepted.
  static const maxMemoLength = 500;

  /// Adds one charge of [amountMinor], a positive amount in account minor
  /// units, dated [date].
  static Future<AccountChargeView> add(
    Session session,
    UuidValue accountId,
    AccountChargeKind kind,
    int amountMinor,
    DateTime date, {
    String? memo,
  }) async {
    if (amountMinor <= 0 || amountMinor > maxSafeMinor) {
      throw ValidationException(
        message: 'A charge is a positive amount in minor units',
      );
    }
    final note = memo?.trim();
    if (note != null && note.length > maxMemoLength) {
      throw ValidationException(message: 'memo is too long');
    }
    return TransactionWriter.inTransaction(session, (tx) async {
      final view = await TransactionWriter.create(
        session,
        TransactionInput(
          accountId: accountId,
          date: date,
          amountMinor: -amountMinor,
          description: kind.label,
          memo: note == null || note.isEmpty ? null : note,
          lines: const [],
        ),
        transaction: tx,
      );
      final transaction = view.transaction;
      final charge = await AccountCharge.db.insertRow(
        session,
        AccountCharge(
          accountId: accountId,
          transactionId: transaction.id!,
          kind: kind,
          createdAt: DateTime.now().toUtc(),
        ),
        transaction: tx,
      );
      return _view(charge, transaction);
    });
  }

  /// Every charge on one owned account, newest first.
  static Future<List<AccountChargeView>> list(
    Session session,
    UuidValue accountId,
  ) async {
    final account = await Account.db.findById(session, accountId);
    if (account == null) {
      throw NotFoundException(message: 'Account not found');
    }
    await EntityAccess.requireOwned(session, account.entityId);
    final charges = await AccountCharge.db.find(
      session,
      where: (t) => t.accountId.equals(accountId),
    );
    if (charges.isEmpty) return const [];
    final transactions = {
      for (final row in await model.Transaction.db.find(
        session,
        where: (t) => t.id.inSet(<UuidValue>{
          for (final c in charges) c.transactionId,
        }),
      ))
        row.id!: row,
    };
    return [
      for (final charge in charges)
        if (transactions[charge.transactionId] case final transaction?)
          _view(charge, transaction),
    ]..sort((a, b) {
      final byDate = b.date.compareTo(a.date);
      return byDate != 0 ? byDate : b.id.toString().compareTo(a.id.toString());
    });
  }

  /// Deletes a charge and the transaction that records it, reversing its
  /// effect on the balance.
  static Future<void> delete(Session session, UuidValue chargeId) async {
    final charge = await AccountCharge.db.findById(session, chargeId);
    if (charge == null) {
      throw NotFoundException(message: 'Charge not found');
    }
    // The writer checks ownership and locks before deleting; the charge row
    // goes with its transaction.
    await TransactionWriter.delete(session, charge.transactionId);
  }

  static AccountChargeView _view(
    AccountCharge charge,
    model.Transaction transaction,
  ) => AccountChargeView(
    id: charge.id!,
    accountId: charge.accountId,
    transactionId: charge.transactionId,
    kind: charge.kind,
    date: transaction.date,
    amountMinor: -transaction.amountMinor,
    description: transaction.description,
    memo: transaction.memo,
  );
}
