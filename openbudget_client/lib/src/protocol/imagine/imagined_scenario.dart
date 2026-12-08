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

/// An imagined future the person kept, to come back to and compare.
abstract class ImaginedScenario
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ImaginedScenario._({
    this.id,
    required this.entityId,
    required this.title,
    this.ideaId,
    required this.requestJson,
    required this.takeHomeMonthlyMinor,
    required this.leftOverMonthlyMinor,
    required this.currencyCode,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory ImaginedScenario({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required String title,
    String? ideaId,
    required String requestJson,
    required int takeHomeMonthlyMinor,
    required int leftOverMonthlyMinor,
    required String currencyCode,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _ImaginedScenarioImpl;

  factory ImaginedScenario.fromJson(Map<String, dynamic> jsonSerialization) {
    return ImaginedScenario(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      title: jsonSerialization['title'] as String,
      ideaId: jsonSerialization['ideaId'] as String?,
      requestJson: jsonSerialization['requestJson'] as String,
      takeHomeMonthlyMinor: jsonSerialization['takeHomeMonthlyMinor'] as int,
      leftOverMonthlyMinor: jsonSerialization['leftOverMonthlyMinor'] as int,
      currencyCode: jsonSerialization['currencyCode'] as String,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue entityId;

  /// The person's own name for it, at most 80 characters.
  String title;

  String? ideaId;

  /// The ImagineRequest that makes it, as JSON.
  String requestJson;

  /// Money in after tax a month, when it was kept.
  int takeHomeMonthlyMinor;

  /// Left over a month, when it was kept.
  int leftOverMonthlyMinor;

  String currencyCode;

  DateTime createdAt;

  DateTime updatedAt;

  /// Returns a shallow copy of this [ImaginedScenario]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ImaginedScenario copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    String? title,
    String? ideaId,
    String? requestJson,
    int? takeHomeMonthlyMinor,
    int? leftOverMonthlyMinor,
    String? currencyCode,
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImaginedScenario',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'title': title,
      if (ideaId != null) 'ideaId': ideaId,
      'requestJson': requestJson,
      'takeHomeMonthlyMinor': takeHomeMonthlyMinor,
      'leftOverMonthlyMinor': leftOverMonthlyMinor,
      'currencyCode': currencyCode,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImaginedScenario',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'title': title,
      if (ideaId != null) 'ideaId': ideaId,
      'requestJson': requestJson,
      'takeHomeMonthlyMinor': takeHomeMonthlyMinor,
      'leftOverMonthlyMinor': leftOverMonthlyMinor,
      'currencyCode': currencyCode,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ImaginedScenarioImpl extends ImaginedScenario {
  _ImaginedScenarioImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required String title,
    String? ideaId,
    required String requestJson,
    required int takeHomeMonthlyMinor,
    required int leftOverMonthlyMinor,
    required String currencyCode,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         title: title,
         ideaId: ideaId,
         requestJson: requestJson,
         takeHomeMonthlyMinor: takeHomeMonthlyMinor,
         leftOverMonthlyMinor: leftOverMonthlyMinor,
         currencyCode: currencyCode,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [ImaginedScenario]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ImaginedScenario copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    String? title,
    Object? ideaId = _Undefined,
    String? requestJson,
    int? takeHomeMonthlyMinor,
    int? leftOverMonthlyMinor,
    String? currencyCode,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return ImaginedScenario(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      title: title ?? this.title,
      ideaId: ideaId is String? ? ideaId : this.ideaId,
      requestJson: requestJson ?? this.requestJson,
      takeHomeMonthlyMinor: takeHomeMonthlyMinor ?? this.takeHomeMonthlyMinor,
      leftOverMonthlyMinor: leftOverMonthlyMinor ?? this.leftOverMonthlyMinor,
      currencyCode: currencyCode ?? this.currencyCode,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}
