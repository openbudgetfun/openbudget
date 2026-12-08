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

/// One deduction from pay, for a whole year.
abstract class TakeHomeLineView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  TakeHomeLineView._({
    required this.label,
    required this.kind,
    required this.annualMinor,
  });

  factory TakeHomeLineView({
    required String label,
    required String kind,
    required int annualMinor,
  }) = _TakeHomeLineViewImpl;

  factory TakeHomeLineView.fromJson(Map<String, dynamic> jsonSerialization) {
    return TakeHomeLineView(
      label: jsonSerialization['label'] as String,
      kind: jsonSerialization['kind'] as String,
      annualMinor: jsonSerialization['annualMinor'] as int,
    );
  }

  String label;

  /// tax or contribution.
  String kind;

  int annualMinor;

  /// Returns a shallow copy of this [TakeHomeLineView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  TakeHomeLineView copyWith({
    String? label,
    String? kind,
    int? annualMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'TakeHomeLineView',
      'label': label,
      'kind': kind,
      'annualMinor': annualMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'TakeHomeLineView',
      'label': label,
      'kind': kind,
      'annualMinor': annualMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _TakeHomeLineViewImpl extends TakeHomeLineView {
  _TakeHomeLineViewImpl({
    required String label,
    required String kind,
    required int annualMinor,
  }) : super._(
         label: label,
         kind: kind,
         annualMinor: annualMinor,
       );

  /// Returns a shallow copy of this [TakeHomeLineView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  TakeHomeLineView copyWith({
    String? label,
    String? kind,
    int? annualMinor,
  }) {
    return TakeHomeLineView(
      label: label ?? this.label,
      kind: kind ?? this.kind,
      annualMinor: annualMinor ?? this.annualMinor,
    );
  }
}
