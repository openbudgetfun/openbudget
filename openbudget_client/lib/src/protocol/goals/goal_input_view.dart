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

/// One figure a goal template asks for.
abstract class GoalInputView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  GoalInputView._({
    required this.id,
    required this.label,
    required this.kind,
    this.defaultValue,
    required this.optional,
    this.help,
  });

  factory GoalInputView({
    required String id,
    required String label,
    required String kind,
    int? defaultValue,
    required bool optional,
    String? help,
  }) = _GoalInputViewImpl;

  factory GoalInputView.fromJson(Map<String, dynamic> jsonSerialization) {
    return GoalInputView(
      id: jsonSerialization['id'] as String,
      label: jsonSerialization['label'] as String,
      kind: jsonSerialization['kind'] as String,
      defaultValue: jsonSerialization['defaultValue'] as int?,
      optional: _isc.BoolJsonExtension.fromJson(jsonSerialization['optional']),
      help: jsonSerialization['help'] as String?,
    );
  }

  /// Key in the answers map, such as trips or price.
  String id;

  String label;

  /// money (minor units), count, or percent (basis points).
  String kind;

  int? defaultValue;

  bool optional;

  String? help;

  /// Returns a shallow copy of this [GoalInputView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  GoalInputView copyWith({
    String? id,
    String? label,
    String? kind,
    int? defaultValue,
    bool? optional,
    String? help,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'GoalInputView',
      'id': id,
      'label': label,
      'kind': kind,
      if (defaultValue != null) 'defaultValue': defaultValue,
      'optional': optional,
      if (help != null) 'help': help,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'GoalInputView',
      'id': id,
      'label': label,
      'kind': kind,
      if (defaultValue != null) 'defaultValue': defaultValue,
      'optional': optional,
      if (help != null) 'help': help,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _GoalInputViewImpl extends GoalInputView {
  _GoalInputViewImpl({
    required String id,
    required String label,
    required String kind,
    int? defaultValue,
    required bool optional,
    String? help,
  }) : super._(
         id: id,
         label: label,
         kind: kind,
         defaultValue: defaultValue,
         optional: optional,
         help: help,
       );

  /// Returns a shallow copy of this [GoalInputView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  GoalInputView copyWith({
    String? id,
    String? label,
    String? kind,
    Object? defaultValue = _Undefined,
    bool? optional,
    Object? help = _Undefined,
  }) {
    return GoalInputView(
      id: id ?? this.id,
      label: label ?? this.label,
      kind: kind ?? this.kind,
      defaultValue: defaultValue is int? ? defaultValue : this.defaultValue,
      optional: optional ?? this.optional,
      help: help is String? ? help : this.help,
    );
  }
}
