import 'dart:convert';

import 'package:openbudget_server/src/agent/agent_access.dart';
import 'package:openbudget_server/src/entities/entity_access.dart';
import 'package:openbudget_server/src/generated/protocol.dart';
import 'package:openbudget_server/src/purchase/house_price_service.dart';
import 'package:openbudget_server/src/purchase/life_preference_service.dart';
import 'package:openbudget_server/src/purchase/purchase_plan_service.dart';
import 'package:serverpod/serverpod.dart' hide Transaction;

/// The Money guide's tools for big purchases and remembered preferences.
///
/// The plan tools read and compute only. Remembering a preference is a
/// proposal the person applies. Every plan result carries its assumptions,
/// sources, signposts and disclaimer key, so an MCP client that never sees
/// the guide's prompt still gets the guardrails with the numbers.
abstract final class PurchaseAgentTools {
  static const String planHome = 'plan_home_purchase';
  static const String planCar = 'plan_car_purchase';
  static const String housePrices = 'get_house_price_trend';
  static const String listPreferences = 'list_preferences';
  static const String rememberPreference = 'propose_remember_preference';

  static const Set<String> readNames = {
    planHome,
    planCar,
    housePrices,
    listPreferences,
  };

  static bool handles(String name) =>
      readNames.contains(name) || name == rememberPreference;

  static bool isPropose(String name) => name == rememberPreference;

  static const Map<String, Object?> _minor = {
    'type': 'integer',
    'minimum': 0,
  };

  static Map<String, Object?> _int(String description, {int? min, int? max}) =>
      {
        'type': 'integer',
        'minimum': ?min,
        'maximum': ?max,
        'description': description,
      };

  static Map<String, Object?> _money(String description) => {
    ..._minor,
    'description': '$description In base-currency minor units.',
  };

  static Map<String, Object?> _string(String description) => {
    'type': 'string',
    'description': description,
  };

  static Map<String, Object?> _uuid(String description) => {
    'type': 'string',
    'format': 'uuid',
    'description': description,
  };

  static Map<String, Object?> _enum(List<String> values, String description) =>
      {'type': 'string', 'enum': values, 'description': description};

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

  static final List<String> _topics = [
    for (final topic in LifePreferenceTopic.values) topic.name,
  ];

