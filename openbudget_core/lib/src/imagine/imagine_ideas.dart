import 'package:meta/meta.dart';
import 'package:openbudget_core/src/countries/country_info.dart'
    show SourceGrade;
import 'package:openbudget_core/src/goals/pay_benchmarks.dart';
import 'package:openbudget_core/src/imagine/imagined_future.dart';
import 'package:openbudget_core/src/imagine/take_home.dart';

/// What an idea's input asks for.
enum ImagineInputKind {
  /// Money in the budget's currency, minor units.
  money,

  /// Basis points.
  percent,

  /// A whole number: square metres, residents, days.
  count,

  /// A number of months.
  months,

  /// One of [ImagineInput.choices], sent as its index.
  choice,
}

/// One choice of an input, with the reference figure it stands for.
@immutable
final class ImagineChoice {
  const ImagineChoice({
    required this.id,
    required this.label,
    this.amountMinor = 0,
    this.currencyCode,
    this.sourceId,
  });

  final String id;
  final String label;

  /// The figure the choice stands for, in [currencyCode].
  final int amountMinor;

  /// Null when the choice carries no money.
  final String? currencyCode;
  final String? sourceId;
}

/// One figure an idea asks for.
@immutable
final class ImagineInput {
  const ImagineInput({
    required this.id,
    required this.label,
    required this.kind,
    this.defaultValue = 0,
    this.choices = const [],
    this.hint,
  });

  final String id;
  final String label;
  final ImagineInputKind kind;

  /// For money, in whole units of the budget's currency times 100.
  final int defaultValue;
  final List<ImagineChoice> choices;
  final String? hint;
}

/// A source an idea's figures come from.
@immutable
final class ImagineSource {
  const ImagineSource({
    required this.id,
    required this.title,
    required this.url,
    this.grade = SourceGrade.secondary,
  });

  final String id;
  final String title;
  final String url;
  final SourceGrade grade;
}

/// When the reference figures below were read.
final DateTime imagineSourcesCheckedOn = DateTime.utc(2026, 12, 7);

/// Every page the ideas cite, by id.
const Map<String, ImagineSource> imagineSources = {
  'football-pl-2026': ImagineSource(
    id: 'football-pl-2026',
    title:
        'Football Whispers: How much do Premier League players earn in '
        '2026-27? (average around £60,000 a week, 19 August 2026)',
    url: 'https://footballwhispers.com/blog/how-much-do-premier-league-players-earn-in-2026-27/',
  ),
  'football-efl-2026': ImagineSource(
    id: 'football-efl-2026',
    title:
        'Sports Illustrated: How much National League players are paid, '
        'with League One and League Two averages (26 November 2026)',
    url: 'https://www.si.com/soccer/how-much-national-league-players-paid',
  ),
  'mls-2025': ImagineSource(
    id: 'mls-2025',
    title:
        r'Sports Illustrated: MLS salary guide (2025 average $354,390 per '
        r'Capology; senior minimum $104,000 per MLS roster rules)',
    url: 'https://www.si.com/soccer/how-much-do-mls-players-earn-mls-salary-guide',
  ),
  'homebuilding-2026': ImagineSource(
    id: 'homebuilding-2026',
    title:
        'Homebuilding & Renovating: How much does it cost to build a house '
        'in 2026? (build cost per m² by route, excluding VAT, 16 February '
        '2026)',
    url: 'https://www.homebuilding.co.uk/advice/how-much-does-it-cost-to-build-a-house',
  ),
  'telosa': ImagineSource(
    id: 'telosa',
    title:
        r'Planetizen: A $400 billion city in the U.S. desert (Telosa, '
        'planned for 5 million people)',
    url: 'https://www.planetizen.com/news/2023/01/120889-400-billion-city-us-desert',
  ),
};

/// One way to imagine a different future, with the figures it asks for.
@immutable
final class ImagineIdea {
  const ImagineIdea({
    required this.id,
    required this.title,
    required this.question,
    required this.inputs,
    this.sourceIds = const [],
    this.caution,
  });

  final String id;
  final String title;

  /// "What if …?", as the card reads.
  final String question;
  final List<ImagineInput> inputs;
  final List<String> sourceIds;

