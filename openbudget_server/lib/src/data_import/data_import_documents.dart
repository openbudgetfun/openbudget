import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:serverpod/serverpod.dart';

/// Hands imported contacts and invoices to invoicing.
///
/// Invoicing (contacts, sales invoices, their numbering and payments) is
/// being built separately. Its import call takes the same shapes as
/// [MigrationContact] and [MigrationInvoice], is idempotent on `sourceId`,
/// never emails or renumbers, and moves each invoice series' next number past
/// the highest one imported. Until it is on main, an import keeps its
/// contacts and invoices with the run (the bundle stays stored), and
/// [handOff] reports how many are waiting so the app can say so. Wiring the
/// call here is the only change needed once invoicing lands; applying the
/// import again then hands them over.
abstract final class DataImportDocuments {
  /// Writes [bundle]'s contacts and invoices, returning how many are still
  /// waiting for invoicing.
  static Future<int> handOff(
    Session session,
    Transaction transaction, {
    required Entity entity,
    required MigrationBundle bundle,
  }) async => bundle.contacts.length + bundle.invoices.length;
}
