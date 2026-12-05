import 'dart:convert';
import 'dart:math';

import 'package:crypto/crypto.dart';
import 'package:http/http.dart' as http;
import 'package:openbudget_server/src/agent/agent_egress_guard.dart';
import 'package:openbudget_server/src/agent/mcp/agent_access_token_service.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_response.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_config.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:serverpod/serverpod.dart';

/// The person and access an OAuth access token carries.
class AgentOAuthCaller {
  const AgentOAuthCaller({required this.grant});

  final AgentOAuthGrant grant;

  UuidValue get userId => grant.userId;
  AgentAccessLevel get accessLevel => grant.accessLevel;
}

/// OpenBudget's OAuth 2.1 authorization server for outside AI apps.
///
/// It follows the MCP authorization spec (2025-11-25 and 2026-07-28): PKCE
/// with S256 on every request, Client ID Metadata Documents preferred with
/// Dynamic Client Registration kept for Gemini and older clients, resource
/// indicators (RFC 8707), and the `iss` response parameter (RFC 9207).
///
/// The service never talks HTTP itself. Routes hand it parsed query or form
/// values and turn its [AgentMcpResponse] answers into responses, so every
/// branch is testable with a plain session.
class AgentOAuthService {
  AgentOAuthService({DateTime Function()? clock})
    : _clock = clock ?? DateTime.now;

  final DateTime Function() _clock;

  /// Fetches a Client ID Metadata Document. Tests replace it.
  static Future<http.Response> Function(Uri url) fetchMetadataDocument =
      fetchDocument;

  static const String readScope = 'openbudget.read';
  static const String proposeScope = 'openbudget.propose';
  static const String writeScope = 'openbudget.write';
  static const String offlineScope = 'offline_access';

  static const Duration accessTokenLifetime = Duration(hours: 1);
  static const Duration refreshTokenLifetime = Duration(days: 90);
  static const Duration requestLifetime = Duration(minutes: 15);
  static const Duration codeLifetime = Duration(minutes: 5);
  static const Duration metadataRefresh = Duration(hours: 24);
  static const Duration unusedRegistrationLifetime = Duration(days: 1);

  static const int _maxMetadataBytes = 16 * 1024;
  static const int _maxRedirectUris = 10;
  static const int _maxNameLength = 80;
  static const String _accessPrefix = 'oba_';
  static const String _refreshPrefix = 'obr_';
  static const String _codePrefix = 'obc_';
  static const String _confidentialPrefix = 'obs-';
  static const String _secretPrefix = 'obs_';
  static const List<String> _authMethods = [
    'none',
    'client_secret_post',
    'client_secret_basic',
  ];

  // Metadata ------------------------------------------------------------

  /// Protected resource metadata (RFC 9728) for the MCP server.
  ///
  /// `scopes_supported` holds the minimal scopes for everyday use, as the
  /// MCP spec asks; full control is requested by step-up.
  static Map<String, Object?> protectedResourceMetadata(
    AgentOAuthConfig config,
  ) => {
    'resource': config.resource.toString(),
    'authorization_servers': [config.issuer],
    'scopes_supported': const [readScope, proposeScope],
    'bearer_methods_supported': const ['header'],
    'resource_name': 'OpenBudget',
    'resource_documentation': 'https://github.com/openbudgetfun/openbudget/blob/main/docs/agent-mcp.md',
  };

  /// Authorization server metadata (RFC 8414).
  static Map<String, Object?> authorizationServerMetadata(
    AgentOAuthConfig config,
  ) => {
    'issuer': config.issuer,
    'authorization_endpoint': config.authorizationEndpoint,
    'token_endpoint': config.tokenEndpoint,
    'registration_endpoint': config.registrationEndpoint,
    'revocation_endpoint': config.revocationEndpoint,
    'scopes_supported': const [
      readScope,
      proposeScope,
      writeScope,
      offlineScope,
    ],
    'response_types_supported': const ['code'],
    'response_modes_supported': const ['query'],
    'grant_types_supported': const ['authorization_code', 'refresh_token'],
    'token_endpoint_auth_methods_supported': _authMethods,
    'revocation_endpoint_auth_methods_supported': const ['none'],
    'code_challenge_methods_supported': const ['S256'],
    'client_id_metadata_document_supported': true,
    'authorization_response_iss_parameter_supported': true,
    'service_documentation': 'https://github.com/openbudgetfun/openbudget/blob/main/docs/agent-mcp.md',
  };

  /// The `WWW-Authenticate` value that starts sign-in.
  static String challenge(
    AgentOAuthConfig? config, {
    String? error,
    String? scope,
    String? description,
  }) {
    final parts = <String>[
      if (error != null) 'error="$error"',
      if (config != null) 'resource_metadata="${config.resourceMetadataUrl}"',
      'scope="${scope ?? '$readScope $proposeScope'}"',
      if (description != null) 'error_description="$description"',
    ];
    return 'Bearer ${parts.join(', ')}';
  }

  // Scopes ----------------------------------------------------------------

  /// The scope string a level grants.
  static String scopeFor(AgentAccessLevel level) => switch (level) {
    AgentAccessLevel.read => readScope,
    AgentAccessLevel.propose => '$readScope $proposeScope',
    AgentAccessLevel.write => '$readScope $proposeScope $writeScope',
  };

  /// The highest level named in [scope], or propose when it names none.
  static AgentAccessLevel levelFromScope(String? scope) {
    final names = (scope ?? '').split(' ').map((s) => s.trim()).toSet();
    if (names.contains(writeScope)) return AgentAccessLevel.write;
    if (names.contains(proposeScope)) return AgentAccessLevel.propose;
    if (names.contains(readScope)) return AgentAccessLevel.read;
    return AgentAccessLevel.propose;
  }