  /// What the reference figures do not say.
  final String? caution;
}

const ImagineInput _work = ImagineInput(
  id: 'work',
  label: 'Paid as',
  kind: ImagineInputKind.choice,
  choices: [
    ImagineChoice(id: 'employed', label: 'An employee'),
    ImagineChoice(id: 'selfEmployed', label: 'Self-employed'),
  ],
);

const ImagineInput _within = ImagineInput(
  id: 'months',
  label: 'Within',
  kind: ImagineInputKind.months,
  defaultValue: 120,
);

/// Self-build cost a square metre by route: the middle of each range the
/// Homebuilding & Renovating guide gives, excluding VAT.
const List<ImagineChoice> _buildRoutes = [
  ImagineChoice(
    id: 'diy',
    label: 'Doing much of it yourself',
    amountMinor: 130000,
    currencyCode: 'GBP',
    sourceId: 'homebuilding-2026',
  ),
  ImagineChoice(
    id: 'selfManaged',
    label: 'Managing the trades yourself',
    amountMinor: 190000,
    currencyCode: 'GBP',
    sourceId: 'homebuilding-2026',
  ),
  ImagineChoice(
    id: 'contractor',
    label: 'A main contractor',
    amountMinor: 240000,
    currencyCode: 'GBP',
    sourceId: 'homebuilding-2026',
  ),
  ImagineChoice(
    id: 'designBuild',
    label: 'A design-and-build company',
    amountMinor: 290000,
    currencyCode: 'GBP',
    sourceId: 'homebuilding-2026',
  ),
];

/// Reported pay a year, from weekly figures where the source gives a week.
const List<ImagineChoice> _footballLevels = [
  ImagineChoice(
    id: 'premierLeague',
    label: 'Premier League (average)',
    amountMinor: 60000 * 52 * 100,
    currencyCode: 'GBP',
    sourceId: 'football-pl-2026',
  ),
  ImagineChoice(
    id: 'leagueOne',
    label: 'League One (average)',
    amountMinor: 4100 * 52 * 100,
    currencyCode: 'GBP',
    sourceId: 'football-efl-2026',
  ),
  ImagineChoice(
    id: 'leagueTwo',
    label: 'League Two (average)',
    amountMinor: 2000 * 52 * 100,
    currencyCode: 'GBP',
    sourceId: 'football-efl-2026',
  ),
  ImagineChoice(
    id: 'nationalLeague',
    label: 'National League (established player)',
    amountMinor: 1250 * 52 * 100,
    currencyCode: 'GBP',
    sourceId: 'football-efl-2026',
  ),
  ImagineChoice(
    id: 'mlsAverage',
    label: 'MLS (average)',
    amountMinor: 35439000,
    currencyCode: 'USD',
    sourceId: 'mls-2025',
  ),
  ImagineChoice(
    id: 'mlsMinimum',
    label: 'MLS (senior minimum)',
    amountMinor: 10400000,
    currencyCode: 'USD',
    sourceId: 'mls-2025',
  ),
];

/// Telosa's planned \$400 billion for 5 million people: \$80,000 a
/// resident.
const ImagineChoice _cityCostPerResident = ImagineChoice(
  id: 'telosa',
  label: r"Telosa's plan: $80,000 a resident",
  amountMinor: 8000000,
  currencyCode: 'USD',
  sourceId: 'telosa',
);

