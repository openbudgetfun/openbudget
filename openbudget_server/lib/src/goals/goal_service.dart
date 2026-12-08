import 'dart:convert';
import 'dart:math' as math;

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/budget/budget_month_service.dart';
import 'package:openbudget_server/src/categories/category_service.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/envelope_goals/envelope_goal_service.dart';
import 'package:openbudget_server/src/envelopes/envelope_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/purchase/life_preference_service.dart';
import 'package:openbudget_server/src/purchase/purchase_baseline.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// Life goals: templates, plans against the ledger, saved goals backed by
/// envelopes, and ideas for bringing more money in.
///
/// Every plan is arithmetic from `openbudget_core` on the entity's own
/// last three months. Pay figures and income ideas are general information
/// with sources; investing goals show growth only as illustrations at the
/// FCA's projection rates and never name a product. Callers check that the
/// entity belongs to the caller first.
abstract final class GoalService {
  static const int maxGoals = 20;
  static const int maxTitleLength = 80;
  static const int maxMonths = 600;

  /// The category saved goals' envelopes go in, made when first needed.
  static const String categoryName = 'Goals';

  /// Flexible spending lines asked about, largest first.
  static const int spendingQuestions = 6;

  static const String incomePrefix = 'income.';
  static const String spendingPrefix = 'spending.';
  static const String sectorPrefix = 'work.sector:';

  static GoalKind toCore(LifeGoalKind kind) =>
      GoalKind.values.byName(kind.name);

  /// Every template and the goals the entity's spending points to.
  static Future<GoalStartView> start(Session session, Entity entity) async {
    final baseline = await PurchaseBaselineReader.read(session, entity);
    final existing = await LifeGoal.db.find(
      session,
      where: (t) => t.entityId.equals(entity.id),
    );
    final suggestions = suggestGoals(
      baseline.baseline,
      existing: {for (final goal in existing) toCore(goal.kind)},
    );
    return GoalStartView(
      currencyCode: entity.baseCurrencyCode,
      essentialsMonthlyMinor: _essentials(baseline),
      templates: [
        for (final template in goalTemplates)
          GoalTemplateView(
            kind: LifeGoalKind.values.byName(template.kind.name),
            title: template.title,
            example: template.example,
            defaultMonths: template.defaultMonths,
            inputs: [
              for (final input in template.inputs)
                GoalInputView(
                  id: input.id,
                  label: input.label,
                  kind: input.kind.name,
                  defaultValue: input.defaultValue,
                  optional: input.optional,
                  help: input.help,
                ),
            ],
          ),
      ],
      suggestions: [
        for (final suggestion in suggestions)
          GoalSuggestionView(
            kind: LifeGoalKind.values.byName(suggestion.kind.name),
            reason: suggestion.reason.name,
            sentence: suggestion.sentence,
            amountMinor: suggestion.amountMinor,
          ),
      ],
    );
  }

