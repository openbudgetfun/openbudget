import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/purchase/house_price_service.dart';
import 'package:openbudget_server/src/purchase/life_preference_service.dart';
import 'package:openbudget_server/src/purchase/purchase_baseline.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// Plans a home or a car against the entity's real money.
///
/// The arithmetic is `openbudget_core`'s purchase library; this service
/// fills it from the ledger, market data and the person's preferences, and
/// returns one view the app, the Money guide and MCP clients all read.
/// Callers check that the entity belongs to the caller first.
const String _typicalRateNote =
    'The deal rate is the market average for this deposit band, not a quote.';
const String _noTaxNote =
    'Property tax is left out: only England and Northern Ireland are covered '
    'so far.';
const String _runningCostsNote =
    'Running costs are upkeep of 1% of the price a year; add council tax, '
    'insurance and any service charge for a fuller picture.';
const String _rentBuyNote =
    'Rent against buy assumes rent rises 3% a year and savings earn 3.5%.';
const String _usedCarNote =
    "A used car loses 15% a year from the price paid; OpenBudget's "
    'assumption.';

abstract final class PurchasePlanService {
  static const int _defaultMonths = 60;
  static const int _maxMinor = 100000000000; // 1 billion in a 2-dp currency.

  static Future<HomePlanView> planHome(
    Session session,
    Entity entity,
    HomePlanRequest request,
  ) async {
    _checkMinor(request.priceMinor, 'priceMinor', min: 1);
    _checkMinor(request.depositMinor, 'depositMinor');
    if (request.depositMinor >= request.priceMinor) {
      throw ValidationException(
        message: 'depositMinor must be less than priceMinor.',
      );
    }
    _checkRange(request.termMonths, 'termMonths', 12, 480);
    _checkRange(request.initialMonths, 'initialMonths', 1, request.termMonths);
    final months = request.months ?? _defaultMonths;
    _checkRange(months, 'months', 12, 120);
    for (final rate in [request.initialRateBps, request.reversionRateBps]) {
      if (rate != null) _checkRange(rate, 'rate', 0, 3000);
    }
    if (request.growthBps != null) {
      _checkRange(request.growthBps!, 'growthBps', -2000, 2000);
    }

    final currency = entity.baseCurrencyCode;
    final base = await PurchaseBaselineReader.read(
      session,
      entity,
      cashOverrideMinor: request.cashMinor,
      takeHomeOverrideMinor: request.monthlyTakeHomeMinor,
      essentialEnvelopeIds: request.essentialEnvelopeIds ?? const [],
      flexibleEnvelopeIds: request.flexibleEnvelopeIds ?? const [],
    );

    final provisional = MortgageScenario(
      currencyCode: currency,
      priceMinor: request.priceMinor,
      depositMinor: request.depositMinor,
      termMonths: request.termMonths,
      initialRateBps: 0,
      initialMonths: request.initialMonths,
      reversionRateBps: 0,
    );
    var rateIsTypical = false;
    var initialRate = request.initialRateBps;
    if (initialRate == null) {
      final band = provisional.ltvBandBps ?? ltvBandEdgesBps.last;
      final typical =
          typicalMortgageRate(
            ltvBandBps: band,
            fixMonths: request.initialMonths <= 36 ? 24 : 60,
          ) ??
          typicalMortgageRate(ltvBandBps: 9000, fixMonths: 24)!;
      initialRate = typical.rateBps;
      rateIsTypical = true;
    }
    final reversionRate = request.reversionRateBps ?? initialRate + 150;

    final method = switch (request.repayment) {
      MortgageRepayment.repayment => RepaymentMethod.repayment,
      MortgageRepayment.interestOnly => RepaymentMethod.interestOnly,
      MortgageRepayment.partAndPart => RepaymentMethod.partAndPart,
    };
    final fee = request.productFeeMinor ?? 0;
    final feeOnLoan = request.feeAddedToLoan ?? false;
    final scenario = MortgageScenario(
      currencyCode: currency,
      priceMinor: request.priceMinor,
      depositMinor: request.depositMinor,
      termMonths: request.termMonths,
      initialRateBps: initialRate,
      initialMonths: request.initialMonths,
      reversionRateBps: reversionRate,
      method: method,
      interestOnlyMinor: request.interestOnlyMinor ?? 0,
      productFeeMinor: fee,
      feeAddedToLoan: feeOnLoan,
      monthlyOverpaymentMinor: request.monthlyOverpaymentMinor ?? 0,
    );
    final mortgage = MortgageResult.of(scenario);

    final buyer = switch (request.buyerType) {
      HomeBuyerType.firstTime => HomeBuyerKind.firstTime,
      HomeBuyerType.mover => HomeBuyerKind.mover,
      HomeBuyerType.additional => HomeBuyerKind.additional,
    };
    final tax = request.taxRegion == null || currency != 'GBP'
        ? null
        : propertyTax(
            region: request.taxRegion!,
            priceMinor: request.priceMinor,
            buyer: buyer,
            completion: EntityClock.today(entity),
          );
    final costs = BuyingCosts(
      propertyTaxMinor: tax?.taxMinor,
      legalFeesMinor: request.legalFeesMinor ?? 0,
      surveyMinor: request.surveyMinor ?? 0,
      brokerFeeMinor: request.brokerFeeMinor ?? 0,
      productFeeUpfrontMinor: feeOnLoan ? 0 : fee,
      movingMinor: request.movingMinor ?? 0,
    );
    final running =
        request.monthlyRunningCostsMinor ??
        OwnershipCosts.ruleOfThumb(request.priceMinor).monthlyMinor;
    final rent = request.monthlyRentMinor ?? base.monthlyRentMinor;

    HousePriceTrendView? trend;
    final notes = [...base.notes];
    if (request.marketRegion != null && request.growthBps == null) {
      try {
        trend = await HousePriceService.latest(request.marketRegion!);
      } on HousePriceUnavailableException catch (error) {
        notes.add('${error.message} Growth assumes 0% a year instead.');
      }
    }
    final trendBps = request.growthBps ?? trend?.annualChangeBps ?? 0;
    final growthCases = growthAroundTrend(trendBps);
    final expected = growthCases.firstWhere((g) => g.id == 'expected');

    final money = HouseholdMoney(
      currencyCode: currency,
      cashMinor: base.baseline.cashMinor,
      monthlyTakeHomeMinor: base.baseline.monthlyIncomeMinor,
      monthlyEssentialsMinor: base.essentialsMinor,
      monthlyOtherSpendingMinor: base.flexibleMinor,
      monthlyDebtPaymentsMinor: 0,
      monthlyHousingNowMinor: rent,
      grossAnnualIncomeMinor: request.grossAnnualIncomeMinor,
    );
    final readiness = assessHomeReadiness(
      mortgage: mortgage,
      money: money,
      buyingCostsMinor: costs.totalMinor,
      ownership: OwnershipCosts(maintenanceMinor: running),
    );

    var baseline = base.baseline;
    var replaces = base.rentLines;
    if (request.monthlyRentMinor != null) {
      // The rent given replaces whatever the envelopes said.
      baseline = Baseline(
        currencyCode: currency,
        cashMinor: baseline.cashMinor,
        monthlyIncomeMinor: baseline.monthlyIncomeMinor,
        spending: [
          for (final line in baseline.spending)
            if (!base.rentLines.contains(line.name)) line,
          SpendingLine(
            name: 'Rent',
            monthlyMinor: request.monthlyRentMinor!,
            essential: true,
          ),
        ],
        debts: baseline.debts,
        otherAssetsMinor: baseline.otherAssetsMinor,
      );
      replaces = const ['Rent'];
    }
    final whatIf = projectWhatIf(
      baseline: baseline,
      impact: PurchaseImpact.home(
        label: 'Home',
        mortgage: mortgage,
        growth: expected,
        buyingCostsMinor: costs.totalMinor,
        runningCostsMinor: running,
        months: months,
        replaces: replaces,
      ),
      months: months,
    );

    final growthViews = <GrowthCaseView>[];
    var expectedRentBuy = const <RentBuyYear>[];
    for (final growth in growthCases) {
      final years = equityByYear(mortgage, growth);
      final rentBuy = rent <= 0
          ? const <RentBuyYear>[]
          : compareRentAndBuy(
              mortgage: mortgage,
              growth: growth,
              upfrontCashMinor: readiness.upfrontCashMinor,
              monthlyRunningCostsMinor: running,
              monthlyRentMinor: rent,
              rentGrowthBps: 300,
              savingsRateBps: 350,
            );
      if (growth.id == 'expected') expectedRentBuy = rentBuy;
      growthViews.add(
        GrowthCaseView(
          id: growth.id,
          annualGrowthBps: growth.annualGrowthBps,
          years: [
            for (final y in years)
              EquityPointView(
                year: y.year,
                valueMinor: y.valueMinor,
                balanceMinor: y.balanceMinor,
                equityMinor: y.equityMinor,
              ),
          ],
          firstNegativeEquityYear: firstNegativeEquityYear(years),
          rentBuyBreakEvenYear: rentBuy.isEmpty ? null : breakEvenYear(rentBuy),
        ),
      );
    }
    if (rent <= 0) {
      notes.add('No rent was found, so rent against buy is left out.');
    }

    final assumptions = [
      ...homePlanAssumptions,
      if (rateIsTypical) _typicalRateNote,
      if (tax == null) _noTaxNote,
      if (request.monthlyRunningCostsMinor == null) _runningCostsNote,
      _rentBuyNote,
    ];

    return HomePlanView(
      currencyCode: currency,
      loanMinor: scenario.loanMinor,
      ltvBps: scenario.ltvBps,
      ltvBandBps: scenario.ltvBandBps,
      depositForLowerBandMinor: scenario.depositForNextBandMinor(),
      initialRateBps: initialRate,
      rateIsTypical: rateIsTypical,
      reversionRateBps: reversionRate,
      initialPaymentMinor: mortgage.initialPaymentMinor,
      reversionPaymentMinor: mortgage.reversionPaymentMinor,
      interestOnlyPaymentMinor: mortgage.interestOnlyPaymentMinor,
      totalInterestMinor: mortgage.totals.interestMinor,
      balanceAtEndMinor: mortgage.totals.balanceAtEndMinor,
      monthsToOwn: mortgage.monthsToOwn,
      propertyTaxMinor: tax?.taxMinor,
      propertyTaxRuleId: tax?.table.id,
      buyingCostsMinor: costs.totalMinor,
      upfrontCashMinor: readiness.upfrontCashMinor,
      monthlyOwningMinor: readiness.monthlyOwningMinor,
      stressedPaymentMinor: readiness.stressedPaymentMinor,
      loanToIncomeHundredths: readiness.loanToIncomeHundredths,
      checks: [
        for (final check in readiness.checks)
          PlanCheckView(
            id: check.id,
            status: check.status.name,
            actual: check.actualMinor,
            target: check.targetMinor,
            gapMinor: check.gapMinor,
          ),
      ],
      monthsUntilCashReady: readiness.monthsUntilCashReady,
      growthCases: growthViews,
      rentVsBuy: [
        for (final row in expectedRentBuy)
          RentBuyPointView(
            year: row.year,
            buyWealthMinor: row.buyWealthMinor,
            rentWealthMinor: row.rentWealthMinor,
          ),
      ],
      marketTrend: trend,
      whatIf: _whatIfView(whatIf, base, notes),
      assumptions: assumptions,
      sources: [
        for (final source in purchaseEvidence)
          if (source.id != 'leasing-depreciation-2026') _source(source),
      ],
      signposts: [
        for (final source in purchaseSignposts)
          if (!source.id.contains('pcp') && !source.id.endsWith('-hp'))
            _source(source),
      ],
      disclaimerKey: 'gb',
      rulesVerifiedOn: propertyTaxVerifiedOn,
    );
  }

