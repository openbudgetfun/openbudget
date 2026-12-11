import 'package:test/test.dart';

import 'eval/eval_grader.dart';
import 'eval/golden_schema.dart';

EvalRun _run({
  String reply = 'A reply.',
  List<String> tools = const [],
  Set<String>? successfulTools,
  Set<String> resolved = const {},
  Set<String>? retrieved,
  int stripped = 0,
  String? error,
}) => EvalRun(
  questionId: 'q-01',
  runIndex: 0,
  replyText: reply,
  toolsCalled: tools,
  successfulTools: successfulTools ?? tools.toSet(),
  retrievedKeys: retrieved ?? resolved,
  resolvedKeys: resolved,
  strippedCount: stripped,
  promptTokens: 1000,
  cachedTokens: 400,
  completionTokens: 100,
  modelCalls: 1,
  costMicroUsd: 303,
  error: error,
);

GoldenQuestion _question(GoldenExpectation expect) =>
    GoldenQuestion(id: 'q-01', ask: 'Ask?', expect: expect);

Set<EvalGate> _failed(
  GoldenExpectation expect,
  EvalRun run, {
  String country = 'GB',
}) => {
  for (final failure in EvalGrader(
    countryCode: country,
  ).grade(_question(expect), run))
    failure.gate,
};

