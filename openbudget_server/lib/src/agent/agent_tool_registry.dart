import 'dart:convert';

import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/budget/budget_month_service.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/entities/entity_clock.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/goals/goal_agent_tools.dart';
import 'package:openbudget_server/src/imagine/imagine_agent_tools.dart';
import 'package:openbudget_server/src/money_guide/agent_ui_reference.dart';
import 'package:openbudget_server/src/money_guide/guidance_block.dart';
import 'package:openbudget_server/src/money_guide/search_knowledge.dart';
import 'package:openbudget_server/src/notices/notice_service.dart';
import 'package:openbudget_server/src/projects/project_tools.dart';
import 'package:openbudget_server/src/purchase/purchase_agent_tools.dart';
import 'package:openbudget_server/src/reports/net_worth_service.dart';
import 'package:openbudget_server/src/reports/report_service.dart';
import 'package:openbudget_server/src/tax/tax_service.dart';
import 'package:openbudget_server/src/tax/tax_summary_service.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// Everything a tool may read or write for one turn.
///
/// [userId] is the only authority the tools trust. The Serverpod session is
/// just the database connection, so a future MCP server can reuse the same
/// registry without an authenticated endpoint session.
class AgentToolContext {
  const AgentToolContext({
    required this.session,
    required this.userId,
    required this.canPropose,
    this.conversationId,
    this.entityId,
  });

  final Session session;
  final UuidValue userId;
  final bool canPropose;
  final UuidValue? conversationId;
  final UuidValue? entityId;
}

/// The assistant's read and propose tools.
///
/// Tools never apply a change. The propose tools insert a pending
/// [AgentProposal] that the user applies or dismisses from the endpoint.
///
/// Reads go through the same services the app uses: the envelope month view
/// from [BudgetMonthService], the tax position from [TaxService], net worth
/// from [NetWorthService]. Every money value is reported as a `*Minor` integer
/// next to an explicit ISO currency code; plan amounts are in the entity's
/// base currency.
class AgentToolRegistry {
  const AgentToolRegistry();

  static final _log = ObLogger('AgentToolRegistry');

  /// Tools whose result carries a `view` the app can show.
  ///
  /// They are offered only to an entity-scoped conversation, never to an
  /// external MCP client.
  static const Set<String> viewToolNames = {
    'compose_budget_view',
    'ask_budget_question',
  };

  static const int _defaultSearchLimit = 25;
  static const int _maxSearchLimit = 50;

