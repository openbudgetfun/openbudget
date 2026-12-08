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

/// "Do you enjoy this?" about one flexible spending line.
abstract class SpendingQuestionView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  SpendingQuestionView._({
    required this.questionKey,
    this.envelopeId,
    required this.name,
    required this.monthlyMinor,
    required this.question,
    this.enjoys,
  });

  factory SpendingQuestionView({
    required String questionKey,
    _isc.UuidValue? envelopeId,
    required String name,
    required int monthlyMinor,
    required String question,
    bool? enjoys,
  }) = _SpendingQuestionViewImpl;

  factory SpendingQuestionView.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return SpendingQuestionView(
      questionKey: jsonSerialization['questionKey'] as String,
      envelopeId: jsonSerialization['envelopeId'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(
              jsonSerialization['envelopeId'],
            ),
      name: jsonSerialization['name'] as String,
      monthlyMinor: jsonSerialization['monthlyMinor'] as int,
      question: jsonSerialization['question'] as String,
      enjoys: jsonSerialization['enjoys'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['enjoys']),
    );
  }

  /// The key the answer is remembered under: spending.<envelope id>.
  String questionKey;

  _isc.UuidValue? envelopeId;

  String name;

  int monthlyMinor;

  String question;

  /// The person's answer, or null when not asked yet.
  bool? enjoys;

  /// Returns a shallow copy of this [SpendingQuestionView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  SpendingQuestionView copyWith({
    String? questionKey,
    _isc.UuidValue? envelopeId = const _isc.$UndefinedUuidValue(),
    String? name,
    int? monthlyMinor,
    String? question,
    bool? enjoys,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'SpendingQuestionView',
      'questionKey': questionKey,
      if (envelopeId != null) 'envelopeId': envelopeId?.toJson(),
      'name': name,
      'monthlyMinor': monthlyMinor,
      'question': question,
      if (enjoys != null) 'enjoys': enjoys,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'SpendingQuestionView',
      'questionKey': questionKey,
      if (envelopeId != null) 'envelopeId': envelopeId?.toJson(),
      'name': name,
      'monthlyMinor': monthlyMinor,
      'question': question,
      if (enjoys != null) 'enjoys': enjoys,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _SpendingQuestionViewImpl extends SpendingQuestionView {
  _SpendingQuestionViewImpl({
    required String questionKey,
    _isc.UuidValue? envelopeId,
    required String name,
    required int monthlyMinor,
    required String question,
    bool? enjoys,
  }) : super._(
         questionKey: questionKey,
         envelopeId: envelopeId,
         name: name,
         monthlyMinor: monthlyMinor,
         question: question,
         enjoys: enjoys,
       );

  /// Returns a shallow copy of this [SpendingQuestionView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  SpendingQuestionView copyWith({
    String? questionKey,
    _isc.UuidValue? envelopeId = const _isc.$UndefinedUuidValue(),
    String? name,
    int? monthlyMinor,
    String? question,
    Object? enjoys = _Undefined,
  }) {
    return SpendingQuestionView(
      questionKey: questionKey ?? this.questionKey,
      envelopeId: envelopeId is _isc.UndefinedSentinel
          ? this.envelopeId
          : envelopeId,
      name: name ?? this.name,
      monthlyMinor: monthlyMinor ?? this.monthlyMinor,
      question: question ?? this.question,
      enjoys: enjoys is bool? ? enjoys : this.enjoys,
    );
  }
}
