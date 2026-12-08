import 'dart:convert';

import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/agent/mcp/agent_access_token_service.dart';
import 'package:openbudget_server/src/agent/mcp/agent_control_tools.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_guide.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_rate_limiter.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_response.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_config.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_service.dart';
import 'package:openbudget_server/src/agent/views/agent_view_tools.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// Who is calling through the MCP gateway and what they may do.
class AgentMcpCaller {
  const AgentMcpCaller({
    required this.userId,
    required this.level,
    required this.key,
    required this.authId,
    required this.viaOAuth,
    this.clientId,
    this.clientName,
  });

  final UuidValue userId;
  final AgentAccessLevel level;

  /// The token or grant id, for rate limiting.
  final UuidValue key;

  /// How the request authenticated, recorded on the session.
  final String authId;

  /// Whether the caller signed in with OAuth rather than a personal token.
  final bool viaOAuth;

  /// The OAuth client id, when the caller signed in with OAuth.
  final String? clientId;

  /// The personal access token's name. OAuth callers look the app's name
  /// up from [clientId] when it is needed.
  final String? clientName;
}

/// The data side of OpenBudget's MCP server.
///
/// The MCP protocol itself (`/mcp`: versions, discovery, tool lists, scope
/// checks, browser origins and MCP Apps) is served by the Kit server with
/// LeptosKit's `leptoskit_mcp`. That server forwards each request's bearer
/// token here, to `POST /agent/v1/mcp-gateway`, for the four things only
/// Dart can do:
///
/// - `caller/get`: check an OAuth access token (`oba_`) or personal access
///   token (`obk_`) and say whose it is and which level it carries.
/// - `tools/call`, `prompts/get` and `resources/read`: run one tool, prompt
///   or resource read as the token's owner.
///
/// Requests and answers use JSON-RPC 2.0 shapes so results pass through to
/// the MCP client unchanged. The token is checked again on every request and
/// tools stay limited to the token's level, so the Kit server cannot widen
/// what a connection may do. The gateway talks to servers, not browsers: a
/// request with an `Origin` header is refused.
///
/// Tool, prompt and resource lists are not served here. `toolsFor`,
/// [AgentMcpGuide.prompts] and [AgentMcpGuide.resources] are written into
/// the Kit server's catalog by `tool/generate_integrations.dart`.
class AgentMcpGateway {
  AgentMcpGateway({
    this.registry = const AgentToolRegistry(),
    this.control = const AgentControlTools(),
    AgentViewTools? views,
    AgentAccessTokenService? tokens,
    AgentOAuthService? oauth,
    AgentMcpRateLimiter? rateLimiter,
    DateTime Function()? clock,
  }) : views = views ?? AgentViewTools(clock: clock),
       _tokens = tokens ?? AgentAccessTokenService(clock: clock),
       _oauth = oauth ?? AgentOAuthService(clock: clock),
       _rateLimiter = rateLimiter ?? AgentMcpRateLimiter(clock: clock);

  static const String serverName = 'openbudget';
  static const String serverTitle = 'OpenBudget';
  static const String serverVersion = '2.0.0';
  static const String websiteUrl =
      'https://github.com/openbudgetfun/openbudget';

  final AgentToolRegistry registry;
  final AgentControlTools control;

  /// Tools whose results the Kit server shows as views.
  final AgentViewTools views;
  final AgentAccessTokenService _tokens;
  final AgentOAuthService _oauth;
  final AgentMcpRateLimiter _rateLimiter;

  /// Handles one gateway request.
  ///
  /// [headers] holds the request headers keyed by lower-case name;
  /// [authorization] and [origin] override the matching entries. Tokens,
  /// headers and tool results are never logged.
  Future<AgentMcpResponse> handle(
    Session session, {
    required String httpMethod,
    required String rawBody,
    String? authorization,
    String? origin,
    Map<String, String> headers = const {},
  }) async {
    if (httpMethod.toUpperCase() != 'POST') {
      return _error(
        405,
        null,
        -32600,
        'Method not allowed',
        headers: const {'allow': 'POST'},
      );
    }

    if ((origin ?? headers['origin']) != null) {
      return _error(403, null, -32600, 'Origin not allowed');
    }

    final config = AgentOAuthConfig.of(session);
    final bearer = authorization ?? headers['authorization'];
    final caller = await _authenticate(session, config, bearer);
    if (caller == null) {
      return _error(
        401,
        null,
        -32001,
        'Unauthorized',
        headers: {
          'www-authenticate': AgentOAuthService.challenge(
            config,
            error: AgentAccessTokenService.bearerToken(bearer) == null
                ? null
                : 'invalid_token',
          ),
        },
      );
    }

    if (!_rateLimiter.allow(caller.key)) {
      return _error(
        429,
        null,
        -32600,
        'Too many requests',
        headers: const {'retry-after': '60'},
      );
    }

    final Object? decoded;
    try {
      decoded = jsonDecode(rawBody);
    } on FormatException {
      return _error(400, null, -32700, 'Parse error');
    }
    if (decoded is! Map<String, Object?>) {
      return _error(400, null, -32600, 'Invalid Request');
    }

    // Tools, prompts and resources read the caller's identity from the
    // session through the app's services. A valid token stands in for its
    // owner's session, so the MCP path has exactly the authority the person
    // has in the app.
    session.updateAuthenticated(
      AuthenticationInfo(
        caller.userId.toString(),
        const {},
        authId: caller.authId,
      ),
    );
    return _dispatch(session, config, caller, decoded);
  }

