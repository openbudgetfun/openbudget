import 'package:openbudget_server/src/invoices/invoice_service.dart';
import 'package:serverpod/serverpod.dart';

/// Serves `GET /invoices/<token>.pdf`: the customer's private link to an
/// issued invoice. The random token is the only authority, and every
/// refusal is a bare 404.
class InvoicePdfRoute extends Route {
  /// Creates the route.
  InvoicePdfRoute() : super(methods: {Method.get});

  @override
  Future<Result> handleCall(Session session, Request request) async {
    final token = _last(request, '.pdf');
    final pdf = token == null
        ? null
        : await InvoiceService.pdfForToken(session, token);
    if (pdf == null) return _notFound();
    return Response(
      200,
      body: Body.fromData(
        pdf.bytes,
        mimeType: MimeType.pdf,
      ),
      headers: Headers.build((headers) {
        headers['content-disposition'] = [
          'inline; filename="${pdf.filename}"',
        ];
        headers['cache-control'] = ['private, no-store'];
        headers['x-robots-tag'] = ['noindex'];
        headers['referrer-policy'] = ['no-referrer'];
      }),
    );
  }
}

/// Serves `GET /invoices/logo/<token>`: a business's logo for its emails.
class InvoiceLogoRoute extends Route {
  /// Creates the route.
  InvoiceLogoRoute() : super(methods: {Method.get});

  @override
  Future<Result> handleCall(Session session, Request request) async {
    final token = _last(request, '');
    final logo = token == null
        ? null
        : await InvoiceService.logoForToken(session, token);
    if (logo == null) return _notFound();
    final parts = logo.mimeType.split('/');
    return Response(
      200,
      body: Body.fromData(
        logo.bytes,
        mimeType: MimeType(parts.first, parts.last),
      ),
      headers: Headers.build((headers) {
        headers['cache-control'] = ['public, max-age=86400'];
        headers['x-content-type-options'] = ['nosniff'];
      }),
    );
  }
}

String? _last(Request request, String suffix) {
  final segments = request.url.pathSegments;
  if (segments.isEmpty) return null;
  var last = segments.last;
  if (suffix.isNotEmpty) {
    if (!last.endsWith(suffix)) return null;
    last = last.substring(0, last.length - suffix.length);
  }
  return last.isEmpty ? null : last;
}

Response _notFound() => Response(
  404,
  body: Body.fromString('Not found', mimeType: MimeType.plainText),
);
