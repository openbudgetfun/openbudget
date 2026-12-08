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

/// One year of today's path and the imagined one.
abstract class ImaginedYearView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  ImaginedYearView._({
    required this.year,
    required this.todayCashMinor,
    required this.imaginedCashMinor,
    required this.todayNetWorthMinor,
    required this.imaginedNetWorthMinor,
  });

  factory ImaginedYearView({
    required int year,
    required int todayCashMinor,
    required int imaginedCashMinor,
    required int todayNetWorthMinor,
    required int imaginedNetWorthMinor,
  }) = _ImaginedYearViewImpl;

  factory ImaginedYearView.fromJson(Map<String, dynamic> jsonSerialization) {
    return ImaginedYearView(
      year: jsonSerialization['year'] as int,
      todayCashMinor: jsonSerialization['todayCashMinor'] as int,
      imaginedCashMinor: jsonSerialization['imaginedCashMinor'] as int,
      todayNetWorthMinor: jsonSerialization['todayNetWorthMinor'] as int,
      imaginedNetWorthMinor: jsonSerialization['imaginedNetWorthMinor'] as int,
    );
  }

  int year;

  int todayCashMinor;

  int imaginedCashMinor;

  int todayNetWorthMinor;

  int imaginedNetWorthMinor;

  /// Returns a shallow copy of this [ImaginedYearView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  ImaginedYearView copyWith({
    int? year,
    int? todayCashMinor,
    int? imaginedCashMinor,
    int? todayNetWorthMinor,
    int? imaginedNetWorthMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'ImaginedYearView',
      'year': year,
      'todayCashMinor': todayCashMinor,
      'imaginedCashMinor': imaginedCashMinor,
      'todayNetWorthMinor': todayNetWorthMinor,
      'imaginedNetWorthMinor': imaginedNetWorthMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'ImaginedYearView',
      'year': year,
      'todayCashMinor': todayCashMinor,
      'imaginedCashMinor': imaginedCashMinor,
      'todayNetWorthMinor': todayNetWorthMinor,
      'imaginedNetWorthMinor': imaginedNetWorthMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _ImaginedYearViewImpl extends ImaginedYearView {
  _ImaginedYearViewImpl({
    required int year,
    required int todayCashMinor,
    required int imaginedCashMinor,
    required int todayNetWorthMinor,
    required int imaginedNetWorthMinor,
  }) : super._(
         year: year,
         todayCashMinor: todayCashMinor,
         imaginedCashMinor: imaginedCashMinor,
         todayNetWorthMinor: todayNetWorthMinor,
         imaginedNetWorthMinor: imaginedNetWorthMinor,
       );

  /// Returns a shallow copy of this [ImaginedYearView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  ImaginedYearView copyWith({
    int? year,
    int? todayCashMinor,
    int? imaginedCashMinor,
    int? todayNetWorthMinor,
    int? imaginedNetWorthMinor,
  }) {
    return ImaginedYearView(
      year: year ?? this.year,
      todayCashMinor: todayCashMinor ?? this.todayCashMinor,
      imaginedCashMinor: imaginedCashMinor ?? this.imaginedCashMinor,
      todayNetWorthMinor: todayNetWorthMinor ?? this.todayNetWorthMinor,
      imaginedNetWorthMinor:
          imaginedNetWorthMinor ?? this.imaginedNetWorthMinor,
    );
  }
}
