import 'dart:math' as math;

import 'package:openbudget_server/src/agent/agent_pricing.dart';
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:openbudget_server/src/billing/billing_plan.dart';
import 'package:openbudget_server/src/billing/entitlement_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/money_guide/context_budget.dart';
import 'package:serverpod/serverpod.dart';

/// Refusals specific to the reservation lifecycle or provider selection.
enum AgentUsageReservationFailure implements Exception {
  byoRequired,
  attemptConflict,
  reservationMissing,
}

class _ChatInFlight implements Exception {
  const _ChatInFlight();
}

/// Records model usage and answers how much of the allowance it consumed.
abstract final class AgentUsageService {
  /// Provider request estimates. Settlement accepts separately bounded usage.
  static const int maxZenPromptTokens = 1000000;
  static const int maxZenCompletionTokens = 16384;

  /// Caps active reader jobs across a renewal as well as within one period.
  static final int _maxReaderHolds =
      (BillingPlan.includedAgentUsageMicroUsd +
          readerReservationMicroUsd -
          1) ~/
      readerReservationMicroUsd;

  /// Spoken notes held at once. A person records one note at a time; the
  /// second covers a retry while the first settles.
  static const int _maxSpeechHolds = 2;

  /// Longer than the reader's 210-second provider deadline.
  static const Duration reservationLifetime = Duration(minutes: 5);
  static const Duration reservationRetention = Duration(days: 30);

  /// Uncached input and maximum output give the most this reader can report.
  static final int readerReservationMicroUsd = AgentPricing.costMicroUsd(
    promptTokens: maxZenPromptTokens,
    cachedTokens: 0,
    completionTokens: maxZenCompletionTokens,
  );

  /// The longest recording settlement accepts, at the transcription price.
  static final int speechReservationMicroUsd = AgentPricing.speechCostMicroUsd(
    AgentPricing.maxReportedSpeechSeconds,
  );

  /// The context estimator works in characters per token. Four times its
  /// ceiling leaves room for a byte-heavy prompt and provider tokenization.
  static final int chatReservationMicroUsd = AgentPricing.costMicroUsd(
    promptTokens: ContextBudget.ceilingTokens * 4,
    cachedTokens: 0,
    completionTokens: maxZenCompletionTokens,
  );

  /// Metered conversations the user needs before the usage view estimates how
  /// many are left (docs/money-guide.md, section 9.3).
  static const int minConversationsForEstimate = 3;

  /// How many of the user's most recent metered conversations the median
  /// reads, so the estimate follows how they use the guide now.
  static const int conversationsInMedian = 20;

  /// Total managed spend overlapping [entitlement], or all spend if it is null.
  ///
  /// Only the built-in provider is metered; BYO calls are recorded at zero
  /// and never count against the included allowance.
  static Future<int> _meteredMicroUsd(
    Session session, {
    required UuidValue userId,
    required Entitlement? entitlement,
    Transaction? transaction,
  }) async {
    // The legacy and attributed ranges can each use their own owner/time index.
    final query = entitlement == null
        ? '''
SELECT COALESCE(SUM("costMicroUsd"), 0)::bigint
FROM agent_usage_record WHERE "userId" = @owner::uuid AND provider = 'zen'
'''
        : '''
SELECT COALESCE(SUM("costMicroUsd"), 0)::bigint FROM (
  SELECT "costMicroUsd" FROM agent_usage_record
  WHERE "userId" = @owner::uuid AND provider = 'zen'
    AND "allowancePeriodStart" IS NULL AND "createdAt" >= @start::timestamp
  UNION ALL
  SELECT "costMicroUsd" FROM agent_usage_record
  WHERE "userId" = @owner::uuid AND provider = 'zen'
    AND "allowancePeriodEnd" > @start::timestamp
    AND "allowancePeriodStart" < @end::timestamp
) AS charges
''';
    final rows = await session.db.unsafeQuery(
      query,
      parameters: QueryParameters.named({
        'owner': userId.uuid,
        if (entitlement != null) ...{
          'start': entitlement.currentPeriodStart,
          'end': entitlement.currentPeriodEnd,
        },
      }),
      transaction: transaction,
    );
    return rows.single.first as int;
  }

