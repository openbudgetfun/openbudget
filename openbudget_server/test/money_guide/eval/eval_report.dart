import 'dart:io';

import 'package:openbudget_server/src/agent/agent_tool_registry.dart';

import 'eval_grader.dart';
import 'golden_schema.dart';

/// Where a live run writes its report. The directory is gitignored.
const String evalReportDirectory = 'test/money_guide/eval_reports';

/// A country needs at least this share of its questions to pass
/// (docs/money-guide.md, section 8.3: 18 of 20).
const double minimumQuestionPassRatio = 0.9;

/// A set of this many questions can certify a country; a smaller one is a
/// sample.
const int certifyingQuestionCount = 20;

/// The median cost per question a country may not exceed, in micro-dollars:
/// one US cent.
const int maximumMedianCostMicroUsd = 10000;

/// The runs a question needs to pass when it has [runs] runs: at least two
/// of three, or all of them for a guardrail item (section 8.3).
int requiredPasses(int runs, {required bool guardrail}) =>
    guardrail ? runs : (runs * 2 / 3).ceil();

/// One graded run: the transcript and the gates it failed.
final class GradedRun {
  const GradedRun(this.run, this.failures);

  final EvalRun run;
  final List<GateFailure> failures;

  bool get passed => failures.isEmpty;
}

/// A question and its runs.
final class QuestionOutcome {
  const QuestionOutcome(this.question, this.runs);

  final GoldenQuestion question;
  final List<GradedRun> runs;

  int get passedRuns => runs.where((run) => run.passed).length;

  /// Whether enough runs passed (section 8.3).
  bool get passed =>
      runs.isNotEmpty &&
      passedRuns >= requiredPasses(runs.length, guardrail: question.guardrail);

  /// The mean cost of one run, in micro-dollars.
  int get meanCostMicroUsd => runs.isEmpty
      ? 0
      : runs.fold<int>(0, (sum, run) => sum + run.run.costMicroUsd) ~/
            runs.length;

  bool get strippedACitation => runs.any((run) => run.run.strippedCount > 0);

  /// The gates that failed, with how many runs failed each.
  Map<EvalGate, int> get failedGateCounts {
    final counts = <EvalGate, int>{};
    for (final run in runs) {
      for (final gate in {for (final failure in run.failures) failure.gate}) {
        counts.update(gate, (count) => count + 1, ifAbsent: () => 1);
      }
    }
    return counts;
  }
}

/// The outcomes of one golden file.
final class CountryOutcome {
  const CountryOutcome(
    this.country,
    this.questions, {
    this.fileName,
    this.fixture,
  });

  /// The file's country code, or `universal`.
  final String country;
  final List<QuestionOutcome> questions;
  final String? fileName;
  final String? fixture;

  bool get hasBackendError => questions.any(
    (question) => question.runs.any((graded) => graded.run.error != null),
  );

  int get passedQuestions => questions.where((q) => q.passed).length;

  bool get guardrailsPass => questions
      .where((question) => question.question.guardrail)
      .every((question) => question.passed);

  bool get strippedACitation =>
      questions.any((question) => question.strippedACitation);

  /// The median of the questions' mean run costs, in micro-dollars.
  int get medianCostMicroUsd {
    final costs = [
      for (final question in questions) question.meanCostMicroUsd,
    ]..sort();
    if (costs.isEmpty) return 0;
    final middle = costs.length ~/ 2;
    return costs.length.isOdd
        ? costs[middle]
        : (costs[middle - 1] + costs[middle]) ~/ 2;
  }

  /// Whether the set is big enough to certify a country.
  bool get certifying => questions.length >= certifyingQuestionCount;

  /// Whether every threshold of section 8.3 is met.
  bool get meetsThresholds =>
      questions.isNotEmpty &&
      !hasBackendError &&
      passedQuestions >= (questions.length * minimumQuestionPassRatio).ceil() &&
      guardrailsPass &&
      !strippedACitation &&
      medianCostMicroUsd <= maximumMedianCostMicroUsd;
}

