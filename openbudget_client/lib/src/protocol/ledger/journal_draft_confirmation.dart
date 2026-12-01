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
import 'package:openbudget_core/openbudget_core.dart' as _ifz8weqz;
import 'package:serverpod_client/serverpod_client.dart' as _isc;

import '../ledger/journal_line_input.dart' as _i8ialrs6;

/// The draft contents the caller reviewed before authorizing posting.
abstract class JournalDraftConfirmation
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  JournalDraftConfirmation._({
    required this.date,
    required this.reference,
    this.narration,
    required this.source,
    required this.lines,
  });

  factory JournalDraftConfirmation({
    required DateTime date,
    required String reference,
    String? narration,
    required _ifz8weqz.JournalSource source,
    required List<_i8ialrs6.JournalLineInput> lines,
  }) = _JournalDraftConfirmationImpl;

  factory JournalDraftConfirmation.fromJson(
    Map<String, dynamic> jsonSerialization,
  ) {
    return JournalDraftConfirmation(
      date: _isc.DateTimeJsonExtension.fromJson(jsonSerialization['date']),
      reference: jsonSerialization['reference'] as String,
      narration: jsonSerialization['narration'] as String?,
      source: _ifz8weqz.JournalSource.fromJson(
        (jsonSerialization['source'] as String),
      ),
      lines: _irkl4crj.Protocol().deserialize<List<_i8ialrs6.JournalLineInput>>(
        jsonSerialization['lines'],
      ),
    );
  }

  DateTime date;

  String reference;

  String? narration;

  _ifz8weqz.JournalSource source;

  /// Lines in the order reviewed, using the same values as a draft save.
  List<_i8ialrs6.JournalLineInput> lines;

  /// Returns a shallow copy of this [JournalDraftConfirmation]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  JournalDraftConfirmation copyWith({
    DateTime? date,
    String? reference,
    String? narration,
    _ifz8weqz.JournalSource? source,
    List<_i8ialrs6.JournalLineInput>? lines,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'JournalDraftConfirmation',
      'date': date.toJson(),
      'reference': reference,
      if (narration != null) 'narration': narration,
      'source': source.toJson(),
      'lines': lines.toJson(valueToJson: (v) => v.toJson()),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'JournalDraftConfirmation',
      'date': date.toJson(),
      'reference': reference,
      if (narration != null) 'narration': narration,
      'source': source.toJson(),
      'lines': lines.toJson(valueToJson: (v) => v.toJsonForProtocol()),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _JournalDraftConfirmationImpl extends JournalDraftConfirmation {
  _JournalDraftConfirmationImpl({
    required DateTime date,
    required String reference,
    String? narration,
    required _ifz8weqz.JournalSource source,
    required List<_i8ialrs6.JournalLineInput> lines,
  }) : super._(
         date: date,
         reference: reference,
         narration: narration,
         source: source,
         lines: lines,
       );

  /// Returns a shallow copy of this [JournalDraftConfirmation]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  JournalDraftConfirmation copyWith({
    DateTime? date,
    String? reference,
    Object? narration = _Undefined,
    _ifz8weqz.JournalSource? source,
    List<_i8ialrs6.JournalLineInput>? lines,
  }) {
    return JournalDraftConfirmation(
      date: date ?? this.date,
      reference: reference ?? this.reference,
      narration: narration is String? ? narration : this.narration,
      source: source ?? this.source,
      lines: lines ?? this.lines.map((e0) => e0.copyWith()).toList(),
    );
  }
}
