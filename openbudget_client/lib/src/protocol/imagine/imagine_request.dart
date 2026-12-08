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

import '../imagine/imagine_work_kind.dart' as _ixxnzkit;
import '../imagine/imagined_change_input.dart' as _iygn5yem;

/// A future to imagine: an idea's answers, changes given outright, or both.
abstract class ImagineRequest
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ImagineRequest._({
    this.title,
    this.ideaId,
    required this.answers,
    required this.changes,
    this.currentGrossAnnualMinor,
    this.work,
    this.years,
    this.growthBps,
    this.scottish,
  });

  factory ImagineRequest({
    String? title,
    String? ideaId,
    required Map<String, int> answers,
    required List<_iygn5yem.ImaginedChangeInput> changes,
    int? currentGrossAnnualMinor,
    _ixxnzkit.ImagineWorkKind? work,
    int? years,
    int? growthBps,
    bool? scottish,
  }) = _ImagineRequestImpl;

  factory ImagineRequest.fromJson(Map<String, dynamic> jsonSerialization) {
    return ImagineRequest(
      title: jsonSerialization['title'] as String?,
      ideaId: jsonSerialization['ideaId'] as String?,
      answers: _irkl4crj.Protocol().deserialize<Map<String, int>>(
        jsonSerialization['answers'],
      ),
      changes: _irkl4crj.Protocol()
          .deserialize<List<_iygn5yem.ImaginedChangeInput>>(
            jsonSerialization['changes'],
          ),
      currentGrossAnnualMinor:
          jsonSerialization['currentGrossAnnualMinor'] as int?,
      work: jsonSerialization['work'] == null
          ? null
          : _ixxnzkit.ImagineWorkKind.fromJson(
              (jsonSerialization['work'] as String),
            ),
      years: jsonSerialization['years'] as int?,
      growthBps: jsonSerialization['growthBps'] as int?,
      scottish: jsonSerialization['scottish'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(jsonSerialization['scottish']),
    );
  }

  /// The person's own name for it. Omit for the idea's title.
  String? title;

  /// An idea from ImagineStartView. Its changes come first.
  String? ideaId;

  /// Idea answers keyed by input id: money in base-currency minor units,
  /// percents in basis points, choices as an index.
  Map<String, int> answers;

  /// Changes on top of the idea's.
  List<_iygn5yem.ImaginedChangeInput> changes;

  /// Today's pay a year before tax. Omit to work it back from money in.
  int? currentGrossAnnualMinor;

  /// How today's pay is earned. Omit for employed.
  _ixxnzkit.ImagineWorkKind? work;

  /// Years to project, 1 to 50. Omit for 10.
  int? years;

  /// Yearly growth on savings, in basis points. Omit for none.
  int? growthBps;

  /// Scottish income tax bands, for a UK budget.
  bool? scottish;

  /// Returns a shallow copy of this [ImagineRequest]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ImagineRequest copyWith({
    String? title,
    String? ideaId,
    Map<String, int>? answers,
    List<_iygn5yem.ImaginedChangeInput>? changes,
    int? currentGrossAnnualMinor,
    _ixxnzkit.ImagineWorkKind? work,
    int? years,
    int? growthBps,
    bool? scottish,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImagineRequest',
      if (title != null) 'title': title,
      if (ideaId != null) 'ideaId': ideaId,
      'answers': answers.toJson(),
      'changes': changes.toJson(valueToJson: (v) => v.toJson()),
      if (currentGrossAnnualMinor != null)
        'currentGrossAnnualMinor': currentGrossAnnualMinor,
      if (work != null) 'work': work?.toJson(),
      if (years != null) 'years': years,
      if (growthBps != null) 'growthBps': growthBps,
      if (scottish != null) 'scottish': scottish,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImagineRequest',
      if (title != null) 'title': title,
      if (ideaId != null) 'ideaId': ideaId,
      'answers': answers.toJson(),
      'changes': changes.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      if (currentGrossAnnualMinor != null)
        'currentGrossAnnualMinor': currentGrossAnnualMinor,
      if (work != null) 'work': work?.toJson(),
      if (years != null) 'years': years,
      if (growthBps != null) 'growthBps': growthBps,
      if (scottish != null) 'scottish': scottish,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _ImagineRequestImpl extends ImagineRequest {
  _ImagineRequestImpl({
    String? title,
    String? ideaId,
    required Map<String, int> answers,
    required List<_iygn5yem.ImaginedChangeInput> changes,
    int? currentGrossAnnualMinor,
    _ixxnzkit.ImagineWorkKind? work,
    int? years,
    int? growthBps,
    bool? scottish,
  }) : super._(
         title: title,
         ideaId: ideaId,
         answers: answers,
         changes: changes,
         currentGrossAnnualMinor: currentGrossAnnualMinor,
         work: work,
         years: years,
         growthBps: growthBps,
         scottish: scottish,
       );

  /// Returns a shallow copy of this [ImagineRequest]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ImagineRequest copyWith({
    Object? title = _Undefined,
    Object? ideaId = _Undefined,
    Map<String, int>? answers,
    List<_iygn5yem.ImaginedChangeInput>? changes,
    Object? currentGrossAnnualMinor = _Undefined,
    Object? work = _Undefined,
    Object? years = _Undefined,
    Object? growthBps = _Undefined,
    Object? scottish = _Undefined,
  }) {
    return ImagineRequest(
      title: title is String? ? title : this.title,
      ideaId: ideaId is String? ? ideaId : this.ideaId,
      answers:
          answers ??
          this.answers.map(
            (
              key0,
              value0,
            ) => MapEntry(
              key0,
              value0,
            ),
          ),
      changes: changes ?? this.changes.map((e0) => e0.copyWith()).toList(),
      currentGrossAnnualMinor: currentGrossAnnualMinor is int?
          ? currentGrossAnnualMinor
          : this.currentGrossAnnualMinor,
      work: work is _ixxnzkit.ImagineWorkKind? ? work : this.work,
      years: years is int? ? years : this.years,
      growthBps: growthBps is int? ? growthBps : this.growthBps,
      scottish: scottish is bool? ? scottish : this.scottish,
    );
  }
}