/// Every idea, in the order they are offered.
final List<ImagineIdea> imagineIdeas = [
  const ImagineIdea(
    id: 'million',
    title: 'Earn a million',
    question: 'What if I earned a million a year?',
    inputs: [
      ImagineInput(
        id: 'salary',
        label: 'Pay a year, before tax',
        kind: ImagineInputKind.money,
        defaultValue: 100000000,
      ),
      _work,
    ],
  ),
  const ImagineIdea(
    id: 'raise',
    title: 'Get the raise',
    question: 'What if I got the raise?',
    inputs: [
      ImagineInput(
        id: 'raise',
        label: 'Raise',
        kind: ImagineInputKind.percent,
        defaultValue: 1000,
      ),
      ImagineInput(
        id: 'start',
        label: 'Starting in',
        kind: ImagineInputKind.months,
        defaultValue: 3,
      ),
    ],
  ),
  const ImagineIdea(
    id: 'dreamJob',
    title: 'Do another job',
    question: 'What if I did a different job?',
    inputs: [
      ImagineInput(
        id: 'job',
        label: 'The job',
        kind: ImagineInputKind.choice,
        hint: 'Median full-time pay for the kind of work.',
      ),
    ],
    caution:
        "A median is the middle of everyone's pay: half earn more, half less.",
  ),
  const ImagineIdea(
    id: 'footballer',
    title: 'Play professional football',
    question: 'What if I was a professional footballer?',
    inputs: [
      ImagineInput(
        id: 'level',
        label: 'Where you play',
        kind: ImagineInputKind.choice,
        choices: _footballLevels,
      ),
    ],
    sourceIds: ['football-pl-2026', 'football-efl-2026', 'mls-2025'],
    caution:
        'Football pay is reported by the press, not published by the clubs, '
        'and averages are pulled up by a few stars.',
  ),
  const ImagineIdea(
    id: 'fourDayWeek',
    title: 'Work fewer days',
    question: 'What if I worked a four-day week?',
    inputs: [
      ImagineInput(
        id: 'days',
        label: 'Days a week',
        kind: ImagineInputKind.count,
        defaultValue: 4,
      ),
    ],
  ),
  const ImagineIdea(
    id: 'yearOff',
    title: 'Take time off',
    question: 'What if I took a year off?',
    inputs: [
      ImagineInput(
        id: 'months',
        label: 'Months off',
        kind: ImagineInputKind.months,
        defaultValue: 12,
      ),
      ImagineInput(
        id: 'start',
        label: 'Starting in',
        kind: ImagineInputKind.months,
        defaultValue: 6,
      ),
    ],
  ),
  const ImagineIdea(
    id: 'buildHouse',
    title: 'Build my own house',
    question: 'What if I built my own house?',
    inputs: [
      ImagineInput(
        id: 'area',
        label: 'Floor area (m²)',
        kind: ImagineInputKind.count,
        defaultValue: 150,
      ),
      ImagineInput(
        id: 'route',
        label: 'How it is built',
        kind: ImagineInputKind.choice,
        choices: _buildRoutes,
      ),
      ImagineInput(
        id: 'plot',
        label: 'The plot',
        kind: ImagineInputKind.money,
        hint: 'What land costs where you want to build.',
      ),
      ImagineInput(
        id: 'buffer',
        label: 'Extra for surprises',
        kind: ImagineInputKind.percent,
        defaultValue: 1000,
      ),
      _within,
    ],
    sourceIds: ['homebuilding-2026'],
    caution:
        'Build costs are UK averages before VAT; a new home is usually '
        'zero-rated, but fees, connections and the plot vary a lot by place.',
  ),
  const ImagineIdea(
    id: 'buildCity',
    title: 'Build a city',
    question: 'What if I wanted to build a city?',
    inputs: [
      ImagineInput(
        id: 'residents',
        label: 'People living there',
        kind: ImagineInputKind.count,
        defaultValue: 50000,
      ),
      ImagineInput(
        id: 'months',
        label: 'Within',
        kind: ImagineInputKind.months,
        defaultValue: 360,
      ),
    ],
    sourceIds: ['telosa'],
    caution:
        "Telosa's figure is a plan, not a finished city. Real cities are "
        'paid for by many people over generations.',
  ),
];

/// [imagineIdeas] by id.
final Map<String, ImagineIdea> imagineIdeasById = {
  for (final idea in imagineIdeas) idea.id: idea,
};

/// Pay figures a "different job" can be, for [countryCode].
List<ImagineChoice> jobChoicesFor(String countryCode) => [
  for (final benchmark in payBenchmarksFor(countryCode))
    ImagineChoice(
      id: benchmark.id,
      label: benchmark.label,
      amountMinor: benchmark.medianAnnualMinor,
      currencyCode: benchmark.currencyCode,
      sourceId: benchmark.sourceId,
    ),
];

/// Converts [amountMinor] in [currencyCode] to the budget's currency, or
/// returns null when no rate is known.
typedef ImagineConvert = int? Function(int amountMinor, String currencyCode);

