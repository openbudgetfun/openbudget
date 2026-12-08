import 'dart:convert';

import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/goals/goal_service.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// The Money guide's tools for life goals.
///
/// The read tools compute only. Setting a goal is a proposal the person
/// applies, which makes the goal's envelope. Every result carries its
/// sources and disclaimer key, so an MCP client that never sees the
/// guide's prompt still gets the guardrails with the numbers.
abstract final class GoalAgentTools {
  static const String templates = 'list_goal_templates';
  static const String plan = 'plan_goal';
  static const String goals = 'list_life_goals';
  static const String incomeIdeas = 'get_income_ideas';
  static const String setGoal = 'propose_set_goal';

  static const Set<String> readNames = {templates, plan, goals, incomeIdeas};

  static bool handles(String name) =>
      readNames.contains(name) || name == setGoal;

  static bool isPropose(String name) => name == setGoal;

  static final List<String> _kinds = [
    for (final kind in LifeGoalKind.values) kind.name,
  ];

  static Map<String, Object?> _uuid(String description) => {
    'type': 'string',
    'format': 'uuid',
    'description': description,
  };

  static Map<String, Object?> _tool(
    String name,
    String description,
    Map<String, Object?> properties,
    List<String> required,
  ) => {
    'type': 'function',
    'function': {
      'name': name,
      'description': description,
      'parameters': {
        'type': 'object',
        'properties': properties,
        'required': required,
        'additionalProperties': false,
      },
    },
  };

  static final Map<String, Object?> _goalProperties = {
    'entityId': _uuid('The entity whose money to plan with.'),
    'kind': {
      'type': 'string',
      'enum': _kinds,
      'description': 'The template, or custom for anything else.',
    },
    'title': {
      'type': 'string',
      'maxLength': GoalService.maxTitleLength,
      'description': "The goal in the person's own words.",
    },
    'answers': {
      'type': 'object',
      'additionalProperties': {'type': 'integer', 'minimum': 0},
      'description':
          'Template answers by input id from list_goal_templates: money in '
          'base-currency minor units, counts as whole numbers, percents in '
          'basis points.',
    },
    'targetMinor': {
      'type': 'integer',
      'minimum': 1,
      'description': 'The target outright, instead of from the answers.',
    },
    'months': {
      'type': 'integer',
      'minimum': 1,
      'maximum': GoalService.maxMonths,
      'description': "Months from now. Omit for the template's default.",
    },
    'savedMinor': {
      'type': 'integer',
      'minimum': 0,
      'description': 'Already set aside for it.',
    },
    'growthBps': {
      'type': 'integer',
      'minimum': 0,
      'maximum': 2000,
      'description':
          'Yearly growth to assume on the savings, only when the person '
          'gives one. Omit for none.',
    },
  };

  static List<Map<String, Object?>> definitions({required bool canPropose}) => [
    _tool(
      templates,
      'List the built-in life goals (travel, investing, a savings target, a '
      'home for parents, a first home, a safety net, custom) with the '
      "figures each asks for, and the goals the entity's own spending "
      'points to, each with why.',
      {'entityId': _uuid('The entity to read.')},
      ['entityId'],
    ),
    _tool(
      plan,
      "Plan a life goal against the entity's own money: the monthly saving "
      "it needs, spare money today, trims from the person's flexible "
      'spending (what they enjoy asked last), the income still missing, how '
      "long it takes at today's pace, 'do you enjoy this?' questions about "
      'their biggest flexible spending, and for investing, growth '
      'illustrations at 2%, 5% and 8%. Never work the arithmetic out '
      'yourself.',
      _goalProperties,
      ['entityId', 'kind'],
    ),
    _tool(
      goals,
      "List the entity's saved goals with what is saved in each goal's "
      'envelope, months left and the monthly saving still needed.',
      {'entityId': _uuid('The entity to read.')},
      ['entityId'],
    ),
    _tool(
      incomeIdeas,
      'Ways to bring more money in (pay review, a better-paid role, extra '
      'hours, tutoring, streaming, video, freelancing, making and selling, '
      'selling unused things, a lodger), each with what it pays from cited '
      'sources, first steps, the catch and UK tax notes, ranked by what the '
      'person said they enjoy; and median pay by kind of work and industry '
      "for the entity's country (GB, US), with the person's sector if known. "
      'General information, never a recommendation for this person.',
      {'entityId': _uuid('The entity to read.')},
      ['entityId'],
    ),
    if (canPropose)
      _tool(
        setGoal,
        'Propose saving a life goal. Applying it makes an envelope in Goals '
        'with a target-by-date goal so the plan funds it each month. This '
        'does not save anything; the person applies the proposal. Plan it '
        'with plan_goal first.',
        _goalProperties,
        ['entityId', 'kind', 'title'],
      ),
  ];

