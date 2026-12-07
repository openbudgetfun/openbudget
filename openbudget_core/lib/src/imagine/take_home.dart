import 'dart:math' as math;

import 'package:meta/meta.dart';
import 'package:openbudget_core/src/tax/de/de_assessment.dart';
import 'package:openbudget_core/src/tax/de/de_tables.dart';
import 'package:openbudget_core/src/tax/de/de_tariff.dart';
import 'package:openbudget_core/src/tax/gb/gb_income_tax.dart';
import 'package:openbudget_core/src/tax/gb/gb_rates.dart';
import 'package:openbudget_core/src/tax/ng/ng_tax_rules.dart';
import 'package:openbudget_core/src/tax/tax_rule_pack.dart';
import 'package:openbudget_core/src/tax/us/us_profile.dart';
import 'package:openbudget_core/src/tax/us/us_tax_tables.dart';

/// How the imagined money is earned, which decides the contributions taken
/// from it.
enum WorkKind {
  /// Paid a salary through payroll.
  employed,

  /// Paid as profit from one's own work.
  selfEmployed,
}

/// What one deduction is.
enum TakeHomeLineKind {
  /// Income tax and taxes on it, such as the Solidaritätszuschlag.
  tax,

  /// National Insurance, FICA, social insurance or a pension contribution.
  contribution,
}

/// One deduction from gross pay, for a whole year.
@immutable
final class TakeHomeLine {
  const TakeHomeLine({
    required this.label,
    required this.kind,
    required this.annualMinor,
  });

  final String label;
  final TakeHomeLineKind kind;
  final int annualMinor;
}

/// The countries whose take-home pay can be estimated.
const Set<String> takeHomeCountries = {'GB', 'US', 'DE', 'NG'};

/// Gross pay, what comes off it and what is left, for one person in one
/// year.
///
/// An estimate for imagining, not a payslip or a return: it assumes one
/// earner with no other income, the standard allowances, and the rules of
/// [taxYearLabel] carried forward. [notes] say what is left out.
@immutable
final class TakeHome {
  const TakeHome({
    required this.countryCode,
    required this.work,
    required this.taxYearLabel,
    required this.grossAnnualMinor,
    required this.lines,
    required this.marginalRateBps,
    required this.supported,
    required this.notes,
    required this.sourceUrls,
  });

  final String countryCode;
  final WorkKind work;
  final String taxYearLabel;
  final int grossAnnualMinor;
  final List<TakeHomeLine> lines;

  /// What the next unit of pay would lose to tax and contributions, in
  /// basis points.
  final int marginalRateBps;

  /// False when there are no rules for [countryCode]: nothing is taken off.
  final bool supported;
  final List<String> notes;
  final List<String> sourceUrls;

  int get taxMinor => _sum(TakeHomeLineKind.tax);
  int get contributionsMinor => _sum(TakeHomeLineKind.contribution);
  int get deductionsMinor => taxMinor + contributionsMinor;
  int get netAnnualMinor => grossAnnualMinor - deductionsMinor;

  /// A twelfth of the year's take-home pay, rounded down.
  int get netMonthlyMinor => netAnnualMinor ~/ 12;

  /// Deductions as a share of gross pay, in basis points.
  int get effectiveRateBps => grossAnnualMinor <= 0
      ? 0
      : (deductionsMinor * 10000 / grossAnnualMinor).round();

  int _sum(TakeHomeLineKind kind) => lines
      .where((line) => line.kind == kind)
      .fold(0, (sum, line) => sum + line.annualMinor);
}

/// Estimates take-home pay on [grossAnnualMinor] a year in [countryCode].
///
/// [taxYear] is the calendar year the tax year starts in; years past the
/// last stored rules use the last stored rules, and the note says so.
/// [scottish] uses Scottish income tax bands in GB.
TakeHome estimateTakeHome({
  required String countryCode,
  required int grossAnnualMinor,
  required int taxYear,
  WorkKind work = WorkKind.employed,
  bool scottish = false,
}) {
  final gross = math.max(0, grossAnnualMinor);
  final country = countryCode.toUpperCase();
  final base = _estimate(country, gross, taxYear, work, scottish);
  if (!base.supported) return base;
  final step = _marginalStep(gross);
  final next = _estimate(country, gross + step, taxYear, work, scottish);
  final marginal =
      ((next.deductionsMinor - base.deductionsMinor) * 10000 / step).round();
  return TakeHome(
    countryCode: base.countryCode,
    work: base.work,
    taxYearLabel: base.taxYearLabel,
    grossAnnualMinor: base.grossAnnualMinor,
    lines: base.lines,
    marginalRateBps: marginal.clamp(0, 10000),
    supported: true,
    notes: base.notes,
    sourceUrls: base.sourceUrls,
  );
}

