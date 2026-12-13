import 'dart:math';

part 'planned_purchase.dart';

typedef ProjectJson = Map<String, Object?>;
typedef _Flow = ({
  String date,
  String phase,
  String label,
  int delta,
  bool optional,
  bool stage,
});

/// Civil dates, integer minor units, no ledger access or implicit income.
/// Limits keep expanded reports bounded and all totals exactly representable
/// in the JavaScript client. Interest uses a wider integer intermediate.
abstract final class ProjectForecast {
  static const kinds = ['income', 'cost', 'deposit', 'refund', 'stage'];
  static const maxMoney = 1000000000000;
  static const maxFlows = 60;
  static const maxOccurrences = 120;

  static String _iso(DateTime date) => date.toIso8601String().substring(0, 10);

  static DateTime _date(Object? value) {
    if (value is String &&
        RegExp(r'^20[0-9]{2}-[0-9]{2}-[0-9]{2}$').hasMatch(value)) {
      final day = DateTime.tryParse('${value}T00:00:00Z');
      if (day != null && _iso(day) == value) return day;
    }
    throw const FormatException('Use a real YYYY-MM-DD date in 2000–2099.');
  }

  static int _int(Object? value, {int min = 0, int max = maxMoney}) {
    if (value is int && value >= min && value <= max) return value;
    throw FormatException('Expected a whole number between $min and $max.');
  }

  static String _label(Object? value) {
    if (value is String &&
        value.trim().isNotEmpty &&
        value.length <= 60 &&
        !value.contains(RegExp(r'[\x00-\x1f]'))) {
      return value;
    }
    throw const FormatException('Use a name of 1–60 characters.');
  }

  static ProjectJson _object(Object? value, Set<String> keys) {
    if (value is ProjectJson && value.keys.every(keys.contains)) return value;
    throw const FormatException('Unexpected project fields.');
  }