  /// What [request] asks each month against today's money.
  static Future<GoalPlanView> plan(
    Session session,
    Entity entity,
    GoalPlanRequest request,
  ) async {
    final baseline = await PurchaseBaselineReader.read(session, entity);
    final resolved = _resolve(entity, baseline, request);
    final answers = await LifePreferenceService.answers(
      session,
      entity.id!,
      prefix: spendingPrefix,
    );
    final namesById = {
      for (final entry in baseline.envelopeIds.entries)
        entry.value.uuid: entry.key,
    };
    final enjoyed = <String>{
      for (final entry in answers.entries)
        if (entry.value) ?namesById[entry.key.substring(spendingPrefix.length)],
    };
    final kind = toCore(request.kind);
    final result = planGoal(
      targetMinor: resolved.target.targetMinor,
      months: resolved.months,
      baseline: baseline.baseline,
      savedMinor: resolved.savedMinor,
      growthBps: resolved.growthBps,
      enjoyed: enjoyed,
      illustrate: kind == GoalKind.invest,
    );

    final flexible =
        baseline.baseline.spending
            .where((l) => !l.essential && l.monthlyMinor > 0 && l.id != null)
            .toList()
          ..sort((a, b) => b.monthlyMinor.compareTo(a.monthlyMinor));

    final sourceIds = <String>[
      if (kind == GoalKind.invest) 'fca-projection-rates',
      if (kind == GoalKind.emergencyFund) 'moneyhelper-emergency',
    ];
    final signpostIds = <String>[
      if (kind == GoalKind.invest || kind == GoalKind.savingsTarget)
        ...investingSignpostIds,
      if (kind == GoalKind.emergencyFund) 'moneyhelper-emergency',
    ];

    return GoalPlanView(
      currencyCode: entity.baseCurrencyCode,
      kind: request.kind,
      title: resolved.title,
      targetMinor: result.targetMinor,
      savedMinor: result.savedMinor,
      months: result.months,
      targetDate: resolved.targetDate,
      growthBps: result.growthBps,
      monthlyNeededMinor: result.monthlyNeededMinor,
      surplusNowMinor: result.surplusNowMinor,
      gapMinor: result.gapMinor,
      adjustments: [
        for (final adjustment in result.adjustments)
          GoalAdjustmentView(
            envelopeId: baseline.envelopeIds[adjustment.line.name],
            name: adjustment.line.name,
            monthlyMinor: adjustment.line.monthlyMinor,
            trimMinor: adjustment.trimMinor,
            enjoyed: adjustment.enjoyed,
          ),
      ],
      trimsMinor: result.trimsMinor,
      incomeNeededMinor: result.incomeNeededMinor,
      monthsAtCurrentPace: result.monthsAtCurrentPace,
      pace: result.pace.name,
      workings: resolved.target.workings,
      illustrations: [
        for (final illustration in result.illustrations)
          GoalIllustrationView(
            rateBps: illustration.rateBps,
            valueMinor: illustration.valueMinor,
          ),
      ],
      spendingQuestions: [
        for (final line in flexible.take(spendingQuestions))
          SpendingQuestionView(
            questionKey: '$spendingPrefix${line.id}',
            envelopeId: UuidValue.withValidation(line.id!),
            name: line.name,
            monthlyMinor: line.monthlyMinor,
            question: 'Do you enjoy what you spend on ${line.name}?',
            enjoys: answers['$spendingPrefix${line.id}'],
          ),
      ],
      baselineNotes: baseline.notes,
      assumptions: _assumptions(kind, result.growthBps),
      sources: [
        for (final id in sourceIds)
          if (goalSources[id]!.appliesTo(entity.countryCode))
            sourceView(goalSources[id]!),
      ],
      signposts: [
        for (final id in signpostIds)
          if (goalSources[id]!.appliesTo(entity.countryCode))
            sourceView(goalSources[id]!),
      ],
      disclaimerKey: disclaimerKey(entity),
    );
  }

  /// Every saved goal with its envelope's balance this month and what it
  /// still asks each month.
  static Future<List<LifeGoalView>> list(Session session, Entity entity) async {
    final goals = await LifeGoal.db.find(
      session,
      where: (t) => t.entityId.equals(entity.id),
      orderBy: (t) => t.targetDate,
    );
    if (goals.isEmpty) return const [];
    final today = EntityClock.today(entity);
    final month = MonthKey.fromDate(today);
    final view = await BudgetMonthService.month(
      session,
      entityId: entity.id!,
      month: month,
    );
    final byEnvelope = {
      for (final row in view.envelopes) row.envelope.id!.uuid: row,
    };
    final baseline = await PurchaseBaselineReader.read(session, entity);
    final spare = math.max(
      baseline.baseline.monthlyIncomeMinor -
          baseline.baseline.monthlySpendingMinor,
      0,
    );
    final views = <LifeGoalView>[];
    var committed = 0;
    for (final goal in goals) {
      final row = goal.envelopeId == null
          ? null
          : byEnvelope[goal.envelopeId!.uuid];
      final saved = row == null ? 0 : math.max(row.availableMinor, 0);
      final left = math.max(_monthsBetween(today, goal.targetDate), 1);
      final needed = monthlySavingNeededMinor(
        remainingMinor: goal.targetMinor - saved,
        months: left,
        growthBps: goal.growthBps,
      );
      committed += needed;
      final pace = saved >= goal.targetMinor
          ? GoalPace.reached
          : committed <= spare
          ? GoalPace.onTrack
          : GoalPace.needsTrims;
      views.add(
        LifeGoalView(
          goal: goal,
          envelopeName: row?.envelope.name,
          savedMinor: saved,
          monthlyNeededMinor: needed,
          monthsLeft: left,
          pace: pace.name,
        ),
      );
    }
    return views;
  }

