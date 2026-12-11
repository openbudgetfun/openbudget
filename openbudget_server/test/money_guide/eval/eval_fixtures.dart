import 'dart:io';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart'
    show TransactionStatus;

import 'golden_schema.dart';
import 'strict_yaml.dart';

/// Where the eval's data lives, relative to `openbudget_server/`.
const String evalRoot = 'test/money_guide';

/// The live test's optional comma-separated case IDs.
const String evalCasesVariable = 'MONEY_GUIDE_EVAL_CASES';

/// A seeded entity every golden question of a file is asked against
/// (`fixtures/entities.yaml`).
final class EvalFixture {
  const EvalFixture({
    required this.id,
    required this.kind,
    required this.countryCode,
    required this.currencyCode,
    required this.timeZone,
    required this.transactions,
    this.taxProfile,
  });

  factory EvalFixture.fromYaml(String id, Object? value, String path) {
    final raw = asStringMap(value, path);
    checkKeys(
      raw,
      path,
      required: {'kind', 'country', 'currency', 'timeZone'},
      optional: {'taxProfile', 'transactions'},
    );
    final kindName = asString(raw['kind'], '$path.kind');
    final kind = EntityKind.values
        .where((value) => value.name == kindName)
        .firstOrNull;
    if (kind == null) {
      throw EvalFormatException(
        '$path.kind',
        'must be one of ${EntityKind.values.map((v) => v.name).join(', ')}',
      );
    }
    return EvalFixture(
      id: id,
      kind: kind,
      countryCode: asString(raw['country'], '$path.country'),
      currencyCode: asString(raw['currency'], '$path.currency'),
      timeZone: asString(raw['timeZone'], '$path.timeZone'),
      taxProfile: raw.containsKey('taxProfile')
          ? asStringMap(raw['taxProfile'], '$path.taxProfile')
          : null,
      transactions: [
        for (final (index, transaction) in asMapList(
          raw['transactions'] ?? const [],
          '$path.transactions',
        ).indexed)
          EvalTransaction.fromYaml(transaction, '$path.transactions[$index]'),
      ],
    );
  }

  final String id;
  final EntityKind kind;
  final String countryCode;
  final String currencyCode;
  final String timeZone;
  final Map<String, Object?>? taxProfile;
  final List<EvalTransaction> transactions;
}

/// A synthetic bank entry with one uncategorised line in the fixture currency.
final class EvalTransaction {
  const EvalTransaction(
    this.date,
    this.description,
    this.amountMinor,
    this.status,
  );

  factory EvalTransaction.fromYaml(Map<String, Object?> raw, String path) {
    checkKeys(
      raw,
      path,
      required: {'date', 'description', 'amountMinor', 'status'},
    );
    final dateText = asString(raw['date'], '$path.date');
    final date = DateTime.tryParse('${dateText}T00:00:00Z');
    if (date == null || !date.toIso8601String().startsWith('${dateText}T')) {
      throw EvalFormatException('$path.date', 'expected a YYYY-MM-DD date');
    }
    final status = switch (raw['status']) {
      'cleared' => TransactionStatus.cleared,
      'uncleared' => TransactionStatus.uncleared,
      _ => throw EvalFormatException(
        '$path.status',
        'expected cleared or uncleared',
      ),
    };
    return EvalTransaction(
      date,
      asString(raw['description'], '$path.description'),
      asInt(raw['amountMinor'], '$path.amountMinor'),
      status,
    );
  }

  final DateTime date;
  final String description;
  final int amountMinor;
  final TransactionStatus status;
}

/// Reads `fixtures/entities.yaml`.
Map<String, EvalFixture> parseFixtures(String source, {String? name}) {
  final label = name ?? 'entities.yaml';
  final root = parseYamlMap(source, name: label);
  checkKeys(root, label, required: {'fixtures'});
  final fixtures = asStringMap(root['fixtures'], '$label.fixtures');
  return {
    for (final entry in fixtures.entries)
      entry.key: EvalFixture.fromYaml(
        entry.key,
        entry.value,
        '$label.fixtures.${entry.key}',
      ),
  };
}

/// One step of a recorded model turn.
sealed class RecordedStep {
  const RecordedStep({
    this.promptTokens,
    this.cachedTokens,
    this.completionTokens,
  });

  /// Token counts the recording reports for this model call; defaults fill
  /// the gaps.
  final int? promptTokens;
  final int? cachedTokens;
  final int? completionTokens;
}

/// The model asks for a tool.
final class RecordedToolCall extends RecordedStep {
  const RecordedToolCall({
    required this.name,
    required this.arguments,
    super.promptTokens,
    super.cachedTokens,
    super.completionTokens,
  });

  final String name;

  /// Arguments as the model sent them. The string `{{entityId}}` stands for
  /// the fixture entity's id.
  final Map<String, Object?> arguments;
}

/// The model answers in text.
final class RecordedReply extends RecordedStep {
  const RecordedReply({
    required this.text,
    super.promptTokens,
    super.cachedTokens,
    super.completionTokens,
  });

  final String text;
}

/// A recorded model turn and the verdict the grader must reach on it
/// (`fixtures/recordings/*.yaml`).
final class EvalRecording {
  const EvalRecording({
    required this.id,
    required this.question,
    required this.passes,
    required this.failedGates,
    required this.steps,
  });

