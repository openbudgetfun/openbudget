import 'dart:convert';
import 'dart:typed_data';

import 'package:openbudget_server/src/agent/mcp/agent_mcp_gateway.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_response.dart';
import 'package:serverpod/serverpod.dart';

/// Thin Relic adapter for [AgentMcpGateway], mounted at [mountPath].
///
/// It copies the method, body and headers, then turns the gateway's result
/// into an HTTP response. It never logs request bodies or credentials.
class AgentMcpGatewayRoute extends Route {
  AgentMcpGatewayRoute({AgentMcpGateway? gateway})
    : _gateway = gateway ?? AgentMcpGateway(),
      super(methods: {Method.post, Method.get, Method.delete});

  /// Where the Kit server reaches the gateway.
  static const String mountPath = '/agent/v1/mcp-gateway';

  final AgentMcpGateway _gateway;

  /// The largest request body the gateway reads: far above any tool call,
  /// and checked before the token, since anyone can send one.
  static const int maxBodyBytes = 1024 * 1024;

  @override
  Future<Result> handleCall(Session session, Request request) async {
    final Uint8List bytes;
    try {
      bytes = await request.body.readAll(maxLength: maxBodyBytes);
    } on MaxBodySizeExceeded {
      return const AgentMcpResponse(
        statusCode: 413,
        body: 'Request too large',
      ).toRelic();
    }
    final body = utf8.decode(bytes, allowMalformed: true);
    final result = await _gateway.handle(
      session,
      httpMethod: request.method.value,
      rawBody: body,
      headers: {
        for (final entry in request.headers.toMap().entries)
          entry.key.toLowerCase(): entry.value.first,
      },
    );
    return result.toRelic();
  }
}
