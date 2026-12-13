part of 'project.dart';

/// A comparison is always relative to one opening snapshot. The project
/// supplied here already excludes this decision's previous projection.
abstract final class PurchaseForecast {
  static const kinds = ['upfront', 'card', 'storeCredit', 'instalments'];
  static const components = ['deposit', 'instalment', 'payoff', 'charge'];
  static const maxPlans = 6;
  static const maxPayments = 24;
  static const maxOffers = 6;

  static String _id(Object? value) {
    if (value is String && RegExp(r'^[a-zA-Z0-9_-]{1,48}$').hasMatch(value)) {
      return value;
    }
    throw const FormatException('Use a short ID with letters, digits, _ or -.');
  }

  static String _text(Object? value, [int limit = 60]) {
    if (value is String &&
        value.trim().isNotEmpty &&
        value.length <= limit &&
        !value.contains(RegExp(r'[<>\x00-\x1f]'))) {
      return value;
    }
    throw FormatException('Enter plain text up to $limit characters.');
  }

  static String _date(Object? value) =>
      ProjectForecast._iso(ProjectForecast._date(value));

  static List<Object?> _list(Object? value, int max, String label) {
    if (value is List<Object?> && value.isNotEmpty && value.length <= max) {
      return value;
    }
    throw FormatException('Supply 1–$max $label.');
  }

  /// Canonical flat records. Snapshots exclude the editable payment plans.
  static Map<String, ProjectJson> references(ProjectJson decision) {
    final refs = <String, ProjectJson>{};
    void add(String key, ProjectJson details) {
      final prior = refs[key];
      if (prior != null &&
          (prior.length != details.length ||
              prior.keys.any((k) => prior[k] != details[k]))) {
        throw const FormatException('Conflicting catalogue IDs.');
      }
      refs[key] = details;
    }

    final ids = <String>{};
    for (final raw in _list(decision['offers'], maxOffers, 'offers')) {
      final o = ProjectForecast._object(raw, {
        'productId',
        'product',
        'variantId',
        'model',
        'size',
        'colour',
        'spec',
        'offerId',
        'url',
        'seller',
        'capturedAt',
        'currency',
        'priceMinor',
        'shippingMinor',
        'expires',
        'availability',
        'plans',
      });
      final product = _id(o['productId']);
      final variant = _id(o['variantId']);
      final offer = _id(o['offerId']);
      if (!ids.add(offer)) throw const FormatException('Repeated offer ID.');
      add('product:$product', {'product': _text(o['product'])});
      add('variant:$variant', {
        'productId': product,
        for (final key in ['model', 'size', 'colour', 'spec'])
          key: _text(o[key]),
      });
      final url = _text(o['url'], 1500);
      final source = Uri.tryParse(url);
      if (source == null ||
          !['https', 'http'].contains(source.scheme) ||
          source.host.isEmpty ||
          source.userInfo.isNotEmpty ||
          url.contains(RegExp(r'\s'))) {
        throw const FormatException('Use the exact public HTTP(S) offer URL.');
      }
      final stamp = _text(o['capturedAt']);
      if (!RegExp(
        r'^20\d\d-\d\d-\d\dT([01]\d|2[0-3]):[0-5]\d:[0-5]\d(\.\d{1,6})?Z$',
      ).hasMatch(stamp)) {
        throw const FormatException(
          'Supply a UTC timestamp including seconds and Z.',
        );
      }
      _date(stamp.substring(0, 10));
      if (o['currency'] != decision['currency']) {
        throw const FormatException(
          'Use the budget currency. No FX conversion.',
        );
      }
      add('offer:$offer', {
        'variantId': variant,
        'url': url,
        'seller': _text(o['seller']),
        'capturedAt': stamp,
        'currency': o['currency'],
        'priceMinor': ProjectForecast._int(o['priceMinor'], min: 1),
        'shippingMinor': ProjectForecast._int(o['shippingMinor']),
        if (o.containsKey('expires')) 'expires': _date(o['expires']),
        if (o.containsKey('availability'))
          'availability': _text(o['availability']),
      });
    }
    return refs;
  }

  /// Only the owner can confirm a specific payment is in opening cash.
  /// Keep the original schedule intact. Revisiting an earlier snapshot
  /// conservatively restores costs whose confirmation came later.
  static ProjectJson? atOpening(
    ProjectJson flow,
    int index,
    Object? start,
    ProjectJson? projection,
  ) {
    final opening = _date(start);
    final included = projection?['included'] as ProjectJson?;
    final asOf = included?['$index'] as String?;
    if (asOf != null && asOf.compareTo(opening) <= 0) return null;
    return _date(flow['date']).compareTo(opening) < 0
        ? {...flow, 'date': opening}
        : flow;
  }

