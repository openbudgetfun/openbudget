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

import '../accounts/account_product.dart' as _i0dyy7xw;
import '../accounts/distance_unit.dart' as _iima5g3p;

/// What was agreed for one account: its product and the terms that product
/// has. Every term is optional; the app asks for the ones that matter to
/// the product. Amounts are positive magnitudes in account minor units.
/// Written only through `AccountTermsService`.
abstract class AccountTerms
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  AccountTerms._({
    this.id,
    required this.accountId,
    required this.product,
    this.lender,
    this.rateBps,
    this.promoRateBps,
    this.promoEndsOn,
    bool? deferredInterest,
    this.creditLimitMinor,
    this.minimumPercentBps,
    bool? minimumPlusInterest,
    this.minimumFloorMinor,
    this.paymentDay,
    this.statementDay,
    this.scheduledPaymentMinor,
    this.principalMinor,
    this.depositMinor,
    this.termMonths,
    this.firstPaymentOn,
    this.finalPaymentMinor,
    this.distanceUnit,
    this.annualDistance,
    this.excessDistanceMilliMinor,
    this.distanceAtStart,
    this.distanceNow,
    this.distanceNowOn,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : deferredInterest = deferredInterest ?? false,
       minimumPlusInterest = minimumPlusInterest ?? false,
       createdAt = createdAt ?? DateTime.now(),
       updatedAt = updatedAt ?? DateTime.now();

  factory AccountTerms({
    _isc.UuidValue? id,
    required _isc.UuidValue accountId,
    required _i0dyy7xw.AccountProduct product,
    String? lender,
    int? rateBps,
    int? promoRateBps,
    DateTime? promoEndsOn,
    bool? deferredInterest,
    int? creditLimitMinor,
    int? minimumPercentBps,
    bool? minimumPlusInterest,
    int? minimumFloorMinor,
    int? paymentDay,
    int? statementDay,
    int? scheduledPaymentMinor,
    int? principalMinor,
    int? depositMinor,
    int? termMonths,
    DateTime? firstPaymentOn,
    int? finalPaymentMinor,
    _iima5g3p.DistanceUnit? distanceUnit,
    int? annualDistance,
    int? excessDistanceMilliMinor,
    int? distanceAtStart,
    int? distanceNow,
    DateTime? distanceNowOn,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) = _AccountTermsImpl;

  factory AccountTerms.fromJson(Map<String, dynamic> jsonSerialization) {
    return AccountTerms(
      id: jsonSerialization['id'] == null
          ? null
          : _isc.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      accountId: _isc.UuidValueJsonExtension.fromJson(
        jsonSerialization['accountId'],
      ),
      product: _i0dyy7xw.AccountProduct.fromJson(
        (jsonSerialization['product'] as String),
      ),
      lender: jsonSerialization['lender'] as String?,
      rateBps: jsonSerialization['rateBps'] as int?,
      promoRateBps: jsonSerialization['promoRateBps'] as int?,
      promoEndsOn: jsonSerialization['promoEndsOn'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['promoEndsOn'],
            ),
      deferredInterest: jsonSerialization['deferredInterest'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(
              jsonSerialization['deferredInterest'],
            ),
      creditLimitMinor: jsonSerialization['creditLimitMinor'] as int?,
      minimumPercentBps: jsonSerialization['minimumPercentBps'] as int?,
      minimumPlusInterest: jsonSerialization['minimumPlusInterest'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(
              jsonSerialization['minimumPlusInterest'],
            ),
      minimumFloorMinor: jsonSerialization['minimumFloorMinor'] as int?,
      paymentDay: jsonSerialization['paymentDay'] as int?,
      statementDay: jsonSerialization['statementDay'] as int?,
      scheduledPaymentMinor: jsonSerialization['scheduledPaymentMinor'] as int?,
      principalMinor: jsonSerialization['principalMinor'] as int?,
      depositMinor: jsonSerialization['depositMinor'] as int?,
      termMonths: jsonSerialization['termMonths'] as int?,
      firstPaymentOn: jsonSerialization['firstPaymentOn'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['firstPaymentOn'],
            ),
      finalPaymentMinor: jsonSerialization['finalPaymentMinor'] as int?,
      distanceUnit: jsonSerialization['distanceUnit'] == null
          ? null
          : _iima5g3p.DistanceUnit.fromJson(
              (jsonSerialization['distanceUnit'] as String),
            ),
      annualDistance: jsonSerialization['annualDistance'] as int?,
      excessDistanceMilliMinor:
          jsonSerialization['excessDistanceMilliMinor'] as int?,
      distanceAtStart: jsonSerialization['distanceAtStart'] as int?,
      distanceNow: jsonSerialization['distanceNow'] as int?,
      distanceNowOn: jsonSerialization['distanceNowOn'] == null
          ? null
          : _isc.DateTimeJsonExtension.fromJson(
              jsonSerialization['distanceNowOn'],
            ),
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

  _isc.UuidValue accountId;

  _i0dyy7xw.AccountProduct product;

  /// The bank, lender, retailer or person.
  String? lender;

  /// Annual rate in basis points (24.9% is 2490): the APR on a debt or an
  /// overdraft, the AER on savings.
  int? rateBps;

  /// A promotional rate in basis points until promoEndsOn.
  int? promoRateBps;

  /// The last calendar day of the promotional rate, at UTC midnight.
  DateTime? promoEndsOn;

  /// Whether interest for the whole promotional period is charged back if
  /// anything is left when it ends.
  bool deferredInterest;

  /// The credit limit, or a current account's arranged overdraft, in
  /// account minor units.
  int? creditLimitMinor;

  /// A card's minimum payment: this share of the balance in basis points,
  int? minimumPercentBps;

  /// plus that month's interest when true,
  bool minimumPlusInterest;

  /// and never less than this, in account minor units.
  int? minimumFloorMinor;

  /// Day of the month payments are due (1 to 31; short months use their
  /// last day).
  int? paymentDay;

  /// Day of the month statements are drawn.
  int? statementDay;

  /// The regular monthly payment or instalment.
  int? scheduledPaymentMinor;

  /// The amount borrowed or financed, after any deposit.
  int? principalMinor;

  int? depositMinor;

  /// The agreement's length in monthly payments.
  int? termMonths;

  /// The date of the first monthly payment, at UTC midnight.
  DateTime? firstPaymentOn;

  /// A final, balloon or optional final payment, or an option-to-purchase
  /// fee, due after the last instalment.
  int? finalPaymentMinor;

  _iima5g3p.DistanceUnit? distanceUnit;

  /// Distance allowed a year.
  int? annualDistance;

  /// Charge per unit over the allowance, in thousandths of a minor unit
  /// (7.2p a mile is 7200).
  int? excessDistanceMilliMinor;

  /// The odometer when the agreement started.
  int? distanceAtStart;

  /// The latest odometer reading, and when it was read.
  int? distanceNow;

  DateTime? distanceNowOn;

  DateTime createdAt;

  DateTime updatedAt;

  /// Returns a shallow copy of this [AccountTerms]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  AccountTerms copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? accountId,
    _i0dyy7xw.AccountProduct? product,
    String? lender,
    int? rateBps,
    int? promoRateBps,
    DateTime? promoEndsOn = const _isc.$UndefinedDateTime(),
    bool? deferredInterest,
    int? creditLimitMinor,
    int? minimumPercentBps,
    bool? minimumPlusInterest,
    int? minimumFloorMinor,
    int? paymentDay,
    int? statementDay,
    int? scheduledPaymentMinor,
    int? principalMinor,
    int? depositMinor,
    int? termMonths,
    DateTime? firstPaymentOn = const _isc.$UndefinedDateTime(),
    int? finalPaymentMinor,
    _iima5g3p.DistanceUnit? distanceUnit,
    int? annualDistance,
    int? excessDistanceMilliMinor,
    int? distanceAtStart,
    int? distanceNow,
    DateTime? distanceNowOn = const _isc.$UndefinedDateTime(),
    DateTime? createdAt,
    DateTime? updatedAt,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'AccountTerms',
      if (id != null) 'id': id?.toJson(),
      'accountId': accountId.toJson(),
      'product': product.toJson(),
      if (lender != null) 'lender': lender,
      if (rateBps != null) 'rateBps': rateBps,
      if (promoRateBps != null) 'promoRateBps': promoRateBps,
      if (promoEndsOn != null) 'promoEndsOn': promoEndsOn?.toJson(),
      'deferredInterest': deferredInterest,
      if (creditLimitMinor != null) 'creditLimitMinor': creditLimitMinor,
      if (minimumPercentBps != null) 'minimumPercentBps': minimumPercentBps,
      'minimumPlusInterest': minimumPlusInterest,
      if (minimumFloorMinor != null) 'minimumFloorMinor': minimumFloorMinor,
      if (paymentDay != null) 'paymentDay': paymentDay,
      if (statementDay != null) 'statementDay': statementDay,
      if (scheduledPaymentMinor != null)
        'scheduledPaymentMinor': scheduledPaymentMinor,
      if (principalMinor != null) 'principalMinor': principalMinor,
      if (depositMinor != null) 'depositMinor': depositMinor,
      if (termMonths != null) 'termMonths': termMonths,
      if (firstPaymentOn != null) 'firstPaymentOn': firstPaymentOn?.toJson(),
      if (finalPaymentMinor != null) 'finalPaymentMinor': finalPaymentMinor,
      if (distanceUnit != null) 'distanceUnit': distanceUnit?.toJson(),
      if (annualDistance != null) 'annualDistance': annualDistance,
      if (excessDistanceMilliMinor != null)
        'excessDistanceMilliMinor': excessDistanceMilliMinor,
      if (distanceAtStart != null) 'distanceAtStart': distanceAtStart,
      if (distanceNow != null) 'distanceNow': distanceNow,
      if (distanceNowOn != null) 'distanceNowOn': distanceNowOn?.toJson(),
      'createdAt': createdAt.toJson(),
      'updatedAt': updatedAt.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'AccountTerms',
      if (id != null) 'id': id?.toJson(),
      'accountId': accountId.toJson(),
      'product': product.toJson(),
      if (lender != null) 'lender': lender,
      if (rateBps != null) 'rateBps': rateBps,
      if (promoRateBps != null) 'promoRateBps': promoRateBps,
      if (promoEndsOn != null) 'promoEndsOn': promoEndsOn?.toJson(),
      'deferredInterest': deferredInterest,
      if (creditLimitMinor != null) 'creditLimitMinor': creditLimitMinor,
      if (minimumPercentBps != null) 'minimumPercentBps': minimumPercentBps,
      'minimumPlusInterest': minimumPlusInterest,
      if (minimumFloorMinor != null) 'minimumFloorMinor': minimumFloorMinor,
      if (paymentDay != null) 'paymentDay': paymentDay,
      if (statementDay != null) 'statementDay': statementDay,
      if (scheduledPaymentMinor != null)
        'scheduledPaymentMinor': scheduledPaymentMinor,
      if (principalMinor != null) 'principalMinor': principalMinor,
      if (depositMinor != null) 'depositMinor': depositMinor,
      if (termMonths != null) 'termMonths': termMonths,
      if (firstPaymentOn != null) 'firstPaymentOn': firstPaymentOn?.toJson(),
      if (finalPaymentMinor != null) 'finalPaymentMinor': finalPaymentMinor,
      if (distanceUnit != null) 'distanceUnit': distanceUnit?.toJson(),
      if (annualDistance != null) 'annualDistance': annualDistance,
      if (excessDistanceMilliMinor != null)
        'excessDistanceMilliMinor': excessDistanceMilliMinor,
      if (distanceAtStart != null) 'distanceAtStart': distanceAtStart,
      if (distanceNow != null) 'distanceNow': distanceNow,
      if (distanceNowOn != null) 'distanceNowOn': distanceNowOn?.toJson(),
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

class _AccountTermsImpl extends AccountTerms {
  _AccountTermsImpl({
    _isc.UuidValue? id,
    required _isc.UuidValue accountId,
    required _i0dyy7xw.AccountProduct product,
    String? lender,
    int? rateBps,
    int? promoRateBps,
    DateTime? promoEndsOn,
    bool? deferredInterest,
    int? creditLimitMinor,
    int? minimumPercentBps,
    bool? minimumPlusInterest,
    int? minimumFloorMinor,
    int? paymentDay,
    int? statementDay,
    int? scheduledPaymentMinor,
    int? principalMinor,
    int? depositMinor,
    int? termMonths,
    DateTime? firstPaymentOn,
    int? finalPaymentMinor,
    _iima5g3p.DistanceUnit? distanceUnit,
    int? annualDistance,
    int? excessDistanceMilliMinor,
    int? distanceAtStart,
    int? distanceNow,
    DateTime? distanceNowOn,
    DateTime? createdAt,
    DateTime? updatedAt,
  }) : super._(
         id: id,
         accountId: accountId,
         product: product,
         lender: lender,
         rateBps: rateBps,
         promoRateBps: promoRateBps,
         promoEndsOn: promoEndsOn,
         deferredInterest: deferredInterest,
         creditLimitMinor: creditLimitMinor,
         minimumPercentBps: minimumPercentBps,
         minimumPlusInterest: minimumPlusInterest,
         minimumFloorMinor: minimumFloorMinor,
         paymentDay: paymentDay,
         statementDay: statementDay,
         scheduledPaymentMinor: scheduledPaymentMinor,
         principalMinor: principalMinor,
         depositMinor: depositMinor,
         termMonths: termMonths,
         firstPaymentOn: firstPaymentOn,
         finalPaymentMinor: finalPaymentMinor,
         distanceUnit: distanceUnit,
         annualDistance: annualDistance,
         excessDistanceMilliMinor: excessDistanceMilliMinor,
         distanceAtStart: distanceAtStart,
         distanceNow: distanceNow,
         distanceNowOn: distanceNowOn,
         createdAt: createdAt,
         updatedAt: updatedAt,
       );

  /// Returns a shallow copy of this [AccountTerms]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  AccountTerms copyWith({
    _isc.UuidValue? id = const _isc.$UndefinedUuidValue(),
    _isc.UuidValue? accountId,
    _i0dyy7xw.AccountProduct? product,
    Object? lender = _Undefined,
    Object? rateBps = _Undefined,
    Object? promoRateBps = _Undefined,
    DateTime? promoEndsOn = const _isc.$UndefinedDateTime(),
    bool? deferredInterest,
    Object? creditLimitMinor = _Undefined,
    Object? minimumPercentBps = _Undefined,
    bool? minimumPlusInterest,
    Object? minimumFloorMinor = _Undefined,
    Object? paymentDay = _Undefined,
    Object? statementDay = _Undefined,
    Object? scheduledPaymentMinor = _Undefined,
    Object? principalMinor = _Undefined,
    Object? depositMinor = _Undefined,
    Object? termMonths = _Undefined,
    DateTime? firstPaymentOn = const _isc.$UndefinedDateTime(),
    Object? finalPaymentMinor = _Undefined,
    Object? distanceUnit = _Undefined,
    Object? annualDistance = _Undefined,
    Object? excessDistanceMilliMinor = _Undefined,
    Object? distanceAtStart = _Undefined,
    Object? distanceNow = _Undefined,
    DateTime? distanceNowOn = const _isc.$UndefinedDateTime(),
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return AccountTerms(
      id: id is _isc.UndefinedSentinel ? this.id : id,
      accountId: accountId ?? this.accountId,
      product: product ?? this.product,
      lender: lender is String? ? lender : this.lender,
      rateBps: rateBps is int? ? rateBps : this.rateBps,
      promoRateBps: promoRateBps is int? ? promoRateBps : this.promoRateBps,
      promoEndsOn: promoEndsOn is _isc.UndefinedSentinel
          ? this.promoEndsOn
          : promoEndsOn,
      deferredInterest: deferredInterest ?? this.deferredInterest,
      creditLimitMinor: creditLimitMinor is int?
          ? creditLimitMinor
          : this.creditLimitMinor,
      minimumPercentBps: minimumPercentBps is int?
          ? minimumPercentBps
          : this.minimumPercentBps,
      minimumPlusInterest: minimumPlusInterest ?? this.minimumPlusInterest,
      minimumFloorMinor: minimumFloorMinor is int?
          ? minimumFloorMinor
          : this.minimumFloorMinor,
      paymentDay: paymentDay is int? ? paymentDay : this.paymentDay,
      statementDay: statementDay is int? ? statementDay : this.statementDay,
      scheduledPaymentMinor: scheduledPaymentMinor is int?
          ? scheduledPaymentMinor
          : this.scheduledPaymentMinor,
      principalMinor: principalMinor is int?
          ? principalMinor
          : this.principalMinor,
      depositMinor: depositMinor is int? ? depositMinor : this.depositMinor,
      termMonths: termMonths is int? ? termMonths : this.termMonths,
      firstPaymentOn: firstPaymentOn is _isc.UndefinedSentinel
          ? this.firstPaymentOn
          : firstPaymentOn,
      finalPaymentMinor: finalPaymentMinor is int?
          ? finalPaymentMinor
          : this.finalPaymentMinor,
      distanceUnit: distanceUnit is _iima5g3p.DistanceUnit?
          ? distanceUnit
          : this.distanceUnit,
      annualDistance: annualDistance is int?
          ? annualDistance
          : this.annualDistance,
      excessDistanceMilliMinor: excessDistanceMilliMinor is int?
          ? excessDistanceMilliMinor
          : this.excessDistanceMilliMinor,
      distanceAtStart: distanceAtStart is int?
          ? distanceAtStart
          : this.distanceAtStart,
      distanceNow: distanceNow is int? ? distanceNow : this.distanceNow,
      distanceNowOn: distanceNowOn is _isc.UndefinedSentinel
          ? this.distanceNowOn
          : distanceNowOn,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}
