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

import '../data_import/data_import_progress.dart' as _iznmoc74;
import '../data_import/data_import_source.dart' as _i5xqhetd;
import '../data_import/data_import_status.dart' as _ixat69rg;
import '../data_import/data_import_summary.dart' as _iigwczsl;

/// One import of another app's data into an entity, from its first file to
/// the last record written.
abstract class DataImport
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  DataImport._({
    this.id,
    required this.entityId,
    required this.userId,
    required this.source,
    required this.status,
    required this.fileNames,
    this.summary,
    this.progress,
    this.error,
    DateTime? createdAt,
    DateTime? updatedAt,
    this.appliedAt,
  }) : createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory DataImport({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required _isc.UuidValue userId,
    required _i5xqhetd.DataImportSource source,
    required _ixat69rg.DataImportStatus status,
    required List<String> fileNames,
    _iigwczsl.DataImportSummary? summary,
    _iznmoc74.DataImportProgress? progress,
    String? error,
    DateTime? createdAt,
    DateTime? updatedAt,
    DateTime? appliedAt,
  }) = _DataImportImpl;

  factory DataImport.fromJson(Map<String, dynamic> jsonSerialization) {
    return DataImport(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      entityId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['entityId'],
      ),
      userId: _isc.UuidValueJsonExtension.fromJson(jsonSerialization['userId']),
      source: _i5xqhetd.DataImportSource.fromJson(
        (jsonSerialization['source'] as String),
      ),
      status: _ixat69rg.DataImportStatus.fromJson(
        (jsonSerialization['status'] as String),
      ),
      fileNames: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['fileNames'],
      ),
      summary: jsonSerialization['summary'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<_iigwczsl.DataImportSummary>(
              jsonSerialization['summary'],
            ),
      progress: jsonSerialization['progress'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<_iznmoc74.DataImportProgress>(
              jsonSerialization['progress'],
            ),
      error: jsonSerialization['error'] as String?,
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
      appliedAt: jsonSerialization['appliedAt'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(jsonSerialization['appliedAt']),
    );
  }

  /// The database id, set if the object has been inserted into the
  /// database or if it has been fetched from the database. Otherwise,
  /// the id will be null.
  _isc.UuidValue? id;

  _isc.UuidValue entityId;

  /// The signed-in user who started it.
  _isc.UuidValue userId;

  _i5xqhetd.DataImportSource source;

  _ixat69rg.DataImportStatus status;

  /// File names as added, for the history list. Empty for the YNAB API.
  List<String> fileNames;

  /// What the preview found; null until previewed.
  _iigwczsl.DataImportSummary? summary;

  /// What applying has done; null until applying starts.
  _iznmoc74.DataImportProgress? progress;

  /// Why the last step failed.
  String? error;

  DateTime createdAt;

  DateTime updatedAt;

  DateTime? appliedAt;

  /// Returns a shallow copy of this [DataImport]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  DataImport copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _isc.UuidValue? userId,
    _i5xqhetd.DataImportSource? source,
    _ixat69rg.DataImportStatus? status,
    List<String>? fileNames,
    _iigwczsl.DataImportSummary? summary = const _UndefinedDataImport$summary(),
    _iznmoc74.DataImportProgress? progress =
        const _UndefinedDataImport$progress(),
    String? error,
    DateTime? createdAt,
    DateTime? updatedAt,
    DateTime? appliedAt = const _isc.$UndefinedDateTime(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'DataImport',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'userId': userId.toJson(),
      'source': source.toJson(),
      'status': status.toJson(),
      'fileNames': fileNames.toJson(),
      if (summary != null) 'summary': summary?.toJson(),
      if (progress != null) 'progress': progress?.toJson(),
      if (error != null) 'error': error,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
      if (appliedAt != null) 'appliedAt': appliedAt?.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'DataImport',
      if (id != null) 'id': id?.toJson(),
      'entityId': entityId.toJson(),
      'userId': userId.toJson(),
      'source': source.toJson(),
      'status': status.toJson(),
      'fileNames': fileNames.toJson(),
      if (summary != null) 'summary': summary?.toJsonForProtocol(),
      if (progress != null) 'progress': progress?.toJsonForProtocol(),
      if (error != null) 'error': error,
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
      if (appliedAt != null) 'appliedAt': appliedAt?.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _UndefinedDataImport$summary extends _isc.UndefinedSentinel
    implements _iigwczsl.DataImportSummary {
  const _UndefinedDataImport$summary();
}

class _UndefinedDataImport$progress extends _isc.UndefinedSentinel
    implements _iznmoc74.DataImportProgress {
  const _UndefinedDataImport$progress();
}

class _DataImportImpl extends DataImport {
  _DataImportImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue entityId,
    required _isc.UuidValue userId,
    required _i5xqhetd.DataImportSource source,
    required _ixat69rg.DataImportStatus status,
    required List<String> fileNames,
    _iigwczsl.DataImportSummary? summary,
    _iznmoc74.DataImportProgress? progress,
    String? error,
    DateTime? createdAt,
    DateTime? updatedAt,
    DateTime? appliedAt,
  }) : super._(
         id: id,
         entityId: entityId,
         userId: userId,
         source: source,
         status: status,
         fileNames: fileNames,
         summary: summary,
         progress: progress,
         error: error,
         createdAt: createdAt,
         updatedAt: updatedAt,
         appliedAt: appliedAt,
       );

  /// Returns a shallow copy of this [DataImport]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  DataImport copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? entityId,
    _isc.UuidValue? userId,
    _i5xqhetd.DataImportSource? source,
    _ixat69rg.DataImportStatus? status,
    List<String>? fileNames,
    _iigwczsl.DataImportSummary? summary = const _UndefinedDataImport$summary(),
    _iznmoc74.DataImportProgress? progress =
        const _UndefinedDataImport$progress(),
    Object? error = _Undefined,
    DateTime? createdAt,
    DateTime? updatedAt,
    DateTime? appliedAt = const _isc.$UndefinedDateTime(),
  }) {
    return DataImport(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      entityId: entityId ?? this.entityId,
      userId: userId ?? this.userId,
      source: source ?? this.source,
      status: status ?? this.status,
      fileNames: fileNames ?? this.fileNames.map((e0) => e0).toList(),
      summary: summary is _isc.UndefinedSentinel
          ? this.summary?.copyWith()
          : summary,
      progress: progress is _isc.UndefinedSentinel
          ? this.progress?.copyWith()
          : progress,
      error: error is String? ? error : this.error,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
      appliedAt: appliedAt is _isc.UndefinedSentinel
          ? this.appliedAt
          : appliedAt,
    );
  }
}
