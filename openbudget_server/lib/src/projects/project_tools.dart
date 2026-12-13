import 'dart:convert';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/agent/mcp/agent_control_tools.dart';
import 'package:openbudget_server/src/agent/views/agent_view_service.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/projects/project_service.dart';
import 'package:openbudget_server/src/projects/purchase_service.dart';
import 'package:serverpod/serverpod.dart';

part 'purchase_tools.dart';

abstract final class ProjectTools {
  static const baseline = 'project_baseline';
  static const simulate = 'forecast_project';
  static const save = 'save_project';
  static const _uuid = {'type': 'string', 'format': 'uuid'};
  static const ProjectJson _text = {
    'type': 'string',
    'minLength': 1,
    'maxLength': 60,
  };
  static const _date = {'type': 'string', 'format': 'date'};
  static const ProjectJson _money = {
    'type': 'integer',
    'minimum': 0,
    'maximum': ProjectForecast.maxMoney,
  };
  static const ProjectJson _plan = {
    'type': 'object',
    'additionalProperties': false,
    'required': [
      'title',
      'currency',
      'start',
      'openingMinor',
      'bufferMinor',
      'scenario',
      'flows',
    ],
    'properties': {
      'title': _text,
      'currency': {'type': 'string'},
      'start': _date,
      'openingMinor': {
        'type': 'integer',
        'maximum': ProjectForecast.maxMoney,
        'minimum': -ProjectForecast.maxMoney,
      },
      'bufferMinor': _money,
      'scenario': _text,
      'flows': {
        'type': 'array',
        'minItems': 1,
        'maxItems': ProjectForecast.maxFlows,
        'items': {
          'type': 'object',
          'additionalProperties': false,
          'required': [
            'phase',
            'label',
            'date',
            'amountMinor',
            'kind',
            'months',
            'optional',
          ],
          'properties': {
            'phase': _text,
            'label': _text,
            'date': _date,
            'amountMinor': {
              'type': 'integer',
              'maximum': ProjectForecast.maxMoney,
              'minimum': 1,
            },
            'kind': {'type': 'string', 'enum': ProjectForecast.kinds},
            'months': {
              'type': 'integer',
              'minimum': 1,
              'maximum': 60,
              'description':
                  'Monthly occurrences including the first, 1 for one-off.',
            },
            'optional': {
              'type': 'boolean',
              'description': 'Include in the scenario only.',
            },
          },
        },
      },
      'deferred': {
        'type': 'object',
        'additionalProperties': false,
        'properties': {
          'due': _date,
          'clear': _date,
          'feeMinor': _money,
          'lateBps': {'type': 'integer', 'minimum': 0, 'maximum': 100000},
        },
      },
    },
  };
  static const List<AgentToolSpec> specs = [
    ...PurchaseTools.specs,
    AgentToolSpec(
      name: baseline,
      title: 'Read project starting cash',
      description: 'Today in this budget, on-budget base currency cash, checking and savings only, and your private draft IDs. No scheduled flows are assumed.',
      properties: {'entityId': _uuid},
      required: ['entityId'],
      level: AgentAccessLevel.read,
    ),
    AgentToolSpec(
      name: simulate,
      title: 'Compare dated project costs',
      description: 'Supply either projectId to reopen a snapshot or a complete plan to simulate edits. Positive minor amounts. Deposits leave cash, refunds and income add cash. Stage payments are one purchase, compared with cash at the first stage and a single deferred payoff with fee and simple annual late interest in basis points. Returns an adjustable private view. No draft or budget changes.',
      properties: {'entityId': _uuid, 'projectId': _uuid, 'plan': _plan},
      required: ['entityId'],
      level: AgentAccessLevel.read,
    ),
    AgentToolSpec(
      name: save,
      title: 'Save private project',
      description: 'Only on request. Save complete assumptions as a new private draft or supply both projectId and current revision to replace one. Never changes the live budget.',
      properties: {
        'entityId': _uuid,
        'projectId': _uuid,
        'revision': {'type': 'integer', 'minimum': 1},
        'plan': _plan,
      },
      required: ['entityId', 'plan'],
      level: AgentAccessLevel.propose,
    ),
  ];

  static bool handles(String name) => specs.any((s) => s.name == name);