  /// Saves a goal: an envelope in "Goals" holding the money, with a
  /// target-by-date envelope goal, so the plan funds it month by month.
  /// With [id], changes that goal's title, target and date.
  static Future<LifeGoalView> save(
    Session session,
    Entity entity,
    GoalPlanRequest request, {
    UuidValue? id,
  }) async {
    final entityId = entity.id!;
    final baseline = await PurchaseBaselineReader.read(session, entity);
    final resolved = _resolve(entity, baseline, request);
    final answersJson = jsonEncode(request.answers);
    final now = DateTime.now().toUtc();

    LifeGoal goal;
    if (id != null) {
      final existing = await LifeGoal.db.findById(session, id);
      if (existing == null || existing.entityId != entityId) {
        throw NotFoundException(message: 'Goal not found');
      }
      goal = existing.copyWith(
        kind: request.kind,
        title: resolved.title,
        targetMinor: resolved.target.targetMinor,
        targetDate: resolved.targetDate,
        answersJson: answersJson,
        growthBps: resolved.growthBps,
        updatedAt: now,
      );
    } else {
      final count = await LifeGoal.db.count(
        session,
        where: (t) => t.entityId.equals(entityId),
      );
      if (count >= maxGoals) {
        throw ValidationException(
          message: 'This budget already has $maxGoals goals.',
        );
      }
      goal = LifeGoal(
        entityId: entityId,
        kind: request.kind,
        title: resolved.title,
        targetMinor: resolved.target.targetMinor,
        currencyCode: entity.baseCurrencyCode,
        targetDate: resolved.targetDate,
        answersJson: answersJson,
        growthBps: resolved.growthBps,
        createdAt: now,
        updatedAt: now,
      );
    }

    var envelopeId = goal.envelopeId;
    if (envelopeId == null ||
        await Envelope.db.findById(session, envelopeId) == null) {
      final category = await _goalsCategory(session, entityId);
      final envelope = await EnvelopeService.create(
        session,
        categoryId: category.id!,
        name: resolved.title,
        note: 'Saving for a goal set in Goals.',
      );
      envelopeId = envelope.id;
      goal = goal.copyWith(envelopeId: envelopeId);
    }
    await EnvelopeGoalService.upsert(
      session,
      envelopeId: envelopeId!,
      kind: EnvelopeGoalKind.targetByDate,
      amountMinor: goal.targetMinor,
      targetDate: goal.targetDate,
    );

    final saved = goal.id == null
        ? await LifeGoal.db.insertRow(session, goal)
        : await LifeGoal.db.updateRow(session, goal);
    final views = await list(session, entity);
    return views.firstWhere((view) => view.goal.id == saved.id);
  }

  /// Forgets a goal and its envelope goal. The envelope and the money in it
  /// stay, so nothing assigned disappears.
  static Future<void> delete(
    Session session,
    Entity entity,
    UuidValue id,
  ) async {
    final goal = await LifeGoal.db.findById(session, id);
    if (goal == null || goal.entityId != entity.id) {
      throw NotFoundException(message: 'Goal not found');
    }
    if (goal.envelopeId != null) {
      final envelopeGoal = await EnvelopeGoal.db.findFirstRow(
        session,
        where: (t) => t.envelopeId.equals(goal.envelopeId),
      );
      if (envelopeGoal != null) {
        await EnvelopeGoalService.delete(session, goalId: envelopeGoal.id!);
      }
    }
    await LifeGoal.db.deleteRow(session, goal);
  }

  /// Ways to bring more money in, the ones the person enjoys first, with
  /// median pay for the entity's country.
  static Future<IncomeIdeasView> ideasFor(
    Session session,
    Entity entity,
  ) async {
    final answers = await LifePreferenceService.answers(
      session,
      entity.id!,
      prefix: incomePrefix,
    );
    final ranked = rankIncomeIdeas({
      for (final entry in answers.entries)
        entry.key.substring(incomePrefix.length): entry.value,
    });
    final country = entity.countryCode.toUpperCase();
    final benchmarks = payBenchmarksFor(country);
    final sector = await LifePreferenceService.keyed(
      session,
      entity.id!,
      sectorPrefix,
    );
    bool shown(String id) => goalSources[id]?.appliesTo(country) ?? false;
    final sourceIds = <String>{
      for (final choice in ranked) ...choice.idea.sourceIds.where(shown),
      for (final benchmark in benchmarks) benchmark.sourceId,
    };
    return IncomeIdeasView(
      countryCode: country,
      ideas: [
        for (final choice in ranked)
          IncomeIdeaView(
            id: choice.idea.id,
            category: choice.idea.category.name,
            title: choice.idea.title,
            question: choice.idea.question,
            questionKey: choice.idea.questionKey,
            earnings: choice.idea.earningsFor(country),
            firstSteps: choice.idea.firstSteps,
            watchOut: choice.idea.watchOut,
            taxNote: country == 'GB' ? choice.idea.ukTaxNote : null,
            enjoys: choice.enjoys,
            sourceIds: choice.idea.sourceIds.where(shown).toList(),
          ),
      ],
      payBenchmarks: [
        for (final benchmark in benchmarks)
          PayBenchmarkView(
            id: benchmark.id,
            countryCode: benchmark.countryCode,
            group: benchmark.group.name,
            label: benchmark.label,
            medianAnnualMinor: benchmark.medianAnnualMinor,
            hourlyMinor: benchmark.hourlyMinor,
            currencyCode: benchmark.currencyCode,
            period: benchmark.period,
            basis: benchmark.basis,
            sourceId: benchmark.sourceId,
          ),
      ],
      sectorId: sector.isEmpty
          ? null
          : sector.first.questionKey!.substring(sectorPrefix.length),
      sources: [
        for (final id in sourceIds)
          if (goalSources[id] != null) sourceView(goalSources[id]!),
      ],
      disclaimerKey: disclaimerKey(entity),
    );
  }

