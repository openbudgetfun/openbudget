import 'dart:convert';

import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/agent/mcp/agent_access_token_service.dart';
import 'package:openbudget_server/src/agent/mcp/agent_control_tools.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_guide.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_rate_limiter.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_response.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_config.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// Who is calling the MCP server and what they may do.
class AgentMcpCaller {
  const AgentMcpCaller({
    required this.userId,
    required this.level,
    required this.key,
    required this.authId,
    required this.viaOAuth,
  });

  final UuidValue userId;
  final AgentAccessLevel level;

  /// The token or grant id, for rate limiting.
  final UuidValue key;

  /// How the request authenticated, recorded on the session.
  final String authId;

  /// Whether the caller signed in with OAuth rather than a personal token.
  final bool viaOAuth;
}

/// The MCP Streamable HTTP protocol for OpenBudget.
///
/// The handler is dual-era. A request whose params carry
/// `_meta["io.modelcontextprotocol/protocolVersion"]` is served statelessly
/// under revision 2026-07-28, with its headers checked against the body. An
/// `initialize` request selects the legacy revisions (2025-11-25 back to
/// 2024-11-05). The server keeps no session either way, so both eras are
/// served by the same code on any instance.
///
/// Requests authenticate with an OAuth access token (`oba_`) from
/// [AgentOAuthService] or a personal access token (`obk_`) from
/// [AgentAccessTokenService]. Tool calls run with the owner's identity, so
/// they see exactly the data the person sees in the app and nothing else.
class AgentMcpHandler {
  AgentMcpHandler({
    this.registry = const AgentToolRegistry(),
    this.control = const AgentControlTools(),
    AgentAccessTokenService? tokens,
    AgentOAuthService? oauth,
    AgentMcpRateLimiter? rateLimiter,
    DateTime Function()? clock,
  }) : _tokens = tokens ?? AgentAccessTokenService(clock: clock),
       _oauth = oauth ?? AgentOAuthService(clock: clock),
       _rateLimiter = rateLimiter ?? AgentMcpRateLimiter(clock: clock);

  static const String serverName = 'openbudget';
  static const String serverTitle = 'OpenBudget';
  static const String serverVersion = '2.0.0';

  /// The stateless revision, served from per-request metadata.
  static const String modernProtocolVersion = '2026-07-28';

  /// The default for an `initialize` that asks for an unknown version.
  static const String defaultProtocolVersion = '2025-11-25';

  /// Revisions served through `initialize`.
  static const List<String> legacyProtocolVersions = [
    '2025-11-25',
    '2025-06-18',
    '2025-03-26',
    '2024-11-05',
  ];

  static const List<String> supportedProtocolVersions = [
    modernProtocolVersion,
    ...legacyProtocolVersions,
  ];

  static const String _metaVersion = 'io.modelcontextprotocol/protocolVersion';
  static const String _metaServerInfo = 'io.modelcontextprotocol/serverInfo';

  /// The password holding the comma-separated origins allowed to call `/mcp`.
  static const String allowedOriginsPassword = 'mcpAllowedOrigins';

  final AgentToolRegistry registry;
  final AgentControlTools control;
  final AgentAccessTokenService _tokens;
  final AgentOAuthService _oauth;
  final AgentMcpRateLimiter _rateLimiter;

  /// Handles one MCP request.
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
    final config = AgentOAuthConfig.of(session);
    if (httpMethod.toUpperCase() != 'POST') {
      return _error(
        405,
        null,
        -32600,
        'Method not allowed',
        headers: const {'allow': 'POST'},
      );
    }

