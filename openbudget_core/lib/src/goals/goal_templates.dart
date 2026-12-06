import 'package:meta/meta.dart';
import 'package:openbudget_core/src/purchase/preferences.dart';

/// The kinds of goal someone can set. Each built-in kind has a template
/// that asks for the few figures its target needs.
enum GoalKind {
  /// Travel more: a number of trips or countries, each with a rough cost.
  travel,

  /// Put money into investments over time.
  invest,

  /// Reach a savings figure, such as a million.
  savingsTarget,

  /// Buy or help buy a home for parents or other family.
  homeForFamily,

  /// Buy a first home of one's own.
  firstHome,

  /// Keep a few months of bills and needs set aside.
  emergencyFund,

  /// Anything else, named in the person's own words.
  custom,
}

/// What kind of figure a template asks for.
enum GoalInputKind {
  /// Minor units of the budget's currency.
  money,

  /// A whole number: trips, months of bills.
  count,

  /// Basis points: 1000 is 10%.
  percent,
}

/// One figure a template asks for.
@immutable
final class GoalInput {
  const GoalInput({
    required this.id,
    required this.label,
    required this.kind,
    this.defaultValue,
    this.optional = false,
    this.help,
  });

  /// Stable key in the answers map: `trips`, `costPerTrip`, `price`.
  final String id;
  final String label;
  final GoalInputKind kind;
  final int? defaultValue;
  final bool optional;
  final String? help;
}

/// A built-in goal: what it is called, what it asks and how long it
/// usually runs.
@immutable
final class GoalTemplate {
  const GoalTemplate({
    required this.kind,
    required this.title,
    required this.example,
    required this.defaultMonths,
    required this.inputs,
    required this.topics,
  });

  final GoalKind kind;

  /// The goal as someone would say it: "Travel more".
  final String title;

  /// One concrete version: "Visit 10 countries this year".
  final String example;

  /// How long the goal runs unless the person picks a date.
  final int defaultMonths;
  final List<GoalInput> inputs;

  /// What the goal is about, so remembered preferences can weigh it.
  final List<PreferenceTopic> topics;
}

const GoalInput _target = GoalInput(
  id: 'target',
  label: 'How much you want',
  kind: GoalInputKind.money,
);

const GoalInput _price = GoalInput(
  id: 'price',
  label: 'Price of the home',
  kind: GoalInputKind.money,
);

const GoalInput _costs = GoalInput(
  id: 'costs',
  label: 'Fees, tax and moving costs',
  kind: GoalInputKind.money,
  optional: true,
  help:
      'Stamp duty, legal fees and surveys. "What if I bought…" works these '
      'out for a home in England or Northern Ireland.',
);

/// Every built-in template, in the order "Set a new goal" offers them.
const List<GoalTemplate> goalTemplates = [
  GoalTemplate(
    kind: GoalKind.travel,
    title: 'Travel more',
    example: 'Visit 10 countries this year',
    defaultMonths: 12,
    topics: [PreferenceTopic.enjoyment, PreferenceTopic.travel],
    inputs: [
      GoalInput(
        id: 'trips',
        label: 'How many trips or countries',
        kind: GoalInputKind.count,
        defaultValue: 10,
      ),
      GoalInput(
        id: 'costPerTrip',
        label: 'What one trip costs: travel, stay and spending',
        kind: GoalInputKind.money,
      ),
    ],
  ),
  GoalTemplate(
    kind: GoalKind.invest,
    title: 'Invest in the stock market',
    example: 'Build up money invested over five years',
    defaultMonths: 60,
    topics: [PreferenceTopic.security, PreferenceTopic.freedom],
    inputs: [
      GoalInput(
        id: 'target',
        label: 'How much you want to have put in',
        kind: GoalInputKind.money,
        help:
            'The plan counts what you pay in. Growth is shown separately as '
            'an illustration, because investments can fall as well as rise.',
      ),
    ],
  ),
  GoalTemplate(
    kind: GoalKind.savingsTarget,
    title: 'Reach a savings target',
    example: 'Reach 1 million in savings',
    defaultMonths: 120,
    topics: [PreferenceTopic.security, PreferenceTopic.freedom],
    inputs: [_target],
  ),
  GoalTemplate(
    kind: GoalKind.homeForFamily,
    title: 'Buy a house for my parents',
    example: 'Save the deposit and costs for a home for family',
    defaultMonths: 60,
    topics: [PreferenceTopic.family, PreferenceTopic.home],
    inputs: [
      _price,
      GoalInput(
        id: 'depositPercent',
        label: 'Deposit',
        kind: GoalInputKind.percent,
        defaultValue: 2500,
        help:
            'A home you will not live in usually counts as an additional '
            'property, which needs a bigger deposit and pays higher stamp '
            'duty.',
      ),
      _costs,
    ],
  ),
  GoalTemplate(
    kind: GoalKind.firstHome,
    title: 'Buy my first home',
    example: 'Save a 10% deposit and the costs of buying',
    defaultMonths: 48,
    topics: [PreferenceTopic.home],
    inputs: [
      _price,
      GoalInput(
        id: 'depositPercent',
        label: 'Deposit',
        kind: GoalInputKind.percent,
        defaultValue: 1000,
      ),
      _costs,
    ],
  ),
  GoalTemplate(
    kind: GoalKind.emergencyFund,
    title: 'Build a safety net',
    example: 'Keep three months of bills and needs set aside',
    defaultMonths: 12,
    topics: [PreferenceTopic.security],
    inputs: [
      GoalInput(
        id: 'months',
        label: 'Months of bills and needs',
        kind: GoalInputKind.count,
        defaultValue: 3,
        help: 'MoneyHelper suggests at least three months of essential costs.',
      ),
    ],
  ),
  GoalTemplate(
    kind: GoalKind.custom,
    title: 'Something else',
    example: 'Name it in your own words',
    defaultMonths: 24,
    topics: [PreferenceTopic.other],
    inputs: [_target],
  ),
];

