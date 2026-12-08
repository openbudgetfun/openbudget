import 'dart:async';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:http/http.dart' as http;
import 'package:openbudget_core/openbudget_core.dart' show ObLogger;
import 'package:openbudget_server/src/agent/agent_usage_service.dart';
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:openbudget_server/src/billing/entitlement_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/private_ai/private_ai_config.dart';
import 'package:serverpod/serverpod.dart';

/// One sealed request as the route read it.
@immutable
class PrivateAiRequest {
  const PrivateAiRequest({
    required this.path,
    required this.headers,
    required this.body,
  });

  /// The path under the relay, such as `/v1/chat/completions`.
  final String path;

  /// Request headers, keyed by lower-case names.
  final Map<String, String> headers;

  /// The sealed body, which the relay cannot read.
  final Uint8List body;
}

/// One answer from the relay.
@immutable
class PrivateAiReply {
  const PrivateAiReply({
    required this.statusCode,
    this.body,
    this.headers = const {},
  });

  /// An answer from the relay itself, never from the enclave.
  factory PrivateAiReply.refusal(int statusCode, String code) => PrivateAiReply(
    statusCode: statusCode,
    body: Uint8List.fromList('{"error":"$code"}'.codeUnits),
    headers: const {'content-type': 'application/json'},
  );

  final int statusCode;
  final Uint8List? body;

  /// Response headers, keyed by lower-case names.
  final Map<String, String> headers;
}

/// What the enclave reported a call cost.
@immutable
class PrivateAiUsage {
  const PrivateAiUsage({
    required this.promptTokens,
    required this.completionTokens,
    this.costMicroUsd,
    this.model,
  });

  final int promptTokens;
  final int completionTokens;

  /// The cost the enclave reported, rounded up to a whole micro-dollar.
  final int? costMicroUsd;
  final String? model;

  /// Reads `X-Tinfoil-Usage-Metrics`, such as
  /// `prompt=67,completion=42,total=109,model=deepseek-v4-1-flash,cost_usd=0.0002`.
  ///
  /// Returns null when the header is missing or says nothing usable.
  static PrivateAiUsage? parse(String? header) {
    if (header == null || header.trim().isEmpty) return null;
    final values = <String, String>{};
    for (final part in header.split(',')) {
      final index = part.indexOf('=');
      if (index <= 0) continue;
      values[part.substring(0, index).trim().toLowerCase()] = part
          .substring(index + 1)
          .trim();
    }
    final prompt = int.tryParse(values['prompt'] ?? '');
    final completion = int.tryParse(values['completion'] ?? '');
    final cost = double.tryParse(values['cost_usd'] ?? '');
    if (prompt == null && completion == null && cost == null) return null;
    if ((prompt ?? 0) < 0 || (completion ?? 0) < 0) return null;
    if (cost != null && (cost.isNaN || cost.isInfinite || cost < 0)) {
      return null;
    }
    return PrivateAiUsage(
      promptTokens: prompt ?? 0,
      completionTokens: completion ?? 0,
      costMicroUsd: cost == null ? null : (cost * 1000000).ceil(),
      model: values['model'],
    );
  }
}

/// Forwards sealed requests to an attested enclave and meters them.
///
/// The device encrypts each request to a key it has checked belongs to an
/// attested enclave (EHBP, HPKE), so the relay forwards bytes it cannot
/// open. What it can see, and what it does with it:
///
/// - who is asking, so it can check the plan and the allowance;
/// - the model, the output cap and the enclave host, from headers it
///   enforces;
/// - the body size, to size the allowance hold;
/// - the usage the enclave reports, to charge the allowance.
///
/// It adds the provider key, so devices never hold it, and it never logs a
/// body or a header value.
class PrivateAiRelay {
  PrivateAiRelay({this.client});

  static final ObLogger _log = ObLogger('PrivateAiRelay');

  /// The HTTP client, or null to open one per request.
  final http.Client? client;

