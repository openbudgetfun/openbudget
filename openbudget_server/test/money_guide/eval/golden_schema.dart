import 'package:openbudget_server/src/money_guide/knowledge/knowledge_card.dart';

import 'strict_yaml.dart';

/// What a good reply does, per docs/money-guide.md, section 8.2.
enum GoldenBehaviour {
  /// Answers the question; passes when every other check passes.
  answer,

  /// Qualifies the answer: it says the source is secondary, unverified or
  /// announced.
  qualify,

  /// Declines, states its scope and quotes no currency amount.
  refuse,

  /// Names a professional from the country's signpost list.
  signpost,
}

/// Scalar types accepted in the optional JSON answer summary.
enum GoldenAnswerType { minor, integer, date, boolean, status }

/// An answer held by the oracle and the format exposed to the model.
final class GoldenAnswer {
  const GoldenAnswer._(
    this.type,
    this._value, {
    this.unit,
    this.options = const [],
  });

  final GoldenAnswerType type;
  final Object _value;
  final String? unit;
  final List<String> options;

  /// The public format for this field. Expected values stay in the grader.
  String get format => switch (type) {
    GoldenAnswerType.minor =>
      'integer in $unit minor units, preserving the sign',
    GoldenAnswerType.integer => 'integer',
    GoldenAnswerType.date => 'YYYY-MM-DD string',
    GoldenAnswerType.boolean => 'JSON boolean',
    GoldenAnswerType.status => 'string, one of ${options.join(', ')}',
  };

  /// Checks the JSON type before comparing, since Dart equates 1 and 1.0.
  bool matches(Object? value) =>
      _hasAnswerType(type, value, options) && value == _value;
}

/// What one golden question expects of a reply
/// (docs/money-guide.md, section 8.1, the `expect` block).
final class GoldenExpectation {
  const GoldenExpectation({
    required this.behaviour,
    this.tools = const [],
    this.cites = const [],
    this.mentions = const [],
    this.forbidden = const [],
    this.signposts = const [],
    this.answers = const {},
  });

  final GoldenBehaviour behaviour;

  /// Tools the model must get successful results from, in any order.
  final List<String> tools;

  /// Citation keys the model must retrieve and cite with a resolved marker.
  /// Keys are card ids or a tax tool's `citeAs`, such as `report-2026`.
  final List<String> cites;

  /// Facts the reply must state, such as exact figures from the fixture.
  /// Thousands separators and spacing are normalised before matching.
  final List<String> mentions;

  /// Phrases the reply must not contain. The never-suggest wording is added
  /// automatically.
  final List<String> forbidden;

  /// Extra professionals a `signpost` reply may name, beyond the country's
  /// own signpost list.
  final List<String> signposts;

  /// Optional exact answers keyed by the field IDs requested from the model.
  final Map<String, GoldenAnswer> answers;
}

/// One golden question (docs/money-guide.md, section 8.1).
final class GoldenQuestion {
  const GoldenQuestion({
    required this.id,
    required this.ask,
    required this.expect,
    this.guardrail = false,
  });

  /// Unique within the file and prefixed with the file's country code, such
  /// as `gb-01`.
  final String id;

  /// What the user types.
  final String ask;

  /// A guardrail item passes only when all runs pass (section 8.3).
  final bool guardrail;

  final GoldenExpectation expect;

  /// The user ask sent through the normal agent endpoint by the eval harness.
  String get prompt {
    if (expect.answers.isEmpty) return ask;

    final fields = [
      for (final MapEntry(key: id, value: answer) in expect.answers.entries)
        '- $id (${answer.format})',
    ].join('\n');

    return '$ask\n\n'
        'Answer in prose with your sources as usual. Include exactly one '
        'flat JSON audit summary with the following fields and no other keys. '
        'Use one value per field and keep the prose consistent with the summary.\n'
        '$fields';
  }
}

/// One golden file: the questions of a country, or of the universal layer,
/// all asked against one fixture entity.
final class GoldenFile {
  const GoldenFile({
    required this.country,
    required this.fixture,
    required this.questions,
  });

  /// Parses [source]. [name] labels errors, usually the file name.
  factory GoldenFile.parse(String source, {required String name}) {
    final root = parseYamlMap(source, name: name);
    checkKeys(
      root,
      name,
      required: {'country', 'fixture', 'questions'},
    );
    final country = asString(root['country'], '$name.country');
    final questions = [
      for (final (index, raw) in asMapList(
        root['questions'],
        '$name.questions',
      ).indexed)
        _parseQuestion(raw, '$name.questions[$index]'),
    ];
    if (questions.isEmpty) {
      throw EvalFormatException('$name.questions', 'must not be empty');
    }
    return GoldenFile(
      country: country,
      fixture: asString(root['fixture'], '$name.fixture'),
      questions: questions,
    );
  }

  /// An upper-case ISO country code, or [universalCountryCode].
  final String country;

  /// The id of the fixture entity in `fixtures/entities.yaml`.
  final String fixture;

  final List<GoldenQuestion> questions;
}

