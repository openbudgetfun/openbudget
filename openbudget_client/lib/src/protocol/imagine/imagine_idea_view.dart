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

import '../imagine/imagine_input_view.dart' as _ier68h3n;

/// A way to imagine a different future.
abstract class ImagineIdeaView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ImagineIdeaView._({
    required this.id,
    required this.title,
    required this.question,
    required this.inputs,
    required this.sourceIds,
    this.caution,
  });

  factory ImagineIdeaView({
    required String id,
    required String title,
    required String question,
    required List<_ier68h3n.ImagineInputView> inputs,
    required List<String> sourceIds,
    String? caution,
  }) = _ImagineIdeaViewImpl;

  factory ImagineIdeaView.fromJson(Map<String, dynamic> jsonSerialization) {
    return ImagineIdeaView(
      id: jsonSerialization['id'] as String,
      title: jsonSerialization['title'] as String,
      question: jsonSerialization['question'] as String,
      inputs: _irkl4crj.Protocol()
          .deserialize<List<_ier68h3n.ImagineInputView>>(
            jsonSerialization['inputs'],
          ),
      sourceIds: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['sourceIds'],
      ),
      caution: jsonSerialization['caution'] as String?,
    );
  }

  String id;

  String title;

  /// "What if …?", as the card reads.
  String question;

  List<_ier68h3n.ImagineInputView> inputs;

  List<String> sourceIds;

  /// What the reference figures do not say.
  String? caution;

  /// Returns a shallow copy of this [ImagineIdeaView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ImagineIdeaView copyWith({
    String? id,
    String? title,
    String? question,
    List<_ier68h3n.ImagineInputView>? inputs,
    List<String>? sourceIds,
    String? caution,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImagineIdeaView',
      'id': id,
      'title': title,
      'question': question,
      'inputs': inputs.toJson(valueToJson: (v) => v.toJson()),
      'sourceIds': sourceIds.toJson(),
      if (caution != null) 'caution': caution,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImagineIdeaView',
      'id': id,
      'title': title,
      'question': question,
      'inputs': inputs.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'sourceIds': sourceIds.toJson(),
      if (caution != null) 'caution': caution,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ImagineIdeaViewImpl extends ImagineIdeaView {
  _ImagineIdeaViewImpl({
    required String id,
    required String title,
    required String question,
    required List<_ier68h3n.ImagineInputView> inputs,
    required List<String> sourceIds,
    String? caution,
  }) : super._(
         id: id,
         title: title,
         question: question,
         inputs: inputs,
         sourceIds: sourceIds,
         caution: caution,
       );

  /// Returns a shallow copy of this [ImagineIdeaView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ImagineIdeaView copyWith({
    String? id,
    String? title,
    String? question,
    List<_ier68h3n.ImagineInputView>? inputs,
    List<String>? sourceIds,
    Object? caution = _Undefined,
  }) {
    return ImagineIdeaView(
      id: id ?? this.id,
      title: title ?? this.title,
      question: question ?? this.question,
      inputs: inputs ?? this.inputs.map((e0) => e0.copyWith()).toList(),
      sourceIds: sourceIds ?? this.sourceIds.map((e0) => e0).toList(),
      caution: caution is String? ? caution : this.caution,
    );
  }
}