  Future<AgentMcpCaller?> _authenticate(
    Session session,
    AgentOAuthConfig? config,
    String? authorization,
  ) async {
    final secret = AgentAccessTokenService.bearerToken(authorization);
    if (secret == null) return null;
    if (AgentOAuthService.isAccessToken(secret)) {
      if (config == null) return null;
      final caller = await _oauth.authenticate(session, config, secret);
      if (caller == null) return null;
      return AgentMcpCaller(
        userId: caller.userId,
        level: caller.accessLevel,
        key: caller.grant.id!,
        authId: 'agent-oauth-grant:${caller.grant.id}',
        viaOAuth: true,
        clientId: caller.grant.clientId,
      );
    }
    final token = await _tokens.authenticate(session, authorization);
    if (token == null) return null;
    return AgentMcpCaller(
      userId: token.userId,
      level: token.canWrite
          ? AgentAccessLevel.write
          : token.canPropose
          ? AgentAccessLevel.propose
          : AgentAccessLevel.read,
      key: token.id!,
      authId: 'agent-access-token:${token.id}',
      viaOAuth: false,
      clientName: token.name,
    );
  }

  Future<AgentMcpResponse> _dispatch(
    Session session,
    AgentOAuthConfig? config,
    AgentMcpCaller caller,
    Map<String, Object?> request,
  ) async {
    final id = request['id'];
    final method = request['method'];
    final validId = id is String || id is num;
    if (request['jsonrpc'] != '2.0' ||
        method is! String ||
        method.isEmpty ||
        !validId) {
      return _error(400, validId ? id : null, -32600, 'Invalid Request');
    }

    final params = request['params'];
    if (params != null && params is! Map<String, Object?>) {
      return _error(200, id, -32602, 'Invalid params');
    }
    final values = (params as Map<String, Object?>?) ?? const {};

    switch (method) {
      case 'caller/get':
        return _result(id, await _callerView(session, caller));
      case 'tools/call':
        return _callTool(session, config, caller, id, values);
      case 'prompts/get':
        return _getPrompt(session, caller, id, values);
      case 'resources/read':
        return _readResource(session, caller, id, values);
      default:
        return _error(200, id, -32601, 'Method not found');
    }
  }

  /// The AI app's name: the OAuth client's, or the token's label.
  static Future<String?> _appName(
    Session session,
    AgentMcpCaller caller,
  ) async {
    final clientId = caller.clientId;
    return clientId == null
        ? caller.clientName
        : (await AgentOAuthClient.db.findFirstRow(
            session,
            where: (t) => t.clientId.equals(clientId),
          ))?.clientName;
  }

  static Future<Map<String, Object?>> _callerView(
    Session session,
    AgentMcpCaller caller,
  ) async {
    final clientId = caller.clientId;
    final clientName = await _appName(session, caller);
    return {
      'userId': caller.userId.toString(),
      'level': caller.level.name,
      'scopes': AgentOAuthService.scopeFor(caller.level).split(' '),
      'grantId': caller.key.toString(),
      'auth': caller.viaOAuth ? 'oauth' : 'token',
      'clientId': ?clientId,
      'clientName': ?clientName,
    };
  }

  // Tools ------------------------------------------------------------------

  /// Every tool a connection at [level] may call, as MCP `tools/list`
  /// entries. The Kit server's catalog and the plugin packages' tool tables
  /// are generated from this.
  List<Map<String, Object?>> toolsFor(AgentAccessLevel level) {
    final canPropose = level != AgentAccessLevel.read;
    return [
      for (final tool in registry.definitions(canPropose: canPropose))
        _registryTool(tool),
      for (final spec in AgentControlTools.specs)
        if (AgentOAuthService.covers(level, spec.level)) _specTool(spec),
      for (final spec in AgentViewTools.specs)
        if (AgentOAuthService.covers(level, spec.level)) _specTool(spec),
    ];
  }

