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
import 'package:openbudget_core/openbudget_core.dart' as _ifz8weqz;
import 'package:serverpod_serialization/serverpod_serialization.dart' as _iss;

/// One dated action on a notice.
abstract class NoticeDeadline
    implements _iss.SerializableModel, _iss.ProtocolSerialization {
  NoticeDeadline._({
    required this.action,
    required this.dueOn,
    bool? fromLetter,
  }) : fromLetter = fromLetter ?? false;

  factory NoticeDeadline({
    required _ifz8weqz.NoticeAction action,
    required DateTime dueOn,
    bool? fromLetter,
  }) = _NoticeDeadlineImpl;

  factory NoticeDeadline.fromJson(Map<String, dynamic> jsonSerialization) {
    return NoticeDeadline(
      action: _ifz8weqz.NoticeAction.fromJson(
        (jsonSerialization['action'] as String),
      ),
      dueOn: _iss.DateTimeJsonExtension.fromJson(jsonSerialization['dueOn']),
      fromLetter: jsonSerialization['fromLetter'] == null
          ? null
          : _iss.BoolJsonExtension.fromJson(jsonSerialization['fromLetter']),
    );
  }

  _ifz8weqz.NoticeAction action;

  /// Last civil date (UTC midnight) for the action.
  DateTime dueOn;

  /// Whether the date came from the letter itself rather than the default
  /// rules, which count conservatively.
  bool fromLetter;

  /// Returns a shallow copy of this [NoticeDeadline]
  /// with some or all fields replaced by the given arguments.
  @_iss.useResult
  NoticeDeadline copyWith({
    _ifz8weqz.NoticeAction? action,
    DateTime? dueOn,
    bool? fromLetter,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'NoticeDeadline',
      'action': action.toJson(),
      'dueOn': dueOn.toJson(),
      'fromLetter': fromLetter,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'NoticeDeadline',
      'action': action.toJson(),
      'dueOn': dueOn.toJson(),
      'fromLetter': fromLetter,
    };
  }

  @override
  String toString() {
    return _iss.SerializationManager.encode(this);
  }
}

class _NoticeDeadlineImpl extends NoticeDeadline {
  _NoticeDeadlineImpl({
    required _ifz8weqz.NoticeAction action,
    required DateTime dueOn,
    bool? fromLetter,
  }) : super._(
         action: action,
         dueOn: dueOn,
         fromLetter: fromLetter,
       );

  /// Returns a shallow copy of this [NoticeDeadline]
  /// with some or all fields replaced by the given arguments.
  @_iss.useResult
  @override
  NoticeDeadline copyWith({
    _ifz8weqz.NoticeAction? action,
    DateTime? dueOn,
    bool? fromLetter,
  }) {
    return NoticeDeadline(
      action: action ?? this.action,
      dueOn: dueOn ?? this.dueOn,
      fromLetter: fromLetter ?? this.fromLetter,
    );
  }
}
