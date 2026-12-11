import 'dart:convert';
import 'dart:io';

import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:test/test.dart';

import 'eval/eval_evidence.dart';
import 'eval/eval_fixtures.dart';
import 'eval/eval_runner.dart';
import 'eval/live_eval_provider.dart';
import 'eval/strict_yaml.dart';

void main() {
  test('selects Zen by default and requires an explicit Go selection', () {
    expect(LiveEvalProvider.select({}), LiveEvalProvider.zen);
    expect(
      LiveEvalProvider.select({LiveEvalProvider.providerVariable: 'go'}),
      LiveEvalProvider.go,
    );
    expect(
      () =>
          LiveEvalProvider.select({LiveEvalProvider.providerVariable: 'other'}),
      throwsStateError,
    );
  });

  test('Zen requires its own key even when both Go keys are set', () {
    const goKeys = {
      'OPENCODE_GO_API_KEY': 'test-go-key',
      'OPENCODE_API_KEY': 'test-native-key',
    };
    final provider = LiveEvalProvider.select(goKeys);
    expect(() => provider.readKey(goKeys), throwsStateError);
    expect(
      provider.readKey({...goKeys, 'OPENCODE_ZEN_API_KEY': ' test-zen-key '}),
      'test-zen-key',
    );
  });

  test('Go prefers its explicit key and falls back to the native key', () {
    const provider = LiveEvalProvider.go;
    const nativeKey = {'OPENCODE_API_KEY': ' test-native-key '};
    expect(provider.readKey(nativeKey), 'test-native-key');
    expect(
      provider.readKey({...nativeKey, 'OPENCODE_GO_API_KEY': ' test-go-key '}),
      'test-go-key',
    );
  });

  test('Go rejects missing and blank keys', () {
    const provider = LiveEvalProvider.go;
    expect(
      () => provider.readKey({'OPENCODE_ZEN_API_KEY': 'test-zen-key'}),
      throwsStateError,
    );
    expect(
      () => provider.readKey({'OPENCODE_API_KEY': '  '}),
      throwsStateError,
    );
    expect(
      () => provider.readKey({
        'OPENCODE_GO_API_KEY': '  ',
        'OPENCODE_API_KEY': 'test-native-key',
      }),
      throwsStateError,
    );
  });

  test(
    'Go requests stay on its endpoint and use one opaque id per turn',
    () async {
      final sessions = <String?>[];
      final transport = RecordingClient(
        MockClient((request) async {
          expect(request.url.toString(), LiveEvalProvider.go.endpoint);
          expect(request.headers['authorization'], 'Bearer test-go-key');
          expect(request.headers['user-agent'], 'OpenBudget-Eval/1');
          expect(request.followRedirects, isFalse);
          sessions.add(request.headers['x-opencode-session']);
          return _response(LiveEvalProvider.model);
        }),
        provider: LiveEvalProvider.go,
      );
      addTearDown(transport.close);

      transport.reset();
      await _complete(transport);
      await _complete(transport);
      transport.reset();
      await _complete(transport);

      expect(sessions.first, matches(RegExp(r'^[a-f0-9-]{36}$')));
      expect(sessions[0], sessions[1]);
      expect(sessions[2], isNot(sessions[1]));
    },
  );

  test('the transport blocks endpoint or model drift before egress', () async {
    final transport = RecordingClient(
      MockClient((_) async => throw StateError('unexpected send')),
      provider: LiveEvalProvider.go,
    )..reset();
    addTearDown(transport.close);

    await expectLater(
      _complete(transport, endpoint: LiveEvalProvider.zen.endpoint),
      throwsA(isA<AgentProviderException>()),
    );
    await expectLater(
      _complete(transport, model: 'wrong-model'),
      throwsA(isA<AgentProviderException>()),
    );
    expect(transport.failure, 'Unexpected outbound eval endpoint or model');
  });

  test('a successful HTTP response from a different model fails', () async {
    final transport = RecordingClient(
      MockClient((_) async => _response('wrong-model')),
      provider: LiveEvalProvider.go,
    )..reset();
    addTearDown(transport.close);

    await expectLater(
      _complete(transport),
      throwsA(isA<AgentProviderException>()),
    );
    expect(transport.failure, 'Unexpected model in the eval response');
  });

  test('only a full outbound card result supplies evidence for a skill', () {
    final evidence = EvalEvidence();
    const card = {
      'citeAs': 'test-card',
      'skill': 'double-entry-ledger',
      'sources': [
        {'url': 'https://example.test/source'},
      ],
    };
    for (final result in [
      {'elided': true, 'citeAs': 'test-card'},
      {'error': 'backend down'},
      {
        'cards': [card],
      },
    ]) {
      evidence.addMessages(_toolMessages(result));
      expect(evidence.retrievedKeys, isEmpty);
      expect(evidence.skillsByKey, isEmpty);
    }

    evidence.addMessages(
      _toolMessages({
        'cards': [
          {...card, 'body': 'The retrieved workflow.'},
        ],
      }),
    );
    expect(evidence.retrievedKeys, {'test-card'});
    expect(evidence.skillsByKey, {'test-card': 'double-entry-ledger'});
  });

  test('two files for one country can be selected independently', () {
    final directory = Directory.systemTemp.createTempSync(
      'money-guide-goldens',
    );
    addTearDown(() => directory.deleteSync(recursive: true));
    Directory('${directory.path}/golden').createSync();
    for (final name in ['gb', 'gb-accounting']) {
      File('${directory.path}/golden/$name.yaml').writeAsStringSync('''
country: GB
fixture: gb_company
questions:
  - id: $name-01
    ask: Test question
    expect:
      behaviour: answer
''');
    }

    expect(loadGoldenFiles(root: directory.path).keys, [
      'gb-accounting.yaml',
      'gb.yaml',
    ]);
    expect(
      loadGoldenFiles(
        root: directory.path,
        selection: 'gb-accounting.yaml',
      ).keys,
      ['gb-accounting.yaml'],
    );
    expect(
      () => loadGoldenFiles(root: directory.path, selection: 'unknown.yaml'),
      throwsA(isA<EvalFormatException>()),
    );
  });
}

Future<ChatCompletionResult> _complete(
  RecordingClient transport, {
  String endpoint =
      'https://opencode.ai/inference/go/openai/v1/chat/completions',
  String model = LiveEvalProvider.model,
}) => ChatCompletionsClient(httpClient: transport).complete(
  endpoint: Uri.parse(endpoint),
  apiKey: 'test-go-key',
  model: model,
  messages: const [
    {'role': 'user', 'content': 'Fixture question'},
  ],
  tools: const [],
);

http.Response _response(String model) => http.Response(
  jsonEncode({
    'model': model,
    'choices': [
      {
        'message': {'content': 'Fixture answer.'},
      },
    ],
    'usage': {'prompt_tokens': 10, 'completion_tokens': 5},
  }),
  200,
);

List<Map<String, Object?>> _toolMessages(Map<String, Object?> result) => [
  {
    'role': 'assistant',
    'tool_calls': [
      {
        'id': 'test',
        'function': {'name': 'search_knowledge'},
      },
    ],
  },
  {'role': 'tool', 'tool_call_id': 'test', 'content': jsonEncode(result)},
];
