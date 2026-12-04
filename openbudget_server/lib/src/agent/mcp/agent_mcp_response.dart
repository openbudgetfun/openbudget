import 'package:serverpod/serverpod.dart';

/// One HTTP answer from `AgentMcpHandler` or `AgentOAuthService`.
///
/// The route adapters turn this into a Relic response without knowing
/// anything about the protocol.
class AgentMcpResponse {
  const AgentMcpResponse({
    required this.statusCode,
    this.body = '',
    this.headers = const {},
  });

  final int statusCode;

  /// The response body, or an empty string when the response has no body.
  final String body;

  /// Extra response headers, keyed by their lower-case names.
  final Map<String, String> headers;

  /// The Relic response, with [extraHeaders] added.
  ///
  /// Relic sets `content-type` from the body, so that header becomes the
  /// body's MIME type instead of a header.
  Result toRelic({Map<String, String> extraHeaders = const {}}) {
    final contentType = headers['content-type'];
    final mimeType = contentType == null
        ? null
        : MimeType.parse(contentType.split(';').first.trim());
    return Response(
      statusCode,
      body: body.isEmpty ? null : Body.fromString(body, mimeType: mimeType),
      headers: Headers.fromMap({
        for (final entry in {...headers, ...extraHeaders}.entries)
          if (entry.key != 'content-type') entry.key: [entry.value],
      }),
    );
  }
}