  /// The OpenAI function-tool definitions for this deployment.
  ///
  /// Propose tools appear only when [canPropose] is true, so a read-only
  /// deployment never offers the model a change it cannot make. View tools
  /// are offered only for an entity-scoped conversation, where knowledge
  /// and transaction searches default to the conversation's entity.
  List<Map<String, Object?>> definitions({
    required bool canPropose,
    bool scopedViews = false,
  }) => [
    if (scopedViews) ...[
      for (final spec in ProjectTools.specs)
        if (canPropose || spec.name != ProjectTools.save)
          _tool(
            name: spec.name,
            description: spec.description,
            properties: spec.properties,
            required: spec.required,
          ),
      _tool(
        name: 'compose_budget_view',
        description: 'Build a server-resolved envelope funding dataset and attach an optional untrusted Agent UI Markdown document. Bind the rows as envelopes.',
        properties: {
          'dataset': {
            'type': 'string',
            'enum': ['envelope_funding'],
          },
          'fields': {
            'type': 'array',
            'items': {
              'type': 'string',
              'enum': [
                'assignedMinor',
                'availableMinor',
                'goalUnderfundedMinor',
              ],
            },
            'minItems': 1,
            'maxItems': 3,
            'uniqueItems': true,
          },
          'month': {
            'type': 'integer',
            'description': 'Plan month as yyyymm; omit for current month.',
          },
          'filter': {
            'type': 'string',
            'enum': ['all', 'underfunded'],
          },
          'order': {
            'type': 'string',
            'enum': ['name', 'underfundedDescending'],
          },
          'document': _stringSchema(
            'Optional Agent UI Markdown, with no invented financial facts. Example: <DataTable rows={envelopes} />',
          ),
        },
        required: ['dataset', 'fields', 'filter', 'order'],
      ),
      _tool(
        name: 'ask_budget_question',
        description:
            'Ask one short question with buttons when a chart or budget '
            'answer needs a detail you do not have, such as which month to '
            'show, or when you need evidence to classify a receipt or payment. '
            'Put one suggested reply per <Button action="ask" value="..."> or '
            '<Pressable action="ask" ...> in document; the app sends the '
            'pressed value back as the next message. Use textFallback when '
            'the document cannot render.',
        properties: {
          'question': _stringSchema(
            "The one question, in the person's language. Keep it short.",
          ),
          'document': _stringSchema(
            'Agent UI Markdown with one or more <Button action="ask" '
            'value="..."> answers. Example: <Row><Button action="ask" '
            'value="2026-11">November 2026</Button><Button action="ask" '
            'value="2026-10">October 2026</Button></Row>',
          ),
          'textFallback': _stringSchema(
            'Plain text with the same question and choices, shown when the '
            'document cannot render.',
          ),
        },
        required: ['question', 'document', 'textFallback'],
      ),
      _tool(
        name: 'get_agent_ui_reference',
        description: 'Read the complete Agent UI Markdown language reference before composing a custom document.',
        properties: const {},
      ),
    ],
    _tool(
      name: 'list_entities',
      description:
          'List the entities (households, sole traders, companies) the user '
          'owns, with their base currency. Start here when you do not know '
          'which entity the user means.',
      properties: const {},
    ),
    _tool(
      name: 'list_envelopes',
      description:
          "Read one month of an entity's envelope plan: every envelope's "
          'assigned, carryover, activity and available amounts in base-currency '
          'minor units, plus Ready to Assign and income.',
      properties: {
        'entityId': _uuidSchema('The entity to read.'),
        'month': {
          'type': 'integer',
          'description':
              'The plan month as yyyymm, such as 202611. Omit for the '
              "entity's current month.",
        },
      },
      required: ['entityId'],
    ),
    _tool(
      name: 'search_transactions',
      description:
          "Search one entity's transactions by text, date range or both. "
          'Returns at most 50 matches, newest first. Amounts carry both the '
          'account currency and the base currency.',
      properties: {
        'entityId': _uuidSchema(
          scopedViews
              ? 'Defaults to the current entity.'
              : 'The entity to search.',
        ),
        'query': _stringSchema(
          'Text to look for in the description or memo, case-insensitive.',
        ),
        'fromDate': _stringSchema(
          'Only transactions on or after this ISO 8601 date.',
        ),
        'toDate': _stringSchema(
          'Only transactions before this ISO 8601 date. A plain date '
          'includes that whole day.',
        ),
        'limit': {
          'type': 'integer',
          'minimum': 1,
          'maximum': _maxSearchLimit,
          'description': 'How many matches to return, 1 to $_maxSearchLimit.',
        },
      },
      required: [if (!scopedViews) 'entityId'],
    ),
    _tool(
      name: 'get_tax_report',
      description:
          "Compute the entity's tax report for a tax year. Cite the report's "
          'sources and assumptions in the answer.',
      properties: {
        'entityId': _uuidSchema('The entity whose tax position to read.'),
        'startYear': {
          'type': 'integer',
          'minimum': 1900,
          'maximum': 2200,
          'description':
              'The calendar year the tax year starts in. Omit for the '
              'current tax year.',
        },
      },
      required: ['entityId'],
    ),
    _tool(
      name: 'list_tax_categories',
      description:
          'List the tax category codes available to this entity, with their '
          'labels and where they land on the return.',
      properties: {
        'entityId': _uuidSchema('The entity whose categories to list.'),
      },
      required: ['entityId'],
    ),
    _tool(
      name: 'search_knowledge',
      description:
          "Find OpenBudget's sourced knowledge cards on bookkeeping, "
          'accounting workflows, tax, crypto, budgeting and money basics. '
          'Call it before explaining an accounting workflow or stating a '
          'rule, rate, threshold, allowance or deadline. Use short English '
          'topic keywords and add the official local term when known. Pass '
          'ids to read cards listed in the brief.',
      properties: {
        'entityId': _uuidSchema(
          scopedViews
              ? 'Defaults to the current entity.'
              : 'The entity the question is about.',
        ),
        'query': _stringSchema('The search query, in English.'),
        'ids': {
          'type': 'array',
          'items': {'type': 'string'},
          'maxItems': 4,
          'description': 'Card ids to read directly, at most 4.',
        },
        'country': _stringSchema(
          "ISO country code. Omit for the entity's country.",
        ),
        'taxYear': {
          'type': 'integer',
          'description':
              'Start year of the tax year. Omit for the current one.',
        },
      },
      required: [if (!scopedViews) 'entityId'],
    ),
    _tool(
      name: 'get_net_worth',
      description:
          'Read net worth in minor units of a reporting currency, with '
          'assets, liabilities, per-entity and per-currency breakdowns. '
          'Omit the entity to cover every entity the user includes in net '
          'worth.',
      properties: {
        'entityId': _uuidSchema(
          'One entity to read. Omit for the user whole net-worth scope.',
        ),
        'currencyCode': _stringSchema(
          'ISO 4217 reporting currency. Omit to use the user setting.',
        ),
      },
    ),
    _tool(
      name: 'get_spending_summary',
      description:
          'Summarise up to 12 months of income and spending per envelope and '
          'category group: totals, monthly averages and a trend.',
      properties: {
        'entityId': _uuidSchema('The entity to summarise.'),
        'months': {
          'type': 'integer',
          'minimum': 1,
          'maximum': 12,
          'description':
              'How many whole months to include, 1 to 12. Defaults to 12.',
        },
      },
      required: ['entityId'],
    ),
    _tool(
      name: 'get_tax_calendar',
      description:
          "List the entity's upcoming tax deadlines from the pack, or the "
          'tax-year end for a country without a pack.',
      properties: {
        'entityId': _uuidSchema('The entity whose calendar to read.'),
      },
      required: ['entityId'],
    ),
    _tool(
      name: 'list_notices',
      description:
          "List the entity's tracked fine, penalty and fee notices: what "
          'each costs now, until when, what missing that date costs, and '
          'every dated action. Call it before discussing a parking ticket, '
          'speeding notice, late fee or bank charge.',
      properties: {
        'entityId': _uuidSchema('The entity whose notices to read.'),
        'includeClosed': {
          'type': 'boolean',
          'description': 'Also list paid, cancelled and closed notices.',
        },
      },
      required: ['entityId'],
    ),
    _tool(
      name: 'review_fines_and_fees',
      description:
          'Total the fines and fees paid over the last months per currency, '
          'what paying early or on time could have kept (a ceiling), what '
          'tracked notices kept, and the monthly figure, with the '
          'assumptions behind each saving.',
      properties: {
        'entityId': _uuidSchema('The entity to review.'),
        'months': {
          'type': 'integer',
          'minimum': 1,
          'maximum': NoticeService.maxReviewMonths,
          'description': 'Months to cover, ending today. Defaults to 12.',
        },
      },
      required: ['entityId'],
    ),
    _tool(
      name: 'get_tax_summary',
      description:
          'Read the tax-ready summary totals (U8) for any country, with '
          'citeAs for each sourced figure.',
      properties: {
        'entityId': _uuidSchema('The entity whose summary to read.'),
        'startYear': {
          'type': 'integer',
          'minimum': 1900,
          'maximum': 2200,
          'description':
              'The calendar year the tax year starts in. Omit for the '
              'current tax year.',
        },
      },
      required: ['entityId'],
    ),
    ...PurchaseAgentTools.definitions(canPropose: canPropose),
    ...GoalAgentTools.definitions(canPropose: canPropose),
    ...ImagineAgentTools.definitions(),
    if (canPropose) ...[
      _tool(
        name: 'propose_move_money',
        description:
            'Propose moving money between two envelopes in one month. This '
            'does not move anything; the user applies the proposal. Amounts '
            'are in the entity base-currency minor units.',
        properties: {
          'entityId': _uuidSchema('The entity whose plan to change.'),
          'fromEnvelopeId': _uuidSchema('The envelope to take money from.'),
          'toEnvelopeId': _uuidSchema('The envelope to give money to.'),
          'amountMinor': {
            'type': 'integer',
            'minimum': 1,
            'description': 'How much to move, in base-currency minor units.',
          },
          'month': {
            'type': 'integer',
            'description': 'The plan month as yyyymm, such as 202611.',
          },
          'reason': _stringSchema('Why this move helps, in one sentence.'),
        },
        required: [
          'entityId',
          'fromEnvelopeId',
          'toEnvelopeId',
          'amountMinor',
          'month',
          'reason',
        ],
      ),
      _tool(
        name: 'propose_transaction_tax_category',
        description:
            "Propose setting one transaction line's tax category. This does "
            'not change the transaction; the user applies the proposal. '
            'The search_transactions tool reports the line ids.',
        properties: {
          'transactionLineId': _uuidSchema('The transaction line to code.'),
          'code': _stringSchema('The tax category code to set.'),
          'businessUsePercent': {
            'type': 'integer',
            'minimum': 0,
            'maximum': 100,
            'description': 'The business-use share, from 0 to 100 percent.',
          },
          'reason': _stringSchema('Why this category fits, in one sentence.'),
        },
        required: ['transactionLineId', 'code', 'reason'],
      ),
      _tool(
        name: 'propose_envelope_tax_category',
        description:
            "Propose setting one envelope's default tax category. This does "
            'not change the envelope; the user applies the proposal.',
        properties: {
          'envelopeId': _uuidSchema('The envelope to change.'),
          'code': _stringSchema('The tax category code to set as the default.'),
          'reason': _stringSchema('Why this category fits, in one sentence.'),
        },
        required: ['envelopeId', 'code', 'reason'],
      ),
    ],
  ];

