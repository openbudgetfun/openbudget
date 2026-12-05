import 'dart:convert';
import 'dart:typed_data';

import 'package:openbudget_server/src/agent/mcp/agent_mcp_handler.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_response.dart';
import 'package:serverpod/serverpod.dart';

/// Thin Relic adapter for [AgentMcpHandler].
///
/// It copies the method, body and the two headers the protocol uses, then
/// turns the handler's result into an HTTP response. It never logs request
/// bodies or credentials.
class AgentMcpRoute extends Route {
  AgentMcpRoute({AgentMcpHandler? handler})
    : _handler = handler ?? AgentMcpHandler(),
      super(methods: {Method.post, Method.get, Method.delete});

  final AgentMcpHandler _handler;

  /// The largest request body `/mcp` reads: far above any tool call, and
  /// checked before the token, since anyone can send one.
  static const int maxBodyBytes = 1024 * 1024;

  @override
  Future<Result> handleCall(Session session, Request request) async {
    final Uint8List bytes;
    try {
      bytes = await request.body.readAll(maxLength: maxBodyBytes);
    } on MaxBodySizeExceeded {
      return _response(
        const AgentMcpResponse(statusCode: 413, body: 'Request too large'),
      );
    }
    final body = utf8.decode(bytes, allowMalformed: true);
    final headers = _headers(request);
    final result = await _handler.handle(
      session,
      httpMethod: request.method.value,
      rawBody: body,
      headers: headers,
    );
    return _response(result);
  }
}

Map<String, String> _headers(Request request) => {
  for (final entry in request.headers.toMap().entries)
    entry.key.toLowerCase(): entry.value.first,
};

Result _response(AgentMcpResponse result) => result.toRelic();