  static const String _chatPath = '/v1/chat/completions';
  static const String _audioPath = '/v1/audio/transcriptions';

  static final RegExp _encapsulatedKey = RegExp(r'^[0-9a-fA-F]{64}$');

  /// The paths the relay forwards, so the route can refuse others early.
  static const Set<String> paths = {_chatPath, _audioPath};

  /// The largest body the route should read for [path].
  static int maxRequestBytes(String path) => path == _audioPath
      ? PrivateAiConfig.maxAudioRequestBytes
      : PrivateAiConfig.maxChatRequestBytes;

  /// The most a chat request of [bodyBytes] can cost: every byte a token
  /// at the input ceiling, plus the output cap at the output ceiling.
  static int chatHoldMicroUsd(PrivateModelRate rate, int bodyBytes) =>
      (bodyBytes * rate.inputMicroUsdPerMillion +
          PrivateAiConfig.maxOutputTokens * rate.outputMicroUsdPerMillion +
          999999) ~/
      1000000;

  /// What to charge for a call the enclave answered.
  ///
  /// The enclave's reported cost wins. Without one, the tokens it reported
  /// are priced at the ceiling rates. Without either, the whole hold is
  /// charged, so a reply that hides its usage never costs less.
  static int chargeMicroUsd({
    required PrivateAiUsage? usage,
    required PrivateModelRate? rate,
    required int holdMicroUsd,
  }) {
    if (usage == null) return holdMicroUsd;
    final reported = usage.costMicroUsd;
    if (reported != null) return reported;
    if (rate == null) return holdMicroUsd;
    return (usage.promptTokens * rate.inputMicroUsdPerMillion +
            usage.completionTokens * rate.outputMicroUsdPerMillion +
            999999) ~/
        1000000;
  }