/// The smallest gross pay, in whole units of 100 minor, whose take-home
/// reaches [netAnnualMinor]. Where no rules exist, gross equals net.
int grossForTakeHome({
  required String countryCode,
  required int netAnnualMinor,
  required int taxYear,
  WorkKind work = WorkKind.employed,
  bool scottish = false,
}) {
  if (netAnnualMinor <= 0) return 0;
  int net(int gross) => estimateTakeHome(
    countryCode: countryCode,
    grossAnnualMinor: gross,
    taxYear: taxYear,
    work: work,
    scottish: scottish,
  ).netAnnualMinor;

  var low = 0;
  var high = netAnnualMinor;
  while (net(high) < netAnnualMinor) {
    low = high;
    high *= 2;
  }
  // Whole units: search over hundreds of minor units.
  var lowUnits = low ~/ 100;
  var highUnits = (high + 99) ~/ 100;
  while (lowUnits < highUnits) {
    final mid = lowUnits + (highUnits - lowUnits) ~/ 2;
    if (net(mid * 100) >= netAnnualMinor) {
      highUnits = mid;
    } else {
      lowUnits = mid + 1;
    }
  }
  return highUnits * 100;
}

int _marginalStep(int gross) => math.max(10000, gross ~/ 1000);

TakeHome _estimate(
  String country,
  int gross,
  int taxYear,
  WorkKind work,
  bool scottish,
) => switch (country) {
  'GB' => _gb(gross, taxYear, work, scottish: scottish),
  'US' => _us(gross, taxYear, work),
  'DE' => _de(gross, taxYear, work),
  'NG' => _ng(gross, taxYear, work),
  _ => TakeHome(
    countryCode: country,
    work: work,
    taxYearLabel: '',
    grossAnnualMinor: gross,
    lines: const [],
    marginalRateBps: 0,
    supported: false,
    notes: ['There are no tax rules for $country yet: figures are before tax.'],
    sourceUrls: const [],
  ),
};

(int, String?) _pickYear(Iterable<int> years, int wanted) {
  final sorted = years.toList()..sort();
  if (wanted > sorted.last) {
    return (sorted.last, 'later years may change');
  }
  if (wanted < sorted.first) return (sorted.first, null);
  return (wanted, null);
}

int _rate(int base, int bps) => base * bps ~/ 10000;

String _then(String? later) => later == null ? '' : '; $later';

TakeHome _gb(int gross, int taxYear, WorkKind work, {required bool scottish}) {
  final (year, later) = _pickYear(gbRatesByStartYear.keys, taxYear);
  final rates = gbRatesByStartYear[year]!;
  final income = computeGbIncomeTax(
    rates: rates,
    scottishTaxpayer: scottish,
    nonSavingsMinor: gross,
    savingsMinor: 0,
    dividendsMinor: 0,
  );
  final int nic;
  final String nicLabel;
  if (work == WorkKind.employed) {
    final main =
        math.min(gross, rates.class1UpperEarningsLimitMinor) -
        rates.class1PrimaryThresholdMinor;
    final upper = gross - rates.class1UpperEarningsLimitMinor;
    nic =
        _rate(math.max(0, main), rates.class1EmployeeRateBasisPoints) +
        _rate(math.max(0, upper), rates.class1EmployeeUpperRateBasisPoints);
    nicLabel = 'National Insurance (Class 1)';
  } else {
    final main =
        math.min(gross, rates.class4UpperProfitsLimitMinor) -
        rates.class4LowerProfitsLimitMinor;
    final upper = gross - rates.class4UpperProfitsLimitMinor;
    nic =
        _rate(math.max(0, main), rates.class4LowerRateBasisPoints) +
        _rate(math.max(0, upper), rates.class4UpperRateBasisPoints);
    nicLabel = 'National Insurance (Class 4)';
  }
  return TakeHome(
    countryCode: 'GB',
    work: work,
    taxYearLabel: rates.label,
    grossAnnualMinor: gross,
    lines: [
      TakeHomeLine(
        label: scottish ? 'Income tax (Scottish rates)' : 'Income tax',
        kind: TakeHomeLineKind.tax,
        annualMinor: income.totalTaxMinor,
      ),
      TakeHomeLine(
        label: nicLabel,
        kind: TakeHomeLineKind.contribution,
        annualMinor: nic,
      ),
    ],
    marginalRateBps: 0,
    supported: true,
    notes: [
      'Uses ${rates.label} rates${_then(later)}.',
      'One earner with no pension, student loan or other income.',
    ],
    sourceUrls: const [
      'https://www.gov.uk/income-tax-rates',
      'https://www.gov.uk/national-insurance-rates-letters',
      'https://www.gov.uk/self-employed-national-insurance-rates',
    ],
  );
}

