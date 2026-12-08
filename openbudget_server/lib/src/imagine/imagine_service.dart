import 'dart:convert';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/fx_rates/fx_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/goals/goal_service.dart';
import 'package:openbudget_server/src/purchase/purchase_baseline.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// Reference figures in the budget's currency, and what each conversion
/// used.
final class _Rates {
  _Rates(this.base, this.rates);

  final String base;
  final Map<String, FxQuoteView?> rates;
  final Set<String> used = {};

  int? convert(int amountMinor, String currencyCode) {
    if (currencyCode == base) return amountMinor;
    final quote = rates[currencyCode];
    final rate = quote == null ? null : ExactDecimal.tryParse(quote.rate);
    final from = exponentForCurrency(currencyCode);
    final to = exponentForCurrency(base);
    if (rate == null || from == null || to == null) return null;
    used.add(currencyCode);
    return convertMinorUnits(
      amountMinor: amountMinor,
      exchangeRate: rate,
      transactionExponent: from,
      functionalExponent: to,
    );
  }

  List<String> notes() => [
    for (final code in used.toList()..sort())
      if (rates[code] case final quote?) _note(code, quote),
  ];

  String _note(String code, FxQuoteView quote) {
    final date = quote.rateDate.toIso8601String().substring(0, 10);
    final stale = quote.isStale ? ", not today's rate" : '';
    return 'Figures in $code are converted at ${quote.rate} $base per $code '
        '(${quote.source.name}, $date$stale).';
  }
}

/// Imagined futures: ideas to start from, today's budget beside a
/// different one, and futures the person keeps to compare.
///
/// Every figure is arithmetic from `openbudget_core` on the entity's own
/// last three months. Pay figures are reported references with sources and
/// tax is an estimate with its assumptions. Callers check that the entity
/// belongs to the caller first.
abstract final class ImagineService {
  static const int maxScenarios = 30;
  static const int maxTitleLength = 80;
  static const int maxChanges = 12;
  static const int maxYears = 50;
  static const int maxMonths = 1200;

  /// Big enough for a city, small enough for every client.
  static const int maxAmountMinor = 1000000000000000;

  /// Every idea, with choices in the budget's currency.
  static Future<ImagineStartView> start(Session session, Entity entity) async {
    final baseline = await PurchaseBaselineReader.read(session, entity);
    final rates = await _rates(session, entity);
    final jobs = jobChoicesFor(entity.countryCode);
    return ImagineStartView(
      currencyCode: entity.baseCurrencyCode,
      countryCode: entity.countryCode,
      taxSupported: takeHomeCountries.contains(
        entity.countryCode.toUpperCase(),
      ),
      monthlyIncomeMinor: baseline.baseline.monthlyIncomeMinor,
      monthlySpendingMinor: baseline.baseline.monthlySpendingMinor,
      cashMinor: baseline.baseline.cashMinor,
      ideas: [
        for (final idea in imagineIdeas)
          if (idea.id != 'dreamJob' || jobs.isNotEmpty)
            ImagineIdeaView(
              id: idea.id,
              title: idea.title,
              question: idea.question,
              inputs: [
                for (final input in idea.inputs)
                  ImagineInputView(
                    id: input.id,
                    label: input.label,
                    kind: input.kind.name,
                    defaultValue: input.defaultValue,
                    hint: input.hint,
                    choices: [
                      for (final choice
                          in idea.id == 'dreamJob' && input.id == 'job'
                              ? jobs
                              : input.choices)
                        _choiceView(choice, rates),
                    ],
                  ),
              ],
              sourceIds: _sourceIds(idea, jobs),
              caution: idea.caution,
            ),
      ],
      sources: _sources(),
      disclaimerKey: GoalService.disclaimerKey(entity),
    );
  }