  /// Forwards [request] for the signed-in user.
  Future<PrivateAiReply> forward(
    Session session,
    PrivateAiRequest request,
  ) async {
    final userIdentifier = session.authenticated?.userIdentifier;
    if (userIdentifier == null) {
      return PrivateAiReply.refusal(401, 'sign_in_required');
    }
    final userId = UuidValue.fromString(userIdentifier);
    final apiKey = PrivateAiConfig.apiKey(session);
    if (apiKey == null) {
      return PrivateAiReply.refusal(503, 'private_ai_unavailable');
    }
    if (!paths.contains(request.path)) {
      return PrivateAiReply.refusal(404, 'not_found');
    }
    final isChat = request.path == _chatPath;

    final model = request.headers['x-tinfoil-model']?.trim() ?? '';
    final rate = isChat ? PrivateAiConfig.chatModels[model] : null;
    if (isChat ? rate == null : !PrivateAiConfig.audioModels.contains(model)) {
      return PrivateAiReply.refusal(400, 'model_not_allowed');
    }
    final enclave = Uri.tryParse(
      request.headers['x-tinfoil-enclave-url']?.trim() ?? '',
    );
    if (enclave == null || !PrivateAiConfig.isEnclaveUrl(enclave)) {
      return PrivateAiReply.refusal(400, 'enclave_not_allowed');
    }
    final sealedKey = request.headers['ehbp-encapsulated-key']?.trim() ?? '';
    if (!_encapsulatedKey.hasMatch(sealedKey)) {
      // Privacy mode only forwards sealed bodies; a plain one would be
      // readable here, which is exactly what the person paid to avoid.
      return PrivateAiReply.refusal(400, 'sealed_body_required');
    }
    if (request.body.isEmpty ||
        request.body.length > maxRequestBytes(request.path)) {
      return PrivateAiReply.refusal(413, 'request_too_large');
    }

    if (!await EntitlementService.includesPrivacy(session, userId)) {
      return PrivateAiReply.refusal(402, 'private_plan_required');
    }

    final hold = isChat
        ? chatHoldMicroUsd(rate!, request.body.length)
        : PrivateAiConfig.audioHoldMicroUsd;
    final attemptId = const Uuid().v4obj();
    try {
      await AgentUsageService.reserve(
        session,
        attemptId: attemptId,
        userId: userId,
        purpose: AgentUsagePurpose.privateAi,
        holdMicroUsd: hold,
      );
    } on AgentAllowanceExhaustedException {
      return PrivateAiReply.refusal(429, 'allowance_exhausted');
    }

    final upstream = http.Request(
      'POST',
      enclave.replace(path: request.path),
    );
    upstream.headers.addAll({
      'authorization': 'Bearer $apiKey',
      'content-type':
          request.headers['content-type'] ?? 'application/octet-stream',
      'accept': request.headers['accept'] ?? 'application/json',
      'ehbp-encapsulated-key': sealedKey,
      'x-tinfoil-model': model,
      'x-tinfoil-max-output-tokens': '${_outputCap(request.headers)}',
      'x-tinfoil-completion-count': '1',
      'x-tinfoil-request-usage-metrics': 'true',
    });
    upstream.bodyBytes = request.body;

    final client = this.client ?? http.Client();
    final http.StreamedResponse response;
    final Uint8List body;
    try {
      response = await client
          .send(upstream)
          .timeout(PrivateAiConfig.upstreamTimeout);
      body = await _readCapped(
        response.stream,
      ).timeout(PrivateAiConfig.upstreamTimeout);
    } on Object catch (error) {
      _log.warning('Enclave request failed: ${error.runtimeType}');
      await _release(session, attemptId, userId);
      return error is _TooLarge
          ? PrivateAiReply.refusal(502, 'reply_too_large')
          : PrivateAiReply.refusal(502, 'enclave_unreachable');
    } finally {
      if (this.client == null) client.close();
    }

    final usage = PrivateAiUsage.parse(
      response.headers['x-tinfoil-usage-metrics'],
    );
    final ok = response.statusCode >= 200 && response.statusCode < 300;
    if (!ok && usage == null) {
      await _release(session, attemptId, userId);
    } else {
      final cost = chargeMicroUsd(usage: usage, rate: rate, holdMicroUsd: hold);
      await AgentUsageService.settle(
        session,
        attemptId: attemptId,
        userId: userId,
        purpose: AgentUsagePurpose.privateAi,
        usage: ChatCompletionUsage(
          promptTokens: usage?.promptTokens ?? 0,
          cachedTokens: 0,
          completionTokens: usage?.completionTokens ?? 0,
        ),
        provider: AgentProvider.enclave,
        model: model,
        costMicroUsd: cost,
      );
    }

    return PrivateAiReply(
      statusCode: response.statusCode,
      body: body,
      headers: {
        'content-type':
            response.headers['content-type'] ?? 'application/octet-stream',
        'ehbp-response-nonce': ?response.headers['ehbp-response-nonce'],
        'cache-control': 'no-store',
      },
    );
  }

  /// The output cap the device asked for, never above the relay's.
  static int _outputCap(Map<String, String> headers) {
    final asked = int.tryParse(
      headers['x-tinfoil-max-output-tokens']?.trim() ?? '',
    );
    if (asked == null || asked <= 0) return PrivateAiConfig.maxOutputTokens;
    return math.min(asked, PrivateAiConfig.maxOutputTokens);
  }

  static Future<Uint8List> _readCapped(Stream<List<int>> stream) async {
    final builder = BytesBuilder(copy: false);
    await for (final chunk in stream) {
      builder.add(chunk);
      if (builder.length > PrivateAiConfig.maxResponseBytes) {
        throw const _TooLarge();
      }
    }
    return builder.takeBytes();
  }

  static Future<void> _release(
    Session session,
    UuidValue attemptId,
    UuidValue userId,
  ) => AgentUsageService.release(
    session,
    attemptId: attemptId,
    userId: userId,
    purpose: AgentUsagePurpose.privateAi,
  );
}

class _TooLarge implements Exception {
  const _TooLarge();
}