  static ProjectJson compare(
    ProjectJson decision,
    String currency, {
    ProjectJson? project,
    ProjectJson? selected,
  }) {
    ProjectForecast._object(decision, {
      'title',
      'currency',
      'ceilingMinor',
      'offers',
      if (project == null) ...[
        'start',
        'openingMinor',
        'bufferMinor',
      ] else ...[
        'projectId',
        'phase',
      ],
    });
    final title = _text(decision['title']);
    if (decision['currency'] != currency ||
        (project == null) != (decision['projectId'] == null)) {
      throw const FormatException(
        'Check the linked project and budget currency.',
      );
    }
    final phase = project == null ? 'Purchase' : _text(decision['phase']);
    final ceiling = decision.containsKey('ceilingMinor')
        ? ProjectForecast._int(decision['ceilingMinor'])
        : null;
    final base =
        project ??
        <String, Object?>{
          'title': title,
          'scenario': 'Standalone',
          'currency': currency,
          'start': decision['start'],
          'openingMinor': decision['openingMinor'],
          'bufferMinor': decision['bufferMinor'],
          'flows': <ProjectJson>[],
        };
    ProjectJson path(List<ProjectJson> costs) {
      final result = ProjectForecast.calculate(
        {
          ...base,
          'flows': [...base['flows']! as List, ...costs],
        },
        currency,
        allowEmpty: true,
      );
      final staged = result['staged']! as ProjectJson;
      return {
        for (final k in ['lowMinor', 'lowDate', 'gapMinor', 'endMinor'])
          k: staged[k],
      };
    }

    final baseline = path([]);
    references(decision);
    final options = <ProjectJson>[];
    final ids = <String>{};
    for (final offer in (decision['offers']! as List).cast<ProjectJson>()) {
      final principal =
          (offer['priceMinor']! as int) + (offer['shippingMinor']! as int);
      for (final value in _list(offer['plans'], maxPlans, 'plans')) {
        final plan = ProjectForecast._object(value, {
          'planId',
          'kind',
          'purchaseDate',
          'terms',
          'payments',
        });
        final id = _id(plan['planId']);
        final kind = plan['kind'];
        if (!ids.add(id) || ids.length > maxPlans || !kinds.contains(kind)) {
          throw const FormatException(
            'Use up to six supported plans with distinct IDs.',
          );
        }
        final order = _date(plan['purchaseDate']);
        final opening = _date(base['start']);
        final historical = order.compareTo(opening) < 0;
        if (historical && project == null) {
          throw const FormatException('Purchase before opening.');
        }
        final expiry = offer['expires'] as String?;
        final expired = expiry != null && expiry.compareTo(order) < 0;
        final upfront = kind == 'upfront';
        final terms = plan.containsKey('terms')
            ? _text(plan['terms'], 240)
            : 'Terms unavailable';
        final payments = _list(plan['payments'], maxPayments, 'payments');
        final projection =
            selected?['planId'] == id &&
                selected?['offerId'] == offer['offerId']
            ? selected
            : null;
        final included = <int>[];
        var outstanding = 0;
        var review = false;
        var paid = 0;
        var outlay = 0;
        var total = 0;
        var complete = true;
        var late = false;
        String? next;
        final costs = <ProjectJson>[];
        for (final (index, raw) in payments.indexed) {
          final p = ProjectForecast._object(raw, {
            'kind',
            'due',
            'date',
            'principalMinor',
            'interestMinor',
            'feeMinor',
          });
          final due = _date(p['due']);
          final date = _date(p['date']);
          final amount = ProjectForecast._int(p['principalMinor']);
          if (!components.contains(p['kind']) ||
              due.compareTo(order) < 0 ||
              date.compareTo(order) < 0 ||
              (upfront &&
                  (payments.length != 1 ||
                      date != order ||
                      due != order ||
                      p['kind'] != 'payoff')) ||
              (p['kind'] == 'deposit' && date != order) ||
              (p['kind'] == 'charge') != (amount == 0)) {
            throw const FormatException(
              'Check payment types and dates. Pay upfront in one payoff on the purchase date.',
            );
          }

          if (date.compareTo(due) > 0) late = true;
          paid += amount;
          int? component(String key) =>
              p.containsKey(key) ? ProjectForecast._int(p[key]) : null;
          final interest = component('interestMinor');
          final fee = component('feeMinor');
          if (interest == null || fee == null) {
            if (next == null || due.compareTo(next) < 0) next = due;
            complete = false;
            continue;
          }
          final cash = amount + interest + fee;
          ProjectForecast._int(cash, min: 1);
          total += cash;
          if (date == order) outlay += cash;
          final flow = atOpening(
            {
              'phase': phase,
              'label': title,
              'date': date,
              'amountMinor': cash,
              'kind': 'cost',
              'optional': true,
              'months': 1,
            },
            index,
            opening,
            projection,
          );
          if (flow == null) {
            included.add(index);
            continue;
          }
          if (next == null || due.compareTo(next) < 0) next = due;
          if (date.compareTo(opening) <= 0) review = true;
          outstanding += cash;
          costs.add(flow);
        }
        if (paid != principal) {
          throw const FormatException(
            'Principal must equal item price plus shipping.',
          );
        }
        options.add({
          'planId': id,
          'offerId': offer['offerId'],
          'kind': kind,
          'nextDue': next,
          if (historical) 'historical': true,
          if (review) 'reviewOpening': true,
          if (included.isNotEmpty) 'includedPayments': included,
          'terms': terms,
          'verified': false,
          'expired': expired,
          'late': late,
          if (!complete)
            'warning': 'Missing interest or fees. Enter explicit amounts for every payment.'
          else ...{
            'totalMinor': total,
            'outstandingMinor': outstanding,
            'upfrontMinor': outlay,
            if (ceiling != null) 'overMinor': max(0, total - ceiling),
            ...path(costs),
            if (!expired) 'flows': costs,
          },
        });
      }
    }
    return {
      'baseline': baseline,
      'options': options,
      'start': base['start'],
      'openingMinor': base['openingMinor'],
      'bufferMinor': base['bufferMinor'],
      'scenario': base['scenario'],
      'projectTitle': base['title'],
    };
  }
}