  /// Remembers a yes or no to an income idea (`income.<id>`) or to
  /// whether the person enjoys a spending line (`spending.<envelope id>`).
  static Future<LifePreference> answer(
    Session session,
    Entity entity,
    String questionKey, {
    required bool yes,
  }) async {
    if (questionKey.startsWith(incomePrefix)) {
      final ideaId = questionKey.substring(incomePrefix.length);
      final idea = incomeIdeas.where((i) => i.id == ideaId).firstOrNull;
      if (idea == null) {
        throw ValidationException(message: 'Unknown income idea "$ideaId".');
      }
      return LifePreferenceService.answer(
        session,
        entity.id!,
        questionKey: questionKey,
        topic: LifePreferenceService.fromCore(idea.topic),
        statement: yes
            ? 'I would enjoy this: ${idea.title}'
            : 'Not for me: ${idea.title}',
        yes: yes,
      );
    }
    if (questionKey.startsWith(spendingPrefix)) {
      final UuidValue envelopeId;
      try {
        envelopeId = UuidValue.withValidation(
          questionKey.substring(spendingPrefix.length),
        );
      } on FormatException {
        throw ValidationException(message: 'Not an envelope id.');
      }
      final envelope = await Envelope.db.findById(session, envelopeId);
      if (envelope == null || envelope.entityId != entity.id) {
        throw NotFoundException(message: 'Envelope not found');
      }
      return LifePreferenceService.answer(
        session,
        entity.id!,
        questionKey: '$spendingPrefix${envelopeId.uuid}',
        topic: LifePreferenceTopic.enjoyment,
        statement: yes
            ? 'I enjoy what I spend on ${envelope.name}'
            : 'I could spend less on ${envelope.name}',
        yes: yes,
      );
    }
    throw ValidationException(message: 'Unknown question "$questionKey".');
  }

  /// Remembers which pay figure the person's work sits under, or forgets
  /// it when [benchmarkId] is null.
  static Future<void> setSector(
    Session session,
    Entity entity,
    String? benchmarkId,
  ) async {
    final benchmark = benchmarkId == null ? null : payBenchmark(benchmarkId);
    if (benchmarkId != null && benchmark == null) {
      throw ValidationException(message: 'Unknown pay figure "$benchmarkId".');
    }
    for (final row in await LifePreferenceService.keyed(
      session,
      entity.id!,
      sectorPrefix,
    )) {
      await LifePreference.db.deleteRow(session, row);
    }
    if (benchmark == null) return;
    await LifePreferenceService.answer(
      session,
      entity.id!,
      questionKey: '$sectorPrefix${benchmark.id}',
      topic: LifePreferenceTopic.work,
      statement: 'I work in: ${benchmark.label}',
      yes: true,
    );
  }

  static GoalSourceView sourceView(GoalSource source) => GoalSourceView(
    id: source.id,
    title: source.title,
    url: source.url,
    grade: source.grade.name,
    checkedOn: source.checkedOn,
  );

  /// The disclaimer for the entity's country, or the universal one.
  static String disclaimerKey(Entity entity) {
    final jurisdiction = TaxJurisdiction.fromCountryCode(entity.countryCode);
    if (jurisdiction == null) return 'universal';
    return guidancePerimeterFor(jurisdiction)?.disclaimerKey ?? 'universal';
  }

  static int _essentials(PurchaseBaseline baseline) => baseline
      .baseline
      .spending
      .where((l) => l.essential)
      .fold<int>(0, (sum, l) => sum + l.monthlyMinor);

