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
import 'package:openbudget_core/openbudget_core.dart' as _ifz8weqz;
import 'package:serverpod_client/serverpod_client.dart' as _isc;

/// What the app sends to track a notice: the facts read from the letter
/// (or typed), before the server fills in default deadlines.
abstract class NoticeDraft
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  NoticeDraft._({
    required this.kind,
    required this.issuer,
    this.reference,
    required this.currencyCode,
    required this.fullAmountMinor,
    this.reducedAmountMinor,
    required this.issuedOn,
    this.offenceOn,
    bool? byPost,
    required this.stages,
    required this.deadlines,
    this.appealTo,
    this.steps,
    bool? remindByEmail,
    this.note,
  }) : byPost = byPost ?? false,
       remindByEmail = remindByEmail ?? true;

  factory NoticeDraft({
    required _ifz8weqz.NoticeKind kind,
    required String issuer,
    String? reference,
    required String currencyCode,
    required int fullAmountMinor,
    int? reducedAmountMinor,
    required DateTime issuedOn,
    DateTime? offenceOn,
    bool? byPost,
    required List<_ifz8weqz.NoticeStage> stages,
    required List<_ifz8weqz.NoticeDeadline> deadlines,
    String? appealTo,
    List<String>? steps,
    bool? remindByEmail,
    String? note,
  }) = _NoticeDraftImpl;

  factory NoticeDraft.fromJson(Map<String, dynamic> jsonSerialization) {
    return NoticeDraft(
      kind: _ifz8weqz.NoticeKind.fromJson(
        (jsonSerialization['kind'] as String),
      ),
      issuer: jsonSerialization['issuer'] as String,
      reference: jsonSerialization['reference'] as String?,
      currencyCode: jsonSerialization['currencyCode'] as String,
      fullAmountMinor: jsonSerialization['fullAmountMinor'] as int,
      reducedAmountMinor: jsonSerialization['reducedAmountMinor'] as int?,
      issuedOn: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['issuedOn'],
      ),
      offenceOn: jsonSerialization['offenceOn'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['offenceOn']),
      byPost: jsonSerialization['byPost'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['byPost']),
      stages: _irkl4crj.Protocol().deserialize<List<_ifz8weqz.NoticeStage>>(
        jsonSerialization['stages'],
      ),
      deadlines: _irkl4crj.Protocol()
          .deserialize<List<_ifz8weqz.NoticeDeadline>>(
            jsonSerialization['deadlines'],
          ),
      appealTo: jsonSerialization['appealTo'] as String?,
      steps: jsonSerialization['steps'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<List<String>>(
              jsonSerialization['steps'],
            ),
      remindByEmail: jsonSerialization['remindByEmail'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['remindByEmail']),
      note: jsonSerialization['note'] as String?,
    );
  }

  _ifz8weqz.NoticeKind kind;

  String issuer;

  String? reference;

  String currencyCode;

  int fullAmountMinor;

  /// The reduced amount printed on the letter, when it offers one.
  int? reducedAmountMinor;

  DateTime issuedOn;

  DateTime? offenceOn;

  /// Whether the notice came by post rather than on the vehicle.
  bool byPost;

  /// Stages printed on the letter; empty to use the default rules.
  List<_ifz8weqz.NoticeStage> stages;

  /// Deadlines printed on the letter; the default rules add any missing.
  List<_ifz8weqz.NoticeDeadline> deadlines;

  String? appealTo;

  /// Short steps read from the letter, at most eight.
  List<String>? steps;

  bool remindByEmail;

  String? note;

  /// Returns a shallow copy of this [NoticeDraft]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  NoticeDraft copyWith({
    _ifz8weqz.NoticeKind? kind,
    String? issuer,
    String? reference,
    String? currencyCode,
    int? fullAmountMinor,
    int? reducedAmountMinor,
    DateTime? issuedOn,
    DateTime? offenceOn = const _isc.$UndefinedDateTime(),
    bool? byPost,
    List<_ifz8weqz.NoticeStage>? stages,
    List<_ifz8weqz.NoticeDeadline>? deadlines,
    String? appealTo,
    List<String>? steps = const _isc.$UndefinedList<String>(),
    bool? remindByEmail,
    String? note,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'NoticeDraft',
      'kind': kind.toJson(),
      'issuer': issuer,
      if (reference != null) 'reference': reference,
      'currencyCode': currencyCode,
      'fullAmountMinor': fullAmountMinor,
      if (reducedAmountMinor != null) 'reducedAmountMinor': reducedAmountMinor,
      'issuedOn': issuedOn.toJson(),
      if (offenceOn != null) 'offenceOn': offenceOn?.toJson(),
      'byPost': byPost,
      'stages': stages.toJson(valueToJson: (v) => v.toJson()),
      'deadlines': deadlines.toJson(valueToJson: (v) => v.toJson()),
      if (appealTo != null) 'appealTo': appealTo,
      if (steps != null) 'steps': steps?.toJson(),
      'remindByEmail': remindByEmail,
      if (note != null) 'note': note,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'NoticeDraft',
      'kind': kind.toJson(),
      'issuer': issuer,
      if (reference != null) 'reference': reference,
      'currencyCode': currencyCode,
      'fullAmountMinor': fullAmountMinor,
      if (reducedAmountMinor != null) 'reducedAmountMinor': reducedAmountMinor,
      'issuedOn': issuedOn.toJson(),
      if (offenceOn != null) 'offenceOn': offenceOn?.toJson(),
      'byPost': byPost,
      'stages': stages.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'deadlines': deadlines.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      if (appealTo != null) 'appealTo': appealTo,
      if (steps != null) 'steps': steps?.toJson(),
      'remindByEmail': remindByEmail,
      if (note != null) 'note': note,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _NoticeDraftImpl extends NoticeDraft {
  _NoticeDraftImpl({
    required _ifz8weqz.NoticeKind kind,
    required String issuer,
    String? reference,
    required String currencyCode,
    required int fullAmountMinor,
    int? reducedAmountMinor,
    required DateTime issuedOn,
    DateTime? offenceOn,
    bool? byPost,
    required List<_ifz8weqz.NoticeStage> stages,
    required List<_ifz8weqz.NoticeDeadline> deadlines,
    String? appealTo,
    List<String>? steps,
    bool? remindByEmail,
    String? note,
  }) : super._(
         kind: kind,
         issuer: issuer,
         reference: reference,
         currencyCode: currencyCode,
         fullAmountMinor: fullAmountMinor,
         reducedAmountMinor: reducedAmountMinor,
         issuedOn: issuedOn,
         offenceOn: offenceOn,
         byPost: byPost,
         stages: stages,
         deadlines: deadlines,
         appealTo: appealTo,
         steps: steps,
         remindByEmail: remindByEmail,
         note: note,
       );

  /// Returns a shallow copy of this [NoticeDraft]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  NoticeDraft copyWith({
    _ifz8weqz.NoticeKind? kind,
    String? issuer,
    Object? reference = _Undefined,
    String? currencyCode,
    int? fullAmountMinor,
    Object? reducedAmountMinor = _Undefined,
    DateTime? issuedOn,
    DateTime? offenceOn = const _isc.$UndefinedDateTime(),
    bool? byPost,
    List<_ifz8weqz.NoticeStage>? stages,
    List<_ifz8weqz.NoticeDeadline>? deadlines,
    Object? appealTo = _Undefined,
    List<String>? steps = const _isc.$UndefinedList<String>(),
    bool? remindByEmail,
    Object? note = _Undefined,
  }) {
    return NoticeDraft(
      kind: kind ?? this.kind,
      issuer: issuer ?? this.issuer,
      reference: reference is String? ? reference : this.reference,
      currencyCode: currencyCode ?? this.currencyCode,
      fullAmountMinor: fullAmountMinor ?? this.fullAmountMinor,
      reducedAmountMinor: reducedAmountMinor is int?
          ? reducedAmountMinor
          : this.reducedAmountMinor,
      issuedOn: issuedOn ?? this.issuedOn,
      offenceOn: offenceOn is _isc.UndefinedSentinel
          ? this.offenceOn
          : offenceOn,
      byPost: byPost ?? this.byPost,
      stages: stages ?? this.stages.map((e0) => e0.copyWith()).toList(),
      deadlines:
          deadlines ?? this.deadlines.map((e0) => e0.copyWith()).toList(),
      appealTo: appealTo is String? ? appealTo : this.appealTo,
      steps: steps is _isc.UndefinedSentinel
          ? this.steps?.map((e0) => e0).toList()
          : steps,
      remindByEmail: remindByEmail ?? this.remindByEmail,
      note: note is String? ? note : this.note,
    );
  }
}
