import 'package:openbudget_core/openbudget_core.dart';

/// Text an invoice prints: money with its symbol and grouping, and dates as
/// "6 Dec 2026".
abstract final class InvoiceFormat {
  static const _months = [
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

  /// `£1,440.00`, `-€12.50`, `¥1,200` or `CHF 10.00` for a currency whose
  /// symbol is its code.
  static String money(int minor, String currencyCode) {
    final currency = CurrencyCode.tryParse(currencyCode);
    final decimals = currency?.decimals ?? 2;
    final plain = formatMinorUnits(minor.abs(), decimals);
    final dot = plain.indexOf('.');
    final whole = dot < 0 ? plain : plain.substring(0, dot);
    final fraction = dot < 0 ? '' : plain.substring(dot);
    final grouped = StringBuffer();
    for (var i = 0; i < whole.length; i++) {
      if (i > 0 && (whole.length - i) % 3 == 0) grouped.write(',');
      grouped.write(whole[i]);
    }
    final symbol = currency?.symbol ?? currencyCode.toUpperCase();
    final separator = symbol.length > 1 && symbol == currency?.code ? ' ' : '';
    final sign = minor < 0 ? '-' : '';
    return '$sign$symbol$separator$grouped$fraction';
  }

  /// `6 Dec 2026` for a calendar date.
  static String date(DateTime date) =>
      '${date.day} ${_months[date.month - 1]} ${date.year}';

  /// `20%` or `5.5%` for a rate in basis points.
  static String rate(int basisPoints) =>
      '${formatInvoiceRateBasisPoints(basisPoints)}%';
}