  /// Every tool with the level it needs, for the Kit server's catalog.
  /// Tools marked `view` return a `view` object the Kit server renders.
  List<Map<String, Object?>> catalogTools() => [
    for (final tool in toolsFor(AgentAccessLevel.write))
      {
        ...tool,
        'level': _levelOf(tool['name']! as String)!.name,
        if (AgentViewTools.shows(tool['name']! as String)) 'view': true,
      },
  ];

  Set<String> _toolNames(AgentMcpCaller caller) => {
    for (final tool in toolsFor(caller.level)) tool['name']! as String,
  };

  static Map<String, Object?> _registryTool(Map<String, Object?> tool) {
    final function = tool['function']! as Map<String, Object?>;
    final name = function['name']! as String;
    final propose = name.startsWith('propose_');
    return {
      'name': name,
      'title': _registryTitles[name] ?? name,
      'description': function['description'],
      'inputSchema': function['parameters'],
      'annotations': {
        'title': _registryTitles[name] ?? name,
        'readOnlyHint': !propose,
        'destructiveHint': false,
        'idempotentHint': !propose,
        'openWorldHint': false,
      },
      'securitySchemes': [
        {
          'type': 'oauth2',
          'scopes': [
            AgentOAuthService.readScope,
            if (propose) AgentOAuthService.proposeScope,
          ],
        },
      ],
    };
  }

  static Map<String, Object?> _specTool(AgentToolSpec spec) => {
    'name': spec.name,
    'title': spec.title,
    'description': spec.description,
    'inputSchema': spec.inputSchema,
    'annotations': {
      'title': spec.title,
      'readOnlyHint': spec.readOnly,
      'destructiveHint': spec.destructive,
      'idempotentHint': spec.readOnly || spec.idempotent,
      'openWorldHint': false,
    },
    'securitySchemes': [
      {
        'type': 'oauth2',
        'scopes': AgentOAuthService.scopeFor(spec.level).split(' '),
      },
    ],
  };

  static const Map<String, String> _registryTitles = {
    'list_entities': 'List budgets',
    'list_envelopes': 'Read the envelope plan',
    'search_transactions': 'Search transactions',
    'get_tax_report': 'Read the tax report',
    'list_tax_categories': 'List tax categories',
    'search_knowledge': 'Search OpenBudget knowledge',
    'get_net_worth': 'Read net worth',
    'get_spending_summary': 'Summarise spending',
    'get_tax_calendar': 'Read tax deadlines',
    'get_tax_summary': 'Read the tax summary',
    'list_notices': 'Read fines, penalties and fee notices',
    'review_fines_and_fees': 'Review what fines and fees cost',
    'propose_move_money': 'Suggest moving money',
    'propose_transaction_tax_category': 'Suggest a tax category',
    'propose_envelope_tax_category': "Suggest an envelope's tax category",
  };

  Future<AgentMcpResponse> _callTool(
    Session session,
    AgentOAuthConfig? config,
    AgentMcpCaller caller,
    Object? id,
    Map<String, Object?> values,
  ) async {
    final name = values['name'];
    if (name is! String || name.trim().isEmpty) {
      return _error(200, id, -32602, 'Invalid params');
    }
    final argumentsValue = values['arguments'];
    if (argumentsValue != null && argumentsValue is! Map<String, Object?>) {
      return _error(200, id, -32602, 'Invalid params');
    }
    final arguments =
        (argumentsValue as Map<String, Object?>?) ?? const <String, Object?>{};

    final toolName = name.trim();
    if (!_toolNames(caller).contains(toolName)) {
      final needed = _levelOf(toolName);
      if (needed != null) {
        return _result(id, _needsAccess(config, caller, toolName, needed));
      }
      return _error(200, id, -32602, 'Unknown tool "$toolName"');
    }

    final context = AgentToolContext(
      session: session,
      userId: caller.userId,
      canPropose: caller.level != AgentAccessLevel.read,
    );
    var text = AgentViewTools.handles(toolName)
        ? await views.call(
            context,
            toolName,
            arguments,
            appName: await _appName(session, caller),
          )
        : AgentControlTools.handles(toolName)
        ? await control.call(context, toolName, arguments)
        : await registry.call(context, toolName, arguments);
    if (AgentViewTools.decorates(toolName)) {
      text = await views.decorate(
        context,
        toolName,
        arguments,
        text,
        appName: await _appName(session, caller),
      );
    }
    final structured = _decodeObject(text);
    return _result(id, {
      'content': [
        {'type': 'text', 'text': text},
      ],
      'structuredContent': ?structured,
      'isError': structured == null || structured.containsKey('error'),
    });
  }

