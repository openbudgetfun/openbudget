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

import '../purchase/home_buyer_kind.dart' as _i2knn6vd;
import '../purchase/mortgage_repayment.dart' as _ib38hqh2;

/// A home and mortgage to plan. Amounts are in the entity's base currency
/// minor units; rates in basis points. Optional figures fall back to the
/// ledger (cash, income, spending) or to typical market rates.
abstract class HomePlanRequest
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  HomePlanRequest._({
    required this.priceMinor,
    required this.depositMinor,
    required this.termMonths,
    this.initialRateBps,
    required this.initialMonths,
    this.reversionRateBps,
    required this.repayment,
    this.interestOnlyMinor,
    this.productFeeMinor,
    this.feeAddedToLoan,
    this.monthlyOverpaymentMinor,
    required this.buyerType,
    this.taxRegion,
    this.marketRegion,
    this.growthBps,
    this.legalFeesMinor,
    this.surveyMinor,
    this.brokerFeeMinor,
    this.movingMinor,
    this.monthlyRunningCostsMinor,
    this.monthlyRentMinor,
    this.cashMinor,
    this.monthlyTakeHomeMinor,
    this.grossAnnualIncomeMinor,
    this.months,
    this.essentialEnvelopeIds,
    this.flexibleEnvelopeIds,
  });

  factory HomePlanRequest({
    required int priceMinor,
    required int depositMinor,
    required int termMonths,
    int? initialRateBps,
    required int initialMonths,
    int? reversionRateBps,
    required _ib38hqh2.MortgageRepayment repayment,
    int? interestOnlyMinor,
    int? productFeeMinor,
    bool? feeAddedToLoan,
    int? monthlyOverpaymentMinor,
    required _i2knn6vd.HomeBuyerType buyerType,
    String? taxRegion,
    String? marketRegion,
    int? growthBps,
    int? legalFeesMinor,
    int? surveyMinor,
    int? brokerFeeMinor,
    int? movingMinor,
    int? monthlyRunningCostsMinor,
    int? monthlyRentMinor,
    int? cashMinor,
    int? monthlyTakeHomeMinor,
    int? grossAnnualIncomeMinor,
    int? months,
    List<_isc.UuidValue>? essentialEnvelopeIds,
    List<_isc.UuidValue>? flexibleEnvelopeIds,
  }) = _HomePlanRequestImpl;

  factory HomePlanRequest.fromJson(Map<String, dynamic> jsonSerialization) {
    return HomePlanRequest(
      priceMinor: jsonSerialization['priceMinor'] as int,
      depositMinor: jsonSerialization['depositMinor'] as int,
      termMonths: jsonSerialization['termMonths'] as int,
      initialRateBps: jsonSerialization['initialRateBps'] as int?,
      initialMonths: jsonSerialization['initialMonths'] as int,
      reversionRateBps: jsonSerialization['reversionRateBps'] as int?,
      repayment: _ib38hqh2.MortgageRepayment.fromJson(
        (jsonSerialization['repayment'] as String),
      ),
      interestOnlyMinor: jsonSerialization['interestOnlyMinor'] as int?,
      productFeeMinor: jsonSerialization['productFeeMinor'] as int?,
      feeAddedToLoan: jsonSerialization['feeAddedToLoan'] == null
          ? null
          : _isc.BoolJsonExtension.fromJson(
              jsonSerialization['feeAddedToLoan'],
            ),
      monthlyOverpaymentMinor:
          jsonSerialization['monthlyOverpaymentMinor'] as int?,
      buyerType: _i2knn6vd.HomeBuyerType.fromJson(
        (jsonSerialization['buyerType'] as String),
      ),
      taxRegion: jsonSerialization['taxRegion'] as String?,
      marketRegion: jsonSerialization['marketRegion'] as String?,
      growthBps: jsonSerialization['growthBps'] as int?,
      legalFeesMinor: jsonSerialization['legalFeesMinor'] as int?,
      surveyMinor: jsonSerialization['surveyMinor'] as int?,
      brokerFeeMinor: jsonSerialization['brokerFeeMinor'] as int?,
      movingMinor: jsonSerialization['movingMinor'] as int?,
      monthlyRunningCostsMinor:
          jsonSerialization['monthlyRunningCostsMinor'] as int?,
      monthlyRentMinor: jsonSerialization['monthlyRentMinor'] as int?,
      cashMinor: jsonSerialization['cashMinor'] as int?,
      monthlyTakeHomeMinor: jsonSerialization['monthlyTakeHomeMinor'] as int?,
      grossAnnualIncomeMinor:
          jsonSerialization['grossAnnualIncomeMinor'] as int?,
      months: jsonSerialization['months'] as int?,
      essentialEnvelopeIds: jsonSerialization['essentialEnvelopeIds'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<List<_isc.UuidValue>>(
              jsonSerialization['essentialEnvelopeIds'],
            ),
      flexibleEnvelopeIds: jsonSerialization['flexibleEnvelopeIds'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<List<_isc.UuidValue>>(
              jsonSerialization['flexibleEnvelopeIds'],
            ),
    );
  }

  int priceMinor;

  int depositMinor;

  int termMonths;

  /// The deal's rate. Null uses the typical rate for the deposit band.
  int? initialRateBps;

  /// How long the deal lasts, such as 24 or 60.
  int initialMonths;

  /// The rate after the deal. Null uses the initial rate plus 1.5 points.
  int? reversionRateBps;

  _ib38hqh2.MortgageRepayment repayment;

  int? interestOnlyMinor;

  int? productFeeMinor;

  bool? feeAddedToLoan;

  int? monthlyOverpaymentMinor;

  _i2knn6vd.HomeBuyerType buyerType;

  /// ISO 3166-2 region for property tax, such as GB-ENG. Null skips the tax.
  String? taxRegion;

  /// UK HPI region slug for the market trend, such as north-west or
  /// manchester. Null skips the trend.
  String? marketRegion;

  /// Yearly growth to assume instead of the market trend.
  int? growthBps;

  int? legalFeesMinor;

  int? surveyMinor;

  int? brokerFeeMinor;

  int? movingMinor;

  /// Council tax, insurance, service charge and upkeep a month. Null uses
  /// 1% of the price a year for upkeep only.
  int? monthlyRunningCostsMinor;

  /// Rent paid now. Null reads it from envelopes named like rent.
  int? monthlyRentMinor;

  /// Overrides for what the ledger says.
  int? cashMinor;

  int? monthlyTakeHomeMinor;

  int? grossAnnualIncomeMinor;

  /// Months to project, 12 to 120. Null is 60.
  int? months;

  /// Envelope ids to treat as essential or flexible, over the name guess.
  List<_isc.UuidValue>? essentialEnvelopeIds;

  List<_isc.UuidValue>? flexibleEnvelopeIds;

  /// Returns a shallow copy of this [HomePlanRequest]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  HomePlanRequest copyWith({
    int? priceMinor,
    int? depositMinor,
    int? termMonths,
    int? initialRateBps,
    int? initialMonths,
    int? reversionRateBps,
    _ib38hqh2.MortgageRepayment? repayment,
    int? interestOnlyMinor,
    int? productFeeMinor,
    bool? feeAddedToLoan,
    int? monthlyOverpaymentMinor,
    _i2knn6vd.HomeBuyerType? buyerType,
    String? taxRegion,
    String? marketRegion,
    int? growthBps,
    int? legalFeesMinor,
    int? surveyMinor,
    int? brokerFeeMinor,
    int? movingMinor,
    int? monthlyRunningCostsMinor,
    int? monthlyRentMinor,
    int? cashMinor,
    int? monthlyTakeHomeMinor,
    int? grossAnnualIncomeMinor,
    int? months,
    List<_isc.UuidValue>? essentialEnvelopeIds =
        const _isc.$UndefinedList<_isc.UuidValue>(),
    List<_isc.UuidValue>? flexibleEnvelopeIds =
        const _isc.$UndefinedList<_isc.UuidValue>(),
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'HomePlanRequest',
      'priceMinor': priceMinor,
      'depositMinor': depositMinor,
      'termMonths': termMonths,
      if (initialRateBps != null) 'initialRateBps': initialRateBps,
      'initialMonths': initialMonths,
      if (reversionRateBps != null) 'reversionRateBps': reversionRateBps,
      'repayment': repayment.toJson(),
      if (interestOnlyMinor != null) 'interestOnlyMinor': interestOnlyMinor,
      if (productFeeMinor != null) 'productFeeMinor': productFeeMinor,
      if (feeAddedToLoan != null) 'feeAddedToLoan': feeAddedToLoan,
      if (monthlyOverpaymentMinor != null)
        'monthlyOverpaymentMinor': monthlyOverpaymentMinor,
      'buyerType': buyerType.toJson(),
      if (taxRegion != null) 'taxRegion': taxRegion,
      if (marketRegion != null) 'marketRegion': marketRegion,
      if (growthBps != null) 'growthBps': growthBps,
      if (legalFeesMinor != null) 'legalFeesMinor': legalFeesMinor,
      if (surveyMinor != null) 'surveyMinor': surveyMinor,
      if (brokerFeeMinor != null) 'brokerFeeMinor': brokerFeeMinor,
      if (movingMinor != null) 'movingMinor': movingMinor,
      if (monthlyRunningCostsMinor != null)
        'monthlyRunningCostsMinor': monthlyRunningCostsMinor,
      if (monthlyRentMinor != null) 'monthlyRentMinor': monthlyRentMinor,
      if (cashMinor != null) 'cashMinor': cashMinor,
      if (monthlyTakeHomeMinor != null)
        'monthlyTakeHomeMinor': monthlyTakeHomeMinor,
      if (grossAnnualIncomeMinor != null)
        'grossAnnualIncomeMinor': grossAnnualIncomeMinor,
      if (months != null) 'months': months,
      if (essentialEnvelopeIds != null)
        'essentialEnvelopeIds': essentialEnvelopeIds?.toJson(
          valueToJson: (v) => v.toJson(),
        ),
      if (flexibleEnvelopeIds != null)
        'flexibleEnvelopeIds': flexibleEnvelopeIds?.toJson(
          valueToJson: (v) => v.toJson(),
        ),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'HomePlanRequest',
      'priceMinor': priceMinor,
      'depositMinor': depositMinor,
      'termMonths': termMonths,
      if (initialRateBps != null) 'initialRateBps': initialRateBps,
      'initialMonths': initialMonths,
      if (reversionRateBps != null) 'reversionRateBps': reversionRateBps,
      'repayment': repayment.toJson(),
      if (interestOnlyMinor != null) 'interestOnlyMinor': interestOnlyMinor,
      if (productFeeMinor != null) 'productFeeMinor': productFeeMinor,
      if (feeAddedToLoan != null) 'feeAddedToLoan': feeAddedToLoan,
      if (monthlyOverpaymentMinor != null)
        'monthlyOverpaymentMinor': monthlyOverpaymentMinor,
      'buyerType': buyerType.toJson(),
      if (taxRegion != null) 'taxRegion': taxRegion,
      if (marketRegion != null) 'marketRegion': marketRegion,
      if (growthBps != null) 'growthBps': growthBps,
      if (legalFeesMinor != null) 'legalFeesMinor': legalFeesMinor,
      if (surveyMinor != null) 'surveyMinor': surveyMinor,
      if (brokerFeeMinor != null) 'brokerFeeMinor': brokerFeeMinor,
      if (movingMinor != null) 'movingMinor': movingMinor,
      if (monthlyRunningCostsMinor != null)
        'monthlyRunningCostsMinor': monthlyRunningCostsMinor,
      if (monthlyRentMinor != null) 'monthlyRentMinor': monthlyRentMinor,
      if (cashMinor != null) 'cashMinor': cashMinor,
      if (monthlyTakeHomeMinor != null)
        'monthlyTakeHomeMinor': monthlyTakeHomeMinor,
      if (grossAnnualIncomeMinor != null)
        'grossAnnualIncomeMinor': grossAnnualIncomeMinor,
      if (months != null) 'months': months,
      if (essentialEnvelopeIds != null)
        'essentialEnvelopeIds': essentialEnvelopeIds?.toJson(
          valueToJson: (v) => v.toJson(),
        ),
      if (flexibleEnvelopeIds != null)
        'flexibleEnvelopeIds': flexibleEnvelopeIds?.toJson(
          valueToJson: (v) => v.toJson(),
        ),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _HomePlanRequestImpl extends HomePlanRequest {
  _HomePlanRequestImpl({
    required int priceMinor,
    required int depositMinor,
    required int termMonths,
    int? initialRateBps,
    required int initialMonths,
    int? reversionRateBps,
    required _ib38hqh2.MortgageRepayment repayment,
    int? interestOnlyMinor,
    int? productFeeMinor,
    bool? feeAddedToLoan,
    int? monthlyOverpaymentMinor,
    required _i2knn6vd.HomeBuyerType buyerType,
    String? taxRegion,
    String? marketRegion,
    int? growthBps,
    int? legalFeesMinor,
    int? surveyMinor,
    int? brokerFeeMinor,
    int? movingMinor,
    int? monthlyRunningCostsMinor,
    int? monthlyRentMinor,
    int? cashMinor,
    int? monthlyTakeHomeMinor,
    int? grossAnnualIncomeMinor,
    int? months,
    List<_isc.UuidValue>? essentialEnvelopeIds,
    List<_isc.UuidValue>? flexibleEnvelopeIds,
  }) : super._(
         priceMinor: priceMinor,
         depositMinor: depositMinor,
         termMonths: termMonths,
         initialRateBps: initialRateBps,
         initialMonths: initialMonths,
         reversionRateBps: reversionRateBps,
         repayment: repayment,
         interestOnlyMinor: interestOnlyMinor,
         productFeeMinor: productFeeMinor,
         feeAddedToLoan: feeAddedToLoan,
         monthlyOverpaymentMinor: monthlyOverpaymentMinor,
         buyerType: buyerType,
         taxRegion: taxRegion,
         marketRegion: marketRegion,
         growthBps: growthBps,
         legalFeesMinor: legalFeesMinor,
         surveyMinor: surveyMinor,
         brokerFeeMinor: brokerFeeMinor,
         movingMinor: movingMinor,
         monthlyRunningCostsMinor: monthlyRunningCostsMinor,
         monthlyRentMinor: monthlyRentMinor,
         cashMinor: cashMinor,
         monthlyTakeHomeMinor: monthlyTakeHomeMinor,
         grossAnnualIncomeMinor: grossAnnualIncomeMinor,
         months: months,
         essentialEnvelopeIds: essentialEnvelopeIds,
         flexibleEnvelopeIds: flexibleEnvelopeIds,
       );

  /// Returns a shallow copy of this [HomePlanRequest]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  HomePlanRequest copyWith({
    int? priceMinor,
    int? depositMinor,
    int? termMonths,
    Object? initialRateBps = _Undefined,
    int? initialMonths,
    Object? reversionRateBps = _Undefined,
    _ib38hqh2.MortgageRepayment? repayment,
    Object? interestOnlyMinor = _Undefined,
    Object? productFeeMinor = _Undefined,
    Object? feeAddedToLoan = _Undefined,
    Object? monthlyOverpaymentMinor = _Undefined,
    _i2knn6vd.HomeBuyerType? buyerType,
    Object? taxRegion = _Undefined,
    Object? marketRegion = _Undefined,
    Object? growthBps = _Undefined,
    Object? legalFeesMinor = _Undefined,
    Object? surveyMinor = _Undefined,
    Object? brokerFeeMinor = _Undefined,
    Object? movingMinor = _Undefined,
    Object? monthlyRunningCostsMinor = _Undefined,
    Object? monthlyRentMinor = _Undefined,
    Object? cashMinor = _Undefined,
    Object? monthlyTakeHomeMinor = _Undefined,
    Object? grossAnnualIncomeMinor = _Undefined,
    Object? months = _Undefined,
    List<_isc.UuidValue>? essentialEnvelopeIds =
        const _isc.$UndefinedList<_isc.UuidValue>(),
    List<_isc.UuidValue>? flexibleEnvelopeIds =
        const _isc.$UndefinedList<_isc.UuidValue>(),
  }) {
    return HomePlanRequest(
      priceMinor: priceMinor ?? this.priceMinor,
      depositMinor: depositMinor ?? this.depositMinor,
      termMonths: termMonths ?? this.termMonths,
      initialRateBps: initialRateBps is int?
          ? initialRateBps
          : this.initialRateBps,
      initialMonths: initialMonths ?? this.initialMonths,
      reversionRateBps: reversionRateBps is int?
          ? reversionRateBps
          : this.reversionRateBps,
      repayment: repayment ?? this.repayment,
      interestOnlyMinor: interestOnlyMinor is int?
          ? interestOnlyMinor
          : this.interestOnlyMinor,
      productFeeMinor: productFeeMinor is int?
          ? productFeeMinor
          : this.productFeeMinor,
      feeAddedToLoan: feeAddedToLoan is bool?
          ? feeAddedToLoan
          : this.feeAddedToLoan,
      monthlyOverpaymentMinor: monthlyOverpaymentMinor is int?
          ? monthlyOverpaymentMinor
          : this.monthlyOverpaymentMinor,
      buyerType: buyerType ?? this.buyerType,
      taxRegion: taxRegion is String? ? taxRegion : this.taxRegion,
      marketRegion: marketRegion is String? ? marketRegion : this.marketRegion,
      growthBps: growthBps is int? ? growthBps : this.growthBps,
      legalFeesMinor: legalFeesMinor is int?
          ? legalFeesMinor
          : this.legalFeesMinor,
      surveyMinor: surveyMinor is int? ? surveyMinor : this.surveyMinor,
      brokerFeeMinor: brokerFeeMinor is int?
          ? brokerFeeMinor
          : this.brokerFeeMinor,
      movingMinor: movingMinor is int? ? movingMinor : this.movingMinor,
      monthlyRunningCostsMinor: monthlyRunningCostsMinor is int?
          ? monthlyRunningCostsMinor
          : this.monthlyRunningCostsMinor,
      monthlyRentMinor: monthlyRentMinor is int?
          ? monthlyRentMinor
          : this.monthlyRentMinor,
      cashMinor: cashMinor is int? ? cashMinor : this.cashMinor,
      monthlyTakeHomeMinor: monthlyTakeHomeMinor is int?
          ? monthlyTakeHomeMinor
          : this.monthlyTakeHomeMinor,
      grossAnnualIncomeMinor: grossAnnualIncomeMinor is int?
          ? grossAnnualIncomeMinor
          : this.grossAnnualIncomeMinor,
      months: months is int? ? months : this.months,
      essentialEnvelopeIds: essentialEnvelopeIds is _isc.UndefinedSentinel
          ? this.essentialEnvelopeIds?.map((e0) => e0).toList()
          : essentialEnvelopeIds,
      flexibleEnvelopeIds: flexibleEnvelopeIds is _isc.UndefinedSentinel
          ? this.flexibleEnvelopeIds?.map((e0) => e0).toList()
          : flexibleEnvelopeIds,
    );
  }
}
