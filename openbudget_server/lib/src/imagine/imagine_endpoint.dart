import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/imagine/imagine_service.dart';
import 'package:serverpod/serverpod.dart';

/// Imagined futures: "What if I earned a million?", "What if I built my
/// own house?" and the whole budget, tax and years each would mean.
///
/// Every method requires the caller to own the entity. Tax is an estimate
/// with its assumptions; pay and cost figures are references with their
/// sources, never advice.
class ImagineEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// Every idea, with its choices in the budget's currency.
  Future<ImagineStartView> start(Session session, UuidValue entityId) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return ImagineService.start(session, entity);
  }

  /// Today's budget beside the future [request] imagines.
  Future<ImaginedFutureView> future(
    Session session,
    UuidValue entityId,
    ImagineRequest request,
  ) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return ImagineService.imagine(session, entity, request);
  }

  /// Take-home pay on [grossAnnualMinor] a year in the budget's country.
  Future<TakeHomeView> takeHome(
    Session session,
    UuidValue entityId,
    int grossAnnualMinor, {
    ImagineWorkKind? work,
  }) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return ImagineService.takeHome(
      entity,
      grossAnnualMinor,
      work: work ?? ImagineWorkKind.employed,
    );
  }

  Future<List<ImaginedScenario>> list(
    Session session,
    UuidValue entityId,
  ) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return ImagineService.list(session, entity);
  }

  /// Keeps an imagined future to come back to, or changes [id].
  Future<ImaginedScenario> save(
    Session session,
    UuidValue entityId,
    ImagineRequest request, {
    UuidValue? id,
  }) async {
    final entity = await EntityAccess.requireAccess(session, entityId);
    return ImagineService.save(session, entity, request, id: id);
  }

  Future<void> delete(Session session, UuidValue entityId, UuidValue id) async {
    final entity = await EntityAccess.requireAccess(session, entityId);
    await ImagineService.delete(session, entity, id);
  }
}
