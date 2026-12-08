import 'package:openbudget_server/src/data_import/data_import_applier.dart';
import 'package:openbudget_server/src/data_import/data_import_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// Brings a person's data over from YNAB, Monarch, Copilot, Mint, Rocket
/// Money, Lunch Money, Goodbudget, Xero or another app's CSV.
///
/// The flow is: [start] an import, [addFilePart] for each exported file (or
/// [ynabPlans] and [previewYnab] with a YNAB personal access token),
/// [preview] to see what will come over, then call [applyStep] until the
/// import's status is `applied`. Nothing is written to the budget before the
/// first [applyStep]. Running the same import again later adds only what is
/// new.
class DataImportEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// Starts an import of [source] into an owned budget.
  Future<DataImport> start(
    Session session,
    UuidValue entityId,
    DataImportSource source,
  ) => DataImportService.start(session, entityId, source);

  /// Adds one base64 part of one exported file. Parts of a file are
  /// numbered from 0 and hold at most 300 KB each before encoding. A `.zip`
  /// is opened and its CSV files read.
  Future<DataImport> addFilePart(
    Session session,
    UuidValue importId,
    String fileName,
    int partIndex,
    String base64Part,
  ) => DataImportService.addFilePart(
    session,
    importId,
    fileName,
    partIndex,
    base64Part,
  );

  /// Reads the files and returns what would come over. [dayFirst] settles
  /// dates like 01/02/2026 when the files cannot. When the files cannot be
  /// read, the import comes back unchanged with `error` saying why.
  Future<DataImport> preview(
    Session session,
    UuidValue importId, {
    bool? dayFirst,
  }) => DataImportService.preview(session, importId, dayFirst: dayFirst);

  /// Lists the YNAB plans a personal access token can read, or says why
  /// YNAB could not be read. The token is not stored.
  Future<YnabPlanList> ynabPlans(Session session, String token) =>
      DataImportService.ynabPlans(session, token);

  /// Reads one YNAB plan and returns what would come over. The token is not
  /// stored.
  Future<DataImport> previewYnab(
    Session session,
    UuidValue importId,
    String token,
    String planId,
  ) => DataImportService.previewYnab(session, importId, token, planId);

  /// Writes the next batch. Call again while the status is `applying`.
  Future<DataImport> applyStep(Session session, UuidValue importId) =>
      DataImportApplier.step(session, importId);

  /// Throws away an import that has not started writing.
  Future<DataImport> discard(Session session, UuidValue importId) =>
      DataImportService.discard(session, importId);

  /// One import.
  Future<DataImport> get(Session session, UuidValue importId) =>
      DataImportService.get(session, importId);

  /// A budget's imports, newest first.
  Future<List<DataImport>> list(Session session, UuidValue entityId) =>
      DataImportService.list(session, entityId);
}
