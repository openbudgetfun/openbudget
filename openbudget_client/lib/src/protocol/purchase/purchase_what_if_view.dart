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

import '../purchase/plan_cut_view.dart' as _i3ugwz9b;
import '../purchase/plan_month_view.dart' as _iv4p9huu;

/// The household with and without a purchase, month by month, and what
/// the purchase would ask of it.
abstract class PurchaseWhatIfView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  PurchaseWhatIfView._({
    required this.months,
    required this.surplusNowMinor,
    required this.surplusAfterMinor,
    required this.shortfallMinor,
    required this.cuts,
    required this.cutsCoverShortfall,
    required this.incomeNeededMinor,
    this.firstMonthCashBelowZero,
    required this.baselineNotes,
  });

  factory PurchaseWhatIfView({
    required List<_iv4p9huu.PlanMonthView> months,
    required int surplusNowMinor,
    required int surplusAfterMinor,
    required int shortfallMinor,
    required List<_i3ugwz9b.PlanCutView> cuts,
    required bool cutsCoverShortfall,
    required int incomeNeededMinor,
    int? firstMonthCashBelowZero,
    required List<String> baselineNotes,
  }) = _PurchaseWhatIfViewImpl;

  factory PurchaseWhatIfView.fromJson(Map<String, dynamic> jsonSerialization) {
    return PurchaseWhatIfView(
      months: _irkl4crj.Protocol().deserialize<List<_iv4p9huu.PlanMonthView>>(
        jsonSerialization['months'],
      ),
      surplusNowMinor: jsonSerialization['surplusNowMinor'] as int,
      surplusAfterMinor: jsonSerialization['surplusAfterMinor'] as int,
      shortfallMinor: jsonSerialization['shortfallMinor'] as int,
      cuts: _irkl4crj.Protocol().deserialize<List<_i3ugwz9b.PlanCutView>>(
        jsonSerialization['cuts'],
      ),
      cutsCoverShortfall: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['cutsCoverShortfall'],
      ),
      incomeNeededMinor: jsonSerialization['incomeNeededMinor'] as int,
      firstMonthCashBelowZero:
          jsonSerialization['firstMonthCashBelowZero'] as int?,
      baselineNotes: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['baselineNotes'],
      ),
    );
  }

  List<_iv4p9huu.PlanMonthView> months;

  int surplusNowMinor;

  int surplusAfterMinor;

  int shortfallMinor;

  List<_i3ugwz9b.PlanCutView> cuts;

  bool cutsCoverShortfall;

  int incomeNeededMinor;

  int? firstMonthCashBelowZero;

  /// What the baseline was read from, in plain words.
  List<String> baselineNotes;

  /// Returns a shallow copy of this [PurchaseWhatIfView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  PurchaseWhatIfView copyWith({
    List<_iv4p9huu.PlanMonthView>? months,
    int? surplusNowMinor,
    int? surplusAfterMinor,
    int? shortfallMinor,
    List<_i3ugwz9b.PlanCutView>? cuts,
    bool? cutsCoverShortfall,
    int? incomeNeededMinor,
    int? firstMonthCashBelowZero,
    List<String>? baselineNotes,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'PurchaseWhatIfView',
      'months': months.toJson(valueToJson: (v) => v.toJson()),
      'surplusNowMinor': surplusNowMinor,
      'surplusAfterMinor': surplusAfterMinor,
      'shortfallMinor': shortfallMinor,
      'cuts': cuts.toJson(valueToJson: (v) => v.toJson()),
      'cutsCoverShortfall': cutsCoverShortfall,
      'incomeNeededMinor': incomeNeededMinor,
      if (firstMonthCashBelowZero != null)
        'firstMonthCashBelowZero': firstMonthCashBelowZero,
      'baselineNotes': baselineNotes.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'PurchaseWhatIfView',
      'months': months.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'surplusNowMinor': surplusNowMinor,
      'surplusAfterMinor': surplusAfterMinor,
      'shortfallMinor': shortfallMinor,
      'cuts': cuts.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'cutsCoverShortfall': cutsCoverShortfall,
      'incomeNeededMinor': incomeNeededMinor,
      if (firstMonthCashBelowZero != null)
        'firstMonthCashBelowZero': firstMonthCashBelowZero,
      'baselineNotes': baselineNotes.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _PurchaseWhatIfViewImpl extends PurchaseWhatIfView {
  _PurchaseWhatIfViewImpl({
    required List<_iv4p9huu.PlanMonthView> months,
    required int surplusNowMinor,
    required int surplusAfterMinor,
    required int shortfallMinor,
    required List<_i3ugwz9b.PlanCutView> cuts,
    required bool cutsCoverShortfall,
    required int incomeNeededMinor,
    int? firstMonthCashBelowZero,
    required List<String> baselineNotes,
  }) : super._(
         months: months,
         surplusNowMinor: surplusNowMinor,
         surplusAfterMinor: surplusAfterMinor,
         shortfallMinor: shortfallMinor,
         cuts: cuts,
         cutsCoverShortfall: cutsCoverShortfall,
         incomeNeededMinor: incomeNeededMinor,
         firstMonthCashBelowZero: firstMonthCashBelowZero,
         baselineNotes: baselineNotes,
       );

  /// Returns a shallow copy of this [PurchaseWhatIfView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  PurchaseWhatIfView copyWith({
    List<_iv4p9huu.PlanMonthView>? months,
    int? surplusNowMinor,
    int? surplusAfterMinor,
    int? shortfallMinor,
    List<_i3ugwz9b.PlanCutView>? cuts,
    bool? cutsCoverShortfall,
    int? incomeNeededMinor,
    Object? firstMonthCashBelowZero = _Undefined,
    List<String>? baselineNotes,
  }) {
    return PurchaseWhatIfView(
      months: months ?? this.months.map((e0) => e0.copyWith()).toList(),
      surplusNowMinor: surplusNowMinor ?? this.surplusNowMinor,
      surplusAfterMinor: surplusAfterMinor ?? this.surplusAfterMinor,
      shortfallMinor: shortfallMinor ?? this.shortfallMinor,
      cuts: cuts ?? this.cuts.map((e0) => e0.copyWith()).toList(),
      cutsCoverShortfall: cutsCoverShortfall ?? this.cutsCoverShortfall,
      incomeNeededMinor: incomeNeededMinor ?? this.incomeNeededMinor,
      firstMonthCashBelowZero: firstMonthCashBelowZero is int?
          ? firstMonthCashBelowZero
          : this.firstMonthCashBelowZero,
      baselineNotes:
          baselineNotes ?? this.baselineNotes.map((e0) => e0).toList(),
    );
  }
}
