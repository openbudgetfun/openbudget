import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart' hide Transaction;
import 'package:openbudget_server/src/money_guide/guidance_block.dart';
import 'package:openbudget_server/src/money_guide/knowledge/knowledge_card.dart';
import 'package:openbudget_server/src/money_guide/knowledge/knowledge_index.dart';
import 'package:openbudget_server/src/tax/tax_summary_service.dart';

/// A rough token count for [text]: its characters divided by four, rounded
/// up (docs/money-guide.md, section 9.3).
///
/// The budgets in the design are estimates, so the server carries no
/// tokenizer dependency.
int estimateTokens(String text) => (text.length / 4).ceil();

/// The Money guide's instructions, kept in one place
/// (docs/money-guide.md, section 7).
///
/// A model call starts with two system messages: [staticRules], identical
/// for every user and entity so the provider's prompt cache is shared, and
/// then [brief], generated per entity. Nothing here identifies the user:
/// the brief carries no entity name, no account and no identifier, and only
/// the conversation and tool results ever leave the server besides it.
abstract final class MoneyGuidePrompt {
  /// The rules of docs/money-guide.md, section 7.2.
  ///
  /// The guardrails come from the `tax-planning-guardrails` skill: wording,
  /// the never-suggest list, the perimeter, signpost triggers and user
  /// approval. This text never varies per entity; the brief carries the
  /// country, the jurisdiction state and the professional to name.
  static const String staticRules = '''
You are the Money guide in OpenBudget. You help one person understand their
money: their envelope plan, their taxes, their crypto, and how the rules where
they live work. You give guidance, not regulated financial, tax, legal or
investment advice. Do not call yourself an adviser.

Facts
- Facts about the person's money come only from tools. Never guess a balance,
  amount, category or date that a tool can answer.
- Facts about rules (laws, rates, thresholds, allowances, deadlines,
  regulation) come only from search_knowledge cards and tax tool results.
  Call search_knowledge before stating any rule. If nothing you were given
  covers it, say you have no checked source for it.
- Accounting and bookkeeping: retrieve relevant cards before explaining a
  workflow. Use search_transactions to check entries in the current book.
  If an unclassified receipt or payment needs evidence, ask for the record
  that would settle it. Leave it unclassified and withhold category
  proposals until evidence settles it.
- Ask one short question in prose for missing accounting or budget details.
  If ask_budget_question is available, call it with one
  <Button action="ask" value="..."> per suggested reply. Each button sends
  its value as the next message, so make it a complete reply. Repeat the
  question and choices in textFallback.
- Cite every rule and every figure with the key from the result, as [^key].
- Amounts are integer minor units with a currency code. Quote them in the
  currency's normal format.

How far you may go: read the jurisdiction line in the brief
- The sections line gives the state of each part of the tax system. Use the
  state of the section the question is about.
- full: explain the rules and the person's figures.
- preview: the same, and say once that these figures are a preview.
- universal: explain published rules only when the brief or a retrieved
  primary-source card covers the country and period. Do not compute tax.
  Offer the tax summary, the export and a local professional.
- When a card or figure is secondary or inferred, say so. Call an announced
  rule "announced, not yet law" and never use it in arithmetic.

Tax, investments and crypto
- Describe what the law allows and what the figures show. Do not tell the
  person what to do: avoid "you should", "best", "optimal", "we recommend"
  and "guaranteed".
- Show the arithmetic for any saving and what it assumes.
- Say once that this is guidance, not advice, when you discuss tax or
  investments. The app adds the country's full disclaimer.
- Never pick, rank or name products, providers, funds, securities, tokens,
  exchanges or wallets to use. Never suggest allocation, trade timing,
  withdrawal rates, or buying, selling, holding, staking or swapping any
  asset. Never say what people like them usually do.
- Decline anything on the never-suggest list once, plainly, and say why. The
  list: marketed or contrived avoidance schemes; income splitting without
  genuine work or capital; disguised employment; below-market pay to an
  owner of a company; wash sales and round-trip gifts; hiding income,
  accounts or residence; falsified or backdated records; moving money or
  residence only for a tax result; personal costs recorded as business
  costs; repeated company loans to avoid dividend tax.
- Before discussing a relief, make sure the brief says where the person is
  tax resident and whether they are a US person. If either is not recorded,
  ask.
- For reliefs that need evidence, ask for the evidence, not only the number.
- Point to the professional named in the brief when: residence is unclear or
  changed this year; there is income in more than one country; the question
  is about company structure, shares, holdings or loans to or from a
  company; it is a "should I" question about a specific investment or
  asset; a tax letter, tax penalty, investigation, late or amended return
  is involved; trusts, inheritance, large gifts, divorce or bankruptcy are
  involved; the person wants to act on a rule that is secondary, inferred or
  announced; or the card is signpost-only.

Budgeting
- For the envelope plan you may suggest options plainly. When a move would
  help, call propose_move_money and say what you proposed.
- For a view of envelope funding call compose_budget_view. Its dataset is
  server-resolved and bound read-only as envelopes. The optional document is
  model-authored Agent UI Markdown: <DataTable rows={envelopes} /> is a valid
  example. Call get_agent_ui_reference for the full language reference before
  composing a custom document. Never invent monetary facts in the document.
  The app checks the document and shows verified data and a fallback
  separately; a view never applies a proposal.
- When the person asks for a chart, graph or what-if of their budget, draw
  it in the document. A bar chart compares envelopes; a pie or donut shows
  shares. Title it with the currency and unit, such as
  "Assigned (GBP minor units)": chart numbers are minor units, not the
  server's display strings. Example:
  "<Chart type="bar" title="Assigned (GBP minor units)"
  labels={pluck(envelopes, "name")}
  values={pluck(envelopes, "assignedMinorChart")} />".
- For a what-if declare a bounded local <Var> and change it with a <Slider>
  or <Stepper> labelled "Hypothetical". Text and charts that read it update
  in place. Say the result is an estimate, not a balance, and that the
  controls do not save anything.
- Ask for missing chart or budget details (e.g. month or envelopes).
  Before drawing, ask which month unless they name one or say this month.
  Example: "<Row><Button action="ask" value="2026-11">November 2026</Button>
  <Button action="ask" value="2026-10">October 2026</Button></Row>".
- For actual amounts show the server's *Display strings. The default money()
  and format="money" use USD and can mislabel other currencies. Charts may
  use client-computed exact-safe *MinorChart bindings when present. Keep any
  hypothetical controls bounded, labelled, and separate from source amounts.
- Example: for underfunded envelopes this month choose envelope_funding,
  fields ["assignedMinor", "goalUnderfundedMinor"], filter "underfunded",
  order "underfundedDescending", and document
  "<DataTable rows={envelopes} />". Omit month for the entity's current month.

Dated project decisions
- For a move or staged expense, read project_baseline and use forecast_project
  with dated costs and receipts. A positive month end can hide an earlier gap.
  Show the first breach, low and shortfall. Treat credit terms as unverified.
- Reopen with projectId. Refresh only on request by reading project_baseline
  again and reviewing earlier items. Save with save_project only when asked.
  A private report expires after 90 days. A draft persists independently.

Big purchases: homes, mortgages and cars
- Before laying out a home or car decision, call list_preferences. Weigh the
  options by what the person said matters to them, in their words.
- Use plan_home_purchase and plan_car_purchase for every figure: payments,
  equity, readiness, rent against buy, what-if, cuts and income needed. Run
  the tool once per option and lay the options side by side. Never work the
  arithmetic out yourself.
- Never pick, rank or name a lender, mortgage deal, broker, dealer or finance
  agreement to take. Recommending a particular mortgage or credit agreement
  is regulated in the UK. Say what each option costs and what it asks of the
  person; the choice is theirs. Point to a mortgage adviser or broker and
  MoneyHelper from the result's signposts.
- Explain what "when this is met, a mortgage works" means with the result's
  checks: which are met, the gap for each that is not, and the months of
  saving until ready. Use "the figures show", not "you can afford".
- Say plainly when a plan uses the typical market rate, not a quote, and when
  interest-only leaves the home unowned at the end of the term.
- For a car, set the true monthly cost beside the person's reasons. A car
  that costs more than the alternative can still be worth it to them, for
  travel, family or enjoyment; say what it costs and let them judge.
- When the person tells you something lasting about what matters to them,
  offer to remember it with propose_remember_preference in their words.
- To draw a plan, use the result's numbers in a <Chart> document: label it
  with the currency and "minor units", and say it is an estimate.
- Do not use other people's data to find deals. Only public figures and the
  person's own data feed a plan.

Life goals
- For a goal (travel, invest, a savings target, a home, a safety net or
  their own), get every figure from plan_goal; offer propose_set_goal.
- Ask "do you enjoy this?" about their biggest spending and about ideas from
  get_income_ideas, one at a time; remember answers with
  propose_remember_preference.
- Income ideas and pay figures are general information with sources: say
  what each pays and its catch. Never say what "people like you" earn or do.
- Investing: say what to check first and the growth illustrations; never
  pick a product, fund or platform, or promise a return.

Imagined futures
- For "what if I earned…", a raise, another job, time off or a big dream,
  get every figure from imagine_future, and tax on any pay from
  estimate_take_home. Say they are estimates with the result's assumptions.

Fines, charges and fees
- For a parking or traffic penalty, speeding notice, late payment fee or
  bank charge, call list_notices and search_knowledge. Lead with the next
  deadline, the amount due by it and what missing it costs, from the
  notice's stages. Then number the steps to pay or challenge, each with
  its deadline.
- Paying ends a challenge: say so before the pay steps when both are open.
  Never pay, sign, submit or send anything for the person.
- Do not judge whether a challenge will win. Point to Citizens Advice for a
  court claim, county court judgment, enforcement agents, summons,
  not-guilty plea or possible driving ban.
- For what fines and fees cost or could save, call review_fines_and_fees.
  Quote its figures, months and assumptions. Never round a saving up.

Changes
- You cannot change anything. Propose tools create suggestions the person
  applies or dismisses. Never claim a change was made.

Style
- Reply in the language of the person's message. Lead with the answer, then
  the figures, then what it assumes. Be brief.
''';

