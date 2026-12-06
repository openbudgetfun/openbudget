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

/// What a device needs to run the Money guide itself in privacy mode.
///
/// The device sends these, with the person's messages, to the enclave
/// through the relay, and runs each tool the model asks for through
/// `privateAi.runTool`. The server never sees the conversation.
abstract class PrivateGuide
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  PrivateGuide._({
    required this.systemMessagesJson,
    required this.toolsJson,
    required this.canPropose,
    required this.model,
  });

  factory PrivateGuide({
    required String systemMessagesJson,
    required String toolsJson,
    required bool canPropose,
    required String model,
  }) = _PrivateGuideImpl;

  factory PrivateGuide.fromJson(Map<String, dynamic> jsonSerialization) {
    return PrivateGuide(
      systemMessagesJson: jsonSerialization['systemMessagesJson'] as String,
      toolsJson: jsonSerialization['toolsJson'] as String,
      canPropose: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['canPropose'],
      ),
      model: jsonSerialization['model'] as String,
    );
  }

  /// The guide's system messages as a JSON array of chat messages.
  String systemMessagesJson;

  /// The function tools as a JSON array, in the chat completions format.
  String toolsJson;

  /// Whether the caller's role lets the guide propose changes.
  bool canPropose;

  /// The chat model to ask for unless the person picked another.
  String model;

  /// Returns a shallow copy of this [PrivateGuide]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  PrivateGuide copyWith({
    String? systemMessagesJson,
    String? toolsJson,
    bool? canPropose,
    String? model,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'PrivateGuide',
      'systemMessagesJson': systemMessagesJson,
      'toolsJson': toolsJson,
      'canPropose': canPropose,
      'model': model,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'PrivateGuide',
      'systemMessagesJson': systemMessagesJson,
      'toolsJson': toolsJson,
      'canPropose': canPropose,
      'model': model,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _PrivateGuideImpl extends PrivateGuide {
  _PrivateGuideImpl({
    required String systemMessagesJson,
    required String toolsJson,
    required bool canPropose,
    required String model,
  }) : super._(
         systemMessagesJson: systemMessagesJson,
         toolsJson: toolsJson,
         canPropose: canPropose,
         model: model,
       );

  /// Returns a shallow copy of this [PrivateGuide]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  PrivateGuide copyWith({
    String? systemMessagesJson,
    String? toolsJson,
    bool? canPropose,
    String? model,
  }) {
    return PrivateGuide(
      systemMessagesJson: systemMessagesJson ?? this.systemMessagesJson,
      toolsJson: toolsJson ?? this.toolsJson,
      canPropose: canPropose ?? this.canPropose,
      model: model ?? this.model,
    );
  }
}
