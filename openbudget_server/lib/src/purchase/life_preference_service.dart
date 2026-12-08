import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// What the person has told OpenBudget matters to them.
///
/// Preferences belong to an entity, so a household budget keeps its own.
/// They are plain sentences with a 0 to 5 importance; plans weigh reasons
/// by them and the Money guide reads them before laying out a decision.
/// Callers check that the entity belongs to the caller first.
abstract final class LifePreferenceService {
  /// The most preferences one entity keeps.
  static const int maxPerEntity = 50;
  static const int maxStatementLength = 280;

  static Future<List<LifePreference>> list(
    Session session,
    UuidValue entityId,
  ) => LifePreference.db.find(
    session,
    where: (t) => t.entityId.equals(entityId),
    orderByList: (t) => [t.importance.desc(), t.updatedAt.desc()],
  );

  /// Adds a preference, or updates [id] when given.
  static Future<LifePreference> save(
    Session session,
    UuidValue entityId, {
    required LifePreferenceTopic topic,
    required String statement,
    required int importance,
    UuidValue? id,
  }) async {
    final text = statement.trim();
    if (text.isEmpty || text.length > maxStatementLength) {
      throw ValidationException(
        message: 'statement must be 1 to $maxStatementLength characters long.',
      );
    }
    if (importance < 0 || importance > maxImportance) {
      throw ValidationException(message: 'importance must be 0 to 5.');
    }
    final now = DateTime.now().toUtc();
    if (id != null) {
      final existing = await LifePreference.db.findById(session, id);
      if (existing == null || existing.entityId != entityId) {
        throw NotFoundException(message: 'Preference not found');
      }
      return LifePreference.db.updateRow(
        session,
        existing.copyWith(
          topic: topic,
          statement: text,
          importance: importance,
          updatedAt: now,
        ),
      );
    }
    final count = await LifePreference.db.count(
      session,
      where: (t) => t.entityId.equals(entityId),
    );
    if (count >= maxPerEntity) {
      throw ValidationException(
        message: 'This budget already keeps $maxPerEntity preferences.',
      );
    }
    return LifePreference.db.insertRow(
      session,
      LifePreference(
        entityId: entityId,
        topic: topic,
        statement: text,
        importance: importance,
        createdAt: now,
        updatedAt: now,
      ),
    );
  }

  /// Importance at or above which a keyed answer reads as yes.
  static const int yesImportance = 3;

  /// Keeps the answer to one of OpenBudget's yes-or-no questions, replacing
  /// any earlier answer under [questionKey]. A yes is kept at importance 4,
  /// a no at 1, so plans and the guide read it like any other preference.
  static Future<LifePreference> answer(
    Session session,
    UuidValue entityId, {
    required String questionKey,
    required LifePreferenceTopic topic,
    required String statement,
    required bool yes,
  }) async {
    final key = questionKey.trim();
    if (key.isEmpty || key.length > 120) {
      throw ValidationException(
        message: 'questionKey must be 1 to 120 characters long.',
      );
    }
    final existing = await LifePreference.db.findFirstRow(
      session,
      where: (t) => t.entityId.equals(entityId) & t.questionKey.equals(key),
    );
    final saved = await save(
      session,
      entityId,
      topic: topic,
      statement: statement,
      importance: yes ? 4 : 1,
      id: existing?.id,
    );
    if (saved.questionKey == key) return saved;
    return LifePreference.db.updateRow(
      session,
      saved.copyWith(questionKey: key),
    );
  }

  /// Every keyed answer of the entity as yes (true) or no (false), by key.
  static Future<Map<String, bool>> answers(
    Session session,
    UuidValue entityId, {
    String? prefix,
  }) async {
    final rows = await LifePreference.db.find(
      session,
      where: (t) => t.entityId.equals(entityId) & t.questionKey.notEquals(null),
    );
    return {
      for (final row in rows)
        if (prefix == null || row.questionKey!.startsWith(prefix))
          row.questionKey!: row.importance >= yesImportance,
    };
  }

  /// The keyed preferences of the entity whose key starts with [prefix].
  static Future<List<LifePreference>> keyed(
    Session session,
    UuidValue entityId,
    String prefix,
  ) async => [
    for (final row in await LifePreference.db.find(
      session,
      where: (t) => t.entityId.equals(entityId) & t.questionKey.notEquals(null),
    ))
      if (row.questionKey!.startsWith(prefix)) row,
  ];

  static Future<void> delete(
    Session session,
    UuidValue entityId,
    UuidValue id,
  ) async {
    final existing = await LifePreference.db.findById(session, id);
    if (existing == null || existing.entityId != entityId) {
      throw NotFoundException(message: 'Preference not found');
    }
    await LifePreference.db.deleteRow(session, existing);
  }

  /// The entity's preferences as the core library's type.
  static Future<List<StatedPreference>> core(
    Session session,
    UuidValue entityId,
  ) async => [
    for (final row in await list(session, entityId))
      StatedPreference(
        topic: toCore(row.topic),
        statement: row.statement,
        importance: row.importance.clamp(0, maxImportance),
      ),
  ];

  static PreferenceTopic toCore(LifePreferenceTopic topic) =>
      PreferenceTopic.values.byName(topic.name);

  static LifePreferenceTopic fromCore(PreferenceTopic topic) =>
      LifePreferenceTopic.values.byName(topic.name);
}
