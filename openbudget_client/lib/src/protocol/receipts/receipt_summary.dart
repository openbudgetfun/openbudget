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

abstract class ReceiptSummary
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ReceiptSummary._({
    required this.id,
    required this.fileName,
    required this.mimeType,
    required this.sizeBytes,
    required this.optimized,
    this.originalSizeBytes,
    this.review,
  });

  factory ReceiptSummary({
    required _isc.UuidValue id,
    required String fileName,
    required String mimeType,
    required int sizeBytes,
    required bool optimized,
    int? originalSizeBytes,
    _i0jtpr6i.ReceiptReview? review,
  }) = _ReceiptSummaryImpl;

  factory ReceiptSummary.fromJson(Map<String, dynamic> jsonSerialization) {
    return ReceiptSummary(
      id: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      fileName: jsonSerialization['fileName'] as String,
      mimeType: jsonSerialization['mimeType'] as String,
      sizeBytes: jsonSerialization['sizeBytes'] as int,
      optimized: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['optimized'],
      ),
      originalSizeBytes: jsonSerialization['originalSizeBytes'] as int?,
      review: jsonSerialization['review'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<_i0jtpr6i.ReceiptReview>(
              jsonSerialization['review'],
            ),
    );
  }

  _isc.UuidValue id;

  String fileName;

  String mimeType;

  int sizeBytes;

  /// True when a new photo was normalised to a compact image. Prior
  /// originals are false and download byte for byte.
  bool optimized;

  /// The uploaded photo's size before normalisation, when optimized is true.
  int? originalSizeBytes;

  _i0jtpr6i.ReceiptReview? review;

  /// Returns a shallow copy of this [ReceiptSummary]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ReceiptSummary copyWith({
    _isc.UuidValue? id,
    String? fileName,
    String? mimeType,
    int? sizeBytes,
    bool? optimized,
    int? originalSizeBytes,
    _i0jtpr6i.ReceiptReview? review = const _UndefinedReceiptSummary$review(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ReceiptSummary',
      'id': id.toJson(),
      'fileName': fileName,
      'mimeType': mimeType,
      'sizeBytes': sizeBytes,
      'optimized': optimized,
      if (originalSizeBytes != null) 'originalSizeBytes': originalSizeBytes,
      if (review != null) 'review': review?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ReceiptSummary',
      'id': id.toJson(),
      'fileName': fileName,
      'mimeType': mimeType,
      'sizeBytes': sizeBytes,
      'optimized': optimized,
      if (originalSizeBytes != null) 'originalSizeBytes': originalSizeBytes,
      if (review != null) 'review': review?.toJsonForProtocol(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _UndefinedReceiptSummary$review extends _isc.UndefinedSentinel
    implements _i0jtpr6i.ReceiptReview {
  const _UndefinedReceiptSummary$review();
}

class _ReceiptSummaryImpl extends ReceiptSummary {
  _ReceiptSummaryImpl({
    required _isc.UuidValue id,
    required String fileName,
    required String mimeType,
    required int sizeBytes,
    required bool optimized,
    int? originalSizeBytes,
    _i0jtpr6i.ReceiptReview? review,
  }) : super._(
         id: id,
         fileName: fileName,
         mimeType: mimeType,
         sizeBytes: sizeBytes,
         optimized: optimized,
         originalSizeBytes: originalSizeBytes,
         review: review,
       );

  /// Returns a shallow copy of this [ReceiptSummary]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ReceiptSummary copyWith({
    _isc.UuidValue? id,
    String? fileName,
    String? mimeType,
    int? sizeBytes,
    bool? optimized,
    Object? originalSizeBytes = _Undefined,
    _i0jtpr6i.ReceiptReview? review = const _UndefinedReceiptSummary$review(),
  }) {
    return ReceiptSummary(
      id: id ?? this.id,
      fileName: fileName ?? this.fileName,
      mimeType: mimeType ?? this.mimeType,
      sizeBytes: sizeBytes ?? this.sizeBytes,
      optimized: optimized ?? this.optimized,
      originalSizeBytes: originalSizeBytes is int?
          ? originalSizeBytes
          : this.originalSizeBytes,
      review: review is _isc.UndefinedSentinel
          ? this.review?.copyWith()
          : review,
    );
  }
}
