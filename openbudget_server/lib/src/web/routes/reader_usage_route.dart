import 'dart:convert';

import 'package:crypto/crypto.dart';
import 'package:cryptography/helpers.dart';
import 'package:openbudget_server/src/agent/agent_usage_service.dart';
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:serverpod/serverpod.dart';

/// Service-only entry point for the reader's managed provider attempts.
class ReaderUsageRoute extends Route {
  ReaderUsageRoute() : super(methods: {Method.post});

  static const String routePath = '/internal/reader/usage';
  static const String _password = 'readerUsageServiceKey';
  static const _credentialHeader = HeaderName.custom('x-reader-usage-key');
  static const int _maxBodyBytes = 1024;

  @override
  Future<Result> handleCall(Session session, Request request) async {
    final provided = request.headers[_credentialHeader];
    final expected = session.passwords[_password];

    if (provided == null ||
        provided.length != 1 ||
        expected == null ||
        expected.length < 32 ||
        !_matches(provided.single, expected)) {
      return _error(401, 'unauthorized');
    }

    if (request.headers.contentType?.mimeType != MimeType.json) {
      return _error(415, 'unsupported_media_type');
    }

    final _ReaderUsageCommand command;
    try {
      final raw = await request.body.readAll(maxLength: _maxBodyBytes);
      command = _ReaderUsageCommand.parse(utf8.decode(raw));
    } on MaxBodySizeExceeded {
      return _error(413, 'request_too_large');
    } on FormatException {
      return _error(400, 'invalid_request');
    }

    try {
      final result = await command.apply(session);
      return _json(200, {
        'state': result.state.name,
        'expiresAt': result.expiresAt.toUtc().toIso8601String(),
      });
    } on EntitlementRequiredException {
      return _error(403, 'entitlement_required');
    } on AgentAllowanceExhaustedException {
      return _error(429, 'allowance_exhausted');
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
        AgentUsageReservationFailure.reservationExpired => _error(
          409,
          'reservation_expired',
        ),
      };
    }
  }

  static bool _matches(String provided, String expected) =>
      constantTimeBytesEquality.equals(
        sha256.convert(utf8.encode(provided)).bytes,
        sha256.convert(utf8.encode(expected)).bytes,
      );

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
/// and asserted by the authenticated reader service.
class _ReaderUsageCommand {
  const _ReaderUsageCommand(
    this.operation,
    this.attemptId,
    this.userId,
    this.usage,
  );

  factory _ReaderUsageCommand.parse(String body) {
    final json = jsonDecode(body);
    if (json is! Map<String, Object?> || json['purpose'] != 'reader') {
      throw const FormatException();
    }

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
      return _ReaderUsageCommand(operation, attemptId, userId, null);
    }

    if (operation != _ReaderUsageOperation.settle || json.length != 7) {
      throw const FormatException();
    }

    final prompt = json['promptTokens'];
    final cached = json['cachedTokens'];
    final completion = json['completionTokens'];
    if (prompt is! int ||
        prompt < 1 ||
        prompt > AgentUsageService.maxZenPromptTokens ||
        cached is! int ||
        cached < 0 ||
        cached > prompt ||
        completion is! int ||
        completion < 0 ||
        completion > AgentUsageService.maxZenCompletionTokens) {
      throw const FormatException();
    }

    return _ReaderUsageCommand(
      operation,
      attemptId,
      userId,
      ChatCompletionUsage(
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
  final UuidValue attemptId;
  final UuidValue userId;
  final ChatCompletionUsage? usage;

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
      purpose: AgentUsagePurpose.reader,
    ),
    _ReaderUsageOperation.settle => AgentUsageService.settle(
      session,
      attemptId: attemptId,
      userId: userId,
      purpose: AgentUsagePurpose.reader,
      usage: usage!,
    ),
    _ReaderUsageOperation.release => AgentUsageService.release(
      session,
      attemptId: attemptId,
      userId: userId,
      purpose: AgentUsagePurpose.reader,
    ),
  };
}