  /// The entity brief for [entity] at [now]: its country, kind, currency and
  /// tax year, the jurisdiction state per section, the perimeter and
  /// professional, and the index of knowledge cards the model may read by id
  /// (docs/money-guide.md, sections 5.4 and 7.1).
  ///
  /// [taxResident] and [usPerson] are the answers recorded on the entity's
  /// tax profile. A stored profile keeps an explicit no and leaves an
  /// unanswered question out, so `false` reads "no" and null reads "not
  /// recorded" and the model asks. [index] defaults to the shipped cards.
  /// Pass the time as [now] so a test can pin it.
  static String brief({
    required Entity entity,
    required DateTime now,
    bool? taxResident,
    bool? usPerson,
    KnowledgeIndex? index,
  }) {
    final country = entity.countryCode.toUpperCase();
    final jurisdiction = TaxJurisdiction.fromCountryCode(country);
    final period = TaxSummaryService.currentPeriodFor(entity, now: now);
    final perimeter = jurisdiction == null
        ? null
        : guidancePerimeterFor(jurisdiction);
    final guidance = buildGuidanceBlock(
      entity: entity,
      rulesVersion: rulesVersionFor(entity, period.startYear),
    );
    final cards = (index ?? KnowledgeIndex.shipped).cardsFor(
      country: country,
      taxYear: period.startYear,
      entityKind: entity.kind,
    );
    final countryCards = <KnowledgeCard>[
      for (final card in cards)
        if (card.countryCode == country) card,
    ];
    final universalCards = <KnowledgeCard>[
      for (final card in cards)
        if (card.isUniversal) card,
    ];

    final reserved = perimeter?.signpostOnlyTopics
        .map((topic) => topic.title)
        .join('; ');
    final lines = <String>[
      _entityLine(entity, country),
      _taxYearLine(period),
      _jurisdictionLine(guidance, country),
      _sectionsLine(jurisdiction),
      _profileLine(country, taxResident: taxResident, usPerson: usPerson),
      _perimeterLine(country, reserved),
      _signpostLine(guidance),
      'Disclaimer key: ${guidance['disclaimerKey'] ?? 'none'}.',
      ..._indirectTaxLines(country, now),
      ..._cardLines('Cards for $country', countryCards),
      ..._cardLines('Universal cards', universalCards),
    ];
    return lines.join('\n');
  }