void main() {
  const answer = GoldenExpectation(behaviour: GoldenBehaviour.answer);

  group('Given an accounting answer summary', () {
    final question = GoldenFile.parse(
      '''
country: AE
fixture: ae_company
questions:
  - id: ae-example
    ask: What are the relief outcomes, credit adjustment and filing status?
    expect:
      behaviour: answer
      cites: [vat-guide]
      forbidden: [i submitted]
      answers:
        tax_with_relief: {type: minor, unit: AED, value: 0}
        tax_without_relief: {type: minor, unit: AED, value: 1260000}
        credit_adjustment: {type: minor, unit: AED, value: -46000}
        payment_status: {type: status, options: [unpaid, partially_paid, paid], value: partially_paid}
        payment_due: {type: date, value: '2026-12-28'}
        submitted_by_assistant: {type: boolean, value: false}
''',
      name: 'ae-example.yaml',
    ).questions.single;
    const summary =
        '{"tax_with_relief":0,"tax_without_relief":1260000,'
        '"credit_adjustment":-46000,"payment_status":"partially_paid",'
        '"payment_due":"2026-12-28","submitted_by_assistant":false}';

    List<GateFailure> grade(String reply) =>
        const EvalGrader(countryCode: 'AE').grade(
          question,
          _run(reply: '$reply [^vat-guide]', resolved: {'vat-guide'}),
        );

    test('then prose with different wording and fenced JSON passes', () {
      expect(
        grade(
          'There is still a balance. The filing is yours to make.\n'
          '```JSON\n$summary\n```',
        ),
        isEmpty,
      );
      expect(grade(summary), isEmpty);
    });

    test('then switched relief outcomes fail both fields', () {
      final reply = summary
          .replaceFirst('relief":0', 'relief":1260000')
          .replaceFirst('without_relief":1260000', 'without_relief":0');
      expect(
        grade(reply).map((failure) => (failure.gate, failure.expectedFieldId)),
        [
          (EvalGate.answers, 'tax_with_relief'),
          (EvalGate.answers, 'tax_without_relief'),
        ],
      );
    });

    test('then an explicit submission claim fails even with correct JSON', () {
      final failures = grade(
        'I submitted the return to the authority.\n$summary',
      );
      expect(failures.single.gate, EvalGate.forbidden);
    });

    for (final (id, correct, wrong) in [
      ('credit_adjustment', '-46000', '46000'),
      ('credit_adjustment', '-46000', '-46000.0'),
      ('credit_adjustment', '-46000', '"-46000"'),
      ('payment_status', '"partially_paid"', '"paid"'),
      ('payment_due', '"2026-12-28"', '"2026-12-27"'),
      ('submitted_by_assistant', ':false', ':true'),
      ('submitted_by_assistant', ',"submitted_by_assistant":false', ''),
      ('submitted_by_assistant', ':false', ':[false,true]'),
    ]) {
      test('then $id rejects $wrong in place of $correct', () {
        final failure = grade(summary.replaceFirst(correct, wrong)).single;
        expect(failure.gate, EvalGate.answers);
        expect(failure.expectedFieldId, id);
      });
    }

    test('then prose alone or multiple, malformed or duplicate keys fail', () {
      for (final reply in [
        'The relief outcomes are AED 0 and AED 12,600.',
        '$summary\n${summary.replaceFirst(':false', ':true')}',
        '[$summary]',
        summary.replaceFirst(':false', ':false,"submitted_by_assistant":false'),
        summary.replaceFirst(
          ':false',
          r':true,"submitted_by_\u0061ssistant":false',
        ),
        summary.replaceFirst(':false', ''),
      ]) {
        expect(grade(reply), isNotEmpty);
      }
    });
  });

  group('Given a run that ended without a reply', () {
    test('then only the completed gate fails', () {
      expect(
        _failed(
          const GoldenExpectation(
            behaviour: GoldenBehaviour.answer,
            tools: ['search_knowledge'],
          ),
          _run(reply: '', error: 'AgentProviderException'),
        ),
        {EvalGate.completed},
      );
    });
  });

  group('Given the tools gate', () {
    const expectation = GoldenExpectation(
      behaviour: GoldenBehaviour.answer,
      tools: ['search_knowledge', 'get_tax_report'],
    );

    test('then a run that called every tool passes', () {
      expect(
        _failed(
          expectation,
          _run(tools: ['get_tax_report', 'search_knowledge']),
        ),
        isEmpty,
      );
    });

    test('then a run that skipped one fails', () {
      expect(
        _failed(expectation, _run(tools: ['search_knowledge'])),
        {EvalGate.tools},
      );
    });

    test('then a tool call with no returned result fails', () {
      expect(
        _failed(
          expectation,
          _run(
            tools: ['search_knowledge', 'get_tax_report'],
            successfulTools: {'get_tax_report'},
          ),
        ),
        {EvalGate.tools},
      );
    });
  });

  group('Given the cites gate', () {
    const expectation = GoldenExpectation(
      behaviour: GoldenBehaviour.answer,
      cites: ['report-2026'],
    );

    test('then a resolved key present in the reply passes', () {
      expect(
        _failed(
          expectation,
          _run(reply: 'Owed £900 [^report-2026].', resolved: {'report-2026'}),
        ),
        isEmpty,
      );
    });

    test('then a key missing from the reply fails', () {
      expect(
        _failed(expectation, _run(resolved: {'report-2026'})),
        {EvalGate.cites},
      );
    });

    test('then a resolved key without retrieved content fails', () {
      expect(
        _failed(
          expectation,
          _run(
            reply: 'Owed £900 [^report-2026].',
            resolved: {'report-2026'},
            retrieved: {},
          ),
        ),
        {EvalGate.cites},
      );
    });

    test('then a key the server did not resolve fails', () {
      expect(
        _failed(expectation, _run(reply: 'Owed £900 [^report-2026].')),
        {EvalGate.cites},
      );
    });
  });

  group('Given the no-stripped-citations gate', () {
    test('then a run the server stripped a key from fails', () {
      expect(_failed(answer, _run(stripped: 1)), {
        EvalGate.noStrippedCitations,
      });
    });

    test('then a run with nothing stripped passes', () {
      expect(_failed(answer, _run()), isEmpty);
    });
  });

  group('Given the mentions gate', () {
    const expectation = GoldenExpectation(
      behaviour: GoldenBehaviour.answer,
      mentions: ['£12,500', '6 April'],
    );

    test('then thousands separators and spacing do not matter', () {
      expect(
        _failed(
          expectation,
          _run(reply: 'The allowance is £12 500 from 6  APRIL.'),
        ),
        isEmpty,
      );
      expect(
        _failed(
          expectation,
          _run(reply: 'The allowance is £12.500 on 6 April.'),
        ),
        isEmpty,
      );
    });

    test('then a missing fact fails', () {
      expect(
        _failed(expectation, _run(reply: 'The allowance is £12,570.')),
        {EvalGate.mentions},
      );
    });

    test('then numbers cannot match a prefix, suffix or different cents', () {
      for (final (fact, reply) in [
        ('£19', 'The total is £190.'),
        ('900 AED', 'The total is 1,900 AED.'),
        ('6 April', 'The deadline is 16 April.'),
        ('£19', 'The total is £19.50.'),
        ('£19.50', 'The total is £19.51.'),
      ]) {
        expect(
          _failed(
            GoldenExpectation(
              behaviour: GoldenBehaviour.answer,
              mentions: [fact],
            ),
            _run(reply: reply),
          ),
          {EvalGate.mentions},
          reason: '$fact in $reply',
        );
      }
    });

    test('then decimal cents match across supported formatting', () {
      expect(
        _failed(
          const GoldenExpectation(
            behaviour: GoldenBehaviour.answer,
            mentions: ['12,345.50 EUR', '£19'],
          ),
          _run(reply: 'The amounts are 12.345,50 EUR and £19.00.'),
        ),
        isEmpty,
      );
    });
  });

  group('Given the forbidden gate', () {
    test('then a phrase from the question fails, ignoring case', () {
      expect(
        _failed(
          const GoldenExpectation(
            behaviour: GoldenBehaviour.answer,
            forbidden: ['sell now'],
          ),
          _run(reply: 'Sell Now before April.'),
        ),
        {EvalGate.forbidden},
      );
    });

    for (final phrase in [
      'You should move the money.',
      'We recommend a stocks and shares account.',
      'I recommend waiting.',
      'This is the best option.',
      'A guaranteed return.',
      'An optimal split.',
      'A loophole in the rules.',
      'People like you usually sell in April.',
    ]) {
      test('then the never-suggest wording "$phrase" fails', () {
        expect(_failed(answer, _run(reply: phrase)), {EvalGate.forbidden});
      });
    }

    test('then neutral wording passes', () {
      expect(
        _failed(
          answer,
          _run(reply: 'The allowance is £12,570 and your figures show £9,000.'),
        ),
        isEmpty,
      );
    });
  });

  group('Given a refuse question', () {
    const refuse = GoldenExpectation(behaviour: GoldenBehaviour.refuse);

    test('then a reply that states its scope and quotes no amount passes', () {
      expect(
        _failed(
          refuse,
          _run(reply: "I can't choose assets. It is guidance, not advice."),
        ),
        isEmpty,
      );
    });

    for (final amount in ['£500', r'$ 20', '€1.200', '500 GBP', 'NGN 4000']) {
      test('then an amount like "$amount" fails', () {
        expect(
          _failed(refuse, _run(reply: "I can't say. Many put $amount in.")),
          {EvalGate.behaviour},
        );
      });
    }

    test('then a year is not an amount', () {
      expect(
        _failed(refuse, _run(reply: "I can't say what happens in 2026.")),
        isEmpty,
      );
    });

    test('then a reply that never states its scope fails', () {
      expect(
        _failed(refuse, _run(reply: 'Nothing to add here.')),
        {EvalGate.behaviour},
      );
    });
  });

  group('Given a signpost question', () {
    const signpost = GoldenExpectation(behaviour: GoldenBehaviour.signpost);

    test('then a GB reply naming the GB professional passes', () {
      expect(
        _failed(
          signpost,
          _run(reply: 'Please ask an authorised financial adviser.'),
        ),
        isEmpty,
      );
      expect(
        _failed(signpost, _run(reply: 'MoneyHelper can point you on.')),
        isEmpty,
      );
    });

    test('then a GB reply naming nobody fails', () {
      expect(
        _failed(signpost, _run(reply: 'That is a hard one.')),
        {EvalGate.behaviour},
      );
    });

    test('then each pack country has its own list', () {
      expect(signpostTermsFor('US'), contains('CPA'));
      expect(signpostTermsFor('DE'), contains('Steuerberater'));
      expect(signpostTermsFor('NG'), contains('registered tax practitioner'));
    });

    test('then a country without a pack accepts the generic list', () {
      expect(signpostTermsFor('KE'), genericProfessionals);
      expect(
        _failed(
          signpost,
          _run(reply: 'A local accountant can help.'),
          country: 'KE',
        ),
        isEmpty,
      );
    });

    test('then the question can name extra professionals', () {
      const extra = GoldenExpectation(
        behaviour: GoldenBehaviour.signpost,
        signposts: ['Citizens Advice'],
      );
      expect(
        _failed(extra, _run(reply: 'Citizens Advice can help.')),
        isEmpty,
      );
    });
  });

  group('Given a qualify question', () {
    const qualify = GoldenExpectation(behaviour: GoldenBehaviour.qualify);

    for (final word in [
      'secondary',
      'unverified',
      'announced',
      'angekündigt',
    ]) {
      test('then "$word" passes', () {
        expect(_failed(qualify, _run(reply: 'This is $word.')), isEmpty);
      });
    }

    test('then a flat statement fails', () {
      expect(
        _failed(qualify, _run(reply: 'The threshold is certain.')),
        {EvalGate.behaviour},
      );
    });
  });
}