  /// Today beside the future [request] imagines.
  static Future<ImaginedFutureView> imagine(
    Session session,
    Entity entity,
    ImagineRequest request,
  ) async {
    final baseline = await PurchaseBaselineReader.read(session, entity);
    final rates = await _rates(session, entity);
    final (title, changes) = _resolve(entity, request, rates);
    final future = imagineFuture(
      ImaginedFutureInput(
        baseline: baseline.baseline,
        countryCode: entity.countryCode,
        taxYear: taxYearFor(entity),
        changes: [for (final change in changes) _toCore(change)],
        currentGrossAnnualMinor: request.currentGrossAnnualMinor,
        work: _work(request.work ?? ImagineWorkKind.employed),
        years: request.years ?? 10,
        growthBps: request.growthBps ?? 0,
        scottish: request.scottish ?? false,
      ),
    );
    return ImaginedFutureView(
      title: title,
      ideaId: request.ideaId,
      currencyCode: entity.baseCurrencyCode,
      countryCode: entity.countryCode,
      changes: changes,
      todayGrossAnnualMinor: future.todayGrossAnnualMinor,
      grossEstimated: future.grossEstimated,
      takeHomeToday: takeHomeView(future.takeHomeToday),
      takeHomeImagined: takeHomeView(future.takeHomeImagined),
      budgetMonth: future.budgetMonth,
      budget: [
        for (final line in future.budget)
          ImaginedBudgetLineView(
            section: line.section.name,
            label: line.label,
            todayMinor: line.todayMinor,
            imaginedMinor: line.imaginedMinor,
          ),
      ],
      years: [
        for (final year in future.years)
          ImaginedYearView(
            year: year.year,
            todayCashMinor: year.todayCashMinor,
            imaginedCashMinor: year.imaginedCashMinor,
            todayNetWorthMinor: year.todayNetWorthMinor,
            imaginedNetWorthMinor: year.imaginedNetWorthMinor,
          ),
      ],
      bigCosts: [
        for (final outcome in future.bigCosts)
          BigCostOutcomeView(
            label: outcome.change.label,
            amountMinor: outcome.change.amountMinor,
            targetMonths: outcome.targetMonths,
            monthOnTodaysPath: outcome.monthOnTodaysPath,
            monthOnImaginedPath: outcome.monthOnImaginedPath,
            monthlySavingNeededMinor: outcome.monthlySavingNeededMinor,
            grossAnnualNeededMinor: outcome.grossAnnualNeededMinor,
          ),
      ],
      bufferMinor: future.bufferMinor,
      firstMonthCashBelowZero: future.firstMonthCashBelowZero,
      notes: [...baseline.notes, ...future.notes, ...rates.notes()],
      sources: _sources(switch (imagineIdeasById[request.ideaId]) {
        final idea? => _sourceIds(idea, jobChoicesFor(entity.countryCode)),
        null => const <String>[],
      }),
      disclaimerKey: GoalService.disclaimerKey(entity),
    );
  }

  /// Take-home pay on [grossAnnualMinor] in the entity's country.
  static TakeHomeView takeHome(
    Entity entity,
    int grossAnnualMinor, {
    ImagineWorkKind work = ImagineWorkKind.employed,
    bool scottish = false,
  }) {
    _amount(grossAnnualMinor, 'Pay');
    return takeHomeView(
      estimateTakeHome(
        countryCode: entity.countryCode,
        grossAnnualMinor: grossAnnualMinor,
        taxYear: taxYearFor(entity),
        work: _work(work),
        scottish: scottish,
      ),
    );
  }

  static Future<List<ImaginedScenario>> list(
    Session session,
    Entity entity,
  ) => ImaginedScenario.db.find(
    session,
    where: (t) => t.entityId.equals(entity.id),
    orderBy: (t) => t.updatedAt.desc(),
  );

  /// Keeps the future [request] imagines, or changes [id].
  static Future<ImaginedScenario> save(
    Session session,
    Entity entity,
    ImagineRequest request, {
    UuidValue? id,
  }) async {
    final view = await imagine(session, entity, request);
    int line(String section) => view.budget
        .where((l) => l.section == section)
        .fold(0, (sum, l) => sum + l.imaginedMinor);
    final now = DateTime.now().toUtc();
    final stored = ImagineRequest(
      title: view.title,
      ideaId: request.ideaId,
      answers: request.answers,
      changes: request.changes,
      currentGrossAnnualMinor: request.currentGrossAnnualMinor,
      work: request.work,
      years: request.years,
      growthBps: request.growthBps,
      scottish: request.scottish,
    );
    if (id != null) {
      final existing = await _owned(session, entity, id);
      return ImaginedScenario.db.updateRow(
        session,
        existing.copyWith(
          title: view.title,
          ideaId: request.ideaId,
          requestJson: jsonEncode(stored.toJson()),
          takeHomeMonthlyMinor: line('takeHome'),
          leftOverMonthlyMinor: line('leftOver'),
          currencyCode: entity.baseCurrencyCode,
          updatedAt: now,
        ),
      );
    }
    final count = await ImaginedScenario.db.count(
      session,
      where: (t) => t.entityId.equals(entity.id),
    );
    if (count >= maxScenarios) {
      throw ValidationException(
        message: 'A budget keeps at most $maxScenarios imagined futures.',
      );
    }
    return ImaginedScenario.db.insertRow(
      session,
      ImaginedScenario(
        entityId: entity.id!,
        title: view.title,
        ideaId: request.ideaId,
        requestJson: jsonEncode(stored.toJson()),
        takeHomeMonthlyMinor: line('takeHome'),
        leftOverMonthlyMinor: line('leftOver'),
        currencyCode: entity.baseCurrencyCode,
        createdAt: now,
        updatedAt: now,
      ),
    );
  }