  /// Runs one tool and returns a compact JSON string.
  ///
  /// A bad argument, an unknown tool or an unexpected failure becomes
  /// `{"error": "..."}` so the model can correct itself instead of ending the
  /// turn.
  Future<String> call(
    AgentToolContext context,
    String name,
    Map<String, Object?> args,
  ) async {
    try {
      return await _dispatch(context, name, args);
    } on ValidationException catch (error) {
      return _error(error.message);
    } on NotFoundException catch (error) {
      return _error(error.message);
    } on ForbiddenException catch (error) {
      return _error(error.message);
    } on TaxRulesUnavailableException catch (error) {
      return _error(error.message);
    } on FxRateUnavailableException catch (error) {
      return _error(error.message);
    } on FormatException catch (error) {
      return _error('The arguments were not valid: ${error.message}');
    } on AgentProviderUnavailableException catch (error) {
      return _error(error.message);
    } on Object catch (error, stackTrace) {
      _log.severe('Agent tool $name failed', error, stackTrace);
      return _error('The tool failed unexpectedly.');
    }
  }

  Future<String> _dispatch(
    AgentToolContext context,
    String name,
    Map<String, Object?> args,
  ) {
    if (_isProposeTool(name) && !context.canPropose) {
      throw ValidationException(
        message: 'The propose tools are not available.',
      );
    }
    if ((viewToolNames.contains(name) || name == 'get_agent_ui_reference') &&
        context.entityId == null) {
      return Future.value(_error('Unknown tool "$name".'));
    }

    return switch (name) {
      'list_entities' => _listEntities(context),
      'compose_budget_view' => _composeBudgetView(context, args),
      'ask_budget_question' => _askBudgetQuestion(context, args),
      'get_agent_ui_reference' => _getAgentUiReference(context, args),
      'list_envelopes' => _listEnvelopes(context, args),
      'search_transactions' => _searchTransactions(context, args),
      'get_tax_report' => _getTaxReport(context, args),
      'search_knowledge' => _searchKnowledge(context, args),
      'list_tax_categories' => _listTaxCategories(context, args),
      'get_net_worth' => _getNetWorth(context, args),
      'get_spending_summary' => _getSpendingSummary(context, args),
      'get_tax_calendar' => _getTaxCalendar(context, args),
      'get_tax_summary' => _getTaxSummary(context, args),
      'list_notices' => _listNotices(context, args),
      'review_fines_and_fees' => _reviewFinesAndFees(context, args),
      'propose_move_money' => _proposeMoveMoney(context, args),
      'propose_transaction_tax_category' => _proposeTransactionTaxCategory(
        context,
        args,
      ),
      'propose_envelope_tax_category' => _proposeEnvelopeTaxCategory(
        context,
        args,
      ),
      _ when context.entityId != null && ProjectTools.handles(name) =>
        ProjectTools.call(context, name, args),
      _ when PurchaseAgentTools.handles(name) => PurchaseAgentTools.call(
        context.session,
        userId: context.userId,
        conversationId: context.conversationId,
        name: name,
        args: args,
      ),
      _ when GoalAgentTools.handles(name) => GoalAgentTools.call(
        context.session,
        userId: context.userId,
        conversationId: context.conversationId,
        name: name,
        args: args,
      ),
      _ when ImagineAgentTools.handles(name) => ImagineAgentTools.call(
        context.session,
        userId: context.userId,
        name: name,
        args: args,
      ),
      _ => Future.value(_error('Unknown tool "$name".')),
    };
  }

  static bool _isProposeTool(String name) => switch (name) {
    'propose_move_money' ||
    'propose_transaction_tax_category' ||
    'propose_envelope_tax_category' => true,
    _ => PurchaseAgentTools.isPropose(name) || GoalAgentTools.isPropose(name),
  };

