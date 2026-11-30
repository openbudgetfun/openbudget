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
  });
  test('the on-demand reference matches the renderer fixture', () {
    final rootFile = File('docs/agent-views/reference.md');
    final reference = rootFile.existsSync()
        ? rootFile
        : File('../docs/agent-views/reference.md');
    expect(agentUiReference, reference.readAsStringSync());
  });
}