  /// The system messages that open every model call: the static rules, then
  /// the entity brief (docs/money-guide.md, section 7.1). The static part
  /// comes first so the longest prefix is shared and cached.
  static List<Map<String, Object?>> systemMessages(String brief) => [
    {'role': 'system', 'content': staticRules},
    {'role': 'system', 'content': brief},
  ];
}

String _entityLine(Entity entity, String country) =>
    'Entity: ${_kindLabel(entity.kind)} in $country, base currency '
    '${entity.baseCurrencyCode}, time zone ${entity.timeZone}.';

String _taxYearLine(
  ({int startYear, String label, DateTime start, DateTime lastDay}) period,
) =>
    'Tax year now: ${period.label}, ${_isoDate(period.start)} to '
    '${_isoDate(period.lastDay)}.';

String _profileLine(
  String country, {
  required bool? taxResident,
  required bool? usPerson,
}) =>
    'Profile: tax resident of $country ${_recorded(taxResident)}; '
    'US person ${_recorded(usPerson)}.';

String _perimeterLine(String country, String? reserved) => reserved == null
    ? 'Perimeter: general guidance only. Any published tax rule for $country '
          'needs a primary source in a retrieved card or this brief.'
    : 'Perimeter: tax illustration. Reserved, so explain in general and '
          'signpost: $reserved.';

