import 'package:openbudget_core/openbudget_core.dart';

/// A ready-made agent view of a what-if forecast: net worth and cash on
/// today's path against each scenario, with what changes at the end.
///
/// Everything the agent or the person wrote, such as scenario labels, goes
/// through the view's data, never into the document's text, so no label
/// can change what the document does.
final class WhatIfView {
  const WhatIfView({
    required this.title,
    required this.source,
    required this.data,
  });

  /// Builds the view of [forecast]. [start] is this month, for the labels.
  factory WhatIfView.of(
    ScenarioForecast forecast, {
    required String title,
    required DateTime start,
  }) {
    final currency = forecast.currencyCode;
    final symbol = currencySymbol(currency);
    final decimals = currencyDecimals(currency);
    final picks = _sampleMonths(forecast.months);
    // Whole units read better over years, and the gap between paths is
    // far larger than a penny.
    int major(int minor) => (minor / _pow10(decimals)).round();
    List<int> series(ForecastPath path, int Function(ForecastPoint) of) => [
      for (final month in picks) major(of(path.points[month])),
    ];

    final names = [for (final path in forecast.scenarios) path.label];
    final data = <String, Object?>{
      'title': title,
      'currency': currency,
      'labels': [for (final month in picks) _label(start, month)],
      'names': names,
      'horizon': _horizon(forecast.months),
      'todayWorth': series(forecast.today, (p) => p.netWorthMinor),
      'todayCash': series(forecast.today, (p) => p.cashMinor),
      for (var i = 0; i < forecast.scenarios.length; i++) ...{
        'worth$i': series(forecast.scenarios[i], (p) => p.netWorthMinor),
        'cash$i': series(forecast.scenarios[i], (p) => p.cashMinor),
      },
      'runsOut': [
        for (final path in forecast.scenarios)
          path.firstMonthCashBelowZero ?? 0,
      ],
      'todayRunsOut': forecast.today.firstMonthCashBelowZero ?? 0,
    };

    final s = '"$symbol"';
    final buffer = StringBuffer()
      ..writeln('# {title}')
      ..writeln()
      ..writeln(
        'Over the next {horizon}, compared with carrying on as you are. '
        'Amounts in {currency}. These monthly totals can hide a shortfall '
        'before payday. Use Projects to check exact payment dates.',
      )
      ..writeln()
      ..writeln('<Row equal>')
      ..writeln()
      ..writeln(
        '<Stat label="Net worth, as you are" '
        'value={get(todayWorth, len(todayWorth) - 1)} '
        'format="money" symbol=$s />',
      );
    for (var i = 0; i < names.length; i++) {
      buffer.writeln(
        '<Stat label={names[$i]} value={get(worth$i, len(worth$i) - 1)} '
        'delta={get(worth$i, len(worth$i) - 1) - '
        'get(todayWorth, len(todayWorth) - 1)} format="money" symbol=$s />',
      );
    }
    buffer
      ..writeln()
      ..writeln('</Row>')
      ..writeln()
      ..writeln(
        '<Chart type="line" title="Net worth" labels={labels} '
        'format="money" symbol=$s>',
      )
      ..writeln('  <Series name="As you are" values={todayWorth} />');
    for (var i = 0; i < names.length; i++) {
      buffer.writeln('  <Series name={names[$i]} values={worth$i} />');
    }
    buffer
      ..writeln('</Chart>')
      ..writeln()
      ..writeln(
        '<Chart type="line" title="Cash" labels={labels} '
        'format="money" symbol=$s>',
      )
      ..writeln('  <Series name="As you are" values={todayCash} />');
    for (var i = 0; i < names.length; i++) {
      buffer.writeln('  <Series name={names[$i]} values={cash$i} />');
    }
    buffer
      ..writeln('</Chart>')
      ..writeln();
    for (var i = 0; i < names.length; i++) {
      buffer
        ..writeln('<Show when={runsOut[$i] > 0}>')
        ..writeln()
        ..writeln('<Callout kind="warning">')
        ..writeln()
        ..writeln('With {names[$i]}, cash runs out in month {runsOut[$i]}.')
        ..writeln()
        ..writeln('</Callout>')
        ..writeln()
        ..writeln('</Show>')
        ..writeln();
    }
    buffer
      ..writeln('<Show when={todayRunsOut > 0}>')
      ..writeln()
      ..writeln('<Callout kind="warning">')
      ..writeln()
      ..writeln('As you are, cash runs out in month {todayRunsOut}.')
      ..writeln()
      ..writeln('</Callout>')
      ..writeln()
      ..writeln('</Show>')
      ..writeln()
      // Content on lines of its own is Markdown, which wraps.
      ..writeln('<Callout kind="note" title="How this is worked out">')
      ..writeln()
      ..writeln(
        'Income and spending stay at the average of the last three complete '
        'months. Amounts are what lands in or leaves your account, so a bonus '
        'or raise should be after tax. Investment returns are assumptions, '
        'not predictions, and can be negative. Cash earns nothing here and '
        'inflation is left out. This is guidance, not financial advice.',
      )
      ..writeln()
      ..writeln('</Callout>');
    return WhatIfView(title: title, source: buffer.toString(), data: data);
  }

  final String title;
  final String source;
  final Map<String, Object?> data;

  Map<String, Object?> toJson() => {
    'title': title,
    'document': source,
    'data': data,
  };
}

/// The symbol a view shows amounts in [currencyCode] with.
String currencySymbol(String currencyCode) =>
    _symbols[currencyCode.toUpperCase()] ?? '${currencyCode.toUpperCase()} ';

/// How many minor units digits [currencyCode] has.
int currencyDecimals(String currencyCode) =>
    _noDecimals.contains(currencyCode.toUpperCase()) ? 0 : 2;

const Map<String, String> _symbols = {
  'GBP': '£',
  'USD': r'$',
  'EUR': '€',
  'NGN': '₦',
  'JPY': '¥',
  'INR': '₹',
  'KRW': '₩',
  'GHS': 'GH₵',
  'KES': 'KSh ',
  'ZAR': 'R',
  'CAD': r'CA$',
  'AUD': r'A$',
  'NZD': r'NZ$',
  'CHF': 'CHF ',
  'BRL': r'R$',
  'MXN': r'MX$',
};

const Set<String> _noDecimals = {'JPY', 'KRW', 'CLP', 'ISK', 'VND', 'UGX'};

int _pow10(int digits) {
  var result = 1;
  for (var i = 0; i < digits; i++) {
    result *= 10;
  }
  return result;
}

/// Every month up to three years, then every quarter up to ten, then
/// every year, always with the last month.
List<int> _sampleMonths(int months) {
  final step = months <= 36
      ? 1
      : months <= 120
      ? 3
      : 12;
  return [
    for (var m = 0; m <= months; m += step) m,
    if (months % step != 0) months,
  ];
}

const List<String> _monthNames = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'May',
  'Jun',
  'Jul',
  'Aug',
  'Sep',
  'Oct',
  'Nov',
  'Dec',
];

String _label(DateTime start, int month) {
  if (month == 0) return 'Now';
  final index = start.month - 1 + month;
  final year = start.year + index ~/ 12;
  return "${_monthNames[index % 12]} '${(year % 100).toString().padLeft(2, '0')}";
}

String _horizon(int months) {
  if (months % 12 == 0) {
    final years = months ~/ 12;
    return years == 1 ? 'year' : '$years years';
  }
  return months == 1 ? 'month' : '$months months';
}
