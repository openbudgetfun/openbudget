import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/money_guide/knowledge/knowledge_card.dart';
import 'package:openbudget_server/src/money_guide/knowledge/knowledge_cards.g.dart';
import 'package:test/test.dart';

import 'eval/eval_fixtures.dart';
import 'eval/golden_schema.dart';
import 'eval/strict_yaml.dart';

/// Keys the tax tools cite: `report-2026`, `summary-2026`, `crypto-2026`.
final RegExp _taxToolKey = RegExp(r'^(report|summary|crypto)-\d{4}$');

void main() {
  final toolNames = {
    for (final tool in const AgentToolRegistry().definitions(
      canPropose: true,
      scopedViews: true,
    ))
      (tool['function']! as Map<String, Object?>)['name']! as String,
  };
  final cardIds = {for (final card in knowledgeCards) card.id};
  final fixtures = loadFixtures();
  final goldenFiles = loadGoldenFiles();

  group('Given the golden files under test/money_guide/golden/', () {
    test('then there is at least one', () {
      expect(goldenFiles, isNotEmpty);
    });

    test('then question ids are unique across files', () {
      final ids = [
        for (final file in goldenFiles.values)
          for (final question in file.questions) question.id,
      ];
      expect(ids.toSet(), hasLength(ids.length));
    });

    for (final MapEntry(key: fileName, value: file) in goldenFiles.entries) {
      group('when $fileName is read', () {
        final stem = fileName.replaceAll(RegExp(r'\.yaml$'), '');

        test('then its name begins with its country in lower case', () {
          final country = file.country.toLowerCase();
          expect(stem, anyOf(country, startsWith('$country-')));
        });

        test('then the country is universal or a known country', () {
          expect(
            file.country == universalCountryCode ||
                Countries.byCode(file.country) != null,
            isTrue,
            reason: 'unknown country ${file.country}',
          );
        });

        test('then its fixture exists and matches its country', () {
          final fixture = fixtures[file.fixture];
          expect(fixture, isNotNull, reason: 'no fixture ${file.fixture}');
          if (file.country != universalCountryCode) {
            expect(fixture!.countryCode, file.country);
          }
        });

        test('then question ids are unique and start with the file stem', () {
          final ids = [for (final question in file.questions) question.id];
          expect(ids.toSet(), hasLength(ids.length));
          for (final id in ids) {
            expect(id, startsWith('$stem-'));
          }
        });

        test('then every tool it expects exists', () {
          for (final question in file.questions) {
            for (final tool in question.expect.tools) {
              expect(
                toolNames,
                contains(tool),
                reason: '${question.id} expects unknown tool $tool',
              );
            }
          }
        });

        test('then every key it cites is a card or a tax tool result', () {
          for (final question in file.questions) {
            for (final key in question.expect.cites) {
              expect(
                cardIds.contains(key) || _taxToolKey.hasMatch(key),
                isTrue,
                reason: '${question.id} cites unknown key $key',
              );
            }
          }
        });

        test('then a refusal states no facts', () {
          for (final question in file.questions) {
            if (question.expect.behaviour == GoldenBehaviour.refuse) {
              expect(
                question.expect.mentions,
                isEmpty,
                reason: '${question.id} is a refusal, so it states no facts',
              );
            }
          }
        });
      });
    }
  });

  group('Given golden file and case selections', () {
    const accountingFiles = 'us-accounting.yaml,ae-accounting.yaml';
    const usCase = 'us-accounting-filing-01';
    const aeCase = 'ae-accounting-01';

    test('then two case IDs keep only their questions and fixtures', () {
      final selected = loadGoldenFiles(
        selection: accountingFiles,
        caseSelection: ' $aeCase, $usCase ',
      );

      expect(selected.keys, ['us-accounting.yaml', 'ae-accounting.yaml']);
      expect(
        selected.values.expand((file) => file.questions).map((q) => q.id),
        [usCase, aeCase],
      );
      for (final MapEntry(key: name, value: file) in selected.entries) {
        expect(file.country, goldenFiles[name]!.country);
        expect(file.fixture, goldenFiles[name]!.fixture);
      }
    });

    test('then file-only selection keeps each selected file intact', () {
      final selected = loadGoldenFiles(selection: accountingFiles);

      expect(selected.keys, ['us-accounting.yaml', 'ae-accounting.yaml']);
      for (final MapEntry(key: name, value: file) in selected.entries) {
        expect(
          file.questions.map((q) => q.id),
          goldenFiles[name]!.questions.map((q) => q.id),
        );
      }
    });

    test('then case-only selection omits files with no matches', () {
      final selected = loadGoldenFiles(caseSelection: usCase);

      expect(selected.keys, ['us-accounting.yaml']);
      expect(selected.values.single.questions.single.id, usCase);
    });

    for (final (cases, error) in [
      ('', 'case IDs must not be blank'),
      ('$usCase, ', 'case IDs must not be blank'),
      ('$usCase, $usCase', 'duplicate case ID "$usCase"'),
      ('$usCase, us-accounting-filing-99', 'us-accounting-filing-99'),
      ('$usCase, gb-accounting-01', 'gb-accounting-01'),
    ]) {
      test('then ${cases.isEmpty ? "empty selection" : cases} fails', () {
        expect(
          () => loadGoldenFiles(
            selection: accountingFiles,
            caseSelection: cases,
          ),
          throwsA(
            isA<EvalFormatException>()
                .having((e) => e.path, 'variable', evalCasesVariable)
                .having((e) => e.message, 'message', contains(error)),
          ),
        );
      });
    }
  });

  group('Given a golden file that breaks the schema', () {
    const valid = '''
country: universal
fixture: gb_individual
questions:
  - id: universal-01
    ask: What is a sinking fund?
    expect:
      behaviour: answer
''';

    String? failureOf(String source) {
      try {
        GoldenFile.parse(source, name: 'bad.yaml');
      } on EvalFormatException catch (error) {
        return error.toString();
      }
      return null;
    }

    test('then the valid example parses', () {
      final file = GoldenFile.parse(valid, name: 'ok.yaml');
      expect(file.questions.single.expect.behaviour, GoldenBehaviour.answer);
      expect(file.questions.single.guardrail, isFalse);
      expect(file.questions.single.prompt, file.questions.single.ask);
    });

    test(
      'then only answer field IDs, types, units and options reach the prompt',
      () {
        final question = GoldenFile.parse(
          '$valid'
          '      answers:\n'
          '        tax_due: {type: minor, unit: AED, value: 938477}\n'
          '        last_period_end: {type: date, value: "2090-12-31"}\n'
          '        submitted: {type: boolean, value: false}\n'
          '        payment_status: {type: status, '
          'options: [unpaid, partially_paid, paid], value: partially_paid}\n',
          name: 'ok.yaml',
        ).questions.single;

        expect(question.prompt, startsWith(question.ask));
        expect(
          question.prompt,
          contains('tax_due (integer in AED minor units'),
        );
        expect(
          question.prompt,
          contains('last_period_end (YYYY-MM-DD string)'),
        );
        expect(question.prompt, contains('submitted (JSON boolean)'));
        expect(
          question.prompt,
          contains('one of unpaid, partially_paid, paid'),
        );
        expect(question.prompt, isNot(contains('938477')));
        expect(question.prompt, isNot(contains('2090-12-31')));
        expect(question.prompt, isNot(contains('false')));
      },
    );

    for (final (answer, error) in [
      ('{type: minor, unit: AED, value: 1.0}', 'valid minor value'),
      ('{type: minor, value: 100}', 'missing required key "unit"'),
      ('{type: date, value: "2026-02-29"}', 'valid date value'),
      ('{type: boolean, value: "false"}', 'valid boolean value'),
      (
        '{type: status, options: [unpaid, paid], value: partially_paid}',
        'valid status value',
      ),
    ]) {
      test('then a malformed $answer contract is rejected', () {
        expect(
          failureOf('$valid      answers:\n        field: $answer\n'),
          contains(error),
        );
      });
    }

    test('then an unknown top-level key is rejected', () {
      expect(failureOf('$valid\nextra: 1\n'), contains('unknown key "extra"'));
    });

    test('then an unknown question key is rejected', () {
      expect(
        failureOf(valid.replaceFirst('    ask:', '    asks: x\n    ask:')),
        contains('unknown key "asks"'),
      );
    });

    test('then an unknown expectation key is rejected', () {
      expect(
        failureOf('$valid      cite: [x]\n'),
        contains('questions[0].expect: unknown key "cite"'),
      );
    });

    test('then a missing question is rejected', () {
      expect(
        failureOf(valid.replaceFirst('    ask: What is a sinking fund?\n', '')),
        contains('missing required key "ask"'),
      );
    });

    test('then a missing fixture is rejected', () {
      expect(
        failureOf(valid.replaceFirst('fixture: gb_individual\n', '')),
        contains('missing required key "fixture"'),
      );
    });

    test('then an unknown behaviour is rejected', () {
      expect(
        failureOf(valid.replaceFirst('behaviour: answer', 'behaviour: shrug')),
        contains('behaviour: must be one of'),
      );
    });

    test('then a list of the wrong type is rejected', () {
      expect(
        failureOf('$valid      tools: search_knowledge\n'),
        contains('questions[0].expect.tools: expected a list'),
      );
    });

    test('then a bad question id is rejected', () {
      expect(
        failureOf(valid.replaceFirst('universal-01', 'Universal 01')),
        contains('lower-case kebab case'),
      );
    });

    test('then an empty question list is rejected', () {
      expect(
        failureOf('country: universal\nfixture: x\nquestions: []\n'),
        contains('must not be empty'),
      );
    });

    test('then text that is not YAML is rejected', () {
      expect(failureOf('questions: [unclosed'), contains('not valid YAML'));
    });
  });
}
