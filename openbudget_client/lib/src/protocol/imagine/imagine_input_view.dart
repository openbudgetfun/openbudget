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

import '../imagine/imagine_choice_view.dart' as _i4cnptsn;

/// One figure an idea asks for.
abstract class ImagineInputView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ImagineInputView._({
    required this.id,
    required this.label,
    required this.kind,
    required this.defaultValue,
    required this.choices,
    this.hint,
  });

  factory ImagineInputView({
    required String id,
    required String label,
    required String kind,
    required int defaultValue,
    required List<_i4cnptsn.ImagineChoiceView> choices,
    String? hint,
  }) = _ImagineInputViewImpl;

  factory ImagineInputView.fromJson(Map<String, dynamic> jsonSerialization) {
    return ImagineInputView(
      id: jsonSerialization['id'] as String,
      label: jsonSerialization['label'] as String,
      kind: jsonSerialization['kind'] as String,
      defaultValue: jsonSerialization['defaultValue'] as int,
      choices: _irkl4crj.Protocol()
          .deserialize<List<_i4cnptsn.ImagineChoiceView>>(
            jsonSerialization['choices'],
          ),
      hint: jsonSerialization['hint'] as String?,
    );
  }

  String id;

  String label;

  /// money, percent, count, months or choice.
  String kind;

  /// Money in base-currency minor units, percents in basis points, choices
  /// as an index.
  int defaultValue;

  List<_i4cnptsn.ImagineChoiceView> choices;

  String? hint;

  /// Returns a shallow copy of this [ImagineInputView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ImagineInputView copyWith({
    String? id,
    String? label,
    String? kind,
    int? defaultValue,
    List<_i4cnptsn.ImagineChoiceView>? choices,
    String? hint,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImagineInputView',
      'id': id,
      'label': label,
      'kind': kind,
      'defaultValue': defaultValue,
      'choices': choices.toJson(valueToJson: (v) => v.toJson()),
      if (hint != null) 'hint': hint,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImagineInputView',
      'id': id,
      'label': label,
      'kind': kind,
      'defaultValue': defaultValue,
      'choices': choices.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      if (hint != null) 'hint': hint,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ImagineInputViewImpl extends ImagineInputView {
  _ImagineInputViewImpl({
    required String id,
    required String label,
    required String kind,
    required int defaultValue,
    required List<_i4cnptsn.ImagineChoiceView> choices,
    String? hint,
  }) : super._(
         id: id,
         label: label,
         kind: kind,
         defaultValue: defaultValue,
         choices: choices,
         hint: hint,
       );

  /// Returns a shallow copy of this [ImagineInputView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ImagineInputView copyWith({
    String? id,
    String? label,
    String? kind,
    int? defaultValue,
    List<_i4cnptsn.ImagineChoiceView>? choices,
    Object? hint = _Undefined,
  }) {
    return ImagineInputView(
      id: id ?? this.id,
      label: label ?? this.label,
      kind: kind ?? this.kind,
      defaultValue: defaultValue ?? this.defaultValue,
      choices: choices ?? this.choices.map((e0) => e0.copyWith()).toList(),
      hint: hint is String? ? hint : this.hint,
    );
  }
}