const Map<int, UsTaxYearTable> _usTables = {
  2025: usTaxYear2025,
  2026: usTaxYear2026,
};

TakeHome _us(int gross, int taxYear, WorkKind work) {
  final (year, later) = _pickYear(_usTables.keys, taxYear);
  final table = _usTables[year]!;
  const status = UsFilingStatus.single;
  final wageBase = table.socialSecurityWageBaseMinor;
  final medicareThreshold = table.additionalMedicareThreshold[status]!;
  final lines = <TakeHomeLine>[];
  var aboveTheLine = 0;
  if (work == WorkKind.employed) {
    lines
      ..add(
        TakeHomeLine(
          label: 'Social Security (6.2%)',
          kind: TakeHomeLineKind.contribution,
          annualMinor: _rate(math.min(gross, wageBase), 620),
        ),
      )
      ..add(
        TakeHomeLine(
          label: 'Medicare',
          kind: TakeHomeLineKind.contribution,
          annualMinor:
              _rate(gross, 145) +
              _rate(math.max(0, gross - medicareThreshold), 90),
        ),
      );
  } else {
    // Schedule SE: 92.35% of profit is net earnings from self-employment.
    final earnings = _rate(gross, 9235);
    final socialSecurity = _rate(math.min(earnings, wageBase), 1240);
    final medicare = _rate(earnings, 290);
    lines.add(
      TakeHomeLine(
        label: 'Self-employment tax',
        kind: TakeHomeLineKind.contribution,
        annualMinor: socialSecurity + medicare,
      ),
    );
    final additional = _rate(math.max(0, earnings - medicareThreshold), 90);
    if (additional > 0) {
      lines.add(
        TakeHomeLine(
          label: 'Additional Medicare',
          kind: TakeHomeLineKind.contribution,
          annualMinor: additional,
        ),
      );
    }
    // Half of the self-employment tax comes off income.
    aboveTheLine = (socialSecurity + medicare) ~/ 2;
  }
  final taxable = math.max(
    0,
    gross - aboveTheLine - table.standardDeduction[status]!,
  );
  final federal = sumBandTax(
    applyTaxBands(taxable, table.ordinaryBrackets[status]!),
  );
  lines.insert(
    0,
    TakeHomeLine(
      label: 'Federal income tax',
      kind: TakeHomeLineKind.tax,
      annualMinor: federal,
    ),
  );
  return TakeHome(
    countryCode: 'US',
    work: work,
    taxYearLabel: '$year',
    grossAnnualMinor: gross,
    lines: lines,
    marginalRateBps: 0,
    supported: true,
    notes: [
      'Federal tax only, filing single, for $year${_then(later)}.',
      'Uses the standard deduction.',
      'State and local income taxes are not included.',
      if (work == WorkKind.selfEmployed)
        'The qualified business income deduction is not included.',
    ],
    sourceUrls: const [
      'https://www.irs.gov/filing/federal-income-tax-rates-and-brackets',
      'https://www.ssa.gov/oact/cola/cbb.html',
      'https://www.irs.gov/taxtopics/tc560',
    ],
  );
}

/// The employee's share of German social insurance in 2026, per the
/// germany-tax skill's payroll basics: pension 18.6%, unemployment 2.6%,
/// health 14.6% plus the average Zusatzbeitrag of 2.9%, care 3.6% with the
/// childless surcharge of 0.6% paid by the employee alone.
const int _deRvBps = 930;
const int _deAvBps = 130;
const int _deKvBps = 875;
const int _dePvBps = 240;
const int _deRvCapMinor = 10140000;
const int _deKvCapMinor = 6975000;