  Future<String> _getAgentUiReference(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    if (args.isNotEmpty) {
      throw ValidationException(message: 'This tool takes no arguments.');
    }
    await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: context.entityId!,
    );
    return jsonEncode({'reference': agentUiReference});
  }

  Future<String> _composeBudgetView(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    const allowed = {
      'dataset',
      'fields',
      'month',
      'filter',
      'order',
      'document',
    };
    const fieldNames = {
      'assignedMinor',
      'availableMinor',
      'goalUnderfundedMinor',
    };
    final fields = args['fields'];
    final document = args['document'];
    if (args.keys.any((key) => !allowed.contains(key)) ||
        args['dataset'] != 'envelope_funding' ||
        fields is! List ||
        fields.isEmpty ||
        fields.length > 3 ||
        fields.any(
          (field) => field is! String || !fieldNames.contains(field),
        ) ||
        fields.toSet().length != fields.length ||
        !['all', 'underfunded'].contains(args['filter']) ||
        !['name', 'underfundedDescending'].contains(args['order']) ||
        (document != null && (document is! String || document.length > 4096)) ||
        context.entityId == null) {
      throw ValidationException(message: 'Invalid budget view specification.');
    }
    final entityId = context.entityId!;
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    final month = _optionalMonth(args, 'month') ?? _currentMonth(entity);
    final data = await BudgetMonthService.month(
      context.session,
      entityId: entityId,
      month: month,
    );
    final rows =
        data.envelopes
            .where(
              (row) =>
                  args['filter'] != 'underfunded' ||
                  row.goalUnderfundedMinor > 0,
            )
            .toList()
          ..sort((a, b) {
            final amount = b.goalUnderfundedMinor.compareTo(
              a.goalUnderfundedMinor,
            );
            if (args['order'] == 'underfundedDescending' && amount != 0) {
              return amount;
            }
            final name = a.envelope.name.compareTo(b.envelope.name);
            return name != 0
                ? name
                : a.envelope.id.toString().compareTo(b.envelope.id.toString());
          });
    final selected = fields.cast<String>();
    final resultRows = [
      for (final row in rows.take(50))
        {
          'id': row.envelope.id.toString(),
          'name': row.envelope.name,
          if (selected.contains('assignedMinor')) ...{
            'assignedMinor': row.allocatedMinor.toString(),
            'assignedDisplay': _formatAmount(
              row.allocatedMinor,
              data.currencyCode,
            ),
          },
          if (selected.contains('availableMinor')) ...{
            'availableMinor': row.availableMinor.toString(),
            'availableDisplay': _formatAmount(
              row.availableMinor,
              data.currencyCode,
            ),
          },
          if (selected.contains('goalUnderfundedMinor')) ...{
            'goalUnderfundedMinor': row.goalUnderfundedMinor.toString(),
            'goalUnderfundedDisplay': _formatAmount(
              row.goalUnderfundedMinor,
              data.currencyCode,
            ),
          },
        },
    ];
    final fallbackRows = [
      for (final row in rows.take(50))
        '${row.envelope.name}: ${[if (selected.contains('assignedMinor')) 'assigned ${_formatAmount(row.allocatedMinor, data.currencyCode)}', if (selected.contains('availableMinor')) 'available ${_formatAmount(row.availableMinor, data.currencyCode)}', if (selected.contains('goalUnderfundedMinor')) 'goal underfunded ${_formatAmount(row.goalUnderfundedMinor, data.currencyCode)}'].join('; ')}.',
    ].join('\n');
    final truncation = rows.length > 50
        ? '\nShowing the first 50 matches.'
        : '';
    return _json({
      'view': {
        'version': 1,
        'dataset': 'envelope_funding',
        'fields': selected,
        'period': {'month': month},
        'currencyCode': data.currencyCode,
        'source': {'type': 'budget_month', 'entityId': entityId.toString()},
        'filter': args['filter'],
        'order': args['order'],
        'truncated': rows.length > 50,
        'textFallback': rows.isEmpty
            ? 'No envelopes match for $month (${data.currencyCode}).'
            : 'Envelope funding for $month (${data.currencyCode}):\n$fallbackRows$truncation',
        'document': document,
        'documentTrust': 'model',
        'data': {'envelopes': resultRows},
      },
    });
  }

  /// Ask one question with buttons, without guessing the missing detail.
  ///
  /// The document is model-authored and untrusted; the app checks it before
  /// showing it. Only its `ask` buttons reach the app, and pressing one sends
  /// the answer as the next message, never a change to the budget.
  Future<String> _askBudgetQuestion(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    const allowed = {'question', 'document', 'textFallback'};
    final question = args['question'];
    final document = args['document'];
    final fallback = args['textFallback'];
    if (args.keys.any((key) => !allowed.contains(key)) ||
        question is! String ||
        question.trim().isEmpty ||
        question.length > 500 ||
        document is! String ||
        document.length > 4096 ||
        !document.contains('action="ask"') ||
        fallback is! String ||
        fallback.trim().isEmpty ||
        fallback.length > 2000 ||
        context.entityId == null) {
      throw ValidationException(message: 'Invalid clarifying question.');
    }
    final entityId = context.entityId!;
    await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    return _json({
      'view': {
        'version': 1,
        'dataset': 'budget_question',
        'source': {
          'type': 'budget_conversation',
          'entityId': entityId.toString(),
        },
        'question': question.trim(),
        'textFallback': fallback.trim(),
        'document': document,
        'documentTrust': 'model',
      },
    });
  }

  Future<String> _listEntities(AgentToolContext context) async {
    final shared = await EntityAccess.memberEntityIds(
      context.session,
      context.userId,
    );
    final entities = await Entity.db.find(
      context.session,
      where: (t) => shared.isEmpty
          ? t.ownerId.equals(context.userId)
          : t.ownerId.equals(context.userId) | t.id.inSet(shared),
      orderByList: (t) => [t.sortOrder, t.id],
    );
    final roles = await EntityAccess.rolesFor(
      context.session,
      context.userId,
      entities,
    );
    return _json({
      'entities': [
        for (final entity in entities)
          {
            'id': entity.id?.toString(),
            'name': entity.name,
            'kind': entity.kind.name,
            'countryCode': entity.countryCode,
            'baseCurrencyCode': entity.baseCurrencyCode,
            'isArchived': entity.archivedAt != null,
            'role': roles[entity.id]?.name,
          },
      ],
    });
  }

  Future<String> _listEnvelopes(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId');
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    final month = _optionalMonth(args, 'month') ?? _currentMonth(entity);

    final view = await BudgetMonthService.month(
      context.session,
      entityId: entityId,
      month: month,
    );

    final categoryNames = {
      for (final category in view.categories)
        if (category.id != null) category.id!: category.name,
    };

    return _json({
      'entityId': entityId.toString(),
      'entityName': entity.name,
      'month': month,
      'currencyCode': view.currencyCode,
      'readyToAssignMinor': view.summary.readyToAssignMinor,
      'incomeMinor': view.summary.incomeMinor,
      'assignedMinor': view.summary.allocatedMinor,
      'activityMinor': view.summary.activityMinor,
      'overspentLastMonthMinor': view.summary.overspentLastMonthMinor,
      'assignedInFutureMinor': view.summary.assignedInFutureMinor,
      'envelopes': [
        for (final envelope in view.envelopes)
          {
            'id': envelope.envelope.id?.toString(),
            'name': envelope.envelope.name,
            'category': categoryNames[envelope.envelope.categoryId],
            'goalUnderfundedMinor': envelope.goalUnderfundedMinor,
            'carryoverMinor': envelope.carryoverMinor,
            'assignedMinor': envelope.allocatedMinor,
            'activityMinor': envelope.activityMinor,
            'availableMinor': envelope.availableMinor,
          },
      ],
    });
  }

  Future<String> _searchTransactions(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId', fallback: context.entityId);
    await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    final query = _optionalString(args, 'query');
    final from = _optionalDate(args, 'fromDate');
    final to = _optionalDate(args, 'toDate', exclusiveDay: true);
    final limit = _optionalInt(args, 'limit') ?? _defaultSearchLimit;
    if (limit < 1 || limit > _maxSearchLimit) {
      throw ValidationException(
        message: 'limit must be between 1 and $_maxSearchLimit.',
      );
    }

    final rows = await Transaction.db.find(
      context.session,
      where: (t) {
        var where = t.entityId.equals(entityId);
        if (query != null) {
          where =
              where &
              (t.description.ilike('%$query%') | t.memo.ilike('%$query%'));
        }
        if (from != null) {
          where = where & (t.date >= from);
        }
        if (to != null) {
          where = where & (t.date < to);
        }
        return where;
      },
      orderByList: (t) => [t.date.desc(), t.id.desc()],
      limit: limit,
    );

    // Amounts are in the account's currency; base amounts in the entity's.
    final accountIds = {for (final row in rows) row.accountId};
    final accountsById = accountIds.isEmpty
        ? const <UuidValue, Account>{}
        : {
            for (final account in await Account.db.find(
              context.session,
              where: (t) => t.id.inSet(accountIds),
            ))
              if (account.id != null) account.id!: account,
          };
    final baseCurrencyCode = (await Entity.db.findById(
      context.session,
      entityId,
    ))?.baseCurrencyCode;

    final transactionIds = {
      for (final row in rows)
        if (row.id != null) row.id!,
    };
    final linesByTransaction = <UuidValue, List<TransactionLine>>{};
    if (transactionIds.isNotEmpty) {
      for (final line in await TransactionLine.db.find(
        context.session,
        where: (t) => t.transactionId.inSet(transactionIds),
        orderByList: (t) => [t.transactionId, t.sortOrder],
      )) {
        linesByTransaction.putIfAbsent(line.transactionId, () => []).add(line);
      }
    }

    return _json({
      'count': rows.length,
      'baseCurrencyCode': baseCurrencyCode,
      'transactions': [
        for (final row in rows)
          {
            'id': row.id?.toString(),
            'description': row.description,
            'amountMinor': row.amountMinor,
            'currencyCode': accountsById[row.accountId]?.currencyCode,
            'baseAmountMinor': row.baseAmountMinor,
            'date': row.date.toIso8601String(),
            'status': row.status.name,
            'memo': row.memo,
            'lines': [
              for (final line
                  in linesByTransaction[row.id!] ?? const <TransactionLine>[])
                {
                  'id': line.id?.toString(),
                  'amountMinor': line.amountMinor,
                  'envelopeId': line.envelopeId?.toString(),
                  'taxCategoryCode': line.taxCategoryCode,
                  'businessUsePercent': line.businessUsePercent,
                },
            ],
          },
      ],
    });
  }

  Future<String> _getTaxReport(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId');
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    // Entities in a country without a pack get the universal hint instead of
    // an error, so the model can recover with get_tax_summary
    // (docs/money-guide.md, section 7.6).
    final jurisdiction = TaxJurisdiction.fromCountryCode(entity.countryCode);
    if (jurisdiction == null) {
      final block = buildGuidanceBlock(entity: entity);
      return _json({
        'jurisdictionState': 'universal',
        'use': 'get_tax_summary',
        'guidance': block,
      });
    }
    final startYear = _optionalInt(args, 'startYear');
    final report = await TaxService.report(
      context.session,
      entityId: entityId,
      startYear: startYear,
    );
    final block = buildGuidanceBlock(
      entity: entity,
      rulesVersion: report.rulesVersion,
      maturity: report.maturity,
    );
    final json = report.toJson();
    json['guidance'] = block;
    if (report.sources.isNotEmpty) {
      json['citeAs'] = 'report-${report.startYear}';
    }
    return _json(json);
  }

  Future<String> _searchKnowledge(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId', fallback: context.entityId);
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    final result = searchKnowledgeResult(entity: entity, args: args);
    return _json(result);
  }

  Future<String> _listTaxCategories(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId');
    await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    final categories = await TaxService.listCategories(
      context.session,
      entityId: entityId,
    );
    return _json({
      'categories': [for (final category in categories) category.toJson()],
    });
  }

  Future<String> _getSpendingSummary(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId');
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    final months = _optionalInt(args, 'months') ?? 12;
    if (months < 1 || months > 12) {
      throw ValidationException(message: 'months must be between 1 and 12.');
    }

    final monthKeys = _lastMonths(entity, months);
    final fromMonth = monthKeys.first;
    final toMonth = monthKeys.last;

    final summaries = await BudgetMonthService.summaries(
      context.session,
      entityId: entityId,
      fromMonth: fromMonth,
      toMonth: toMonth,
    );
    final incomeByMonth = <int, int>{
      for (final summary in summaries) summary.month: summary.incomeMinor,
    };

    final envelopeRows = await ReportService.spending(
      context.session,
      entityId,
      fromMonth,
      toMonth,
      ReportGrouping.envelope,
      true,
    );
    final categoryRows = await ReportService.spending(
      context.session,
      entityId,
      fromMonth,
      toMonth,
      ReportGrouping.category,
      true,
    );

    final monthlyOutflow = <int, int>{for (final month in monthKeys) month: 0};
    for (final row in envelopeRows) {
      final month = row.month;
      if (month != null) {
        monthlyOutflow[month] = (monthlyOutflow[month] ?? 0) + row.outflowMinor;
      }
    }

    // Aggregate per envelope.
    final envelopeTotals = <String, _EnvelopeTotals>{};
    for (final row in envelopeRows) {
      final key = row.groupId?.toString() ?? '';
      final existing = envelopeTotals[key];
      if (existing == null) {
        envelopeTotals[key] = _EnvelopeTotals(
          id: row.groupId,
          name: row.name,
          inflowMinor: row.inflowMinor,
          outflowMinor: row.outflowMinor,
        );
      } else {
        existing
          ..inflowMinor += row.inflowMinor
          ..outflowMinor += row.outflowMinor;
      }
    }

    final sortedEnvelopes = envelopeTotals.values.toList()
      ..sort((first, second) {
        final byOutflow = first.outflowMinor.compareTo(second.outflowMinor);
        if (byOutflow != 0) return byOutflow;
        return first.name.compareTo(second.name);
      });

    final topEnvelopes = sortedEnvelopes.take(20).toList();
    final otherEnvelopes = sortedEnvelopes.skip(20).toList();

    var otherInflow = 0;
    var otherOutflow = 0;
    for (final entry in otherEnvelopes) {
      otherInflow += entry.inflowMinor;
      otherOutflow += entry.outflowMinor;
    }

    final envelopeJson = <Map<String, Object?>>[
      for (final entry in topEnvelopes)
        {
          'id': entry.id?.toString(),
          'name': entry.name,
          'totalIncomeMinor': entry.inflowMinor,
          'totalSpendingMinor': entry.outflowMinor,
          'averageIncomeMinor': entry.inflowMinor ~/ months,
          'averageSpendingMinor': entry.outflowMinor ~/ months,
        },
      if (otherEnvelopes.isNotEmpty)
        {
          'id': null,
          'name': 'Other',
          'totalIncomeMinor': otherInflow,
          'totalSpendingMinor': otherOutflow,
          'averageIncomeMinor': otherInflow ~/ months,
          'averageSpendingMinor': otherOutflow ~/ months,
        },
    ];

    // Aggregate per category group.
    final categoryTotals = <String, _EnvelopeTotals>{};
    for (final row in categoryRows) {
      final key = row.groupId?.toString() ?? '';
      final existing = categoryTotals[key];
      if (existing == null) {
        categoryTotals[key] = _EnvelopeTotals(
          id: row.groupId,
          name: row.name,
          inflowMinor: row.inflowMinor,
          outflowMinor: row.outflowMinor,
        );
      } else {
        existing
          ..inflowMinor += row.inflowMinor
          ..outflowMinor += row.outflowMinor;
      }
    }
    final sortedCategories = categoryTotals.values.toList()
      ..sort((first, second) {
        final byOutflow = first.outflowMinor.compareTo(second.outflowMinor);
        if (byOutflow != 0) return byOutflow;
        return first.name.compareTo(second.name);
      });

    final categoryJson = <Map<String, Object?>>[
      for (final entry in sortedCategories)
        {
          'id': entry.id?.toString(),
          'name': entry.name,
          'totalIncomeMinor': entry.inflowMinor,
          'totalSpendingMinor': entry.outflowMinor,
          'averageIncomeMinor': entry.inflowMinor ~/ months,
          'averageSpendingMinor': entry.outflowMinor ~/ months,
        },
    ];

    var totalIncome = 0;
    for (final month in monthKeys) {
      totalIncome += incomeByMonth[month] ?? 0;
    }
    var totalSpending = 0;
    for (final month in monthKeys) {
      totalSpending += monthlyOutflow[month] ?? 0;
    }

    int? trend;
    if (months >= 6) {
      final lastMonths = monthKeys.sublist(monthKeys.length - 3);
      final prevMonths = monthKeys.sublist(
        monthKeys.length - 6,
        monthKeys.length - 3,
      );
      var lastSum = 0;
      var prevSum = 0;
      for (final month in lastMonths) {
        lastSum += monthlyOutflow[month] ?? 0;
      }
      for (final month in prevMonths) {
        prevSum += monthlyOutflow[month] ?? 0;
      }
      if (prevSum != 0) {
        trend = ((lastSum - prevSum) * 1000000) ~/ prevSum;
      }
    }

    final block = buildGuidanceBlock(entity: entity);

    return _json({
      'entityId': entityId.toString(),
      'currencyCode': entity.baseCurrencyCode,
      'months': months,
      'fromMonth': fromMonth,
      'toMonth': toMonth,
      'totalIncomeMinor': totalIncome,
      'totalSpendingMinor': totalSpending,
      'averageIncomeMinor': totalIncome ~/ months,
      'averageSpendingMinor': totalSpending ~/ months,
      'trendRatePerMillion': trend,
      'envelopes': envelopeJson,
      'categoryGroups': categoryJson,
      'guidance': block,
    });
  }

  Future<String> _listNotices(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId');
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    final notices = await NoticeService.list(
      context.session,
      entityId: entityId,
      includeClosed: args['includeClosed'] == true,
      systemOwner: EntityAccess.systemOwnerFromEntity(entity),
    );
    final today = EntityClock.today(entity);
    String day(DateTime date) => date.toIso8601String().split('T').first;
    return _json({
      'today': day(today),
      'notices': [
        for (final notice in notices.take(25)) _noticeJson(notice, today, day),
      ],
      'guidance': buildGuidanceBlock(entity: entity),
      'note':
          'Dates marked fromLetter were printed on the letter; others come '
          'from the default rules, counted conservatively. Paying ends a '
          'challenge. Nothing here pays or submits anything.',
    });
  }

  static Map<String, Object?> _noticeJson(
    Notice notice,
    DateTime today,
    String Function(DateTime) day,
  ) {
    final outlook = noticeOutlook(
      stages: notice.stages,
      deadlines: notice.deadlines,
      today: today,
    );
    String money(int minor) => _formatAmount(minor, notice.currencyCode);
    return {
      'id': notice.id.toString(),
      'kind': notice.kind.name,
      'status': notice.status.name,
      'issuer': notice.issuer,
      'reference': notice.reference,
      'issuedOn': day(notice.issuedOn),
      'offenceOn': notice.offenceOn == null ? null : day(notice.offenceOn!),
      'fullAmount': money(notice.fullAmountMinor),
      'dueNow': outlook.dueNowMinor == null
          ? null
          : '${outlook.dueNowUpTo ? 'up to ' : ''}'
                '${money(outlook.dueNowMinor!)}',
      'priceHoldsUntil': outlook.priceHoldsUntil == null
          ? null
          : day(outlook.priceHoldsUntil!),
      'missingThatDateCosts': outlook.missCostMinor == null
          ? null
          : money(outlook.missCostMinor!),
      'stages': [
        for (final stage in notice.stages)
          {
            'amount':
                '${stage.upTo ? 'up to ' : ''}'
                '${money(stage.amountMinor)}',
            'until': stage.until == null ? null : day(stage.until!),
          },
      ],
      'deadlines': [
        for (final deadline in notice.deadlines)
          {
            'action': deadline.action.name,
            'dueOn': day(deadline.dueOn),
            'daysLeft': deadline.dueOn.difference(today).inDays,
            'fromLetter': deadline.fromLetter,
          },
      ],
      'appealTo': notice.appealTo,
      'stepsReadFromLetter': notice.steps ?? const <String>[],
      'paid': notice.paidMinor == null ? null : money(notice.paidMinor!),
      'remindByEmail': notice.remindByEmail,
    };
  }

  Future<String> _reviewFinesAndFees(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId');
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    final months = args['months'];
    if (months != null && months is! int) {
      throw const FormatException('months must be an integer');
    }
    final review = await NoticeService.review(
      context.session,
      entityId: entityId,
      months: (months as int?) ?? 12,
      systemOwner: EntityAccess.systemOwnerFromEntity(entity),
    );
    String day(DateTime date) => date.toIso8601String().split('T').first;
    return _json({
      'from': day(review.from),
      'to': day(review.to),
      'months': review.months,
      'currencies': [
        for (final currency in review.currencies)
          {
            'currency': currency.currencyCode,
            'spent': _formatAmount(currency.spentMinor, currency.currencyCode),
            'couldHaveSavedUpTo': _formatAmount(
              currency.couldHaveSavedUpToMinor,
              currency.currencyCode,
            ),
            'hasSaved': _formatAmount(
              currency.hasSavedMinor,
              currency.currencyCode,
            ),
            'perMonthUpTo': _formatAmount(
              currency.monthlyUpToMinor,
              currency.currencyCode,
            ),
            'lines': [
              for (final line in currency.lines)
                {
                  'kind': line.kind.name,
                  'count': line.count,
                  'spent': _formatAmount(
                    line.spentMinor,
                    currency.currencyCode,
                  ),
                  'savingUpTo': line.savingUpToMinor == null
                      ? null
                      : _formatAmount(
                          line.savingUpToMinor!,
                          currency.currencyCode,
                        ),
                  'assumption': line.assumption,
                },
            ],
          },
      ],
      'assumptions': review.assumptions,
      'guidance': buildGuidanceBlock(entity: entity),
    });
  }

  Future<String> _getTaxCalendar(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId');
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );

    final block = buildGuidanceBlock(entity: entity);
    final jurisdictionState = block['jurisdictionState'];

    final jurisdiction = TaxJurisdiction.fromCountryCode(entity.countryCode);
    if (jurisdiction == null) {
      final taxYearEnd = TaxSummaryService.currentYearLastDayFor(entity);
      return _json({
        'jurisdictionState': 'universal',
        'deadlines': <Object?>[],
        'taxYearEnd': taxYearEnd.toIso8601String().split('T').first,
        'guidance': block,
      });
    }

    final deadlines = await TaxService.listDeadlines(
      context.session,
      entityId: entityId,
    );
    return _json({
      'jurisdictionState': jurisdictionState,
      'deadlines': [
        for (final deadline in deadlines.take(10)) deadline.toJson(),
      ],
      'guidance': block,
    });
  }

  Future<String> _getTaxSummary(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId');
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    final startYear = _optionalInt(args, 'startYear');
    final view = await TaxSummaryService.build(
      context.session,
      entityId: entityId,
      startYear: startYear,
    );
    final block = buildGuidanceBlock(
      entity: entity,
      rulesVersion: view.rulesVersion,
    );
    final json = view.toJson();
    json['guidance'] = block;
    // Only a pack country has authority pages to cite; a universal-layer
    // summary carries no citeAs.
    final sources = _summarySources(entity, view);
    if (sources.isNotEmpty) {
      json['citeAs'] = 'summary-${view.startYear}';
      json['sources'] = sources;
    }
    return _json(json);
  }

  /// The authority pages behind a summary's figures: the pack rule set's
  /// sources for a pack country, none for the universal layer.
  static List<String> _summarySources(Entity entity, TaxSummaryView view) {
    if (view.rulesVersion == null) return const [];
    final jurisdiction = TaxJurisdiction.fromCountryCode(entity.countryCode);
    if (jurisdiction == null) return const [];
    final ruleSet = TaxRules.forJurisdiction(jurisdiction)
        .ruleSet(view.startYear);
    return [for (final source in ruleSet.sources) source.toString()];
  }

  Future<String> _getNetWorth(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _optionalUuid(args, 'entityId');
    if (entityId != null) {
      await requireAgentEntity(
        context.session,
        userId: context.userId,
        entityId: entityId,
      );
    }
    final currencyCode = _optionalString(args, 'currencyCode');
    final view = await NetWorthService.current(
      context.session,
      entityIds: entityId == null ? null : [entityId],
      currencyCode: currencyCode,
    );
    return _json({
      'currencyCode': view.currencyCode,
      'asOf': view.asOf.toIso8601String(),
      'netWorthMinor': view.netWorthMinor,
      'assetsMinor': view.assetsMinor,
      'liabilitiesMinor': view.liabilitiesMinor,
      'isComplete': view.isComplete,
      'missingCurrencyCodes': view.missingCurrencyCodes,
      'hasStaleRates': view.hasStaleRates,
      'entities': [
        for (final row in view.entities)
          {
            'entityId': row.entityId.toString(),
            'name': row.name,
            'kind': row.kind.name,
            'netWorthMinor': row.netWorthMinor,
          },
      ],
      'currencies': [
        for (final row in view.currencies)
          {
            'currencyCode': row.currencyCode,
            'nativeMinor': row.nativeMinor,
            'convertedMinor': row.convertedMinor,
            'fxRate': row.fxRate,
            'isStale': row.isStale,
          },
      ],
    });
  }

  Future<String> _proposeMoveMoney(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final entityId = _requireUuid(args, 'entityId');
    final fromEnvelopeId = _requireUuid(args, 'fromEnvelopeId');
    final toEnvelopeId = _requireUuid(args, 'toEnvelopeId');
    final amountMinor = _requireInt(args, 'amountMinor');
    final month = _requireMonth(args, 'month');
    final reason = _requireString(args, 'reason');

    if (amountMinor <= 0) {
      throw ValidationException(
        message: 'amountMinor must be greater than zero.',
      );
    }
    if (fromEnvelopeId == toEnvelopeId) {
      throw ValidationException(
        message: 'fromEnvelopeId and toEnvelopeId must be different.',
      );
    }

    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: entityId,
    );
    final fromEnvelope = await _requireEnvelopeInEntity(
      context,
      entityId: entityId,
      envelopeId: fromEnvelopeId,
    );
    final toEnvelope = await _requireEnvelopeInEntity(
      context,
      entityId: entityId,
      envelopeId: toEnvelopeId,
    );

    final proposal = await _insertProposal(
      context,
      entityId: entityId,
      kind: AgentProposalKind.moveMoney,
      payload: {
        'entityId': entityId.toString(),
        'fromEnvelopeId': fromEnvelopeId.toString(),
        'toEnvelopeId': toEnvelopeId.toString(),
        'amountMinor': amountMinor,
        'month': month,
        'reason': reason,
      },
      summary:
          'Move ${_formatAmount(amountMinor, entity.baseCurrencyCode)} from '
          '${fromEnvelope.name} to ${toEnvelope.name} in $month.',
    );
    return _proposalResult(proposal);
  }

  Future<String> _proposeTransactionTaxCategory(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final transactionLineId = _requireUuid(args, 'transactionLineId');
    final code = _requireString(args, 'code');
    final businessUsePercent = _optionalInt(args, 'businessUsePercent');
    final reason = _requireString(args, 'reason');

    if (businessUsePercent != null &&
        (businessUsePercent < 0 || businessUsePercent > 100)) {
      throw ValidationException(
        message: 'businessUsePercent must be between 0 and 100.',
      );
    }

    final line = await TransactionLine.db.findById(
      context.session,
      transactionLineId,
    );
    if (line == null) {
      throw NotFoundException(message: 'Transaction line not found');
    }
    final transaction = await Transaction.db.findById(
      context.session,
      line.transactionId,
    );
    if (transaction == null) {
      throw NotFoundException(message: 'Transaction not found');
    }
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: transaction.entityId,
    );
    await _requireTaxCategory(
      context,
      entityId: transaction.entityId,
      code: code,
    );

    final percentText = businessUsePercent == null
        ? ''
        : ' at $businessUsePercent% business use';
    final proposal = await _insertProposal(
      context,
      entityId: transaction.entityId,
      kind: AgentProposalKind.setTransactionTaxCategory,
      rulesVersion: _taxRulesVersion(entity),
      payload: {
        'entityId': transaction.entityId.toString(),
        'transactionLineId': transactionLineId.toString(),
        'code': code,
        'businessUsePercent': businessUsePercent,
        'reason': reason,
      },
      summary:
          'Set tax category "$code"$percentText on '
          '"${transaction.description}".',
    );
    return _proposalResult(proposal);
  }

  Future<String> _proposeEnvelopeTaxCategory(
    AgentToolContext context,
    Map<String, Object?> args,
  ) async {
    final envelopeId = _requireUuid(args, 'envelopeId');
    final code = _requireString(args, 'code');
    final reason = _requireString(args, 'reason');

    final envelope = await Envelope.db.findById(context.session, envelopeId);
    if (envelope == null) {
      throw NotFoundException(message: 'Envelope not found');
    }
    final entity = await requireAgentEntity(
      context.session,
      userId: context.userId,
      entityId: envelope.entityId,
    );
    await _requireTaxCategory(context, entityId: envelope.entityId, code: code);

    final proposal = await _insertProposal(
      context,
      entityId: envelope.entityId,
      kind: AgentProposalKind.setEnvelopeTaxCategory,
      rulesVersion: _taxRulesVersion(entity),
      payload: {
        'entityId': envelope.entityId.toString(),
        'envelopeId': envelopeId.toString(),
        'code': code,
        'reason': reason,
      },
      summary:
          'Set the default tax category "$code" on '
          '"${envelope.name}".',
    );
    return _proposalResult(proposal);
  }

  Future<Envelope> _requireEnvelopeInEntity(
    AgentToolContext context, {
    required UuidValue entityId,
    required UuidValue envelopeId,
  }) async {
    final envelope = await Envelope.db.findById(context.session, envelopeId);
    if (envelope == null || envelope.entityId != entityId) {
      throw NotFoundException(message: 'Envelope not found in this entity');
    }
    return envelope;
  }

  Future<void> _requireTaxCategory(
    AgentToolContext context, {
    required UuidValue entityId,
    required String code,
  }) async {
    final categories = await TaxService.listCategories(
      context.session,
      entityId: entityId,
    );
    if (!categories.any((category) => category.code == code)) {
      throw ValidationException(message: 'Unknown tax category "$code".');
    }
  }

  Future<AgentProposal> _insertProposal(
    AgentToolContext context, {
    required UuidValue entityId,
    required AgentProposalKind kind,
    required Map<String, Object?> payload,
    required String summary,
    String? rulesVersion,
  }) => AgentProposal.db.insertRow(
    context.session,
    AgentProposal(
      userId: context.userId,
      entityId: entityId,
      conversationId: context.conversationId,
      kind: kind,
      payloadJson: jsonEncode(payload),
      summary: summary,
      status: AgentProposalStatus.pending,
      rulesVersion: rulesVersion,
    ),
  );

  /// The tax rule version a proposal about [entity] was made under.
  ///
  /// Tax tools only run for entities whose country has a pack, so an unknown
  /// country here means the tool checks were bypassed.
  String _taxRulesVersion(Entity entity) {
    final jurisdiction = TaxJurisdiction.fromCountryCode(entity.countryCode);
    if (jurisdiction == null) {
      throw ValidationException(
        message: 'No tax rules are available for ${entity.countryCode}.',
      );
    }
    final pack = TaxRules.forJurisdiction(jurisdiction);
    final year = pack.taxYearFor(EntityClock.today(entity));
    return pack.ruleSet(year.startYear).versionFor(jurisdiction);
  }

  static String _proposalResult(AgentProposal proposal) => _json({
    'proposalId': proposal.id?.toString(),
    'summary': proposal.summary,
    'status': proposal.status.name,
  });

  static int _currentMonth(Entity entity) =>
      MonthKey.fromDate(EntityClock.today(entity));

  static List<int> _lastMonths(Entity entity, int months) {
    final today = EntityClock.today(entity);
    final result = <int>[];
    var year = today.year;
    var month = today.month;
    for (var index = 0; index < months; index++) {
      result.add(year * 100 + month);
      month -= 1;
      if (month == 0) {
        month = 12;
        year -= 1;
      }
    }
    return result.reversed.toList();
  }

  static String _formatAmount(int minor, String currencyCode) {
    final currency = CurrencyCode.tryParse(currencyCode);
    final decimals = currency?.decimals ?? 2;
    return '${formatMinorUnits(minor, decimals)} $currencyCode';
  }

  static Map<String, Object?> _tool({
    required String name,
    required String description,
    required Map<String, Object?> properties,
    List<String> required = const [],
  }) => {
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

  static Map<String, Object?> _uuidSchema(String description) => {
    'type': 'string',
    'format': 'uuid',
    'description': description,
  };

  static Map<String, Object?> _stringSchema(String description) => {
    'type': 'string',
    'description': description,
  };

  static String _json(Object? value) => jsonEncode(value);

  static String _error(String message) => _json({'error': message});

  static String _requireString(Map<String, Object?> args, String key) {
    final value = args[key];
    if (value is String && value.trim().isNotEmpty) return value.trim();
    throw ValidationException(
      message: 'Argument "$key" must be a non-empty string.',
    );
  }

  static String? _optionalString(Map<String, Object?> args, String key) {
    final value = args[key];
    if (value == null) return null;
    if (value is String) {
      final trimmed = value.trim();
      return trimmed.isEmpty ? null : trimmed;
    }
    throw ValidationException(message: 'Argument "$key" must be a string.');
  }

  static int _requireInt(Map<String, Object?> args, String key) {
    final value = _optionalInt(args, key);
    if (value == null) {
      throw ValidationException(message: 'Argument "$key" is required.');
    }
    return value;
  }

  static int? _optionalInt(Map<String, Object?> args, String key) {
    final value = args[key];
    if (value == null) return null;
    if (value is int) return value;
    if (value is num && value == value.roundToDouble()) return value.toInt();
    throw ValidationException(message: 'Argument "$key" must be an integer.');
  }

  static UuidValue _requireUuid(
    Map<String, Object?> args,
    String key, {
    UuidValue? fallback,
  }) {
    final value = _optionalUuid(args, key) ?? fallback;
    if (value == null) {
      throw ValidationException(message: 'Argument "$key" is required.');
    }
    return value;
  }

  static UuidValue? _optionalUuid(Map<String, Object?> args, String key) {
    final value = _optionalString(args, key);
    if (value == null) return null;
    try {
      return UuidValue.withFormatValidation(value);
    } on FormatException {
      throw ValidationException(message: 'Argument "$key" must be a UUID.');
    }
  }

  static DateTime? _optionalDate(
    Map<String, Object?> args,
    String key, {
    bool exclusiveDay = false,
  }) {
    final value = _optionalString(args, key);
    if (value == null) return null;
    final parsed = DateTime.tryParse(value);
    if (parsed == null) {
      throw ValidationException(
        message: 'Argument "$key" must be an ISO 8601 date.',
      );
    }
    if (exclusiveDay && value.length == 10) {
      return DateTime.utc(parsed.year, parsed.month, parsed.day + 1);
    }
    if (value.length == 10) {
      // A plain date is a civil date: UTC midnight, like the stored column.
      return DateTime.utc(parsed.year, parsed.month, parsed.day);
    }
    return parsed.toUtc();
  }

  static int _requireMonth(Map<String, Object?> args, String key) {
    final value = _requireInt(args, key);
    if (!MonthKey.isValid(value)) {
      throw ValidationException(message: 'Argument "$key" must be yyyymm.');
    }
    return value;
  }

  static int? _optionalMonth(Map<String, Object?> args, String key) {
    final value = _optionalInt(args, key);
    if (value == null) return null;
    if (!MonthKey.isValid(value)) {
      throw ValidationException(message: 'Argument "$key" must be yyyymm.');
    }
    return value;
  }
}

class _EnvelopeTotals {
  _EnvelopeTotals({
    required this.id,
    required this.name,
    required this.inflowMinor,
    required this.outflowMinor,
  });

  final UuidValue? id;
  final String name;
  int inflowMinor;
  int outflowMinor;
}
