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

/// A home's value against what is owed, at the end of one year.
abstract class EquityPointView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  EquityPointView._({
    required this.year,
    required this.valueMinor,
    required this.balanceMinor,
    required this.equityMinor,
  });

  factory EquityPointView({
    required int year,
    required int valueMinor,
    required int balanceMinor,
    required int equityMinor,
  }) = _EquityPointViewImpl;

  factory EquityPointView.fromJson(Map<String, dynamic> jsonSerialization) {
    return EquityPointView(
      year: jsonSerialization['year'] as int,
      valueMinor: jsonSerialization['valueMinor'] as int,
      balanceMinor: jsonSerialization['balanceMinor'] as int,
      equityMinor: jsonSerialization['equityMinor'] as int,
    );
  }

  int year;

  int valueMinor;

  int balanceMinor;

  int equityMinor;

  /// Returns a shallow copy of this [EquityPointView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  EquityPointView copyWith({
    int? year,
    int? valueMinor,
    int? balanceMinor,
    int? equityMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'EquityPointView',
      'year': year,
      'valueMinor': valueMinor,
      'balanceMinor': balanceMinor,
      'equityMinor': equityMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'EquityPointView',
      'year': year,
      'valueMinor': valueMinor,
      'balanceMinor': balanceMinor,
      'equityMinor': equityMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _EquityPointViewImpl extends EquityPointView {
  _EquityPointViewImpl({
    required int year,
    required int valueMinor,
    required int balanceMinor,
    required int equityMinor,
  }) : super._(
         year: year,
         valueMinor: valueMinor,
         balanceMinor: balanceMinor,
         equityMinor: equityMinor,
       );

  /// Returns a shallow copy of this [EquityPointView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  EquityPointView copyWith({
    int? year,
    int? valueMinor,
    int? balanceMinor,
    int? equityMinor,
  }) {
    return EquityPointView(
      year: year ?? this.year,
      valueMinor: valueMinor ?? this.valueMinor,
      balanceMinor: balanceMinor ?? this.balanceMinor,
      equityMinor: equityMinor ?? this.equityMinor,
    );
  }
}