TakeHome _de(int gross, int taxYear, WorkKind work) {
  final (year, later) = _pickYear(deTaxTables.keys, taxYear);
  final table = deTaxTables[year]!;
  final lines = <TakeHomeLine>[];
  int taxable;
  if (work == WorkKind.employed) {
    final rv = _rate(math.min(gross, _deRvCapMinor), _deRvBps);
    final av = _rate(math.min(gross, _deRvCapMinor), _deAvBps);
    final kv = _rate(math.min(gross, _deKvCapMinor), _deKvBps);
    final pv = _rate(math.min(gross, _deKvCapMinor), _dePvBps);
    lines.addAll([
      TakeHomeLine(
        label: 'Pension insurance',
        kind: TakeHomeLineKind.contribution,
        annualMinor: rv,
      ),
      TakeHomeLine(
        label: 'Health insurance',
        kind: TakeHomeLineKind.contribution,
        annualMinor: kv,
      ),
      TakeHomeLine(
        label: 'Care insurance',
        kind: TakeHomeLineKind.contribution,
        annualMinor: pv,
      ),
      TakeHomeLine(
        label: 'Unemployment insurance',
        kind: TakeHomeLineKind.contribution,
        annualMinor: av,
      ),
    ]);
    // Vorsorgeaufwendungen: pension in full, basic health cover (less 4% for
    // sick pay) and care. Unemployment usually finds the cap already used.
    final vorsorge = rv + kv * 96 ~/ 100 + pv;
    taxable =
        gross -
        table.allowances.werbungskostenPauschbetrag -
        table.allowances.sonderausgabenPauschbetrag -
        vorsorge;
  } else {
    taxable = gross - table.allowances.sonderausgabenPauschbetrag;
  }
  taxable = math.max(0, taxable);
  final incomeTax = deIncomeTaxMinor(taxable, table.tariff);
  final soli = deSolidaritySurchargeMinor(
    incomeTaxMinor: incomeTax,
    freigrenzeMinor: table.solidarity.freigrenze,
    rules: table.solidarity,
  );
  lines.insertAll(0, [
    TakeHomeLine(
      label: 'Income tax',
      kind: TakeHomeLineKind.tax,
      annualMinor: incomeTax,
    ),
    if (soli > 0)
      TakeHomeLine(
        label: 'Solidarity surcharge',
        kind: TakeHomeLineKind.tax,
        annualMinor: soli,
      ),
  ]);
  return TakeHome(
    countryCode: 'DE',
    work: work,
    taxYearLabel: '$year',
    grossAnnualMinor: gross,
    lines: lines,
    marginalRateBps: 0,
    supported: true,
    notes: [
      'Single, tax class I, no church tax, for $year${_then(later)}.',
      if (work == WorkKind.employed)
        'Social insurance uses 2026 rates and caps, the average health '
            'Zusatzbeitrag of 2.9% and the childless care surcharge.'
      else
        'Health, care and pension cover paid privately are not included.',
    ],
    sourceUrls: const [
      'https://www.gesetze-im-internet.de/estg/__32a.html',
      'https://www.gesetze-im-internet.de/svbezgrv_2026/__4.html',
      'https://www.tk.de/firmenkunden/service/fachthemen/newsletter-bestellen/gesetzlicher-durchschnittlicher-zusatzbeitragssatz-2074060',
    ],
  );
}

/// Pension Reform Act 2014 s.4(1): the employee pays at least 8%.
const int _ngPensionBps = 800;

TakeHome _ng(int gross, int taxYear, WorkKind work) {
  final year = math.max(2026, taxYear);
  final bands = ngNtaPersonalBandsFor(year)!;
  final lines = <TakeHomeLine>[];
  var taxable = gross;
  if (work == WorkKind.employed) {
    final pension = _rate(gross, _ngPensionBps);
    lines.add(
      TakeHomeLine(
        label: 'Pension (8%)',
        kind: TakeHomeLineKind.contribution,
        annualMinor: pension,
      ),
    );
    taxable -= pension;
  }
  lines.insert(
    0,
    TakeHomeLine(
      label: 'Personal income tax',
      kind: TakeHomeLineKind.tax,
      annualMinor: sumBandTax(applyTaxBands(math.max(0, taxable), bands)),
    ),
  );
  return TakeHome(
    countryCode: 'NG',
    work: work,
    taxYearLabel: '$year',
    grossAnnualMinor: gross,
    lines: lines,
    marginalRateBps: 0,
    supported: true,
    notes: [
      'Nigeria Tax Act 2025 bands. No rent relief, NHF or NHIS.',
      if (work == WorkKind.employed)
        'The 8% pension is taken on all pay, not only basic pay.',
    ],
    sourceUrls: const [
      'https://taxsummaries.pwc.com/nigeria/individual/significant-developments',
      'https://www.pencom.gov.ng/wp-content/uploads/2018/04/FAQ-CPS-reviewed.-17-Apr.-2018.pdf',
    ],
  );
}