  static List<Map<String, Object?>> definitions({required bool canPropose}) => [
    _tool(
      planHome,
      "Plan buying a home with a mortgage against the entity's own money: "
      'payments during and after the deal, repayment against '
      'interest-only, deposit band, stamp duty (England and NI), equity '
      'under low, expected and high house price growth, readiness checks '
      '(cash, buffer, loan-to-income, payment share, rate stress), '
      'months until ready, rent against buy, and a month-by-month '
      'what-if with the cuts or extra income it needs. Run it once per '
      'option to compare (5% against 10% deposit, two against five year '
      'fix, repayment against interest-only). It never picks a lender '
      'or deal.',
      {
        'entityId': _uuid('The entity whose money to plan with.'),
        'priceMinor': _money('The home price.'),
        'depositMinor': _money('Cash put towards the price.'),
        'termMonths': _int('Mortgage term, e.g. 300.', min: 12, max: 480),
        'initialRateBps': _int(
          'The deal rate in basis points from a real quote. Omit to use '
          'the market average for the deposit band, which is flagged.',
          min: 0,
          max: 3000,
        ),
        'initialMonths': _int('How long the deal lasts.', min: 1, max: 480),
        'reversionRateBps': _int(
          'Rate after the deal. Omit for the deal rate plus 1.5 points.',
          min: 0,
          max: 3000,
        ),
        'repayment': _enum([
          'repayment',
          'interestOnly',
          'partAndPart',
        ], 'How capital is repaid.'),
        'interestOnlyMinor': _money('Part-and-part: the interest-only share.'),
        'productFeeMinor': _money('Lender fee.'),
        'feeAddedToLoan': {'type': 'boolean'},
        'monthlyOverpaymentMinor': _money('Extra paid each month.'),
        'buyerType': _enum([
          'firstTime',
          'mover',
          'additional',
        ], 'For stamp duty.'),
        'taxRegion': _string('GB-ENG or GB-NIR. Omit outside those.'),
        'marketRegion': _string(
          'UK HPI region slug for the local trend, e.g. north-west, london, '
          'manchester.',
        ),
        'growthBps': _int(
          'Yearly house price growth to assume instead of the trend.',
          min: -2000,
          max: 2000,
        ),
        'legalFeesMinor': _money('Conveyancing.'),
        'surveyMinor': _money('Survey.'),
        'brokerFeeMinor': _money('Broker fee.'),
        'movingMinor': _money('Removals and setup.'),
        'monthlyRunningCostsMinor': _money(
          'Council tax, insurance, service charge and upkeep a month.',
        ),
        'monthlyRentMinor': _money('Rent paid now, if not in an envelope.'),
        'cashMinor': _money('Cash available, if the accounts are not right.'),
        'monthlyTakeHomeMinor': _money('Take-home pay, if not in the ledger.'),
        'grossAnnualIncomeMinor': _money('Before-tax yearly income.'),
        'months': _int('Months to project.', min: 12, max: 120),
      },
      [
        'entityId',
        'priceMinor',
        'depositMinor',
        'termMonths',
        'initialMonths',
        'repayment',
        'buyerType',
      ],
    ),
    _tool(
      planCar,
      'Cost one to five ways of paying for a car (cash, hire purchase, '
      'personal loan, PCP, lease) over the time it is kept: payments, '
      'interest, running costs, value left, true monthly cost, and the '
      "cost above going without. Weighs the person's reasons (travel, "
      'family, enjoyment, work) by their saved preferences, and projects '
      'one option month by month. It never picks a lender or agreement.',
      {
        'entityId': _uuid('The entity whose money to plan with.'),
        'options': {
          'type': 'array',
          'minItems': 1,
          'maxItems': 5,
          'items': {
            'type': 'object',
            'properties': {
              'label': _string('A short name, e.g. "PCP 4 years".'),
              'type': _enum([
                'cash',
                'hirePurchase',
                'personalLoan',
                'pcp',
                'lease',
              ], 'How it is paid for.'),
              'priceMinor': _money('Cash price.'),
              'depositMinor': _money('Deposit or initial rental.'),
              'aprBps': _int('APR in basis points.', min: 0, max: 5000),
              'termMonths': _int('Agreement length.', min: 6, max: 120),
              'finalPaymentMinor': _money('PCP optional final payment.'),
              'monthlyRentalMinor': _money('Lease monthly rental.'),
              'feesMinor': _money('All fees.'),
              'handBack': {'type': 'boolean'},
            },
            'required': ['label', 'type', 'priceMinor'],
            'additionalProperties': false,
          },
        },
        'used': {'type': 'boolean'},
        'horizonMonths': _int('How long the car is kept.', min: 6, max: 180),
        'insuranceMinor': _money('Insurance a month.'),
        'fuelMinor': _money('Fuel or charging a month.'),
        'roadTaxMinor': _money('Road tax a month.'),
        'servicingMinor': _money('Servicing and repairs a month.'),
        'parkingMinor': _money('Parking a month.'),
        'reasons': {
          'type': 'array',
          'maxItems': 12,
          'items': {
            'type': 'object',
            'properties': {
              'topic': _enum(_topics, 'What the reason is about.'),
              'label': _string("The person's reason, in their words."),
              'monthlyValueMinor': _money('What it is worth to them a month.'),
              'importance': _int('0 to 5.', min: 0, max: 5),
            },
            'required': ['topic', 'label'],
            'additionalProperties': false,
          },
        },
        'alternativeMonthlyCostMinor': _money(
          'What the same needs cost without a car.',
        ),
        'replacesEnvelopes': {
          'type': 'array',
          'items': {'type': 'string'},
          'description': 'Envelope names the car would end, e.g. Taxis.',
        },
        'whatIfOption': _int('Index of the option to project.', min: 0),
        'cashMinor': _money('Cash available, if the accounts are not right.'),
        'monthlyTakeHomeMinor': _money('Take-home pay, if not in the ledger.'),
        'months': _int('Months to project.', min: 12, max: 120),
      },
      ['entityId', 'options', 'used', 'horizonMonths'],
    ),
    _tool(
      housePrices,
      'Read the latest UK House Price Index for a region: average price, '
      'yearly change, first-time buyer average. HM Land Registry, about '
      'two months behind.',
      {
        'regionSlug': _string(
          'Region slug, e.g. united-kingdom, england, north-west, london, '
          'manchester, birmingham.',
        ),
      },
      ['regionSlug'],
    ),
    _tool(
      listPreferences,
      'Read what the person has said matters to them (topic, their words, '
      'importance 0 to 5). Read before laying out a big decision.',
      {'entityId': _uuid('The entity whose preferences to read.')},
      ['entityId'],
    ),
    if (canPropose)
      _tool(
        rememberPreference,
        'Propose remembering something the person said matters to them, in '
        'their own words. Nothing is saved until they apply it.',
        {
          'entityId': _uuid('The entity to remember it for.'),
          'topic': _enum(_topics, 'What it is about.'),
          'statement': _string('Their words, at most 280 characters.'),
          'importance': _int('0 to 5, as they put it.', min: 0, max: 5),
        },
        ['entityId', 'topic', 'statement', 'importance'],
      ),
  ];

