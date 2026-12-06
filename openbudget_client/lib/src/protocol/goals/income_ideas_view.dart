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

import '../goals/goal_source_view.dart' as _i4g25sjx;
import '../goals/income_idea_view.dart' as _injf9njp;
import '../goals/pay_benchmark_view.dart' as _i2qpzjh0;

/// Ways to bring more money in, ranked by what the person enjoys, with
/// median pay for their country to compare against.
abstract class IncomeIdeasView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  IncomeIdeasView._({
    required this.countryCode,
    required this.ideas,
    required this.payBenchmarks,
    this.sectorId,
    required this.sources,
    required this.disclaimerKey,
  });

  factory IncomeIdeasView({
    required String countryCode,
    required List<_injf9njp.IncomeIdeaView> ideas,
    required List<_i2qpzjh0.PayBenchmarkView> payBenchmarks,
    String? sectorId,
    required List<_i4g25sjx.GoalSourceView> sources,
    required String disclaimerKey,
  }) = _IncomeIdeasViewImpl;

  factory IncomeIdeasView.fromJson(Map<String, dynamic> jsonSerialization) {
    return IncomeIdeasView(
      countryCode: jsonSerialization['countryCode'] as String,
      ideas: _irkl4crj.Protocol().deserialize<List<_injf9njp.IncomeIdeaView>>(
        jsonSerialization['ideas'],
      ),
      payBenchmarks: _irkl4crj.Protocol()
          .deserialize<List<_i2qpzjh0.PayBenchmarkView>>(
            jsonSerialization['payBenchmarks'],
          ),
      sectorId: jsonSerialization['sectorId'] as String?,
      sources: _irkl4crj.Protocol().deserialize<List<_i4g25sjx.GoalSourceView>>(
        jsonSerialization['sources'],
      ),
      disclaimerKey: jsonSerialization['disclaimerKey'] as String,
    );
  }

  String countryCode;

  List<_injf9njp.IncomeIdeaView> ideas;

  /// Empty outside the countries with figures (GB and US).
  List<_i2qpzjh0.PayBenchmarkView> payBenchmarks;

  /// The benchmark the person said they work in, if any.
  String? sectorId;

  List<_i4g25sjx.GoalSourceView> sources;

  String disclaimerKey;

  /// Returns a shallow copy of this [IncomeIdeasView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  IncomeIdeasView copyWith({
    String? countryCode,
    List<_injf9njp.IncomeIdeaView>? ideas,
    List<_i2qpzjh0.PayBenchmarkView>? payBenchmarks,
    String? sectorId,
    List<_i4g25sjx.GoalSourceView>? sources,
    String? disclaimerKey,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'IncomeIdeasView',
      'countryCode': countryCode,
      'ideas': ideas.toJson(valueToJson: (v) => v.toJson()),
      'payBenchmarks': payBenchmarks.toJson(valueToJson: (v) => v.toJson()),
      if (sectorId != null) 'sectorId': sectorId,
      'sources': sources.toJson(valueToJson: (v) => v.toJson()),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'IncomeIdeasView',
      'countryCode': countryCode,
      'ideas': ideas.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'payBenchmarks': payBenchmarks.toJson(
        valueToJson: (v) => v.toJsonForProtocol(),
      ),
      if (sectorId != null) 'sectorId': sectorId,
      'sources': sources.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _IncomeIdeasViewImpl extends IncomeIdeasView {
  _IncomeIdeasViewImpl({
    required String countryCode,
    required List<_injf9njp.IncomeIdeaView> ideas,
    required List<_i2qpzjh0.PayBenchmarkView> payBenchmarks,
    String? sectorId,
    required List<_i4g25sjx.GoalSourceView> sources,
    required String disclaimerKey,
  }) : super._(
         countryCode: countryCode,
         ideas: ideas,
         payBenchmarks: payBenchmarks,
         sectorId: sectorId,
         sources: sources,
         disclaimerKey: disclaimerKey,
       );

  /// Returns a shallow copy of this [IncomeIdeasView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  IncomeIdeasView copyWith({
    String? countryCode,
    List<_injf9njp.IncomeIdeaView>? ideas,
    List<_i2qpzjh0.PayBenchmarkView>? payBenchmarks,
    Object? sectorId = _Undefined,
    List<_i4g25sjx.GoalSourceView>? sources,
    String? disclaimerKey,
  }) {
    return IncomeIdeasView(
      countryCode: countryCode ?? this.countryCode,
      ideas: ideas ?? this.ideas.map((e0) => e0.copyWith()).toList(),
      payBenchmarks:
          payBenchmarks ??
          this.payBenchmarks.map((e0) => e0.copyWith()).toList(),
      sectorId: sectorId is String? ? sectorId : this.sectorId,
      sources: sources ?? this.sources.map((e0) => e0.copyWith()).toList(),
      disclaimerKey: disclaimerKey ?? this.disclaimerKey,
    );
  }
}