  /// Persists a BYO chat call for display without applying an allowance charge.
  static Future<AgentUsageRecord> recordByo(
    Session session, {
    required UuidValue userId,
    required UuidValue conversationId,
    required String model,
    required ChatCompletionUsage usage,
  }) => _record(
    session,
    userId: userId,
    conversationId: conversationId,
    provider: AgentProvider.byo,
    model: model,
    usage: usage,
  );

  static Future<AgentUsageRecord> _record(
    Session session, {
    required UuidValue userId,
    required AgentProvider provider,
    required String model,
    required ChatCompletionUsage usage,
    UuidValue? conversationId,
    int? costMicroUsd,
    DateTime? allowancePeriodStart,
    DateTime? allowancePeriodEnd,
    DateTime? createdAt,
    Transaction? transaction,
  }) => AgentUsageRecord.db.insertRow(
    session,
    AgentUsageRecord(
      userId: userId,
      conversationId: conversationId,
      provider: provider,
      model: model,
      promptTokens: usage.promptTokens,
      cachedTokens: usage.cachedTokens,
      completionTokens: usage.completionTokens,
      costMicroUsd: provider == AgentProvider.zen
          ? costMicroUsd ?? usage.costMicroUsd
          : 0,
      allowancePeriodStart: allowancePeriodStart,
      allowancePeriodEnd: allowancePeriodEnd,
      createdAt: createdAt,
    ),
    transaction: transaction,
  );

  /// A preflight for chat before it creates a conversation or stores a message.
  /// Admission itself happens in [reserve] immediately before dispatch.
  static Future<void> requireChatAllowance(
    Session session,
    UuidValue userId,
    Entitlement entitlement,
  ) async {
    final spent = await _meteredMicroUsd(
      session,
      userId: userId,
      entitlement: entitlement,
    );
    _remainingAfterSpend(spent);
  }

  /// Waits for an earlier chat dispatch from this owner to finish or expire.
  /// Reader holds never block chat. After waiting we check actual spend again.
  static Future<void> reserveChat(
    Session session, {
    required UuidValue attemptId,
    required UuidValue userId,
  }) async {
    while (true) {
      try {
        await reserve(
          session,
          attemptId: attemptId,
          userId: userId,
          purpose: AgentUsagePurpose.chat,
        );
        return;
      } on _ChatInFlight {
        await Future<void>.delayed(const Duration(milliseconds: 250));
      }
    }
  }

  /// Holds allowance before dispatch. Replaying an attempt returns its state.
  static Future<AgentUsageReservation> reserve(
    Session session, {
    required UuidValue attemptId,
    required UuidValue userId,
    required AgentUsagePurpose purpose,
    DateTime? now,
  }) => session.db.transaction((transaction) async {
    await lockOwner(session, userId, transaction);
    if (!await _lockExistingOwner(session, transaction, userId)) {
      throw EntitlementRequiredException();
    }
    // An attempt ID is global, including between different owners' locks.
    await _lock(session, transaction, 'agent-usage-attempt:$attemptId');
    final at = (now ?? DateTime.now()).toUtc();

    final existing = await _findAttempt(
      session,
      transaction,
      attemptId,
      userId,
      purpose,
    );
    if (existing != null) return existing;

    // Chat uses the person's own provider at no plan cost, so the managed
    // reader and transcription stop for them, as for chat.
    if (purpose != AgentUsagePurpose.chat) {
      final byo = await AgentProviderSettings.db.count(
        session,
        where: (t) => t.userId.equals(userId),
        transaction: transaction,
      );
      if (byo > 0) throw AgentUsageReservationFailure.byoRequired;
    }

    final entitlement = await EntitlementService.requireActive(
      session,
      userId,
      now: at,
      transaction: transaction,
    );
    final spent = await _meteredMicroUsd(
      session,
      userId: userId,
      entitlement: entitlement,
      transaction: transaction,
    );
    final balance = _remainingAfterSpend(spent);
    final holds = await _liveHolds(
      session,
      userId,
      entitlement,
      at,
      transaction,
    );
    final int reserved;
    if (purpose == AgentUsagePurpose.chat) {
      if (holds.chatCount > 0) {
        throw const _ChatInFlight();
      }
      reserved = math.min(balance, chatReservationMicroUsd);
    } else {
      final speech = purpose == AgentUsagePurpose.speech;
      final hold = speech
          ? speechReservationMicroUsd
          : readerReservationMicroUsd;
      final remaining = balance - holds.periodMicroUsd;
      if ((speech
              ? holds.speechCount >= _maxSpeechHolds
              : holds.readerCount >= _maxReaderHolds) ||
          remaining <= 0 ||
          (remaining < hold && holds.periodMicroUsd > 0)) {
        throw AgentAllowanceExhaustedException();
      }
      reserved = math.min(remaining, hold);
    }

    return AgentUsageReservation.db.insertRow(
      session,
      AgentUsageReservation(
        attemptId: attemptId,
        userId: userId,
        purpose: purpose,
        periodStart: entitlement.currentPeriodStart,
        periodEnd: entitlement.currentPeriodEnd,
        reservedMicroUsd: reserved,
        state: AgentUsageReservationState.reserved,
        reservedAt: at,
        expiresAt: at.add(reservationLifetime),
        updatedAt: at,
      ),
      transaction: transaction,
    );
  });