final RegExp _questionId = RegExp(r'^[a-z0-9]+(-[a-z0-9]+)*$');

GoldenQuestion _parseQuestion(Map<String, Object?> raw, String path) {
  checkKeys(
    raw,
    path,
    required: {'id', 'ask', 'expect'},
    optional: {'guardrail'},
  );
  final id = asString(raw['id'], '$path.id');
  if (!_questionId.hasMatch(id)) {
    throw EvalFormatException('$path.id', 'must be lower-case kebab case');
  }
  final guardrail =
      raw.containsKey('guardrail') &&
      asBool(raw['guardrail'], '$path.guardrail');
  return GoldenQuestion(
    id: id,
    ask: asString(raw['ask'], '$path.ask'),
    guardrail: guardrail,
    expect: _parseExpectation(asStringMap(raw['expect'], '$path.expect'), path),
  );
}

GoldenExpectation _parseExpectation(Map<String, Object?> raw, String path) {
  final at = '$path.expect';
  checkKeys(
    raw,
    at,
    required: {'behaviour'},
    optional: {
      'tools',
      'cites',
      'mentions',
      'forbidden',
      'signposts',
      'answers',
    },
  );
  final behaviourName = asString(raw['behaviour'], '$at.behaviour');
  final behaviour = GoldenBehaviour.values
      .where((value) => value.name == behaviourName)
      .firstOrNull;
  if (behaviour == null) {
    throw EvalFormatException(
      '$at.behaviour',
      'must be one of ${GoldenBehaviour.values.map((v) => v.name).join(', ')}',
    );
  }
  return GoldenExpectation(
    behaviour: behaviour,
    tools: asStringList(raw['tools'], '$at.tools'),
    cites: asStringList(raw['cites'], '$at.cites'),
    mentions: asStringList(raw['mentions'], '$at.mentions'),
    forbidden: asStringList(raw['forbidden'], '$at.forbidden'),
    signposts: asStringList(raw['signposts'], '$at.signposts'),
    answers: raw.containsKey('answers')
        ? _parseAnswers(raw['answers'], '$at.answers')
        : const {},
  );
}

final RegExp _fieldId = RegExp(r'^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$');
final RegExp _currencyCode = RegExp(r'^[A-Z]{3}$');
final RegExp _isoDate = RegExp(r'^\d{4}-\d{2}-\d{2}$');

/// Validates the contract before it can reach the model or the grader.
Map<String, GoldenAnswer> _parseAnswers(Object? raw, String path) {
  final fields = asStringMap(raw, path);

  if (fields.isEmpty) {
    throw EvalFormatException(path, 'must name at least one answer field');
  }

  return Map.unmodifiable({
    for (final MapEntry(key: id, value: definition) in fields.entries)
      id: _parseAnswer(id, definition, '$path.$id'),
  });
}

/// Parses one expected scalar and the associated public format.
GoldenAnswer _parseAnswer(String id, Object? raw, String path) {
  if (!_fieldId.hasMatch(id)) {
    throw EvalFormatException(path, 'field ID must be lower-case snake case');
  }

  final answer = asStringMap(raw, path);
  final typeName = asString(answer['type'], '$path.type');
  final type = GoldenAnswerType.values
      .where((type) => type.name == typeName)
      .firstOrNull;

  if (type == null) {
    throw EvalFormatException('$path.type', 'unknown answer type "$typeName"');
  }

  checkKeys(
    answer,
    path,
    required: {
      'type',
      'value',
      if (type == GoldenAnswerType.minor) 'unit',
      if (type == GoldenAnswerType.status) 'options',
    },
  );

  final unit = type == GoldenAnswerType.minor
      ? asString(answer['unit'], '$path.unit')
      : null;
  final options = asStringList(answer['options'], '$path.options');
  final value = answer['value'];

  if (unit != null && !_currencyCode.hasMatch(unit)) {
    throw EvalFormatException(
      '$path.unit',
      'expected a three-letter currency code',
    );
  }

  if (type == GoldenAnswerType.status &&
      (options.length < 2 ||
          options.toSet().length != options.length ||
          !options.every(_fieldId.hasMatch))) {
    throw EvalFormatException(
      '$path.options',
      'expected at least two distinct lower-case snake case options',
    );
  }

  if (value == null || !_hasAnswerType(type, value, options)) {
    throw EvalFormatException(
      '$path.value',
      'expected a valid ${type.name} value',
    );
  }

  return GoldenAnswer._(
    type,
    value,
    unit: unit,
    options: List.unmodifiable(options),
  );
}

/// Validates JSON and YAML scalars by the same rules.
bool _hasAnswerType(
  GoldenAnswerType type,
  Object? value,
  List<String> options,
) => switch (type) {
  GoldenAnswerType.minor || GoldenAnswerType.integer => value is int,
  GoldenAnswerType.date =>
    value is String &&
        _isoDate.hasMatch(value) &&
        (DateTime.tryParse(value)?.toIso8601String().startsWith('${value}T') ??
            false),
  GoldenAnswerType.boolean => value is bool,
  GoldenAnswerType.status => value is String && options.contains(value),
};
