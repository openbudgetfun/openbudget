/* AUTOMATICALLY GENERATED CODE DO NOT MODIFY */
/*   To generate run: "serverpod generate"    */

// ignore_for_file: implementation_imports
// ignore_for_file: library_private_types_in_public_api
// ignore_for_file: non_constant_identifier_names
// ignore_for_file: public_member_api_docs
// ignore_for_file: type_literal_in_constant_pattern
// ignore_for_file: use_super_parameters
// ignore_for_file: invalid_use_of_internal_member

// ignore_for_file: no_leading_underscores_for_library_prefixes
import 'package:openbudget_client/src/protocol/protocol.dart' as _irkl4crj;
import 'package:serverpod_client/serverpod_client.dart' as _isc;

import '../notices/fine_review_currency_view.dart' as _iexzkfdi;

/// What fines and fees cost over a window, and what deadlines kept or
/// could have kept, per currency. Never summed across currencies.
abstract class FineReviewView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  FineReviewView._({
    required this.from,
    required this.to,
    required this.months,
    required this.currencies,
    required this.assumptions,
    required this.disclaimerKey,
  });

  factory FineReviewView({
    required DateTime from,
    required DateTime to,
    required int months,
    required List<_iexzkfdi.FineReviewCurrencyView> currencies,
    required List<String> assumptions,
    required String disclaimerKey,
  }) = _FineReviewViewImpl;

  factory FineReviewView.fromJson(Map<String, dynamic> jsonSerialization) {
    return FineReviewView(
      from: _isc.DateTimeJsonExtension.fromJson(jsonSerialization['from']),
      to: _isc.DateTimeJsonExtension.fromJson(jsonSerialization['to']),
      months: jsonSerialization['months'] as int,
      currencies: _irkl4crj.Protocol()
          .deserialize<List<_iexzkfdi.FineReviewCurrencyView>>(
            jsonSerialization['currencies'],
          ),
      assumptions: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['assumptions'],
      ),
      disclaimerKey: jsonSerialization['disclaimerKey'] as String,
    );
  }

  /// First and last civil dates covered.
  DateTime from;

  DateTime to;

  int months;

  List<_iexzkfdi.FineReviewCurrencyView> currencies;

  /// What every saving assumes, in plain words.
  List<String> assumptions;

  /// The guidance disclaimer key the app shows with the figures.
  String disclaimerKey;

  /// Returns a shallow copy of this [FineReviewView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  FineReviewView copyWith({
    DateTime? from,
    DateTime? to,
    int? months,
    List<_iexzkfdi.FineReviewCurrencyView>? currencies,
    List<String>? assumptions,
    String? disclaimerKey,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'FineReviewView',
      'from': from.toJson(),
      'to': to.toJson(),
      'months': months,
      'currencies': currencies.toJson(valueToJson: (v) => v.toJson()),
      'assumptions': assumptions.toJson(),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'FineReviewView',
      'from': from.toJson(),
      'to': to.toJson(),
      'months': months,
      'currencies': currencies.toJson(
        valueToJson: (v) => v.toJsonForProtocol(),
      ),
      'assumptions': assumptions.toJson(),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _FineReviewViewImpl extends FineReviewView {
  _FineReviewViewImpl({
    required DateTime from,
    required DateTime to,
    required int months,
    required List<_iexzkfdi.FineReviewCurrencyView> currencies,
    required List<String> assumptions,
    required String disclaimerKey,
  }) : super._(
         from: from,
         to: to,
         months: months,
         currencies: currencies,
         assumptions: assumptions,
         disclaimerKey: disclaimerKey,
       );

  /// Returns a shallow copy of this [FineReviewView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  FineReviewView copyWith({
    DateTime? from,
    DateTime? to,
    int? months,
    List<_iexzkfdi.FineReviewCurrencyView>? currencies,
    List<String>? assumptions,
    String? disclaimerKey,
  }) {
    return FineReviewView(
      from: from ?? this.from,
      to: to ?? this.to,
      months: months ?? this.months,
      currencies:
          currencies ?? this.currencies.map((e0) => e0.copyWith()).toList(),
      assumptions: assumptions ?? this.assumptions.map((e0) => e0).toList(),
      disclaimerKey: disclaimerKey ?? this.disclaimerKey,
    );
  }
}
