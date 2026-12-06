import 'dart:convert';

import 'package:http/http.dart' as http;
import 'package:openbudget_server/src/generated/protocol.dart';

/// Thrown when the house price index cannot be read.
class HousePriceUnavailableException implements Exception {
  const HousePriceUnavailableException(this.message);

  final String message;

  @override
  String toString() => message;
}

/// Reads the UK House Price Index from HM Land Registry's linked-data API.
///
/// The index is published monthly under the Open Government Licence, about
/// two months behind. Each region's latest month is cached for a day, so a
/// planning session costs at most one request per region.
///
/// `GET https://landregistry.data.gov.uk/data/ukhpi/region/{slug}/month/{yyyy-mm}.json`
/// answers `{result: {primaryTopic: {averagePrice, percentageAnnualChange,
/// averagePriceFirstTimeBuyer, refMonth, refRegion}}}`. The latest month is
/// found by stepping back from the current month until one answers.
abstract final class HousePriceService {
  static const String _base = 'https://landregistry.data.gov.uk';

  /// Region slugs are lowercase words joined by hyphens.
  static final RegExp _slug = RegExp(r'^[a-z]+(?:-[a-z]+)*$');

  /// The client; tests replace it.
  static http.Client Function() clientFactory = http.Client.new;

  /// The clock; tests replace it.
  static DateTime Function() now = () => DateTime.now().toUtc();

  static final Map<String, HousePriceTrendView> _cache = {};

  /// Forgets cached figures. For tests.
  static void clearCache() => _cache.clear();

  /// The latest index month for [regionSlug], such as `north-west`,
  /// `london`, `manchester` or `united-kingdom`.
  static Future<HousePriceTrendView> latest(String regionSlug) async {
    final slug = regionSlug.trim().toLowerCase();
    if (!_slug.hasMatch(slug) || slug.length > 60) {
      throw ValidationException(
        message:
            'marketRegion must be a UK HPI region slug such as north-west.',
      );
    }
    final cached = _cache[slug];
    final today = now();
    if (cached != null &&
        today.difference(cached.fetchedAt) < const Duration(hours: 24)) {
      return cached;
    }

    final client = clientFactory();
    try {
      // Publication runs about two months behind; look back up to five.
      for (var back = 1; back <= 5; back++) {
        final month = DateTime.utc(today.year, today.month - back);
        final key =
            '${month.year.toString().padLeft(4, '0')}-'
            '${month.month.toString().padLeft(2, '0')}';
        final uri = Uri.parse('$_base/data/ukhpi/region/$slug/month/$key.json');
        final http.Response response;
        try {
          response = await client
              .get(uri, headers: const {'Accept': 'application/json'})
              .timeout(const Duration(seconds: 10));
        } on Object {
          throw const HousePriceUnavailableException(
            'The house price index could not be reached.',
          );
        }
        if (response.statusCode == 404) continue;
        if (response.statusCode != 200) {
          throw HousePriceUnavailableException(
            'The house price index answered ${response.statusCode}.',
          );
        }
        final view = parse(
          response.body,
          slug: slug,
          month: key,
          fetchedAt: today,
          sourceUrl: '$_base/app/ukhpi/browse?location=$_base/id/region/$slug',
        );
        if (view == null) continue;
        _cache[slug] = view;
        return view;
      }
    } finally {
      client.close();
    }
    throw HousePriceUnavailableException(
      'No recent house price figures were found for "$slug".',
    );
  }

  /// Reads one linked-data answer, or null when it holds no figures.
  static HousePriceTrendView? parse(
    String body, {
    required String slug,
    required String month,
    required DateTime fetchedAt,
    required String sourceUrl,
  }) {
    final Object? decoded;
    try {
      decoded = jsonDecode(body);
    } on FormatException {
      return null;
    }
    if (decoded is! Map<String, Object?>) return null;
    final result = decoded['result'];
    if (result is! Map<String, Object?>) return null;
    final topic = result['primaryTopic'];
    if (topic is! Map<String, Object?>) return null;

    final average = _number(topic['averagePrice']);
    final change = _number(topic['percentageAnnualChange']);
    if (average == null || change == null) return null;
    final firstTime = _number(topic['averagePriceFirstTimeBuyer']);
    final refMonth = _text(topic['refMonth']) ?? month;
    final region = topic['refRegion'];
    final name = region is Map<String, Object?>
        ? _label(region['label']) ?? _title(slug)
        : _title(slug);

    return HousePriceTrendView(
      regionSlug: slug,
      regionName: name,
      month: refMonth.length >= 7 ? refMonth.substring(0, 7) : refMonth,
      // Pounds to pence.
      averagePriceMinor: (average * 100).round(),
      annualChangeBps: (change * 100).round(),
      firstTimeBuyerAverageMinor: firstTime == null
          ? null
          : (firstTime * 100).round(),
      sourceUrl: sourceUrl,
      fetchedAt: fetchedAt,
    );
  }

  static num? _number(Object? value) {
    if (value is num) return value;
    if (value is String) return num.tryParse(value);
    if (value is List && value.isNotEmpty) return _number(value.first);
    if (value is Map<String, Object?>) return _number(value['_value']);
    return null;
  }

  static String? _text(Object? value) {
    if (value is String) return value;
    if (value is Map<String, Object?>) return _text(value['_value']);
    return null;
  }

  static String? _label(Object? value) {
    if (value is List) {
      for (final item in value) {
        if (item is Map<String, Object?> && item['_lang'] == 'en') {
          return _text(item);
        }
      }
      return value.isEmpty ? null : _label(value.first);
    }
    return _text(value);
  }

  static String _title(String slug) => slug
      .split('-')
      .map((w) => w.isEmpty ? w : '${w[0].toUpperCase()}${w.substring(1)}')
      .join(' ');
}
