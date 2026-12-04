import 'dart:async';
import 'dart:convert';
import 'dart:io' show InternetAddress;

import 'package:crypto/crypto.dart';
import 'package:cryptography/helpers.dart';
import 'package:openbudget_server/src/agent/agent_pricing.dart';
import 'package:openbudget_server/src/agent/agent_usage_service.dart';
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// Reader metering accepts traffic only on a separate loopback listener. The
/// colocated proxy must restrict access to the reader service over private TLS.
/// A caller with network access and the key can check plans and spend any
/// asserted owner's managed allowance.
final class ReaderUsageRoute {
  ReaderUsageRoute._(this._pod, this._keyDigest, this._requestLimit);

  static const String routePath = '/internal/reader/usage';
  static const String passwordKey = 'readerUsageServiceKey';
  static const _credentialHeader = HeaderName.custom('x-reader-usage-key');
  static const int _maxBodyBytes = 1024;
  static const int _maxInFlight = 32;
  static const int _failedAuthLimit = 60;
  static const Duration _window = Duration(minutes: 1);
  static final RegExp _keyPattern = RegExp(r'^[A-Za-z0-9_-]{32,256}$');

  final Serverpod _pod;
  final List<int> _keyDigest;
  final int _requestLimit;
  final Stopwatch _clock = Stopwatch()..start();
  Duration _windowOpenedAt = Duration.zero;
  int _failedAuth = 0;
  int _accepted = 0;
  int _inFlight = 0;

  /// An unset or invalid key leaves the private port closed.
  static Future<RelicServer?> start({
    required Serverpod pod,
    required int port,
    required String? serviceKey,
    int requestLimit = 600,
  }) async {
    final key = serviceKey?.trim();
    if (key == null || !_keyPattern.hasMatch(key)) return null;

    final route = ReaderUsageRoute._(pod, _digest(key), requestLimit);
    final app = RelicApp()..post(routePath, route._handle);
    return app.serve(address: InternetAddress.loopbackIPv4, port: port);
  }

  Future<Result> _handle(Request request) async {
    if (request.target.originForm != routePath) return _error(404, 'not_found');

    final now = _clock.elapsed;
    if (now - _windowOpenedAt >= _window) {
      _windowOpenedAt = now;
      _failedAuth = 0;
      _accepted = 0;
    }

    final provided = request.headers[_credentialHeader];
    if (request.headers[HeaderName.authorization] != null ||
        provided == null ||
        provided.length != 1 ||
        !_matches(provided.single)) {
      if (_failedAuth >= _failedAuthLimit) return _error(429, 'rate_limited');
      _failedAuth++;
      return _error(401, 'unauthorized');
    }
    if (_accepted >= _requestLimit || _inFlight >= _maxInFlight) {
      return _error(429, 'rate_limited');
    }
    _accepted++;
    _inFlight++;

    try {
      return await _apply(request);
    } finally {
      _inFlight--;
    }
  }

  Future<Result> _apply(Request request) async {
    if (!_isJson(request.headers)) return _error(415, 'unsupported_media_type');

    final _ReaderUsageCommand command;
    try {
      final raw = await Future.value(
        request.body.readAll(maxLength: _maxBodyBytes),
      ).timeout(const Duration(seconds: 5));
      command = _ReaderUsageCommand.parse(utf8.decode(raw));
    } on TimeoutException {
      return _error(408, 'request_timeout');
    } on MaxBodySizeExceeded {
      return _error(413, 'request_too_large');
    } on FormatException {
      return _error(400, 'invalid_request');
    }

    try {
      final result = await _pod.withSession(
        command.apply,
        enableLogging: false,
      );
      return _json(200, {
        'state': result.state.name,
        'expiresAt': result.expiresAt.toUtc().toIso8601String(),
      });
    } on EntitlementRequiredException {
      return _error(403, 'entitlement_required');
    } on AgentAllowanceExhaustedException {
      return _error(429, 'allowance_exhausted');
    } on DatabaseException {
      return _error(503, 'metering_unavailable');
    } on AgentUsageReservationFailure catch (failure) {
      return switch (failure) {
        AgentUsageReservationFailure.byoRequired => _error(403, 'byo_required'),
        AgentUsageReservationFailure.attemptConflict => _error(
          409,
          'attempt_conflict',
        ),
        AgentUsageReservationFailure.reservationMissing => _error(
          404,
          'reservation_missing',
        ),
      };
    }
  }

  bool _matches(String provided) =>
      _keyPattern.hasMatch(provided) &&
      constantTimeBytesEquality.equals(_digest(provided), _keyDigest);

  static List<int> _digest(String key) =>
      sha256.convert(utf8.encode(key)).bytes;

