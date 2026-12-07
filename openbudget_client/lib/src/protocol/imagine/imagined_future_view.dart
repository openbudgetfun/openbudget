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

import '../imagine/big_cost_outcome_view.dart' as _ixbw28pe;
import '../imagine/imagine_source_view.dart' as _icfldamc;
import '../imagine/imagined_budget_line_view.dart' as _i39z8aa0;
import '../imagine/imagined_change_input.dart' as _iygn5yem;
import '../imagine/imagined_year_view.dart' as _i2s5lyzy;
import '../imagine/take_home_view.dart' as _i0v028l4;

/// An imagined future beside today.
abstract class ImaginedFutureView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ImaginedFutureView._({
    required this.title,
    this.ideaId,
    required this.currencyCode,
    required this.countryCode,
    required this.changes,
    required this.todayGrossAnnualMinor,
    required this.grossEstimated,
    required this.takeHomeToday,
    required this.takeHomeImagined,
    required this.budgetMonth,
    required this.budget,
    required this.years,
    required this.bigCosts,
    required this.bufferMinor,
    this.firstMonthCashBelowZero,
    required this.notes,
    required this.sources,
    required this.disclaimerKey,
  });

  factory ImaginedFutureView({
    required String title,
    String? ideaId,
    required String currencyCode,
    required String countryCode,
    required List<_iygn5yem.ImaginedChangeInput> changes,
    required int todayGrossAnnualMinor,
    required bool grossEstimated,
    required _i0v028l4.TakeHomeView takeHomeToday,
    required _i0v028l4.TakeHomeView takeHomeImagined,
    required int budgetMonth,
    required List<_i39z8aa0.ImaginedBudgetLineView> budget,
    required List<_i2s5lyzy.ImaginedYearView> years,
    required List<_ixbw28pe.BigCostOutcomeView> bigCosts,
    required int bufferMinor,
    int? firstMonthCashBelowZero,
    required List<String> notes,
    required List<_icfldamc.ImagineSourceView> sources,
    required String disclaimerKey,
  }) = _ImaginedFutureViewImpl;

  factory ImaginedFutureView.fromJson(Map<String, dynamic> jsonSerialization) {
    return ImaginedFutureView(
      title: jsonSerialization['title'] as String,
      ideaId: jsonSerialization['ideaId'] as String?,
      currencyCode: jsonSerialization['currencyCode'] as String,
      countryCode: jsonSerialization['countryCode'] as String,
      changes: _irkl4crj.Protocol()
          .deserialize<List<_iygn5yem.ImaginedChangeInput>>(
            jsonSerialization['changes'],
          ),
      todayGrossAnnualMinor: jsonSerialization['todayGrossAnnualMinor'] as int,
      grossEstimated: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['grossEstimated'],
      ),
      takeHomeToday: _irkl4crj.Protocol().deserialize<_i0v028l4.TakeHomeView>(
        jsonSerialization['takeHomeToday'],
      ),
      takeHomeImagined: _irkl4crj.Protocol()
          .deserialize<_i0v028l4.TakeHomeView>(
            jsonSerialization['takeHomeImagined'],
          ),
      budgetMonth: jsonSerialization['budgetMonth'] as int,
      budget: _irkl4crj.Protocol()
          .deserialize<List<_i39z8aa0.ImaginedBudgetLineView>>(
            jsonSerialization['budget'],
          ),
      years: _irkl4crj.Protocol().deserialize<List<_i2s5lyzy.ImaginedYearView>>(
        jsonSerialization['years'],
      ),
      bigCosts: _irkl4crj.Protocol()
          .deserialize<List<_ixbw28pe.BigCostOutcomeView>>(
            jsonSerialization['bigCosts'],
          ),
      bufferMinor: jsonSerialization['bufferMinor'] as int,
      firstMonthCashBelowZero:
          jsonSerialization['firstMonthCashBelowZero'] as int?,
      notes: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['notes'],
      ),
      sources: _irkl4crj.Protocol()
          .deserialize<List<_icfldamc.ImagineSourceView>>(
            jsonSerialization['sources'],
          ),
      disclaimerKey: jsonSerialization['disclaimerKey'] as String,
    );
  }

  String title;

  String? ideaId;

  String currencyCode;

  String countryCode;

  /// Every change, the idea's first, as worked out.
  List<_iygn5yem.ImaginedChangeInput> changes;

  int todayGrossAnnualMinor;

  /// True when today's pay was worked back from money in.
  bool grossEstimated;

  _i0v028l4.TakeHomeView takeHomeToday;

  _i0v028l4.TakeHomeView takeHomeImagined;

  /// The month the budget shows, from 1.
  int budgetMonth;

  List<_i39z8aa0.ImaginedBudgetLineView> budget;

  List<_i2s5lyzy.ImaginedYearView> years;

  List<_ixbw28pe.BigCostOutcomeView> bigCosts;

  /// Three months of needs, kept back before a big cost is paid.
  int bufferMinor;

  int? firstMonthCashBelowZero;

  List<String> notes;

  List<_icfldamc.ImagineSourceView> sources;

  String disclaimerKey;

  /// Returns a shallow copy of this [ImaginedFutureView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ImaginedFutureView copyWith({
    String? title,
    String? ideaId,
    String? currencyCode,
    String? countryCode,
    List<_iygn5yem.ImaginedChangeInput>? changes,
    int? todayGrossAnnualMinor,
    bool? grossEstimated,
    _i0v028l4.TakeHomeView? takeHomeToday,
    _i0v028l4.TakeHomeView? takeHomeImagined,
    int? budgetMonth,
    List<_i39z8aa0.ImaginedBudgetLineView>? budget,
    List<_i2s5lyzy.ImaginedYearView>? years,
    List<_ixbw28pe.BigCostOutcomeView>? bigCosts,
    int? bufferMinor,
    int? firstMonthCashBelowZero,
    List<String>? notes,
    List<_icfldamc.ImagineSourceView>? sources,
    String? disclaimerKey,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImaginedFutureView',
      'title': title,
      if (ideaId != null) 'ideaId': ideaId,
      'currencyCode': currencyCode,
      'countryCode': countryCode,
      'changes': changes.toJson(valueToJson: (v) => v.toJson()),
      'todayGrossAnnualMinor': todayGrossAnnualMinor,
      'grossEstimated': grossEstimated,
      'takeHomeToday': takeHomeToday.toJson(),
      'takeHomeImagined': takeHomeImagined.toJson(),
      'budgetMonth': budgetMonth,
      'budget': budget.toJson(valueToJson: (v) => v.toJson()),
      'years': years.toJson(valueToJson: (v) => v.toJson()),
      'bigCosts': bigCosts.toJson(valueToJson: (v) => v.toJson()),
      'bufferMinor': bufferMinor,
      if (firstMonthCashBelowZero != null)
        'firstMonthCashBelowZero': firstMonthCashBelowZero,
      'notes': notes.toJson(),
      'sources': sources.toJson(valueToJson: (v) => v.toJson()),
      'disclaimerKey': disclaimerKey,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImaginedFutureView',
      'title': title,
      if (ideaId != null) 'ideaId': ideaId,
      'currencyCode': currencyCode,
      'countryCode': countryCode,
      'changes': changes.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'todayGrossAnnualMinor': todayGrossAnnualMinor,
      'grossEstimated': grossEstimated,
      'takeHomeToday': takeHomeToday.toJsonForProtocol(),
      'takeHomeImagined': takeHomeImagined.toJsonForProtocol(),
      'budgetMonth': budgetMonth,
      'budget': budget.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'years': years.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'bigCosts': bigCosts.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'bufferMinor': bufferMinor,
      if (firstMonthCashBelowZero != null)
        'firstMonthCashBelowZero': firstMonthCashBelowZero,
      'notes': notes.toJson(),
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

