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

/// What the app needs to decide whether and how to offer privacy mode.
abstract class PrivateAiStatus
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  PrivateAiStatus._({
    required this.available,
    required this.entitled,
    required this.enabled,
    required this.defaultModel,
    required this.models,
    required this.transcriptionModel,
    required this.maxOutputTokens,
    required this.relayPath,
    required this.enclaveHost,
  });

  factory PrivateAiStatus({
    required bool available,
    required bool entitled,
    required bool enabled,
    required String defaultModel,
    required List<String> models,
    required String transcriptionModel,
    required int maxOutputTokens,
    required String relayPath,
    required String enclaveHost,
  }) = _PrivateAiStatusImpl;

  factory PrivateAiStatus.fromJson(Map<String, dynamic> jsonSerialization) {
    return PrivateAiStatus(
      available: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['available'],
      ),
      entitled: _isc.BoolJsonExtension.fromJson(jsonSerialization['entitled']),
      enabled: _isc.BoolJsonExtension.fromJson(jsonSerialization['enabled']),
      defaultModel: jsonSerialization['defaultModel'] as String,
      models: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['models'],
      ),
      transcriptionModel: jsonSerialization['transcriptionModel'] as String,
      maxOutputTokens: jsonSerialization['maxOutputTokens'] as int,
      relayPath: jsonSerialization['relayPath'] as String,
      enclaveHost: jsonSerialization['enclaveHost'] as String,
    );
  }

  /// The server has an enclave provider configured.
  bool available;

  /// The caller's plan includes privacy mode.
  bool entitled;

  /// The caller turned privacy mode on.
  bool enabled;

  /// The chat model the app asks for by default.
  String defaultModel;

  /// Chat models the relay forwards.
  List<String> models;

  /// The speech-to-text model for spoken notes.
  String transcriptionModel;

  /// The most output tokens one request may ask for.
  int maxOutputTokens;

  /// Path of the relay on the web server, such as `/private-ai`. The app
  /// uses `<origin><relayPath>/v1/` as the base URL and
  /// `<origin><relayPath>` for the attestation bundle.
  String relayPath;

  /// Hosts the app may name as the enclave, such as `inference.tinfoil.sh`.
  /// Any subdomain of `tinfoil.sh` is accepted.
  String enclaveHost;

  /// Returns a shallow copy of this [PrivateAiStatus]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  PrivateAiStatus copyWith({
    bool? available,
    bool? entitled,
    bool? enabled,
    String? defaultModel,
    List<String>? models,
    String? transcriptionModel,
    int? maxOutputTokens,
    String? relayPath,
    String? enclaveHost,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'PrivateAiStatus',
      'available': available,
      'entitled': entitled,
      'enabled': enabled,
      'defaultModel': defaultModel,
      'models': models.toJson(),
      'transcriptionModel': transcriptionModel,
      'maxOutputTokens': maxOutputTokens,
      'relayPath': relayPath,
      'enclaveHost': enclaveHost,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'PrivateAiStatus',
      'available': available,
      'entitled': entitled,
      'enabled': enabled,
      'defaultModel': defaultModel,
      'models': models.toJson(),
      'transcriptionModel': transcriptionModel,
      'maxOutputTokens': maxOutputTokens,
      'relayPath': relayPath,
      'enclaveHost': enclaveHost,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _PrivateAiStatusImpl extends PrivateAiStatus {
  _PrivateAiStatusImpl({
    required bool available,
    required bool entitled,
    required bool enabled,
    required String defaultModel,
    required List<String> models,
    required String transcriptionModel,
    required int maxOutputTokens,
    required String relayPath,
    required String enclaveHost,
  }) : super._(
         available: available,
         entitled: entitled,
         enabled: enabled,
         defaultModel: defaultModel,
         models: models,
         transcriptionModel: transcriptionModel,
         maxOutputTokens: maxOutputTokens,
         relayPath: relayPath,
         enclaveHost: enclaveHost,
       );

  /// Returns a shallow copy of this [PrivateAiStatus]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  PrivateAiStatus copyWith({
    bool? available,
    bool? entitled,
    bool? enabled,
    String? defaultModel,
    List<String>? models,
    String? transcriptionModel,
    int? maxOutputTokens,
    String? relayPath,
    String? enclaveHost,
  }) {
    return PrivateAiStatus(
      available: available ?? this.available,
      entitled: entitled ?? this.entitled,
      enabled: enabled ?? this.enabled,
      defaultModel: defaultModel ?? this.defaultModel,
      models: models ?? this.models.map((e0) => e0).toList(),
      transcriptionModel: transcriptionModel ?? this.transcriptionModel,
      maxOutputTokens: maxOutputTokens ?? this.maxOutputTokens,
      relayPath: relayPath ?? this.relayPath,
      enclaveHost: enclaveHost ?? this.enclaveHost,
    );
  }
}
