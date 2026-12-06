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

/// A page a goal plan cites or signposts.
abstract class GoalSourceView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  GoalSourceView._({
    required this.id,
    required this.title,
    required this.url,
    required this.grade,
    required this.checkedOn,
  });

  factory GoalSourceView({
    required String id,
    required String title,
    required String url,
    required String grade,
    required DateTime checkedOn,
  }) = _GoalSourceViewImpl;

  factory GoalSourceView.fromJson(Map<String, dynamic> jsonSerialization) {
    return GoalSourceView(
      id: jsonSerialization['id'] as String,
      title: jsonSerialization['title'] as String,
      url: jsonSerialization['url'] as String,
      grade: jsonSerialization['grade'] as String,
      checkedOn: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['checkedOn'],
      ),
    );
  }

  String id;

  String title;

  String url;

  /// primary or secondary.
  String grade;

  DateTime checkedOn;

  /// Returns a shallow copy of this [GoalSourceView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  GoalSourceView copyWith({
    String? id,
    String? title,
    String? url,
    String? grade,
    DateTime? checkedOn,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'GoalSourceView',
      'id': id,
      'title': title,
      'url': url,
      'grade': grade,
      'checkedOn': checkedOn.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'GoalSourceView',
      'id': id,
      'title': title,
      'url': url,
      'grade': grade,
      'checkedOn': checkedOn.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _GoalSourceViewImpl extends GoalSourceView {
  _GoalSourceViewImpl({
    required String id,
    required String title,
    required String url,
    required String grade,
    required DateTime checkedOn,
  }) : super._(
         id: id,
         title: title,
         url: url,
         grade: grade,
         checkedOn: checkedOn,
       );

  /// Returns a shallow copy of this [GoalSourceView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  GoalSourceView copyWith({
    String? id,
    String? title,
    String? url,
    String? grade,
    DateTime? checkedOn,
  }) {
    return GoalSourceView(
      id: id ?? this.id,
      title: title ?? this.title,
      url: url ?? this.url,
      grade: grade ?? this.grade,
      checkedOn: checkedOn ?? this.checkedOn,
    );
  }
}
