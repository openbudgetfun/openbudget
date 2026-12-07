import 'package:openbudget_core/openbudget_core.dart';
import 'package:test/test.dart';

MortgageScenario _scenario({
  int price = 25000000,
  int deposit = 1250000,
  RepaymentMethod method = RepaymentMethod.repayment,
  int rate = 450,
  int reversion = 450,
  int overpayment = 0,
}) => MortgageScenario(
  currencyCode: 'GBP',
  priceMinor: price,
  depositMinor: deposit,
  termMonths: 300,
  initialRateBps: rate,
  initialMonths: 24,
  reversionRateBps: reversion,
  method: method,
  monthlyOverpaymentMinor: overpayment,
);

void main() {
  group('amortisation', () {
    test('level payment matches the annuity formula to the penny', () {
      // £200,000 over 25 years at 4.5%: £1,111.66 a month.
      expect(
        levelPaymentMinor(
          principalMinor: 20000000,
          annualRateBps: 450,
          months: 300,
        ),
        111166,
      );
    });

    test('a repayment schedule ends at exactly zero', () {
      final schedule = amortise(
        const LoanTerms(
          principalMinor: 20000000,
          termMonths: 300,
          rates: [RatePeriod(annualRateBps: 450)],
        ),
      );
      expect(schedule, hasLength(300));
      expect(schedule.last.balanceMinor, 0);
      final repaid = schedule.fold(0, (sum, row) => sum + row.capitalMinor);
      expect(repaid, 20000000);
    });

    test('interest-only keeps the whole capital owed', () {
      final schedule = amortise(
        const LoanTerms(
          principalMinor: 20000000,
          termMonths: 300,
          rates: [RatePeriod(annualRateBps: 450)],
          method: RepaymentMethod.interestOnly,
        ),
      );
      expect(schedule.first.paymentMinor, 75000);
      expect(schedule.last.balanceMinor, 20000000);
      expect(LoanTotals.of(schedule).interestMinor, 75000 * 300);
    });

    test('part-and-part repays only the repayment share', () {
      final schedule = amortise(
        const LoanTerms(
          principalMinor: 20000000,
          termMonths: 300,
          rates: [RatePeriod(annualRateBps: 450)],
          method: RepaymentMethod.partAndPart,
          interestOnlyMinor: 5000000,
        ),
      );
      expect(schedule.last.balanceMinor, 5000000);
    });

    test('a rate change recalculates the payment over the months left', () {
      final schedule = amortise(
        const LoanTerms(
          principalMinor: 20000000,
          termMonths: 300,
          rates: [
            RatePeriod(annualRateBps: 450, months: 24),
            RatePeriod(annualRateBps: 749),
          ],
        ),
      );
      expect(schedule[23].annualRateBps, 450);
      expect(schedule[24].annualRateBps, 749);
      expect(schedule[24].paymentMinor, greaterThan(schedule[23].paymentMinor));
      expect(schedule.last.balanceMinor, 0);
    });

    test('overpayments shorten the term and save interest', () {
      const base = LoanTerms(
        principalMinor: 20000000,
        termMonths: 300,
        rates: [RatePeriod(annualRateBps: 450)],
      );
      const over = LoanTerms(
        principalMinor: 20000000,
        termMonths: 300,
        rates: [RatePeriod(annualRateBps: 450)],
        monthlyOverpaymentMinor: 20000,
      );
      final plain = LoanTotals.of(amortise(base));
      final faster = LoanTotals.of(amortise(over));
      expect(faster.months, lessThan(plain.months));
      expect(faster.interestMinor, lessThan(plain.interestMinor));
      expect(faster.balanceAtEndMinor, 0);
    });

    test('a balloon is still owed after the last payment', () {
      final schedule = amortise(
        const LoanTerms(
          principalMinor: 1800000,
          termMonths: 48,
          rates: [RatePeriod(annualRateBps: 990)],
          balloonMinor: 800000,
        ),
      );
      // (P - B/g) r g / (g - 1) with P £18,000, B £8,000, 9.9% over 48.
      expect(schedule.first.paymentMinor, 31915);
      expect(schedule.last.balanceMinor, 800000);
    });
  });

  group('mortgage', () {
    test('a 5% deposit sits in the 95% band', () {
      final scenario = _scenario();
      expect(scenario.loanMinor, 23750000);
      expect(scenario.ltvBps, 9500);
      expect(scenario.ltvBandBps, 9500);
      expect(scenario.depositForNextBandMinor(), 2500000);
    });

    test('a penny short of 5% is above every band', () {
      final scenario = _scenario(deposit: 1249999);
      expect(scenario.ltvBps, 9501);
      expect(scenario.ltvBandBps, isNull);
      expect(scenario.depositForNextBandMinor(), 1250000);
    });

    test('a repayment mortgage is owned at the end of the term', () {
      final result = MortgageResult.of(_scenario());
      expect(result.monthsToOwn, 300);
      expect(result.totals.balanceAtEndMinor, 0);
      expect(
        result.initialPaymentMinor,
        greaterThan(result.interestOnlyPaymentMinor),
      );
    });

    test('an interest-only mortgage is never owned without another plan', () {
      final result = MortgageResult.of(
        _scenario(method: RepaymentMethod.interestOnly),
      );
      expect(result.monthsToOwn, isNull);
      expect(result.totals.balanceAtEndMinor, 23750000);
    });

    test('the payment after the deal shows the reversion rate', () {
      final result = MortgageResult.of(_scenario(rate: 637, reversion: 749));
      expect(result.reversionPaymentMinor, isNotNull);
      expect(
        result.reversionPaymentMinor,
        greaterThan(result.initialPaymentMinor),
      );
    });
  });

  group('stamp duty (England and Northern Ireland)', () {
    final completion = DateTime.utc(2027, 1, 15);

    int? tax(int price, HomeBuyerKind buyer) => propertyTax(
      region: 'GB-ENG',
      priceMinor: price,
      buyer: buyer,
      completion: completion,
    )?.taxMinor;

    test('first-time buyers pay nothing up to £300,000', () {
      expect(tax(30000000, HomeBuyerKind.firstTime), 0);
    });

    test('first-time buyers pay 5% from £300,001 to £500,000', () {
      expect(tax(40000000, HomeBuyerKind.firstTime), 500000);
    });

    test('relief is lost entirely above £500,000', () {
      final result = propertyTax(
        region: 'GB-ENG',
        priceMinor: 51000000,
        buyer: HomeBuyerKind.firstTime,
        completion: completion,
      )!;
      // 2% of £125,000 + 5% of £260,000.
      expect(result.taxMinor, 1550000);
      expect(result.firstTimeReliefLostAbovePrice, isTrue);
    });

    test('movers pay the standard bands', () {
      expect(tax(29500000, HomeBuyerKind.mover), 475000);
    });

    test('a second home adds 5% to every band', () {
      expect(tax(29500000, HomeBuyerKind.additional), 475000 + 1475000);
    });

    test('Scotland and Wales are not guessed', () {
      expect(
        propertyTax(
          region: 'GB-SCT',
          priceMinor: 20000000,
          buyer: HomeBuyerKind.firstTime,
          completion: completion,
        ),
        isNull,
      );
    });
  });

  group('home value and equity', () {
    test('growth compounds to the yearly rate', () {
      expect(valueAfterMonths(25000000, 300, 12), 25750000);
      expect(valueAfterMonths(25000000, -500, 12), 23750000);
      expect(valueAfterMonths(25000000, 0, 120), 25000000);
    });

    test('scenarios spread around a clamped trend', () {
      final cases = growthAroundTrend(1200);
      expect(cases.map((c) => c.annualGrowthBps), [400, 800, 1100]);
    });

    test('a falling market can put a 95% mortgage in negative equity', () {
      final mortgage = MortgageResult.of(_scenario());
      final falling = equityByYear(
        mortgage,
        const GrowthScenario(id: 'low', annualGrowthBps: -500),
        years: 5,
      );
      expect(falling.first.equityMinor, 1250000);
      expect(firstNegativeEquityYear(falling), 2);
      final rising = equityByYear(
        mortgage,
        const GrowthScenario(id: 'high', annualGrowthBps: 300),
        years: 5,
      );
      expect(firstNegativeEquityYear(rising), isNull);
      expect(rising.last.equityMinor, greaterThan(rising.first.equityMinor));
    });
  });

  group('readiness', () {
    const money = HouseholdMoney(
      currencyCode: 'GBP',
      cashMinor: 4800000,
      monthlyTakeHomeMinor: 350000,
      monthlyEssentialsMinor: 60000,
      monthlyOtherSpendingMinor: 50000,
      monthlyDebtPaymentsMinor: 20000,
      monthlyHousingNowMinor: 120000,
      grossAnnualIncomeMinor: 6000000,
    );

    test('checks each condition and names the gaps', () {
      final mortgage = MortgageResult.of(_scenario(rate: 637));
      final readiness = assessHomeReadiness(
        mortgage: mortgage,
        money: money,
        buyingCostsMinor: 250000,
        ownership: const OwnershipCosts(councilTaxMinor: 15000),
      );
      final byId = {for (final c in readiness.checks) c.id: c};
      expect(readiness.upfrontCashMinor, 1500000);
      expect(byId['cash-for-upfront']!.status, CheckStatus.met);
      // £237,500 against £60,000 gross is 3.96 times.
      expect(readiness.loanToIncomeHundredths, 396);
      expect(byId['loan-to-income']!.status, CheckStatus.met);
      expect(byId['deposit-band']!.status, CheckStatus.met);
      expect(
        readiness.monthlySurplusAfterMinor,
        money.monthlySurplusMinor + 120000 - readiness.monthlyOwningMinor,
      );
      expect(
        readiness.stressedPaymentMinor,
        greaterThan(mortgage.initialPaymentMinor),
      );
    });

    test('says how many months of saving until the cash is ready', () {
      const short = HouseholdMoney(
        currencyCode: 'GBP',
        cashMinor: 500000,
        monthlyTakeHomeMinor: 350000,
        monthlyEssentialsMinor: 60000,
        monthlyOtherSpendingMinor: 50000,
        monthlyDebtPaymentsMinor: 20000,
        monthlyHousingNowMinor: 120000,
      );
      final readiness = assessHomeReadiness(
        mortgage: MortgageResult.of(_scenario()),
        money: short,
        buyingCostsMinor: 250000,
        ownership: const OwnershipCosts(),
      );
      final cash = readiness.checks.firstWhere(
        (c) => c.id == 'cash-for-upfront',
      );
      expect(cash.status, CheckStatus.notMet);
      expect(cash.gapMinor, 1500000 - 500000);
      final needed =
          readiness.upfrontCashMinor + readiness.bufferTargetMinor - 500000;
      expect(
        readiness.monthsUntilCashReady,
        (needed + 100000 - 1) ~/ 100000,
      );
      expect(
        readiness.checks.firstWhere((c) => c.id == 'loan-to-income').status,
        CheckStatus.unknown,
      );
    });

    test('flags high loan-to-income lending', () {
      const low = HouseholdMoney(
        currencyCode: 'GBP',
        cashMinor: 4800000,
        monthlyTakeHomeMinor: 200000,
        monthlyEssentialsMinor: 60000,
        monthlyOtherSpendingMinor: 20000,
        monthlyDebtPaymentsMinor: 0,
        monthlyHousingNowMinor: 90000,
        grossAnnualIncomeMinor: 3000000,
      );
      final readiness = assessHomeReadiness(
        mortgage: MortgageResult.of(_scenario()),
        money: low,
        buyingCostsMinor: 0,
        ownership: const OwnershipCosts(),
      );
      final lti = readiness.checks.firstWhere((c) => c.id == 'loan-to-income');
      expect(lti.actualMinor, 792);
      expect(lti.status, CheckStatus.notMet);
    });
  });

  group('rent or buy', () {
    test('compares wealth each year and finds a break-even year', () {
      final mortgage = MortgageResult.of(_scenario());
      final rows = compareRentAndBuy(
        mortgage: mortgage,
        growth: const GrowthScenario(id: 'expected', annualGrowthBps: 300),
        upfrontCashMinor: 1500000,
        monthlyRunningCostsMinor: 30000,
        monthlyRentMinor: 130000,
        rentGrowthBps: 300,
        savingsRateBps: 350,
      );
      expect(rows, hasLength(10));
      expect(rows.first.year, 1);
      final year = breakEvenYear(rows);
      expect(year, isNotNull);
      expect(rows.last.differenceMinor, greaterThan(0));
    });

    test('a falling market can mean buying never catches up', () {
      final mortgage = MortgageResult.of(_scenario(rate: 637));
      final rows = compareRentAndBuy(
        mortgage: mortgage,
        growth: const GrowthScenario(id: 'low', annualGrowthBps: -300),
        upfrontCashMinor: 1500000,
        monthlyRunningCostsMinor: 30000,
        monthlyRentMinor: 90000,
        rentGrowthBps: 0,
        savingsRateBps: 400,
      );
      expect(breakEvenYear(rows), isNull);
    });
  });

  group('cars', () {
    const running = CarRunningCosts(insuranceMinor: 6000, fuelMinor: 10000);

    test('cash costs the price less what the car is still worth', () {
      final cost = costCar(
        option: const CarFinanceOption(
          kind: CarFinanceKind.cash,
          priceMinor: 2000000,
        ),
        running: running,
        horizonMonths: 12,
      );
      expect(cost.upfrontMinor, 2000000);
      expect(cost.valueAtEndMinor, 2000000 - 534000);
      expect(cost.netCostMinor, 534000 + 16000 * 12);
    });

    test('a PCP shows its payment and final payment', () {
      final cost = costCar(
        option: const CarFinanceOption(
          kind: CarFinanceKind.pcp,
          priceMinor: 2000000,
          depositMinor: 200000,
          aprBps: 990,
          termMonths: 48,
          finalPaymentMinor: 800000,
        ),
        running: running,
        horizonMonths: 48,
      );
      expect(cost.monthlyPaymentMinor, 31915);
      expect(cost.finalPaymentMinor, 800000);
      expect(cost.balanceAtEndMinor, 0);
      expect(cost.valueAtEndMinor, greaterThan(0));
    });

    test('a PCP handed back leaves nothing owned', () {
      final cost = costCar(
        option: const CarFinanceOption(
          kind: CarFinanceKind.pcp,
          priceMinor: 2000000,
          depositMinor: 200000,
          aprBps: 990,
          termMonths: 48,
          finalPaymentMinor: 800000,
          pcpEnding: PcpEnding.handBack,
        ),
        running: running,
        horizonMonths: 48,
      );
      expect(cost.finalPaymentMinor, 0);
      expect(cost.valueAtEndMinor, 0);
      expect(cost.monthlyValue.last, 0);
    });

    test('a lease is never an asset', () {
      final cost = costCar(
        option: const CarFinanceOption(
          kind: CarFinanceKind.lease,
          priceMinor: 2000000,
          depositMinor: 150000,
          termMonths: 36,
          monthlyRentalMinor: 25000,
        ),
        running: running,
        horizonMonths: 36,
      );
      expect(cost.monthlyValue.every((v) => v == 0), isTrue);
      expect(cost.netCostMinor, 150000 + 25000 * 36 + 16000 * 36);
    });

    test('hire purchase owes less each month and nothing at the end', () {
      final cost = costCar(
        option: const CarFinanceOption(
          kind: CarFinanceKind.hirePurchase,
          priceMinor: 2000000,
          depositMinor: 200000,
          aprBps: 990,
          termMonths: 48,
        ),
        running: running,
        horizonMonths: 24,
      );
      expect(cost.monthlyPaymentMinor, 45566);
      expect(cost.balanceAtEndMinor, greaterThan(0));
      expect(cost.monthlyBalance.first, 1800000);
    });

    test("judges value against the person's reasons and preferences", () {
      final cost = costCar(
        option: const CarFinanceOption(
          kind: CarFinanceKind.cash,
          priceMinor: 1200000,
        ),
        running: running,
        horizonMonths: 36,
        depreciation: usedCarDepreciation,
      );
      final judgement = judgeCarValue(
        cost: cost,
        reasons: const [
          PurchaseReason(
            topic: PreferenceTopic.travel,
            label: 'Client visits outside the city',
            monthlyValueMinor: 25000,
          ),
          PurchaseReason(
            topic: PreferenceTopic.enjoyment,
            label: 'Weekend drives',
          ),
          PurchaseReason(
            topic: PreferenceTopic.family,
            label: 'Visiting my parents',
            importance: 3,
          ),
        ],
        preferences: const [
          StatedPreference(
            topic: PreferenceTopic.enjoyment,
            statement: 'Driving gives me energy for the week',
            importance: 5,
          ),
        ],
        alternativeMonthlyCostMinor: 15000,
      );
      expect(judgement.reasons.first.reason.label, 'Weekend drives');
      expect(judgement.reasons.first.fromPreference, isTrue);
      expect(judgement.strongReasons, hasLength(1));
      expect(judgement.statedMonthlyValueMinor, 25000);
      expect(
        judgement.extraOverAlternativeMinor,
        cost.netMonthlyCostMinor - 15000,
      );
      expect(
        judgement.valueOverExtraMinor,
        25000 - judgement.extraOverAlternativeMinor!,
      );
    });
  });

  group('what if', () {
    const baseline = Baseline(
      currencyCode: 'GBP',
      cashMinor: 4800000,
      monthlyIncomeMinor: 300000,
      spending: [
        SpendingLine(name: 'Rent', monthlyMinor: 110000, essential: true),
        SpendingLine(name: 'Groceries', monthlyMinor: 40000, essential: true),
        SpendingLine(name: 'Eating out', monthlyMinor: 30000, essential: false),
        SpendingLine(name: 'Holidays', monthlyMinor: 20000, essential: false),
        SpendingLine(name: 'Gym', monthlyMinor: 5000, essential: false),
      ],
      debts: [
        BaselineDebt(
          name: 'Card',
          balanceMinor: 100000,
          monthlyPaymentMinor: 20000,
        ),
      ],
    );

    test('a purchase that fits leaves no cuts', () {
      final impact = PurchaseImpact(
        label: 'Small car',
        upfrontCashMinor: 500000,
        monthlyCostMinor: List.filled(24, 30000),
        assetValueMinor: List.filled(25, 400000),
        liabilityMinor: List.filled(25, 0),
      );
      final result = projectWhatIf(
        baseline: baseline,
        impact: impact,
        months: 24,
      );
      expect(result.monthlySurplusNowMinor, 300000 - 205000 - 20000);
      expect(result.shortfallMinor, 0);
      expect(result.cuts, isEmpty);
      expect(result.withPurchase.first.cashMinor, 4300000);
      expect(result.withoutPurchase, hasLength(25));
    });

    test('a purchase that does not fit lists cuts, largest first', () {
      final impact = PurchaseImpact(
        label: 'Home',
        upfrontCashMinor: 1500000,
        monthlyCostMinor: List.filled(24, 230000),
        assetValueMinor: List.filled(25, 25000000),
        liabilityMinor: List.filled(25, 23750000),
        replacesSpending: const ['rent'],
      );
      final result = projectWhatIf(
        baseline: baseline,
        impact: impact,
        months: 24,
      );
      // 75,000 now, then 230,000 owning less 110,000 rent: 45,000 short.
      expect(result.monthlySurplusAfterMinor, -45000);
      expect(result.shortfallMinor, 45000);
      expect(result.cuts.map((c) => c.line.name), ['Eating out', 'Holidays']);
      expect(result.cuts.map((c) => c.cutMinor), [30000, 15000]);
      expect(result.cutsCoverShortfall, isTrue);
      expect(result.incomeNeededAfterCutsMinor, 0);
    });

    test('when cuts cannot cover it, says how much income would', () {
      final impact = PurchaseImpact(
        label: 'Bigger home',
        upfrontCashMinor: 2500000,
        monthlyCostMinor: List.filled(24, 300000),
        assetValueMinor: List.filled(25, 30000000),
        liabilityMinor: List.filled(25, 28500000),
        replacesSpending: const ['Rent'],
      );
      final result = projectWhatIf(
        baseline: baseline,
        impact: impact,
        months: 24,
      );
      expect(result.shortfallMinor, 115000);
      expect(result.cutsCoverShortfall, isFalse);
      expect(result.incomeNeededAfterCutsMinor, 115000 - 55000);
      expect(result.firstMonthCashBelowZero, isNotNull);
    });

    test('debts paid off free up money in the projection', () {
      final impact = PurchaseImpact(
        label: 'Nothing',
        upfrontCashMinor: 0,
        monthlyCostMinor: List.filled(12, 0),
        assetValueMinor: List.filled(13, 0),
        liabilityMinor: List.filled(13, 0),
      );
      final result = projectWhatIf(
        baseline: baseline,
        impact: impact,
        months: 12,
      );
      expect(result.withoutPurchase[5].debtMinor, 0);
      // After the card is cleared in month 5 the surplus is 95,000.
      expect(
        result.withoutPurchase[7].cashMinor -
            result.withoutPurchase[6].cashMinor,
        95000,
      );
    });

    test('a home impact follows the mortgage schedule', () {
      final mortgage = MortgageResult.of(_scenario());
      final impact = PurchaseImpact.home(
        label: 'Flat',
        mortgage: mortgage,
        growth: const GrowthScenario(id: 'expected', annualGrowthBps: 100),
        buyingCostsMinor: 250000,
        runningCostsMinor: 20000,
        months: 24,
        replaces: const ['Rent'],
      );
      expect(impact.upfrontCashMinor, 1500000);
      expect(
        impact.monthlyCostMinor.first,
        mortgage.initialPaymentMinor + 20000,
      );
      expect(impact.liabilityMinor.first, 23750000);
      expect(impact.liabilityMinor.last, mortgage.balanceAfter(24));
    });
  });

  group('preferences', () {
    test('a reason without its own weight takes the strongest preference', () {
      final weighed = weighReasons(
        const [
          PurchaseReason(topic: PreferenceTopic.family, label: 'School run'),
        ],
        const [
          StatedPreference(
            topic: PreferenceTopic.family,
            statement: 'Time with the kids',
            importance: 2,
          ),
          StatedPreference(
            topic: PreferenceTopic.family,
            statement: 'Being near my parents',
            importance: 4,
          ),
        ],
      );
      expect(weighed.single.importance, 4);
      expect(weighed.single.fromPreference, isTrue);
    });
  });

  group('guidance', () {
    test('plan sentences pass the wording lint', () {
      for (final text in [...homePlanAssumptions, ...carPlanAssumptions]) {
        expect(
          findWordingIssues(title: 'Plan', explanation: text),
          isEmpty,
          reason: text,
        );
      }
    });

    test('the UK perimeter reserves mortgage advice and credit broking', () {
      expect(gbPerimeter.topic('gb.mortgage-advice'), isNotNull);
      expect(gbPerimeter.topic('gb.credit-broking'), isNotNull);
    });

    test('typical rates name their source', () {
      for (final rate in typicalMortgageRates) {
        expect(
          purchaseEvidence.any((s) => s.id == rate.sourceId),
          isTrue,
          reason: rate.id,
        );
      }
      expect(
        typicalMortgageRate(ltvBandBps: 9500, fixMonths: 24)?.rateBps,
        637,
      );
    });
  });
}
