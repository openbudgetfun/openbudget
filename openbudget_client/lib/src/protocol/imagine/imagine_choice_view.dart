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

/// One choice of an idea's input and the figure it stands for.
abstract class ImagineChoiceView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ImagineChoiceView._({
    required this.id,
    required this.label,
    this.amountMinor,
    this.referenceMinor,
    this.referenceCurrencyCode,
    this.sourceId,
  });

  factory ImagineChoiceView({
    required String id,
    required String label,
    int? amountMinor,
    int? referenceMinor,
    String? referenceCurrencyCode,
    String? sourceId,
  }) = _ImagineChoiceViewImpl;

  factory ImagineChoiceView.fromJson(Map<String, dynamic> jsonSerialization) {
    return ImagineChoiceView(
      id: jsonSerialization['id'] as String,
      label: jsonSerialization['label'] as String,
      amountMinor: jsonSerialization['amountMinor'] as int?,
      referenceMinor: jsonSerialization['referenceMinor'] as int?,
      referenceCurrencyCode:
          jsonSerialization['referenceCurrencyCode'] as String?,
      sourceId: jsonSerialization['sourceId'] as String?,
    );
  }

  String id;

  String label;

  /// The figure in the budget's currency, or null when it carries no money
  /// or no exchange rate is known.
  int? amountMinor;

  /// The figure as the source gives it.
  int? referenceMinor;

  String? referenceCurrencyCode;

  String? sourceId;

  /// Returns a shallow copy of this [ImagineChoiceView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ImagineChoiceView copyWith({
    String? id,
    String? label,
    int? amountMinor,
    int? referenceMinor,
    String? referenceCurrencyCode,
    String? sourceId,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImagineChoiceView',
      'id': id,
      'label': label,
      if (amountMinor != null) 'amountMinor': amountMinor,
      if (referenceMinor != null) 'referenceMinor': referenceMinor,
      if (referenceCurrencyCode != null)
        'referenceCurrencyCode': referenceCurrencyCode,
      if (sourceId != null) 'sourceId': sourceId,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImagineChoiceView',
      'id': id,
      'label': label,
      if (amountMinor != null) 'amountMinor': amountMinor,
      if (referenceMinor != null) 'referenceMinor': referenceMinor,
      if (referenceCurrencyCode != null)
        'referenceCurrencyCode': referenceCurrencyCode,
      if (sourceId != null) 'sourceId': sourceId,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ImagineChoiceViewImpl extends ImagineChoiceView {
  _ImagineChoiceViewImpl({
    required String id,
    required String label,
    int? amountMinor,
    int? referenceMinor,
    String? referenceCurrencyCode,
    String? sourceId,
  }) : super._(
         id: id,
         label: label,
         amountMinor: amountMinor,
         referenceMinor: referenceMinor,
         referenceCurrencyCode: referenceCurrencyCode,
         sourceId: sourceId,
       );

  /// Returns a shallow copy of this [ImagineChoiceView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ImagineChoiceView copyWith({
    String? id,
    String? label,
    Object? amountMinor = _Undefined,
    Object? referenceMinor = _Undefined,
    Object? referenceCurrencyCode = _Undefined,
    Object? sourceId = _Undefined,
  }) {
    return ImagineChoiceView(
      id: id ?? this.id,
      label: label ?? this.label,
      amountMinor: amountMinor is int? ? amountMinor : this.amountMinor,
      referenceMinor: referenceMinor is int?
          ? referenceMinor
          : this.referenceMinor,
      referenceCurrencyCode: referenceCurrencyCode is String?
          ? referenceCurrencyCode
          : this.referenceCurrencyCode,
      sourceId: sourceId is String? ? sourceId : this.sourceId,
    );
  }
}
