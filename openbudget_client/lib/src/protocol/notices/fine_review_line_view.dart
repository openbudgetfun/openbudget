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
import 'package:openbudget_core/openbudget_core.dart' as _ifz8weqz;
import 'package:serverpod_client/serverpod_client.dart' as _isc;

/// One kind of fine or fee in a review.
abstract class FineReviewLineView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  FineReviewLineView._({
    required this.kind,
    required this.count,
    required this.spentMinor,
    this.savingUpToMinor,
    required this.assumption,
  });

  factory FineReviewLineView({
    required _ifz8weqz.NoticeKind kind,
    required int count,
    required int spentMinor,
    int? savingUpToMinor,
    required String assumption,
  }) = _FineReviewLineViewImpl;

  factory FineReviewLineView.fromJson(Map<String, dynamic> jsonSerialization) {
    return FineReviewLineView(
      kind: _ifz8weqz.NoticeKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      count: jsonSerialization['count'] as int,
      spentMinor: jsonSerialization['spentMinor'] as int,
      savingUpToMinor: jsonSerialization['savingUpToMinor'] as int?,
      assumption: jsonSerialization['assumption'] as String,
    );
  }

  _ifz8weqz.NoticeKind kind;

  int count;

  int spentMinor;

  /// Null when no saving can be worked out from the payments alone.
  int? savingUpToMinor;

  /// What savingUpToMinor assumes, in plain words.
  String assumption;

  /// Returns a shallow copy of this [FineReviewLineView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  FineReviewLineView copyWith({
    _ifz8weqz.NoticeKind? kind,
    int? count,
    int? spentMinor,
    int? savingUpToMinor,
    String? assumption,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'FineReviewLineView',
      'kind': kind.toJson(),
      'count': count,
      'spentMinor': spentMinor,
      if (savingUpToMinor != null) 'savingUpToMinor': savingUpToMinor,
      'assumption': assumption,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'FineReviewLineView',
      'kind': kind.toJson(),
      'count': count,
      'spentMinor': spentMinor,
      if (savingUpToMinor != null) 'savingUpToMinor': savingUpToMinor,
      'assumption': assumption,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _FineReviewLineViewImpl extends FineReviewLineView {
  _FineReviewLineViewImpl({
    required _ifz8weqz.NoticeKind kind,
    required int count,
    required int spentMinor,
    int? savingUpToMinor,
    required String assumption,
  }) : super._(
         kind: kind,
         count: count,
         spentMinor: spentMinor,
         savingUpToMinor: savingUpToMinor,
         assumption: assumption,
       );

  /// Returns a shallow copy of this [FineReviewLineView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  FineReviewLineView copyWith({
    _ifz8weqz.NoticeKind? kind,
    int? count,
    int? spentMinor,
    Object? savingUpToMinor = _Undefined,
    String? assumption,
  }) {
    return FineReviewLineView(
      kind: kind ?? this.kind,
      count: count ?? this.count,
      spentMinor: spentMinor ?? this.spentMinor,
      savingUpToMinor: savingUpToMinor is int?
          ? savingUpToMinor
          : this.savingUpToMinor,
      assumption: assumption ?? this.assumption,
    );
  }
}