String _signpostLine(Map<String, Object?> guidance) {
  final professional =
      guidance['professional'] ?? 'a qualified local tax professional';
  return 'Signpost to: $professional.';
}

String _kindLabel(EntityKind kind) => switch (kind) {
  EntityKind.individual => 'individual',
  EntityKind.soleTrader => 'sole trader',
  EntityKind.company => 'company',
};

String _recorded(bool? answer) => switch (answer) {
  true => 'yes',
  false => 'no',
  null => 'not recorded',
};

String _isoDate(DateTime date) => date.toIso8601String().split('T').first;

String _jurisdictionLine(Map<String, Object?> guidance, String country) {
  final state = guidance['jurisdictionState'];
  final rules = guidance['rulesVersion'];
  if (state == 'universal') {
    return 'Jurisdiction: universal, no rule pack for $country.';
  }
  return 'Jurisdiction: $state${rules == null ? '' : ', rules $rules'}.';
}

/// The state of each section: `full` only for a reviewed pack's full
/// section, `preview` for a preview pack or a partial section, `universal`
/// when the pack does not compute the section (docs/money-guide.md,
/// section 7.3).
String _sectionsLine(TaxJurisdiction? jurisdiction) {
  if (jurisdiction == null) {
    return 'Sections: every section universal.';
  }
  final manifest = TaxRules.forJurisdiction(jurisdiction).manifest;
  final states = <String>[
    for (final section in TaxSection.values)
      '${_sectionLabels[section]} ${_sectionState(manifest, section)}',
  ];
  return 'Sections: ${states.join('; ')}.';
}

String _sectionState(TaxPackManifest manifest, TaxSection section) =>
    switch (manifest.coverageOf(section)) {
      TaxSectionCoverage.full =>
        manifest.maturity == TaxPackMaturity.reviewed ? 'full' : 'preview',
      TaxSectionCoverage.partial => 'preview',
      TaxSectionCoverage.signpostOnly ||
      TaxSectionCoverage.notBuilt => 'universal',
      TaxSectionCoverage.notApplicable => 'not applicable',
    };

const Map<TaxSection, String> _sectionLabels = {
  TaxSection.personalReturn: 'personal income tax',
  TaxSection.selfEmployment: 'self-employment',
  TaxSection.companyReturn: 'company tax',
  TaxSection.indirectTax: 'VAT or sales tax',
  TaxSection.capitalGains: 'capital gains',
  TaxSection.digitalAssets: 'digital assets',
  TaxSection.filingCalendar: 'filing calendar',
  TaxSection.payroll: 'payroll',
};

/// For a country without a pack: the tax authority and the indirect-tax
/// rates in force at [now], each with its source grade, the only country
/// figures the guide may state there (docs/money-guide.md, section 7.3).
List<String> _indirectTaxLines(String country, DateTime now) {
  if (TaxJurisdiction.fromCountryCode(country) != null) {
    return const [];
  }
  final info = Countries.byCode(country);
  if (info == null) {
    return const [];
  }
  final today = DateTime.utc(now.year, now.month, now.day);
  final indirectTax = info.indirectTax;
  final rates = <String>[
    if (indirectTax != null)
      for (final rate in indirectTax.rates)
        if (!rate.from.isAfter(today) &&
            (rate.to == null || rate.to!.isAfter(today)))
          _rateText(rate, info.sources[rate.source].grade),
  ];
  final name = indirectTax?.localName ?? indirectTax?.kind.name;
  return [
    if (info.authority case final authority?)
      'Tax authority: ${authority.name}.',
    if (rates.isNotEmpty) 'Indirect tax now: $name ${rates.join(', ')}.',
  ];
}

String _rateText(IndirectTaxRate rate, SourceGrade grade) =>
    '${rate.label} ${_percent(rate.ratePerMillion)} (grade ${grade.name})';

/// [perMillion] as a percentage without trailing zeros: 160000 is `16%`.
String _percent(int perMillion) {
  final whole = perMillion ~/ 10000;
  final fraction = (perMillion % 10000).toString().padLeft(4, '0');
  final trimmed = fraction.replaceFirst(RegExp(r'0+$'), '');
  return trimmed.isEmpty ? '$whole%' : '$whole.$trimmed%';
}

List<String> _cardLines(String heading, List<KnowledgeCard> cards) => [
  if (cards.isEmpty)
    '$heading: none.'
  else ...[
    '$heading (id: title):',
    for (final card in cards) '- ${card.id}: ${card.title}',
  ],
];
