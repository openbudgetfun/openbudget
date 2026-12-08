import 'dart:convert';

import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_config.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// Saves and reads the interfaces outside AI apps write for a person.
///
/// A view belongs to the person whose connection made it. Only they can
/// open it, it is kept for [keepFor], and each person keeps at most
/// [maxPerUser], oldest removed first.
class AgentViewService {
  AgentViewService({DateTime Function()? clock})
    : _clock = clock ?? DateTime.now;

  final DateTime Function() _clock;

  static const Duration keepFor = Duration(days: 90);
  static const int maxPerUser = 200;
  static const int maxTitle = 120;

  /// The agent views language is compact: 32 KiB holds a long document.
  static const int maxSourceBytes = 32 * 1024;

  /// The data is bounded so a view stays small enough to send to a phone.
  static const int maxDataBytes = 256 * 1024;

  /// Checks and saves a view for [userId].
  Future<AgentView> save(
    Session session, {
    required UuidValue userId,
    required String title,
    required String source,
    required Map<String, Object?> data,
    UuidValue? entityId,
    String? appName,
  }) async {
    final cleanTitle = title.trim();
    if (cleanTitle.isEmpty || cleanTitle.length > maxTitle) {
      throw ValidationException(
        message: 'title must be 1 to $maxTitle characters.',
      );
    }
    if (source.trim().isEmpty || utf8.encode(source).length > maxSourceBytes) {
      throw ValidationException(
        message: 'document must be text of at most $maxSourceBytes bytes.',
      );
    }
    final dataJson = jsonEncode(data);
    if (utf8.encode(dataJson).length > maxDataBytes) {
      throw ValidationException(
        message: 'data must be at most $maxDataBytes bytes of JSON.',
      );
    }
    if (entityId != null) {
      await requireAgentEntity(session, userId: userId, entityId: entityId);
    }

    final now = _clock().toUtc();
    final view = await AgentView.db.insertRow(
      session,
      AgentView(
        userId: userId,
        entityId: entityId,
        title: cleanTitle,
        source: source,
        dataJson: dataJson,
        appName: appName,
        createdAt: now,
        expiresAt: now.add(keepFor),
      ),
    );
    await _prune(session, userId, now);
    return view;
  }

  /// The owner's view, or [NotFoundException] when it is someone else's,
  /// expired or gone.
  Future<AgentViewDocument> get(
    Session session, {
    required UuidValue userId,
    required UuidValue id,
  }) async {
    final view = await AgentView.db.findFirstRow(
      session,
      where: (t) => t.id.equals(id) & t.userId.equals(userId),
    );
    if (view == null || !view.expiresAt.isAfter(_clock().toUtc())) {
      throw NotFoundException(message: 'View not found');
    }
    return AgentViewDocument(
      id: view.id!,
      title: view.title,
      source: view.source,
      dataJson: view.dataJson,
      appName: view.appName,
      entityId: view.entityId,
      createdAt: view.createdAt,
      expiresAt: view.expiresAt,
    );
  }

  /// Deletes one of the owner's views. Deleting twice is harmless.
  Future<void> delete(
    Session session, {
    required UuidValue userId,
    required UuidValue id,
  }) async {
    await AgentView.db.deleteWhere(
      session,
      where: (t) => t.id.equals(id) & t.userId.equals(userId),
    );
  }

  /// Where the person opens [id] in OpenBudget: the app's origin, from
  /// the page AI apps send people to when they connect.
  static Uri url(Session session, UuidValue id) {
    final config = AgentOAuthConfig.of(session);
    final base = config?.consentUrl ?? Uri.parse('https://app.openbudget.app');
    return Uri(
      scheme: base.scheme,
      host: base.host,
      port: base.hasPort ? base.port : null,
      path: '/views/$id',
    );
  }

  Future<void> _prune(Session session, UuidValue userId, DateTime now) async {
    await AgentView.db.deleteWhere(
      session,
      where: (t) => t.userId.equals(userId) & (t.expiresAt <= now),
    );
    final extra = await AgentView.db.find(
      session,
      where: (t) => t.userId.equals(userId),
      orderByList: (t) => [t.createdAt.desc(), t.id.desc()],
      offset: maxPerUser,
    );
    if (extra.isNotEmpty) {
      await AgentView.db.delete(session, extra);
    }
  }
}