  static Future<CarPlanView> planCar(
    Session session,
    Entity entity,
    CarPlanRequest request,
  ) async {
    if (request.options.isEmpty || request.options.length > 5) {
      throw ValidationException(message: 'Give one to five car options.');
    }
    _checkRange(request.horizonMonths, 'horizonMonths', 6, 180);
    final months = request.months ?? _defaultMonths;
    _checkRange(months, 'months', 12, 120);
    final whatIfIndex = request.whatIfOption ?? 0;
    _checkRange(whatIfIndex, 'whatIfOption', 0, request.options.length - 1);
    final reasonsIn = request.reasons ?? const [];
    if (reasonsIn.length > 12) {
      throw ValidationException(message: 'Give at most twelve reasons.');
    }

    final currency = entity.baseCurrencyCode;
    final running = CarRunningCosts(
      insuranceMinor: request.insuranceMinor ?? 0,
      fuelMinor: request.fuelMinor ?? 0,
      taxMinor: request.roadTaxMinor ?? 0,
      servicingMinor: request.servicingMinor ?? 0,
      parkingMinor: request.parkingMinor ?? 0,
    );
    final depreciation = request.used
        ? usedCarDepreciation
        : newCarDepreciation;

    final costs = <CarCostResult>[];
    for (final input in request.options) {
      _checkMinor(input.priceMinor, 'priceMinor', min: 1);
      final type = input.type;
      final term = input.termMonths ?? 0;
      if (type != CarFinanceType.cash) {
        _checkRange(term, 'termMonths', 6, 120);
      }
      if (input.aprBps != null) _checkRange(input.aprBps!, 'aprBps', 0, 5000);
      final option = CarFinanceOption(
        kind: switch (type) {
          CarFinanceType.cash => CarFinanceKind.cash,
          CarFinanceType.hirePurchase => CarFinanceKind.hirePurchase,
          CarFinanceType.personalLoan => CarFinanceKind.personalLoan,
          CarFinanceType.pcp => CarFinanceKind.pcp,
          CarFinanceType.lease => CarFinanceKind.lease,
        },
        priceMinor: input.priceMinor,
        depositMinor: input.depositMinor ?? 0,
        aprBps: input.aprBps ?? 0,
        termMonths: term,
        finalPaymentMinor: input.finalPaymentMinor ?? 0,
        monthlyRentalMinor: input.monthlyRentalMinor ?? 0,
        feesMinor: input.feesMinor ?? 0,
        pcpEnding: input.handBack ?? false ? PcpEnding.handBack : PcpEnding.buy,
      );
      if (option.depositMinor > option.priceMinor) {
        throw ValidationException(
          message: 'A deposit cannot exceed the price.',
        );
      }
      if (option.kind == CarFinanceKind.lease &&
          option.monthlyRentalMinor <= 0) {
        throw ValidationException(
          message: 'A lease needs monthlyRentalMinor.',
        );
      }
      costs.add(
        costCar(
          option: option,
          running: running,
          horizonMonths: request.horizonMonths,
          depreciation: depreciation,
        ),
      );
    }

    final preferences = await LifePreferenceService.core(session, entity.id!);
    final reasons = [
      for (final reason in reasonsIn)
        PurchaseReason(
          topic: LifePreferenceService.toCore(reason.topic),
          label: _clip(reason.label, 120),
          monthlyValueMinor: reason.monthlyValueMinor,
          importance: reason.importance?.clamp(0, maxImportance),
        ),
    ];
    final judgement = judgeCarValue(
      cost: costs[whatIfIndex],
      reasons: reasons,
      preferences: preferences,
      alternativeMonthlyCostMinor: request.alternativeMonthlyCostMinor,
    );

    final base = await PurchaseBaselineReader.read(
      session,
      entity,
      cashOverrideMinor: request.cashMinor,
      takeHomeOverrideMinor: request.monthlyTakeHomeMinor,
      essentialEnvelopeIds: request.essentialEnvelopeIds ?? const [],
      flexibleEnvelopeIds: request.flexibleEnvelopeIds ?? const [],
    );
    final chosen = request.options[whatIfIndex];
    final whatIf = projectWhatIf(
      baseline: base.baseline,
      impact: PurchaseImpact.car(
        label: chosen.label,
        cost: costs[whatIfIndex],
        months: months,
        replaces: request.replacesEnvelopes ?? const [],
      ),
      months: months,
    );

    final alternative = request.alternativeMonthlyCostMinor;
    return CarPlanView(
      currencyCode: currency,
      horizonMonths: request.horizonMonths,
      options: [
        for (var i = 0; i < costs.length; i++)
          CarOptionView(
            label: _clip(request.options[i].label, 60),
            type: request.options[i].type,
            owns: costs[i].option.owns,
            monthlyPaymentMinor: costs[i].monthlyPaymentMinor,
            upfrontMinor: costs[i].upfrontMinor,
            paymentsMinor: costs[i].paymentsMinor,
            finalPaymentMinor: costs[i].finalPaymentMinor,
            interestMinor: costs[i].interestMinor,
            runningMinor: costs[i].runningMinor,
            valueAtEndMinor: costs[i].valueAtEndMinor,
            balanceAtEndMinor: costs[i].balanceAtEndMinor,
            netCostMinor: costs[i].netCostMinor,
            netMonthlyCostMinor: costs[i].netMonthlyCostMinor,
            extraOverAlternativeMinor: alternative == null
                ? null
                : costs[i].netMonthlyCostMinor - alternative,
            valueByYear: [
              for (var m = 0; m < costs[i].monthlyValue.length; m += 12)
                costs[i].monthlyValue[m],
            ],
          ),
      ],
      reasons: [
        for (final weighed in judgement.reasons)
          WeighedReasonView(
            topic: LifePreferenceService.fromCore(weighed.reason.topic),
            label: weighed.reason.label,
            importance: weighed.importance,
            fromPreference: weighed.fromPreference,
            monthlyValueMinor: weighed.reason.monthlyValueMinor,
          ),
      ],
      alternativeMonthlyCostMinor: alternative,
      statedMonthlyValueMinor: judgement.statedMonthlyValueMinor,
      whatIfLabel: _clip(chosen.label, 60),
      whatIf: _whatIfView(whatIf, base, base.notes),
      assumptions: [
        ...carPlanAssumptions,
        if (request.used) _usedCarNote,
      ],
      sources: [
        for (final source in purchaseEvidence)
          if (source.id == 'leasing-depreciation-2026') _source(source),
      ],
      signposts: [
        for (final source in purchaseSignposts)
          if (source.id.contains('pcp') || source.id.endsWith('-hp'))
            _source(source),
      ],
      disclaimerKey: 'gb',
    );
  }