class _ImaginedFutureViewImpl extends ImaginedFutureView {
  _ImaginedFutureViewImpl({
    required String title,
    String? ideaId,
    required String currencyCode,
    required String countryCode,
    required List<_iygn5yem.ImaginedChangeInput> changes,
    required int todayGrossAnnualMinor,
    required bool grossEstimated,
    required _i0v028l4.TakeHomeView takeHomeToday,
    required _i0v028l4.TakeHomeView takeHomeImagined,
    required int budgetMonth,
    required List<_i39z8aa0.ImaginedBudgetLineView> budget,
    required List<_i2s5lyzy.ImaginedYearView> years,
    required List<_ixbw28pe.BigCostOutcomeView> bigCosts,
    required int bufferMinor,
    int? firstMonthCashBelowZero,
    required List<String> notes,
    required List<_icfldamc.ImagineSourceView> sources,
    required String disclaimerKey,
  }) : super._(
         title: title,
         ideaId: ideaId,
         currencyCode: currencyCode,
         countryCode: countryCode,
         changes: changes,
         todayGrossAnnualMinor: todayGrossAnnualMinor,
         grossEstimated: grossEstimated,
         takeHomeToday: takeHomeToday,
         takeHomeImagined: takeHomeImagined,
         budgetMonth: budgetMonth,
         budget: budget,
         years: years,
         bigCosts: bigCosts,
         bufferMinor: bufferMinor,
         firstMonthCashBelowZero: firstMonthCashBelowZero,
         notes: notes,
         sources: sources,
         disclaimerKey: disclaimerKey,
       );

