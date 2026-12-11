import 'eval_grader.dart';
import 'eval_report.dart';
import 'eval_runner.dart';
import 'golden_schema.dart';

/// The provider failures in a row after which a suite stops, so a bad key
/// or an outage does not spend a whole timeout.
const int maxConsecutiveProviderErrors = 3;

final _accountingScenarioDate = DateTime.utc(2026, 12, 11, 12);

/// Thrown when a suite stops because the provider keeps failing.
final class EvalAborted implements Exception {
  const EvalAborted(this.questionId, this.error, this.outcomes);

  /// The question being asked when the suite stopped.
  final String questionId;
  final String error;

  /// Completed and partial file outcomes available when the suite stopped.
  final List<CountryOutcome> outcomes;

  @override
  String toString() =>
      'The eval stopped on a backend error at $questionId ($error).';
}

/// Asks every question of [goldenFiles] [runsPerQuestion] times through
/// [harness], grades each run, and returns the outcomes per file.
///
/// The offline test and the live test share this loop, so the loop the live
/// run depends on is exercised in CI. [beforeRun] lets a caller prepare the
/// transport for a run; [onRun] reports each graded run.
Future<List<CountryOutcome>> runEvalSuite({
  required EvalHarness harness,
  required Map<String, GoldenFile> goldenFiles,
  required int runsPerQuestion,
  int backendErrorLimit = maxConsecutiveProviderErrors,
  Future<void> Function(GoldenQuestion question, int runIndex)? beforeRun,
  void Function(GradedRun graded, int runIndex)? onRun,
}) async {
  final outcomes = <CountryOutcome>[];
  var consecutiveProviderErrors = 0;
  for (final MapEntry(key: fileName, value: file) in goldenFiles.entries) {
    final fixture = harness.fixtures[file.fixture];
    if (fixture == null ||
        (file.country != 'universal' && file.country != fixture.countryCode)) {
      throw StateError('Invalid fixture for $fileName.');
    }
    final scenarioDate = fileName.endsWith('-accounting.yaml')
        ? _accountingScenarioDate
        : null;
    final grader = EvalGrader(countryCode: fixture.countryCode);
    final questions = <QuestionOutcome>[];
    outcomes.add(
      CountryOutcome(
        file.country,
        questions,
        fileName: fileName,
        fixture: file.fixture,
      ),
    );
    for (final question in file.questions) {
      final runs = <GradedRun>[];
      questions.add(QuestionOutcome(question, runs));
      for (var index = 0; index < runsPerQuestion; index++) {
        await beforeRun?.call(question, index);
        final run = await harness.runQuestion(
          file,
          question,
          runIndex: index,
          scenarioDate: scenarioDate,
        );
        final graded = GradedRun(run, grader.grade(question, run));
        runs.add(graded);
        onRun?.call(graded, index);

        consecutiveProviderErrors = run.error == null
            ? 0
            : consecutiveProviderErrors + 1;
        if (run.error case final error?
            when consecutiveProviderErrors >= backendErrorLimit) {
          throw EvalAborted(question.id, error, outcomes);
        }
      }
    }
  }
  return outcomes;
}
