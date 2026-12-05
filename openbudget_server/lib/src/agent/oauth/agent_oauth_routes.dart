import 'dart:convert';

import 'package:openbudget_server/src/agent/mcp/agent_mcp_response.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_config.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_rate_limiter.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_service.dart';
import 'package:serverpod/serverpod.dart';

/// Which OAuth or discovery document a route serves.
enum AgentOAuthRouteKind {
  protectedResource,
  authorizationServer,
  register,
  authorize,
  token,
  revoke,
}

/// Thin Relic adapter for [AgentOAuthService].
///
/// Discovery, registration and token calls come from AI apps' servers and
/// from browser-based MCP clients, so they answer CORS preflights for any
/// origin. They carry no cookies and every token is a bearer secret, so a
/// wildcard origin exposes nothing.
class AgentOAuthRoute extends Route {
  AgentOAuthRoute(this.kind, {AgentOAuthService? service})
    : _service = service ?? AgentOAuthService(),
      super(methods: _methodsFor(kind));

  final AgentOAuthRouteKind kind;
  final AgentOAuthService _service;

  /// One limiter for every OAuth route on this server instance.
  static AgentOAuthRateLimiter rateLimiter = AgentOAuthRateLimiter();

  /// Adds every OAuth and discovery route to [webServer].
  static void addAll(WebServer webServer) {
    void add(AgentOAuthRouteKind kind, String path) =>
        webServer.addRoute(AgentOAuthRoute(kind), path);

    add(
      AgentOAuthRouteKind.protectedResource,
      '/.well-known/oauth-protected-resource',
    );
    add(
      AgentOAuthRouteKind.protectedResource,
      '/.well-known/oauth-protected-resource/mcp',
    );
    add(
      AgentOAuthRouteKind.authorizationServer,
      '/.well-known/oauth-authorization-server',
    );
    add(AgentOAuthRouteKind.register, '/oauth/register');
    add(AgentOAuthRouteKind.authorize, '/oauth/authorize');
    add(AgentOAuthRouteKind.token, '/oauth/token');
    add(AgentOAuthRouteKind.revoke, '/oauth/revoke');
  }

  static Set<Method> _methodsFor(AgentOAuthRouteKind kind) => switch (kind) {
    AgentOAuthRouteKind.protectedResource ||
    AgentOAuthRouteKind.authorizationServer => {Method.get, Method.options},
    AgentOAuthRouteKind.authorize => {Method.get},
    AgentOAuthRouteKind.register ||
    AgentOAuthRouteKind.token ||
    AgentOAuthRouteKind.revoke => {Method.post, Method.options},
  };

  @override
  Future<Result> handleCall(Session session, Request request) async {
    if (request.method == Method.options) {
      return _toResponse(const AgentMcpResponse(statusCode: 204), cors: true);
    }
    if (!rateLimiter.allow(kind.name, _clientAddress(session, request))) {
      return _toResponse(
        kind == AgentOAuthRouteKind.authorize
            ? AgentOAuthService.tooManyRequestsPage()
            : AgentOAuthService.tooManyRequests(),
        cors: kind != AgentOAuthRouteKind.authorize,
      );
    }
    try {
      return await _handle(session, request);
    } on MaxBodySizeExceeded {
      return _toResponse(
        const AgentMcpResponse(statusCode: 413, body: 'Request too large'),
        cors: kind != AgentOAuthRouteKind.authorize,
      );
    }
  }

  Future<Result> _handle(Session session, Request request) async {
    final config = AgentOAuthConfig.of(session);
    if (config == null) {
      return _toResponse(
        const AgentMcpResponse(statusCode: 404, body: 'Not found'),
        cors: true,
      );
    }

    final result = switch (kind) {
      AgentOAuthRouteKind.protectedResource => _document(
        AgentOAuthService.protectedResourceMetadata(config),
      ),
      AgentOAuthRouteKind.authorizationServer => _document(
        AgentOAuthService.authorizationServerMetadata(config),
      ),
      AgentOAuthRouteKind.register => await _service.register(
        session,
        config,
        await _bodyText(request),
      ),
      AgentOAuthRouteKind.authorize => await _service.authorize(
        session,
        config,
        request.url.queryParameters,
      ),
      AgentOAuthRouteKind.token => await _service.token(
        session,
        config,
        await _form(request),
        authorization: _header(request, 'authorization'),
      ),
      AgentOAuthRouteKind.revoke => await _service.revoke(
        session,
        config,
        await _form(request),
      ),
    };
    return _toResponse(
      result,
      cors: kind != AgentOAuthRouteKind.authorize,
    );
  }

  static AgentMcpResponse _document(Map<String, Object?> body) =>
      AgentMcpResponse(
        statusCode: 200,
        body: jsonEncode(body),
        headers: const {
          'content-type': 'application/json',
          'cache-control': 'public, max-age=300',
        },
      );

  /// Reads a form body. A JSON body is accepted too, for clients that send
  /// one by mistake.
  static Future<Map<String, String>> _form(Request request) async {
    final text = await _bodyText(request);
    final trimmed = text.trimLeft();
    if (trimmed.startsWith('{')) {
      try {
        final decoded = jsonDecode(trimmed);
        if (decoded is Map<String, Object?>) {
          return {
            for (final entry in decoded.entries)
              if (entry.value is String) entry.key: entry.value! as String,
          };
        }
      } on FormatException {
        return const {};
      }
    }
    try {
      return Uri.splitQueryString(text);
    } on FormatException {
      return const {};
    }
  }

  /// The largest body an OAuth route reads. Registrations and token
  /// requests are a few hundred bytes; these routes answer anyone, so the
  /// body is capped before it is buffered.
  static const int maxBodyBytes = 64 * 1024;

  static Future<String> _bodyText(Request request) async {
    final bytes = await request.body.readAll(
      maxLength: maxBodyBytes,
    );
    return utf8.decode(bytes, allowMalformed: true);
  }

  static String? _header(Request request, String name) {
    for (final entry in request.headers.toMap().entries) {
      if (entry.key.toLowerCase() == name && entry.value.isNotEmpty) {
        return entry.value.first;
      }
    }
    return null;
  }

  static String _clientAddress(Session session, Request request) {
    final hops = int.tryParse(
      session.passwords[AgentOAuthRateLimiter.trustedProxyHopsPassword]
              ?.trim() ??
          '',
    );
    return AgentOAuthRateLimiter.clientAddress(
      remote: request.connectionInfo.remote.address.toString(),
      forwardedFor: [
        for (final entry in request.headers.toMap().entries)
          if (entry.key.toLowerCase() == 'x-forwarded-for') ...entry.value,
      ].join(','),
      trustedHops: hops ?? 0,
    );
  }

  static Result _toResponse(AgentMcpResponse result, {required bool cors}) =>
      result.toRelic(
        extraHeaders: cors
            ? const {
                'access-control-allow-origin': '*',
                'access-control-allow-methods': 'GET, POST, OPTIONS',
                'access-control-allow-headers':
                    'authorization, content-type, mcp-protocol-version',
              }
            : const {},
      );
}
