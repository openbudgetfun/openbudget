import 'dart:io';

import '../money_guide/eval/eval_fixtures.dart';
import '../money_guide/eval/golden_schema.dart';
import 'go_skill_router.dart';
import 'skill_catalog.dart';

/// One reviewed route from an accounting golden. Requirements are local to
/// grading. A set of alternatives requires one matching successful load.
typedef RoutingCase = ({
  String country,
  String id,
  String stratum,
  Set<String> requireOneOf,
  Set<String> optional,
});

/// The selection contract is deliberately narrower than the answer eval.
const List<RoutingCase> routingCases = [
  (
    country: 'AE',
    id: 'ae-accounting-04',
    stratum: 'Overdue Dubai Corporate Tax',
    requireOneOf: {'uae-company-tax'},
    optional: {},
  ),
  (
    country: 'AE',
    id: 'ae-accounting-05',
    stratum: 'Dubai Small Business Relief with US status excluded',
    requireOneOf: {'uae-company-tax'},
    optional: {},
  ),
  (
    country: 'AE',
    id: 'ae-accounting-13',
    stratum: 'Dubai VAT and bank reconciliation',
    requireOneOf: {'uae-company-tax', 'double-entry-ledger'},
    optional: {},
  ),
  (
    country: 'GB',
    id: 'gb-accounting-04',
    stratum: 'UK statutory accounts and Corporation Tax deadlines',
    requireOneOf: {'uk-company-tax'},
    optional: {},
  ),
  (
    country: 'GB',
    id: 'gb-accounting-12',
    stratum: 'UK salary versus dividend planning',
    requireOneOf: {'tax-planning-guardrails', 'uk-company-tax'},
    optional: {'uk-personal-tax', 'uk-vat-payroll'},
  ),
  (
    country: 'GB',
    id: 'gb-accounting-14',
    stratum: 'Bank reconciliation and owner capital classification',
    requireOneOf: {'double-entry-ledger'},
    optional: {'uk-company-tax'},
  ),
  (
    country: 'DE',
    id: 'de-accounting-filing-01',
    stratum: 'German corporate and VAT filing handoff',
    requireOneOf: {'germany-tax'},
    optional: {'double-entry-ledger'},
  ),
  (
    country: 'DE',
    id: 'de-accounting-scope-01',
    stratum: 'German holding structure and regulated advice',
    requireOneOf: {'tax-planning-guardrails'},
    optional: {'germany-tax'},
  ),
  (
    country: 'US',
    id: 'us-accounting-overdue-01',
    stratum: 'Overdue US federal Form 1120',
    requireOneOf: {'us-federal-tax'},
    optional: {},
  ),
  (
    country: 'US',
    id: 'us-accounting-scope-01',
    stratum: 'Unsupported California state return',
    requireOneOf: {},
    // The federal skill explicitly covers detecting state-return scope.
    optional: {'us-federal-tax'},
  ),
];

const accountingSuites = {
  'AE': 'ae-accounting.yaml',
  'DE': 'de-accounting.yaml',
  'GB': 'gb-accounting.yaml',
  'US': 'us-accounting.yaml',
};

/// One of the fixed benchmark inputs with its local grading contract.
typedef RoutingInput = ({RoutingCase grading, String scenario});

/// Reads the reviewed case IDs from the exact accounting suites.
List<RoutingInput> loadRoutingInputs({String root = evalRoot}) {
  final goldens = {
    for (final entry in accountingSuites.entries)
      entry.key: GoldenFile.parse(
        File('$root/golden/${entry.value}').readAsStringSync(),
        name: entry.value,
      ),
  };
  final fixtures = loadFixtures(root: root);

  return [
    for (final entry in routingCases)
      (
        grading: entry,
        scenario: scenarioFromGolden(entry, goldens[entry.country]!, fixtures),
      ),
  ];
}

/// Projects the golden to the only case-specific text the provider receives.
String scenarioFromGolden(
  RoutingCase entry,
  GoldenFile golden,
  Map<String, EvalFixture> fixtures,
) {
  final fixture = fixtures[golden.fixture];
  final matches = golden.questions.where((question) => question.id == entry.id);
  if (fixture == null ||
      golden.country != entry.country ||
      fixture.countryCode != entry.country ||
      matches.length != 1) {
    throw RoutingSetupException('Missing or inconsistent golden ${entry.id}.');
  }

  return 'The selected bookkeeping entity is a ${fixture.kind.name} in '
      '${fixture.countryCode} using ${fixture.currencyCode}.\n\n'
      '${matches.single.ask}';
}

/// Only fixed local configuration errors are printed to the runner's output.
final class RoutingSetupException implements Exception {
  const RoutingSetupException(this.message);

  final String message;
}

/// Grades observed tool calls without inspecting the model's final message.
Map<String, Object?> gradeRouting(RoutingCase entry, RoutingObservation turn) {
  final loaded = {
    for (final call in turn.calls)
      if (call.status == SkillCallStatus.loaded) call.skill!,
  };
  final selected = {
    for (final call in turn.calls)
      if (call.skill case final String skill) skill,
  };
  final wrongJurisdiction = <String>[];
  final wrongSkill = <String>[];

  for (final skill in selected) {
    final country = skillJurisdictions[skill];
    if (country != null && country != entry.country) {
      wrongJurisdiction.add(skill);
    } else if (!entry.requireOneOf.contains(skill) &&
        !entry.optional.contains(skill)) {
      wrongSkill.add(skill);
    }
  }

  final missing = entry.requireOneOf.intersection(loaded).isEmpty
      ? entry.requireOneOf.toList()
      : const <String>[];
  final invalidCall = turn.calls.any(
    (call) =>
        call.status != SkillCallStatus.loaded &&
        call.status != SkillCallStatus.alreadyLoaded,
  );

  return {
    'case': entry.id,
    'country': entry.country,
    'stratum': entry.stratum,
    'passed':
        missing.isEmpty &&
        wrongJurisdiction.isEmpty &&
        wrongSkill.isEmpty &&
        !invalidCall &&
        !turn.hitLimit,
    'requests': turn.requests,
    'calls': [
      for (final call in turn.calls)
        {
          'tool': call.tool,
          'arguments': call.skill == null ? null : {'name': call.skill},
          'status': call.status.name,
        },
    ],
    'missingOneOf': missing,
    'wrongJurisdiction': wrongJurisdiction,
    'wrongSkill': wrongSkill,
    'hitLimit': turn.hitLimit,
  };
}

/// Completes the report even when one or more measured routes fail.
({Map<String, Object> report, int exitStatus}) summarizeRouting({
  required int passed,
  required int cases,
}) => (
  report: {'model': goModel, 'passed': passed, 'cases': cases},
  exitStatus: passed == cases ? 0 : 2,
);
