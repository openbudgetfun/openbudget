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

import '../receipts/receipt_review.dart' as _i0jtpr6i;

/// Best-effort suggestions for the user to review.
abstract class ReceiptSuggestions
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ReceiptSuggestions._({
    required this.details,
    this.date,
    this.rawText,
    this.message,
  });

  factory ReceiptSuggestions({
    required _i0jtpr6i.ReceiptReview details,
    String? date,
    String? rawText,
    String? message,
  }) = _ReceiptSuggestionsImpl;

  factory ReceiptSuggestions.fromJson(Map<String, dynamic> jsonSerialization) {
    return ReceiptSuggestions(
      details: _irkl4crj.Protocol().deserialize<_i0jtpr6i.ReceiptReview>(
        jsonSerialization['details'],
      ),
      date: jsonSerialization['date'] as String?,
      rawText: jsonSerialization['rawText'] as String?,
      message: jsonSerialization['message'] as String?,
    );
  }

  _i0jtpr6i.ReceiptReview details;

  String? date;

  String? rawText;

  String? message;

  /// Returns a shallow copy of this [ReceiptSuggestions]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ReceiptSuggestions copyWith({
    _i0jtpr6i.ReceiptReview? details,
    String? date,
    String? rawText,
    String? message,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ReceiptSuggestions',
      'details': details.toJson(),
      if (date != null) 'date': date,
      if (rawText != null) 'rawText': rawText,
      if (message != null) 'message': message,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ReceiptSuggestions',
      'details': details.toJsonForProtocol(),
      if (date != null) 'date': date,
      if (rawText != null) 'rawText': rawText,
      if (message != null) 'message': message,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ReceiptSuggestionsImpl extends ReceiptSuggestions {
  _ReceiptSuggestionsImpl({
    required _i0jtpr6i.ReceiptReview details,
    String? date,
    String? rawText,
    String? message,
  }) : super._(
         details: details,
         date: date,
         rawText: rawText,
         message: message,
       );

  /// Returns a shallow copy of this [ReceiptSuggestions]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ReceiptSuggestions copyWith({
    _i0jtpr6i.ReceiptReview? details,
    Object? date = _Undefined,
    Object? rawText = _Undefined,
    Object? message = _Undefined,
  }) {
    return ReceiptSuggestions(
      details: details ?? this.details.copyWith(),
      date: date is String? ? date : this.date,
      rawText: rawText is String? ? rawText : this.rawText,
      message: message is String? ? message : this.message,
    );
  }
}