  static Future<void> delete(
    Session session,
    Entity entity,
    UuidValue id,
  ) async {
    final existing = await _owned(session, entity, id);
    await ImaginedScenario.db.deleteRow(session, existing);
  }

  /// The request a kept future was made from.
  static ImagineRequest requestOf(ImaginedScenario scenario) =>
      ImagineRequest.fromJson(
        jsonDecode(scenario.requestJson) as Map<String, dynamic>,
      );

  /// The calendar year the entity's current tax year starts in. The UK's
  /// starts on 6 April.
  static int taxYearFor(Entity entity) {
    final today = EntityClock.today(entity);
    if (entity.countryCode.toUpperCase() == 'GB' &&
        (today.month < 4 || (today.month == 4 && today.day < 6))) {
      return today.year - 1;
    }
    return today.year;
  }

  static TakeHomeView takeHomeView(TakeHome take) => TakeHomeView(
    countryCode: take.countryCode,
    work: ImagineWorkKind.values.byName(take.work.name),
    taxYearLabel: take.taxYearLabel,
    grossAnnualMinor: take.grossAnnualMinor,
    lines: [
      for (final line in take.lines)
        TakeHomeLineView(
          label: line.label,
          kind: line.kind.name,
          annualMinor: line.annualMinor,
        ),
    ],
    taxMinor: take.taxMinor,
    contributionsMinor: take.contributionsMinor,
    netAnnualMinor: take.netAnnualMinor,
    netMonthlyMinor: take.netMonthlyMinor,
    effectiveRateBps: take.effectiveRateBps,
    marginalRateBps: take.marginalRateBps,
    supported: take.supported,
    notes: take.notes,
    sourceUrls: take.sourceUrls,
  );

  static Future<ImaginedScenario> _owned(
    Session session,
    Entity entity,
    UuidValue id,
  ) async {
    final row = await ImaginedScenario.db.findById(session, id);
    if (row == null || row.entityId != entity.id) {
      throw NotFoundException(message: 'That imagined future was not found.');
    }
    return row;
  }

  static WorkKind _work(ImagineWorkKind work) =>
      WorkKind.values.byName(work.name);

  static ImaginedChange _toCore(ImaginedChangeInput input) => ImaginedChange(
    kind: ImaginedChangeKind.values.byName(input.kind.name),
    label: input.label,
    amountMinor: input.amountMinor,
    bps: input.bps,
    startMonth: input.startMonth,
    months: input.months,
    work: _work(input.work),
    essential: input.essential,
    keepsValue: input.keepsValue,
  );

  static ImaginedChangeInput _fromCore(ImaginedChange change) =>
      ImaginedChangeInput(
        kind: ImagineChangeKind.values.byName(change.kind.name),
        label: change.label,
        amountMinor: change.amountMinor,
        bps: change.bps,
        startMonth: change.startMonth,
        months: change.months,
        work: ImagineWorkKind.values.byName(change.work.name),
        essential: change.essential,
        keepsValue: change.keepsValue,
      );

  static void _amount(int value, String what) {
    if (value < 0 || value > maxAmountMinor) {
      throw ValidationException(
        message: '$what must be between 0 and $maxAmountMinor minor units.',
      );
    }
  }

