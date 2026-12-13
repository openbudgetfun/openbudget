part of 'project_tools.dart';

abstract final class PurchaseTools {
  static const list = 'list_purchase_decisions';
  static const compare = 'compare_purchase';
  static const save = 'save_purchase_decision';
  static const _id = {'type': 'string', 'pattern': r'^[a-zA-Z0-9_-]{1,48}$'};
  static const ProjectJson _text = ProjectTools._text;
  static const ProjectJson _date = ProjectTools._date;
  static const ProjectJson _money = ProjectTools._money;
  static const ProjectJson _payment = {
    'type': 'object',
    'additionalProperties': false,
    'required': ['kind', 'due', 'date', 'principalMinor'],
    'properties': {
      'kind': {'type': 'string', 'enum': PurchaseForecast.components},
      'due': _date,
      'date': _date,
      'principalMinor': _money,
      'interestMinor': _money,
      'feeMinor': _money,
    },
  };
  static const ProjectJson _plan = {
    'type': 'object',
    'additionalProperties': false,
    'required': ['planId', 'kind', 'purchaseDate', 'payments'],
    'properties': {
      'planId': _id,
      'kind': {'type': 'string', 'enum': PurchaseForecast.kinds},
      'purchaseDate': _date,
      'terms': {'type': 'string', 'maxLength': 240},
      'payments': {
        'type': 'array',
        'items': _payment,
        'minItems': 1,
        'maxItems': PurchaseForecast.maxPayments,
      },
    },
  };
  static const ProjectJson _offer = {
    'type': 'object',
    'additionalProperties': false,
    'required': [
      'productId',
      'product',
      'variantId',
      'model',
      'size',
      'colour',
      'spec',
      'offerId',
      'seller',
      'capturedAt',
      'url',
      'currency',
      'priceMinor',
      'shippingMinor',
      'plans',
    ],
    'properties': {
      'productId': _id,
      'product': _text,
      'variantId': _id,
      'model': _text,
      'size': _text,
      'colour': _text,
      'spec': _text,
      'offerId': _id,
      'seller': _text,
      'capturedAt': {
        'type': 'string',
        'format': 'date-time',
        'description': 'UTC ending in Z',
      },
      'url': {'type': 'string', 'format': 'uri', 'maxLength': 1500},
      'currency': _text,
      'priceMinor': _money,
      'shippingMinor': _money,
      'expires': _date,
      'availability': _text,
      'plans': {
        'type': 'array',
        'items': _plan,
        'minItems': 1,
        'maxItems': PurchaseForecast.maxPlans,
      },
    },
  };
  static const ProjectJson _args = {
    'entityId': ProjectTools._uuid,
    'decisionId': ProjectTools._uuid,
    'revision': {'type': 'integer', 'minimum': 1},
    'decision': {
      'type': 'object',
      'additionalProperties': false,
      'required': ['title', 'currency', 'offers'],
      'properties': {
        'title': _text,
        'currency': _text,
        'projectId': ProjectTools._uuid,
        'phase': _text,
        'ceilingMinor': _money,
        'start': _date,
        'openingMinor': {
          'type': 'integer',
          'minimum': -ProjectForecast.maxMoney,
          'maximum': ProjectForecast.maxMoney,
        },
        'bufferMinor': _money,
        'offers': {
          'type': 'array',
          'items': _offer,
          'minItems': 1,
          'maxItems': PurchaseForecast.maxOffers,
        },
      },
    },
  };
  static const specs = [
    AgentToolSpec(
      name: list,
      title: 'List private purchase decisions',
      description: 'Read your saved purchase IDs and revisions in this budget.',
      properties: {'entityId': ProjectTools._uuid},
      required: ['entityId'],
      level: AgentAccessLevel.read,
    ),
    AgentToolSpec(
      name: compare,
      title: 'Compare purchase schedules',
      description: 'Reopen by decisionId alone or simulate a decision. Supply projectId and phase OR start, openingMinor and bufferMinor. Use exact public sources, immutable product, variant and snapshot IDs and up to six plans. Principal covers price plus shipping. Use due and cash date. Enter every fee and interest explicitly, omit if unknown. Terms are unverified. Private view only.',
      properties: _args,
      required: ['entityId'],
      level: AgentAccessLevel.read,
    ),
    AgentToolSpec(
      name: save,
      title: 'Save a private purchase decision',
      description: 'Only when asked. Save comparison inputs, or replace an unselected draft with both decisionId and revision. Never applies a plan, buys, borrows or posts money.',
      properties: _args,
      required: ['entityId', 'decision'],
      level: AgentAccessLevel.propose,
    ),
  ];