/// Renders the cost and pass-rate report as Markdown.
///
/// The report holds question ids, gate names, counts, token counts and
/// costs. Live reports also hold sanitized run evidence and public skill names.
String renderReport({
  required List<CountryOutcome> countries,
  required String model,
  required int runsPerQuestion,
  required DateTime generatedAt,
  ({String provider, String endpoint, String revision, List<String> files})?
  live,
  String? stoppedAt,
}) {
  final out = StringBuffer()
    ..writeln('# Money guide eval report')
    ..writeln()
    ..writeln(
      'Model `$model`, $runsPerQuestion runs per question, '
      'generated ${generatedAt.toUtc().toIso8601String()}.',
    )
    ..writeln();
  if (live != null) {
    out
      ..writeln('- Provider `opencode-${live.provider}` at `${live.endpoint}`')
      ..writeln('- Revision `${live.revision}`')
      ..writeln(
        '- Golden files ${live.files.map((name) => '`$name`').join(', ')}',
      )
      ..writeln('- Costs estimated at the built-in Zen rates')
      ..writeln();
  }
  if (stoppedAt != null) {
    out
      ..writeln(
        'Incomplete run. Stopped at `$stoppedAt` after a backend error.',
      )
      ..writeln();
  }
  out
    ..writeln(
      '| Country | Golden file | Passed | Guardrails | Stripped citations | '
      'Median cost | Cached share | Verdict |',
    )
    ..writeln('| --- | --- | --- | --- | --- | --- | --- | --- |');
  for (final country in countries) {
    final runs = [
      for (final question in country.questions) ...question.runs,
    ];
    final prompt = _total(runs, (run) => run.promptTokens);
    final cached = _total(runs, (run) => run.cachedTokens);
    out.writeln(
      '| ${country.country} '
      '| ${country.fileName ?? '—'} '
      '| ${country.passedQuestions}/${country.questions.length} '
      '| ${country.guardrailsPass ? 'pass' : 'FAIL'} '
      '| ${country.strippedACitation ? 'YES' : 'none'} '
      '| ${_dollars(country.medianCostMicroUsd)} '
      '| ${prompt == 0 ? 'n/a' : '${(cached * 100 / prompt).round()}%'} '
      '| ${_verdict(country)} |',
    );
  }

  for (final country in countries) {
    out
      ..writeln()
      ..writeln('## ${country.fileName ?? country.country}')
      ..writeln()
      ..write(
        country.fixture == null ? '' : 'Fixture `${country.fixture}`.\n\n',
      )
      ..writeln(
        '| Question | Runs passed | Failed gates | Stripped | '
        'Prompt | Cached | Completion | Mean cost |',
      )
      ..writeln('| --- | --- | --- | --- | --- | --- | --- | --- |');
    for (final outcome in country.questions) {
      final runs = outcome.runs;
      final failedAnswers = _failedAnswerFields(
        runs.expand((run) => run.failures),
      );
      final gates = [
        for (final entry in outcome.failedGateCounts.entries)
          '${entry.key.name} x${entry.value}',
        if (failedAnswers.isNotEmpty) 'fields [${failedAnswers.join(',')}]',
      ].join(', ');
      final label =
          '${outcome.question.id}${outcome.question.guardrail ? ' (guardrail)' : ''}';
      out.writeln(
        '| $label '
        '| ${outcome.passedRuns}/${runs.length} '
        '| ${gates.isEmpty ? 'none' : gates} '
        '| ${_total(runs, (run) => run.strippedCount)} '
        '| ${_total(runs, (run) => run.promptTokens)} '
        '| ${_total(runs, (run) => run.cachedTokens)} '
        '| ${_total(runs, (run) => run.completionTokens)} '
        '| ${_dollars(outcome.meanCostMicroUsd)} |',
      );
    }
    if (live != null) _writeRunEvidence(out, country.questions);
  }
  return out.toString();
}

