import 'dart:async';
import 'dart:convert';
import 'dart:math';

import 'package:http/http.dart' as http;
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:openbudget_server/src/generated/protocol.dart';

import 'skill_catalog.dart';

const goModel = 'deepseek-v4.1-flash';
const _maxRequests = 3;
const _maxToolCallsPerResponse = 4;

typedef RoutingObservation = ({
  List<SkillCall> calls,
  int requests,
  bool hitLimit,
});

/// Fixed provider failures are safe to report without echoing a response body.
final class RoutingProviderException implements Exception {
  const RoutingProviderException(this.message);

  final String message;
}

/// Runs a single-use Go conversation given only synthetic task text and a catalog.
final class GoSkillRouter {
  GoSkillRouter({
    required this._client,
    required this._apiKey,
    required SkillCatalog catalog,
  }) : _catalog = catalog,
       _descriptions = catalog.describe();

  static final Uri _endpoint = Uri.parse(
    'https://opencode.ai/inference/go/openai/v1/chat/completions',
  );
  static final _random = Random.secure();

  final http.Client _client;
  final String _apiKey;
  final SkillCatalog _catalog;
  final String _descriptions;

  /// Runs the tool loop and returns structured events without model prose.
  Future<RoutingObservation> route(String scenario) async {
    final session = List.generate(
      16,
      (_) => _random.nextInt(256),
    ).map((byte) => byte.toRadixString(16).padLeft(2, '0')).join();
    final messages = <Map<String, Object?>>[
      {
        'role': 'system',
        'content':
            '''
You are choosing reference skills for a bookkeeping or tax task.
Use load_skill when a catalog skill is applicable. If jurisdiction or scope is
unclear, or the catalog has no suitable skill, you may stop without loading one.
After loading enough reference material, stop with a brief routing rationale.
Do not prepare an answer to the bookkeeping or tax task.

Discovery catalog:
$_descriptions
''',
      },
      {'role': 'user', 'content': scenario},
    ];
    final calls = <SkillCall>[];
    final loaded = <String>{};

    for (var request = 1; request <= _maxRequests; request++) {
      final turn = await _complete(session, messages);
      if (turn.calls.isEmpty) {
        return (calls: calls, requests: request, hitLimit: turn.truncated);
      }

      if (request == _maxRequests ||
          turn.truncated ||
          turn.calls.length > _maxToolCallsPerResponse) {
        // A tool result needs a subsequent completion. Count this as an
        // incomplete run rather than reading content the model cannot receive.
        calls.addAll([
          for (final call in turn.calls)
            _catalog.load(call, loaded, serve: false).call,
        ]);
        return (calls: calls, requests: request, hitLimit: true);
      }

      messages.add({
        'role': 'assistant',
        'content': turn.content,
        'reasoning_content': ?turn.reasoning,
        'tool_calls': [for (final call in turn.calls) call.toJson()],
      });

      for (final call in turn.calls) {
        final result = _catalog.load(call, loaded);
        calls.add(result.call);
        messages.add({
          'role': 'tool',
          'tool_call_id': call.id,
          'content': result.content,
        });
      }
    }

    throw StateError('The routing loop exceeded its request bound.');
  }

  /// Keeps DeepSeek's reasoning with its tool call for the next Go request.
  Future<_GoTurn> _complete(
    String session,
    List<Map<String, Object?>> messages,
  ) async {
    final body = jsonEncode({
      'model': goModel,
      'messages': messages,
      'tools': [_catalog.tool],
      'tool_choice': 'auto',
      'stream': false,
      'max_tokens': 2048,
    });
    if (body.contains(_apiKey)) {
      throw const RoutingProviderException(
        'Blocked a credential in the request body.',
      );
    }

    final request = http.Request('POST', _endpoint)
      ..followRedirects = false
      ..maxRedirects = 0
      ..headers.addAll({
        'Authorization': 'Bearer $_apiKey',
        'Content-Type': 'application/json',
        'Accept': 'application/json',
        'User-Agent': 'OpenBudget-Skill-Eval/1.0',
        'x-opencode-session': session,
      })
      ..body = body;

    final http.Response response;
    try {
      response = await _client
          .send(request)
          .then(http.Response.fromStream)
          .timeout(ChatCompletionsClient.requestTimeout);
    } on TimeoutException {
      throw const RoutingProviderException('The Go provider timed out.');
    } on Exception {
      throw const RoutingProviderException('The Go transport failed.');
    }

    if (response.statusCode < 200 || response.statusCode >= 300) {
      throw RoutingProviderException(
        'Go returned HTTP ${response.statusCode}.',
      );
    }

    try {
      return _parseTurn(jsonDecode(utf8.decode(response.bodyBytes)));
    } on FormatException {
      throw const RoutingProviderException(
        'Go returned an invalid completion.',
      );
    } on AgentProviderException {
      throw const RoutingProviderException('Go returned an invalid tool call.');
    }
  }
}

typedef _GoTurn = ({
  String? content,
  String? reasoning,
  List<ChatCompletionToolCall> calls,
  bool truncated,
});

/// Decodes the Go turn, retaining the fields required for tool continuation.
_GoTurn _parseTurn(Object? response) {
  if (response case {
    'choices': [
      {'message': final Map<String, Object?> message} && final choice,
      ...,
    ],
  }) {
    final rawCalls = message['tool_calls'] ?? const <Object?>[];
    if (rawCalls is! List<Object?>) {
      throw const FormatException('Invalid tool calls.');
    }

    return (
      content: switch (message['content']) {
        final String content => content,
        _ => null,
      },
      reasoning: switch (message['reasoning_content']) {
        final String reasoning => reasoning,
        _ => null,
      },
      calls: [
        for (final (index, call) in rawCalls.indexed)
          if (call case final Map<String, Object?> fields)
            ChatCompletionToolCall.fromJson(fields, index)
          else
            throw const FormatException('Invalid tool call.'),
      ],
      truncated: choice['finish_reason'] == 'length',
    );
  }

  throw const FormatException('Invalid chat completion shape.');
}
