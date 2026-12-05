import 'dart:convert';
import 'dart:io';

import 'package:http/http.dart' as http;
import 'package:openbudget_server/src/agent/agent_egress_guard.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_handler.dart';
import 'package:openbudget_server/src/agent/mcp/agent_mcp_response.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_config.dart';
import 'package:openbudget_server/src/agent/oauth/agent_oauth_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';
import 'package:test/test.dart';

import '../../integration/test_tools/serverpod_test_tools.dart';

var _userCounter = 0;

const _verifier = 'a-long-random-pkce-verifier-with-enough-entropy-0123456789';
const _claudeCallback = 'https://claude.ai/api/mcp/auth_callback';

Map<String, Object?> _json(AgentMcpResponse response) =>
    jsonDecode(response.body) as Map<String, Object?>;

Uri _location(AgentMcpResponse response) =>
    Uri.parse(response.headers['location']!);

void main() {
  withServerpod('Given AgentOAuthService', (sessionBuilder, endpoints) {
    late Session session;
    late UuidValue userId;
    late AgentOAuthConfig config;
    late DateTime now;
    late AgentOAuthService service;

    setUp(() async {
      final counter = ++_userCounter;
      userId = UuidValue.fromString(
        '60000000-0000-4000-a000-${counter.toRadixString(16).padLeft(12, '0')}',
      );
      session = sessionBuilder.build();
      await session.db.unsafeExecute(
        'INSERT INTO serverpod_auth_core_user '
        '(id, "createdAt", "scopeNames", blocked) '
        "VALUES (@id::uuid, now(), '[]'::json, false) "
        'ON CONFLICT (id) DO NOTHING',
        parameters: QueryParameters.named({'id': userId.toString()}),
      );
      config = AgentOAuthConfig.of(session)!;
      now = DateTime.utc(2026, 12, 4, 12);
      service = AgentOAuthService(clock: () => now);
    });

    Future<String> registerClient({
      List<String> redirects = const [_claudeCallback],
    }) async {
      final response = await service.register(
        session,
        config,
        jsonEncode({'client_name': 'Claude', 'redirect_uris': redirects}),
      );
      expect(response.statusCode, 201);
      return _json(response)['client_id']! as String;
    }

    Map<String, String> authorizeQuery(
      String clientId, {
      String redirect = _claudeCallback,
      String scope = 'openbudget.read openbudget.propose',
    }) => {
      'response_type': 'code',
      'client_id': clientId,
      'redirect_uri': redirect,
      'state': 'xyz',
      'scope': scope,
      'code_challenge': AgentOAuthService.pkceChallenge(_verifier),
      'code_challenge_method': 'S256',
      'resource': config.resource.toString(),
    };

    Future<String> handleFor(Map<String, String> query) async {
      final response = await service.authorize(session, config, query);
      expect(response.statusCode, 302);
      final location = _location(response);
      expect(location.path, '/connect');
      return location.queryParameters['request']!;
    }

    Future<Map<String, Object?>> connect({
      AgentAccessLevel level = AgentAccessLevel.propose,
      String? clientId,
    }) async {
      final id = clientId ?? await registerClient();
      final handle = await handleFor(authorizeQuery(id));
      final decision = await service.approve(
        session,
        userId: userId,
        handle: handle,
        level: level,
      );
      final code = Uri.parse(
        decision.redirectUrl,
      ).queryParameters['code']!;
      final response = await service.token(session, config, {
        'grant_type': 'authorization_code',
        'code': code,
        'code_verifier': _verifier,
        'client_id': id,
        'redirect_uri': _claudeCallback,
        'resource': config.resource.toString(),
      });
      expect(response.statusCode, 200, reason: response.body);
      return _json(response);
    }

    group('when publishing metadata', () {
      test('then the resource names this server and the issuer', () {
        final resource = AgentOAuthService.protectedResourceMetadata(config);
        expect(resource['resource'], config.resource.toString());
        expect(resource['authorization_servers'], [config.issuer]);
        expect(resource['scopes_supported'], [
          'openbudget.read',
          'openbudget.propose',
        ]);
      });

      test('then the authorization server advertises PKCE, CIMD and iss', () {
        final server = AgentOAuthService.authorizationServerMetadata(config);
        expect(server['issuer'], config.issuer);
        expect(server['code_challenge_methods_supported'], ['S256']);
        expect(server['client_id_metadata_document_supported'], isTrue);
        expect(
          server['authorization_response_iss_parameter_supported'],
          isTrue,
        );
        expect(server['token_endpoint_auth_methods_supported'], [
          'none',
          'client_secret_post',
          'client_secret_basic',
        ]);
        expect(server['registration_endpoint'], isNotNull);
        expect(server['response_types_supported'], ['code']);
        expect(server['scopes_supported'], contains('offline_access'));
      });

      test('then the challenge points at the resource metadata', () {
        final challenge = AgentOAuthService.challenge(config);
        expect(challenge, startsWith('Bearer '));
        expect(challenge, contains(config.resourceMetadataUrl));
        expect(
          challenge,
          contains('scope="openbudget.read openbudget.propose"'),
        );
      });
    });

    group('when registering a client', () {
      test('then https, loopback and known app schemes are accepted', () async {
        final response = await service.register(
          session,
          config,
          jsonEncode({
            'client_name': 'Many',
            'redirect_uris': [
              _claudeCallback,
              'http://127.0.0.1/callback',
              'cursor://anysphere.cursor-mcp/oauth/callback',
            ],
            'token_endpoint_auth_method': 'client_secret_basic',
          }),
        );
        expect(response.statusCode, 201);
        expect(
          _json(response)['token_endpoint_auth_method'],
          'client_secret_basic',
        );
        expect(_json(response)['client_secret'], startsWith('obs_'));
      });

      test('then other redirects are refused', () async {
        for (final uri in [
          'http://evil.example/cb',
          'javascript:alert(1)',
          'com.example.app:/oauth',
          'intent://scan/#Intent;scheme=zxing;end',
          'ms-settings:privacy',
        ]) {
          final response = await service.register(
            session,
            config,
            jsonEncode({
              'redirect_uris': [uri],
            }),
          );
          expect(response.statusCode, 400);
          expect(_json(response)['error'], 'invalid_redirect_uri');
        }
      });
    });

    group('when a deployment allows more app schemes', () {
      test('then only valid custom schemes are added', () {
        final configured = AgentOAuthConfig(
          resource: config.resource,
          consentUrl: config.consentUrl,
          signingKey: config.signingKey,
          appSchemes: const {'zed'},
        );
        expect(
          AgentOAuthService.isAllowedRedirect(
            'zed://oauth/callback',
            extraSchemes: configured.appSchemes,
          ),
          isTrue,
        );
        expect(
          AgentOAuthService.isAllowedRedirect('zed://oauth/callback'),
          isFalse,
        );
      });
    });

    group('when authorizing', () {
      test(
        'then a stored redirect that is no longer allowed gets a page',
        () async {
          final clientId = 'obc-legacy-$_userCounter';
          await AgentOAuthClient.db.insertRow(
            session,
            AgentOAuthClient(
              clientId: clientId,
              clientName: 'Legacy',
              redirectUris: const ['com.example.app:/oauth'],
              registration: AgentOAuthRegistration.registered,
              rotateRefreshTokens: true,
              createdAt: now,
            ),
          );
          final response = await service.authorize(
            session,
            config,
            authorizeQuery(clientId, redirect: 'com.example.app:/oauth'),
          );
          expect(response.statusCode, 400);
          expect(response.headers['location'], isNull);
        },
      );

      test('then an unknown client gets a page, never a redirect', () async {
        final response = await service.authorize(
          session,
          config,
          authorizeQuery('obc-unknown'),
        );
        expect(response.statusCode, 400);
        expect(response.headers['location'], isNull);
        expect(response.body, contains('Could not connect'));
      });

      test('then an unregistered redirect gets a page', () async {
        final clientId = await registerClient();
        final response = await service.authorize(
          session,
          config,
          authorizeQuery(clientId, redirect: 'https://evil.example/cb'),
        );
        expect(response.statusCode, 400);
        expect(response.headers['location'], isNull);
      });

      test('then missing PKCE goes back to the client with iss', () async {
        final clientId = await registerClient();
        final query = authorizeQuery(clientId)..remove('code_challenge');
        final response = await service.authorize(session, config, query);
        final location = _location(response);
        expect(location.toString(), startsWith(_claudeCallback));
        expect(location.queryParameters['error'], 'invalid_request');
        expect(location.queryParameters['state'], 'xyz');
        expect(location.queryParameters['iss'], config.issuer);
      });

      test('then a token for another resource is refused', () async {
        final clientId = await registerClient();
        final query = authorizeQuery(clientId)
          ..['resource'] = 'https://other.example/mcp';
        final location = _location(
          await service.authorize(session, config, query),
        );
        expect(location.queryParameters['error'], 'invalid_target');
      });

      test('then loopback redirects match on any port', () async {
        final clientId = await registerClient(
          redirects: ['http://localhost/callback'],
        );
        final handle = await handleFor(
          authorizeQuery(clientId, redirect: 'http://localhost:43117/callback'),
        );
        final view = await service.describe(session, handle: handle);
        expect(view.loopbackOnly, isTrue);
        expect(view.redirectHost, 'localhost');
      });

      test('then the connect screen starts on the level asked for, '
          'up to suggestions', () async {
        final clientId = await registerClient();
        final handle = await handleFor(authorizeQuery(clientId));
        final view = await service.describe(session, handle: handle);
        expect(view.clientName, 'Claude');
        expect(view.redirectHost, 'claude.ai');
        expect(view.loopbackOnly, isFalse);
        expect(view.suggestedLevel, AgentAccessLevel.propose);

        final stepUp = await handleFor(
          authorizeQuery(clientId, scope: 'openbudget.write'),
        );
        final asked = await service.describe(session, handle: stepUp);
        expect(asked.requestedLevel, AgentAccessLevel.write);
        // Full control is always a deliberate choice on the screen.
        expect(asked.suggestedLevel, AgentAccessLevel.propose);
      });

      test('then denying sends access_denied back', () async {
        final clientId = await registerClient();
        final handle = await handleFor(authorizeQuery(clientId));
        final decision = await service.deny(session, handle: handle);
        final location = Uri.parse(decision.redirectUrl);
        expect(location.queryParameters['error'], 'access_denied');
        expect(location.queryParameters['iss'], config.issuer);
        await expectLater(
          service.describe(session, handle: handle),
          throwsA(isA<NotFoundException>()),
        );
      });
    });

    group('when exchanging tokens', () {
      test('then the code gives an access and refresh token', () async {
        final tokens = await connect();
        expect(tokens['token_type'], 'Bearer');
        expect(tokens['expires_in'], 3600);
        expect(tokens['scope'], 'openbudget.read openbudget.propose');
        expect(tokens['access_token'], startsWith('oba_'));
        expect(tokens['refresh_token'], startsWith('obr_'));

        final caller = await service.authenticate(
          session,
          config,
          tokens['access_token']! as String,
        );
        expect(caller!.userId, userId);
        expect(caller.accessLevel, AgentAccessLevel.propose);
      });

      test('then a wrong verifier is refused', () async {
        final clientId = await registerClient();
        final handle = await handleFor(authorizeQuery(clientId));
        final decision = await service.approve(
          session,
          userId: userId,
          handle: handle,
          level: AgentAccessLevel.read,
        );
        final response = await service.token(session, config, {
          'grant_type': 'authorization_code',
          'code': Uri.parse(decision.redirectUrl).queryParameters['code']!,
          'code_verifier': 'not-the-verifier-not-the-verifier-not-the-verifier',
          'client_id': clientId,
        });
        expect(response.statusCode, 400);
        expect(_json(response)['error'], 'invalid_grant');
      });

      test('then a replayed code revokes what it produced', () async {
        final clientId = await registerClient();
        final handle = await handleFor(authorizeQuery(clientId));
        final decision = await service.approve(
          session,
          userId: userId,
          handle: handle,
          level: AgentAccessLevel.read,
        );
        final form = {
          'grant_type': 'authorization_code',
          'code': Uri.parse(decision.redirectUrl).queryParameters['code']!,
          'code_verifier': _verifier,
          'client_id': clientId,
        };
        final first = _json(await service.token(session, config, form));
        final replay = await service.token(session, config, form);
        expect(_json(replay)['error'], 'invalid_grant');
        expect(
          await service.authenticate(
            session,
            config,
            first['access_token']! as String,
          ),
          isNull,
        );
      });

      test('then refreshing rotates the refresh token', () async {
        final tokens = await connect();
        final refresh = tokens['refresh_token']! as String;
        final next = _json(
          await service.token(session, config, {
            'grant_type': 'refresh_token',
            'refresh_token': refresh,
          }),
        );
        expect(next['refresh_token'], isNot(refresh));
        final reuse = await service.token(session, config, {
          'grant_type': 'refresh_token',
          'refresh_token': refresh,
        });
        expect(_json(reuse)['error'], 'invalid_grant');
      });

      test('then a rotated-out refresh token ends the connection', () async {
        final tokens = await connect();
        final stolen = tokens['refresh_token']! as String;
        final next = _json(
          await service.token(session, config, {
            'grant_type': 'refresh_token',
            'refresh_token': stolen,
          }),
        );

        final replay = await service.token(session, config, {
          'grant_type': 'refresh_token',
          'refresh_token': stolen,
        });
        expect(_json(replay)['error'], 'invalid_grant');

        final current = await service.token(session, config, {
          'grant_type': 'refresh_token',
          'refresh_token': next['refresh_token']! as String,
        });
        expect(_json(current)['error'], 'invalid_grant');
        expect(
          await service.authenticate(
            session,
            config,
            next['access_token']! as String,
          ),
          isNull,
        );
      });

      test('then a made-up refresh token naming a grant changes nothing', () async {
        final tokens = await connect();
        final refresh = tokens['refresh_token']! as String;
        final grantId = AgentOAuthService.refreshTokenGrant(config, refresh);
        expect(grantId, isNotNull);

        final forged =
            'obr_${grantId!.uuid}.AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA.'
            'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA';
        expect(AgentOAuthService.refreshTokenGrant(config, forged), isNull);
        final response = await service.token(session, config, {
          'grant_type': 'refresh_token',
          'refresh_token': forged,
        });
        expect(_json(response)['error'], 'invalid_grant');
        expect(
          await service.authenticate(
            session,
            config,
            tokens['access_token']! as String,
          ),
          isNotNull,
        );
      });

      test('then a code exchange must name the client', () async {
        final clientId = await registerClient();
        final handle = await handleFor(authorizeQuery(clientId));
        final decision = await service.approve(
          session,
          userId: userId,
          handle: handle,
          level: AgentAccessLevel.read,
        );
        final code = Uri.parse(decision.redirectUrl).queryParameters['code']!;
        final missing = await service.token(session, config, {
          'grant_type': 'authorization_code',
          'code': code,
          'code_verifier': _verifier,
        });
        expect(_json(missing)['error'], 'invalid_request');

        final other = await service.token(session, config, {
          'grant_type': 'authorization_code',
          'code': code,
          'code_verifier': _verifier,
          'client_id': 'obc-someone-else',
        });
        expect(_json(other)['error'], 'invalid_grant');
      });

      test(
        "then Google's confidential client keeps one refresh token",
        () async {
          const google =
              'https://oauth-redirect.googleusercontent.com/r/openbudget';
          final registered = _json(
            await service.register(
              session,
              config,
              jsonEncode({
                'client_name': 'Gemini',
                'redirect_uris': [google],
                'token_endpoint_auth_method': 'client_secret_post',
              }),
            ),
          );
          final clientId = registered['client_id']! as String;
          final secret = registered['client_secret']! as String;
          expect(
            registered['token_endpoint_auth_method'],
            'client_secret_post',
          );
          expect(AgentOAuthService.isConfidential(clientId), isTrue);

          final handle = await handleFor(
            authorizeQuery(clientId, redirect: google),
          );
          final decision = await service.approve(
            session,
            userId: userId,
            handle: handle,
            level: AgentAccessLevel.read,
          );
          final code = Uri.parse(decision.redirectUrl).queryParameters['code']!;
          final form = {
            'grant_type': 'authorization_code',
            'code': code,
            'code_verifier': _verifier,
            'client_id': clientId,
          };
          final noSecret = await service.token(session, config, form);
          expect(noSecret.statusCode, 401);
          expect(_json(noSecret)['error'], 'invalid_client');

          final tokens = _json(
            await service.token(session, config, {
              ...form,
              'client_secret': secret,
            }),
          );
          final refresh = tokens['refresh_token']! as String;
          final basic = base64.encode(utf8.encode('$clientId:$secret'));
          final next = _json(
            await service.token(
              session,
              config,
              {'grant_type': 'refresh_token', 'refresh_token': refresh},
              authorization: 'Basic $basic',
            ),
          );
          expect(next['refresh_token'], refresh);

          final wrong = await service.token(
            session,
            config,
            {'grant_type': 'refresh_token', 'refresh_token': refresh},
            authorization:
                'Basic ${base64.encode(utf8.encode('$clientId:nope'))}',
          );
          expect(wrong.statusCode, 401);
        },
      );

      test('then a public client on Google redirects still rotates', () async {
        const google =
            'https://oauth-redirect.googleusercontent.com/r/openbudget';
        final clientId = await registerClient(redirects: [google]);
        final handle = await handleFor(
          authorizeQuery(clientId, redirect: google),
        );
        final decision = await service.approve(
          session,
          userId: userId,
          handle: handle,
          level: AgentAccessLevel.read,
        );
        final tokens = _json(
          await service.token(session, config, {
            'grant_type': 'authorization_code',
            'code': Uri.parse(decision.redirectUrl).queryParameters['code']!,
            'code_verifier': _verifier,
            'client_id': clientId,
          }),
        );
        final refresh = tokens['refresh_token']! as String;
        final next = _json(
          await service.token(session, config, {
            'grant_type': 'refresh_token',
            'refresh_token': refresh,
          }),
        );
        expect(next['refresh_token'], isNot(refresh));
      });

      test('then an unknown auth method is refused', () async {
        final response = await service.register(
          session,
          config,
          jsonEncode({
            'redirect_uris': [_claudeCallback],
            'token_endpoint_auth_method': 'private_key_jwt',
          }),
        );
        expect(response.statusCode, 400);
      });

      test('then an expired access token is refused', () async {
        final tokens = await connect();
        now = now.add(const Duration(hours: 2));
        expect(
          await service.authenticate(
            session,
            config,
            tokens['access_token']! as String,
          ),
          isNull,
        );
      });

      test('then a tampered access token is refused', () async {
        final tokens = await connect();
        final token = tokens['access_token']! as String;
        final tampered = '${token.substring(0, token.length - 2)}xx';
        expect(await service.authenticate(session, config, tampered), isNull);
      });

      test('then revoking ends access at once', () async {
        final tokens = await connect();
        final revoked = await service.revoke(session, config, {
          'token': tokens['refresh_token']! as String,
        });
        expect(revoked.statusCode, 200);
        expect(
          await service.authenticate(
            session,
            config,
            tokens['access_token']! as String,
          ),
          isNull,
        );
      });
    });

    group('when registrations go unused', () {
      test(
        'then they are deleted after a day, unless they connected',
        () async {
          final unused = await registerClient();
          final connected = await registerClient();
          await connect(clientId: connected);

          now = now.add(const Duration(days: 2));
          await registerClient();

          Future<bool> exists(String id) async =>
              await AgentOAuthClient.db.findFirstRow(
                session,
                where: (c) => c.clientId.equals(id),
              ) !=
              null;
          expect(await exists(unused), isFalse);
          expect(await exists(connected), isTrue);
        },
      );
    });

    group('when fetching a metadata document', () {
      late HttpServer server;
      late Uri base;

      setUp(() async {
        server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
        base = Uri.parse('http://127.0.0.1:${server.port}');
        server.listen((request) async {
          switch (request.uri.path) {
            case '/redirect':
              request.response
                ..statusCode = 302
                ..headers.set('location', 'http://169.254.169.254/latest');
            case '/huge':
              request.response.write('x' * (64 * 1024));
            default:
              request.response.write('{"client_id":"ok"}');
          }
          await request.response.close();
        });
      });

      tearDown(() => server.close(force: true));

      test('then a redirect is not followed', () async {
        final response = await AgentOAuthService.fetchDocument(
          base.resolve('/redirect'),
        );
        expect(response.statusCode, 302);
        expect(response.body, isEmpty);
      });

      test('then a body over 16 KiB is not read', () async {
        final response = await AgentOAuthService.fetchDocument(
          base.resolve('/huge'),
        );
        expect(response.statusCode, 413);
      });

      test('then a small document is read', () async {
        final response = await AgentOAuthService.fetchDocument(
          base.resolve('/client.json'),
        );
        expect(response.statusCode, 200);
        expect(response.body, '{"client_id":"ok"}');
      });
    });

    group('when a client uses a metadata document', () {
      const documentUrl = 'https://chatgpt.example/oauth/client.json';

      setUp(() {
        AgentEgressGuard.lookup = (_) async => [
          InternetAddress('93.184.216.34'),
        ];
        AgentOAuthService.fetchMetadataDocument = (url) async => http.Response(
          jsonEncode({
            'client_id': documentUrl,
            'client_name': 'ChatGPT',
            'redirect_uris': ['https://chatgpt.example/connector/oauth/cb'],
            'token_endpoint_auth_method': 'none',
          }),
          200,
        );
      });

      tearDown(() {
        AgentEgressGuard.lookup = InternetAddress.lookup;
      });

      test('then the document names the client and its redirects', () async {
        final handle = await handleFor(
          authorizeQuery(
            documentUrl,
            redirect: 'https://chatgpt.example/connector/oauth/cb',
          ),
        );
        final view = await service.describe(session, handle: handle);
        expect(view.clientName, 'ChatGPT');
        expect(view.redirectHost, 'chatgpt.example');
      });

      test('then a document for another id is refused', () async {
        AgentOAuthService.fetchMetadataDocument = (url) async => http.Response(
          jsonEncode({
            'client_id': 'https://someone-else.example/client.json',
            'redirect_uris': [_claudeCallback],
          }),
          200,
        );
        final response = await service.authorize(
          session,
          config,
          authorizeQuery(
            'https://other.example/oauth/client.json',
          ),
        );
        expect(response.statusCode, 400);
      });
    });

    group('when the person manages connections', () {
      test('then connections are listed and can be disconnected', () async {
        final tokens = await connect(level: AgentAccessLevel.write);
        final connections = await service.listConnections(session, userId);
        final oauth = connections.firstWhere((c) => c.kind == 'oauth');
        expect(oauth.name, 'Claude');
        expect(oauth.accessLevel, AgentAccessLevel.write);

        await service.revokeConnection(
          session,
          userId: userId,
          grantId: oauth.id,
        );
        expect(
          await service.authenticate(
            session,
            config,
            tokens['access_token']! as String,
          ),
          isNull,
        );
      });

      test('then a full-control token sees the write tools over MCP', () async {
        final tokens = await connect(level: AgentAccessLevel.write);
        final response = await AgentMcpHandler(oauth: service).handle(
          session,
          httpMethod: 'POST',
          rawBody: jsonEncode({
            'jsonrpc': '2.0',
            'id': 1,
            'method': 'tools/list',
          }),
          authorization: 'Bearer ${tokens['access_token']}',
        );
        expect(response.statusCode, 200);
        final tools =
            (_json(response)['result']! as Map<String, Object?>)['tools']!
                as List<Object?>;
        final names = [
          for (final tool in tools) (tool! as Map<String, Object?>)['name'],
        ];
        expect(names, contains('create_transaction'));
        expect(names, contains('apply_proposal'));
      });

      test('then a suggest connection gets a step-up challenge', () async {
        final tokens = await connect();
        final response = await AgentMcpHandler(oauth: service).handle(
          session,
          httpMethod: 'POST',
          rawBody: jsonEncode({
            'jsonrpc': '2.0',
            'id': 1,
            'method': 'tools/call',
            'params': {
              'name': 'create_transaction',
              'arguments': <String, Object?>{},
            },
          }),
          authorization: 'Bearer ${tokens['access_token']}',
        );
        final result = _json(response)['result']! as Map<String, Object?>;
        expect(result['isError'], isTrue);
        final meta = result['_meta']! as Map<String, Object?>;
        final challenge =
            (meta['mcp/www_authenticate']! as List<Object?>).single! as String;
        expect(challenge, contains('insufficient_scope'));
        expect(challenge, contains('openbudget.write'));
      });
    });
  });
}
