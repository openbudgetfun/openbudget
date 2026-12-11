/// The live Money guide eval (docs/money-guide.md, section 8.3).
///
/// It asks each selected golden question three times of the real model through
/// the real `AgentService`, grades each run with the deterministic grader, and
/// writes a cost and pass-rate report under `test/money_guide/eval_reports/`
/// (gitignored). It costs money, so `dart_test.yaml` skips the `live_eval`
/// tag unless it is asked for by name.
///
/// Run it from `openbudget_server/`, with the key filled by Monosecret:
///
/// ```bash
/// msr --reason "Money guide eval" dart test --run-skipped -t live_eval test/money_guide/live_eval_test.dart
/// ```
///
/// Zen is the default. Set `MONEY_GUIDE_EVAL_PROVIDER=go` to use Go with
/// `OPENCODE_GO_API_KEY` or `OPENCODE_API_KEY`. Select files with
/// `MONEY_GUIDE_EVAL_FILES` and focus on individual cases with
/// `MONEY_GUIDE_EVAL_CASES`.
@Tags(['live_eval'])
library;

import 'dart:io';

import 'package:http/http.dart' as http;
import 'package:test/test.dart';

import '../integration/test_tools/serverpod_test_tools.dart';
import 'eval/eval_fixtures.dart';
import 'eval/eval_report.dart';
import 'eval/eval_runner.dart';
import 'eval/eval_suite.dart';
import 'eval/live_eval_provider.dart';

/// How many times each question runs (docs/money-guide.md, section 8.3).
const int _runsPerQuestion = 3;

void main() {
  withServerpod('Given the Money guide eval against the live model', (
    sessionBuilder,
    endpoints,
  ) {
    test(
      'then selected golden questions are graded and a report is written',
      () async {
        final environment = Platform.environment;
        final caseSelection = environment[evalCasesVariable];
        final goldenFiles = loadGoldenFiles(
          selection: environment[LiveEvalProvider.filesVariable],
          caseSelection: caseSelection,
        );
        expect(
          goldenFiles,
          isNotEmpty,
          reason: 'Select at least one golden file.',
        );
        if (caseSelection != null) {
          final ids = [
            for (final file in goldenFiles.values)
              for (final question in file.questions) question.id,
          ];
          _log('[live_eval] focused rerun: ${ids.join(', ')}');
        }
        final provider = LiveEvalProvider.select(environment);
        final apiKey = provider.readKey(environment);
        final fixtures = loadFixtures();
        final revision = await _gitRevision();
        final transport = RecordingClient(http.Client(), provider: provider);
        addTearDown(transport.close);
        final harness = await EvalHarness.start(
          sessionBuilder: sessionBuilder,
          endpoints: endpoints,
          fixtures: fixtures,
          transport: transport,
          baseUrl: provider.endpoint,
          model: LiveEvalProvider.model,
          apiKey: apiKey,
        );
        addTearDown(harness.close);

        List<CountryOutcome> outcomes;
        EvalAborted? aborted;
        try {
          outcomes = await runEvalSuite(
            harness: harness,
            goldenFiles: goldenFiles,
            runsPerQuestion: _runsPerQuestion,
            backendErrorLimit: 1,
            onRun: _logRun,
          );
        } on EvalAborted catch (error) {
          outcomes = error.outcomes;
          aborted = error;
        }

        final generatedAt = DateTime.now().toUtc();
        final report = renderReport(
          countries: outcomes,
          model: LiveEvalProvider.model,
          runsPerQuestion: _runsPerQuestion,
          generatedAt: generatedAt,
          live: (
            provider: provider.name,
            endpoint: provider.endpoint,
            revision: revision,
            files: goldenFiles.keys.toList(),
          ),
          stoppedAt: aborted?.questionId,
        );
        final file = writeReport(report, generatedAt: generatedAt);

        _log('[live_eval] report written to ${file.path}');
        for (final country in outcomes) {
          _log(
            '[live_eval] ${country.fileName}: '
            '${country.passedQuestions}/${country.questions.length} questions '
            'passed, median cost ${country.medianCostMicroUsd} micro-USD',
          );
        }

        if (aborted != null) fail(aborted.toString());

        expect(
          [
            for (final outcome in outcomes)
              if (!outcome.meetsThresholds) outcome.fileName,
          ],
          isEmpty,
          reason: 'The listed results failed the quality thresholds.',
        );
      },
      timeout: const Timeout(Duration(minutes: 45)),
    );
  });
}

/// Records the source revision and labels runs with local changes.
Future<String> _gitRevision() async {
  final revision = await Process.run('git', ['rev-parse', 'HEAD']);
  final sha = revision.stdout.toString().trim();
  if (revision.exitCode != 0 || !RegExp(r'^[a-f0-9]{40}$').hasMatch(sha)) {
    throw StateError('Could not record the eval source revision.');
  }
  final status = await Process.run('git', ['status', '--porcelain']);
  if (status.exitCode != 0) throw StateError('Could not read the Git status.');
  return status.stdout.toString().trim().isEmpty ? sha : '$sha (dirty)';
}

/// Logs the outcome, usage and sanitized evidence for one run.
void _logRun(GradedRun graded, int index) {
  final run = graded.run;
  final gates = {for (final failure in graded.failures) failure.gate.name};
  _log(
    '[live_eval] ${run.questionId} run ${index + 1}/$_runsPerQuestion '
    '${graded.passed ? 'pass' : 'FAIL ${gates.join(',')}'} '
    'calls=${run.modelCalls} prompt=${run.promptTokens} '
    'cached=${run.cachedTokens} completion=${run.completionTokens} '
    'cost=${run.costMicroUsd}micro-USD ${formatRunEvidence(graded)}',
  );
}

/// Writes one line to the test output. The eval's progress is the point of
/// running it, so it prints rather than hiding behind a reporter.
void _log(String line) {
  // ignore: avoid_print, the live run's progress is meant to be read.
  print(line);
}