  /// Whether [granted] covers [needed].
  static bool covers(AgentAccessLevel granted, AgentAccessLevel needed) =>
      granted.index >= needed.index;

  // Registration ----------------------------------------------------------

  /// Dynamic Client Registration (RFC 7591).
  ///
  /// A client is public (`none`) unless it asks for `client_secret_post` or
  /// `client_secret_basic`, as Google's connected apps do. A confidential
  /// client gets an `obs-` id and a secret derived from the signing key, so
  /// no secret is stored, and must present it at the token endpoint.
  Future<AgentMcpResponse> register(
    Session session,
    AgentOAuthConfig config,
    String rawBody,
  ) async {
    final Object? decoded;
    try {
      decoded = jsonDecode(rawBody);
    } on FormatException {
      return _json(
        400,
        _oauthError('invalid_client_metadata', 'Body must be JSON.'),
      );
    }
    if (decoded is! Map<String, Object?>) {
      return _json(
        400,
        _oauthError('invalid_client_metadata', 'Body must be a JSON object.'),
      );
    }
    final redirects = decoded['redirect_uris'];
    if (redirects is! List ||
        redirects.isEmpty ||
        redirects.length > _maxRedirectUris ||
        redirects.any(
          (uri) =>
              uri is! String ||
              !isAllowedRedirect(uri, extraSchemes: config.appSchemes),
        )) {
      return _json(
        400,
        _oauthError(
          'invalid_redirect_uri',
          'redirect_uris must list 1 to $_maxRedirectUris https or loopback '
              "URIs, or a known desktop app's scheme.",
        ),
      );
    }
    final uris = [for (final uri in redirects) uri as String];
    final name = _cleanName(decoded['client_name']) ?? _hostOf(uris.first);
    final clientUri = decoded['client_uri'];
    final requestedMethod = decoded['token_endpoint_auth_method'];
    final method = requestedMethod ?? 'none';
    if (method is! String || !_authMethods.contains(method)) {
      return _json(
        400,
        _oauthError(
          'invalid_client_metadata',
          'token_endpoint_auth_method must be one of ${_authMethods.join(', ')}.',
        ),
      );
    }
    final confidential = method != 'none';
    final clientId =
        '${confidential ? _confidentialPrefix : 'obc-'}${_randomToken(18)}';
    final now = _clock().toUtc();
    await _pruneUnusedRegistrations(session, now);

    await AgentOAuthClient.db.insertRow(
      session,
      AgentOAuthClient(
        clientId: clientId,
        clientName: name,
        redirectUris: uris,
        registration: AgentOAuthRegistration.registered,
        clientUri: clientUri is String && clientUri.startsWith('https://')
            ? clientUri
            : null,
        // Only a confidential client may keep one refresh token: the MCP
        // spec requires rotation for public clients.
        rotateRefreshTokens: !(confidential && _keepsRefreshToken(uris)),
        createdAt: now,
      ),
    );

    return _json(201, {
      'client_id': clientId,
      if (confidential) 'client_secret': clientSecret(config, clientId),
      if (confidential) 'client_secret_expires_at': 0,
      'client_id_issued_at': now.millisecondsSinceEpoch ~/ 1000,
      'client_name': name,
      'redirect_uris': uris,
      'grant_types': const ['authorization_code', 'refresh_token'],
      'response_types': const ['code'],
      'token_endpoint_auth_method': method,
    });
  }

  /// Deletes dynamically registered clients that never connected anyone
  /// within [unusedRegistrationLifetime].
  ///
  /// Registration is open to anyone, so without this the table only grows.
  /// A client with a grant, even a revoked one, is kept so its name still
  /// shows in the person's connections.
  Future<void> _pruneUnusedRegistrations(Session session, DateTime now) async {
    final stale = await AgentOAuthClient.db.find(
      session,
      where: (c) =>
          c.registration.equals(AgentOAuthRegistration.registered) &
          (c.createdAt < now.subtract(unusedRegistrationLifetime)),
      limit: 200,
    );
    if (stale.isEmpty) return;
    final ids = {for (final client in stale) client.clientId};
    final connected = await AgentOAuthGrant.db.find(
      session,
      where: (g) => g.clientId.inSet(ids),
    );
    final pending = await AgentOAuthRequest.db.find(
      session,
      where: (r) => r.clientId.inSet(ids) & (r.expiresAt > now),
    );
    final keep = {
      for (final grant in connected) grant.clientId,
      for (final request in pending) request.clientId,
    };
    final unused = [
      for (final client in stale)
        if (!keep.contains(client.clientId)) client,
    ];
    if (unused.isEmpty) return;
    await AgentOAuthClient.db.delete(session, unused);
  }

  /// Finds a client by id, fetching its metadata document when the id is an
  /// HTTPS URL. Returns null when the client is unknown or its document is
  /// unusable.
  Future<AgentOAuthClient?> resolveClient(
    Session session,
    String clientId,
  ) async {
    final existing = await AgentOAuthClient.db.findFirstRow(
      session,
      where: (c) => c.clientId.equals(clientId),
    );
    if (!isMetadataDocumentId(clientId)) return existing;

    final now = _clock().toUtc();
    final fetchedAt = existing?.fetchedAt;
    if (existing != null &&
        fetchedAt != null &&
        now.difference(fetchedAt) < metadataRefresh) {
      return existing;
    }

    final document = await _loadMetadataDocument(
      clientId,
      AgentOAuthConfig.of(session)?.appSchemes ?? const {},
    );
    if (document == null) return existing;

    final row = AgentOAuthClient(
      id: existing?.id,
      clientId: clientId,
      clientName: document.name,
      redirectUris: document.redirectUris,
      registration: AgentOAuthRegistration.metadataDocument,
      clientUri: document.clientUri,
      // Metadata documents name public clients, which always rotate.
      rotateRefreshTokens: true,
      createdAt: existing?.createdAt ?? now,
      fetchedAt: now,
    );
    return existing == null
        ? AgentOAuthClient.db.insertRow(session, row)
        : AgentOAuthClient.db.updateRow(session, row);
  }