  static PurchaseWhatIfView _whatIfView(
    WhatIfResult result,
    PurchaseBaseline base,
    List<String> notes,
  ) {
    final other = result.baseline.otherAssetsMinor;
    return PurchaseWhatIfView(
      months: [
        for (var m = 0; m < result.withPurchase.length; m++)
          PlanMonthView(
            month: m,
            baselineCashMinor: result.withoutPurchase[m].cashMinor,
            scenarioCashMinor: result.withPurchase[m].cashMinor,
            baselineNetWorthMinor: result.withoutPurchase[m].netWorthMinor(
              other,
            ),
            scenarioNetWorthMinor: result.withPurchase[m].netWorthMinor(other),
            assetMinor: result.withPurchase[m].assetMinor,
            liabilityMinor: result.withPurchase[m].liabilityMinor,
          ),
      ],
      surplusNowMinor: result.monthlySurplusNowMinor,
      surplusAfterMinor: result.monthlySurplusAfterMinor,
      shortfallMinor: result.shortfallMinor,
      cuts: [
        for (final cut in result.cuts)
          PlanCutView(
            name: cut.line.name,
            envelopeId: base.envelopeIds[cut.line.name],
            monthlyMinor: cut.line.monthlyMinor,
            cutMinor: cut.cutMinor,
          ),
      ],
      cutsCoverShortfall: result.cutsCoverShortfall,
      incomeNeededMinor: result.incomeNeededAfterCutsMinor,
      firstMonthCashBelowZero: result.firstMonthCashBelowZero,
      baselineNotes: notes,
    );
  }

  static PlanSourceView _source(PurchaseSource source) =>
      PlanSourceView(id: source.id, title: source.title, url: source.url);

  static String _clip(String text, int max) {
    final trimmed = text.trim();
    return trimmed.length <= max ? trimmed : trimmed.substring(0, max);
  }

  static void _checkMinor(int value, String name, {int min = 0}) {
    if (value < min || value > _maxMinor) {
      throw ValidationException(message: '$name is out of range.');
    }
  }

  static void _checkRange(int value, String name, int min, int max) {
    if (value < min || value > max) {
      throw ValidationException(
        message: '$name must be between $min and $max.',
      );
    }
  }
}
