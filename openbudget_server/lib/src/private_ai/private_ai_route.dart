import 'dart:async';
import 'dart:typed_data';

import 'package:http/http.dart' as http;
import 'package:openbudget_server/src/private_ai/private_ai_config.dart';
import 'package:openbudget_server/src/private_ai/private_ai_relay.dart';
import 'package:serverpod/serverpod.dart';

/// Thin Relic adapter for [PrivateAiRelay].
///
/// Mounted at `<relayPath>/v1/chat/completions` and
/// `<relayPath>/v1/audio/transcriptions`. The app's enclave client calls it
/// from the browser, so it answers CORS preflights. It authenticates with
/// a bearer token and no cookies, so any origin may call it.
class PrivateAiRoute extends Route {
  PrivateAiRoute(this.relayedPath, {PrivateAiRelay? relay})
    : _relay = relay ?? PrivateAiRelay(),
      super(methods: {Method.post, Method.options});

  /// The path under the relay this route forwards.
  final String relayedPath;
  final PrivateAiRelay _relay;

  /// Mounts the relay and its attestation route on [server].
  static void addAll(WebServer server, {http.Client? client}) {
    final relay = PrivateAiRelay(client: client);
    for (final path in PrivateAiRelay.paths) {
      server.addRoute(
        PrivateAiRoute(path, relay: relay),
        '${PrivateAiConfig.relayPath}$path',
      );
    }
    server.addRoute(
      PrivateAiAttestationRoute(client: client),
      '${PrivateAiConfig.relayPath}/attestation',
    );
  }

  @override
  Future<Result> handleCall(Session session, Request request) async {
    if (request.method == Method.options) {
      return Response(204, headers: _cors());
    }
    final Uint8List bytes;
    try {
      bytes = await request.body.readAll(
        maxLength: PrivateAiRelay.maxRequestBytes(relayedPath),
      );
    } on MaxBodySizeExceeded {
      return _toRelic(PrivateAiReply.refusal(413, 'request_too_large'));
    }
    final reply = await _relay.forward(
      session,
      PrivateAiRequest(
        path: relayedPath,
        headers: {
          for (final entry in request.headers.toMap().entries)
            entry.key.toLowerCase(): entry.value.first,
        },
        body: bytes,
      ),
    );
    return _toRelic(reply);
  }
}

/// Passes the provider's attestation bundle through, so the browser can
/// verify the enclave without calling a third party first.
///
/// The relay cannot forge it: the bundle is signed by the hardware vendor
/// and checked on the device. A short cache keeps the provider from being
/// called for every page load.
class PrivateAiAttestationRoute extends Route {
  PrivateAiAttestationRoute({this.client})
    : super(methods: {Method.get, Method.options});

  /// The HTTP client, or null to open one per request.
  final http.Client? client;

  static const Duration _cacheFor = Duration(minutes: 5);
  static const int _maxBytes = 2 * 1024 * 1024;

  ({DateTime at, Uint8List body, String type})? _cached;

  @override
  Future<Result> handleCall(Session session, Request request) async {
    if (request.method == Method.options) {
      return Response(204, headers: _cors());
    }
    if (PrivateAiConfig.apiKey(session) == null) {
      return _toRelic(PrivateAiReply.refusal(503, 'private_ai_unavailable'));
    }
    final cached = _cached;
    final now = DateTime.now();
    if (cached != null && now.difference(cached.at) < _cacheFor) {
      return _bundle(cached.body, cached.type);
    }
    final client = this.client ?? http.Client();
    try {
      final response = await client
          .get(PrivateAiConfig.attestationUrl)
          .timeout(const Duration(seconds: 20));
      if (response.statusCode != 200 || response.bodyBytes.length > _maxBytes) {
        return _toRelic(PrivateAiReply.refusal(502, 'attestation_unavailable'));
      }
      final type = response.headers['content-type'] ?? 'application/json';
      _cached = (at: now, body: response.bodyBytes, type: type);
      return _bundle(response.bodyBytes, type);
    } on Object {
      return _toRelic(PrivateAiReply.refusal(502, 'attestation_unavailable'));
    } finally {
      if (this.client == null) client.close();
    }
  }

  static Result _bundle(Uint8List body, String type) => _toRelic(
    PrivateAiReply(
      statusCode: 200,
      body: body,
      headers: {'content-type': type, 'cache-control': 'public, max-age=300'},
    ),
  );
}

Headers _cors([Map<String, String> extra = const {}]) => Headers.fromMap({
  'access-control-allow-origin': ['*'],
  'access-control-allow-methods': ['GET, POST, OPTIONS'],
  'access-control-allow-headers': [
    'authorization, content-type, accept, ehbp-encapsulated-key, x-tinfoil-enclave-url, x-tinfoil-model, x-tinfoil-max-output-tokens',
  ],
  'access-control-expose-headers': ['ehbp-response-nonce'],
  'access-control-max-age': ['600'],
  for (final entry in extra.entries) entry.key: [entry.value],
});

Result _toRelic(PrivateAiReply reply) {
  final type = reply.headers['content-type'];
  final body = reply.body;
  return Response(
    reply.statusCode,
    body: body == null || body.isEmpty
        ? null
        : Body.fromData(
            body,
            mimeType: type == null
                ? null
                : MimeType.parse(type.split(';').first.trim()),
          ),
    headers: _cors({
      for (final entry in reply.headers.entries)
        if (entry.key != 'content-type') entry.key: entry.value,
    }),
  );
}