  Future<_MetadataDocument?> _loadMetadataDocument(
    String clientId,
    Set<String> extraSchemes,
  ) async {
    final url = Uri.parse(clientId);
    try {
      await AgentEgressGuard.checkResolved(url);
      final response = await fetchMetadataDocument(url);
      if (response.statusCode != 200 ||
          response.bodyBytes.length > _maxMetadataBytes) {
        return null;
      }
      final decoded = jsonDecode(utf8.decode(response.bodyBytes));
      if (decoded is! Map<String, Object?>) return null;
      if (decoded['client_id'] != clientId) return null;
      final method = decoded['token_endpoint_auth_method'];
      if (method != null && method != 'none') return null;
      final redirects = decoded['redirect_uris'];
      if (redirects is! List ||
          redirects.isEmpty ||
          redirects.length > _maxRedirectUris ||
          redirects.any(
            (uri) =>
                uri is! String ||
                !isAllowedRedirect(uri, extraSchemes: extraSchemes),
          )) {
        return null;
      }
      final uris = [for (final uri in redirects) uri as String];
      final clientUri = decoded['client_uri'];
      return _MetadataDocument(
        name: _cleanName(decoded['client_name']) ?? url.host,
        redirectUris: uris,
        clientUri: clientUri is String && clientUri.startsWith('https://')
            ? clientUri
            : null,
      );
    } on Object {
      return null;
    }
  }

  /// Fetches [url] without following redirects and stops reading past
  /// [_maxMetadataBytes].
  ///
  /// The egress guard checks only the URL it is given, so a redirect could
  /// otherwise send this unauthenticated fetch to a private address. A
  /// redirect or an oversized body comes back as a non-200 response, which
  /// the caller treats as an unusable document.
  static Future<http.Response> fetchDocument(Uri url) async {
    final client = http.Client();
    try {
      final request = http.Request('GET', url)
        ..followRedirects = false
        ..headers['accept'] = 'application/json';
      final response = await client
          .send(request)
          .timeout(const Duration(seconds: 5));
      if (response.statusCode != 200) {
        return http.Response('', response.statusCode);
      }
      final declared = response.contentLength;
      if (declared != null && declared > _maxMetadataBytes) {
        return http.Response('', 413);
      }
      final bytes = <int>[];
      await for (final chunk in response.stream.timeout(
        const Duration(seconds: 5),
      )) {
        bytes.addAll(chunk);
        if (bytes.length > _maxMetadataBytes) return http.Response('', 413);
      }
      return http.Response.bytes(bytes, 200);
    } finally {
      client.close();
    }
  }

  // Authorization ---------------------------------------------------------

  /// Handles `GET /oauth/authorize`.
  ///
  /// An unknown client or a redirect URI it did not register gets a plain
  /// error page, never a redirect. Other mistakes go back to the client with
  /// an OAuth error. A valid request is stored and the browser is sent to
  /// the connect screen.
  Future<AgentMcpResponse> authorize(
    Session session,
    AgentOAuthConfig config,
    Map<String, String> query,
  ) async {
    final clientId = query['client_id'];
    if (clientId == null || clientId.isEmpty) {
      return _page(400, 'This link is missing the app that asked to connect.');
    }
    final client = await resolveClient(session, clientId);
    if (client == null) {
      return _page(
        400,
        'OpenBudget does not recognise the app that sent you here.',
      );
    }

    final requestedRedirect = query['redirect_uri'];
    final String redirectUri;
    if (requestedRedirect == null || requestedRedirect.isEmpty) {
      if (client.redirectUris.length != 1) {
        return _page(400, 'This link does not say where to send you back.');
      }
      redirectUri = client.redirectUris.single;
    } else if (client.redirectUris.any(
      (registered) => redirectMatches(registered, requestedRedirect),
    )) {
      redirectUri = requestedRedirect;
    } else {
      return _page(
        400,
        'This link would send you somewhere the app never registered.',
      );
    }
    // A client registered before the scheme allow-list may hold a redirect
    // it could no longer register.
    if (!isAllowedRedirect(redirectUri, extraSchemes: config.appSchemes)) {
      return _page(
        400,
        'This app returns to an address OpenBudget no longer allows.',
      );
    }

    final state = query['state'];
    AgentMcpResponse fail(String error, String description) => _redirect(
      _withParams(redirectUri, {
        'error': error,
        'error_description': description,
        'state': ?state,
        'iss': config.issuer,
      }),
    );

    if (query['response_type'] != 'code') {
      return fail(
        'unsupported_response_type',
        'Only the code flow is supported.',
      );
    }
    final challenge = query['code_challenge'];
    if (challenge == null ||
        !RegExp(r'^[A-Za-z0-9_-]{43,128}$').hasMatch(challenge) ||
        query['code_challenge_method'] != 'S256') {
      return fail('invalid_request', 'PKCE with S256 is required.');
    }
    final resource = query['resource'];
    if (resource != null &&
        AgentOAuthConfig.canonicalResource(resource) !=
            config.resource.toString()) {
      return fail(
        'invalid_target',
        'This server only issues tokens for ${config.resource}.',
      );
    }

    final now = _clock().toUtc();
    await AgentOAuthRequest.db.deleteWhere(
      session,
      where: (r) => r.expiresAt < now.subtract(const Duration(days: 1)),
    );
    final handle = _randomToken(24);
    await AgentOAuthRequest.db.insertRow(
      session,
      AgentOAuthRequest(
        handle: handle,
        clientId: client.clientId,
        redirectUri: redirectUri,
        state: state,
        codeChallenge: challenge,
        scope: query['scope'] ?? '',
        resource: config.resource.toString(),
        createdAt: now,
        expiresAt: now.add(requestLifetime),
      ),
    );
    return _redirect(
      config.consentUrl
          .replace(
            queryParameters: {
              ...config.consentUrl.queryParameters,
              'request': handle,
            },
          )
          .toString(),
    );
  }

