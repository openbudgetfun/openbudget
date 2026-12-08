import 'dart:convert';
import 'dart:math';

import 'package:crypto/crypto.dart';
import 'package:http/http.dart' as http;
import 'package:serverpod/serverpod.dart';

/// One branded invoice or reminder email, with every figure already written
/// out, so the renderer only lays it out.
class InvoiceMail {
  /// Creates an email.
  const InvoiceMail({
    required this.kind,
    required this.to,
    required this.subject,
    required this.preview,
    required this.businessName,
    required this.accentColor,
    required this.customerName,
    required this.invoiceNumber,
    required this.total,
    required this.amountDue,
    required this.dueDate,
    required this.late,
    required this.viewUrl,
    this.replyTo,
    this.logoUrl,
    this.message,
    this.paymentDetails,
    this.footer,
  });

  /// `invoice` or `reminder`.
  final String kind;

  /// The customer's address.
  final String to;

  /// The business's own address, so replies reach it.
  final String? replyTo;

  /// The subject line.
  final String subject;

  /// The inbox preview line.
  final String preview;

  /// The business's trading name, also the sender's display name.
  final String businessName;

  /// `#RRGGBB`.
  final String accentColor;

  /// Public address of the logo, when there is one.
  final String? logoUrl;

  /// Who the invoice is to.
  final String customerName;

  /// Such as `INV-0042`.
  final String invoiceNumber;

  /// Such as `£1,440.00`.
  final String total;

  /// What is still owed.
  final String amountDue;

  /// Such as `31 Dec 2026`.
  final String dueDate;

  /// Whether the due date has passed.
  final bool late;

  /// The customer's private link to the PDF.
  final String viewUrl;

  /// A note from the business, shown above the invoice summary.
  final String? message;

  /// How to pay.
  final String? paymentDetails;

  /// The invoice footer: legal name, company and VAT numbers.
  final String? footer;

  /// The JSON the mail service reads.
  Map<String, Object?> toJson() => {
    'type': 'invoice_email',
    'kind': kind,
    'to': to,
    'replyTo': replyTo,
    'subject': subject,
    'preview': preview,
    'brand': {
      'name': businessName,
      'accent': accentColor,
      'logoUrl': logoUrl,
    },
    'invoice': {
      'number': invoiceNumber,
      'customerName': customerName,
      'total': total,
      'amountDue': amountDue,
      'dueDate': dueDate,
      'late': late,
      'viewUrl': viewUrl,
    },
    'message': message,
    'paymentDetails': paymentDetails,
    'footer': footer,
  };
}

/// A mail service refused or could not be reached. [reason] is short and
/// never carries a provider's reply.
class InvoiceMailException implements Exception {
  /// Creates the exception.
  InvoiceMailException(this.reason);

  /// What went wrong.
  final String reason;

  @override
  String toString() => 'InvoiceMailException: $reason';
}

/// Sends invoice emails.
// One method, but tests and the console swap in their own sender.
// ignore: one_member_abstracts
abstract interface class InvoiceMailer {
  /// Sends one email or throws [InvoiceMailException].
  Future<void> send(InvoiceMail mail);
}

/// Hands each email to the Kit backend's mail route, which lays it out with
/// `leptoskit_email` and sends it through LeptosKit's mailer (a signed
/// webhook to the business's provider, or SMTP).
///
/// The request is signed the way [Standard Webhooks](https://www.standardwebhooks.com)
/// describes, the same scheme LeptosKit's `WebhookMailer` uses, so the Kit
/// backend can check the email came from this server.
class KitInvoiceMailer implements InvoiceMailer {
  /// Posts to [url], signing with [secret]: the raw secret, or `whsec_` and
  /// its base64.
  KitInvoiceMailer({
    required this.url,
    required String secret,
    http.Client? client,
    DateTime Function()? clock,
  }) : _key = decodeWebhookSecret(secret),
       _client = client ?? http.Client(),
       _clock = clock ?? DateTime.now;

  /// The Kit backend's `/api/mail/v1/invoices` address.
  final Uri url;
  final List<int> _key;
  final http.Client _client;
  final DateTime Function() _clock;

  static final Random _random = Random.secure();

  /// The secret's key bytes.
  static List<int> decodeWebhookSecret(String secret) {
    const prefix = 'whsec_';
    if (secret.startsWith(prefix)) {
      return base64.decode(secret.substring(prefix.length));
    }
    return utf8.encode(secret);
  }

  /// `v1,<base64 HMAC-SHA-256 of "{id}.{timestamp}.{body}">`.
  static String signature(
    List<int> key,
    String id,
    int timestamp,
    String body,
  ) {
    final mac = Hmac(sha256, key).convert(utf8.encode('$id.$timestamp.$body'));
    return 'v1,${base64.encode(mac.bytes)}';
  }

  @override
  Future<void> send(InvoiceMail mail) async {
    final body = jsonEncode(mail.toJson());
    final id =
        'msg_${base64Url.encode(List<int>.generate(16, (_) => _random.nextInt(256))).replaceAll('=', '')}';
    final timestamp = _clock().toUtc().millisecondsSinceEpoch ~/ 1000;
    final http.Response response;
    try {
      response = await _client
          .post(
            url,
            headers: {
              'content-type': 'application/json',
              'webhook-id': id,
              'webhook-timestamp': '$timestamp',
              'webhook-signature': signature(_key, id, timestamp, body),
            },
            body: body,
          )
          .timeout(const Duration(seconds: 20));
    } on Object {
      throw InvoiceMailException('the mail service could not be reached');
    }
    if (response.statusCode < 200 || response.statusCode >= 300) {
      throw InvoiceMailException(
        'the mail service answered ${response.statusCode}',
      );
    }
  }
}

/// Writes each email to the log instead of sending it. For development and
/// tests only.
class ConsoleInvoiceMailer implements InvoiceMailer {
  /// Logs through [log], such as `session.log`.
  ConsoleInvoiceMailer(this.log);

  /// Where each email is written.
  final void Function(String message) log;

  @override
  Future<void> send(InvoiceMail mail) async {
    log(
      '[Invoices] ${mail.kind} ${mail.invoiceNumber} -> ${mail.to}: '
      '${mail.subject} (${mail.viewUrl})',
    );
  }
}

/// Picks the mailer for this server.
abstract final class InvoiceMailers {
  /// Password holding the Kit backend's mail route address.
  static const urlPassword = 'invoiceMailUrl';

  /// Password holding the shared signing secret.
  static const secretPassword = 'invoiceMailSecret';

  /// Replaces the configured mailer, for tests.
  static InvoiceMailer? debugMailer;

  /// The configured mailer, or null when production has none, so the app
  /// can say email is not set up and offer the PDF instead.
  static InvoiceMailer? mailerFor(Session session) {
    final override = debugMailer;
    if (override != null) return override;
    final pod = session.server.serverpod;
    final url = pod.getPassword(urlPassword)?.trim();
    final secret = pod.getPassword(secretPassword)?.trim();
    if (url != null && url.isNotEmpty && secret != null && secret.isNotEmpty) {
      final parsed = Uri.tryParse(url);
      if (parsed != null && parsed.hasScheme && parsed.host.isNotEmpty) {
        return KitInvoiceMailer(url: parsed, secret: secret);
      }
    }
    final mode = pod.runMode;
    if (mode == ServerpodRunMode.development || mode == ServerpodRunMode.test) {
      return ConsoleInvoiceMailer(session.log);
    }
    return null;
  }
}
