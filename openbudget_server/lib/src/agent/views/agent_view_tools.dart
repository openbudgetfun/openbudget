import 'dart:convert';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/agent/agent_tool_registry.dart';
import 'package:openbudget_server/src/agent/mcp/agent_control_tools.dart';
import 'package:openbudget_server/src/agent/views/agent_view_service.dart';
import 'package:openbudget_server/src/agent/views/imagine_view.dart';
import 'package:openbudget_server/src/agent/views/what_if_view.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/imagine/imagine_agent_tools.dart';
import 'package:openbudget_server/src/projects/project_tools.dart';
import 'package:openbudget_server/src/purchase/purchase_baseline.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// Tools that let an outside AI app show the person an interface: a view
/// it writes itself, or a what-if forecast drawn from their budget.
///
/// Each result carries a `view` object (`title`, `document`, `data`). The
/// Kit server renders it into the MCP Apps widget, so Claude, ChatGPT,
/// Gemini and Grok show it inside the chat, and every view is saved so the
/// person can open it in OpenBudget at the result's `url`.
class AgentViewTools {
  AgentViewTools({AgentViewService? views, DateTime Function()? clock})
    : _views = views ?? AgentViewService(clock: clock);

  final AgentViewService _views;

  static const String showView = 'show_view';
  static const String forecastWhatIf = 'forecast_what_if';

  static final _log = ObLogger('AgentViewTools');

  static const String _assumptions =
      'Investment returns are assumptions, not predictions, and can be '
      'negative. Cash earns nothing here and inflation is left out.';

  /// Only saving a private draft needs propose access. No tool posts to the budget.
  static final List<AgentToolSpec> specs = [
    ...ProjectTools.specs,
    const AgentToolSpec(
      name: showView,
      title: 'Show a view',
      description:
          'Show the person an interface you write: figures, charts, '
          'tables, cards and what-ifs they can adjust with sliders and '
          'buttons. Claude, ChatGPT, Gemini and Grok show it inside the '
          'chat; every view is also saved for 90 days and opens in '
          'OpenBudget at the returned url, so share that link too. Read '
          'get_view_guide first for the language. Put figures from other '
          'tools in data (minor units divided into major units) and read '
          'them in the document, and pass symbol="£" (the budget currency '
          'symbol) to every money format. Problems in the document come '
          'back in the result to fix.',
      properties: {
        'title': {
          'type': 'string',
          'maxLength': AgentViewService.maxTitle,
          'description': 'A short title, shown above the view and in links.',
        },
        'document': {
          'type': 'string',
          'description':
              'The view in the agent views language: Markdown with '
              'components such as <Stat>, <Chart>, <Slider> and <Var>.',
        },
        'data': {
          'type': 'object',
          'description':
              'Values the document reads by name, such as '
              '{"months": ["Jan", "Feb"], "spent": [412.5, 380]}.',
        },
        'entityId': {
          'type': 'string',
          'format': 'uuid',
          'description': 'The budget the view is about, if any.',
        },
      },
      required: ['title', 'document'],
      level: AgentAccessLevel.read,
    ),
    AgentToolSpec(
      name: forecastWhatIf,
      title: 'Forecast a what-if',
      description:
          "Forecast the budget's cash and net worth month by month under "
          'up to four what-if scenarios against carrying on as now: a '
          'windfall or big bill (oneOff), a raise, bonus, new cost or side '
          'income (monthly), or investing a lump sum or a monthly amount at '
          'an assumed yearly return (invest, investMonthly). The baseline is '
          "today's cash and the average income and spending of the last "
          'three complete months. Amounts are after tax, in minor units. '
          'Returns each path, when cash would run out, the difference at '
          'the end, and a ready-made view with charts that shows inside '
          'the chat and opens in OpenBudget at the returned url. It never '
          'recommends an investment or product.',
      properties: {
        'entityId': {
          'type': 'string',
          'format': 'uuid',
          'description': 'The budget to forecast.',
        },
        'title': {
          'type': 'string',
          'maxLength': AgentViewService.maxTitle,
          'description': 'The question, such as "What if I got £1m?".',
        },
        'months': {
          'type': 'integer',
          'minimum': 1,
          'maximum': WhatIfLimits.maxMonths,
          'description': 'How far ahead, 60 when left out.',
        },
        'cashMinor': {
          'type': 'integer',
          'description': 'Cash to start from instead of the account balances.',
        },
        'monthlyIncomeMinor': {
          'type': 'integer',
          'minimum': 0,
          'description': 'Monthly take-home pay instead of the average.',
        },
        'scenarios': {
          'type': 'array',
          'minItems': 1,
          'maxItems': WhatIfLimits.maxScenarios,
          'items': {
            'type': 'object',
            'properties': {
              'label': {'type': 'string', 'maxLength': 60},
              'events': {
                'type': 'array',
                'minItems': 1,
                'maxItems': WhatIfLimits.maxEvents,
                'items': {
                  'type': 'object',
                  'properties': {
                    'label': {'type': 'string', 'maxLength': 60},
                    'kind': {
                      'type': 'string',
                      'enum': [
                        for (final kind in WhatIfEventKind.values) kind.name,
                      ],
                    },
                    'amountMinor': {
                      'type': 'integer',
                      'description':
                          'oneOff and monthly: positive is money in, '
                          'negative is money out. invest and investMonthly: '
                          'the positive amount moved from cash.',
                    },
                    'startMonth': {
                      'type': 'integer',
                      'minimum': 1,
                      'description':
                          'The month it happens or starts, 1 for '
                          'next month.',
                    },
                    'months': {
                      'type': 'integer',
                      'minimum': 1,
                      'description':
                          'How long a monthly event lasts; to the end when '
                          'left out.',
                    },
                    'annualReturnBps': {
                      'type': 'integer',
                      'minimum': -WhatIfLimits.maxReturnBps,
                      'maximum': WhatIfLimits.maxReturnBps,
                      'description':
                          'Assumed yearly return for an investment, in basis '
                          'points (500 is 5%). Say it is an assumption.',
                    },
                  },
                  'required': ['label', 'kind', 'amountMinor'],
                  'additionalProperties': false,
                },
              },
            },
            'required': ['label', 'events'],
            'additionalProperties': false,
          },
        },
      },
      required: const ['entityId', 'scenarios'],
      level: AgentAccessLevel.read,
    ),
  ];

