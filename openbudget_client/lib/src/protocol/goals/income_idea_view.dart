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

/// One way to bring more money in, and what the person said about it.
abstract class IncomeIdeaView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  IncomeIdeaView._({
    required this.id,
    required this.category,
    required this.title,
    required this.question,
    required this.questionKey,
    required this.earnings,
    required this.firstSteps,
    required this.watchOut,
    this.taxNote,
    this.enjoys,
    required this.sourceIds,
  });

  factory IncomeIdeaView({
    required String id,
    required String category,
    required String title,
    required String question,
    required String questionKey,
    required String earnings,
    required List<String> firstSteps,
    required String watchOut,
    String? taxNote,
    bool? enjoys,
    required List<String> sourceIds,
  }) = _IncomeIdeaViewImpl;

  factory IncomeIdeaView.fromJson(Map<String, dynamic> jsonSerialization) {
    return IncomeIdeaView(
      id: jsonSerialization['id'] as String,
      category: jsonSerialization['category'] as String,
      title: jsonSerialization['title'] as String,
      question: jsonSerialization['question'] as String,
      questionKey: jsonSerialization['questionKey'] as String,
      earnings: jsonSerialization['earnings'] as String,
      firstSteps: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['firstSteps'],
      ),
      watchOut: jsonSerialization['watchOut'] as String,
      taxNote: jsonSerialization['taxNote'] as String?,
      enjoys: jsonSerialization['enjoys'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['enjoys']),
      sourceIds: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['sourceIds'],
      ),
    );
  }

  String id;

  /// career, extraWork, teaching, creating, selling or renting.
  String category;

  String title;

  String question;

  /// The key the answer is remembered under: income.<id>.
  String questionKey;

  String earnings;

  List<String> firstSteps;

  String watchOut;

  /// What UK tax rules ask, for budgets in the UK.
  String? taxNote;

  bool? enjoys;

  List<String> sourceIds;

  /// Returns a shallow copy of this [IncomeIdeaView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  IncomeIdeaView copyWith({
    String? id,
    String? category,
    String? title,
    String? question,
    String? questionKey,
    String? earnings,
    List<String>? firstSteps,
    String? watchOut,
    String? taxNote,
    bool? enjoys,
    List<String>? sourceIds,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'IncomeIdeaView',
      'id': id,
      'category': category,
      'title': title,
      'question': question,
      'questionKey': questionKey,
      'earnings': earnings,
      'firstSteps': firstSteps.toJson(),
      'watchOut': watchOut,
      if (taxNote != null) 'taxNote': taxNote,
      if (enjoys != null) 'enjoys': enjoys,
      'sourceIds': sourceIds.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'IncomeIdeaView',
      'id': id,
      'category': category,
      'title': title,
      'question': question,
      'questionKey': questionKey,
      'earnings': earnings,
      'firstSteps': firstSteps.toJson(),
      'watchOut': watchOut,
      if (taxNote != null) 'taxNote': taxNote,
      if (enjoys != null) 'enjoys': enjoys,
      'sourceIds': sourceIds.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _IncomeIdeaViewImpl extends IncomeIdeaView {
  _IncomeIdeaViewImpl({
    required String id,
    required String category,
    required String title,
    required String question,
    required String questionKey,
    required String earnings,
    required List<String> firstSteps,
    required String watchOut,
    String? taxNote,
    bool? enjoys,
    required List<String> sourceIds,
  }) : super._(
         id: id,
         category: category,
         title: title,
         question: question,
         questionKey: questionKey,
         earnings: earnings,
         firstSteps: firstSteps,
         watchOut: watchOut,
         taxNote: taxNote,
         enjoys: enjoys,
         sourceIds: sourceIds,
       );

  /// Returns a shallow copy of this [IncomeIdeaView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  IncomeIdeaView copyWith({
    String? id,
    String? category,
    String? title,
    String? question,
    String? questionKey,
    String? earnings,
    List<String>? firstSteps,
    String? watchOut,
    Object? taxNote = _Undefined,
    Object? enjoys = _Undefined,
    List<String>? sourceIds,
  }) {
    return IncomeIdeaView(
      id: id ?? this.id,
      category: category ?? this.category,
      title: title ?? this.title,
      question: question ?? this.question,
      questionKey: questionKey ?? this.questionKey,
      earnings: earnings ?? this.earnings,
      firstSteps: firstSteps ?? this.firstSteps.map((e0) => e0).toList(),
      watchOut: watchOut ?? this.watchOut,
      taxNote: taxNote is String? ? taxNote : this.taxNote,
      enjoys: enjoys is bool? ? enjoys : this.enjoys,
      sourceIds: sourceIds ?? this.sourceIds.map((e0) => e0).toList(),
    );
  }
}
