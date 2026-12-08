import 'dart:convert';

import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/goals/goal_service.dart';
import 'package:openbudget_server/src/imagine/imagine_service.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// The Money guide's tools for imagined futures.
///
/// All three compute only and change nothing. Every result carries its
/// assumptions, sources and disclaimer key, so an MCP client that never
/// sees the guide's prompt still gets the guardrails with the numbers.
abstract final class ImagineAgentTools {
  static const String ideas = 'list_imagine_ideas';
  static const String future = 'imagine_future';
  static const String takeHome = 'estimate_take_home';

  static const Set<String> names = {ideas, future, takeHome};

  static bool handles(String name) => names.contains(name);

  static final List<String> _kinds = [
    for (final kind in ImagineChangeKind.values) kind.name,
  ];

  static final List<String> _works = [
    for (final kind in ImagineWorkKind.values) kind.name,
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

  static final Map<String, Object?> _change = {
    'type': 'object',
    'properties': {
      'kind': {
        'type': 'string',
        'enum': _kinds,
        'description':
            'salary: pay becomes amountMinor a year before tax. raise: pay '
            'changes by bps (negative for less). extraIncome: amountMinor a '
            'month more before tax. pause: no pay for months. newCost: '
            'amountMinor a month. lifestyle: wants change by bps. bigCost: '
            'amountMinor once, wanted within months.',
      },
      'label': {
        'type': 'string',
        'maxLength': ImagineService.maxTitleLength,
        'description': "The change in the person's words.",
      },
      'amountMinor': {
        'type': 'integer',
        'minimum': 0,
        'description': 'Base-currency minor units.',
      },
      'bps': {'type': 'integer', 'description': 'Basis points.'},
      'startMonth': {
        'type': 'integer',
        'minimum': 0,
        'description': 'Months from now before it starts. Omit for now.',
      },
      'months': {
        'type': 'integer',
        'minimum': 1,
        'maximum': ImagineService.maxMonths,
        'description':
            'How long it lasts, or for bigCost the months within '
            'which it is wanted. Omit for good.',
      },
      'work': {'type': 'string', 'enum': _works},
      'essential': {
        'type': 'boolean',
        'description': 'A new cost that is a need, not a want.',
      },
      'keepsValue': {
        'type': 'boolean',
        'description': 'A big cost that leaves an asset, such as a home.',
      },
    },
    'required': ['kind', 'label'],
    'additionalProperties': false,
  };

  static List<Map<String, Object?>> definitions() => [
    _tool(
      ideas,
      'List the ready-made imagined futures (earn a million, a raise, '
      'another job at median pay, professional football, a four-day week, '
      'time off, building a house, building a city) with the figures each '
      'asks for and their sourced reference figures in the base currency.',
      {'entityId': _uuid('The entity to read.')},
      ['entityId'],
    ),
    _tool(
      future,
      "Imagine a different future against the entity's own money: take-home "
      'pay and every tax and contribution today and imagined, the whole '
      "month's budget line by line, cash and net worth each year, and for "
      'each big cost when today and the imagined future would meet it, the '
      'monthly saving and the pay before tax it would need in time. Use an '
      'ideaId with answers, changes, or both. Never work the arithmetic out '
      'yourself. An estimate to imagine with, not advice.',
      {
        'entityId': _uuid('The entity whose money to imagine with.'),
        'title': {'type': 'string', 'maxLength': ImagineService.maxTitleLength},
        'ideaId': {
          'type': 'string',
          'description': 'An id from list_imagine_ideas.',
        },
        'answers': {
          'type': 'object',
          'additionalProperties': {'type': 'integer'},
          'description':
              'Idea answers by input id: money in base-currency minor units, '
              'percents in basis points, choices as an index.',
        },
        'changes': {
          'type': 'array',
          'maxItems': ImagineService.maxChanges,
          'items': _change,
        },
        'currentGrossAnnualMinor': {
          'type': 'integer',
          'minimum': 0,
          'description':
              "Today's pay a year before tax, only when the person gives it.",
        },
        'years': {
          'type': 'integer',
          'minimum': 1,
          'maximum': ImagineService.maxYears,
        },
      },
      ['entityId'],
    ),
    _tool(
      takeHome,
      'Estimate take-home pay on a pay before tax a year in the '
      "entity's country (GB, US, DE, NG): each tax and contribution, the "
      'effective and marginal rate, the tax year and what is left out. An '
      'estimate, not a payslip or a return.',
      {
        'entityId': _uuid('The entity whose country to use.'),
        'grossAnnualMinor': {
          'type': 'integer',
          'minimum': 0,
          'description': 'Pay a year before tax, base-currency minor units.',
        },
        'work': {'type': 'string', 'enum': _works},
      },
      ['entityId', 'grossAnnualMinor'],
    ),
  ];

  static Future<String> call(
    Session session, {
    required UuidValue userId,
    required String name,
    required Map<String, Object?> args,
  }) async {
    final entity = await _entity(session, userId, args);
    switch (name) {
      case ideas:
        final view = await ImagineService.start(session, entity);
        return jsonEncode(view.toJson());
      case future:
        final view = await ImagineService.imagine(
          session,
          entity,
          _request(args),
        );
        return jsonEncode(view.toJson());
      case takeHome:
        final gross = _int(args, 'grossAnnualMinor');
        if (gross == null) {
          throw ValidationException(message: 'grossAnnualMinor is required.');
        }
        final view = ImagineService.takeHome(
          entity,
          gross,
          work: _workOf(args['work']) ?? ImagineWorkKind.employed,
        );
        return jsonEncode({
          ...view.toJson(),
          'disclaimerKey': GoalService.disclaimerKey(entity),
        });
    }
    return jsonEncode({'error': 'Unknown tool "$name".'});
  }

  static int? _int(Map<String, Object?> args, String key) {
    final value = args[key];
    if (value == null) return null;
    if (value is! int) {
      throw ValidationException(message: '$key must be a whole number.');
    }
    return value;
  }

  static ImagineWorkKind? _workOf(Object? raw) {
    if (raw == null) return null;
    final work = ImagineWorkKind.values.asNameMap()[raw];
    if (work == null) {
      throw ValidationException(message: 'work must be one of $_works.');
    }
    return work;
  }

  static ImagineRequest _request(Map<String, Object?> args) {
    final rawAnswers = args['answers'] ?? const <String, Object?>{};
    if (rawAnswers is! Map) {
      throw ValidationException(message: 'answers must be an object.');
    }
    final answers = <String, int>{};
    for (final entry in rawAnswers.entries) {
      if (entry.key is! String || entry.value is! int) {
        throw ValidationException(
          message: 'Each answer must be a whole number.',
        );
      }
      answers[entry.key as String] = entry.value as int;
    }
    final rawChanges = args['changes'] ?? const <Object?>[];
    if (rawChanges is! List) {
      throw ValidationException(message: 'changes must be a list.');
    }
    final changes = <ImaginedChangeInput>[];
    for (final raw in rawChanges) {
      if (raw is! Map) {
        throw ValidationException(message: 'Each change must be an object.');
      }
      final change = raw.cast<String, Object?>();
      final kind = ImagineChangeKind.values.asNameMap()[change['kind']];
      if (kind == null) {
        throw ValidationException(message: 'kind must be one of $_kinds.');
      }
      final label = change['label'];
      if (label is! String) {
        throw ValidationException(message: 'Each change needs a label.');
      }
      bool flag(String key) {
        final value = change[key];
        if (value == null) return false;
        if (value is! bool) {
          throw ValidationException(message: '$key must be true or false.');
        }
        return value;
      }

      changes.add(
        ImaginedChangeInput(
          kind: kind,
          label: label,
          amountMinor: _int(change, 'amountMinor') ?? 0,
          bps: _int(change, 'bps') ?? 0,
          startMonth: _int(change, 'startMonth') ?? 0,
          months: _int(change, 'months'),
          work: _workOf(change['work']) ?? ImagineWorkKind.employed,
          essential: flag('essential'),
          keepsValue: flag('keepsValue'),
        ),
      );
    }
    final title = args['title'];
    if (title != null && title is! String) {
      throw ValidationException(message: 'title must be text.');
    }
    final ideaId = args['ideaId'];
    if (ideaId != null && ideaId is! String) {
      throw ValidationException(message: 'ideaId must be text.');
    }
    return ImagineRequest(
      title: title as String?,
      ideaId: ideaId as String?,
      answers: answers,
      changes: changes,
      currentGrossAnnualMinor: _int(args, 'currentGrossAnnualMinor'),
      years: _int(args, 'years'),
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
    return requireOwnedEntity(session, userId: userId, entityId: id);
  }
}
