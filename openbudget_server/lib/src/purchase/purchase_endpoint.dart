import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/purchase/house_price_service.dart';
import 'package:openbudget_server/src/purchase/life_preference_service.dart';
import 'package:openbudget_server/src/purchase/purchase_plan_service.dart';
import 'package:serverpod/serverpod.dart';

/// Plans for big purchases and the preferences that weigh them.
///
/// Every plan is an illustration from the entity's own figures: it compares
/// options side by side and never picks a lender, a mortgage or a finance
/// agreement. Every method requires the caller to own the entity.
class PurchaseEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// A home and mortgage against today's money: payments, equity under
  /// low, expected and high growth, readiness checks, rent against buy,
  /// and the month-by-month what-if.
  Future<HomePlanView> planHome(
    Session session,
    UuidValue entityId,
    HomePlanRequest request,
  ) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return PurchasePlanService.planHome(session, entity, request);
  }

  /// One to five ways of paying for a car, costed over the time it is
  /// kept, with the person's reasons and the what-if for one of them.
  Future<CarPlanView> planCar(
    Session session,
    UuidValue entityId,
    CarPlanRequest request,
  ) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return PurchasePlanService.planCar(session, entity, request);
  }

  /// The latest UK House Price Index figures for a region slug such as
  /// `north-west`, `manchester` or `united-kingdom`.
  Future<HousePriceTrendView> housePriceTrend(
    Session session,
    String regionSlug,
  ) async {
    try {
      return await HousePriceService.latest(regionSlug);
    } on HousePriceUnavailableException catch (error) {
      throw ValidationException(message: error.message);
    }
  }

  Future<List<LifePreference>> listPreferences(
    Session session,
    UuidValue entityId,
  ) async {
    await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return LifePreferenceService.list(session, entityId);
  }

  /// Adds a preference, or changes the one named by [id].
  Future<LifePreference> savePreference(
    Session session,
    UuidValue entityId,
    LifePreferenceTopic topic,
    String statement,
    int importance, {
    UuidValue? id,
  }) async {
    await EntityAccess.requireAccess(session, entityId);
    return LifePreferenceService.save(
      session,
      entityId,
      topic: topic,
      statement: statement,
      importance: importance,
      id: id,
    );
  }

  Future<void> deletePreference(
    Session session,
    UuidValue entityId,
    UuidValue id,
  ) async {
    await EntityAccess.requireAccess(session, entityId);
    await LifePreferenceService.delete(session, entityId, id);
  }
}
