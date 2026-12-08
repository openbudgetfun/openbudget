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

/// A YNAB plan the person can import.
abstract class YnabPlanChoice
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  YnabPlanChoice._({
    required this.id,
    required this.name,
    this.lastModifiedOn,
  });

  factory YnabPlanChoice({
    required String id,
    required String name,
    DateTime? lastModifiedOn,
  }) = _YnabPlanChoiceImpl;

  factory YnabPlanChoice.fromJson(Map<String, dynamic> jsonSerialization) {
    return YnabPlanChoice(
      id: jsonSerialization['id'] as String,
      name: jsonSerialization['name'] as String,
      lastModifiedOn: jsonSerialization['lastModifiedOn'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['lastModifiedOn'],
            ),
    );
  }

  String id;

  String name;

  DateTime? lastModifiedOn;

  /// Returns a shallow copy of this [YnabPlanChoice]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  YnabPlanChoice copyWith({
    String? id,
    String? name,
    DateTime? lastModifiedOn = const _isc.$UndefinedDateTime(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'YnabPlanChoice',
      'id': id,
      'name': name,
      if (lastModifiedOn != null) 'lastModifiedOn': lastModifiedOn?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'YnabPlanChoice',
      'id': id,
      'name': name,
      if (lastModifiedOn != null) 'lastModifiedOn': lastModifiedOn?.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _YnabPlanChoiceImpl extends YnabPlanChoice {
  _YnabPlanChoiceImpl({
    required String id,
    required String name,
    DateTime? lastModifiedOn,
  }) : super._(
         id: id,
         name: name,
         lastModifiedOn: lastModifiedOn,
       );

  /// Returns a shallow copy of this [YnabPlanChoice]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  YnabPlanChoice copyWith({
    String? id,
    String? name,
    DateTime? lastModifiedOn = const _isc.$UndefinedDateTime(),
  }) {
    return YnabPlanChoice(
      id: id ?? this.id,
      name: name ?? this.name,
      lastModifiedOn: lastModifiedOn is _isc.UndefinedSentinel
          ? this.lastModifiedOn
          : lastModifiedOn,
    );
  }
}