  static bool handles(String name) =>
      ProjectTools.handles(name) || name == showView || name == forecastWhatIf;

  /// Whether [name] is a guide tool whose result this class turns into a
  /// view as well, so AI apps show it like their own view tools.
  static bool decorates(String name) => name == ImagineAgentTools.future;

  /// Whether the Kit server shows [name]'s result as a view.
  static bool shows(String name) =>
      name == showView ||
      name == forecastWhatIf ||
      name == ProjectTools.simulate ||
      name == PurchaseTools.compare ||
      decorates(name);

  /// Adds a saved view, its `url` and the `view` object to [text], the
  /// result of the guide tool [name]. A failed result is passed on as it
  /// is, and so is the result when the view cannot be saved: the numbers
  /// matter more than the picture.
  Future<String> decorate(
    AgentToolContext context,
    String name,
    Map<String, Object?> args,
    String text, {
    String? appName,
  }) async {
    final Object? decoded;
    try {
      decoded = jsonDecode(text);
    } on FormatException {
      return text;
    }
    if (decoded is! Map<String, Object?> || decoded.containsKey('error')) {
      return text;
    }
    try {
      final view = ImagineView.of(ImaginedFutureView.fromJson(decoded));
      final title = view.title.length > AgentViewService.maxTitle
          ? view.title.substring(0, AgentViewService.maxTitle)
          : view.title;
      final saved = await _views.save(
        context.session,
        userId: context.userId,
        title: title.trim().isEmpty ? 'An imagined future' : title,
        source: view.source,
        data: view.data,
        entityId: _optionalUuid(args, 'entityId'),
        appName: appName,
      );
      return jsonEncode({
        ...decoded,
        'viewId': saved.id.toString(),
        'url': AgentViewService.url(context.session, saved.id!).toString(),
        'view': view.toJson(),
      });
    } on Object catch (error, stackTrace) {
      _log.warning('Could not save a view of $name', error, stackTrace);
      return text;
    }
  }

  static AgentToolSpec? spec(String name) {
    for (final spec in specs) {
      if (spec.name == name) return spec;
    }
    return null;
  }

