import 'package:meta/meta.dart';
import 'package:openbudget_core/src/purchase/preferences.dart';

/// Broad kinds of ways to bring more money in.
enum IncomeIdeaCategory {
  /// More from the job someone already does.
  career,

  /// More hours or shifts.
  extraWork,

  /// Teaching what they know.
  teaching,

  /// Streaming, video and other content.
  creating,

  /// Selling things made or no longer needed.
  selling,

  /// Letting out space they already have.
  renting,
}

/// One way to bring more money in, with what it pays where a source says,
/// the question that tells whether it suits the person, and its catches.
///
/// General information for anyone: never a recommendation for one person.
@immutable
final class IncomeIdea {
  const IncomeIdea({
    required this.id,
    required this.category,
    required this.title,
    required this.question,
    required this.topic,
    required this.earnings,
    required this.firstSteps,
    required this.watchOut,
    required this.sourceIds,
    this.ukEarnings,
    this.ukTaxNote,
  });

  /// Stable id, also the key of the person's answer: `income.<id>`.
  final String id;
  final IncomeIdeaCategory category;
  final String title;

  /// "Do you enjoy …?", answered yes or no.
  final String question;

  /// Where a yes is remembered among the person's preferences.
  final PreferenceTopic topic;

  /// What it pays, or how to work it out, in words that hold anywhere.
  final String earnings;

  /// What it pays in the UK, from UK sources, when that says more.
  final String? ukEarnings;
  final List<String> firstSteps;

  /// The catch: what it costs, how long it takes, how often it pays.
  final String watchOut;

  /// Ids in `goalSources`.
  final List<String> sourceIds;

  /// What UK tax rules ask, when they ask something specific.
  final String? ukTaxNote;

  /// What it pays, in the words for a budget in [country].
  String earningsFor(String country) =>
      country.toUpperCase() == 'GB' ? ukEarnings ?? earnings : earnings;

  /// The key the person's answer is remembered under.
  String get questionKey => 'income.$id';
}

const String _tradingAllowance =
    'Income from selling, services and online content counts together. Over '
    '£1,000 in a tax year (the trading allowance), tell HMRC. Platforms may '
    'report what they pay you to HMRC.';