  /// What the connect screen shows for [handle].
  Future<AgentOAuthConsentView> describe(
    Session session, {
    required String handle,
  }) async {
    final request = await _openRequest(session, handle);
    final client = await AgentOAuthClient.db.findFirstRow(
      session,
      where: (c) => c.clientId.equals(request.clientId),
    );
    final requested = levelFromScope(request.scope);
    final redirect = Uri.parse(request.redirectUri);
    return AgentOAuthConsentView(
      clientName: client?.clientName ?? _hostOf(request.redirectUri),
      redirectHost: redirect.host.isEmpty ? redirect.scheme : redirect.host,
      loopbackOnly: (client?.redirectUris ?? [request.redirectUri]).every(
        _isLoopback,
      ),
      requestedLevel: requested,
      // Full control is always a deliberate choice on the connect screen.
      suggestedLevel: requested == AgentAccessLevel.write
          ? AgentAccessLevel.propose
          : requested,
      expiresAt: request.expiresAt,
    );
  }

  /// Approves [handle] at [level] for [userId] and returns where to send
  /// the browser.
  Future<AgentOAuthDecision> approve(
    Session session, {
    required UuidValue userId,
    required String handle,
    required AgentAccessLevel level,
  }) async {
    final config = _requireConfig(session);
    final request = await _openRequest(session, handle);
    final code = '$_codePrefix${_randomToken(32)}';
    final now = _clock().toUtc();
    await AgentOAuthRequest.db.updateRow(
      session,
      request.copyWith(
        userId: userId,
        accessLevel: level,
        codeHash: hash(code),
        codeExpiresAt: now.add(codeLifetime),
      ),
    );
    return AgentOAuthDecision(
      redirectUrl: _withParams(request.redirectUri, {
        'code': code,
        'state': ?request.state,
        'iss': config.issuer,
      }),
    );
  }

  /// Denies [handle] and returns where to send the browser.
  Future<AgentOAuthDecision> deny(
    Session session, {
    required String handle,
  }) async {
    final config = _requireConfig(session);
    final request = await _openRequest(session, handle);
    await AgentOAuthRequest.db.updateRow(
      session,
      request.copyWith(deniedAt: _clock().toUtc()),
    );
    return AgentOAuthDecision(
      redirectUrl: _withParams(request.redirectUri, {
        'error': 'access_denied',
        'error_description': 'The person did not connect OpenBudget.',
        'state': ?request.state,
        'iss': config.issuer,
      }),
    );
  }

  Future<AgentOAuthRequest> _openRequest(
    Session session,
    String handle,
  ) async {
    final request = await AgentOAuthRequest.db.findFirstRow(
      session,
      where: (r) => r.handle.equals(handle),
    );
    final now = _clock().toUtc();
    if (request == null ||
        request.expiresAt.isBefore(now) ||
        request.codeHash != null ||
        request.deniedAt != null) {
      throw NotFoundException(
        message: 'This connection request has expired. Start again from your AI app.',
      );
    }
    return request;
  }

  // Tokens ----------------------------------------------------------------

  /// Handles `POST /oauth/token` for the code and refresh grants.
  ///
  /// [authorization] is the request's `Authorization` header, which a
  /// `client_secret_basic` client uses instead of form fields.
  Future<AgentMcpResponse> token(
    Session session,
    AgentOAuthConfig config,
    Map<String, String> form, {
    String? authorization,
  }) async {
    final basic = authorization == null
        ? null
        : _basicCredentials(authorization);
    if (authorization != null &&
        authorization.trimLeft().toLowerCase().startsWith('basic') &&
        basic == null) {
      return _clientError('The Authorization header is not valid Basic.');
    }
    final formId = form['client_id'];
    if (basic != null && formId != null && formId != basic.id) {
      return _tokenError(
        'invalid_request',
        'client_id in the form and the header differ.',
      );
    }
    final values = {...form, if (basic != null) 'client_id': basic.id};
    final secret = basic?.secret ?? form['client_secret'];
    return switch (values['grant_type']) {
      'authorization_code' => _exchangeCode(session, config, values, secret),
      'refresh_token' => _refresh(session, config, values, secret),
      _ => _json(
        400,
        _oauthError(
          'unsupported_grant_type',
          'Use authorization_code or refresh_token.',
        ),
      ),
    };
  }

  /// A confidential client's secret: an HMAC of its id, so none is stored
  /// and a new signing key replaces every secret.
  static String clientSecret(AgentOAuthConfig config, String clientId) =>
      '$_secretPrefix${base64Url.encode(Hmac(sha256, config.signingKey).convert(utf8.encode('client-secret:$clientId')).bytes).replaceAll('=', '')}';