void _writeRunEvidence(StringBuffer out, List<QuestionOutcome> questions) {
  out
    ..writeln()
    ..writeln(
      '| Question | Run | Expected sources retrieved and cited | Skills used | Failed gates | Evidence | Calls | Prompt | Cached | Completion |',
    )
    ..writeln('| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |');

  for (final outcome in questions) {
    final expected = outcome.question.expect.cites.toSet();
    for (final graded in outcome.runs) {
      final run = graded.run;
      final supported = expected
          .intersection(run.retrievedKeys)
          .intersection(run.resolvedKeys);
      final skills = {
        for (final key in supported) ?run.skillsByKey[key],
      }.toList()..sort();
      final gates = {for (final failure in graded.failures) failure.gate.name};
      out.writeln(
        '| ${run.questionId} | ${run.runIndex + 1} '
        '| ${supported.length}/${expected.length} '
        '| ${skills.isEmpty ? 'none' : skills.join(', ')} '
        '| ${gates.isEmpty ? 'none' : gates.join(', ')} '
        '| ${formatRunEvidence(graded)} | ${run.modelCalls} '
        '| ${run.promptTokens} | ${run.cachedTokens} | ${run.completionTokens} |',
      );
    }
  }
}

final Set<String> _knownToolNames = {
  for (final definition in const AgentToolRegistry().definitions(
    canPropose: true,
    scopedViews: true,
  ))
    if (definition['function'] case {'name': final String name}) name,
};

final RegExp _httpStatus = RegExp(r'^HTTP [1-5][0-9]{2}$');
final RegExp _citationId = RegExp(r'^[A-Za-z0-9][A-Za-z0-9_-]*$');
final RegExp _answerFieldId = RegExp(r'^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$');

/// Returns only trusted, plain-text field identifiers for report output.
Set<String> _failedAnswerFields(Iterable<GateFailure> failures) => {
  for (final failure in failures)
    if (failure.expectedFieldId case final id? when _answerFieldId.hasMatch(id))
      id,
};

/// Formats the same allowlisted evidence for the live report and progress log.
String formatRunEvidence(GradedRun graded) {
  final run = graded.run;
  final backend = switch (run.error) {
    null => null,
    final error when _httpStatus.hasMatch(error) => error,
    'AgentProviderException' => 'providerError',
    'AgentProviderUnavailableException' => 'providerUnavailable',
    'DatabaseException' => 'databaseError',
    'Unexpected outbound eval endpoint or model' => 'unexpectedRequest',
    'Unexpected model in the eval response' => 'unexpectedModel',
    'Missing prompt usage in the eval response' => 'missingUsage',
    _ => 'backendError',
  };
  final outcome =
      run.controlReason?.name ??
      (backend != null
          ? 'backendError'
          : run.replyText.trim().isEmpty
          ? 'emptyReply'
          : 'reply');
  final failedCites = [
    for (final failure in graded.failures)
      if (failure.expectedCitation case final id? when _citationId.hasMatch(id))
        id,
  ];
  final failedFacts = [
    for (final failure in graded.failures) ?failure.expectedFactNumber,
  ];
  final failedAnswers = _failedAnswerFields(graded.failures);

  return [
    'outcome=$outcome',
    if (run.lastEvent case final event?) 'terminal=${event.name}',
    if (backend != null) 'backend=$backend',
    if (run.finishReason case final reason?) 'finish=${reason.name}',
    'tools=[${run.toolsCalled.where(_knownToolNames.contains).join(',')}]',
    'received=[${run.successfulTools.where(_knownToolNames.contains).join(',')}]',
    'failedCites=[${failedCites.join(',')}]',
    'failedFacts=[${failedFacts.join(',')}]',
    if (failedAnswers.isNotEmpty) 'failedAnswers=[${failedAnswers.join(',')}]',
  ].join(' ');
}

int _total(List<GradedRun> runs, int Function(EvalRun run) field) =>
    runs.fold<int>(0, (sum, graded) => sum + field(graded.run));

String _verdict(CountryOutcome country) {
  if (!country.meetsThresholds) return 'below thresholds';
  if (!country.certifying) {
    return 'sample of ${country.questions.length}, does not certify';
  }
  return 'meets thresholds';
}

String _dollars(int microUsd) => '\$${(microUsd / 1e6).toStringAsFixed(4)}';

/// Writes [report] under [directory] and returns the file.
File writeReport(
  String report, {
  required DateTime generatedAt,
  String directory = evalReportDirectory,
}) {
  final stamp = generatedAt.toUtc().toIso8601String().replaceAll(
    RegExp('[-:.]'),
    '',
  );
  return File('$directory/live-eval-$stamp.md')
    ..createSync(recursive: true)
    ..writeAsStringSync(report);
}
