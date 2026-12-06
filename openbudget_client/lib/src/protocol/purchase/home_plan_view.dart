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

import '../purchase/growth_case_view.dart' as _isk4fcou;
import '../purchase/house_price_trend_view.dart' as _iv071s53;
import '../purchase/plan_check_view.dart' as _il6ftway;
import '../purchase/plan_source_view.dart' as _iv6h20lw;
import '../purchase/purchase_what_if_view.dart' as _ijk66c2x;
import '../purchase/rent_buy_point_view.dart' as _ies4x88e;

/// A planned home and mortgage, side by side with today.
abstract class HomePlanView
    implements _isc.SerializableModel, _isc.ProtocolSerialization {
  HomePlanView._({
    required this.currencyCode,
    required this.loanMinor,
    required this.ltvBps,
    this.ltvBandBps,
    this.depositForLowerBandMinor,
    required this.initialRateBps,
    required this.rateIsTypical,
    required this.reversionRateBps,
    required this.initialPaymentMinor,
    this.reversionPaymentMinor,
    required this.interestOnlyPaymentMinor,
    required this.totalInterestMinor,
    required this.balanceAtEndMinor,
    this.monthsToOwn,
    this.propertyTaxMinor,
    this.propertyTaxRuleId,
    required this.buyingCostsMinor,
    required this.upfrontCashMinor,
    required this.monthlyOwningMinor,
    required this.stressedPaymentMinor,
    this.loanToIncomeHundredths,
    required this.checks,
    this.monthsUntilCashReady,
    required this.growthCases,
    required this.rentVsBuy,
    this.marketTrend,
    required this.whatIf,
    required this.assumptions,
    required this.sources,
    required this.signposts,
    required this.disclaimerKey,
    required this.rulesVerifiedOn,
  });

  factory HomePlanView({
    required String currencyCode,
    required int loanMinor,
    required int ltvBps,
    int? ltvBandBps,
    int? depositForLowerBandMinor,
    required int initialRateBps,
    required bool rateIsTypical,
    required int reversionRateBps,
    required int initialPaymentMinor,
    int? reversionPaymentMinor,
    required int interestOnlyPaymentMinor,
    required int totalInterestMinor,
    required int balanceAtEndMinor,
    int? monthsToOwn,
    int? propertyTaxMinor,
    String? propertyTaxRuleId,
    required int buyingCostsMinor,
    required int upfrontCashMinor,
    required int monthlyOwningMinor,
    required int stressedPaymentMinor,
    int? loanToIncomeHundredths,
    required List<_il6ftway.PlanCheckView> checks,
    int? monthsUntilCashReady,
    required List<_isk4fcou.GrowthCaseView> growthCases,
    required List<_ies4x88e.RentBuyPointView> rentVsBuy,
    _iv071s53.HousePriceTrendView? marketTrend,
    required _ijk66c2x.PurchaseWhatIfView whatIf,
    required List<String> assumptions,
    required List<_iv6h20lw.PlanSourceView> sources,
    required List<_iv6h20lw.PlanSourceView> signposts,
    required String disclaimerKey,
    required DateTime rulesVerifiedOn,
  }) = _HomePlanViewImpl;

  factory HomePlanView.fromJson(Map<String, dynamic> jsonSerialization) {
    return HomePlanView(
      currencyCode: jsonSerialization['currencyCode'] as String,
      loanMinor: jsonSerialization['loanMinor'] as int,
      ltvBps: jsonSerialization['ltvBps'] as int,
      ltvBandBps: jsonSerialization['ltvBandBps'] as int?,
      depositForLowerBandMinor:
          jsonSerialization['depositForLowerBandMinor'] as int?,
      initialRateBps: jsonSerialization['initialRateBps'] as int,
      rateIsTypical: _isc.BoolJsonExtension.fromJson(
        jsonSerialization['rateIsTypical'],
      ),
      reversionRateBps: jsonSerialization['reversionRateBps'] as int,
      initialPaymentMinor: jsonSerialization['initialPaymentMinor'] as int,
      reversionPaymentMinor: jsonSerialization['reversionPaymentMinor'] as int?,
      interestOnlyPaymentMinor:
          jsonSerialization['interestOnlyPaymentMinor'] as int,
      totalInterestMinor: jsonSerialization['totalInterestMinor'] as int,
      balanceAtEndMinor: jsonSerialization['balanceAtEndMinor'] as int,
      monthsToOwn: jsonSerialization['monthsToOwn'] as int?,
      propertyTaxMinor: jsonSerialization['propertyTaxMinor'] as int?,
      propertyTaxRuleId: jsonSerialization['propertyTaxRuleId'] as String?,
      buyingCostsMinor: jsonSerialization['buyingCostsMinor'] as int,
      upfrontCashMinor: jsonSerialization['upfrontCashMinor'] as int,
      monthlyOwningMinor: jsonSerialization['monthlyOwningMinor'] as int,
      stressedPaymentMinor: jsonSerialization['stressedPaymentMinor'] as int,
      loanToIncomeHundredths:
          jsonSerialization['loanToIncomeHundredths'] as int?,
      checks: _irkl4crj.Protocol().deserialize<List<_il6ftway.PlanCheckView>>(
        jsonSerialization['checks'],
      ),
      monthsUntilCashReady: jsonSerialization['monthsUntilCashReady'] as int?,
      growthCases: _irkl4crj.Protocol()
          .deserialize<List<_isk4fcou.GrowthCaseView>>(
            jsonSerialization['growthCases'],
          ),
      rentVsBuy: _irkl4crj.Protocol()
          .deserialize<List<_ies4x88e.RentBuyPointView>>(
            jsonSerialization['rentVsBuy'],
          ),
      marketTrend: jsonSerialization['marketTrend'] == null
          ? null
          : _irkl4crj.Protocol().deserialize<_iv071s53.HousePriceTrendView>(
              jsonSerialization['marketTrend'],
            ),
      whatIf: _irkl4crj.Protocol().deserialize<_ijk66c2x.PurchaseWhatIfView>(
        jsonSerialization['whatIf'],
      ),
      assumptions: _irkl4crj.Protocol().deserialize<List<String>>(
        jsonSerialization['assumptions'],
      ),
      sources: _irkl4crj.Protocol().deserialize<List<_iv6h20lw.PlanSourceView>>(
        jsonSerialization['sources'],
      ),
      signposts: _irkl4crj.Protocol()
          .deserialize<List<_iv6h20lw.PlanSourceView>>(
            jsonSerialization['signposts'],
          ),
      disclaimerKey: jsonSerialization['disclaimerKey'] as String,
      rulesVerifiedOn: _isc.DateTimeJsonExtension.fromJson(
        jsonSerialization['rulesVerifiedOn'],
      ),
    );
  }

  String currencyCode;

  int loanMinor;

  int ltvBps;

  int? ltvBandBps;

  int? depositForLowerBandMinor;

  int initialRateBps;

  /// True when the rate came from market averages, not a quote.
  bool rateIsTypical;

  int reversionRateBps;

  int initialPaymentMinor;

  int? reversionPaymentMinor;

  int interestOnlyPaymentMinor;

  int totalInterestMinor;

  int balanceAtEndMinor;

  /// Null when capital is still owed at the end of the term.
  int? monthsToOwn;

  int? propertyTaxMinor;

  String? propertyTaxRuleId;

  int buyingCostsMinor;

  int upfrontCashMinor;

  int monthlyOwningMinor;

  int stressedPaymentMinor;

  int? loanToIncomeHundredths;

  List<_il6ftway.PlanCheckView> checks;

  int? monthsUntilCashReady;

  List<_isk4fcou.GrowthCaseView> growthCases;

  List<_ies4x88e.RentBuyPointView> rentVsBuy;

  _iv071s53.HousePriceTrendView? marketTrend;

  _ijk66c2x.PurchaseWhatIfView whatIf;

  List<String> assumptions;

  List<_iv6h20lw.PlanSourceView> sources;

  List<_iv6h20lw.PlanSourceView> signposts;

  String disclaimerKey;

  DateTime rulesVerifiedOn;

  /// Returns a shallow copy of this [HomePlanView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  HomePlanView copyWith({
    String? currencyCode,
    int? loanMinor,
    int? ltvBps,
    int? ltvBandBps,
    int? depositForLowerBandMinor,
    int? initialRateBps,
    bool? rateIsTypical,
    int? reversionRateBps,
    int? initialPaymentMinor,
    int? reversionPaymentMinor,
    int? interestOnlyPaymentMinor,
    int? totalInterestMinor,
    int? balanceAtEndMinor,
    int? monthsToOwn,
    int? propertyTaxMinor,
    String? propertyTaxRuleId,
    int? buyingCostsMinor,
    int? upfrontCashMinor,
    int? monthlyOwningMinor,
    int? stressedPaymentMinor,
    int? loanToIncomeHundredths,
    List<_il6ftway.PlanCheckView>? checks,
    int? monthsUntilCashReady,
    List<_isk4fcou.GrowthCaseView>? growthCases,
    List<_ies4x88e.RentBuyPointView>? rentVsBuy,
    _iv071s53.HousePriceTrendView? marketTrend =
        const _UndefinedHomePlanView$marketTrend(),
    _ijk66c2x.PurchaseWhatIfView? whatIf,
    List<String>? assumptions,
    List<_iv6h20lw.PlanSourceView>? sources,
    List<_iv6h20lw.PlanSourceView>? signposts,
    String? disclaimerKey,
    DateTime? rulesVerifiedOn,
  });
  @override
  Map<String, dynamic> toJson() {
    return {
      '__className__': 'HomePlanView',
      'currencyCode': currencyCode,
      'loanMinor': loanMinor,
      'ltvBps': ltvBps,
      if (ltvBandBps != null) 'ltvBandBps': ltvBandBps,
      if (depositForLowerBandMinor != null)
        'depositForLowerBandMinor': depositForLowerBandMinor,
      'initialRateBps': initialRateBps,
      'rateIsTypical': rateIsTypical,
      'reversionRateBps': reversionRateBps,
      'initialPaymentMinor': initialPaymentMinor,
      if (reversionPaymentMinor != null)
        'reversionPaymentMinor': reversionPaymentMinor,
      'interestOnlyPaymentMinor': interestOnlyPaymentMinor,
      'totalInterestMinor': totalInterestMinor,
      'balanceAtEndMinor': balanceAtEndMinor,
      if (monthsToOwn != null) 'monthsToOwn': monthsToOwn,
      if (propertyTaxMinor != null) 'propertyTaxMinor': propertyTaxMinor,
      if (propertyTaxRuleId != null) 'propertyTaxRuleId': propertyTaxRuleId,
      'buyingCostsMinor': buyingCostsMinor,
      'upfrontCashMinor': upfrontCashMinor,
      'monthlyOwningMinor': monthlyOwningMinor,
      'stressedPaymentMinor': stressedPaymentMinor,
      if (loanToIncomeHundredths != null)
        'loanToIncomeHundredths': loanToIncomeHundredths,
      'checks': checks.toJson(valueToJson: (v) => v.toJson()),
      if (monthsUntilCashReady != null)
        'monthsUntilCashReady': monthsUntilCashReady,
      'growthCases': growthCases.toJson(valueToJson: (v) => v.toJson()),
      'rentVsBuy': rentVsBuy.toJson(valueToJson: (v) => v.toJson()),
      if (marketTrend != null) 'marketTrend': marketTrend?.toJson(),
      'whatIf': whatIf.toJson(),
      'assumptions': assumptions.toJson(),
      'sources': sources.toJson(valueToJson: (v) => v.toJson()),
      'signposts': signposts.toJson(valueToJson: (v) => v.toJson()),
      'disclaimerKey': disclaimerKey,
      'rulesVerifiedOn': rulesVerifiedOn.toJson(),
    };
  }

  @override
  Map<String, dynamic> toJsonForProtocol() {
    return {
      '__className__': 'HomePlanView',
      'currencyCode': currencyCode,
      'loanMinor': loanMinor,
      'ltvBps': ltvBps,
      if (ltvBandBps != null) 'ltvBandBps': ltvBandBps,
      if (depositForLowerBandMinor != null)
        'depositForLowerBandMinor': depositForLowerBandMinor,
      'initialRateBps': initialRateBps,
      'rateIsTypical': rateIsTypical,
      'reversionRateBps': reversionRateBps,
      'initialPaymentMinor': initialPaymentMinor,
      if (reversionPaymentMinor != null)
        'reversionPaymentMinor': reversionPaymentMinor,
      'interestOnlyPaymentMinor': interestOnlyPaymentMinor,
      'totalInterestMinor': totalInterestMinor,
      'balanceAtEndMinor': balanceAtEndMinor,
      if (monthsToOwn != null) 'monthsToOwn': monthsToOwn,
      if (propertyTaxMinor != null) 'propertyTaxMinor': propertyTaxMinor,
      if (propertyTaxRuleId != null) 'propertyTaxRuleId': propertyTaxRuleId,
      'buyingCostsMinor': buyingCostsMinor,
      'upfrontCashMinor': upfrontCashMinor,
      'monthlyOwningMinor': monthlyOwningMinor,
      'stressedPaymentMinor': stressedPaymentMinor,
      if (loanToIncomeHundredths != null)
        'loanToIncomeHundredths': loanToIncomeHundredths,
      'checks': checks.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      if (monthsUntilCashReady != null)
        'monthsUntilCashReady': monthsUntilCashReady,
      'growthCases': growthCases.toJson(
        valueToJson: (v) => v.toJsonForProtocol(),
      ),
      'rentVsBuy': rentVsBuy.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      if (marketTrend != null) 'marketTrend': marketTrend?.toJsonForProtocol(),
      'whatIf': whatIf.toJsonForProtocol(),
      'assumptions': assumptions.toJson(),
      'sources': sources.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'signposts': signposts.toJson(valueToJson: (v) => v.toJsonForProtocol()),
      'disclaimerKey': disclaimerKey,
      'rulesVerifiedOn': rulesVerifiedOn.toJson(),
    };
  }

  @override
  String toString() {
    return _isc.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _UndefinedHomePlanView$marketTrend extends _isc.UndefinedSentinel
    implements _iv071s53.HousePriceTrendView {
  const _UndefinedHomePlanView$marketTrend();
}

class _HomePlanViewImpl extends HomePlanView {
  _HomePlanViewImpl({
    required String currencyCode,
    required int loanMinor,
    required int ltvBps,
    int? ltvBandBps,
    int? depositForLowerBandMinor,
    required int initialRateBps,
    required bool rateIsTypical,
    required int reversionRateBps,
    required int initialPaymentMinor,
    int? reversionPaymentMinor,
    required int interestOnlyPaymentMinor,
    required int totalInterestMinor,
    required int balanceAtEndMinor,
    int? monthsToOwn,
    int? propertyTaxMinor,
    String? propertyTaxRuleId,
    required int buyingCostsMinor,
    required int upfrontCashMinor,
    required int monthlyOwningMinor,
    required int stressedPaymentMinor,
    int? loanToIncomeHundredths,
    required List<_il6ftway.PlanCheckView> checks,
    int? monthsUntilCashReady,
    required List<_isk4fcou.GrowthCaseView> growthCases,
    required List<_ies4x88e.RentBuyPointView> rentVsBuy,
    _iv071s53.HousePriceTrendView? marketTrend,
    required _ijk66c2x.PurchaseWhatIfView whatIf,
    required List<String> assumptions,
    required List<_iv6h20lw.PlanSourceView> sources,
    required List<_iv6h20lw.PlanSourceView> signposts,
    required String disclaimerKey,
    required DateTime rulesVerifiedOn,
  }) : super._(
         currencyCode: currencyCode,
         loanMinor: loanMinor,
         ltvBps: ltvBps,
         ltvBandBps: ltvBandBps,
         depositForLowerBandMinor: depositForLowerBandMinor,
         initialRateBps: initialRateBps,
         rateIsTypical: rateIsTypical,
         reversionRateBps: reversionRateBps,
         initialPaymentMinor: initialPaymentMinor,
         reversionPaymentMinor: reversionPaymentMinor,
         interestOnlyPaymentMinor: interestOnlyPaymentMinor,
         totalInterestMinor: totalInterestMinor,
         balanceAtEndMinor: balanceAtEndMinor,
         monthsToOwn: monthsToOwn,
         propertyTaxMinor: propertyTaxMinor,
         propertyTaxRuleId: propertyTaxRuleId,
         buyingCostsMinor: buyingCostsMinor,
         upfrontCashMinor: upfrontCashMinor,
         monthlyOwningMinor: monthlyOwningMinor,
         stressedPaymentMinor: stressedPaymentMinor,
         loanToIncomeHundredths: loanToIncomeHundredths,
         checks: checks,
         monthsUntilCashReady: monthsUntilCashReady,
         growthCases: growthCases,
         rentVsBuy: rentVsBuy,
         marketTrend: marketTrend,
         whatIf: whatIf,
         assumptions: assumptions,
         sources: sources,
         signposts: signposts,
         disclaimerKey: disclaimerKey,
         rulesVerifiedOn: rulesVerifiedOn,
       );

  /// Returns a shallow copy of this [HomePlanView]
  /// with some or all fields replaced by the given arguments.
  @_isc.useResult
  @override
  HomePlanView copyWith({
    String? currencyCode,
    int? loanMinor,
    int? ltvBps,
    Object? ltvBandBps = _Undefined,
    Object? depositForLowerBandMinor = _Undefined,
    int? initialRateBps,
    bool? rateIsTypical,
    int? reversionRateBps,
    int? initialPaymentMinor,
    Object? reversionPaymentMinor = _Undefined,
    int? interestOnlyPaymentMinor,
    int? totalInterestMinor,
    int? balanceAtEndMinor,
    Object? monthsToOwn = _Undefined,
    Object? propertyTaxMinor = _Undefined,
    Object? propertyTaxRuleId = _Undefined,
    int? buyingCostsMinor,
    int? upfrontCashMinor,
    int? monthlyOwningMinor,
    int? stressedPaymentMinor,
    Object? loanToIncomeHundredths = _Undefined,
    List<_il6ftway.PlanCheckView>? checks,
    Object? monthsUntilCashReady = _Undefined,
    List<_isk4fcou.GrowthCaseView>? growthCases,
    List<_ies4x88e.RentBuyPointView>? rentVsBuy,
    _iv071s53.HousePriceTrendView? marketTrend =
        const _UndefinedHomePlanView$marketTrend(),
    _ijk66c2x.PurchaseWhatIfView? whatIf,
    List<String>? assumptions,
    List<_iv6h20lw.PlanSourceView>? sources,
    List<_iv6h20lw.PlanSourceView>? signposts,
    String? disclaimerKey,
    DateTime? rulesVerifiedOn,
  }) {
    return HomePlanView(
      currencyCode: currencyCode ?? this.currencyCode,
      loanMinor: loanMinor ?? this.loanMinor,
      ltvBps: ltvBps ?? this.ltvBps,
      ltvBandBps: ltvBandBps is int? ? ltvBandBps : this.ltvBandBps,
      depositForLowerBandMinor: depositForLowerBandMinor is int?
          ? depositForLowerBandMinor
          : this.depositForLowerBandMinor,
      initialRateBps: initialRateBps ?? this.initialRateBps,
      rateIsTypical: rateIsTypical ?? this.rateIsTypical,
      reversionRateBps: reversionRateBps ?? this.reversionRateBps,
      initialPaymentMinor: initialPaymentMinor ?? this.initialPaymentMinor,
      reversionPaymentMinor: reversionPaymentMinor is int?
          ? reversionPaymentMinor
          : this.reversionPaymentMinor,
      interestOnlyPaymentMinor:
          interestOnlyPaymentMinor ?? this.interestOnlyPaymentMinor,
      totalInterestMinor: totalInterestMinor ?? this.totalInterestMinor,
      balanceAtEndMinor: balanceAtEndMinor ?? this.balanceAtEndMinor,
      monthsToOwn: monthsToOwn is int? ? monthsToOwn : this.monthsToOwn,
      propertyTaxMinor: propertyTaxMinor is int?
          ? propertyTaxMinor
          : this.propertyTaxMinor,
      propertyTaxRuleId: propertyTaxRuleId is String?
          ? propertyTaxRuleId
          : this.propertyTaxRuleId,
      buyingCostsMinor: buyingCostsMinor ?? this.buyingCostsMinor,
      upfrontCashMinor: upfrontCashMinor ?? this.upfrontCashMinor,
      monthlyOwningMinor: monthlyOwningMinor ?? this.monthlyOwningMinor,
      stressedPaymentMinor: stressedPaymentMinor ?? this.stressedPaymentMinor,
      loanToIncomeHundredths: loanToIncomeHundredths is int?
          ? loanToIncomeHundredths
          : this.loanToIncomeHundredths,
      checks: checks ?? this.checks.map((e0) => e0.copyWith()).toList(),
      monthsUntilCashReady: monthsUntilCashReady is int?
          ? monthsUntilCashReady
          : this.monthsUntilCashReady,
      growthCases:
          growthCases ?? this.growthCases.map((e0) => e0.copyWith()).toList(),
      rentVsBuy:
          rentVsBuy ?? this.rentVsBuy.map((e0) => e0.copyWith()).toList(),
      marketTrend: marketTrend is _isc.UndefinedSentinel
          ? this.marketTrend?.copyWith()
          : marketTrend,
      whatIf: whatIf ?? this.whatIf.copyWith(),
      assumptions: assumptions ?? this.assumptions.map((e0) => e0).toList(),
      sources: sources ?? this.sources.map((e0) => e0.copyWith()).toList(),
      signposts:
          signposts ?? this.signposts.map((e0) => e0.copyWith()).toList(),
      disclaimerKey: disclaimerKey ?? this.disclaimerKey,
      rulesVerifiedOn: rulesVerifiedOn ?? this.rulesVerifiedOn,
    );
  }
}
