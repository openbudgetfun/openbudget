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
import 'package:openbudget_server/src/generated/protocol.dart' as _is0sbm8r;
import 'package:serverpod/serverpod.dart' as _is;

import '../imagine/imagine_idea_view.dart' as _i39u2ekk;
import '../imagine/imagine_source_view.dart' as _icfldamc;

/// Everything the imagine screen opens with.
abstract class ImagineStartView
    implements _is.SerializableModel, _is.ProtocolSerialization {
  ImagineStartView._({
    required this.currencyCode,
    required this.countryCode,
    required this.taxSupported,
    required this.monthlyIncomeMinor,
    required this.monthlySpendingMinor,
    required this.cashMinor,
    required this.ideas,
    required this.sources,
    required this.disclaimerKey,
  });

  factory ImagineStartView({
    required String currencyCode,
    required String countryCode,
    required bool taxSupported,
    required int monthlyIncomeMinor,
    required int monthlySpendingMinor,
    required int cashMinor,
    required List<_i39u2ekk.ImagineIdeaView> ideas,
    required List<_icfldamc.ImagineSourceView> sources,
    required String disclaimerKey,
  }) = _ImagineStartViewImpl;

  factory ImagineStartView.fromJson(Map<String, dynamic> jsonSerialization) {
    return ImagineStartView(
      currencyCode: jsonSerialization['currencyCode'] as String,
      countryCode: jsonSerialization['countryCode'] as String,
      taxSupported: _is.BoolJsonExtension.fromJson(
        jsonSerialization['taxSupported'],
      ),
      monthlyIncomeMinor: jsonSerialization['monthlyIncomeMinor'] as int,
      monthlySpendingMinor: jsonSerialization['monthlySpendingMinor'] as int,
      cashMinor: jsonSerialization['cashMinor'] as int,
      ideas: _is0sbm8r.Protocol().deserialize<List<_i39u2ekk.ImagineIdeaView>>(
        jsonSerialization['ideas'],
      ),
      sources: _is0sbm8r.Protocol()
          .deserialize<List<_icfldamc.ImagineSourceView>>(
            jsonSerialization['sources'],
          ),
      disclaimerKey: jsonSerialization['disclaimerKey'] as String,
    );
  }

  String currencyCode;

  String countryCode;

  /// False when there are no tax rules for the country: figures are
  /// before tax.
  bool taxSupported;

  /// Average money in a month over the last three complete months.
  int monthlyIncomeMinor;

  int monthlySpendingMinor;

  int cashMinor;

  List<_i39u2ekk.ImagineIdeaView> ideas;

  List<_icfldamc.ImagineSourceView> sources;

  String disclaimerKey;

  /// Returns a shallow copy of this [ImagineStartView]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  ImagineStartView copyWith({
    String? currencyCode,
    String? countryCode,
    bool? taxSupported,
    int? monthlyIncomeMinor,
    int? monthlySpendingMinor,
    int? cashMinor,
    List<_i39u2ekk.ImagineIdeaView>? ideas,
    List<_icfldamc.ImagineSourceView>? sources,
    String? disclaimerKey,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImagineStartView',
      'currencyCode': currencyCode,
      'countryCode': countryCode,
      'taxSupported': taxSupported,
      'monthlyIncomeMinor': monthlyIncomeMinor,
      'monthlySpendingMinor': monthlySpendingMinor,
      'cashMinor': cashMinor,
      'ideas': ideas.toJson(valueToJson: (v) => v.toJson()),
      'sources': sources.toJson(valueToJson: (v) => v.toJson()),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImagineStartView',
      'currencyCode': currencyCode,
      'countryCode': countryCode,
      'taxSupported': taxSupported,
      'monthlyIncomeMinor': monthlyIncomeMinor,
      'monthlySpendingMinor': monthlySpendingMinor,
      'cashMinor': cashMinor,
      'ideas': ideas.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'sources': sources.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _ImagineStartViewImpl extends ImagineStartView {
  _ImagineStartViewImpl({
    required String currencyCode,
    required String countryCode,
    required bool taxSupported,
    required int monthlyIncomeMinor,
    required int monthlySpendingMinor,
    required int cashMinor,
    required List<_i39u2ekk.ImagineIdeaView> ideas,
    required List<_icfldamc.ImagineSourceView> sources,
    required String disclaimerKey,
  }) : super._(
         currencyCode: currencyCode,
         countryCode: countryCode,
         taxSupported: taxSupported,
         monthlyIncomeMinor: monthlyIncomeMinor,
         monthlySpendingMinor: monthlySpendingMinor,
         cashMinor: cashMinor,
         ideas: ideas,
         sources: sources,
         disclaimerKey: disclaimerKey,
       );

  /// Returns a shallow copy of this [ImagineStartView]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  @override
  ImagineStartView copyWith({
    String? currencyCode,
    String? countryCode,
    bool? taxSupported,
    int? monthlyIncomeMinor,
    int? monthlySpendingMinor,
    int? cashMinor,
    List<_i39u2ekk.ImagineIdeaView>? ideas,
    List<_icfldamc.ImagineSourceView>? sources,
    String? disclaimerKey,
  }) {
    return ImagineStartView(
      currencyCode: currencyCode ?? this.currencyCode,
      countryCode: countryCode ?? this.countryCode,
      taxSupported: taxSupported ?? this.taxSupported,
      monthlyIncomeMinor: monthlyIncomeMinor ?? this.monthlyIncomeMinor,
      monthlySpendingMinor: monthlySpendingMinor ?? this.monthlySpendingMinor,
      cashMinor: cashMinor ?? this.cashMinor,
      ideas: ideas ?? this.ideas.map((e0) => e0.copyWith()).toList(),
      sources: sources ?? this.sources.map((e0) => e0.copyWith()).toList(),
      disclaimerKey: disclaimerKey ?? this.disclaimerKey,
    );
  }
}
