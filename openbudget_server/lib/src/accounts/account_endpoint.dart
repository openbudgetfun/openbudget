import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/accounts/account_charge_service.dart';
import 'package:openbudget_server/src/accounts/account_document_service.dart';
import 'package:openbudget_server/src/accounts/account_service.dart';
import 'package:openbudget_server/src/accounts/account_terms_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// API surface for account operations.
///
/// All methods require authentication and cross [AccountService] for the
/// entity-ownership check.
class AccountEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// Creates an account and its opening balance or first valuation.
  Future<Account> create(
    Session session,
    UuidValue entityId,
    String name,
    AccountKind kind,
    String currencyCode, {
    AccountBalanceSource? balanceSource,
    bool? onBudget,
    int? openingBalanceMinor,
    DateTime? openingDate,
    UuidValue? institutionId,
    String? note,
    AccountTermsInput? terms,
  }) => AccountService.create(
    session,
    entityId,
    name,
    kind,
    currencyCode,
    balanceSource: balanceSource,
    onBudget: onBudget,
    openingBalanceMinor: openingBalanceMinor,
    openingDate: openingDate,
    institutionId: institutionId,
    note: note,
    terms: terms,
  );

  /// Lists every account of one owned entity.
  Future<List<Account>> list(Session session, UuidValue entityId) =>
      AccountService.list(session, entityId);

  /// Lists every account in every entity the caller owns.
  Future<List<Account>> listAll(Session session) =>
      AccountService.listAll(session);

  /// Loads one owned account.
  Future<Account> get(Session session, UuidValue accountId) =>
      AccountService.get(session, accountId);

  /// Updates mutable account metadata.
  Future<Account> update(
    Session session,
    UuidValue accountId, {
    String? name,
    AccountKind? kind,
    bool? onBudget,
    UuidValue? institutionId,
    bool? clearInstitution,
    String? note,
    int? sortOrder,
  }) => AccountService.update(
    session,
    accountId,
    name: name,
    kind: kind,
    onBudget: onBudget,
    institutionId: institutionId,
    clearInstitution: clearInstitution ?? false,
    note: note,
    sortOrder: sortOrder,
  );

  /// Replaces the account order of one owned entity.
  Future<List<Account>> reorder(
    Session session,
    UuidValue entityId,
    List<UuidValue> accountIds,
  ) => AccountService.reorder(session, entityId, accountIds);

  /// Closes an account whose balance is zero.
  Future<Account> close(Session session, UuidValue accountId) =>
      AccountService.close(session, accountId);

  /// Reopens a closed account.
  Future<Account> reopen(Session session, UuidValue accountId) =>
      AccountService.reopen(session, accountId);

  /// Deletes the account, its transactions and its valuations.
  Future<void> delete(Session session, UuidValue accountId) =>
      AccountService.delete(session, accountId);

  /// Returns the cached and cleared balances of one account.
  Future<AccountBalancesView> getBalances(
    Session session,
    UuidValue accountId,
  ) => AccountService.getBalances(session, accountId);

  /// Lists one account's valuations newest-first.
  Future<List<AccountValuation>> listValuations(
    Session session,
    UuidValue accountId,
  ) => AccountService.listValuations(session, accountId);

  /// Upserts one manual valuation.
  Future<AccountValuation> setValuation(
    Session session,
    UuidValue accountId,
    DateTime valuationDate,
    int valueMinor, {
    String? note,
  }) => AccountService.setValuation(
    session,
    accountId,
    valuationDate,
    valueMinor,
    note: note,
  );

  /// Deletes one valuation and recomputes the account balance.
  Future<void> deleteValuation(Session session, UuidValue valuationId) =>
      AccountService.deleteValuation(session, valuationId);

  /// The product and terms stored for one account, if any.
  Future<AccountTerms?> getTerms(Session session, UuidValue accountId) =>
      AccountTermsService.get(session, accountId);

  /// The terms of every account of one entity.
  Future<List<AccountTerms>> listTerms(Session session, UuidValue entityId) =>
      AccountTermsService.listForEntity(session, entityId);

  /// Replaces one account's product and terms. The product must belong to
  /// the account's kind.
  Future<AccountTerms> setTerms(
    Session session,
    UuidValue accountId,
    AccountTermsInput terms,
  ) => AccountTermsService.set(session, accountId, terms);

  /// Removes one account's terms.
  Future<void> clearTerms(Session session, UuidValue accountId) =>
      AccountTermsService.clear(session, accountId);

  /// Adds a fee or charge of [amountMinor] (positive, account minor units)
  /// to an account, as a transaction dated [date].
  Future<AccountChargeView> addCharge(
    Session session,
    UuidValue accountId,
    AccountChargeKind kind,
    int amountMinor,
    DateTime date, {
    String? memo,
  }) => AccountChargeService.add(
    session,
    accountId,
    kind,
    amountMinor,
    date,
    memo: memo,
  );

  /// Lists one account's fees and charges, newest first.
  Future<List<AccountChargeView>> listCharges(
    Session session,
    UuidValue accountId,
  ) => AccountChargeService.list(session, accountId);

  /// Deletes a charge and its transaction.
  Future<void> deleteCharge(Session session, UuidValue chargeId) =>
      AccountChargeService.delete(session, chargeId);

  /// Starts keeping a document with an account: answers where to upload
  /// its bytes. Keep it with [keepDocument] once uploaded.
  Future<AccountDocumentUpload> beginDocumentUpload(
    Session session,
    UuidValue accountId,
    String fileName,
    String mimeType,
    int sizeBytes,
  ) => AccountDocumentService.beginUpload(
    session,
    accountId,
    fileName,
    mimeType,
    sizeBytes,
  );

  /// Keeps an uploaded document with its account.
  Future<AccountDocumentView> keepDocument(
    Session session,
    UuidValue documentId,
  ) => AccountDocumentService.keep(session, documentId);

  /// The documents kept with one account, oldest first.
  Future<List<AccountDocumentView>> listDocuments(
    Session session,
    UuidValue accountId,
  ) => AccountDocumentService.list(session, accountId);

  /// A short-lived download address for one kept document.
  Future<String> getDocumentDownload(Session session, UuidValue documentId) =>
      AccountDocumentService.download(session, documentId);

  /// Deletes one document and its file.
  Future<void> deleteDocument(Session session, UuidValue documentId) =>
      AccountDocumentService.delete(session, documentId);
}