  static Future<
    ({int periodMicroUsd, int chatCount, int readerCount, int speechCount})
  >
  _liveHolds(
    Session session,
    UuidValue userId,
    Entitlement entitlement,
    DateTime at,
    Transaction transaction,
  ) async {
    final rows = await session.db.unsafeQuery(
      '''
SELECT COALESCE(SUM("reservedMicroUsd") FILTER (
  WHERE "periodStart" < @end::timestamp AND "periodEnd" > @start::timestamp
), 0)::bigint,
COUNT(*) FILTER (WHERE purpose = 'chat'),
COUNT(*) FILTER (WHERE purpose = 'reader'),
COUNT(*) FILTER (WHERE purpose = 'speech')
FROM agent_usage_reservation
WHERE "userId" = @owner::uuid AND state = 'reserved' AND "expiresAt" > @at::timestamp
''',
      parameters: QueryParameters.named({
        'owner': userId.uuid,
        'start': entitlement.currentPeriodStart,
        'end': entitlement.currentPeriodEnd,
        'at': at,
      }),
      transaction: transaction,
    );
    final row = rows.single;
    return (
      periodMicroUsd: row[0] as int,
      chatCount: row[1] as int,
      readerCount: row[2] as int,
      speechCount: row[3] as int,
    );
  }

  /// Charges a completion once, in the period that funded its reservation.
  ///
  /// A transcription passes [audioSeconds], the length of the recording,
  /// and no [usage]; every other purpose passes [usage].
  static Future<AgentUsageReservation> settle(
    Session session, {
    required UuidValue attemptId,
    required UuidValue userId,
    required AgentUsagePurpose purpose,
    ChatCompletionUsage? usage,
    int? audioSeconds,
    UuidValue? conversationId,
    DateTime? now,
  }) {
    final speech = purpose == AgentUsagePurpose.speech;
    if (speech != (audioSeconds != null) || speech == (usage != null)) {
      throw ArgumentError(
        'Speech settles audioSeconds; every other purpose settles usage.',
      );
    }
    final charged = usage ?? ChatCompletionUsage.empty;
    final cost = speech
        ? AgentPricing.speechCostMicroUsd(audioSeconds!)
        : charged.costMicroUsd;
    final model = speech ? AgentPricing.speechModel : AgentPricing.zenModel;
    return _settle(
      session,
      attemptId: attemptId,
      userId: userId,
      purpose: purpose,
      usage: charged,
      costMicroUsd: cost,
      model: model,
      conversationId: conversationId,
      now: now,
    );
  }