  /// Runs one purchase tool and returns its JSON result.
  static Future<String> call(
    Session session, {
    required UuidValue userId,
    required UuidValue? conversationId,
    required String name,
    required Map<String, Object?> args,
  }) async {
    switch (name) {
      case housePrices:
        final slug = args['regionSlug'];
        if (slug is! String) {
          throw ValidationException(message: 'regionSlug is required.');
        }
        try {
          final view = await HousePriceService.latest(slug);
          return jsonEncode({
            ...view.toJson(),
            'sources': [
              {'title': 'HM Land Registry UK HPI', 'url': view.sourceUrl},
            ],
          });
        } on HousePriceUnavailableException catch (error) {
          return jsonEncode({'error': error.message});
        }
      case listPreferences:
        final entity = await _entity(session, userId, args);
        final rows = await LifePreferenceService.list(session, entity.id!);
        return jsonEncode({
          'preferences': [
            for (final row in rows)
              {
                'topic': row.topic.name,
                'statement': row.statement,
                'importance': row.importance,
              },
          ],
        });
      case planHome:
        final entity = await _entity(session, userId, args);
        final request = HomePlanRequest.fromJson(_without(args, 'entityId'));
        final view = await PurchasePlanService.planHome(
          session,
          entity,
          request,
        );
        return jsonEncode(_compactHome(view.toJson()));
      case planCar:
        final entity = await _entity(session, userId, args);
        final request = CarPlanRequest.fromJson(_without(args, 'entityId'));
        final view = await PurchasePlanService.planCar(
          session,
          entity,
          request,
        );
        return jsonEncode(_compactWhatIf(view.toJson()));
      case rememberPreference:
        final entity = await _entity(
          session,
          userId,
          args,
          permission: EntityPermission.write,
        );
        final topic = LifePreferenceTopic.values.asNameMap()[args['topic']];
        final statement = args['statement'];
        final importance = args['importance'];
        if (topic == null ||
            statement is! String ||
            statement.trim().isEmpty ||
            statement.length > LifePreferenceService.maxStatementLength ||
            importance is! int ||
            importance < 0 ||
            importance > 5) {
          throw ValidationException(
            message: 'topic, statement and importance (0 to 5) are required.',
          );
        }
        final proposal = await AgentProposal.db.insertRow(
          session,
          AgentProposal(
            userId: userId,
            entityId: entity.id!,
            conversationId: conversationId,
            kind: AgentProposalKind.rememberPreference,
            payloadJson: jsonEncode({
              'topic': topic.name,
              'statement': statement.trim(),
              'importance': importance,
            }),
            summary:
                'Remember: "${statement.trim()}" '
                '(${topic.name}, $importance of 5).',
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

  static Future<Entity> _entity(
    Session session,
    UuidValue userId,
    Map<String, Object?> args, {
    EntityPermission permission = EntityPermission.read,
  }) {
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
    return requireAgentEntity(
      session,
      userId: userId,
      entityId: id,
      permission: permission,
    );
  }

  static Map<String, dynamic> _without(Map<String, Object?> args, String key) =>
      {
        for (final entry in args.entries)
          if (entry.key != key) entry.key: entry.value,
      };

  /// Keeps one point a year so the model reads the shape, not 60 rows.
  static Map<String, dynamic> _compactWhatIf(Map<String, dynamic> json) {
    final whatIf = json['whatIf'];
    if (whatIf is Map<String, dynamic>) {
      final months = whatIf['months'];
      if (months is List) {
        whatIf['months'] = [
          for (final row in months)
            if (row is Map && (row['month'] as int) % 12 == 0) row,
        ];
      }
    }
    return json;
  }

  /// One equity point every five years, and the what-if yearly.
  static Map<String, dynamic> _compactHome(Map<String, dynamic> json) {
    final cases = json['growthCases'];
    if (cases is List) {
      for (final growth in cases) {
        if (growth is Map && growth['years'] is List) {
          growth['years'] = [
            for (final row in growth['years'] as List)
              if (row is Map &&
                  ((row['year'] as int) % 5 == 0 || row['year'] == 2))
                row,
          ];
        }
      }
    }
    final rentBuy = json['rentVsBuy'];
    if (rentBuy is List) {
      json['rentVsBuy'] = [
        for (final row in rentBuy)
          if (row is Map && (row['year'] as int).isOdd) row,
      ];
    }
    return _compactWhatIf(json);
  }
}
