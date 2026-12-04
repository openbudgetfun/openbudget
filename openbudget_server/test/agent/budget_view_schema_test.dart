import 'dart:io';

import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/money_guide/agent_ui_reference.dart';
import 'package:openbudget_server/src/money_guide/money_guide_prompt.dart';
import 'package:test/test.dart';

void main() {
  test('the provider can compose a bounded server-resolved view', () {
    final definition = const AgentToolRegistry()
        .definitions(canPropose: true, scopedViews: true)
        .singleWhere(
          (tool) => (tool['function']! as Map)['name'] == 'compose_budget_view',
        );
    final function = definition['function']! as Map;
    final parameters = function['parameters'] as Map;
    final properties = parameters['properties'] as Map;
    expect(parameters['additionalProperties'], false);
    expect(
      properties.keys,
      containsAll([
        'dataset',
        'fields',
        'month',
        'filter',
        'order',
        'document',
      ]),
    );
    expect(properties.keys, isNot(contains('rows')));
    expect(
      MoneyGuidePrompt.staticRules,
      contains('<DataTable rows={envelopes} />'),
    );
    expect(MoneyGuidePrompt.staticRules, contains('*Display'));
    expect(MoneyGuidePrompt.staticRules, contains('<Chart'));
    expect(MoneyGuidePrompt.staticRules, contains('ask_budget_question'));
    expect(
      MoneyGuidePrompt.staticRules,
      contains('<Button action="ask" value="...">'),
    );
  });

  test('the provider can ask a bounded question with buttons', () {
    final definition = const AgentToolRegistry()
        .definitions(canPropose: true, scopedViews: true)
        .singleWhere(
          (tool) => (tool['function']! as Map)['name'] == 'ask_budget_question',
        );
    final function = definition['function']! as Map;
    final parameters = function['parameters'] as Map;
    expect(parameters['additionalProperties'], false);
    expect(parameters['required'], ['question', 'document', 'textFallback']);
    expect(
      (parameters['properties'] as Map).keys,
      containsAll(['question', 'document', 'textFallback']),
    );
    final names = const AgentToolRegistry()
        .definitions(canPropose: true)
        .map((tool) => (tool['function']! as Map)['name']);
    expect(names, isNot(contains('ask_budget_question')));
  });
  test('the on-demand reference matches the renderer fixture', () {
    final rootFile = File('docs/agent-views/reference.md');
    final reference = rootFile.existsSync()
        ? rootFile
        : File('../docs/agent-views/reference.md');
    expect(agentUiReference, reference.readAsStringSync());
  });
}
