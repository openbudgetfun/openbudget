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
import 'package:serverpod_client/serverpod_client.dart' as _isc;

/// When a big cost could be met, and the pay it would take in time.
abstract class BigCostOutcomeView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  BigCostOutcomeView._({
    required this.label,
    required this.amountMinor,
    required this.targetMonths,
    this.monthOnTodaysPath,
    this.monthOnImaginedPath,
    required this.monthlySavingNeededMinor,
    required this.grossAnnualNeededMinor,
  });

  factory BigCostOutcomeView({
    required String label,
    required int amountMinor,
    required int targetMonths,
    int? monthOnTodaysPath,
    int? monthOnImaginedPath,
    required int monthlySavingNeededMinor,
    required int grossAnnualNeededMinor,
  }) = _BigCostOutcomeViewImpl;

  factory BigCostOutcomeView.fromJson(Map<String, dynamic> jsonSerialization) {
    return BigCostOutcomeView(
      label: jsonSerialization['label'] as String,
      amountMinor: jsonSerialization['amountMinor'] as int,
      targetMonths: jsonSerialization['targetMonths'] as int,
      monthOnTodaysPath: jsonSerialization['monthOnTodaysPath'] as int?,
      monthOnImaginedPath: jsonSerialization['monthOnImaginedPath'] as int?,
      monthlySavingNeededMinor:
          jsonSerialization['monthlySavingNeededMinor'] as int,
      grossAnnualNeededMinor:
          jsonSerialization['grossAnnualNeededMinor'] as int,
    );
  }

  String label;

  int amountMinor;

  int targetMonths;

  /// Month today's money would meet it, or null within 100 years.
  int? monthOnTodaysPath;

  int? monthOnImaginedPath;

  int monthlySavingNeededMinor;

  int grossAnnualNeededMinor;

  /// Returns a shallow copy of this [BigCostOutcomeView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  BigCostOutcomeView copyWith({
    String? label,
    int? amountMinor,
    int? targetMonths,
    int? monthOnTodaysPath,
    int? monthOnImaginedPath,
    int? monthlySavingNeededMinor,
    int? grossAnnualNeededMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'BigCostOutcomeView',
      'label': label,
      'amountMinor': amountMinor,
      'targetMonths': targetMonths,
      if (monthOnTodaysPath != null) 'monthOnTodaysPath': monthOnTodaysPath,
      if (monthOnImaginedPath != null)
        'monthOnImaginedPath': monthOnImaginedPath,
      'monthlySavingNeededMinor': monthlySavingNeededMinor,
      'grossAnnualNeededMinor': grossAnnualNeededMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'BigCostOutcomeView',
      'label': label,
      'amountMinor': amountMinor,
      'targetMonths': targetMonths,
      if (monthOnTodaysPath != null) 'monthOnTodaysPath': monthOnTodaysPath,
      if (monthOnImaginedPath != null)
        'monthOnImaginedPath': monthOnImaginedPath,
      'monthlySavingNeededMinor': monthlySavingNeededMinor,
      'grossAnnualNeededMinor': grossAnnualNeededMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _BigCostOutcomeViewImpl extends BigCostOutcomeView {
  _BigCostOutcomeViewImpl({
    required String label,
    required int amountMinor,
    required int targetMonths,
    int? monthOnTodaysPath,
    int? monthOnImaginedPath,
    required int monthlySavingNeededMinor,
    required int grossAnnualNeededMinor,
  }) : super._(
         label: label,
         amountMinor: amountMinor,
         targetMonths: targetMonths,
         monthOnTodaysPath: monthOnTodaysPath,
         monthOnImaginedPath: monthOnImaginedPath,
         monthlySavingNeededMinor: monthlySavingNeededMinor,
         grossAnnualNeededMinor: grossAnnualNeededMinor,
       );

  /// Returns a shallow copy of this [BigCostOutcomeView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  BigCostOutcomeView copyWith({
    String? label,
    int? amountMinor,
    int? targetMonths,
    Object? monthOnTodaysPath = _Undefined,
    Object? monthOnImaginedPath = _Undefined,
    int? monthlySavingNeededMinor,
    int? grossAnnualNeededMinor,
  }) {
    return BigCostOutcomeView(
      label: label ?? this.label,
      amountMinor: amountMinor ?? this.amountMinor,
      targetMonths: targetMonths ?? this.targetMonths,
      monthOnTodaysPath: monthOnTodaysPath is int?
          ? monthOnTodaysPath
          : this.monthOnTodaysPath,
      monthOnImaginedPath: monthOnImaginedPath is int?
          ? monthOnImaginedPath
          : this.monthOnImaginedPath,
      monthlySavingNeededMinor:
          monthlySavingNeededMinor ?? this.monthlySavingNeededMinor,
      grossAnnualNeededMinor:
          grossAnnualNeededMinor ?? this.grossAnnualNeededMinor,
    );
  }
}