  /// Whether [clientId] was registered as a confidential client.
  static bool isConfidential(String clientId) =>
      clientId.startsWith(_confidentialPrefix);

  /// Null when [clientId] may use the token endpoint with [secret], or the
  /// error to answer: a confidential client must present its secret.
  static AgentMcpResponse? _checkSecret(
    AgentOAuthConfig config,
    String clientId,
    String? secret,
  ) {
    if (!isConfidential(clientId)) return null;
    if (secret != null &&
        AgentAccessTokenService.constantTimeEquals(
          clientSecret(config, clientId),
          secret,
        )) {
      return null;
    }
    return _clientError('The client secret is missing or wrong.');
  }

  /// Reads `Basic base64(urlencode(id):urlencode(secret))` (RFC 6749
  /// section 2.3.1), or null when it is not that.
  static ({String id, String secret})? _basicCredentials(String header) {
    final match = RegExp(
      r'^\s*Basic\s+(\S+)\s*$',
      caseSensitive: false,
    ).firstMatch(header);
    if (match == null) return null;
    try {
      final decoded = utf8.decode(base64.decode(match.group(1)!));
      final colon = decoded.indexOf(':');
      if (colon <= 0) return null;
      return (
        id: Uri.decodeQueryComponent(decoded.substring(0, colon)),
        secret: Uri.decodeQueryComponent(decoded.substring(colon + 1)),
      );
    } on FormatException {
      return null;
    }
  }

  static AgentMcpResponse _clientError(String description) => AgentMcpResponse(
    statusCode: 401,
    body: jsonEncode(_oauthError('invalid_client', description)),
    headers: const {
      'content-type': 'application/json',
      'cache-control': 'no-store',
      'www-authenticate': 'Basic realm="OpenBudget"',
    },
  );

  /// Exchanges a code for tokens.
  ///
  /// The request row is locked for the exchange, so two requests racing
  /// with one code cannot both get tokens: the second sees it used, and
  /// ends what the first produced.
  Future<AgentMcpResponse> _exchangeCode(
    Session session,
    AgentOAuthConfig config,
    Map<String, String> form,
    String? secret,
  ) async {
    final code = form['code'];
    final verifier = form['code_verifier'];
    final clientId = form['client_id'];
    if (code == null || verifier == null || clientId == null) {
      // RFC 6749 section 3.2.1: a public client must name itself here.
      return _tokenError(
        'invalid_request',
        'client_id, code and code_verifier are required.',
      );
    }
    return session.db.transaction((transaction) async {
      final request = await AgentOAuthRequest.db.findFirstRow(
        session,
        where: (r) => r.codeHash.equals(hash(code)),
        transaction: transaction,
        lockMode: LockMode.forUpdate,
      );
      final now = _clock().toUtc();
      if (request == null || request.userId == null) {
        return _tokenError('invalid_grant', 'The code is not valid.');
      }
      if (request.usedAt != null) {
        // A replayed code may have been stolen: end what it produced.
        final grantId = request.grantId;
        if (grantId != null) {
          await _revokeGrant(session, grantId, transaction: transaction);
        }
        return _tokenError('invalid_grant', 'The code was already used.');
      }
      if (request.codeExpiresAt == null ||
          request.codeExpiresAt!.isBefore(now)) {
        return _tokenError('invalid_grant', 'The code has expired.');
      }
      if (clientId != request.clientId) {
        return _tokenError(
          'invalid_grant',
          'The code was issued to another app.',
        );
      }
      final unauthenticated = _checkSecret(config, clientId, secret);
      if (unauthenticated != null) return unauthenticated;
      final redirect = form['redirect_uri'];
      if (redirect != null && redirect != request.redirectUri) {
        return _tokenError('invalid_grant', 'redirect_uri does not match.');
      }
      final resource = form['resource'];
      if (resource != null &&
          AgentOAuthConfig.canonicalResource(resource) != request.resource) {
        return _tokenError(
          'invalid_target',
          'The code is for ${request.resource}.',
        );
      }
      if (!AgentAccessTokenService.constantTimeEquals(
        pkceChallenge(verifier),
        request.codeChallenge,
      )) {
        return _tokenError('invalid_grant', 'code_verifier does not match.');
      }

      final client = await AgentOAuthClient.db.findFirstRow(
        session,
        where: (c) => c.clientId.equals(request.clientId),
        transaction: transaction,
      );
      final grantId = const Uuid().v7obj();
      final refresh = _newRefreshToken(config, grantId);
      final grant = await AgentOAuthGrant.db.insertRow(
        session,
        AgentOAuthGrant(
          id: grantId,
          userId: request.userId!,
          clientId: request.clientId,
          clientName: client?.clientName ?? _hostOf(request.redirectUri),
          accessLevel: request.accessLevel ?? AgentAccessLevel.read,
          resource: request.resource,
          refreshTokenHash: hash(refresh),
          refreshExpiresAt: now.add(refreshTokenLifetime),
          createdAt: now,
        ),
        transaction: transaction,
      );
      await AgentOAuthRequest.db.updateRow(
        session,
        request.copyWith(usedAt: now, grantId: grant.id),
        transaction: transaction,
      );
      return _tokenResponse(config, grant, refresh);
    });
  }