  /// All supplied content stays in bound data, including plan IDs and terms.
  static ProjectJson view(ProjectJson decision, ProjectJson report) {
    final unit = CurrencyCode.tryParse(decision['currency']! as String);
    if (unit == null) throw const FormatException('Unsupported currency.');
    final scale = BigInt.from(10).pow(unit.decimals).toInt();
    String money(Object? n) => n is int
        ? '${unit.symbol}${(n / scale).toStringAsFixed(unit.decimals)}'
        : 'Unknown';
    final options = report['options']! as List<ProjectJson>;
    final base = report['baseline']! as ProjectJson;
    final labels = <String>[];
    final data = <String, Object?>{
      'title': decision['title'],
      'currency': decision['currency'],
      'base': money(base['lowMinor']),
      'date': base['lowDate'],
      'buffer': money(report['bufferMinor']),
      'scenario': report['scenario'],
      'labels': labels,
      'ids': [for (var i = 0; i < options.length; i++) 'p$i'],
    };
    final doc = StringBuffer('''
# {title}

{scenario} · {currency} · Without this purchase, cash falls to {base} on {date}. Buffer {buffer}.

<Var name="plan" value="p0" />

<Choice bind="plan" options={ids} labels={labels} label="Payment schedule" />

''');
    for (final (i, o) in options.indexed) {
      final key = 'p$i';
      final offer = (decision['offers']! as List)
          .cast<ProjectJson>()
          .firstWhere((a) => a['offerId'] == o['offerId']);
      final plan = (offer['plans']! as List).cast<ProjectJson>().firstWhere(
        (p) => p['planId'] == o['planId'],
      );
      labels.add('${offer['seller']} · ${o['planId']}');
      data[key] = {
        'variant':
            "${offer['model']} · ${offer['size']} · ${offer['colour']} · ${offer['spec']}",
        'terms': o['terms'],
        'due': o['nextDue'] ?? 'None',
        'order': plan['purchaseDate'],
        'kind': plan['kind'],
        'summary':
            o['warning'] ??
            "Upfront ${money(o['upfrontMinor'])} · Total ${money(o['totalMinor'])} · Low ${money(o['lowMinor'])} on ${o['lowDate']} · Buffer gap ${money(o['gapMinor'])}",
        'flags': [
          if (o['outstandingMinor'] != null)
            "Outstanding ${money(o['outstandingMinor'])}",
          if (o['reviewOpening'] == true) 'Unconfirmed payments on or before opening are reserved at opening.',
          if (decision.containsKey('ceilingMinor'))
            "Ceiling ${money(decision['ceilingMinor'])} · Over by ${money(o['overMinor'])}",
          if (o['expired'] == true) 'Expires before purchase',
          if (o['late'] == true) 'Late payment. Check extra charges.',
        ].join(' · '),
        'rows': [
          for (final (index, p)
              in (plan['payments']! as List).cast<ProjectJson>().indexed)
            {
              'type': (o['includedPayments'] as List?)?.contains(index) ?? false
                  ? "${p['kind']} (in opening cash)"
                  : p['kind'],
              'due': p['due'],
              'date': p['date'],
              'principal': money(p['principalMinor']),
              'interest': money(p['interestMinor']),
              'fee': money(p['feeMinor']),
            },
        ],
      };
      doc.writeln('''
<Show when={plan == "$key"}>

## {$key.variant}

{$key.kind} · Order {$key.order} · Next due {$key.due}

{$key.summary}

{$key.flags}

<DataTable rows={$key.rows} columns={["type","due","date","principal","interest","fee"]} headers={["Payment","Due","Cash date","Principal","Interest","Fee"]} />

Unverified terms · {$key.terms}

</Show>
''');
    }
    doc.writeln(
      'Illustration only. Check terms directly with the seller. Switching schedules leaves your project and budget unchanged.',
    );
    return {
      'title': decision['title'],
      'document': doc.toString(),
      'data': data,
    };
  }
}