  static _Resolved _resolve(
    Entity entity,
    PurchaseBaseline baseline,
    GoalPlanRequest request,
  ) {
    final kind = toCore(request.kind);
    final template = goalTemplate(kind);
    final title = (request.title ?? template.title).trim();
    if (title.isEmpty || title.length > maxTitleLength) {
      throw ValidationException(
        message: 'The title must be 1 to $maxTitleLength characters long.',
      );
    }
    final GoalTarget target;
    try {
      target = request.targetMinor != null
          ? GoalTarget(targetMinor: request.targetMinor!, workings: const [])
          : goalTargetFromAnswers(
              kind,
              request.answers,
              essentialsMonthlyMinor: _essentials(baseline),
            );
    } on GoalInputException catch (error) {
      throw ValidationException(message: error.message);
    }
    if (target.targetMinor <= 0) {
      throw ValidationException(message: 'The target must be above zero.');
    }
    final today = EntityClock.today(entity);
    final int months;
    if (request.targetDate != null) {
      months = _monthsBetween(today, request.targetDate!);
    } else {
      months = request.months ?? template.defaultMonths;
    }
    if (months < 1 || months > maxMonths) {
      throw ValidationException(
        message: 'The goal must be 1 to $maxMonths months away.',
      );
    }
    final targetMonth = _addMonths(MonthKey.fromDate(today), months);
    final saved = request.savedMinor ?? 0;
    if (saved < 0) {
      throw ValidationException(message: 'Saved cannot be negative.');
    }
    final growth = request.growthBps ?? 0;
    if (growth < 0 || growth > 2000) {
      throw ValidationException(message: 'Growth must be 0% to 20% a year.');
    }
    return _Resolved(
      title: title,
      target: target,
      months: months,
      targetDate: MonthKey.toLastDate(targetMonth),
      savedMinor: saved,
      growthBps: growth,
    );
  }

  static int _addMonths(int month, int count) {
    var result = month;
    for (var i = 0; i < count; i++) {
      result = MonthKey.next(result);
    }
    return result;
  }

  static int _monthsBetween(DateTime from, DateTime to) =>
      (to.year - from.year) * 12 + to.month - from.month;

  static const String _spareNote =
      'Spare money is average income less spending and debt payments over '
      'the last three complete months.';
  static const String _trimNote =
      'Trims only touch spending not guessed to be a bill or need: up to a '
      'quarter, then up to a half, and a tenth of anything you enjoy.';
  static const String _flatNote =
      'Savings are assumed not to grow, so the monthly figure is what you '
      'put in.';
  static const String _illustrationNote =
      "Growth at 2%, 5% and 8% a year are illustrations at the FCA's "
      'projection rates, not a forecast. Investments can fall as well as '
      'rise, and you may get back less than you put in.';
  static const String _notAdviceNote =
      'This is general information, not a recommendation to invest or to '
      'choose any product. MoneyHelper explains what to check first, and an '
      'authorised financial adviser can recommend.';
  static const String _homeNote =
      'The target is the deposit and costs, not the mortgage. "What if I '
      'bought…" plans the mortgage and stamp duty.';

  static List<String> _assumptions(GoalKind kind, int growthBps) {
    final growth = growthBps == 0
        ? _flatNote
        : 'Savings are assumed to grow by ${growthBps / 100}% a year, '
              'compounded monthly. Real returns vary.';
    return [
      _spareNote,
      _trimNote,
      growth,
      if (kind == GoalKind.invest) ...[_illustrationNote, _notAdviceNote],
      if (kind == GoalKind.firstHome || kind == GoalKind.homeForFamily)
        _homeNote,
    ];
  }
}

final class _Resolved {
  const _Resolved({
    required this.title,
    required this.target,
    required this.months,
    required this.targetDate,
    required this.savedMinor,
    required this.growthBps,
  });

  final String title;
  final GoalTarget target;
  final int months;
  final DateTime targetDate;
  final int savedMinor;
  final int growthBps;
}

/// Finds the entity's "Goals" category, or makes it.
Future<Category> _goalsCategory(Session session, UuidValue entityId) async {
  final categories = await CategoryService.list(session, entityId: entityId);
  for (final category in categories) {
    if (category.name.toLowerCase() == GoalService.categoryName.toLowerCase()) {
      return category;
    }
  }
  return CategoryService.create(
    session,
    entityId: entityId,
    name: GoalService.categoryName,
  );
}