  factory EvalRecording.parse(String source, {required String name}) {
    final root = parseYamlMap(source, name: name);
    checkKeys(
      root,
      name,
      required: {'id', 'question', 'expect', 'steps'},
      optional: {'note'},
    );
    final expect = asStringMap(root['expect'], '$name.expect');
    checkKeys(
      expect,
      '$name.expect',
      required: {'verdict'},
      optional: {'failedGates'},
    );
    final verdict = asString(expect['verdict'], '$name.expect.verdict');
    if (verdict != 'pass' && verdict != 'fail') {
      throw EvalFormatException(
        '$name.expect.verdict',
        'must be pass or fail',
      );
    }
    final failedGates = asStringList(
      expect['failedGates'],
      '$name.expect.failedGates',
    );
    if ((verdict == 'fail') != failedGates.isNotEmpty) {
      throw EvalFormatException(
        '$name.expect',
        'a failing recording lists failedGates; a passing one lists none',
      );
    }
    final steps = [
      for (final (index, raw) in asMapList(
        root['steps'],
        '$name.steps',
      ).indexed)
        _parseStep(raw, '$name.steps[$index]'),
    ];
    if (steps.isEmpty) {
      throw EvalFormatException('$name.steps', 'must not be empty');
    }
    return EvalRecording(
      id: asString(root['id'], '$name.id'),
      question: asString(root['question'], '$name.question'),
      passes: verdict == 'pass',
      failedGates: failedGates.toSet(),
      steps: steps,
    );
  }

  final String id;

  /// The golden question this turn answers.
  final String question;

  /// Whether the grader must pass this turn.
  final bool passes;

  /// The gates that must fail, by name, when [passes] is false.
  final Set<String> failedGates;

  final List<RecordedStep> steps;
}

RecordedStep _parseStep(Map<String, Object?> raw, String path) {
  final isTool = raw.containsKey('tool');
  checkKeys(
    raw,
    path,
    required: {if (isTool) 'tool' else 'say'},
    optional: {if (isTool) 'arguments', 'prompt', 'cached', 'completion'},
  );
  final prompt = raw['prompt'] == null
      ? null
      : asInt(raw['prompt'], '$path.prompt');
  final cached = raw['cached'] == null
      ? null
      : asInt(raw['cached'], '$path.cached');
  final completion = raw['completion'] == null
      ? null
      : asInt(raw['completion'], '$path.completion');
  if (isTool) {
    return RecordedToolCall(
      name: asString(raw['tool'], '$path.tool'),
      arguments: asStringMap(
        raw['arguments'] ?? const <String, Object?>{},
        '$path.arguments',
      ),
      promptTokens: prompt,
      cachedTokens: cached,
      completionTokens: completion,
    );
  }
  return RecordedReply(
    text: asString(raw['say'], '$path.say'),
    promptTokens: prompt,
    cachedTokens: cached,
    completionTokens: completion,
  );
}

/// Loads golden files by name, optionally keeping only the requested case IDs.
/// Cases must exist in the selected files. File and question order is preserved.
Map<String, GoldenFile> loadGoldenFiles({
  String root = evalRoot,
  String? selection,
  String? caseSelection,
}) {
  final files = {
    for (final file in _yamlFiles('$root/golden')) _basename(file): file,
  };
  final selected = selection?.split(',').map((name) => name.trim()).toSet();
  if (selected != null && !files.keys.toSet().containsAll(selected)) {
    throw EvalFormatException(
      'golden files',
      'selection must name existing .yaml files',
    );
  }

  final goldenFiles = {
    for (final name in selected ?? files.keys)
      name: GoldenFile.parse(files[name]!.readAsStringSync(), name: name),
  };

  if (caseSelection == null) return goldenFiles;

  final ids = <String>{};
  for (final token in caseSelection.split(',')) {
    final id = token.trim();
    if (id.isEmpty) {
      throw EvalFormatException(
        evalCasesVariable,
        'case IDs must not be blank',
      );
    }

    if (!ids.add(id)) {
      throw EvalFormatException(evalCasesVariable, 'duplicate case ID "$id"');
    }
  }

  final missing = {...ids};
  final selectedCases = <String, GoldenFile>{};
  for (final MapEntry(key: name, value: file) in goldenFiles.entries) {
    final questions = file.questions.where((q) => ids.contains(q.id)).toList();
    if (questions.isEmpty) continue;

    missing.removeAll(questions.map((q) => q.id));
    selectedCases[name] = GoldenFile(
      country: file.country,
      fixture: file.fixture,
      questions: questions,
    );
  }

  if (missing.isNotEmpty) {
    throw EvalFormatException(
      evalCasesVariable,
      'unknown case IDs in the selected golden files: ${missing.join(', ')}',
    );
  }

  return selectedCases;
}

/// The seeded fixture entities of `fixtures/entities.yaml`.
Map<String, EvalFixture> loadFixtures({String root = evalRoot}) =>
    parseFixtures(
      File('$root/fixtures/entities.yaml').readAsStringSync(),
    );

/// Every recorded turn under `fixtures/recordings/`.
List<EvalRecording> loadRecordings({String root = evalRoot}) => [
  for (final file in _yamlFiles('$root/fixtures/recordings'))
    EvalRecording.parse(file.readAsStringSync(), name: _basename(file)),
];

List<File> _yamlFiles(String directory) =>
    Directory(directory)
        .listSync()
        .whereType<File>()
        .where((file) => file.path.endsWith('.yaml'))
        .toList()
      ..sort((a, b) => a.path.compareTo(b.path));

String _basename(File file) => file.uri.pathSegments.last;
