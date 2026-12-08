import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/goals/goal_service.dart';
import 'package:serverpod/serverpod.dart';

/// Life goals: "Set a new goal", plans against the budget's own money,
/// saved goals backed by envelopes, and ideas for earning more.
///
/// Every method requires the caller to own the entity. Pay figures and
/// income ideas are general information; investing goals show growth only
/// as illustrations and never name a product.
class GoalEndpoint extends Endpoint {
  @override
  bool get requireLogin => true;

  /// Every template and the goals the budget's spending points to.
  Future<GoalStartView> start(Session session, UuidValue entityId) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return GoalService.start(session, entity);
  }

  /// What a goal asks each month, the trims from the budget's own spending
  /// that could fund it, and the income still missing after them.
  Future<GoalPlanView> plan(
    Session session,
    UuidValue entityId,
    GoalPlanRequest request,
  ) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return GoalService.plan(session, entity, request);
  }

  Future<List<LifeGoalView>> list(Session session, UuidValue entityId) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return GoalService.list(session, entity);
  }

  /// Saves a goal with an envelope to hold its money, or changes [id].
  Future<LifeGoalView> save(
    Session session,
    UuidValue entityId,
    GoalPlanRequest request, {
    UuidValue? id,
  }) async {
    final entity = await EntityAccess.requireAccess(session, entityId);
    return GoalService.save(session, entity, request, id: id);
  }

  /// Forgets a goal. Its envelope and money stay.
  Future<void> delete(Session session, UuidValue entityId, UuidValue id) async {
    final entity = await EntityAccess.requireAccess(session, entityId);
    await GoalService.delete(session, entity, id);
  }

  /// Ways to earn more, ranked by what the person enjoys, with median pay.
  Future<IncomeIdeasView> incomeIdeas(
    Session session,
    UuidValue entityId,
  ) async {
    final entity = await EntityAccess.requireAccess(
      session,
      entityId,
      permission: EntityPermission.read,
    );
    return GoalService.ideasFor(session, entity);
  }

  /// Remembers a yes or no to "Do you enjoy this?".
  Future<LifePreference> answer(
    Session session,
    UuidValue entityId,
    String questionKey, {
    required bool yes,
  }) async {
    final entity = await EntityAccess.requireAccess(session, entityId);
    return GoalService.answer(session, entity, questionKey, yes: yes);
  }

  /// Remembers which pay figure the person's work sits under, or forgets it.
  Future<void> setSector(
    Session session,
    UuidValue entityId,
    String? benchmarkId,
  ) async {
    final entity = await EntityAccess.requireAccess(session, entityId);
    await GoalService.setSector(session, entity, benchmarkId);
  }
}