  static Future<String> call(
    AgentToolContext context,
    String name,
    ProjectJson args, {
    String? appName,
  }) async {
    if ((name == save || name == PurchaseTools.save) && !context.canPropose) {
      throw ForbiddenException();
    }
    final request = {...args};
    final raw = request.remove('entityId');
    if (raw is! String) throw const FormatException('A budget is required.');
    final entity = UuidValue.withValidation(raw);
    if (context.entityId != null && context.entityId != entity) {
      throw NotFoundException(message: 'Budget not found.');
    }
    final operation = switch (name) {
      PurchaseTools.list => 'list',
      PurchaseTools.save => 'save',
      PurchaseTools.compare =>
        request.containsKey('decision') ? 'simulate' : 'open',
      baseline => 'baseline',
      save => 'save',
      simulate => request.containsKey('projectId') ? 'open' : 'simulate',
      _ => throw const FormatException('Unknown project operation.'),
    };
    final purchase = PurchaseTools.specs.any((s) => s.name == name);
    final run = purchase ? PurchaseService.run : ProjectService.run;
    final result = await run(
      context.session,
      context.userId,
      entity,
      operation,
      request,
    );
    if ((name == simulate || name == PurchaseTools.compare) &&
        result['report'] != null) {
      final view = purchase
          ? PurchaseTools.view(
              result['decision']! as ProjectJson,
              result['report']! as ProjectJson,
            )
          : reportView(
              result['plan']! as ProjectJson,
              result['report']! as ProjectJson,
            );
      final saved = await AgentViewService().save(
        context.session,
        userId: context.userId,
        entityId: entity,
        title: view['title']! as String,
        source: view['document']! as String,
        data: view['data']! as ProjectJson,
        appName: appName,
      );
      result.addAll({
        'view': view,
        'viewId': saved.id.toString(),
        'url': AgentViewService.url(context.session, saved.id!).toString(),
        'expiresAt': saved.expiresAt.toIso8601String(),
      });
    }
    return jsonEncode(result);
  }

  /// Only fixed identifiers enter the program. Labels, currency and figures
  /// are data. Editing the local selection cannot change a draft.
  static ProjectJson reportView(ProjectJson plan, ProjectJson report) {
    final currency = plan['currency']! as String;
    final unit = CurrencyCode.tryParse(currency);
    if (unit == null) {
      throw const FormatException('Unsupported project currency.');
    }
    final scale = BigInt.from(10).pow(unit.decimals).toInt();
    num major(Object? minor) => (minor! as int) / scale;
    final paths = [
      'baseline',
      'staged',
      if (report.containsKey('cash')) 'cash',
      if (report.containsKey('deferred')) 'deferred',
    ];
    final data = <String, Object?>{
      'title': plan['title'],
      'currency': currency,
      'symbol': unit.symbol,
      'options': paths,
      'names': [
        'Baseline',
        plan['scenario'],
        if (paths.contains('cash')) 'Cash now',
        if (paths.contains('deferred')) 'Deferred',
      ],
      'buffer': major(plan['bufferMinor']),
      'warning': report['warning'] ?? '',
      'review': report['openingReview'] ?? '',
      if (report['deferred'] case final ProjectJson payoff) ...{
        'due': (plan['deferred']! as ProjectJson)['due'],
        'clear': (plan['deferred']! as ProjectJson)['clear'],
        'fee': major((plan['deferred']! as ProjectJson)['feeMinor']),
        'interest': major(payoff['interestMinor']),
        'payoff': major(payoff['payoffMinor']),
      },
    };
    final doc = StringBuffer('''
# {title}

<Var name="path" value="staged" />

<Choice bind="path" options={options} labels={names} label="Compare assumptions" />

''');
    for (final key in paths) {
      final path = report[key]! as ProjectJson;
      final rows = path['rows']! as List<ProjectJson>;
      data[key] = {
        'low': major(path['lowMinor']),
        'date': path['lowDate'],
        'gap': major(path['gapMinor']),
        'end': major(path['endMinor']),
        'deadline': path['firstBreach'] ?? path['lowDate'],
        'dates': [plan['start'], for (final r in rows) r['date']],
        'cash': [
          major(plan['openingMinor']),
          for (final r in rows) major(r['cashMinor']),
        ],
      };
      doc.writeln('''
<Show when={path == "$key"}>

<Row equal>

<Stat label="Lowest cash" value={$key.low} format="money" symbol={symbol} />

<Stat label="Buffer shortfall" value={$key.gap} format="money" symbol={symbol} />

<Stat label="Closing cash" value={$key.end} format="money" symbol={symbol} />

</Row>

Low on {$key.date} · Buffer {money(buffer, symbol)} · {currency}

<Show when={$key.gap > 0}>

<Callout kind="warning">

Bring in {money($key.gap, symbol)} more or reduce costs by that amount before the first gap on {$key.deadline}.

</Callout>

</Show>

<Chart type="line" title="Cash after each payment" labels={$key.dates} format="money" symbol={symbol}>
  <Series name="Running cash" values={$key.cash} />
</Chart>

</Show>
''');
    }
    if (report.containsKey('deferred')) {
      doc.writeln('''
Deferred payment due {due}, clearing {clear}. Payoff {money(payoff, symbol)} includes {money(fee, symbol)} fees and {money(interest, symbol)} late interest.
''');
    }
    doc.writeln(
      '''
{review}

{warning}

Guidance only. Costs clear before same-day income. Switching here leaves the project and budget unchanged.''',
    );
    return {'title': plan['title'], 'document': doc.toString(), 'data': data};
  }
}