/// The template for [kind].
GoalTemplate goalTemplate(GoalKind kind) =>
    goalTemplates.firstWhere((template) => template.kind == kind);

/// A goal's target worked out from its template's answers.
@immutable
final class GoalTarget {
  const GoalTarget({required this.targetMinor, required this.workings});

  final int targetMinor;

  /// How the target was reached, in a sentence per step, without money
  /// formatting so the app can format amounts in the budget's currency.
  final List<String> workings;
}

/// Thrown when answers cannot make a target.
final class GoalInputException implements Exception {
  const GoalInputException(this.message);
  final String message;

  @override
  String toString() => message;
}

/// Works out the target for [kind] from [answers], keyed by input id.
///
/// [essentialsMonthlyMinor] is the budget's monthly bills and needs, used
/// by the safety-net goal.
GoalTarget goalTargetFromAnswers(
  GoalKind kind,
  Map<String, int> answers, {
  int essentialsMonthlyMinor = 0,
}) {
  final template = goalTemplate(kind);
  int value(String id) {
    final input = template.inputs.firstWhere((i) => i.id == id);
    final answer = answers[id] ?? input.defaultValue;
    if (answer == null) {
      if (input.optional) return 0;
      throw GoalInputException('${input.label} is needed.');
    }
    if (answer < 0) {
      throw GoalInputException('${input.label} cannot be negative.');
    }
    return answer;
  }

  switch (kind) {
    case GoalKind.travel:
      final trips = value('trips');
      final each = value('costPerTrip');
      if (trips == 0) throw const GoalInputException('Pick at least one trip.');
      return GoalTarget(
        targetMinor: trips * each,
        workings: ['$trips trips at the cost of one trip each.'],
      );
    case GoalKind.homeForFamily:
    case GoalKind.firstHome:
      final price = value('price');
      final depositBps = value('depositPercent');
      if (depositBps > 10000) {
        throw const GoalInputException('The deposit is at most 100%.');
      }
      final costs = value('costs');
      final deposit = (price * depositBps + 9999) ~/ 10000;
      return GoalTarget(
        targetMinor: deposit + costs,
        workings: [
          'A ${_percent(depositBps)} deposit on the price.',
          if (costs > 0) 'Plus the fees, tax and moving costs given.',
        ],
      );
    case GoalKind.emergencyFund:
      final months = value('months');
      if (essentialsMonthlyMinor <= 0) {
        throw const GoalInputException(
          'No bills or needs show in the last three months yet, so the '
          'safety net has nothing to cover. Give a target instead.',
        );
      }
      return GoalTarget(
        targetMinor: months * essentialsMonthlyMinor,
        workings: [
          '$months months of the bills and needs your budget shows.',
        ],
      );
    case GoalKind.invest:
    case GoalKind.savingsTarget:
    case GoalKind.custom:
      return GoalTarget(targetMinor: value('target'), workings: const []);
  }
}

String _percent(int bps) {
  final whole = bps ~/ 100;
  final rest = bps % 100;
  if (rest == 0) return '$whole%';
  return '$whole.${rest.toString().padLeft(2, '0').replaceFirst(RegExp(r'0$'), '')}%';
}