/// Why an idea's answers could not become changes.
final class ImagineIdeaException implements Exception {
  const ImagineIdeaException(this.message);

  final String message;

  @override
  String toString() => message;
}

/// The changes [idea] stands for, from [answers] by input id (money in the
/// budget's minor units, choices as an index). Missing answers take the
/// input's default. [convert] turns reference figures into the budget's
/// currency.
List<ImaginedChange> changesForIdea(
  ImagineIdea idea,
  Map<String, int> answers, {
  required ImagineConvert convert,
  List<ImagineChoice> jobChoices = const [],
}) {
  int answer(String id) {
    final input = idea.inputs.firstWhere((i) => i.id == id);
    final value = answers[id] ?? input.defaultValue;
    if (value < 0) {
      throw ImagineIdeaException('${input.label} cannot be below zero.');
    }
    return value;
  }

  ImagineChoice choice(String id, [List<ImagineChoice>? from]) {
    final input = idea.inputs.firstWhere((i) => i.id == id);
    final options = from ?? input.choices;
    if (options.isEmpty) {
      throw ImagineIdeaException(
        'There is nothing to pick for ${input.label}.',
      );
    }
    final index = answers[id] ?? 0;
    if (index < 0 || index >= options.length) {
      throw ImagineIdeaException('Pick one of the ${input.label} choices.');
    }
    return options[index];
  }

  int money(ImagineChoice picked) {
    final code = picked.currencyCode;
    if (code == null) return picked.amountMinor;
    final converted = convert(picked.amountMinor, code);
    if (converted == null) {
      throw ImagineIdeaException(
        'There is no exchange rate for $code today, so this idea cannot be '
        'worked out in your currency yet.',
      );
    }
    return converted;
  }

  WorkKind work() => choice('work').id == 'selfEmployed'
      ? WorkKind.selfEmployed
      : WorkKind.employed;

  switch (idea.id) {
    case 'million':
      return [
        ImaginedChange(
          kind: ImaginedChangeKind.salary,
          label: 'Pay of a million a year',
          amountMinor: answer('salary'),
          work: work(),
        ),
      ];
    case 'raise':
      final raise = answer('raise');
      return [
        ImaginedChange(
          kind: ImaginedChangeKind.raise,
          label: 'A ${raise / 100}% raise',
          bps: raise,
          startMonth: answer('start'),
        ),
      ];
    case 'dreamJob':
      final job = choice('job', jobChoices);
      return [
        ImaginedChange(
          kind: ImaginedChangeKind.salary,
          label: 'Working as: ${job.label}',
          amountMinor: money(job),
        ),
      ];
    case 'footballer':
      final level = choice('level');
      return [
        ImaginedChange(
          kind: ImaginedChangeKind.salary,
          label: 'Playing in the ${level.label}',
          amountMinor: money(level),
        ),
      ];
    case 'fourDayWeek':
      final days = answer('days').clamp(0, 5);
      return [
        ImaginedChange(
          kind: ImaginedChangeKind.raise,
          label: '$days days a week',
          bps: -(5 - days) * 2000,
        ),
      ];
    case 'yearOff':
      return [
        ImaginedChange(
          kind: ImaginedChangeKind.pause,
          label: '${answer('months')} months off',
          startMonth: answer('start'),
          months: answer('months'),
        ),
      ];
    case 'buildHouse':
      final route = choice('route');
      final build = money(route) * answer('area');
      final plot = answer('plot');
      final total = build + plot;
      return [
        ImaginedChange(
          kind: ImaginedChangeKind.bigCost,
          label: 'building my house',
          amountMinor: total + total * answer('buffer') ~/ 10000,
          months: answer('months'),
          keepsValue: true,
        ),
      ];
    case 'buildCity':
      final perResident = money(_cityCostPerResident);
      return [
        ImaginedChange(
          kind: ImaginedChangeKind.bigCost,
          label: 'a city for ${answer('residents')} people',
          amountMinor: perResident * answer('residents'),
          months: answer('months'),
        ),
      ];
  }
  throw ImagineIdeaException('There is no idea called "${idea.id}".');
}
