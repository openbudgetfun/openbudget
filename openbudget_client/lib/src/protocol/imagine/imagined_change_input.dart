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

import '../imagine/imagine_change_kind.dart' as _i5t3fq0f;
import '../imagine/imagine_work_kind.dart' as _ixxnzkit;

/// One thing that is different in an imagined future.
abstract class ImaginedChangeInput
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ImaginedChangeInput._({
    required this.kind,
    required this.label,
    required this.amountMinor,
    required this.bps,
    required this.startMonth,
    this.months,
    required this.work,
    required this.essential,
    required this.keepsValue,
  });

  factory ImaginedChangeInput({
    required _i5t3fq0f.ImagineChangeKind kind,
    required String label,
    required int amountMinor,
    required int bps,
    required int startMonth,
    int? months,
    required _ixxnzkit.ImagineWorkKind work,
    required bool essential,
    required bool keepsValue,
  }) = _ImaginedChangeInputImpl;

  factory ImaginedChangeInput.fromJson(Map<String, dynamic> jsonSerialization) {
    return ImaginedChangeInput(
      kind: _i5t3fq0f.ImagineChangeKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      label: jsonSerialization['label'] as String,
      amountMinor: jsonSerialization['amountMinor'] as int,
      bps: jsonSerialization['bps'] as int,
      startMonth: jsonSerialization['startMonth'] as int,
      months: jsonSerialization['months'] as int?,
      work: _ixxnzkit.ImagineWorkKind.fromJson(
        (jsonSerialization['work'] as String),
      ),
      essential: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['essential'],
      ),
      keepsValue: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['keepsValue'],
      ),
    );
  }

  _i5t3fq0f.ImagineChangeKind kind;

  /// Short words for it, at most 80 characters.
  String label;

  /// Base-currency minor units: pay a year for salary, a month for
  /// extraIncome and newCost, once for bigCost.
  int amountMinor;

  /// Basis points for raise and lifestyle; negative for less.
  int bps;

  /// Months from now before it starts.
  int startMonth;

  /// How long it lasts; null for good. For bigCost, the months within
  /// which it is wanted.
  int? months;

  /// How a new salary is earned.
  _ixxnzkit.ImagineWorkKind work;

  /// A new cost that is a need rather than a want.
  bool essential;

  /// A big cost that leaves something worth what it cost, such as a home.
  bool keepsValue;

  /// Returns a shallow copy of this [ImaginedChangeInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ImaginedChangeInput copyWith({
    _i5t3fq0f.ImagineChangeKind? kind,
    String? label,
    int? amountMinor,
    int? bps,
    int? startMonth,
    int? months,
    _ixxnzkit.ImagineWorkKind? work,
    bool? essential,
    bool? keepsValue,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImaginedChangeInput',
      'kind': kind.toJson(),
      'label': label,
      'amountMinor': amountMinor,
      'bps': bps,
      'startMonth': startMonth,
      if (months != null) 'months': months,
      'work': work.toJson(),
      'essential': essential,
      'keepsValue': keepsValue,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImaginedChangeInput',
      'kind': kind.toJson(),
      'label': label,
      'amountMinor': amountMinor,
      'bps': bps,
      'startMonth': startMonth,
      if (months != null) 'months': months,
      'work': work.toJson(),
      'essential': essential,
      'keepsValue': keepsValue,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ImaginedChangeInputImpl extends ImaginedChangeInput {
  _ImaginedChangeInputImpl({
    required _i5t3fq0f.ImagineChangeKind kind,
    required String label,
    required int amountMinor,
    required int bps,
    required int startMonth,
    int? months,
    required _ixxnzkit.ImagineWorkKind work,
    required bool essential,
    required bool keepsValue,
  }) : super._(
         kind: kind,
         label: label,
         amountMinor: amountMinor,
         bps: bps,
         startMonth: startMonth,
         months: months,
         work: work,
         essential: essential,
         keepsValue: keepsValue,
       );

  /// Returns a shallow copy of this [ImaginedChangeInput]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ImaginedChangeInput copyWith({
    _i5t3fq0f.ImagineChangeKind? kind,
    String? label,
    int? amountMinor,
    int? bps,
    int? startMonth,
    Object? months = _Undefined,
    _ixxnzkit.ImagineWorkKind? work,
    bool? essential,
    bool? keepsValue,
  }) {
    return ImaginedChangeInput(
      kind: kind ?? this.kind,
      label: label ?? this.label,
      amountMinor: amountMinor ?? this.amountMinor,
      bps: bps ?? this.bps,
      startMonth: startMonth ?? this.startMonth,
      months: months is int? ? months : this.months,
      work: work ?? this.work,
      essential: essential ?? this.essential,
      keepsValue: keepsValue ?? this.keepsValue,
    );
  }
}