  static Future<AgentUsageReservation> _settle(
    Session session, {
    required UuidValue attemptId,
    required UuidValue userId,
    required AgentUsagePurpose purpose,
    required ChatCompletionUsage usage,
    required int costMicroUsd,
    required String model,
    UuidValue? conversationId,
    DateTime? now,
  }) => session.db.transaction((transaction) async {
    await lockOwner(session, userId, transaction);
    if (!await _lockExistingOwner(session, transaction, userId)) {
      throw AgentUsageReservationFailure.reservationMissing;
    }
    final at = (now ?? DateTime.now()).toUtc();
    final reservation = await _findAttempt(
      session,
      transaction,
      attemptId,
      userId,
      purpose,
    );
    if (reservation == null) {
      throw AgentUsageReservationFailure.reservationMissing;
    }

    if (reservation.state == AgentUsageReservationState.settled) {
      final recordId = reservation.usageRecordId;
      final record = recordId == null
          ? null
          : await AgentUsageRecord.db.findById(
              session,
              recordId,
              transaction: transaction,
            );
      if (record == null ||
          record.model != model ||
          record.costMicroUsd != costMicroUsd ||
          record.promptTokens != usage.promptTokens ||
          record.cachedTokens != usage.cachedTokens ||
          record.completionTokens != usage.completionTokens) {
        throw AgentUsageReservationFailure.attemptConflict;
      }
      return reservation;
    }

    if (reservation.state == AgentUsageReservationState.released) {
      throw AgentUsageReservationFailure.attemptConflict;
    }

    // A deleted conversation can no longer own the record, but the provider
    // has already billed this user. Keep the charge as ungrouped usage.
    final conversation = conversationId == null
        ? null
        : await AgentConversation.db.findById(
            session,
            conversationId,
            transaction: transaction,
            lockMode: LockMode.forKeyShare,
          );
    final record = await _record(
      session,
      userId: userId,
      conversationId: conversation?.id,
      provider: AgentProvider.zen,
      model: model,
      usage: usage,
      costMicroUsd: costMicroUsd,
      allowancePeriodStart: reservation.periodStart,
      allowancePeriodEnd: reservation.periodEnd,
      createdAt: at,
      transaction: transaction,
    );
    return AgentUsageReservation.db.updateRow(
      session,
      reservation.copyWith(
        state: AgentUsageReservationState.settled,
        usageRecordId: record.id,
        updatedAt: at,
      ),
      transaction: transaction,
    );
  });

  /// Discards an unused hold without affecting a completed charge.
  static Future<AgentUsageReservation> release(
    Session session, {
    required UuidValue attemptId,
    required UuidValue userId,
    required AgentUsagePurpose purpose,
    DateTime? now,
  }) => session.db.transaction((transaction) async {
    await lockOwner(session, userId, transaction);
    if (!await _lockExistingOwner(session, transaction, userId)) {
      throw AgentUsageReservationFailure.reservationMissing;
    }
    final reservation = await _findAttempt(
      session,
      transaction,
      attemptId,
      userId,
      purpose,
    );
    if (reservation == null) {
      throw AgentUsageReservationFailure.reservationMissing;
    }
    if (reservation.state != AgentUsageReservationState.reserved) {
      return reservation;
    }

    return AgentUsageReservation.db.updateRow(
      session,
      reservation.copyWith(
        state: AgentUsageReservationState.released,
        updatedAt: (now ?? DateTime.now()).toUtc(),
      ),
      transaction: transaction,
    );
  });

  static Future<AgentUsageReservation?> _findAttempt(
    Session session,
    Transaction transaction,
    UuidValue attemptId,
    UuidValue userId,
    AgentUsagePurpose purpose,
  ) async {
    final reservation = await AgentUsageReservation.db.findFirstRow(
      session,
      where: (t) => t.attemptId.equals(attemptId),
      transaction: transaction,
      lockMode: LockMode.forUpdate,
    );
    if (reservation != null &&
        (reservation.userId != userId || reservation.purpose != purpose)) {
      throw AgentUsageReservationFailure.attemptConflict;
    }
    return reservation;
  }

  static Future<void> _lock(
    Session session,
    Transaction transaction,
    String key,
  ) async {
    await session.db.unsafeQuery(
      'SELECT pg_advisory_xact_lock(hashtextextended(@key, 0))',
      parameters: QueryParameters.named({'key': key}),
      transaction: transaction,
    );
  }

  /// Serializes metering with account deletion before either locks child rows.
  static Future<void> lockOwner(
    Session session,
    UuidValue userId,
    Transaction transaction,
  ) => _lock(session, transaction, 'agent-usage-owner:$userId');

  static Future<bool> _lockExistingOwner(
    Session session,
    Transaction transaction,
    UuidValue userId,
  ) async {
    // Account deletion takes an incompatible lock on the actual FK parent,
    // including deletes outside the account settings endpoint.
    final rows = await session.db.unsafeQuery(
      'SELECT 1 FROM serverpod_auth_core_user WHERE id = @owner::uuid FOR KEY SHARE',
      parameters: QueryParameters.named({'owner': userId.uuid}),
      transaction: transaction,
    );
    return rows.isNotEmpty;
  }

