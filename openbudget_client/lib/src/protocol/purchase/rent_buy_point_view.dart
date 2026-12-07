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

/// Wealth after one year on the buying and renting paths.
abstract class RentBuyPointView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  RentBuyPointView._({
    required this.year,
    required this.buyWealthMinor,
    required this.rentWealthMinor,
  });

  factory RentBuyPointView({
    required int year,
    required int buyWealthMinor,
    required int rentWealthMinor,
  }) = _RentBuyPointViewImpl;

  factory RentBuyPointView.fromJson(Map<String, dynamic> jsonSerialization) {
    return RentBuyPointView(
      year: jsonSerialization['year'] as int,
      buyWealthMinor: jsonSerialization['buyWealthMinor'] as int,
      rentWealthMinor: jsonSerialization['rentWealthMinor'] as int,
    );
  }

  int year;

  int buyWealthMinor;

  int rentWealthMinor;

  /// Returns a shallow copy of this [RentBuyPointView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  RentBuyPointView copyWith({
    int? year,
    int? buyWealthMinor,
    int? rentWealthMinor,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'RentBuyPointView',
      'year': year,
      'buyWealthMinor': buyWealthMinor,
      'rentWealthMinor': rentWealthMinor,
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'RentBuyPointView',
      'year': year,
      'buyWealthMinor': buyWealthMinor,
      'rentWealthMinor': rentWealthMinor,
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _RentBuyPointViewImpl extends RentBuyPointView {
  _RentBuyPointViewImpl({
    required int year,
    required int buyWealthMinor,
    required int rentWealthMinor,
  }) : super._(
         year: year,
         buyWealthMinor: buyWealthMinor,
         rentWealthMinor: rentWealthMinor,
       );

  /// Returns a shallow copy of this [RentBuyPointView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  RentBuyPointView copyWith({
    int? year,
    int? buyWealthMinor,
    int? rentWealthMinor,
  }) {
    return RentBuyPointView(
      year: year ?? this.year,
      buyWealthMinor: buyWealthMinor ?? this.buyWealthMinor,
      rentWealthMinor: rentWealthMinor ?? this.rentWealthMinor,
    );
  }
}