  /// Returns a shallow copy of this [ImaginedFutureView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ImaginedFutureView copyWith({
    String? title,
    Object? ideaId = _Undefined,
    String? currencyCode,
    String? countryCode,
    List<_iygn5yem.ImaginedChangeInput>? changes,
    int? todayGrossAnnualMinor,
    bool? grossEstimated,
    _i0v028l4.TakeHomeView? takeHomeToday,
    _i0v028l4.TakeHomeView? takeHomeImagined,
    int? budgetMonth,
    List<_i39z8aa0.ImaginedBudgetLineView>? budget,
    List<_i2s5lyzy.ImaginedYearView>? years,
    List<_ixbw28pe.BigCostOutcomeView>? bigCosts,
    int? bufferMinor,
    Object? firstMonthCashBelowZero = _Undefined,
    List<String>? notes,
    List<_icfldamc.ImagineSourceView>? sources,
    String? disclaimerKey,
  }) {
    return ImaginedFutureView(
      title: title ?? this.title,
      ideaId: ideaId is String? ? ideaId : this.ideaId,
      currencyCode: currencyCode ?? this.currencyCode,
      countryCode: countryCode ?? this.countryCode,
      changes: changes ?? this.changes.map((e0) => e0.copyWith()).toList(),
      todayGrossAnnualMinor:
          todayGrossAnnualMinor ?? this.todayGrossAnnualMinor,
      grossEstimated: grossEstimated ?? this.grossEstimated,
      takeHomeToday: takeHomeToday ?? this.takeHomeToday.copyWith(),
      takeHomeImagined: takeHomeImagined ?? this.takeHomeImagined.copyWith(),
      budgetMonth: budgetMonth ?? this.budgetMonth,
      budget: budget ?? this.budget.map((e0) => e0.copyWith()).toList(),
      years: years ?? this.years.map((e0) => e0.copyWith()).toList(),
      bigCosts: bigCosts ?? this.bigCosts.map((e0) => e0.copyWith()).toList(),
      bufferMinor: bufferMinor ?? this.bufferMinor,
      firstMonthCashBelowZero: firstMonthCashBelowZero is int?
          ? firstMonthCashBelowZero
          : this.firstMonthCashBelowZero,
      notes: notes ?? this.notes.map((e0) => e0).toList(),
      sources: sources ?? this.sources.map((e0) => e0.copyWith()).toList(),
      disclaimerKey: disclaimerKey ?? this.disclaimerKey,
    );
  }
}
