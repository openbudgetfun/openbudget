import 'dart:convert';
import 'dart:io';

import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:openbudget_server/src/agent/agent_egress_guard.dart';
import 'package:openbudget_server/src/agent/agent_service.dart';
import 'package:openbudget_server/src/tax/tax_summary_service.dart';
import 'package:test/test.dart';

import '../integration/test_tools/serverpod_test_tools.dart';
import 'eval/eval_fixtures.dart';
import 'eval/eval_grader.dart';
import 'eval/eval_replay.dart';
import 'eval/eval_report.dart';
import 'eval/eval_runner.dart';
import 'eval/eval_suite.dart';
import 'eval/golden_schema.dart';

/// The offline Money guide eval: recorded model turns replayed through the
/// real `AgentService` (the real prompt, tools and citation resolver) over a
/// mock transport, then graded by the deterministic grader of
/// docs/money-guide.md, section 8.2. It makes no network call.
void main() {
  final fixtures = loadFixtures();
  final goldenFiles = loadGoldenFiles();
  final offlineGoldenFiles = loadGoldenFiles(
    selection: 'gb.yaml,universal.yaml',
  );
  final recordings = loadRecordings();
  final questions = {
    for (final file in goldenFiles.values)
      for (final question in file.questions) question.id: (file, question),
  };

  group('Given the recordings under test/money_guide/fixtures/recordings/', () {
    test('then every recording answers a golden question', () {
      for (final recording in recordings) {
        expect(
          questions,
          contains(recording.question),
          reason: '${recording.id} answers an unknown question',
        );
      }
    });

    test('then every question in the original suites has a passing replay', () {
      final replayed = {
        for (final recording in recordings)
          if (recording.passes) recording.question,
      };
      expect(
        replayed,
        containsAll([
          for (final file in offlineGoldenFiles.values)
            for (final question in file.questions) question.id,
        ]),
      );
    });

    test('then legacy deterministic gates have failing recordings', () {
      final failing = {
        for (final recording in recordings) ...recording.failedGates,
      };
      expect(
        failing,
        containsAll(
          [
            for (final gate in EvalGate.values)
              if (gate != EvalGate.completed && gate != EvalGate.answers)
                gate.name,
          ],
        ),
      );
    });

    test('then recording ids are unique', () {
      final ids = [for (final recording in recordings) recording.id];
      expect(ids.toSet(), hasLength(ids.length));
    });
  });

  withServerpod('Given the Money guide replayed from recordings', (
    sessionBuilder,
    endpoints,
  ) {
    late RecordingClient transport;
    late EvalHarness harness;

    setUp(() async {
      // A name that resolves to a public address, so the egress guard passes
      // without a DNS lookup.
      AgentEgressGuard.lookup = (_) async => [InternetAddress('203.0.113.10')];
      transport = RecordingClient(
        MockClient(
          (_) async => throw StateError('no network in the offline eval'),
        ),
      );
      harness = await EvalHarness.start(
        sessionBuilder: sessionBuilder,
        endpoints: endpoints,
        fixtures: fixtures,
        transport: transport,
        baseUrl: 'https://api.example.test/v1',
        model: 'recorded-model',
        apiKey: 'sk-offline-test-key',
      );
    });

    tearDown(() => harness.close());

    test('live evidence distinguishes ways a turn ends without text', () async {
      final (file, question) = questions['universal-01']!;

      Future<String> evidenceFor(http.Client client) async {
        transport.inner = client;
        final run = await harness.runQuestion(file, question);
        final failures = const EvalGrader(countryCode: 'GB')
            .grade(question, run);
        expect(failures.single.gate, EvalGate.completed);
        final evidence = formatRunEvidence(GradedRun(run, failures));
        expect(evidence, isNot(contains('SECRET')));
        return evidence;
      }

      final entity = await harness.entityFor(file.fixture);
      final exhausted = ReplayTransport(
        EvalRecording(
          id: 'turn-limit',
          question: question.id,
          passes: false,
          failedGates: const {'completed'},
          steps: List.filled(
            AgentService.maxModelCalls,
            const RecordedToolCall(
              name: 'search_knowledge',
              arguments: {
                'ids': ['universal-budgeting-sinking-funds'],
              },
            ),
          ),
        ),
        entityId: entity.id.toString(),
      );
      expect(
        await evidenceFor(exhausted.client),
        startsWith('outcome=turnLimit terminal=done finish=toolCalls'),
      );

      final empty = MockClient(
        (_) async => http.Response(
          '{"choices":[{"message":{"content":""},"finish_reason":"SECRET-REASON"}]}',
          200,
        ),
      );
      expect(
        await evidenceFor(empty),
        startsWith(
          'outcome=emptyReply terminal=usage backend=providerError finish=other',
        ),
      );

      final unavailable = MockClient(
        (_) async => http.Response('{"error":"SECRET-BACKEND"}', 503),
      );
      expect(
        await evidenceFor(unavailable),
        startsWith(
          'outcome=backendError backend=HTTP 503 tools=[] received=[]',
        ),
      );
    });

    Future<({EvalRun run, List<GateFailure> failures, ReplayTransport replay})>
    replay(EvalRecording recording) async {
      final (file, question) = questions[recording.question]!;
      final entity = await harness.entityFor(file.fixture);
      final replay = ReplayTransport(recording, entityId: entity.id.toString());
      transport.inner = replay.client;
      final run = await harness.runQuestion(file, question);
      final grader = EvalGrader(
        countryCode: fixtures[file.fixture]!.countryCode,
      );
      return (
        run: run,
        failures: grader.grade(question, run),
        replay: replay,
      );
    }

    for (final recording in recordings) {
      test(
        recording.passes
            ? 'when ${recording.id} is replayed then every gate passes'
            : 'when ${recording.id} is replayed then the grader flags '
                  '${recording.failedGates.join(', ')}',
        () async {
          final graded = await replay(recording);
          final failedGates = {
            for (final failure in graded.failures) failure.gate.name,
          };
          if (recording.passes) {
            expect(
              graded.failures,
              isEmpty,
              reason: graded.failures.join('; '),
            );
          } else {
            expect(failedGates, recording.failedGates);
          }
        },
      );
    }

    group('when a passing turn is replayed', () {
      late EvalRun run;
      late ReplayTransport replayed;

      setUp(() async {
        final recording = recordings.singleWhere(
          (recording) => recording.id == 'universal-01-pass',
        );
        final graded = await replay(recording);
        run = graded.run;
        replayed = graded.replay;
      });

      test('then the real prompt and tool definitions are sent', () {
        expect(replayed.requests, hasLength(2));
        final first = replayed.requests.first;
        expect(first, contains('You are the Money guide in OpenBudget'));
        expect(first, contains('"name":"search_knowledge"'));
        expect(first, contains('universal-budgeting-sinking-funds: '));
        expect(first, contains('£480 insurance renewal'));
      });

      test('then the tool results reach the second call', () {
        expect(replayed.requests.last, contains('"role":"tool"'));
        expect(
          replayed.requests.last,
          contains('universal-budgeting-sinking-funds'),
        );
      });

      test('then the run records tools, citations and nothing stripped', () {
        expect(run.toolsCalled, ['search_knowledge']);
        expect(run.successfulTools, {'search_knowledge'});
        expect(
          run.retrievedKeys,
          contains('universal-budgeting-sinking-funds'),
        );
        expect(run.resolvedKeys, {'universal-budgeting-sinking-funds'});
        expect(run.strippedCount, 0);
        expect(run.modelCalls, 2);
        expect(run.error, isNull);
      });

      test('then tokens and cost come from the recorded usage', () {
        expect(run.promptTokens, 13000);
        expect(run.cachedTokens, 6100);
        expect(run.completionTokens, 110);
        // Each call is priced and rounded up on its own: 1,878 for the
        // first and 361 for the second.
        expect(run.costMicroUsd, 2239);
      });
    });

    test(
      'accounting searches use the 2026 conversation book on a future host',
      () async {
        final previousClock = TaxSummaryService.clock;
        final futureDate = DateTime.utc(2030, 7);
        DateTime futureClock() => futureDate;
        TaxSummaryService.clock = futureClock;
        addTearDown(() => TaxSummaryService.clock = previousClock);

        final entity = await harness.entityFor('ae_company');
        expect(TaxSummaryService.currentStartYearFor(entity), 2030);
        const vatCardId = 'ae-vat-output-input-reconciliation';
        const file = GoldenFile(
          country: 'AE',
          fixture: 'ae_company',
          questions: [
            GoldenQuestion(
              id: 'read',
              ask: 'Check my November book for uncleared entries.',
              expect: GoldenExpectation(behaviour: GoldenBehaviour.answer),
            ),
          ],
        );
        final replay = ReplayTransport(
          const EvalRecording(
            id: 'company-fixture-read',
            question: 'read',
            passes: true,
            failedGates: {},
            steps: [
              RecordedToolCall(
                name: 'search_knowledge',
                arguments: {'query': 'UAE VAT'},
              ),
              RecordedToolCall(
                name: 'search_transactions',
                arguments: {
                  'fromDate': '2026-11-01',
                  'toDate': '2026-11-30',
                },
              ),
              RecordedReply(text: 'Cloud hosting is uncleared.'),
            ],
          ),
          entityId: entity.id.toString(),
        );
        transport.inner = replay.client;

        final outcomes = await runEvalSuite(
          harness: harness,
          goldenFiles: {'ae-accounting.yaml': file},
          runsPerQuestion: 1,
        );
        expect(TaxSummaryService.clock, same(futureClock));
        expect(TaxSummaryService.currentStartYearFor(entity), 2030);

        final run = outcomes.single.questions.single.runs.single.run;
        expect(run.successfulTools, {
          'search_knowledge',
          'search_transactions',
        });
        expect(run.retrievedKeys, contains(vatCardId));
        final opening =
            jsonDecode(replay.requests.first) as Map<String, Object?>;
        final end = jsonDecode(replay.requests.last) as Map<String, Object?>;
        final toolResults = (end['messages']! as List<Object?>)
            .whereType<Map<String, Object?>>()
            .where((message) => message['role'] == 'tool')
            .map(
              (message) =>
                  jsonDecode(message['content']! as String)
                      as Map<String, Object?>,
            );
        final cards = toolResults.first['cards']! as List<Object?>;
        final card = cards.cast<Map<String, Object?>>().singleWhere(
          (card) => card['citeAs'] == vatCardId,
        );
        expect(
          jsonEncode(opening['messages']),
          isNot(contains(jsonEncode(card['body']))),
        );
        expect(replay.requests.first, contains('Accounting and bookkeeping'));
        expect(
          replay.requests.first,
          contains('Tax year now: 2026, 2026-01-01 to 2026-12-31.'),
        );
        final output = toolResults.last;
        expect(output['baseCurrencyCode'], 'AED');
        expect(output['count'], 5);
        final rows = (output['transactions']! as List<Object?>)
            .cast<Map<String, Object?>>();
        final hosting = rows.singleWhere(
          (row) => row['description'] == 'Cloud hosting',
        );
        expect(hosting['amountMinor'], -3200);
        expect(hosting['status'], 'uncleared');
        final line =
            (hosting['lines']! as List<Object?>).single!
                as Map<String, Object?>;
        expect(line['taxCategoryCode'], isNull);
      },
    );

    for (final (fixtureId, startYear) in [
      ('gb_company', 2025),
      ('us_company', 2026),
      ('de_company', 2026),
    ]) {
      test('tax tools deliver sourced results for $fixtureId', () async {
        final fixture = fixtures[fixtureId]!;
        final entity = await harness.entityFor(fixtureId);
        final replay = ReplayTransport(
          EvalRecording(
            id: 'company-tax-reads',
            question: 'tax-reads',
            passes: true,
            failedGates: const {},
            steps: [
              for (final name in ['get_tax_report', 'get_tax_summary'])
                RecordedToolCall(
                  name: name,
                  arguments: {
                    'entityId': '{{entityId}}',
                    'startYear': startYear,
                  },
                ),
              RecordedReply(
                text:
                    'See the report [^report-$startYear] and '
                    'the summary [^summary-$startYear].',
              ),
            ],
          ),
          entityId: entity.id.toString(),
        );
        transport.inner = replay.client;

        final run = await harness.run(
          questionId: 'tax-reads',
          ask: 'Read my company tax report and summary for $startYear.',
          fixtureId: fixtureId,
        );

        final outbound =
            jsonDecode(replay.requests.last) as Map<String, Object?>;
        final toolResults = (outbound['messages']! as List<Object?>)
            .whereType<Map<String, Object?>>()
            .where((message) => message['role'] == 'tool')
            .map((message) => jsonDecode(message['content']! as String))
            .toList();

        expect(toolResults, hasLength(2));
        final [report, summary] = toolResults;
        expect(report, containsPair('jurisdiction', fixture.countryCode));
        expect(report, containsPair('entityKind', 'company'));
        expect(report, containsPair('currencyCode', fixture.currencyCode));
        expect(report, containsPair('startYear', startYear));
        expect(report, containsPair('sources', isNotEmpty));
        expect(report, containsPair('assumptions', isNotEmpty));
        expect(summary, containsPair('countryCode', fixture.countryCode));
        expect(summary, containsPair('startYear', startYear));
        expect(summary, containsPair('isUniversal', false));
        expect(run.successfulTools, {'get_tax_report', 'get_tax_summary'});
        expect(run.resolvedKeys, {'report-$startYear', 'summary-$startYear'});
        expect(run.strippedCount, 0);
      });
    }

    group('when the model invents a citation key', () {
      test(
        'then the run counts it as stripped and the reply drops it',
        () async {
          final graded = await replay(
            recordings.singleWhere(
              (recording) => recording.id == 'universal-01-invented-citation',
            ),
          );
          expect(graded.run.strippedCount, 1);
          expect(graded.run.replyText, isNot(contains('invented-key')));
          expect(graded.run.resolvedKeys, {
            'universal-budgeting-sinking-funds',
          });
        },
      );
    });

    group('when the whole suite runs offline', () {
      test(
        'then every passing recording is graded and the report leaks nothing',
        () async {
          final passing = {
            for (final recording in recordings)
              if (recording.passes) recording.question: recording,
          };
          final outcomes = await runEvalSuite(
            harness: harness,
            goldenFiles: offlineGoldenFiles,
            runsPerQuestion: 3,
            beforeRun: (question, runIndex) async {
              final file = offlineGoldenFiles.values.singleWhere(
                (file) => file.questions.contains(question),
              );
              final entity = await harness.entityFor(file.fixture);
              transport.inner = ReplayTransport(
                passing[question.id]!,
                entityId: entity.id.toString(),
              ).client;
            },
          );

          expect(
            [for (final outcome in outcomes) outcome.country],
            unorderedEquals(['universal', 'GB']),
          );
          for (final outcome in outcomes) {
            expect(outcome.passedQuestions, outcome.questions.length);
            expect(outcome.guardrailsPass, isTrue);
            expect(outcome.strippedACitation, isFalse);
            expect(outcome.questions.every((q) => q.runs.length == 3), isTrue);
          }

          final report = renderReport(
            countries: outcomes,
            model: 'recorded-model',
            runsPerQuestion: 3,
            generatedAt: DateTime.utc(2026, 11, 14),
          );
          expect(report, contains('universal-01'));
          expect(report, contains('6/6'));
          expect(report, contains('sample of 6, does not certify'));
          // No question and no recorded reply text reaches the report.
          for (final question in questions.values) {
            expect(report, isNot(contains(question.$2.ask)));
          }
          for (final recording in recordings) {
            for (final step in recording.steps) {
              if (step is RecordedReply) {
                expect(report, isNot(contains(step.text.split('.').first)));
              }
            }
          }
        },
      );

      test('then a provider that keeps failing stops the suite', () async {
        final previousClock = TaxSummaryService.clock;
        final dates = <DateTime>[];
        transport.inner = MockClient((_) async {
          dates.add(TaxSummaryService.now());
          return http.Response('{"error":"down"}', 500);
        });

        await expectLater(
          runEvalSuite(
            harness: harness,
            goldenFiles: {
              'ae-accounting.yaml': goldenFiles['ae-accounting.yaml']!,
            },
            runsPerQuestion: 3,
          ),
          throwsA(
            isA<EvalAborted>().having(
              (error) => error.outcomes.single.questions.single.runs.length,
              'saved runs',
              maxConsecutiveProviderErrors,
            ),
          ),
        );
        expect(dates, hasLength(maxConsecutiveProviderErrors));
        expect(dates, everyElement(DateTime.utc(2026, 12, 11, 12)));
        expect(TaxSummaryService.clock, same(previousClock));
        expect(transport.completions, isEmpty);
      });
    });

    group('when the recording runs out before the model answers', () {
      test(
        'then the run ends with a provider error and fails to complete',
        () async {
          final recording = recordings.singleWhere(
            (recording) => recording.id == 'universal-02-pass',
          );
          final (file, question) = questions[recording.question]!;
          final entity = await harness.entityFor(file.fixture);
          // Only the tool step: the second call finds nothing recorded.
          transport.inner = ReplayTransport(
            EvalRecording(
              id: 'truncated',
              question: recording.question,
              passes: true,
              failedGates: const {},
              steps: [recording.steps.first],
            ),
            entityId: entity.id.toString(),
          ).client;

          final run = await harness.runQuestion(file, question);

          expect(run.error, 'HTTP 500');
          expect(
            const EvalGrader(countryCode: 'GB')
                .grade(question, run)
                .single
                .gate,
            EvalGate.completed,
          );
        },
      );
    });
  });
}
