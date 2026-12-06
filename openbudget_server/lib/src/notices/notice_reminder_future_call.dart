import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/auth/email_sender.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/notices/notice_reminder.dart';
import 'package:serverpod/serverpod.dart';
import 'package:serverpod_auth_idp_server/core.dart';
import 'package:timezone/timezone.dart' as tz;

/// Emails deadline reminders for tracked notices once an hour.
///
/// A notice earns at most one email a day, 7, 3 and 1 days before a
/// deadline and on the day, sent from 08:00 in the entity's time zone. Only
/// notices whose owner turned reminders on are read, and only open or
/// challenged ones. Without an email sender (no SMTP configured) the sweep
/// does nothing.
class NoticeReminderFutureCall extends FutureCall {
  static final _log = ObLogger('NoticeReminderFutureCall');

  /// The stable identifier that deduplicates the hourly registration.
  static const identifier = 'notice-reminders-hourly';

  /// The sweep interval.
  static const interval = Duration(hours: 1);

  /// The local hour from which a day's reminder is sent.
  static const int sendFromHour = 8;

  /// Set at start-up to the server's email sender.
  static EmailSender? sender;

  /// Sends the day's reminders.
  Future<void> send(Session session) async {
    final mailer = sender;
    if (mailer == null) return;
    final notices = await Notice.db.find(
      session,
      where: (t) =>
          t.remindByEmail.equals(true) &
          t.status.inSet({NoticeStatus.open, NoticeStatus.challenged}),
    );
    var sent = 0;
    var failed = 0;
    final entities = <UuidValue, Entity?>{};
    final emails = <UuidValue, String?>{};
    for (final notice in notices) {
      try {
        final entity = entities[notice.entityId] ??= await Entity.db.findById(
          session,
          notice.entityId,
        );
        if (entity == null || entity.archivedAt != null) continue;
        final now = DateTime.now().toUtc();
        final local = tz.TZDateTime.from(
          now,
          EntityClock.location(entity.timeZone),
        );
        final today = EntityClock.today(entity, now: now);
        if (local.hour < sendFromHour || notice.lastRemindedOn == today) {
          continue;
        }
        final message = NoticeReminder.compose(notice, today: today);
        if (message == null) continue;
        final email = emails.containsKey(entity.ownerId)
            ? emails[entity.ownerId]
            : emails[entity.ownerId] = await _ownerEmail(
                session,
                entity.ownerId,
              );
        if (email == null) continue;
        await mailer.sendReminder(
          session,
          email: email,
          subject: message.subject,
          text: message.text,
        );
        await Notice.db.updateRow(
          session,
          notice.copyWith(lastRemindedOn: today),
        );
        sent++;
      } on Object catch (error, stackTrace) {
        failed++;
        _log.severe(
          'Notice reminder failed for notice ${notice.id}; continuing',
          error,
          stackTrace,
        );
      }
    }
    if (sent > 0 || failed > 0) {
      _log.info('Notice reminders: $sent sent, $failed failed');
    }
  }
}

/// The address on the owner's profile, or the one they sign in with.
Future<String?> _ownerEmail(
  Session session,
  UuidValue authUserId,
) async {
  final profile = await UserProfile.db.findFirstRow(
    session,
    where: (t) => t.authUserId.equals(authUserId),
  );
  if (profile?.email case final email? when email.contains('@')) {
    return email;
  }
  final account = await EmailAccount.db.findFirstRow(
    session,
    where: (t) => t.authUserId.equals(authUserId),
  );
  return account?.email;
}