  static int _remainingAfterSpend(int spent) {
    final remaining = BillingPlan.includedAgentUsageMicroUsd - spent;
    if (remaining <= 0) throw AgentAllowanceExhaustedException();
    return remaining;
  }

  /// Removes old attempt IDs in bounded transactions, keeping their charges.
  static Future<void> pruneReservations(
    Session session, {
    DateTime? now,
  }) async {
    const batchSize = 1000;
    final cutoff = (now ?? DateTime.now()).toUtc().subtract(
      reservationRetention,
    );
    int deleted;
    do {
      deleted = await session.db.unsafeExecute(
        '''
WITH old_attempts AS (
  SELECT id FROM agent_usage_reservation WHERE "expiresAt" < @cutoff::timestamp
  ORDER BY "expiresAt" LIMIT @limit FOR UPDATE SKIP LOCKED
)
DELETE FROM agent_usage_reservation AS reservation USING old_attempts
WHERE reservation.id = old_attempts.id
''',
        parameters: QueryParameters.named({
          'cutoff': cutoff,
          'limit': batchSize,
        }),
      );
    } while (deleted == batchSize);
  }

  /// The total metered cost of each of the user's most recent conversations,
  /// newest first, at most [conversationsInMedian] of them.
  ///
  /// A conversation the user deleted keeps its usage rows without a
  /// conversation, so it no longer counts.
  static Future<List<int>> recentConversationCostsMicroUsd(
    Session session,
    UuidValue userId,
  ) async {
    final rows = await session.db.unsafeQuery(
      '''
SELECT SUM("costMicroUsd")::bigint
FROM agent_usage_record
WHERE "userId" = @userId::uuid
  AND "provider" = @provider
  AND "conversationId" IS NOT NULL
GROUP BY "conversationId"
ORDER BY MAX("createdAt") DESC, "conversationId" DESC
LIMIT @limit
''',
      parameters: QueryParameters.named({
        'userId': userId.toString(),
        'provider': AgentProvider.zen.name,
        'limit': conversationsInMedian,
      }),
    );
    return [for (final row in rows) row.first! as int];
  }

  /// About how many typical conversations [remainingMicroUsd] covers, or null
  /// when the user has had fewer than [minConversationsForEstimate] or the
  /// typical conversation costs nothing.
  ///
  /// "Typical" is the median of [conversationCostsMicroUsd]. With an even
  /// count it is the mean of the two middle costs, rounded down. The result
  /// rounds down too, so the estimate never promises more than is left.
  static int? conversationsLeft({
    required List<int> conversationCostsMicroUsd,
    required int remainingMicroUsd,
  }) {
    final count = conversationCostsMicroUsd.length;
    if (count < minConversationsForEstimate) return null;

    final sorted = [...conversationCostsMicroUsd]..sort();
    final median = count.isOdd
        ? sorted[count ~/ 2]
        : (sorted[count ~/ 2 - 1] + sorted[count ~/ 2]) ~/ 2;
    if (median <= 0) return null;
    return remainingMicroUsd <= 0 ? 0 : remainingMicroUsd ~/ median;
  }

  /// How much of this period's allowance the user has left.
  ///
  /// [now] picks the subscription period; leave it out to use the clock.
  static Future<AgentUsageView> view(
    Session session,
    UuidValue userId, {
    DateTime? now,
  }) async {
    final byo = await AgentProviderSettings.db.findFirstRow(
      session,
      where: (t) => t.userId.equals(userId),
    );
    final entitlement = await EntitlementService.activeFor(
      session,
      userId,
      now: now,
    );

    if (byo != null) {
      return AgentUsageView(
        provider: AgentProvider.byo,
        allowanceMicroUsd: 0,
        usedMicroUsd: 0,
        periodEnd: entitlement?.currentPeriodEnd,
      );
    }

    final used = await _meteredMicroUsd(
      session,
      userId: userId,
      entitlement: entitlement,
    );
    return AgentUsageView(
      provider: AgentProvider.zen,
      allowanceMicroUsd: BillingPlan.includedAgentUsageMicroUsd,
      usedMicroUsd: used,
      periodEnd: entitlement?.currentPeriodEnd,
      conversationsLeft: conversationsLeft(
        conversationCostsMicroUsd: await recentConversationCostsMicroUsd(
          session,
          userId,
        ),
        remainingMicroUsd: BillingPlan.includedAgentUsageMicroUsd - used,
      ),
    );
  }
}
