import 'package:mailer/mailer.dart';
import 'package:mailer/smtp_server.dart';
import 'package:serverpod/serverpod.dart' hide Message;

/// Abstraction for sending OpenBudget's own emails: verification codes,
/// the reminders a person asked for, such as a notice deadline, and
/// invitations to shared budgets.
///
/// Implementations handle the actual delivery mechanism (console logging,
/// SMTP, third-party service, etc.).
abstract class EmailSender {
  /// The sender the server was started with, or null when email is off.
  static EmailSender? current;

  /// Sends a registration verification code to the given email.
  Future<void> sendVerificationCode(
    Session session, {
    required String email,
    required String code,
  });

  /// Sends a password reset verification code to the given email.
  Future<void> sendPasswordResetCode(
    Session session, {
    required String email,
    required String code,
  });

  /// Sends a plain-text reminder the person turned on.
  Future<void> sendReminder(
    Session session, {
    required String email,
    required String subject,
    required String text,
  });

  /// Sends an invitation to join a shared budget.
  Future<void> sendEntityInvite(
    Session session, {
    required String email,
    required String entityName,
    required String roleName,
    required String joinUrl,
    String? inviterLabel,
  });
}

/// Logs verification codes to the console. For development and testing only.
class ConsoleEmailSender implements EmailSender {
  @override
  Future<void> sendVerificationCode(
    Session session, {
    required String email,
    required String code,
  }) async {
    session.log('[EmailIdp] Registration code ($email): $code');
  }

  @override
  Future<void> sendPasswordResetCode(
    Session session, {
    required String email,
    required String code,
  }) async {
    session.log('[EmailIdp] Password reset code ($email): $code');
  }

  @override
  Future<void> sendReminder(
    Session session, {
    required String email,
    required String subject,
    required String text,
  }) async {
    session.log('[Reminder] ${_maskEmailForLogs(email)}: $subject');
  }

  @override
  Future<void> sendEntityInvite(
    Session session, {
    required String email,
    required String entityName,
    required String roleName,
    required String joinUrl,
    String? inviterLabel,
  }) async {
    session.log(
      '[Invite] ${_maskEmailForLogs(email)} to $entityName as $roleName: '
      '$joinUrl',
    );
  }
}

/// Sends verification codes via SMTP. For staging and production.
class SmtpEmailSender implements EmailSender {
  SmtpEmailSender({
    required this.host,
    required this.port,
    required this.username,
    required this.password,
    required this.fromAddress,
    this.fromName,
    bool? useSsl,
    this.ignoreBadCertificate = false,
    SmtpMessageSender? messageSender,
  }) : useSsl = useSsl ?? port == 465,
       _messageSender = messageSender ?? _defaultSmtpMessageSender;

  final String host;
  final int port;
  final String username;
  final String password;
  final String fromAddress;
  final String? fromName;
  final bool useSsl;
  final bool ignoreBadCertificate;
  final SmtpMessageSender _messageSender;

  @override
  Future<void> sendVerificationCode(
    Session session, {
    required String email,
    required String code,
  }) async {
    await _sendCode(
      session: session,
      email: email,
      code: code,
      subject: 'Your OpenBudget verification code',
      purpose: 'registration',
      description: 'registration verification code',
    );
  }

  @override
  Future<void> sendPasswordResetCode(
    Session session, {
    required String email,
    required String code,
  }) async {
    await _sendCode(
      session: session,
      email: email,
      code: code,
      subject: 'Your OpenBudget password reset code',
      purpose: 'password reset',
      description: 'password reset verification code',
    );
  }

  @override
  Future<void> sendReminder(
    Session session, {
    required String email,
    required String subject,
    required String text,
  }) => _send(
    session: session,
    email: email,
    subject: subject,
    text: text,
    description: 'reminder',
  );

  @override
  Future<void> sendEntityInvite(
    Session session, {
    required String email,
    required String entityName,
    required String roleName,
    required String joinUrl,
    String? inviterLabel,
  }) {
    final who = inviterLabel ?? 'Someone';
    return _send(
      session: session,
      email: email,
      subject: '$who invited you to $entityName on OpenBudget',
      text:
          '''
$who invited you to join "$entityName" on OpenBudget as $roleName.

Open this link to accept. It works once and expires in seven days:
$joinUrl

If you were not expecting this, you can safely ignore this email.
''',
      description: 'budget invitation',
    );
  }

  Future<void> _sendCode({
    required Session session,
    required String email,
    required String code,
    required String subject,
    required String purpose,
    required String description,
  }) => _send(
    session: session,
    email: email,
    subject: subject,
    description: description,
    text:
        '''
Your OpenBudget $purpose code is: $code

If you did not request this code, you can safely ignore this email.
''',
  );

  Future<void> _send({
    required Session session,
    required String email,
    required String subject,
    required String text,
    required String description,
  }) async {
    final message = Message()
      ..from = fromName == null
          ? Address(fromAddress)
          : Address(fromAddress, fromName)
      ..recipients.add(email)
      ..subject = subject
      ..text = text;

    final smtpServer = SmtpServer(
      host,
      port: port,
      username: username,
      password: password,
      ssl: useSsl,
      ignoreBadCertificate: ignoreBadCertificate,
    );

    try {
      await _messageSender(message, smtpServer);
      session.log(
        '[EmailIdp] Sent $description to ${_maskEmailForLogs(email)} via SMTP.',
      );
    } on MailerException catch (error, stackTrace) {
      session.log(
        '[EmailIdp] Failed to send $description to ${_maskEmailForLogs(email)} via SMTP.',
        level: LogLevel.error,
        exception: error,
        stackTrace: stackTrace,
      );
      rethrow;
    }
  }
}

typedef SmtpMessageSender = Future<void> Function(
  Message message,
  SmtpServer smtpServer,
);

Future<void> _defaultSmtpMessageSender(
  Message message,
  SmtpServer smtpServer,
) async {
  await send(message, smtpServer);
}

String _maskEmailForLogs(String email) {
  final parts = email.split('@');
  if (parts.length != 2) return '[invalid-email]';

  final localPart = parts[0];
  final domain = parts[1];
  if (localPart.isEmpty) return '*@$domain';
  if (localPart.length == 1) return '*@$domain';
  if (localPart.length == 2) return '${localPart[0]}*@$domain';

  return '${localPart[0]}***${localPart[localPart.length - 1]}@$domain';
}