  static Future<String> call(
    Session session, {
    required UuidValue userId,
    required UuidValue? conversationId,
    required String name,
    required Map<String, Object?> args,
  }) async {
    final entity = await _entity(session, userId, args);
    switch (name) {
      case templates:
        final view = await GoalService.start(session, entity);
        return jsonEncode({
          'currencyCode': view.currencyCode,
          'essentialsMonthlyMinor': view.essentialsMonthlyMinor,
          'templates': [
            for (final template in view.templates)
              {
                'kind': template.kind.name,
                'title': template.title,
                'example': template.example,
                'defaultMonths': template.defaultMonths,
                'inputs': [
                  for (final input in template.inputs)
                    {
                      'id': input.id,
                      'label': input.label,
                      'kind': input.kind,
                      'default': ?input.defaultValue,
                      if (input.optional) 'optional': true,
                    },
                ],
              },
          ],
          'suggestions': [
            for (final suggestion in view.suggestions) suggestion.toJson(),
          ],
        });
      case plan:
        final view = await GoalService.plan(session, entity, _request(args));
        return jsonEncode(view.toJson());
      case goals:
        final views = await GoalService.list(session, entity);
        return jsonEncode({
          'goals': [
            for (final view in views)
              {
                'id': view.goal.id?.uuid,
                'kind': view.goal.kind.name,
                'title': view.goal.title,
                'targetMinor': view.goal.targetMinor,
                'currencyCode': view.goal.currencyCode,
                'targetDate': view.goal.targetDate.toIso8601String(),
                'savedMinor': view.savedMinor,
                'monthlyNeededMinor': view.monthlyNeededMinor,
                'monthsLeft': view.monthsLeft,
                'pace': view.pace,
              },
          ],
        });
      case incomeIdeas:
        final view = await GoalService.ideasFor(session, entity);
        return jsonEncode(view.toJson());
      case setGoal:
        final request = _request(args);
        // Check it plans before offering it.
        final planned = await GoalService.plan(session, entity, request);
        final proposal = await AgentProposal.db.insertRow(
          session,
          AgentProposal(
            userId: userId,
            entityId: entity.id!,
            conversationId: conversationId,
            kind: AgentProposalKind.setGoal,
            payloadJson: jsonEncode({'request': request.toJson()}),
            summary:
                'Set the goal "${planned.title}": '
                '${planned.targetMinor} ${planned.currencyCode} minor units '
                'in ${planned.months} months, saving '
                '${planned.monthlyNeededMinor} a month.',
            status: AgentProposalStatus.pending,
          ),
        );
        return jsonEncode({
          'proposalId': proposal.id?.toString(),
          'summary': proposal.summary,
          'status': proposal.status.name,
        });
    }
    return jsonEncode({'error': 'Unknown tool "$name".'});
  }

  static GoalPlanRequest _request(Map<String, Object?> args) {
    final kind = LifeGoalKind.values.asNameMap()[args['kind']];
    if (kind == null) {
      throw ValidationException(message: 'kind must be one of $_kinds.');
    }
    final rawAnswers = args['answers'] ?? const <String, Object?>{};
    if (rawAnswers is! Map) {
      throw ValidationException(message: 'answers must be an object.');
    }
    final answers = <String, int>{};
    for (final entry in rawAnswers.entries) {
      final value = entry.value;
      if (entry.key is! String || value is! int || value < 0) {
        throw ValidationException(
          message: 'Each answer must be a whole number of 0 or more.',
        );
      }
      answers[entry.key as String] = value;
    }
    int? integer(String key) {
      final value = args[key];
      if (value == null) return null;
      if (value is! int) {
        throw ValidationException(message: '$key must be a whole number.');
      }
      return value;
    }

    final title = args['title'];
    if (title != null && title is! String) {
      throw ValidationException(message: 'title must be text.');
    }
    return GoalPlanRequest(
      kind: kind,
      title: title as String?,
      answers: answers,
      targetMinor: integer('targetMinor'),
      months: integer('months'),
      savedMinor: integer('savedMinor'),
      growthBps: integer('growthBps'),
    );
  }

  static Future<Entity> _entity(
    Session session,
    UuidValue userId,
    Map<String, Object?> args,
  ) {
    final raw = args['entityId'];
    if (raw is! String) {
      throw ValidationException(message: 'entityId is required.');
    }
    final UuidValue id;
    try {
      id = UuidValue.withValidation(raw);
    } on FormatException {
      throw ValidationException(message: 'entityId is not a valid id.');
    }
    return requireAgentEntity(session, userId: userId, entityId: id);
  }
}