  /// Exchanges a refresh token for new tokens.
  ///
  /// The grant row is locked, so a refresh token works once. A rotated-out
  /// refresh token that comes back means two parties hold this connection's
  /// tokens, so the connection is ended (RFC 9700 section 4.14.2) and the
  /// app has to be connected again.
  Future<AgentMcpResponse> _refresh(
    Session session,
    AgentOAuthConfig config,
    Map<String, String> form,
    String? secret,
  ) async {
    final presented = form['refresh_token'];
    if (presented == null) {
      return _tokenError('invalid_request', 'refresh_token is required.');
    }
    return session.db.transaction((transaction) async {
      final grant = await AgentOAuthGrant.db.findFirstRow(
        session,
        where: (g) => g.refreshTokenHash.equals(hash(presented)),
        transaction: transaction,
        lockMode: LockMode.forUpdate,
      );
      final now = _clock().toUtc();
      if (grant == null) {
        final reused = refreshTokenGrant(config, presented);
        if (reused != null) {
          await _revokeGrant(session, reused, transaction: transaction);
        }
        return _tokenError('invalid_grant', 'The refresh token is not valid.');
      }
      if (grant.revokedAt != null || grant.refreshExpiresAt.isBefore(now)) {
        return _tokenError('invalid_grant', 'The refresh token is not valid.');
      }
      final clientId = form['client_id'];
      if (clientId != null && clientId != grant.clientId) {
        return _tokenError(
          'invalid_grant',
          'The refresh token belongs to another app.',
        );
      }
      final unauthenticated = _checkSecret(config, grant.clientId, secret);
      if (unauthenticated != null) return unauthenticated;
      final client = await AgentOAuthClient.db.findFirstRow(
        session,
        where: (c) => c.clientId.equals(grant.clientId),
        transaction: transaction,
      );
      // Public clients always rotate, including ones registered before
      // only confidential clients could keep one refresh token.
      final rotate =
          !isConfidential(grant.clientId) ||
          (client?.rotateRefreshTokens ?? true);
      final refresh = rotate ? _newRefreshToken(config, grant.id!) : presented;
      final updated = await AgentOAuthGrant.db.updateRow(
        session,
        grant.copyWith(
          refreshTokenHash: hash(refresh),
          refreshExpiresAt: now.add(refreshTokenLifetime),
          lastUsedAt: now,
        ),
        transaction: transaction,
      );
      return _tokenResponse(config, updated, refresh);
    });
  }

  /// A new refresh token for [grantId]: `obr_<grant>.<random>.<mac>`.
  ///
  /// Only its hash is stored. The grant id and MAC let the server tell a
  /// rotated-out token of a live grant from a made-up one, without keeping
  /// every old hash.
  String _newRefreshToken(AgentOAuthConfig config, UuidValue grantId) {
    final body = '${grantId.uuid}.${_randomToken(32)}';
    return '$_refreshPrefix$body.${_sign(config, 'refresh:$body')}';
  }

  /// The grant a refresh token this server signed names, or null.
  static UuidValue? refreshTokenGrant(AgentOAuthConfig config, String token) {
    if (!token.startsWith(_refreshPrefix)) return null;
    final parts = token.substring(_refreshPrefix.length).split('.');
    if (parts.length != 3) return null;
    final body = '${parts[0]}.${parts[1]}';
    final expected = base64Url
        .encode(
          Hmac(
            sha256,
            config.signingKey,
          ).convert(utf8.encode('refresh:$body')).bytes,
        )
        .replaceAll('=', '');
    if (!AgentAccessTokenService.constantTimeEquals(expected, parts[2])) {
      return null;
    }
    try {
      return UuidValue.fromString(parts[0]);
    } on FormatException {
      return null;
    }
  }

  AgentMcpResponse _tokenResponse(
    AgentOAuthConfig config,
    AgentOAuthGrant grant,
    String refresh,
  ) => _json(200, {
    'access_token': issueAccessToken(config, grant),
    'token_type': 'Bearer',
    'expires_in': accessTokenLifetime.inSeconds,
    'refresh_token': refresh,
    'scope': scopeFor(grant.accessLevel),
  });

  /// Handles `POST /oauth/revoke` (RFC 7009). Always answers 200.
  Future<AgentMcpResponse> revoke(
    Session session,
    AgentOAuthConfig config,
    Map<String, String> form,
  ) async {
    final token = form['token'];
    if (token != null) {
      if (token.startsWith(_accessPrefix)) {
        final payload = _verify(config, token, ignoreExpiry: true);
        final grantId = payload?['g'];
        if (grantId is String) {
          await _revokeGrant(session, UuidValue.fromString(grantId));
        }
      } else {
        final grant = await AgentOAuthGrant.db.findFirstRow(
          session,
          where: (g) => g.refreshTokenHash.equals(hash(token)),
        );
        if (grant != null) await _revokeGrant(session, grant.id!);
      }
    }
    return const AgentMcpResponse(
      statusCode: 200,
      headers: {'cache-control': 'no-store'},
    );
  }

  // Access tokens ---------------------------------------------------------

  /// Signs a short-lived access token for [grant].
  ///
  /// The token is `oba_<payload>.<signature>`: base64url JSON naming the
  /// grant, its level, audience and expiry, and an HMAC-SHA256 over it. The
  /// MCP server checks the grant on every request, so revoking it ends the
  /// token at once.
  String issueAccessToken(AgentOAuthConfig config, AgentOAuthGrant grant) {
    final now = _clock().toUtc();
    final payload = base64Url
        .encode(
          utf8.encode(
            jsonEncode({
              'v': 1,
              'g': grant.id.toString(),
              'l': grant.accessLevel.name,
              'aud': grant.resource,
              'iat': now.millisecondsSinceEpoch ~/ 1000,
              'exp':
                  now.add(accessTokenLifetime).millisecondsSinceEpoch ~/ 1000,
            }),
          ),
        )
        .replaceAll('=', '');
    return '$_accessPrefix$payload.${_sign(config, payload)}';
  }

  /// Whether [token] looks like an OAuth access token.
  static bool isAccessToken(String token) => token.startsWith(_accessPrefix);

