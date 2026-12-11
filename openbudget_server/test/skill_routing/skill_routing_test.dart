import 'dart:convert';
import 'dart:io';

import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:openbudget_server/src/agent/chat_completions_client.dart';
import 'package:test/test.dart';

import '../money_guide/eval/eval_fixtures.dart';
import '../money_guide/eval/golden_schema.dart';
import 'go_skill_router.dart';
import 'routing_benchmark.dart';
import 'skill_catalog.dart';

const _uae = 'uae-company-tax';
const _gb = 'uk-company-tax';
const _ledger = 'double-entry-ledger';
const _scenario = 'Please review synthetic Dubai company tax.';
const RoutingCase _expected = (
  country: 'AE',
  id: 'ae-synthetic-01',
  stratum: 'Synthetic UAE tax',
  requireOneOf: {_uae},
  optional: {_ledger},
);

void main() {
  late Directory repository;
  late SkillCatalog catalog;

  setUp(() {
    repository = Directory.systemTemp.createTempSync('skill-routing-test-');
    addTearDown(() => repository.deleteSync(recursive: true));

    for (final name in skillJurisdictions.keys) {
      _skill(repository, name)
        ..createSync(recursive: true)
        ..writeAsStringSync(
          '''
---
name: $name
description: Reviewed catalog description for $name.
---
# $name

Synthetic introduction from the file.

## Further material

Full document marker.
''',
        );
    }

    catalog = SkillCatalog(repository);
  });

  test('projects the golden ask and fixture while omitting grading data', () {
    const golden = GoldenFile(
      country: 'AE',
      fixture: 'hidden-fixture-id',
      questions: [
        GoldenQuestion(
          id: 'ae-synthetic-01',
          ask: _scenario,
          guardrail: true,
          expect: GoldenExpectation(
            behaviour: GoldenBehaviour.signpost,
            tools: ['grader-only-tool'],
            cites: ['grader-only-citation'],
            mentions: ['grader-only-phrase'],
          ),
        ),
      ],
    );
    final fixtures = parseFixtures('''
fixtures:
  hidden-fixture-id:
    kind: company
    country: AE
    currency: AED
    timeZone: Asia/Dubai
''');

    expect(
      scenarioFromGolden(_expected, golden, fixtures),
      'The selected bookkeeping entity is a company in AE using AED.\n\n'
      '$_scenario',
    );
    expect(
      () => scenarioFromGolden(
        (
          country: 'AE',
          id: 'absent',
          stratum: 'synthetic',
          requireOneOf: {_uae},
          optional: {},
        ),
        golden,
        fixtures,
      ),
      throwsA(isA<RoutingSetupException>()),
    );
  });

  test(
    'uses automatic tool choice and delivers the selected file excerpt',
    () async {
      final requests = <http.Request>[];
      final client = MockClient((request) async {
        requests.add(request);

        return switch (requests.length) {
          1 => _completion(
            calls: [
              _call(jsonEncode({'name': _uae})).toJson(),
            ],
            reasoning: 'Synthetic reasoning for the tool call.',
          ),
          _ => _completion(),
        };
      });
      final router = GoSkillRouter(
        client: client,
        apiKey: 'synthetic-key',
        catalog: catalog,
      );
      final result = await router.route(_scenario);
      await router.route(_scenario);

      final first = requests.first;
      final firstBody = jsonDecode(first.body) as Map<String, Object?>;
      final firstMessages = firstBody['messages']! as List<Object?>;
      final system = firstMessages.first! as Map<String, Object?>;
      final continuation = jsonDecode(requests[1].body) as Map<String, Object?>;
      final messages = continuation['messages']! as List<Object?>;

      expect(
        first.url.toString(),
        'https://opencode.ai/inference/go/openai/v1/chat/completions',
      );
      expect(first.followRedirects, isFalse);
      expect(first.headers['authorization'], 'Bearer synthetic-key');
      expect(first.headers['user-agent'], 'OpenBudget-Skill-Eval/1.0');
      expect(first.headers['x-opencode-project'], isNull);
      final session = first.headers['x-opencode-session'];
      expect(session, matches(RegExp(r'^[0-9a-f]{32}$')));
      expect(requests[1].headers['x-opencode-session'], session);
      expect(requests[2].headers['x-opencode-session'], isNot(session));
      expect(firstBody['model'], goModel);
      expect(firstBody['tool_choice'], 'auto');
      expect(firstBody['tools'], [catalog.tool]);
      expect(firstMessages.last, {'role': 'user', 'content': _scenario});

      for (final name in skillJurisdictions.keys) {
        expect(
          system['content'],
          contains('Reviewed catalog description for $name.'),
        );
      }

      expect(
        first.body,
        isNot(contains('Synthetic introduction from the file.')),
      );
      expect(first.body, isNot(contains('synthetic-key')));
      expect(
        messages[2],
        containsPair(
          'reasoning_content',
          'Synthetic reasoning for the tool call.',
        ),
      );
      final toolMessage = messages[3]! as Map<String, Object?>;
      expect(toolMessage['tool_call_id'], 'synthetic-call');
      expect(
        jsonDecode(toolMessage['content']! as String),
        {
          'name': _uae,
          'excerpt': '# $_uae\n\nSynthetic introduction from the file.',
        },
      );
      expect(continuation.toString(), isNot(contains('Full document marker.')));
      expect(
        result.calls,
        [(tool: loadSkillTool, skill: _uae, status: SkillCallStatus.loaded)],
      );
      expect(gradeRouting(_expected, result), containsPair('passed', true));
    },
  );

  test(
    'rejects other tools, path arguments, extra keys and symlinked files',
    () {
      final loaded = <String>{};
      final requests = {
        const ChatCompletionToolCall(
          id: 'synthetic-call',
          name: 'read_file',
          argumentsJson: '{"path":"private-file-marker"}',
        ): SkillCallStatus.unknownTool,
        _call('{"name":"../../private-file-marker"}'):
            SkillCallStatus.unknownSkill,
        _call('{"name":"$_uae","path":"private-file-marker"}'):
            SkillCallStatus.invalidArguments,
        _call('{broken'): SkillCallStatus.invalidArguments,
      };
      for (final entry in requests.entries) {
        final result = catalog.load(entry.key, loaded);
        expect(result.call.status, entry.value);
        expect(result.call.skill, isNull);
        expect(result.content, isNot(contains('private-file-marker')));
      }

      final slot = _skill(repository, _uae)..deleteSync();
      Link(slot.path).createSync(_skill(repository, _gb).path);
      final result = catalog.load(_call('{"name":"$_uae"}'), loaded);

      expect(result.call.status, SkillCallStatus.unavailable);
      expect(result.content, isNot(contains('Synthetic introduction')));
      expect(loaded, isEmpty);
    },
  );

  test('bounds and deduplicates delivered excerpts', () {
    _skill(repository, _uae).writeAsStringSync(
      '---\nname: $_uae\ndescription: Sample\n---\n'
      '${'x' * (SkillCatalog.excerptLimit + 10)}',
    );
    final request = _call('{"name":"$_uae"}');
    final loaded = <String>{};

    final first = catalog.load(request, loaded);
    final duplicate = catalog.load(request, loaded);
    final payload = jsonDecode(first.content) as Map<String, Object?>;

    expect(first.call.status, SkillCallStatus.loaded);
    expect(payload['excerpt'], 'x' * SkillCatalog.excerptLimit);
    expect(duplicate.call.status, SkillCallStatus.alreadyLoaded);
    expect(duplicate.content, isNot(contains('xxx')));
  });

  test(
    'grades missing, foreign, and irrelevant skill routes independently',
    () {
      final report = gradeRouting(_expected, (
        calls: [
          (tool: loadSkillTool, skill: _gb, status: SkillCallStatus.loaded),
          (
            tool: loadSkillTool,
            skill: 'tax-planning-guardrails',
            status: SkillCallStatus.loaded,
          ),
          (
            tool: loadSkillTool,
            skill: _uae,
            status: SkillCallStatus.unavailable,
          ),
        ],
        requests: 2,
        hitLimit: false,
      ));

      expect(report['passed'], isFalse);
      expect(report['missingOneOf'], [_uae]);
      expect(report['wrongJurisdiction'], [_gb]);
      expect(report['wrongSkill'], ['tax-planning-guardrails']);
    },
  );

  test(
    'ambiguous routes take one alternative and negative routes can abstain',
    () {
      const observation = (
        calls: <SkillCall>[],
        requests: 1,
        hitLimit: false,
      );
      const abstain = (
        country: 'AE',
        id: 'ae-synthetic-negative',
        stratum: 'Synthetic wrong jurisdiction',
        requireOneOf: <String>{},
        optional: <String>{},
      );
      const ambiguous = (
        country: 'AE',
        id: 'ae-synthetic-ambiguous',
        stratum: 'Synthetic overlapping scope',
        requireOneOf: {_uae, _ledger},
        optional: <String>{},
      );

      expect(gradeRouting(abstain, observation)['passed'], isTrue);
      expect(
        gradeRouting(abstain, (
          calls: [
            (tool: loadSkillTool, skill: _gb, status: SkillCallStatus.loaded),
          ],
          requests: 2,
          hitLimit: false,
        )),
        containsPair('wrongJurisdiction', [_gb]),
      );
      expect(gradeRouting(ambiguous, observation)['passed'], isFalse);
      expect(
        gradeRouting(ambiguous, (
          calls: [
            (
              tool: loadSkillTool,
              skill: _ledger,
              status: SkillCallStatus.loaded,
            ),
          ],
          requests: 2,
          hitLimit: false,
        ))['passed'],
        isTrue,
      );
    },
  );

  test(
    'retains requests beyond the tool budget without serving them',
    () async {
      final router = GoSkillRouter(
        client: MockClient(
          (_) async => _completion(
            calls: List.generate(5, (_) => _call('{"name":"$_uae"}').toJson()),
          ),
        ),
        apiKey: 'synthetic-key',
        catalog: catalog,
      );
      final result = await router.route(_scenario);

      expect(result.requests, 1);
      expect(result.hitLimit, isTrue);
      expect(result.calls, hasLength(5));
      expect(
        result.calls.map((call) => call.status),
        everyElement(SkillCallStatus.notServed),
      );
      expect(gradeRouting(_expected, result)['missingOneOf'], [_uae]);
    },
  );

  test(
    'reports status without the provider body and stops on redirect',
    () async {
      final router = GoSkillRouter(
        client: MockClient(
          (_) async => http.Response('private-provider-body', 307),
        ),
        apiKey: 'synthetic-key',
        catalog: catalog,
      );

      await expectLater(
        router.route(_scenario),
        throwsA(
          isA<RoutingProviderException>().having(
            (error) => error.message,
            'message',
            'Go returned HTTP 307.',
          ),
        ),
      );
    },
  );

  test('does not replay a reflected credential', () async {
    var requests = 0;
    final router = GoSkillRouter(
      client: MockClient((_) async {
        requests++;
        return _completion(
          calls: [_call('{"name":"$_uae"}').toJson()],
          reasoning: 'Reflected synthetic-key.',
        );
      }),
      apiKey: 'synthetic-key',
      catalog: catalog,
    );

    await expectLater(
      router.route(_scenario),
      throwsA(isA<RoutingProviderException>()),
    );
    expect(requests, 1);
  });

  test('reports totals and fails the run when any measured route fails', () {
    final failed = summarizeRouting(passed: 9, cases: 10);
    final passed = summarizeRouting(passed: 10, cases: 10);

    expect(failed.report, {'model': goModel, 'passed': 9, 'cases': 10});
    expect(failed.exitStatus, 2);
    expect(passed.exitStatus, 0);
  });
}

/// Returns the allowlisted slot for the test's synthetic skill file.
File _skill(Directory repository, String name) =>
    File('${repository.path}/.claude/skills/$name/SKILL.md');

/// Constructs a returned provider tool call with the supplied raw argument.
ChatCompletionToolCall _call(String args) => ChatCompletionToolCall(
  id: 'synthetic-call',
  name: loadSkillTool,
  argumentsJson: args,
);

/// Encodes the real Go response shape for a test completion.
http.Response _completion({
  List<Map<String, Object?>> calls = const [],
  String? reasoning,
}) => http.Response(
  jsonEncode({
    'choices': [
      {
        'message': {
          'content': calls.isEmpty ? 'Synthetic rationale.' : null,
          'reasoning_content': ?reasoning,
          if (calls.isNotEmpty) 'tool_calls': calls,
        },
        'finish_reason': calls.isEmpty ? 'stop' : 'tool_calls',
      },
    ],
  }),
  200,
);