  /// Runs [name] for the connection's owner. [appName] is the AI app, to
  /// label the saved view.
  Future<String> call(
    AgentToolContext context,
    String name,
    Map<String, Object?> args, {
    String? appName,
  }) async {
    try {
      if (ProjectTools.handles(name)) {
        return await ProjectTools.call(context, name, args, appName: appName);
      }
      final result = switch (name) {
        showView => await _show(context, args, appName),
        forecastWhatIf => await _forecast(context, args, appName),
        _ => {'error': 'Unknown tool "$name".'},
      };
      return jsonEncode(result);
    } on ValidationException catch (error) {
      return _error(error.message);
    } on NotFoundException catch (error) {
      return _error(error.message);
    } on FormatException catch (error) {
      return _error('The arguments were not valid: ${error.message}');
    } on Object catch (error, stackTrace) {
      _log.severe('View tool $name failed', error, stackTrace);
      return _error('The tool failed unexpectedly.');
    }
  }

  Future<Map<String, Object?>> _show(
    AgentToolContext context,
    Map<String, Object?> args,
    String? appName,
  ) async {
    final title = _text(args, 'title');
    final source = _text(args, 'document');
    final data = args['data'];
    if (data != null && data is! Map<String, Object?>) {
      throw const FormatException('data must be an object');
    }
    final saved = await _views.save(
      context.session,
      userId: context.userId,
      title: title,
      source: source,
      data: (data as Map<String, Object?>?) ?? const {},
      entityId: _optionalUuid(args, 'entityId'),
      appName: appName,
    );
    final url = AgentViewService.url(context.session, saved.id!);
    return {
      'viewId': saved.id.toString(),
      'url': url.toString(),
      'expiresAt': saved.expiresAt.toIso8601String(),
      'view': {
        'title': saved.title,
        'document': saved.source,
        'data': ?data,
      },
      'note':
          'The view is saved. Share the url so the person can open it in '
          'OpenBudget.',
    };
  }

  Future<Map<String, Object?>> _forecast(
    AgentToolContext context,
    Map<String, Object?> args,
    String? appName,
  ) async {
    final session = context.session;
    final entityId = _optionalUuid(args, 'entityId');
    if (entityId == null) throw const FormatException('entityId is required');
    final entity = await requireAgentEntity(
      session,
      userId: context.userId,
      entityId: entityId,
    );
    final months = _optionalInt(args, 'months') ?? 60;
    final scenarios = _scenarios(args['scenarios']);
    final base = await PurchaseBaselineReader.read(
      session,
      entity,
      cashOverrideMinor: _optionalInt(args, 'cashMinor'),
      takeHomeOverrideMinor: _optionalInt(args, 'monthlyIncomeMinor'),
    );
    final ScenarioForecast forecast;
    try {
      forecast = forecastScenarios(
        baseline: base.baseline,
        scenarios: scenarios,
        months: months,
      );
      // The core checks its limits with ArgumentError; here they are the
      // model's arguments, so they go back to it as a tool error.
      // ignore: avoid_catching_errors
    } on ArgumentError catch (error) {
      throw FormatException('${error.name} ${error.message}');
    }

    final title = switch (args['title']) {
      final String text when text.trim().isNotEmpty => text.trim(),
      _ => 'What if: ${scenarios.map((s) => s.label).join(' or ')}',
    };
    final today = EntityClock.today(entity);
    final view = WhatIfView.of(
      forecast,
      title: title.length > AgentViewService.maxTitle
          ? title.substring(0, AgentViewService.maxTitle)
          : title,
      start: DateTime.utc(today.year, today.month),
    );
    final saved = await _views.save(
      session,
      userId: context.userId,
      title: view.title,
      source: view.source,
      data: view.data,
      entityId: entityId,
      appName: appName,
    );
    final todayEnd = forecast.today.end;
    return {
      'currencyCode': forecast.currencyCode,
      'months': forecast.months,
      'baseline': {
        'cashMinor': base.baseline.cashMinor,
        'monthlyIncomeMinor': base.baseline.monthlyIncomeMinor,
        'monthlySpendingMinor': base.baseline.monthlySpendingMinor,
        'monthlySurplusMinor': forecast.monthlySurplusMinor,
        'otherAssetsMinor': base.baseline.otherAssetsMinor,
      },
      'today': _summary(forecast.today, todayEnd),
      'scenarios': [
        for (final path in forecast.scenarios) _summary(path, todayEnd),
      ],
      'yearly': _yearly(forecast),
      'notes': [
        'Month ends can hide a shortfall before payday. Use forecast_project for dated payments.',
        ...base.notes,
        _assumptions,
      ],
      'disclaimer':
          'Guidance to help the person think, not regulated financial '
          'advice. Do not recommend a specific investment or product.',
      'viewId': saved.id.toString(),
      'url': AgentViewService.url(session, saved.id!).toString(),
      'view': view.toJson(),
    };
  }

