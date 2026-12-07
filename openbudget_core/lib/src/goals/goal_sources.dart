import 'package:meta/meta.dart';
import 'package:openbudget_core/src/countries/country_info.dart'
    show SourceGrade;

/// A page a goal plan cites or signposts.
@immutable
final class GoalSource {
  const GoalSource({
    required this.id,
    required this.title,
    required this.url,
    required this.checkedOn,
    this.grade = SourceGrade.primary,
    this.countryCode,
  });

  final String id;
  final String title;
  final String url;

  /// When the figure was last read, so a stale one can be re-checked.
  final DateTime checkedOn;

  /// Primary when read on the publisher's own page; secondary when read
  /// through someone else's summary and not yet checked against it.
  final SourceGrade grade;

  /// The one country the page is about, or null when it applies anywhere.
  final String? countryCode;

  /// Whether a budget in [country] should be shown this page.
  bool appliesTo(String country) =>
      countryCode == null || countryCode == country.toUpperCase();
}

final DateTime _checked = DateTime.utc(2026, 12, 6);

/// Every page the goal plans cite, by id. Checked on 6 December 2026.
final Map<String, GoalSource> goalSources = {
  for (final source in <GoalSource>[
    GoalSource(
      id: 'ons-ashe-2026',
      title:
          'ONS: Employee earnings in the UK, 2026 (ASHE provisional, '
          'published 22 October 2026)',
      url: 'https://www.ons.gov.uk/employmentandlabourmarket/peopleinwork/earningsandworkinghours/bulletins/annualsurveyofhoursandearnings/2026',
      checkedOn: _checked,
      countryCode: 'GB',
    ),
    GoalSource(
      id: 'ons-ashe-2026-tables',
      title:
          'ASHE 2026 Tables 14.7a and 4.7a (median full-time annual pay by '
          'occupation and industry), as summarised by CareerMetrics',
      url: 'https://careermetrics.co.uk/blog/average-uk-salaries-2026/',
      checkedOn: _checked,
      grade: SourceGrade.secondary,
      countryCode: 'GB',
    ),
    GoalSource(
      id: 'bls-oews-2025',
      title:
          'US BLS: Occupational Employment and Wages, May 2025, table 1 '
          '(median hourly wage by major group)',
      url: 'https://www.bls.gov/news.release/ocwage.t01.htm',
      checkedOn: _checked,
      countryCode: 'US',
    ),
    GoalSource(
      id: 'gov-nlw-2026',
      title:
          'GOV.UK: National Living Wage rises to £12.71 an hour (April 2026)',
      url: 'https://www.gov.uk/government/news/national-living-wage-increases-to-1271-per-hour',
      checkedOn: _checked,
      countryCode: 'GB',
    ),
    GoalSource(
      id: 'ncs-job-profiles',
      title: 'National Careers Service: job profiles with typical salaries',
      url: 'https://nationalcareers.service.gov.uk/explore-careers',
      checkedOn: _checked,
      countryCode: 'GB',
    ),
    GoalSource(
      id: 'hmrc-online-income',
      title:
          'GOV.UK: Check if you need to tell HMRC about income from online '
          'platforms (£1,000 trading allowance)',
      url: 'https://www.gov.uk/guidance/check-if-you-need-to-tell-hmrc-about-your-income-from-online-platforms',
      checkedOn: _checked,
      countryCode: 'GB',
    ),
    GoalSource(
      id: 'hmrc-rent-a-room',
      title: 'GOV.UK: Rent a room in your home (£7,500 tax-free a year)',
      url: 'https://www.gov.uk/rent-room-in-your-home/the-rent-a-room-scheme',
      checkedOn: _checked,
      countryCode: 'GB',
    ),
    GoalSource(
      id: 'twitch-monetization-2026',
      title:
          'Twitch blog, 13 May 2026: Monetization for all (Affiliate needs 4 '
          r'hours on 4 days, 25 followers, 3 average viewers; $50 payout '
          'threshold)',
      url: 'https://blog.twitch.tv/en/2026/05/13/monetization-for-all/',
      checkedOn: _checked,
    ),
    GoalSource(
      id: 'youtube-ypp-2026',
      title:
          'AIR Media-Tech: YouTube Partner Program requirements 2026 (500 '
          'subscribers for fan funding, 1,000 and 4,000 watch hours for ads)',
      url: 'https://air.io/en/monetization/youtube-partner-program-requirements-2026-the-complete-guide',
      checkedOn: _checked,
      grade: SourceGrade.secondary,
    ),
    GoalSource(
      id: 'creatoriq-2026',
      title:
          'TheWrap on CreatorIQ and Influencers.club, State of Creators 2026: '
          r'67% of 5,095 creators earn under $10,000 a year from content',
      url: 'https://thewrap.com/media-platforms/tv/creators-annual-salary-2026-study',
      checkedOn: _checked,
      grade: SourceGrade.secondary,
    ),
    GoalSource(
      id: 'findtutors-2026',
      title:
          'FindTutors UK Private Tuition Price Report 2026: median £20 an '
          'hour in person, £24 online (38,602 listings)',
      url: 'https://www.findtutors.co.uk/blog/tutoring-cost-statistics',
      checkedOn: _checked,
      grade: SourceGrade.secondary,
      countryCode: 'GB',
    ),
    GoalSource(
      id: 'fca-projection-rates',
      title:
          'FCA COBS 13 Annex 2 projection rates of 2%, 5% and 8% a year, as '
          'Quilter sets them out for illustrations',
      url: 'https://www.quilter.com/investments/platform-funds/fund-research-and-information/growth-rates-used-in-illustrations/',
      checkedOn: _checked,
      grade: SourceGrade.secondary,
    ),
    GoalSource(
      id: 'moneyhelper-emergency',
      title: 'MoneyHelper: how much to save for an emergency',
      url: 'https://www.moneyhelper.org.uk/en/savings/types-of-savings/emergency-savings-how-much-is-enough',
      checkedOn: _checked,
      countryCode: 'GB',
    ),
    GoalSource(
      id: 'moneyhelper-debt-save-invest',
      title: 'MoneyHelper: pay off debt, save or invest first?',
      url: 'https://www.moneyhelper.org.uk/en/blog/debt-help/pay-off-debt-save-or-invest-first',
      checkedOn: _checked,
      countryCode: 'GB',
    ),
    GoalSource(
      id: 'moneyhelper-investing-risks',
      title: 'MoneyHelper: thinking about investing? Understand the risks',
      url: 'https://www.moneyhelper.org.uk/en/savings/investing/thinking-about-investing-make-sure-you-understand-the-risks',
      checkedOn: _checked,
      countryCode: 'GB',
    ),
    GoalSource(
      id: 'moneyhelper-save-or-invest',
      title: "MoneyHelper: what's the difference between saving and investing?",
      url: 'https://www.moneyhelper.org.uk/en/savings/how-to-save/should-i-save-or-invest',
      checkedOn: _checked,
      countryCode: 'GB',
    ),
  ])
    source.id: source,
};

/// The free, impartial help every investing goal points to.
const List<String> investingSignpostIds = [
  'moneyhelper-debt-save-invest',
  'moneyhelper-investing-risks',
  'moneyhelper-save-or-invest',
];
