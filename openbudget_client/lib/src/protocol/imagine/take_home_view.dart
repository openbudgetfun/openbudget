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

import '../imagine/imagine_work_kind.dart' as _ixxnzkit;
import '../imagine/take_home_line_view.dart' as _i99naiag;

/// Pay before tax, what comes off it and what is left, for one year.
abstract class TakeHomeView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  TakeHomeView._({
    required this.countryCode,
    required this.work,
    required this.taxYearLabel,
    required this.grossAnnualMinor,
    required this.lines,
    required this.taxMinor,
    required this.contributionsMinor,
    required this.netAnnualMinor,
    required this.netMonthlyMinor,
    required this.effectiveRateBps,
    required this.marginalRateBps,
    required this.supported,
    required this.notes,
    required this.sourceUrls,
  });

  factory TakeHomeView({
    required String countryCode,
    required _ixxnzkit.ImagineWorkKind work,
    required String taxYearLabel,
    required int grossAnnualMinor,
    required List<_i99naiag.TakeHomeLineView> lines,
    required int taxMinor,
    required int contributionsMinor,
    required int netAnnualMinor,
    required int netMonthlyMinor,
    required int effectiveRateBps,
    required int marginalRateBps,
    required bool supported,
    required List<String> notes,
    required List<String> sourceUrls,
  }) = _TakeHomeViewImpl;

  factory TakeHomeView.fromJson(Map<String, dynamic> jsonSerialization) {
    return TakeHomeView(
      countryCode: jsonSerialization['countryCode'] as String,
      work: _ixxnzkit.ImagineWorkKind.fromJson(
        (jsonSerialization['work'] as String),
      ),
      taxYearLabel: jsonSerialization['taxYearLabel'] as String,
      grossAnnualMinor: jsonSerialization['grossAnnualMinor'] as int,
      lines: _irkl4crj.Protocol().deserialize<List<_i99naiag.TakeHomeLineView>>(
        jsonSerialization['lines'],
      ),
      taxMinor: jsonSerialization['taxMinor'] as int,
      contributionsMinor: jsonSerialization['contributionsMinor'] as int,
      netAnnualMinor: jsonSerialization['netAnnualMinor'] as int,
      netMonthlyMinor: jsonSerialization['netMonthlyMinor'] as int,
      effectiveRateBps: jsonSerialization['effectiveRateBps'] as int,
      marginalRateBps: jsonSerialization['marginalRateBps'] as int,
      supported: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['supported'],
      ),
      notes: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['notes'],
      ),
      sourceUrls: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['sourceUrls'],
      ),
    );
  }

  String countryCode;

  _ixxnzkit.ImagineWorkKind work;

  String taxYearLabel;

  int grossAnnualMinor;

  List<_i99naiag.TakeHomeLineView> lines;

  int taxMinor;

  int contributionsMinor;

  int netAnnualMinor;

  int netMonthlyMinor;

  int effectiveRateBps;

  int marginalRateBps;

  bool supported;

  List<String> notes;

  List<String> sourceUrls;

  /// Returns a shallow copy of this [TakeHomeView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  TakeHomeView copyWith({
    String? countryCode,
    _ixxnzkit.ImagineWorkKind? work,
    String? taxYearLabel,
    int? grossAnnualMinor,
    List<_i99naiag.TakeHomeLineView>? lines,
    int? taxMinor,
    int? contributionsMinor,
    int? netAnnualMinor,
    int? netMonthlyMinor,
    int? effectiveRateBps,
    int? marginalRateBps,
    bool? supported,
    List<String>? notes,
    List<String>? sourceUrls,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'TakeHomeView',
      'countryCode': countryCode,
      'work': work.toJson(),
      'taxYearLabel': taxYearLabel,
      'grossAnnualMinor': grossAnnualMinor,
      'lines': lines.toJson(valueToJson: (v) => v.toJson()),
      'taxMinor': taxMinor,
      'contributionsMinor': contributionsMinor,
      'netAnnualMinor': netAnnualMinor,
      'netMonthlyMinor': netMonthlyMinor,
      'effectiveRateBps': effectiveRateBps,
      'marginalRateBps': marginalRateBps,
      'supported': supported,
      'notes': notes.toJson(),
      'sourceUrls': sourceUrls.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'TakeHomeView',
      'countryCode': countryCode,
      'work': work.toJson(),
      'taxYearLabel': taxYearLabel,
      'grossAnnualMinor': grossAnnualMinor,
      'lines': lines.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'taxMinor': taxMinor,
      'contributionsMinor': contributionsMinor,
      'netAnnualMinor': netAnnualMinor,
      'netMonthlyMinor': netMonthlyMinor,
      'effectiveRateBps': effectiveRateBps,
      'marginalRateBps': marginalRateBps,
      'supported': supported,
      'notes': notes.toJson(),
      'sourceUrls': sourceUrls.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _TakeHomeViewImpl extends TakeHomeView {
  _TakeHomeViewImpl({
    required String countryCode,
    required _ixxnzkit.ImagineWorkKind work,
    required String taxYearLabel,
    required int grossAnnualMinor,
    required List<_i99naiag.TakeHomeLineView> lines,
    required int taxMinor,
    required int contributionsMinor,
    required int netAnnualMinor,
    required int netMonthlyMinor,
    required int effectiveRateBps,
    required int marginalRateBps,
    required bool supported,
    required List<String> notes,
    required List<String> sourceUrls,
  }) : super._(
         countryCode: countryCode,
         work: work,
         taxYearLabel: taxYearLabel,
         grossAnnualMinor: grossAnnualMinor,
         lines: lines,
         taxMinor: taxMinor,
         contributionsMinor: contributionsMinor,
         netAnnualMinor: netAnnualMinor,
         netMonthlyMinor: netMonthlyMinor,
         effectiveRateBps: effectiveRateBps,
         marginalRateBps: marginalRateBps,
         supported: supported,
         notes: notes,
         sourceUrls: sourceUrls,
       );

  /// Returns a shallow copy of this [TakeHomeView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  TakeHomeView copyWith({
    String? countryCode,
    _ixxnzkit.ImagineWorkKind? work,
    String? taxYearLabel,
    int? grossAnnualMinor,
    List<_i99naiag.TakeHomeLineView>? lines,
    int? taxMinor,
    int? contributionsMinor,
    int? netAnnualMinor,
    int? netMonthlyMinor,
    int? effectiveRateBps,
    int? marginalRateBps,
    bool? supported,
    List<String>? notes,
    List<String>? sourceUrls,
  }) {
    return TakeHomeView(
      countryCode: countryCode ?? this.countryCode,
      work: work ?? this.work,
      taxYearLabel: taxYearLabel ?? this.taxYearLabel,
      grossAnnualMinor: grossAnnualMinor ?? this.grossAnnualMinor,
      lines: lines ?? this.lines.map((e0) => e0.copyWith()).toList(),
      taxMinor: taxMinor ?? this.taxMinor,
      contributionsMinor: contributionsMinor ?? this.contributionsMinor,
      netAnnualMinor: netAnnualMinor ?? this.netAnnualMinor,
      netMonthlyMinor: netMonthlyMinor ?? this.netMonthlyMinor,
      effectiveRateBps: effectiveRateBps ?? this.effectiveRateBps,
      marginalRateBps: marginalRateBps ?? this.marginalRateBps,
      supported: supported ?? this.supported,
      notes: notes ?? this.notes.map((e0) => e0).toList(),
      sourceUrls: sourceUrls ?? this.sourceUrls.map((e0) => e0).toList(),
    );
  }
}