  /// The level a known tool needs, or null for an unknown name.
  AgentAccessLevel? _levelOf(String name) {
    final spec = AgentControlTools.spec(name) ?? AgentViewTools.spec(name);
    if (spec != null) return spec.level;
    final all = registry.definitions(canPropose: true);
    for (final tool in all) {
      final function = tool['function']! as Map<String, Object?>;
      if (function['name'] == name) {
        return name.startsWith('propose_')
            ? AgentAccessLevel.propose
            : AgentAccessLevel.read;
      }
    }
    return null;
  }

  /// A tool error that tells the model, and for OAuth the client, which
  /// access the tool needs. OAuth clients get the step-up challenge in
  /// `_meta["mcp/www_authenticate"]`.
  Map<String, Object?> _needsAccess(
    AgentOAuthConfig? config,
    AgentMcpCaller caller,
    String toolName,
    AgentAccessLevel needed,
  ) {
    final what = switch (needed) {
      AgentAccessLevel.write => 'full control',
      AgentAccessLevel.propose => 'permission to suggest changes',
      AgentAccessLevel.read => 'read access',
    };
    final how = caller.viaOAuth
        ? 'Reconnect OpenBudget from your AI app and choose $what.'
        : 'Create a token with $what in OpenBudget.';
    return {
      'content': [
        {
          'type': 'text',
          'text':
              'This connection cannot use "$toolName": it needs $what. $how',
        },
      ],
      'isError': true,
      if (caller.viaOAuth)
        '_meta': {
          'mcp/www_authenticate': [
            AgentOAuthService.challenge(
              config,
              error: 'insufficient_scope',
              scope: AgentOAuthService.scopeFor(needed),
            ),
          ],
        },
    };
  }

  // Prompts and resources --------------------------------------------------

  Future<AgentMcpResponse> _getPrompt(
    Session session,
    AgentMcpCaller caller,
    Object? id,
    Map<String, Object?> values,
  ) async {
    final name = values['name'];
    final rawArguments = values['arguments'];
    if (name is! String ||
        (rawArguments != null && rawArguments is! Map<String, Object?>)) {
      return _error(200, id, -32602, 'Invalid params');
    }
    final arguments = <String, String>{
      for (final entry
          in ((rawArguments as Map<String, Object?>?) ?? const {}).entries)
        if (entry.value is String && (entry.value! as String).isNotEmpty)
          entry.key: entry.value! as String,
    };
    try {
      final prompt = await AgentMcpGuide.getPrompt(
        session,
        userId: caller.userId,
        level: caller.level,
        name: name,
        arguments: arguments,
      );
      if (prompt == null) {
        return _error(200, id, -32602, 'Unknown prompt "$name"');
      }
      return _result(id, prompt);
    } on FormatException catch (error) {
      return _error(200, id, -32602, error.message);
    } on NotFoundException catch (error) {
      return _error(200, id, -32602, error.message);
    }
  }

  Future<AgentMcpResponse> _readResource(
    Session session,
    AgentMcpCaller caller,
    Object? id,
    Map<String, Object?> values,
  ) async {
    final uri = values['uri'];
    if (uri is! String) return _error(200, id, -32602, 'Invalid params');
    try {
      final resource = await AgentMcpGuide.read(
        session,
        userId: caller.userId,
        level: caller.level,
        uri: uri,
      );
      if (resource == null) {
        return _error(
          200,
          id,
          -32002,
          'Resource not found',
          data: {'uri': uri},
        );
      }
      return _result(id, resource);
    } on FormatException {
      return _error(200, id, -32002, 'Resource not found', data: {'uri': uri});
    } on NotFoundException {
      return _error(200, id, -32002, 'Resource not found', data: {'uri': uri});
    }
  }

  // Helpers ----------------------------------------------------------------

  static Map<String, Object?>? _decodeObject(String text) {
    try {
      final decoded = jsonDecode(text);
      return decoded is Map<String, Object?> ? decoded : null;
    } on FormatException {
      return null;
    }
  }

  static AgentMcpResponse _result(Object? id, Object? result) =>
      AgentMcpResponse(
        statusCode: 200,
        body: jsonEncode({'jsonrpc': '2.0', 'id': id, 'result': result}),
        headers: const {
          'content-type': 'application/json',
          'cache-control': 'no-store',
        },
      );

  static AgentMcpResponse _error(
    int statusCode,
    Object? id,
    int code,
    String message, {
    Map<String, String> headers = const {},
    Object? data,
  }) => AgentMcpResponse(
    statusCode: statusCode,
    body: jsonEncode({
      'jsonrpc': '2.0',
      'id': id,
      'error': {'code': code, 'message': message, 'data': ?data},
    }),
    headers: {
      'content-type': 'application/json',
      'cache-control': 'no-store',
      ...headers,
    },
  );
}
