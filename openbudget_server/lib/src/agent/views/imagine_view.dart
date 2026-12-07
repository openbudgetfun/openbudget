import 'package:openbudget_server/src/agent/views/what_if_view.dart';
import 'package:openbudget_server/src/generated/protocol.dart';

/// A ready-made agent view of an imagined future from the imagination
/// station: take-home pay and the year-by-year path beside today's, the
/// month's budget both ways, and when any big cost could be met.
///
/// Labels the person or the agent wrote travel in the view's data, never in
/// the document's text, so no label can change what the document does.
final class ImagineView {
  const ImagineView({
    required this.title,
    required this.source,
    required this.data,
  });

  factory ImagineView.of(ImaginedFutureView future) {
    final currency = future.currencyCode;
    final symbol = currencySymbol(currency);
    final unit = _pow10(currencyDecimals(currency));
    int major(int minor) => (minor / unit).round();

    final years = future.years;
    final last = years.isEmpty ? null : years.last;
    final data = <String, Object?>{
      'title': future.title,
      'currency': currency,
      'yearCount': last?.year ?? 0,
      'labels': [for (final y in years) _yearLabel(y.year)],
      'todayWorth': [for (final y in years) major(y.todayNetWorthMinor)],
      'imaginedWorth': [for (final y in years) major(y.imaginedNetWorthMinor)],
      'todayCash': [for (final y in years) major(y.todayCashMinor)],
      'imaginedCash': [for (final y in years) major(y.imaginedCashMinor)],
      'takeHomeToday': major(future.takeHomeToday.netMonthlyMinor),
      'takeHomeImagined': major(future.takeHomeImagined.netMonthlyMinor),
      'worthLabel': (last?.year ?? 0) == 1
          ? 'Net worth after a year, imagined'
          : 'Net worth after ${last?.year ?? 0} years, imagined',
      'worthToday': last == null ? 0 : major(last.todayNetWorthMinor),
      'worthImagined': last == null ? 0 : major(last.imaginedNetWorthMinor),
      'budget': [
        for (final line in future.budget)
          {
            'label': line.label,
            'today': major(line.todayMinor),
            'imagined': major(line.imaginedMinor),
          },
      ],
      'costs': [
        for (final cost in future.bigCosts)
          {
            'label': cost.label,
            'amount': major(cost.amountMinor),
            'today': _when(cost.monthOnTodaysPath),
            'imagined': _when(cost.monthOnImaginedPath),
            'saving': major(cost.monthlySavingNeededMinor),
          },
      ],
      'runsOut': future.firstMonthCashBelowZero ?? 0,
      'notes': [...future.notes, _disclaimer].join('\n\n'),
    };
    final s = '"$symbol"';
    final buffer = StringBuffer()
      ..writeln('# {title}')
      ..writeln()
      ..writeln(
        'Your imagined future beside carrying on as you are. Amounts in '
        '{currency}.',
      )
      ..writeln()
      ..writeln('<Row equal>')
      ..writeln()
      ..writeln(
        '<Stat label="Take-home a month, imagined" value={takeHomeImagined} '
        'delta={takeHomeImagined - takeHomeToday} format="money" '
        'symbol=$s />',
      )
      ..writeln(
        '<Stat label={worthLabel} '
        'value={worthImagined} delta={worthImagined - worthToday} '
        'format="money" symbol=$s />',
      )
      ..writeln()
      ..writeln('</Row>')
      ..writeln()
      ..writeln('<Show when={yearCount > 0}>')
      ..writeln()
      ..writeln(
        '<Chart type="line" title="Net worth" labels={labels} '
        'format="money" symbol=$s>',
      )
      ..writeln('  <Series name="As you are" values={todayWorth} />')
      ..writeln('  <Series name="Imagined" values={imaginedWorth} />')
      ..writeln('</Chart>')
      ..writeln()
      ..writeln(
        '<Chart type="line" title="Cash" labels={labels} '
        'format="money" symbol=$s>',
      )
      ..writeln('  <Series name="As you are" values={todayCash} />')
      ..writeln('  <Series name="Imagined" values={imaginedCash} />')
      ..writeln('</Chart>')
      ..writeln()
      ..writeln('</Show>')
      ..writeln()
      ..writeln('<Show when={len(budget) > 0}>')
      ..writeln()
      ..writeln('## A month of your budget')
      ..writeln()
      ..writeln(
        '<DataTable rows={budget} columns={["label", "today", "imagined"]} '
        'headers={["", "Today", "Imagined"]} money={["today", "imagined"]} '
        'symbol=$s />',
      )
      ..writeln()
      ..writeln('</Show>')
      ..writeln()
      ..writeln('<Show when={len(costs) > 0}>')
      ..writeln()
      ..writeln('## Big costs')
      ..writeln()
      ..writeln(
        '<DataTable rows={costs} '
        'columns={["label", "amount", "today", "imagined", "saving"]} '
        'headers={["", "Cost", "As you are", "Imagined", '
        '"Saving a month to meet it"]} money={["amount", "saving"]} '
        'symbol=$s />',
      )
      ..writeln()
      ..writeln('</Show>')
      ..writeln()
      ..writeln('<Show when={runsOut > 0}>')
      ..writeln()
      ..writeln('<Callout kind="warning">')
      ..writeln()
      ..writeln('In this future, cash runs out in month {runsOut}.')
      ..writeln()
      ..writeln('</Callout>')
      ..writeln()
      ..writeln('</Show>')
      ..writeln()
      // Content on lines of its own is Markdown, which wraps.
      ..writeln('<Callout kind="note" title="How this is worked out">')
      ..writeln()
      ..writeln('{notes}')
      ..writeln()
      ..writeln('</Callout>');
    return ImagineView(title: future.title, source: '$buffer', data: data);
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

const String _disclaimer =
    'Tax is an estimate for one tax year, not a payslip. This is guidance, '
    'not financial advice.';

String _yearLabel(int year) => year == 0 ? 'Now' : 'Year $year';

/// When a cost could be met, in words.
String _when(int? month) {
  if (month == null) return 'Not within 100 years';
  if (month <= 0) return 'Now';
  if (month < 24) return month == 1 ? 'In a month' : 'In $month months';
  final years = month ~/ 12;
  final rest = month % 12;
  return rest == 0 ? 'In $years years' : 'In $years years, $rest months';
}

int _pow10(int digits) {
  var result = 1;
  for (var i = 0; i < digits; i++) {
    result *= 10;
  }
  return result;
}
