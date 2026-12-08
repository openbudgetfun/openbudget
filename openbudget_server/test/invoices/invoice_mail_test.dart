import 'dart:convert';

import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:openbudget_server/src/invoices/invoice_format.dart';
import 'package:openbudget_server/src/invoices/invoice_mail.dart';
import 'package:test/test.dart';

const _mail = InvoiceMail(
  kind: 'invoice',
  to: 'accounts@customer.example',
  subject: 'Invoice INV-0001 from Acme Studio',
  preview: '£1,440.00 due on 31 Dec 2026.',
  businessName: 'Acme Studio',
  accentColor: '#7C3AED',
  customerName: 'Customer Co',
  invoiceNumber: 'INV-0001',
  total: '£1,440.00',
  amountDue: '£1,440.00',
  dueDate: '31 Dec 2026',
  late: false,
  viewUrl: 'https://api.example/invoices/token.pdf',
);

void main() {
  group('KitInvoiceMailer', () {
    test('signs the way Standard Webhooks describes', () {
      // The example from the Standard Webhooks specification, the same one
      // LeptosKit's WebhookMailer is tested against.
      final key = KitInvoiceMailer.decodeWebhookSecret(
        'whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw',
      );

      expect(
        KitInvoiceMailer.signature(
          key,
          'msg_p5jXN8AQM9LWM0D4loKWxJek',
          1614265330,
          '{"test": 2432232314}',
        ),
        'v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE=',
      );
    });

    test('posts the email as signed JSON', () async {
      late http.Request seen;
      final mailer = KitInvoiceMailer(
        url: Uri.parse('https://kit.example/api/mail/v1/invoices'),
        secret: 'plain-secret',
        clock: () => DateTime.utc(2026, 12, 6, 12),
        client: MockClient((request) async {
          seen = request;
          return http.Response('', 202);
        }),
      );

      await mailer.send(_mail);

      final body = jsonDecode(seen.body) as Map<String, Object?>;
      final id = seen.headers['webhook-id']!;
      final timestamp = int.parse(seen.headers['webhook-timestamp']!);
      expect(body['type'], 'invoice_email');
      expect((body['invoice']! as Map)['number'], 'INV-0001');
      expect((body['brand']! as Map)['accent'], '#7C3AED');
      expect(timestamp, 1796558400);
      expect(
        seen.headers['webhook-signature'],
        KitInvoiceMailer.signature(
          utf8.encode('plain-secret'),
          id,
          timestamp,
          seen.body,
        ),
      );
    });

    test('a refusal never carries the provider’s reply', () async {
      final mailer = KitInvoiceMailer(
        url: Uri.parse('https://kit.example/api/mail/v1/invoices'),
        secret: 'plain-secret',
        client: MockClient(
          (request) async => http.Response('secret provider detail', 502),
        ),
      );

      await expectLater(
        () => mailer.send(_mail),
        throwsA(
          isA<InvoiceMailException>().having(
            (error) => error.reason,
            'reason',
            'the mail service answered 502',
          ),
        ),
      );
    });
  });

  group('InvoiceFormat', () {
    test('writes money with its symbol and grouping', () {
      expect(InvoiceFormat.money(144000, 'GBP'), '£1,440.00');
      expect(InvoiceFormat.money(-1250, 'EUR'), '-€12.50');
      expect(InvoiceFormat.money(120000, 'JPY'), '¥120,000');
      expect(InvoiceFormat.money(123456789, 'NGN'), '₦1,234,567.89');
      expect(InvoiceFormat.money(5, 'USD'), r'$0.05');
    });

    test('writes dates and rates', () {
      expect(InvoiceFormat.date(DateTime.utc(2026, 12, 6)), '6 Dec 2026');
      expect(InvoiceFormat.rate(2000), '20%');
      expect(InvoiceFormat.rate(550), '5.5%');
    });
  });
}