  /// Returns the caller for a valid, unexpired, unrevoked access token
  /// issued for this server, or null.
  Future<AgentOAuthCaller?> authenticate(
    Session session,
    AgentOAuthConfig config,
    String token,
  ) async {
    final payload = _verify(config, token);
    if (payload == null) return null;
    if (payload['aud'] != config.resource.toString()) return null;
    final grantId = payload['g'];
    if (grantId is! String) return null;
    final grant = await AgentOAuthGrant.db.findById(
      session,
      UuidValue.fromString(grantId),
    );
    if (grant == null || grant.revokedAt != null) return null;

    final now = _clock().toUtc();
    final last = grant.lastUsedAt;
    if (last == null || now.difference(last) >= const Duration(minutes: 1)) {
      return AgentOAuthCaller(
        grant: await AgentOAuthGrant.db.updateRow(
          session,
          grant.copyWith(lastUsedAt: now),
        ),
      );
    }
    return AgentOAuthCaller(grant: grant);
  }

  Map<String, Object?>? _verify(
    AgentOAuthConfig config,
    String token, {
    bool ignoreExpiry = false,
  }) {
    if (!token.startsWith(_accessPrefix)) return null;
    final body = token.substring(_accessPrefix.length);
    final dot = body.indexOf('.');
    if (dot <= 0) return null;
    final payload = body.substring(0, dot);
    final signature = body.substring(dot + 1);
    if (!AgentAccessTokenService.constantTimeEquals(
      _sign(config, payload),
      signature,
    )) {
      return null;
    }
    final Object? decoded;
    try {
      decoded = jsonDecode(
        utf8.decode(base64Url.decode(base64Url.normalize(payload))),
      );
    } on FormatException {
      return null;
    }
    if (decoded is! Map<String, Object?>) return null;
    final exp = decoded['exp'];
    if (exp is! int) return null;
    if (!ignoreExpiry &&
        exp <= _clock().toUtc().millisecondsSinceEpoch ~/ 1000) {
      return null;
    }
    return decoded;
  }

  String _sign(AgentOAuthConfig config, String payload) => base64Url
      .encode(
        Hmac(sha256, config.signingKey).convert(utf8.encode(payload)).bytes,
      )
      .replaceAll('=', '');

  // Connections -----------------------------------------------------------

  /// Every app connected by sign-in or token, newest first.
  Future<List<AgentConnectionView>> listConnections(
    Session session,
    UuidValue userId,
  ) async {
    final grants = await AgentOAuthGrant.db.find(
      session,
      where: (g) => g.userId.equals(userId),
      orderBy: (g) => g.createdAt.desc(),
    );
    final tokens = await AgentAccessToken.db.find(
      session,
      where: (t) => t.userId.equals(userId),
      orderBy: (t) => t.createdAt.desc(),
    );
    final views = [
      for (final grant in grants)
        AgentConnectionView(
          id: grant.id!,
          kind: 'oauth',
          name: grant.clientName,
          accessLevel: grant.accessLevel,
          createdAt: grant.createdAt,
          lastUsedAt: grant.lastUsedAt,
          revokedAt: grant.revokedAt,
        ),
      for (final token in tokens)
        AgentConnectionView(
          id: token.id!,
          kind: 'token',
          name: token.name,
          accessLevel: token.canWrite
              ? AgentAccessLevel.write
              : token.canPropose
              ? AgentAccessLevel.propose
              : AgentAccessLevel.read,
          createdAt: token.createdAt,
          lastUsedAt: token.lastUsedAt,
          revokedAt: token.revokedAt,
        ),
    ]..sort((a, b) => b.createdAt.compareTo(a.createdAt));
    return views;
  }

  /// Disconnects one app the user connected by sign-in.
  Future<void> revokeConnection(
    Session session, {
    required UuidValue userId,
    required UuidValue grantId,
  }) async {
    final grant = await AgentOAuthGrant.db.findById(session, grantId);
    if (grant == null || grant.userId != userId) {
      throw NotFoundException(message: 'Connection not found');
    }
    await _revokeGrant(session, grantId);
  }

  Future<void> _revokeGrant(
    Session session,
    UuidValue grantId, {
    Transaction? transaction,
  }) async {
    final grant = await AgentOAuthGrant.db.findById(
      session,
      grantId,
      transaction: transaction,
    );
    if (grant == null || grant.revokedAt != null) return;
    await AgentOAuthGrant.db.updateRow(
      session,
      grant.copyWith(revokedAt: _clock().toUtc()),
      transaction: transaction,
    );
  }

  // Helpers ---------------------------------------------------------------

  /// The S256 PKCE challenge for [verifier].
  static String pkceChallenge(String verifier) => base64Url
      .encode(sha256.convert(ascii.encode(verifier)).bytes)
      .replaceAll('=', '');

  /// Lowercase hex SHA-256.
  static String hash(String secret) =>
      AgentAccessTokenService.hashToken(secret);

  /// Whether [clientId] is a Client ID Metadata Document URL.
  static bool isMetadataDocumentId(String clientId) {
    final uri = Uri.tryParse(clientId);
    return uri != null &&
        uri.scheme == 'https' &&
        uri.host.isNotEmpty &&
        uri.path.length > 1 &&
        !uri.hasFragment &&
        uri.userInfo.isEmpty;
  }

  /// Desktop AI apps whose sign-in returns to their own URL scheme.
  ///
  /// The MCP spec allows only HTTPS and loopback redirects. These editors
  /// use their own scheme instead, so they are allowed by name; any other
  /// scheme is refused. The `agentOAuthAppSchemes` password adds more.
  static const Set<String> knownAppSchemes = {
    'cursor',
    'vscode',
    'vscode-insiders',
    'windsurf',
  };

