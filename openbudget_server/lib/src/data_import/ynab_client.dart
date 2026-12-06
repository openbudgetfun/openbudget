import 'dart:convert';

import 'package:http/http.dart' as http;
import 'package:meta/meta.dart';
import 'package:openbudget_core/openbudget_core.dart';
import 'package:openbudget_server/src/generated/protocol.dart';

/// Reads a person's YNAB plans with the personal access token they paste.
///
/// YNAB's API (https://api.ynab.com/, read 2026-12-06) takes the token as a
/// bearer header, allows 200 requests an hour per token, and returns a whole
/// plan from `GET /v1/plans/{plan_id}`. An import makes two requests: the
/// plan list and the chosen plan.
///
/// The token is used for those two requests and then dropped. It is never
/// stored, logged or sent anywhere else. YNAB's terms ask apps not to request
/// bank credentials and to keep tokens secure; OAuth apps are reviewed and
/// YNAB says it may decline ones that pass data to AI models, which is why
/// OpenBudget asks for a personal token the person creates and can revoke.
abstract final class YnabClient {
  static const _base = 'https://api.ynab.com/v1';
  static const _timeout = Duration(seconds: 60);

  /// The largest plan body read, so a runaway response cannot exhaust memory.
  static const int maxPlanBytes = 64 * 1024 * 1024;

  /// The network call, replaceable in tests.
  @visibleForTesting
  static Future<http.Response> Function(Uri, Map<String, String>) debugGet =
      _httpGet;

  /// Restores the network after a test.
  @visibleForTesting
  static void resetForTests() => debugGet = _httpGet;

  static Future<http.Response> _httpGet(
    Uri uri,
    Map<String, String> headers,
  ) => http.get(uri, headers: headers).timeout(_timeout);

  /// Lists the plans [token] can read, most recently changed first.
  static Future<List<YnabPlanChoice>> plans(String token) async {
    final body = await _fetch(token, '/plans');
    final plans = YnabPlanReader.plans(body);
    final choices =
        [
          for (final plan in plans)
            YnabPlanChoice(
              id: plan.id,
              name: plan.name,
              lastModifiedOn: plan.lastModifiedOn == null
                  ? null
                  : DateTime.tryParse(plan.lastModifiedOn!)?.toUtc(),
            ),
        ]..sort((a, b) {
          final left = a.lastModifiedOn;
          final right = b.lastModifiedOn;
          if (left == null || right == null) return a.name.compareTo(b.name);
          return right.compareTo(left);
        });
    return choices;
  }

  /// Fetches one whole plan.
  static Future<Map<String, Object?>> plan(String token, String planId) {
    if (!RegExp(r'^[A-Za-z0-9-]{1,64}$').hasMatch(planId)) {
      throw ValidationException(message: 'Choose one of your YNAB plans.');
    }
    return _fetch(token, '/plans/$planId');
  }

  static Future<Map<String, Object?>> _fetch(String token, String path) async {
    final trimmed = token.trim();
    if (trimmed.isEmpty ||
        trimmed.length > 512 ||
        !RegExp(r'^[A-Za-z0-9_\-.]+$').hasMatch(trimmed)) {
      throw ValidationException(
        message:
            'That doesn’t look like a YNAB personal access token. Copy '
            'it again from YNAB’s Developer Settings.',
      );
    }
    final http.Response response;
    try {
      response = await debugGet(Uri.parse('$_base$path'), {
        'Authorization': 'Bearer $trimmed',
        'Accept': 'application/json',
      });
    } on Exception {
      throw ValidationException(
        message: 'OpenBudget couldn’t reach YNAB. Try again in a moment.',
      );
    }
    switch (response.statusCode) {
      case 200:
        break;
      case 401:
        throw ValidationException(
          message:
              'YNAB didn’t accept that token. Make a new personal access '
              'token in YNAB’s Developer Settings and paste it here.',
        );
      case 404:
        throw ValidationException(
          message: 'YNAB couldn’t find that plan. Choose it again.',
        );
      case 429:
        throw ValidationException(
          message:
              'YNAB allows 200 requests an hour for each token. Wait a few '
              'minutes and try again.',
        );
      default:
        throw ValidationException(
          message:
              'YNAB answered with an error (${response.statusCode}). Try '
              'again in a moment.',
        );
    }
    if (response.bodyBytes.length > maxPlanBytes) {
      throw ValidationException(
        message:
            'This plan is larger than OpenBudget can import in one go. '
            'Export it from YNAB as files instead.',
      );
    }
    final decoded = jsonDecode(utf8.decode(response.bodyBytes));
    if (decoded is! Map) {
      throw ValidationException(message: 'YNAB sent something unexpected.');
    }
    return decoded.cast<String, Object?>();
  }
}