    if (!_originAllowed(session, origin ?? headers['origin'])) {
      return _error(403, null, -32600, 'Origin not allowed');
    }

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
    return _dispatch(session, config, caller, decoded, headers);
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
    );
  }

  Future<AgentMcpResponse> _dispatch(
    Session session,
    AgentOAuthConfig? config,
    AgentMcpCaller caller,
    Map<String, Object?> request,
    Map<String, String> headers,
  ) async {
    final id = request['id'];
    final method = request['method'];
    final isNotification = !request.containsKey('id');
    final validId = id == null || id is String || id is num;
    if (request['jsonrpc'] != '2.0' ||
        method is! String ||
        method.isEmpty ||
        (!isNotification && !validId)) {
      return _error(400, isNotification ? null : id, -32600, 'Invalid Request');
    }

    // Notifications never receive a response body.
    if (isNotification) return const AgentMcpResponse(statusCode: 202);

    final params = request['params'];
    if (params != null && params is! Map<String, Object?>) {
      return _error(200, id, -32602, 'Invalid params');
    }
    final values = (params as Map<String, Object?>?) ?? const {};
    final meta = values['_meta'];
    final requested = meta is Map<String, Object?> ? meta[_metaVersion] : null;
    final modern = requested != null;

    if (modern) {
      if (requested != modernProtocolVersion) {
        return _error(
          400,
          id,
          -32022,
          'Unsupported protocol version',
          data: {
            'supported': supportedProtocolVersions,
            'requested': requested,
          },
        );
      }
      final mismatch = _headerMismatch(method, values, headers);
      if (mismatch != null) return _error(400, id, -32020, mismatch);
    }

    Map<String, Object?> done(Map<String, Object?> result) =>
        modern ? {'resultType': 'complete', ...result} : result;

    switch (method) {
      case 'initialize':
        return _initialize(id, values, caller);
      case 'server/discover':
        return _result(id, done(_discover(caller)));
      case 'ping':
        return _result(id, done(const {}));
      case 'tools/list':
        return _result(id, done({'tools': _tools(caller)}));
      case 'tools/call':
        return _callTool(session, config, caller, id, values, done);
      case 'prompts/list':
        return _result(id, done({'prompts': AgentMcpGuide.prompts()}));
      case 'prompts/get':
        return _getPrompt(session, caller, id, values, done);
      case 'resources/list':
        return _result(id, done({'resources': AgentMcpGuide.resources()}));
      case 'resources/templates/list':
        return _result(
          id,
          done({'resourceTemplates': AgentMcpGuide.resourceTemplates()}),
        );
      case 'resources/read':
        return _readResource(session, caller, id, values, done);
      default:
        return _error(modern ? 404 : 200, id, -32601, 'Method not found');
    }
  }

  /// The 2026-07-28 header checks: the version, method and name headers
  /// must be present and agree with the body.
  static String? _headerMismatch(
    String method,
    Map<String, Object?> params,
    Map<String, String> headers,
  ) {
    if (headers['mcp-protocol-version'] != modernProtocolVersion) {
      return 'Header mismatch: MCP-Protocol-Version must be $modernProtocolVersion';
    }
    if (headers['mcp-method'] != method) {
      return 'Header mismatch: Mcp-Method must match the body method';
    }
    final source = switch (method) {
      'tools/call' || 'prompts/get' => params['name'],
      'resources/read' => params['uri'],
      _ => null,
    };
    if (source != null) {
      final header = _decodeHeader(headers['mcp-name']);
      if (header != source) {
        return 'Header mismatch: Mcp-Name must match the body';
      }
    }
    return null;
  }

  static String? _decodeHeader(String? value) {
    if (value == null) return null;
    final match = RegExp(r'^=\?base64\?(.*)\?=$').firstMatch(value);
    if (match == null) return value;
    try {
      return utf8.decode(base64.decode(match.group(1)!));
    } on FormatException {
      return null;
    }
  }

  Map<String, Object?> _capabilities() => {
    'tools': {'listChanged': false},
    'prompts': {'listChanged': false},
    'resources': {'listChanged': false, 'subscribe': false},
  };

  Map<String, Object?> _serverInfo() => {
    'name': serverName,
    'title': serverTitle,
    'version': serverVersion,
    'websiteUrl': 'https://github.com/openbudgetfun/openbudget',
  };

  Map<String, Object?> _discover(AgentMcpCaller caller) => {
    'supportedVersions': supportedProtocolVersions,
    'capabilities': _capabilities(),
    '_meta': {_metaServerInfo: _serverInfo()},
    'instructions': AgentMcpGuide.instructions(caller.level),
  };

  AgentMcpResponse _initialize(
    Object? id,
    Map<String, Object?> values,
    AgentMcpCaller caller,
  ) {
    final requested = values['protocolVersion'];
    final version =
        requested is String && legacyProtocolVersions.contains(requested)
        ? requested
        : defaultProtocolVersion;
    return _result(id, {
      'protocolVersion': version,
      'capabilities': _capabilities(),
      'serverInfo': _serverInfo(),
      'instructions': AgentMcpGuide.instructions(caller.level),
    });
  }

  // Tools ------------------------------------------------------------------

  /// Every tool the caller may use, with annotations.
  ///
  /// A connection only sees tools within its access level, so a model never
  /// plans a change it cannot make.
  List<Map<String, Object?>> _tools(AgentMcpCaller caller) =>
      toolsFor(caller.level);

  /// Every tool a connection at [level] sees, as `tools/list` returns them.
  /// The plugin packages' tool tables are generated from this.
  List<Map<String, Object?>> toolsFor(AgentAccessLevel level) {
    final canPropose = level != AgentAccessLevel.read;
    return [
      for (final tool in registry.definitions(canPropose: canPropose))
        _registryTool(tool),
      for (final spec in AgentControlTools.specs)
        if (AgentOAuthService.covers(level, spec.level)) _specTool(spec),
    ];
  }

  Set<String> _toolNames(AgentMcpCaller caller) => {
    for (final tool in _tools(caller)) tool['name']! as String,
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
    Map<String, Object?> Function(Map<String, Object?>) done,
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
        return _result(
          id,
          done(_needsAccess(config, caller, toolName, needed)),
        );
      }
      return _error(200, id, -32602, 'Unknown tool "$toolName"');
    }

    final context = AgentToolContext(
      session: session,
      userId: caller.userId,
      canPropose: caller.level != AgentAccessLevel.read,
    );
    final text = AgentControlTools.handles(toolName)
        ? await control.call(context, toolName, arguments)
        : await registry.call(context, toolName, arguments);
    final structured = _decodeObject(text);
    return _result(
      id,
      done({
        'content': [
          {'type': 'text', 'text': text},
        ],
        'structuredContent': ?structured,
        'isError': structured == null || structured.containsKey('error'),
      }),
    );
  }

  /// The level a known tool needs, or null for an unknown name.
  AgentAccessLevel? _levelOf(String name) {
    final spec = AgentControlTools.spec(name);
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
    Map<String, Object?> Function(Map<String, Object?>) done,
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
      return _result(id, done(prompt));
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
    Map<String, Object?> Function(Map<String, Object?>) done,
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
      return _result(id, done(resource));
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

  static bool _originAllowed(Session session, String? origin) {
    if (origin == null) return true;
    final configured = session.passwords[allowedOriginsPassword];
    if (configured == null) return false;
    final allowed = configured
        .split(',')
        .map((entry) => entry.trim())
        .where((entry) => entry.isNotEmpty);
    return allowed.contains(origin.trim());
  }

  static AgentMcpResponse _result(Object? id, Object? result) =>
      AgentMcpResponse(
        statusCode: 200,
        body: jsonEncode({'jsonrpc': '2.0', 'id': id, 'result': result}),
        headers: const {'content-type': 'application/json'},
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
    headers: {'content-type': 'application/json', ...headers},
  );
}