  static Map<String, Object?> _summary(ForecastPath path, ForecastPoint today) {
    final end = path.end;
    return {
      'label': path.label,
      'endCashMinor': end.cashMinor,
      'endInvestedMinor': end.investedMinor,
      'endNetWorthMinor': end.netWorthMinor,
      'netWorthDifferenceMinor': end.netWorthMinor - today.netWorthMinor,
      'lowestCashMinor': path.lowestCashMinor,
      'firstMonthCashBelowZero': ?path.firstMonthCashBelowZero,
    };
  }

  /// Net worth every 12 months, so the model can talk about years without
  /// reading every month.
  static List<Map<String, Object?>> _yearly(ScenarioForecast forecast) => [
    for (var m = 12; m <= forecast.months; m += 12)
      {
        'month': m,
        'todayNetWorthMinor': forecast.today.points[m].netWorthMinor,
        'scenarioNetWorthMinor': [
          for (final path in forecast.scenarios) path.points[m].netWorthMinor,
        ],
      },
  ];

  static List<WhatIfScenario> _scenarios(Object? raw) {
    if (raw is! List || raw.isEmpty) {
      throw const FormatException('scenarios must be a non-empty list');
    }
    return [
      for (final item in raw)
        if (item is Map<String, Object?>)
          WhatIfScenario(
            label: _text(item, 'label', max: 60),
            events: _events(item['events']),
          )
        else
          throw const FormatException('each scenario must be an object'),
    ];
  }

  static List<WhatIfEvent> _events(Object? raw) {
    if (raw is! List || raw.isEmpty) {
      throw const FormatException('events must be a non-empty list');
    }
    return [
      for (final item in raw)
        if (item is Map<String, Object?>)
          WhatIfEvent(
            label: _text(item, 'label', max: 60),
            kind: WhatIfEventKind.values.firstWhere(
              (kind) => kind.name == item['kind'],
              orElse: () => throw FormatException(
                'kind must be one of '
                '${WhatIfEventKind.values.map((k) => k.name).join(', ')}',
              ),
            ),
            amountMinor: _requiredInt(item, 'amountMinor'),
            startMonth: _optionalInt(item, 'startMonth') ?? 1,
            months: _optionalInt(item, 'months'),
            annualReturnBps: _optionalInt(item, 'annualReturnBps') ?? 0,
          )
        else
          throw const FormatException('each event must be an object'),
    ];
  }

  static String _text(Map<String, Object?> args, String key, {int? max}) {
    final value = args[key];
    if (value is! String || value.trim().isEmpty) {
      throw FormatException('$key is required');
    }
    final text = value.trim();
    if (max != null && text.length > max) {
      throw FormatException('$key must be at most $max characters');
    }
    return text;
  }

  static int _requiredInt(Map<String, Object?> args, String key) =>
      _optionalInt(args, key) ?? (throw FormatException('$key is required'));

  static int? _optionalInt(Map<String, Object?> args, String key) {
    final value = args[key];
    if (value == null) return null;
    if (value is int) return value;
    if (value is double && value == value.roundToDouble()) {
      return value.toInt();
    }
    throw FormatException('$key must be a whole number');
  }

  static UuidValue? _optionalUuid(Map<String, Object?> args, String key) {
    final value = args[key];
    if (value == null) return null;
    if (value is! String) throw FormatException('$key must be a uuid');
    try {
      return UuidValue.withValidation(value);
    } on FormatException {
      throw FormatException('$key must be a uuid');
    }
  }

  static String _error(String message) => jsonEncode({'error': message});
}