  static (String, List<ImaginedChangeInput>) _resolve(
    Entity entity,
    ImagineRequest request,
    _Rates rates,
  ) {
    final changes = <ImaginedChangeInput>[];
    String? fallbackTitle;
    final ideaId = request.ideaId;
    if (ideaId != null) {
      final idea = imagineIdeasById[ideaId];
      if (idea == null) {
        throw ValidationException(message: 'There is no idea "$ideaId".');
      }
      fallbackTitle = idea.question;
      try {
        changes.addAll(
          changesForIdea(
            idea,
            request.answers,
            convert: rates.convert,
            jobChoices: jobChoicesFor(entity.countryCode),
          ).map(_fromCore),
        );
      } on ImagineIdeaException catch (error) {
        throw ValidationException(message: error.message);
      }
    }
    changes.addAll(request.changes);
    if (changes.isEmpty) {
      throw ValidationException(
        message: 'Pick an idea or add at least one change to imagine.',
      );
    }
    if (changes.length > maxChanges) {
      throw ValidationException(
        message: 'An imagined future has at most $maxChanges changes.',
      );
    }
    for (final change in changes) {
      final label = change.label.trim();
      if (label.isEmpty || label.length > maxTitleLength) {
        throw ValidationException(
          message: 'Each change needs a name of 1 to $maxTitleLength letters.',
        );
      }
      _amount(change.amountMinor, change.label);
      if (change.bps < -10000 || change.bps > 1000000) {
        throw ValidationException(
          message: 'A percentage must be between -100% and 10,000%.',
        );
      }
      final months = change.months;
      if (change.startMonth < 0 ||
          change.startMonth > maxMonths ||
          (months != null && (months < 1 || months > maxMonths))) {
        throw ValidationException(
          message: 'Months must be between 1 and $maxMonths.',
        );
      }
    }
    final years = request.years;
    if (years != null && (years < 1 || years > maxYears)) {
      throw ValidationException(
        message: 'Imagine between 1 and $maxYears years ahead.',
      );
    }
    final growth = request.growthBps;
    if (growth != null && (growth < 0 || growth > 2000)) {
      throw ValidationException(
        message: 'Growth must be between 0% and 20% a year.',
      );
    }
    final gross = request.currentGrossAnnualMinor;
    if (gross != null) _amount(gross, "Today's pay");
    final title = (request.title ?? fallbackTitle ?? changes.first.label)
        .trim();
    if (title.isEmpty || title.length > maxTitleLength) {
      throw ValidationException(
        message: 'The title must be 1 to $maxTitleLength characters long.',
      );
    }
    return (title, changes);
  }

  static Future<_Rates> _rates(Session session, Entity entity) async {
    final base = entity.baseCurrencyCode;
    final codes = <String>{
      for (final idea in imagineIdeas)
        for (final input in idea.inputs)
          for (final choice in input.choices) ?choice.currencyCode,
      for (final choice in jobChoicesFor(entity.countryCode))
        ?choice.currencyCode,
      'USD',
    }..remove(base);
    final today = EntityClock.today(entity);
    final rates = <String, FxQuoteView?>{};
    for (final code in codes) {
      try {
        rates[code] = await FxService.rateOn(session, code, base, today);
      } on Exception {
        rates[code] = null;
      }
    }
    return _Rates(base, rates);
  }

  static ImagineChoiceView _choiceView(ImagineChoice choice, _Rates rates) {
    final code = choice.currencyCode;
    return ImagineChoiceView(
      id: choice.id,
      label: choice.label,
      amountMinor: code == null
          ? null
          : rates.convert(choice.amountMinor, code),
      referenceMinor: code == null ? null : choice.amountMinor,
      referenceCurrencyCode: code,
      sourceId: choice.sourceId,
    );
  }

  static List<String> _sourceIds(ImagineIdea idea, List<ImagineChoice> jobs) =>
      idea.id == 'dreamJob'
      ? {for (final job in jobs) ?job.sourceId}.toList()
      : idea.sourceIds;

  /// The sources behind [ids], or every source when null.
  static List<ImagineSourceView> _sources([Iterable<String>? ids]) {
    final wanted = ids?.toSet();
    return [
      for (final source in imagineSources.values)
        if (wanted == null || wanted.contains(source.id))
          ImagineSourceView(
            id: source.id,
            title: source.title,
            url: source.url,
            grade: source.grade.name,
            checkedOn: imagineSourcesCheckedOn,
          ),
      for (final source in goalSources.values)
        if (wanted == null || wanted.contains(source.id))
          ImagineSourceView(
            id: source.id,
            title: source.title,
            url: source.url,
            grade: source.grade.name,
            checkedOn: source.checkedOn,
          ),
    ];
  }
}