  static bool _isJson(Headers headers) {
    try {
      return headers[HeaderName.contentType]?.length == 1 &&
          headers.contentType?.mimeType == MimeType.json;
    } on FormatException {
      return false;
    } on HeaderException {
      return false;
    }
  }

  static Response _error(int status, String code) =>
      _json(status, {'code': code});

  static Response _json(int status, Map<String, Object?> body) => Response(
    status,
    headers: Headers.fromMap({
      'cache-control': ['no-store'],
    }),
    body: Body.fromString(jsonEncode(body), mimeType: MimeType.json),
  );
}

enum _ReaderUsageOperation { reserve, settle, release }

/// The only accepted body shapes. Identity is the owner returned by entity.get
/// and asserted by the authenticated reader service, which reads documents
/// (`reader`) and writes spoken notes down (`speech`).
class _ReaderUsageCommand {
  const _ReaderUsageCommand(
    this.operation,
    this.purpose,
    this.attemptId,
    this.userId, {
    this.usage,
    this.audioSeconds,
  });

  factory _ReaderUsageCommand.parse(String body) {
    final json = jsonDecode(body);
    if (json is! Map<String, Object?>) throw const FormatException();
    final purpose = switch (json['purpose']) {
      'reader' => AgentUsagePurpose.reader,
      'speech' => AgentUsagePurpose.speech,
      _ => throw const FormatException(),
    };

    // jsonDecode keeps the last value of repeated keys. Count the separators
    // outside string literals so an ambiguous request cannot reach the meter.
    final keys = _jsonStringOrColon
        .allMatches(body)
        .where((m) => m[0] == ':')
        .length;
    if (keys != json.length) throw const FormatException();

    final operation = switch (json['operation']) {
      'reserve' => _ReaderUsageOperation.reserve,
      'settle' => _ReaderUsageOperation.settle,
      'release' => _ReaderUsageOperation.release,
      _ => throw const FormatException(),
    };
    final attemptId = _parseUuid(json['attemptId']);
    final userId = _parseUuid(json['userId']);

    if (operation != _ReaderUsageOperation.settle && json.length == 4) {
      return _ReaderUsageCommand(operation, purpose, attemptId, userId);
    }

    if (operation == _ReaderUsageOperation.settle &&
        purpose == AgentUsagePurpose.speech &&
        json.length == 5) {
      final seconds = json['audioSeconds'];
      if (seconds is! int ||
          seconds < 0 ||
          seconds > AgentPricing.maxReportedSpeechSeconds) {
        throw const FormatException();
      }
      return _ReaderUsageCommand(
        operation,
        purpose,
        attemptId,
        userId,
        audioSeconds: seconds,
      );
    }

    if (operation != _ReaderUsageOperation.settle ||
        purpose != AgentUsagePurpose.reader ||
        json.length != 7) {
      throw const FormatException();
    }

    final prompt = json['promptTokens'];
    final cached = json['cachedTokens'];
    final completion = json['completionTokens'];
    if (prompt is! int ||
        prompt < 0 ||
        prompt > AgentPricing.maxReportedPromptTokens ||
        cached is! int ||
        cached < 0 ||
        cached > AgentPricing.maxReportedPromptTokens ||
        completion is! int ||
        completion < 0 ||
        completion > AgentPricing.maxReportedCompletionTokens) {
      throw const FormatException();
    }

    return _ReaderUsageCommand(
      operation,
      purpose,
      attemptId,
      userId,
      usage: ChatCompletionUsage(
        promptTokens: prompt,
        cachedTokens: cached,
        completionTokens: completion,
      ),
    );
  }

  static final RegExp _uuid = RegExp(
    r'^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$',
  );
  static final RegExp _jsonStringOrColon = RegExp(r'"(?:[^"\\]|\\.)*"|:');

  final _ReaderUsageOperation operation;
  final AgentUsagePurpose purpose;
  final UuidValue attemptId;
  final UuidValue userId;
  final ChatCompletionUsage? usage;
  final int? audioSeconds;

  static UuidValue _parseUuid(Object? value) {
    if (value is! String || value.length != 36 || !_uuid.hasMatch(value)) {
      throw const FormatException();
    }
    return UuidValue.fromString(value.toLowerCase());
  }

  Future<AgentUsageReservation> apply(Session session) => switch (operation) {
    _ReaderUsageOperation.reserve => AgentUsageService.reserve(
      session,
      attemptId: attemptId,
      userId: userId,
      purpose: purpose,
    ),
    _ReaderUsageOperation.settle => AgentUsageService.settle(
      session,
      attemptId: attemptId,
      userId: userId,
      purpose: purpose,
      usage: usage,
      audioSeconds: audioSeconds,
    ),
    _ReaderUsageOperation.release => AgentUsageService.release(
      session,
      attemptId: attemptId,
      userId: userId,
      purpose: purpose,
    ),
  };
}