  /// Whether a client may register [uri] as a redirect: HTTPS, an HTTP
  /// loopback address (RFC 8252), or the scheme of a known desktop app in
  /// [knownAppSchemes] or [extraSchemes].
  static bool isAllowedRedirect(
    String uri, {
    Set<String> extraSchemes = const {},
  }) {
    final parsed = Uri.tryParse(uri);
    if (parsed == null || !parsed.hasScheme || parsed.hasFragment) {
      return false;
    }
    final scheme = parsed.scheme.toLowerCase();
    if (scheme == 'https') return parsed.host.isNotEmpty;
    if (scheme == 'http') return _isLoopback(uri);
    return knownAppSchemes.contains(scheme) || extraSchemes.contains(scheme);
  }

  /// Whether [requested] matches [registered]: exactly, or for loopback
  /// URIs on any port (RFC 8252 section 7.3).
  static bool redirectMatches(String registered, String requested) {
    if (registered == requested) return true;
    if (!_isLoopback(registered) || !_isLoopback(requested)) return false;
    final a = Uri.parse(registered);
    final b = Uri.parse(requested);
    return a.scheme == b.scheme &&
        a.host == b.host &&
        a.path == b.path &&
        a.query == b.query;
  }

  static bool _isLoopback(String uri) {
    final parsed = Uri.tryParse(uri);
    if (parsed == null || parsed.scheme != 'http') return false;
    return const {'localhost', '127.0.0.1', '::1', '[::1]'}.contains(
      parsed.host,
    );
  }

  /// Google's connected apps keep one refresh token for the link's life
  /// ("Persistent Linking"), which OpenBudget allows only for confidential
  /// clients.
  static bool _keepsRefreshToken(List<String> uris) => uris.every((uri) {
    final host = Uri.tryParse(uri)?.host ?? '';
    return RegExp(
      r'^oauth-redirect(-sandbox|-test)?\.googleusercontent\.com$',
    ).hasMatch(host);
  });

  static String? _cleanName(Object? value) {
    if (value is! String) return null;
    final cleaned = value.replaceAll(RegExp(r'[\x00-\x1f\x7f]'), '').trim();
    if (cleaned.isEmpty) return null;
    return cleaned.length > _maxNameLength
        ? cleaned.substring(0, _maxNameLength)
        : cleaned;
  }

  static String _hostOf(String uri) {
    final parsed = Uri.tryParse(uri);
    if (parsed == null) return 'An AI app';
    return parsed.host.isEmpty ? parsed.scheme : parsed.host;
  }

  static String _randomToken(int bytes) {
    final random = Random.secure();
    return base64Url
        .encode(List<int>.generate(bytes, (_) => random.nextInt(256)))
        .replaceAll('=', '');
  }

  static String _withParams(String uri, Map<String, String> params) {
    final parsed = Uri.parse(uri);
    return parsed
        .replace(queryParameters: {...parsed.queryParameters, ...params})
        .toString();
  }

  AgentOAuthConfig _requireConfig(Session session) {
    final config = AgentOAuthConfig.of(session);
    if (config == null) {
      throw NotFoundException(
        message: 'Connecting AI apps is not set up on this server.',
      );
    }
    return config;
  }

  /// The answer when an address has made too many OAuth calls.
  static AgentMcpResponse tooManyRequests() => AgentMcpResponse(
    statusCode: 429,
    body: jsonEncode(
      _oauthError(
        'temporarily_unavailable',
        'Too many requests. Try again in a minute.',
      ),
    ),
    headers: const {
      'content-type': 'application/json',
      'cache-control': 'no-store',
      'retry-after': '60',
    },
  );

  /// The page a browser sees when an address has started too many sign-ins.
  static AgentMcpResponse tooManyRequestsPage() {
    final page = _page(
      429,
      'Too many connection attempts came from your network. Wait a minute.',
    );
    return AgentMcpResponse(
      statusCode: 429,
      body: page.body,
      headers: {...page.headers, 'retry-after': '60'},
    );
  }

  static Map<String, Object?> _oauthError(String error, String description) => {
    'error': error,
    'error_description': description,
  };

  static AgentMcpResponse _tokenError(String error, String description) =>
      _json(400, _oauthError(error, description));

  static AgentMcpResponse _json(int status, Map<String, Object?> body) =>
      AgentMcpResponse(
        statusCode: status,
        body: jsonEncode(body),
        headers: const {
          'content-type': 'application/json',
          'cache-control': 'no-store',
        },
      );

  static AgentMcpResponse _redirect(String location) => AgentMcpResponse(
    statusCode: 302,
    headers: {'location': location, 'cache-control': 'no-store'},
  );

  static AgentMcpResponse _page(int status, String message) {
    final text = const HtmlEscape().convert(message);
    return AgentMcpResponse(
      statusCode: status,
      body:
          '''
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>OpenBudget</title>
</head>
<body style="font-family:system-ui;max-width:32rem;margin:4rem auto;padding:0 1rem;line-height:1.5">
<h1>Could not connect</h1>
<p>$text</p>
<p>Go back to your AI app and try connecting again.</p>
</body>
</html>
''',
      headers: const {
        'content-type': 'text/html; charset=utf-8',
        'cache-control': 'no-store',
      },
    );
  }
}

class _MetadataDocument {
  const _MetadataDocument({
    required this.name,
    required this.redirectUris,
    required this.clientUri,
  });

  final String name;
  final List<String> redirectUris;
  final String? clientUri;
}
