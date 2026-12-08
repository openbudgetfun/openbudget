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
import 'package:serverpod_serialization/serverpod_serialization.dart' as _iss;

/// One price step of a notice: the amount owed up to and including a
/// civil date. The last stage of a schedule has no end date.
abstract class NoticeStage
    implements _iss.SerializableModel, _iss.ProtocolSerialization {
  NoticeStage._({
    required this.amountMinor,
    this.until,
    bool? upTo,
  }) : upTo = upTo ?? false;

  factory NoticeStage({
    required int amountMinor,
    DateTime? until,
    bool? upTo,
  }) = _NoticeStageImpl;

  factory NoticeStage.fromJson(Map<String, dynamic> jsonSerialization) {
    return NoticeStage(
      amountMinor: jsonSerialization['amountMinor'] as int,
      until: jsonSerialization['until'] == null
          ? null
          : _iss.DateTimeJsonExtension.fromJson(jsonSerialization['until']),
      upTo: jsonSerialization['upTo'] == null
          ? null
          : _iss.BoolJsonExtension.fromJson(jsonSerialization['upTo']),
    );
  }

  /// Minor units in the notice's currency.
  int amountMinor;

  /// Last civil date (UTC midnight) this amount applies; null for the last
  /// stage.
  DateTime? until;

  /// Whether the amount is a ceiling rather than a known figure, such as
  /// a debt recovery fee "up to £70".
  bool upTo;

  /// Returns a shallow copy of this [NoticeStage]
  /// with some or all fields replaced by the given arguments.
  @_iss.useResult
  NoticeStage copyWith({
    int? amountMinor,
    DateTime? until = const _iss.$UndefinedDateTime(),
    bool? upTo,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'NoticeStage',
      'amountMinor': amountMinor,
      if (until != null) 'until': until?.toJson(),
      'upTo': upTo,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'NoticeStage',
      'amountMinor': amountMinor,
      if (until != null) 'until': until?.toJson(),
      'upTo': upTo,
    };
  }

  @override
  String toString() {
    return _iss.SerializationManager.encode(this);
  }
}

class _NoticeStageImpl extends NoticeStage {
  _NoticeStageImpl({
    required int amountMinor,
    DateTime? until,
    bool? upTo,
  }) : super._(
         amountMinor: amountMinor,
         until: until,
         upTo: upTo,
       );

  /// Returns a shallow copy of this [NoticeStage]
  /// with some or all fields replaced by the given arguments.
  @_iss.useResult
  @override
  NoticeStage copyWith({
    int? amountMinor,
    DateTime? until = const _iss.$UndefinedDateTime(),
    bool? upTo,
  }) {
    return NoticeStage(
      amountMinor: amountMinor ?? this.amountMinor,
      until: until is _iss.UndefinedSentinel ? this.until : until,
      upTo: upTo ?? this.upTo,
    );
  }
}