  static ProjectJson calculate(
    ProjectJson plan,
    String currency, {
    bool allowEmpty = false,
  }) {
    _object(plan, {
      'title',
      'scenario',
      'currency',
      'start',
      'openingMinor',
      'bufferMinor',
      'flows',
      'deferred',
    });
    _label(plan['title']);
    _label(plan['scenario']);
    if (plan['currency'] != currency) {
      throw const FormatException('Use the budget currency.');
    }
    final start = _date(plan['start']);
    final opening = _int(plan['openingMinor'], min: -maxMoney);
    final buffer = _int(plan['bufferMinor']);
    final raw = plan['flows'];
    if (raw is! List || (raw.isEmpty && !allowEmpty) || raw.length > maxFlows) {
      throw const FormatException('Add 1–60 dated items.');
    }
    final flows = <_Flow>[];
    for (final row in raw) {
      final item = _object(row, {
        'phase',
        'label',
        'date',
        'kind',
        'amountMinor',
        'months',
        'optional',
      });
      final first = _date(item['date']);
      final amount = _int(item['amountMinor'], min: 1);
      final kind = item['kind'];
      final optional = item['optional'];
      final count = _int(item['months'], min: 1, max: 60);
      if (first.isBefore(start) ||
          !kinds.contains(kind) ||
          optional is! bool ||
          flows.length + count > maxOccurrences) {
        throw const FormatException(
          'Check the item type and start date. Use at most 120 payments from opening onwards.',
        );
      }
      for (var i = 0; i < count; i++) {
        // Anchor each month to the original day, even after February.
        final last = DateTime.utc(first.year, first.month + i + 1, 0);
        if (last.year > 2099) {
          throw const FormatException('Dates must end before 2100.');
        }
        final day = DateTime.utc(
          last.year,
          last.month,
          min(first.day, last.day),
        );
        flows.add((
          date: _iso(day),
          phase: _label(item['phase']),
          label: _label(item['label']),
          delta: kind == 'income' || kind == 'refund' ? amount : -amount,
          optional: optional,
          stage: kind == 'stage',
        ));
      }
    }

    ProjectJson path(Iterable<_Flow> items) {
      // Conservative within a day: money owed must clear before receipts.
      final ordered = items.toList()
        ..sort((a, b) {
          final byDate = a.date.compareTo(b.date);
          if (byDate != 0) return byDate;
          final byAmount = a.delta.compareTo(b.delta);
          if (byAmount != 0) return byAmount;
          return a.label.compareTo(b.label);
        });
      var balance = opening;
      var low = opening;
      var date = _iso(start);
      var breach = opening < buffer ? date : null;
      final rows = <ProjectJson>[];
      final closes = <String, int>{};
      for (final f in ordered) {
        balance += f.delta;
        if (balance < low) {
          low = balance;
          date = f.date;
        }
        if (balance < buffer) breach ??= f.date;
        closes[f.date.substring(0, 7)] = balance;
        rows.add({
          'date': f.date,
          'phase': f.phase,
          'label': f.label,
          'deltaMinor': f.delta,
          'cashMinor': balance,
        });
      }
      return {
        'lowMinor': low,
        'lowDate': date,
        'gapMinor': max(0, buffer - low),
        'firstBreach': ?breach,
        'endMinor': balance,
        'closes': closes,
        'rows': rows,
      };
    }

    final result = <String, Object?>{
      'baseline': path(flows.where((f) => !f.optional)),
      'staged': path(flows),
    };
    final stages = flows.where((f) => f.stage).toList()
      ..sort((a, b) => a.date.compareTo(b.date));
    final terms = _object(
      plan.containsKey('deferred')
          ? plan['deferred']
          : const <String, Object?>{},
      {'due', 'clear', 'feeMinor', 'lateBps'},
    );
    if (stages.isEmpty) {
      if (terms.isNotEmpty) {
        throw const FormatException(
          'Add a stage payment before modelling deferral.',
        );
      }
      return result;
    }
    final principal = stages.fold<int>(0, (sum, f) => sum - f.delta);
    final rest = flows.where((f) => !f.stage);
    ProjectJson purchase(String date, String label, int cost) => path([
      ...rest,
      (
        date: date,
        phase: 'Purchase',
        label: label,
        delta: -cost,
        optional: false,
        stage: false,
      ),
    ]);
    final first = stages.first.date;
    result['cash'] = purchase(first, 'Pay in full', principal);
    final due = terms.containsKey('due') ? _date(terms['due']) : null;
    final clear = terms.containsKey('clear') ? _date(terms['clear']) : null;
    final fee = terms.containsKey('feeMinor') ? _int(terms['feeMinor']) : null;
    final rate = terms.containsKey('lateBps')
        ? _int(terms['lateBps'], max: 100000)
        : null;
    if ([due, clear].nonNulls.any((day) => _iso(day).compareTo(first) < 0)) {
      throw const FormatException(
        'Payment terms cannot precede the first stage.',
      );
    }
    if (due == null || clear == null || fee == null || rate == null) {
      result['warning'] = 'Deferred estimate unavailable. Enter due and clearing dates, fee and annual late rate, including explicit zeros.';
      return result;
    }
    final late = max(0, clear.difference(due).inDays);
    // One payoff, flat fee and simple ACT/365 late interest on principal.
    final divisor = BigInt.from(3650000);
    final interest =
        ((BigInt.from(principal) * BigInt.from(rate * late) + (divisor >> 1)) ~/
                divisor)
            .toInt();
    final total = principal + fee + interest;
    // Reserve room for opening cash, all other flows and the buffer.
    if (total > 9007199254740991 - (maxOccurrences + 2) * maxMoney) {
      throw const FormatException('Payoff exceeds the supported range.');
    }
    result['deferred'] = {
      ...purchase(_iso(clear), 'Payoff including fee and interest', total),
      'lateDays': late,
      'interestMinor': interest,
      'payoffMinor': total,
    };
    result['warning'] =
        'Unverified terms. $late days late. Simple late interest only. No credit or returns assumed.';
    return result;
  }
}