/// Every idea, in the order they are offered before anyone answers.
/// Checked on 6 December 2026.
const List<IncomeIdea> incomeIdeas = [
  IncomeIdea(
    id: 'pay-review',
    category: IncomeIdeaCategory.career,
    title: 'Ask for a pay review',
    question: 'Do you enjoy the work you do now?',
    topic: PreferenceTopic.work,
    earnings:
        'Compare your pay with the median for your kind of work and your '
        'industry in the pay figures here.',
    ukEarnings:
        'Compare your pay with the median for your kind of work and your '
        "industry. The ONS's 2026 survey puts the UK median for full-time "
        'employees at £40,911 a year.',
    firstSteps: [
      'Find the median for your work in the pay figures here.',
      'Write down what you have taken on since your last raise.',
      'Ask for a review meeting rather than raising it in passing.',
    ],
    watchOut:
        'Medians are a middle, not a promise: pay varies with region, '
        'experience and employer.',
    sourceIds: ['ons-ashe-2026', 'ons-ashe-2026-tables', 'ncs-job-profiles'],
  ),
  IncomeIdea(
    id: 'new-role',
    category: IncomeIdeaCategory.career,
    title: 'Move to a better-paid role in your field',
    question: 'Would you enjoy taking on more responsibility at work?',
    topic: PreferenceTopic.work,
    earnings:
        'The pay figures here show the median for each kind of work and '
        'industry: a guide to what a step up pays.',
    ukEarnings:
        'The pay figures here show the median for each kind of work and '
        'industry. National Careers Service job profiles give starting and '
        'experienced salaries for hundreds of jobs.',
    firstSteps: [
      'Pick two or three roles a step up from yours.',
      'Read their job profiles for the skills they ask for.',
      'Ask whether your employer will train you towards one.',
    ],
    watchOut:
        'A new job can mean a probation period and losing benefits that '
        'build with time.',
    sourceIds: ['ons-ashe-2026-tables', 'ncs-job-profiles', 'bls-oews-2025'],
  ),
  IncomeIdea(
    id: 'extra-hours',
    category: IncomeIdeaCategory.extraWork,
    title: 'Extra hours or shifts',
    question: 'Would you enjoy more hours at your current job?',
    topic: PreferenceTopic.work,
    earnings: 'Paid at your own rate or an overtime rate.',
    ukEarnings:
        'Paid at your own rate or an overtime rate. In the UK nobody aged '
        '21 or over may be paid less than £12.71 an hour (National Living '
        'Wage from April 2026).',
    firstSteps: [
      'Ask your manager whether overtime or extra shifts are offered.',
      'Work out your take-home pay for the extra hours before agreeing.',
    ],
    watchOut: 'Tiredness adds up: count the hours you would give up.',
    sourceIds: ['gov-nlw-2026'],
  ),
  IncomeIdea(
    id: 'tutoring',
    category: IncomeIdeaCategory.teaching,
    title: 'Tutor a subject or skill',
    question: 'Do you enjoy explaining things to people?',
    topic: PreferenceTopic.work,
    earnings:
        'Rates depend on the subject and level: look at what tutors near '
        'you and online advertise.',
    ukEarnings:
        'Advertised UK rates have a median of £20 an hour in person and £24 '
        'online, across 38,602 listings in 2026.',
    firstSteps: [
      'Pick the subject or skill you know best.',
      'Start with one or two learners a week, online or nearby.',
    ],
    watchOut:
        'Advertised rates are not always what is agreed. Working with '
        'children may need a background check (a DBS check in the UK).',
    sourceIds: ['findtutors-2026', 'hmrc-online-income'],
    ukTaxNote: _tradingAllowance,
  ),
  IncomeIdea(
    id: 'streaming',
    category: IncomeIdeaCategory.creating,
    title: 'Stream live on Twitch or similar',
    question: 'Do you enjoy being on camera and chatting with people live?',
    topic: PreferenceTopic.enjoyment,
    earnings:
        'Twitch pays out only to Affiliates and Partners. Becoming an '
        'Affiliate takes 25 followers, 4 hours streamed on 4 days and 3 '
        r'average viewers, and payouts start at $50. Most creators earn '
        r'little: 67% of 5,095 surveyed made under $10,000 a year from '
        'content.',
    firstSteps: [
      'Stream something you would do anyway, on a regular schedule.',
      'Count it as a hobby that may pay until it does.',
    ],
    watchOut:
        'It can take months of unpaid hours to earn anything, and income '
        'swings from month to month.',
    sourceIds: [
      'twitch-monetization-2026',
      'creatoriq-2026',
      'hmrc-online-income',
    ],
    ukTaxNote: _tradingAllowance,
  ),
  IncomeIdea(
    id: 'video',
    category: IncomeIdeaCategory.creating,
    title: 'Make videos for YouTube or short-video apps',
    question: 'Do you enjoy making and editing videos?',
    topic: PreferenceTopic.enjoyment,
    earnings:
        "YouTube's fan-funding tier needs 500 subscribers, 3 uploads in 90 "
        'days and 3,000 watch hours in a year; ads need 1,000 subscribers '
        'and 4,000 watch hours. From 1 February 2027 new ad applicants need '
        r'8,000 hours. Most creators earn under $10,000 a year from content.',
    firstSteps: [
      'Choose one topic you could make fifty videos about.',
      'Post on a schedule and watch which videos people finish.',
    ],
    watchOut: 'Equipment and editing time cost money before anything pays.',
    sourceIds: ['youtube-ypp-2026', 'creatoriq-2026', 'hmrc-online-income'],
    ukTaxNote: _tradingAllowance,
  ),
  IncomeIdea(
    id: 'freelance',
    category: IncomeIdeaCategory.extraWork,
    title: 'Freelance your skills',
    question: 'Do you enjoy working for yourself on small projects?',
    topic: PreferenceTopic.freedom,
    earnings:
        'Price from what the skill earns as a job: the pay figures here are '
        'a floor to start from, before the tax and costs a freelancer pays '
        'themselves.',
    firstSteps: [
      'Name the skill people already ask you for help with.',
      'Do one small paid job for someone you know and ask for a review.',
    ],
    watchOut:
        'Check your employment contract allows work on the side, and keep '
        'money back for tax.',
    sourceIds: ['ons-ashe-2026-tables', 'hmrc-online-income'],
    ukTaxNote: _tradingAllowance,
  ),
  IncomeIdea(
    id: 'make-and-sell',
    category: IncomeIdeaCategory.selling,
    title: 'Make and sell things',
    question: 'Do you enjoy making things by hand?',
    topic: PreferenceTopic.enjoyment,
    earnings:
        'Whatever buyers pay less materials, fees and postage: cost one '
        'item fully before pricing it.',
    firstSteps: [
      'Make a small batch and sell to people you know first.',
      'Write down every cost so the price covers your time.',
    ],
    watchOut: 'Marketplace and payment fees come off every sale.',
    sourceIds: ['hmrc-online-income'],
    ukTaxNote: _tradingAllowance,
  ),
  IncomeIdea(
    id: 'declutter',
    category: IncomeIdeaCategory.selling,
    title: 'Sell what you no longer use',
    question: 'Would you enjoy clearing out things you no longer use?',
    topic: PreferenceTopic.other,
    earnings: 'A one-off amount: what the things are worth second hand.',
    firstSteps: [
      'Look up what the same item sold for recently, not what is asked.',
      'Sell the most valuable few first.',
    ],
    watchOut: 'It runs out: count it towards the goal once, not each month.',
    sourceIds: ['hmrc-online-income'],
    ukTaxNote:
        'Selling your own things is usually not trading. One item sold for '
        'more than £6,000 may owe Capital Gains Tax.',
  ),
  IncomeIdea(
    id: 'rent-a-room',
    category: IncomeIdeaCategory.renting,
    title: 'Rent out a spare room',
    question: 'Would you be comfortable sharing your home with a lodger?',
    topic: PreferenceTopic.home,
    earnings:
        'What similar rooms nearby are let for, less the extra bills. Check '
        'how rent from a lodger is taxed where you live.',
    ukEarnings:
        'Up to £7,500 a year of rent from a furnished room in your own '
        'home is tax-free under the Rent a Room Scheme.',
    firstSteps: [
      'Check your mortgage lender, landlord and insurer allow a lodger.',
      'Look at what similar rooms nearby are let for.',
    ],
    watchOut: 'A lodger shares your home: agree house rules in writing.',
    sourceIds: ['hmrc-rent-a-room'],
  ),
];

/// One idea and what the person said about it.
@immutable
final class IncomeIdeaChoice {
  const IncomeIdeaChoice({required this.idea, required this.enjoys});

  final IncomeIdea idea;

  /// True for yes, false for no, null when not asked yet.
  final bool? enjoys;
}

/// The ideas in the order to show them: ones the person enjoys first, then
/// ones not answered yet, then ones they said no to. [answers] is keyed by
/// idea id. The order within each group is the catalogue's.
List<IncomeIdeaChoice> rankIncomeIdeas(
  Map<String, bool> answers, {
  List<IncomeIdea> ideas = incomeIdeas,
}) {
  int rank(IncomeIdeaChoice choice) => switch (choice.enjoys) {
    true => 0,
    null => 1,
    false => 2,
  };
  final choices = [
    for (final idea in ideas)
      IncomeIdeaChoice(idea: idea, enjoys: answers[idea.id]),
  ];
  final ordered = [
    for (var group = 0; group <= 2; group++)
      for (final choice in choices)
        if (rank(choice) == group) choice,
  ];
  return ordered;
}
