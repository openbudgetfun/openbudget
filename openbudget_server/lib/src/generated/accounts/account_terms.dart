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
import 'dart:async' as _ida;

import 'package:serverpod/serverpod.dart' as _is;

import '../accounts/account_product.dart' as _i0dyy7xw;
import '../accounts/distance_unit.dart' as _iima5g3p;

/// What was agreed for one account: its product and the terms that product
/// has. Every term is optional; the app asks for the ones that matter to
/// the product. Amounts are positive magnitudes in account minor units.
/// Written only through `AccountTermsService`.
abstract class AccountTerms
    implements _is.TableRow<_is.UuidValue?>, _is.ProtocolSerialization {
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
    _is.UuidValue? id,
    required _is.UuidValue accountId,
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
          : _is.UuidValueJsonExtension.fromJson(jsonSerialization['id']),
      accountId: _is.UuidValueJsonExtension.fromJson(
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
          : _is.DateTimeJsonExtension.fromJson(
              jsonSerialization['promoEndsOn'],
            ),
      deferredInterest: jsonSerialization['deferredInterest'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(
              jsonSerialization['deferredInterest'],
            ),
      creditLimitMinor: jsonSerialization['creditLimitMinor'] as int?,
      minimumPercentBps: jsonSerialization['minimumPercentBps'] as int?,
      minimumPlusInterest: jsonSerialization['minimumPlusInterest'] == null
          ? null
          : _is.BoolJsonExtension.fromJson(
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
          : _is.DateTimeJsonExtension.fromJson(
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
          : _is.DateTimeJsonExtension.fromJson(
              jsonSerialization['distanceNowOn'],
            ),
      createdAt: jsonSerialization['createdAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['createdAt']),
      updatedAt: jsonSerialization['updatedAt'] == null
          ? null
          : _is.DateTimeJsonExtension.fromJson(jsonSerialization['updatedAt']),
    );
  }

  static final t = AccountTermsTable();

  static const db = AccountTermsRepository._();

  @override
  _is.UuidValue? id;

  _is.UuidValue accountId;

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

  @override
  _is.Table<_is.UuidValue?> get table => t;

  /// Returns a shallow copy of this [AccountTerms]
  /// with some or all fields replaced by the given arguments.
  @_is.useResult
  AccountTerms copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? accountId,
    _i0dyy7xw.AccountProduct? product,
    String? lender,
    int? rateBps,
    int? promoRateBps,
    DateTime? promoEndsOn = const _is.$UndefinedDateTime(),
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
    DateTime? firstPaymentOn = const _is.$UndefinedDateTime(),
    int? finalPaymentMinor,
    _iima5g3p.DistanceUnit? distanceUnit,
    int? annualDistance,
    int? excessDistanceMilliMinor,
    int? distanceAtStart,
    int? distanceNow,
    DateTime? distanceNowOn = const _is.$UndefinedDateTime(),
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

  static AccountTermsInclude include() {
    return AccountTermsInclude._();
  }

  static AccountTermsIncludeList includeList({
    _is.WhereExpressionBuilder<AccountTermsTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountTermsTable>? orderBy,
    _is.OrderByListBuilder<AccountTermsTable>? orderByList,
    AccountTermsInclude? include,
  }) {
    return AccountTermsIncludeList._(
      where: where,
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AccountTerms.t),
      orderByList: orderByList?.call(AccountTerms.t),
      include: include,
    );
  }

  @override
  String toString() {
    return _is.SerializationManager.encode(this);
  }
}

class _Undefined {}

class _AccountTermsImpl extends AccountTerms {
  _AccountTermsImpl({
    _is.UuidValue? id,
    required _is.UuidValue accountId,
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
  @_is.useResult
  @override
  AccountTerms copyWith({
    _is.UuidValue? id = const _is.$UndefinedUuidValue(),
    _is.UuidValue? accountId,
    _i0dyy7xw.AccountProduct? product,
    Object? lender = _Undefined,
    Object? rateBps = _Undefined,
    Object? promoRateBps = _Undefined,
    DateTime? promoEndsOn = const _is.$UndefinedDateTime(),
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
    DateTime? firstPaymentOn = const _is.$UndefinedDateTime(),
    Object? finalPaymentMinor = _Undefined,
    Object? distanceUnit = _Undefined,
    Object? annualDistance = _Undefined,
    Object? excessDistanceMilliMinor = _Undefined,
    Object? distanceAtStart = _Undefined,
    Object? distanceNow = _Undefined,
    DateTime? distanceNowOn = const _is.$UndefinedDateTime(),
    DateTime? createdAt,
    DateTime? updatedAt,
  }) {
    return AccountTerms(
      id: id is _is.UndefinedSentinel ? this.id : id,
      accountId: accountId ?? this.accountId,
      product: product ?? this.product,
      lender: lender is String? ? lender : this.lender,
      rateBps: rateBps is int? ? rateBps : this.rateBps,
      promoRateBps: promoRateBps is int? ? promoRateBps : this.promoRateBps,
      promoEndsOn: promoEndsOn is _is.UndefinedSentinel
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
      firstPaymentOn: firstPaymentOn is _is.UndefinedSentinel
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
      distanceNowOn: distanceNowOn is _is.UndefinedSentinel
          ? this.distanceNowOn
          : distanceNowOn,
      createdAt: createdAt ?? this.createdAt,
      updatedAt: updatedAt ?? this.updatedAt,
    );
  }
}

class AccountTermsUpdateTable extends _is.UpdateTable<AccountTermsTable> {
  AccountTermsUpdateTable(super.table);

  _is.ColumnValue<_is.UuidValue, _is.UuidValue> accountId(
    _is.UuidValue value,
  ) => _is.ColumnValue(
    table.accountId,
    value,
  );

  _is.ColumnValue<_i0dyy7xw.AccountProduct, _i0dyy7xw.AccountProduct> product(
    _i0dyy7xw.AccountProduct value,
  ) => _is.ColumnValue(
    table.product,
    value,
  );

  _is.ColumnValue<String, String> lender(String? value) => _is.ColumnValue(
    table.lender,
    value,
  );

  _is.ColumnValue<int, int> rateBps(int? value) => _is.ColumnValue(
    table.rateBps,
    value,
  );

  _is.ColumnValue<int, int> promoRateBps(int? value) => _is.ColumnValue(
    table.promoRateBps,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> promoEndsOn(DateTime? value) =>
      _is.ColumnValue(
        table.promoEndsOn,
        value,
      );

  _is.ColumnValue<bool, bool> deferredInterest(bool value) => _is.ColumnValue(
    table.deferredInterest,
    value,
  );

  _is.ColumnValue<int, int> creditLimitMinor(int? value) => _is.ColumnValue(
    table.creditLimitMinor,
    value,
  );

  _is.ColumnValue<int, int> minimumPercentBps(int? value) => _is.ColumnValue(
    table.minimumPercentBps,
    value,
  );

  _is.ColumnValue<bool, bool> minimumPlusInterest(bool value) =>
      _is.ColumnValue(
        table.minimumPlusInterest,
        value,
      );

  _is.ColumnValue<int, int> minimumFloorMinor(int? value) => _is.ColumnValue(
    table.minimumFloorMinor,
    value,
  );

  _is.ColumnValue<int, int> paymentDay(int? value) => _is.ColumnValue(
    table.paymentDay,
    value,
  );

  _is.ColumnValue<int, int> statementDay(int? value) => _is.ColumnValue(
    table.statementDay,
    value,
  );

  _is.ColumnValue<int, int> scheduledPaymentMinor(int? value) =>
      _is.ColumnValue(
        table.scheduledPaymentMinor,
        value,
      );

  _is.ColumnValue<int, int> principalMinor(int? value) => _is.ColumnValue(
    table.principalMinor,
    value,
  );

  _is.ColumnValue<int, int> depositMinor(int? value) => _is.ColumnValue(
    table.depositMinor,
    value,
  );

  _is.ColumnValue<int, int> termMonths(int? value) => _is.ColumnValue(
    table.termMonths,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> firstPaymentOn(DateTime? value) =>
      _is.ColumnValue(
        table.firstPaymentOn,
        value,
      );

  _is.ColumnValue<int, int> finalPaymentMinor(int? value) => _is.ColumnValue(
    table.finalPaymentMinor,
    value,
  );

  _is.ColumnValue<_iima5g3p.DistanceUnit, _iima5g3p.DistanceUnit> distanceUnit(
    _iima5g3p.DistanceUnit? value,
  ) => _is.ColumnValue(
    table.distanceUnit,
    value,
  );

  _is.ColumnValue<int, int> annualDistance(int? value) => _is.ColumnValue(
    table.annualDistance,
    value,
  );

  _is.ColumnValue<int, int> excessDistanceMilliMinor(int? value) =>
      _is.ColumnValue(
        table.excessDistanceMilliMinor,
        value,
      );

  _is.ColumnValue<int, int> distanceAtStart(int? value) => _is.ColumnValue(
    table.distanceAtStart,
    value,
  );

  _is.ColumnValue<int, int> distanceNow(int? value) => _is.ColumnValue(
    table.distanceNow,
    value,
  );

  _is.ColumnValue<DateTime, DateTime> distanceNowOn(DateTime? value) =>
      _is.ColumnValue(
        table.distanceNowOn,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> createdAt(DateTime value) =>
      _is.ColumnValue(
        table.createdAt,
        value,
      );

  _is.ColumnValue<DateTime, DateTime> updatedAt(DateTime value) =>
      _is.ColumnValue(
        table.updatedAt,
        value,
      );
}

class AccountTermsTable extends _is.Table<_is.UuidValue?> {
  AccountTermsTable({super.tableRelation}) : super(tableName: 'account_terms') {
    updateTable = AccountTermsUpdateTable(this);
    accountId = _is.ColumnUuid(
      'accountId',
      this,
    );
    product = _is.ColumnEnum(
      'product',
      this,
      _is.EnumSerialization.byName,
    );
    lender = _is.ColumnString(
      'lender',
      this,
    );
    rateBps = _is.ColumnInt(
      'rateBps',
      this,
    );
    promoRateBps = _is.ColumnInt(
      'promoRateBps',
      this,
    );
    promoEndsOn = _is.ColumnDateTime(
      'promoEndsOn',
      this,
    );
    deferredInterest = _is.ColumnBool(
      'deferredInterest',
      this,
      hasDefault: true,
    );
    creditLimitMinor = _is.ColumnInt(
      'creditLimitMinor',
      this,
    );
    minimumPercentBps = _is.ColumnInt(
      'minimumPercentBps',
      this,
    );
    minimumPlusInterest = _is.ColumnBool(
      'minimumPlusInterest',
      this,
      hasDefault: true,
    );
    minimumFloorMinor = _is.ColumnInt(
      'minimumFloorMinor',
      this,
    );
    paymentDay = _is.ColumnInt(
      'paymentDay',
      this,
    );
    statementDay = _is.ColumnInt(
      'statementDay',
      this,
    );
    scheduledPaymentMinor = _is.ColumnInt(
      'scheduledPaymentMinor',
      this,
    );
    principalMinor = _is.ColumnInt(
      'principalMinor',
      this,
    );
    depositMinor = _is.ColumnInt(
      'depositMinor',
      this,
    );
    termMonths = _is.ColumnInt(
      'termMonths',
      this,
    );
    firstPaymentOn = _is.ColumnDateTime(
      'firstPaymentOn',
      this,
    );
    finalPaymentMinor = _is.ColumnInt(
      'finalPaymentMinor',
      this,
    );
    distanceUnit = _is.ColumnEnum(
      'distanceUnit',
      this,
      _is.EnumSerialization.byName,
    );
    annualDistance = _is.ColumnInt(
      'annualDistance',
      this,
    );
    excessDistanceMilliMinor = _is.ColumnInt(
      'excessDistanceMilliMinor',
      this,
    );
    distanceAtStart = _is.ColumnInt(
      'distanceAtStart',
      this,
    );
    distanceNow = _is.ColumnInt(
      'distanceNow',
      this,
    );
    distanceNowOn = _is.ColumnDateTime(
      'distanceNowOn',
      this,
    );
    createdAt = _is.ColumnDateTime(
      'createdAt',
      this,
      hasDefault: true,
    );
    updatedAt = _is.ColumnDateTime(
      'updatedAt',
      this,
      hasDefault: true,
    );
  }

  late final AccountTermsUpdateTable updateTable;

  late final _is.ColumnUuid accountId;

  late final _is.ColumnEnum<_i0dyy7xw.AccountProduct> product;

  /// The bank, lender, retailer or person.
  late final _is.ColumnString lender;

  /// Annual rate in basis points (24.9% is 2490): the APR on a debt or an
  /// overdraft, the AER on savings.
  late final _is.ColumnInt rateBps;

  /// A promotional rate in basis points until promoEndsOn.
  late final _is.ColumnInt promoRateBps;

  /// The last calendar day of the promotional rate, at UTC midnight.
  late final _is.ColumnDateTime promoEndsOn;

  /// Whether interest for the whole promotional period is charged back if
  /// anything is left when it ends.
  late final _is.ColumnBool deferredInterest;

  /// The credit limit, or a current account's arranged overdraft, in
  /// account minor units.
  late final _is.ColumnInt creditLimitMinor;

  /// A card's minimum payment: this share of the balance in basis points,
  late final _is.ColumnInt minimumPercentBps;

  /// plus that month's interest when true,
  late final _is.ColumnBool minimumPlusInterest;

  /// and never less than this, in account minor units.
  late final _is.ColumnInt minimumFloorMinor;

  /// Day of the month payments are due (1 to 31; short months use their
  /// last day).
  late final _is.ColumnInt paymentDay;

  /// Day of the month statements are drawn.
  late final _is.ColumnInt statementDay;

  /// The regular monthly payment or instalment.
  late final _is.ColumnInt scheduledPaymentMinor;

  /// The amount borrowed or financed, after any deposit.
  late final _is.ColumnInt principalMinor;

  late final _is.ColumnInt depositMinor;

  /// The agreement's length in monthly payments.
  late final _is.ColumnInt termMonths;

  /// The date of the first monthly payment, at UTC midnight.
  late final _is.ColumnDateTime firstPaymentOn;

  /// A final, balloon or optional final payment, or an option-to-purchase
  /// fee, due after the last instalment.
  late final _is.ColumnInt finalPaymentMinor;

  late final _is.ColumnEnum<_iima5g3p.DistanceUnit> distanceUnit;

  /// Distance allowed a year.
  late final _is.ColumnInt annualDistance;

  /// Charge per unit over the allowance, in thousandths of a minor unit
  /// (7.2p a mile is 7200).
  late final _is.ColumnInt excessDistanceMilliMinor;

  /// The odometer when the agreement started.
  late final _is.ColumnInt distanceAtStart;

  /// The latest odometer reading, and when it was read.
  late final _is.ColumnInt distanceNow;

  late final _is.ColumnDateTime distanceNowOn;

  late final _is.ColumnDateTime createdAt;

  late final _is.ColumnDateTime updatedAt;

  @override
  List<_is.Column> get columns => [
    id,
    accountId,
    product,
    lender,
    rateBps,
    promoRateBps,
    promoEndsOn,
    deferredInterest,
    creditLimitMinor,
    minimumPercentBps,
    minimumPlusInterest,
    minimumFloorMinor,
    paymentDay,
    statementDay,
    scheduledPaymentMinor,
    principalMinor,
    depositMinor,
    termMonths,
    firstPaymentOn,
    finalPaymentMinor,
    distanceUnit,
    annualDistance,
    excessDistanceMilliMinor,
    distanceAtStart,
    distanceNow,
    distanceNowOn,
    createdAt,
    updatedAt,
  ];
}

class AccountTermsInclude extends _is.IncludeObject {
  AccountTermsInclude._();

  @override
  Map<String, _is.Include?> get includes => {};

  @override
  _is.Table<_is.UuidValue?> get table => AccountTerms.t;
}

class AccountTermsIncludeList extends _is.IncludeList {
  AccountTermsIncludeList._({
    _is.WhereExpressionBuilder<AccountTermsTable>? where,
    super.limit,
    super.offset,
    super.orderBy,
    super.orderByList,
    super.include,
  }) {
    super.where = where?.call(AccountTerms.t);
  }

  @override
  Map<String, _is.Include?> get includes => include?.includes ?? {};

  @override
  _is.Table<_is.UuidValue?> get table => AccountTerms.t;
}

class AccountTermsRepository {
  const AccountTermsRepository._();

  /// Returns a list of [AccountTerms]s matching the given query parameters.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order of the items use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// The maximum number of items can be set by [limit]. If no limit is set,
  /// all items matching the query will be returned.
  ///
  /// [offset] defines how many items to skip, after which [limit] (or all)
  /// items are read from the database.
  ///
  /// ```dart
  /// var persons = await Persons.db.find(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.firstName,
  ///   limit: 100,
  /// );
  /// ```
  Future<List<AccountTerms>> find(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountTermsTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountTermsTable>? orderBy,
    _is.OrderByListBuilder<AccountTermsTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.find<AccountTerms>(
      where: where?.call(AccountTerms.t),
      orderBy: orderBy?.call(AccountTerms.t),
      orderByList: orderByList?.call(AccountTerms.t),
      limit: limit,
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Emits [AccountTerms]s matching the given query parameters every time the
  /// source tables are modified.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order of the items use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// The maximum number of items can be set by [limit]. If no limit is set,
  /// all items matching the query will be returned.
  ///
  /// [offset] defines how many items to skip, after which [limit] (or all)
  /// items are read from the database.
  ///
  /// Use [throttle] to specify the minimum interval between queries. It can
  /// also be set to `null`, in which case the stream will only be throttled
  /// when its subscription is paused.
  ///
  /// Source tables are collected from the queried table, [where], [orderBy],
  /// [orderByList], and the [include] graph. [alsoTriggerOnTables] is added
  /// to that set. Pass [Table] instances such as `AccountTerms.t`.
  ///
  /// Raw [Expression] SQL is not inspected. Tables referenced only in raw
  /// SQL must be passed via [alsoTriggerOnTables].
  ///
  /// The stream always reads committed state and never joins an ambient
  /// [Transaction]. Emissions for a write fire after that write commits.
  ///
  /// Currently only supported on SQLite. Calling this method on PostgreSQL
  /// throws an [UnsupportedError].
  ///
  /// ```dart
  /// var subscription = Persons.db.watch(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.firstName,
  ///   limit: 100,
  /// ).listen((persons) {
  ///   // Handle the latest matching rows.
  /// });
  /// ```
  _ida.Stream<List<AccountTerms>> watch(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountTermsTable>? where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountTermsTable>? orderBy,
    _is.OrderByListBuilder<AccountTermsTable>? orderByList,
    Duration? throttle = const Duration(milliseconds: 30),
    Iterable<_is.Table>? alsoTriggerOnTables,
  }) {
    return session.db.watch<AccountTerms>(
      where: where?.call(AccountTerms.t),
      orderBy: orderBy?.call(AccountTerms.t),
      orderByList: orderByList?.call(AccountTerms.t),
      limit: limit,
      offset: offset,
      throttle: throttle,
      alsoTriggerOnTables: alsoTriggerOnTables,
    );
  }

  /// Returns the first matching [AccountTerms] matching the given query parameters.
  ///
  /// Use [where] to specify which items to include in the return value.
  /// If none is specified, all items will be returned.
  ///
  /// To specify the order use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// [offset] defines how many items to skip, after which the next one will be picked.
  ///
  /// ```dart
  /// var youngestPerson = await Persons.db.findFirstRow(
  ///   session,
  ///   where: (t) => t.lastName.equals('Jones'),
  ///   orderBy: (t) => t.age,
  /// );
  /// ```
  Future<AccountTerms?> findFirstRow(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountTermsTable>? where,
    int? offset,
    _is.OrderByBuilder<AccountTermsTable>? orderBy,
    _is.OrderByListBuilder<AccountTermsTable>? orderByList,
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findFirstRow<AccountTerms>(
      where: where?.call(AccountTerms.t),
      orderBy: orderBy?.call(AccountTerms.t),
      orderByList: orderByList?.call(AccountTerms.t),
      offset: offset,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Finds a single [AccountTerms] by its [id] or null if no such row exists.
  Future<AccountTerms?> findById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    _is.Transaction? transaction,
    _is.LockMode? lockMode,
    _is.LockBehavior? lockBehavior,
  }) async {
    return session.db.findById<AccountTerms>(
      id,
      transaction: transaction,
      lockMode: lockMode,
      lockBehavior: lockBehavior,
    );
  }

  /// Inserts all [AccountTerms]s in the list and returns the inserted rows.
  ///
  /// The returned [AccountTerms]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// insert, none of the rows will be inserted.
  ///
  /// If [ignoreConflicts] is set to `true`, rows that conflict with existing
  /// rows are silently skipped, and only the successfully inserted rows are
  /// returned.
  ///
  /// If [noReturn] is set to `true`, the inserted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountTerms>> insert(
    _is.DatabaseSession session,
    List<AccountTerms> rows, {
    _is.Transaction? transaction,
    bool ignoreConflicts = false,
    bool noReturn = false,
  }) async {
    return session.db.insert<AccountTerms>(
      rows,
      transaction: transaction,
      ignoreConflicts: ignoreConflicts,
      noReturn: noReturn,
    );
  }

  /// Inserts a single [AccountTerms] and returns the inserted row.
  ///
  /// The returned [AccountTerms] will have its `id` field set.
  Future<AccountTerms> insertRow(
    _is.DatabaseSession session,
    AccountTerms row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.insertRow<AccountTerms>(
      row,
      transaction: transaction,
    );
  }

  /// Upserts all [AccountTerms]s in the list and returns the resulting rows.
  ///
  /// If a row conflicts on the given [conflictColumns], the existing row is
  /// updated with the new values. Otherwise, a new row is inserted.
  ///
  /// If [updateColumns] is provided, only those columns will be updated on
  /// conflict. If null, all non-conflict, non-id columns are updated.
  ///
  /// If [updateWhere] is provided, the update only applies to rows matching the
  /// given expression. Conflicting rows that don't match are skipped and not
  /// returned, so the resulting list may be shorter than [rows].
  ///
  /// The returned [AccountTerms]s will have their `id` fields set.
  ///
  /// This is an atomic operation, meaning that if one of the rows fails,
  /// none of the rows will be affected.
  ///
  /// If [noReturn] is set to `true`, the resulting rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountTerms>> upsert(
    _is.DatabaseSession session,
    List<AccountTerms> rows, {
    required _is.ColumnSelections<AccountTermsTable> conflictColumns,
    _is.ColumnSelections<AccountTermsTable>? updateColumns,
    _is.WhereExpressionBuilder<AccountTermsTable>? updateWhere,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.upsert<AccountTerms>(
      rows,
      conflictColumns: conflictColumns(AccountTerms.t),
      updateColumns: updateColumns?.call(AccountTerms.t),
      updateWhere: updateWhere?.call(AccountTerms.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Upserts a single [AccountTerms] and returns the resulting row.
  ///
  /// If the row conflicts on the given [conflictColumns], the existing row is
  /// updated. Otherwise, a new row is inserted.
  ///
  /// If [updateColumns] is provided, only those columns will be updated on
  /// conflict. If null, all non-conflict, non-id columns are updated.
  ///
  /// If [updateWhere] is provided, the update only applies when the existing
  /// row matches the expression. Returns `null` if no row was affected — for
  /// example when [updateWhere] does not match the conflicting row.
  ///
  /// The returned [AccountTerms] will have its `id` field set.
  Future<AccountTerms?> upsertRow(
    _is.DatabaseSession session,
    AccountTerms row, {
    required _is.ColumnSelections<AccountTermsTable> conflictColumns,
    _is.ColumnSelections<AccountTermsTable>? updateColumns,
    _is.WhereExpressionBuilder<AccountTermsTable>? updateWhere,
    _is.Transaction? transaction,
  }) async {
    return session.db.upsertRow<AccountTerms>(
      row,
      conflictColumns: conflictColumns(AccountTerms.t),
      updateColumns: updateColumns?.call(AccountTerms.t),
      updateWhere: updateWhere?.call(AccountTerms.t),
      transaction: transaction,
    );
  }

  /// Updates all [AccountTerms]s in the list and returns the updated rows. If
  /// [columns] is provided, only those columns will be updated. Defaults to
  /// all columns.
  /// This is an atomic operation, meaning that if one of the rows fails to
  /// update, none of the rows will be updated.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountTerms>> update(
    _is.DatabaseSession session,
    List<AccountTerms> rows, {
    _is.ColumnSelections<AccountTermsTable>? columns,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.update<AccountTerms>(
      rows,
      columns: columns?.call(AccountTerms.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Updates a single [AccountTerms]. The row needs to have its id set.
  /// Optionally, a list of [columns] can be provided to only update those
  /// columns. Defaults to all columns.
  Future<AccountTerms> updateRow(
    _is.DatabaseSession session,
    AccountTerms row, {
    _is.ColumnSelections<AccountTermsTable>? columns,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateRow<AccountTerms>(
      row,
      columns: columns?.call(AccountTerms.t),
      transaction: transaction,
    );
  }

  /// Updates a single [AccountTerms] by its [id] with the specified [columnValues].
  /// Returns the updated row or null if no row with the given id exists.
  Future<AccountTerms?> updateById(
    _is.DatabaseSession session,
    _is.UuidValue id, {
    required _is.ColumnValueListBuilder<AccountTermsUpdateTable> columnValues,
    _is.Transaction? transaction,
  }) async {
    return session.db.updateById<AccountTerms>(
      id,
      columnValues: columnValues(AccountTerms.t.updateTable),
      transaction: transaction,
    );
  }

  /// Updates all [AccountTerms]s matching the [where] expression with the specified [columnValues].
  /// Returns the list of updated rows.
  ///
  /// If [noReturn] is set to `true`, the updated rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountTerms>> updateWhere(
    _is.DatabaseSession session, {
    required _is.ColumnValueListBuilder<AccountTermsUpdateTable> columnValues,
    required _is.WhereExpressionBuilder<AccountTermsTable> where,
    int? limit,
    int? offset,
    _is.OrderByBuilder<AccountTermsTable>? orderBy,
    _is.OrderByListBuilder<AccountTermsTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.updateWhere<AccountTerms>(
      columnValues: columnValues(AccountTerms.t.updateTable),
      where: where(AccountTerms.t),
      limit: limit,
      offset: offset,
      orderBy: orderBy?.call(AccountTerms.t),
      orderByList: orderByList?.call(AccountTerms.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes all [AccountTerms]s in the list and returns the deleted rows.
  ///
  /// To specify the order of the returned rows use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// This is an atomic operation, meaning that if one of the rows fail to
  /// be deleted, none of the rows will be deleted.
  ///
  /// If [noReturn] is set to `true`, the deleted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountTerms>> delete(
    _is.DatabaseSession session,
    List<AccountTerms> rows, {
    _is.OrderByBuilder<AccountTermsTable>? orderBy,
    _is.OrderByListBuilder<AccountTermsTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.delete<AccountTerms>(
      rows,
      orderBy: orderBy?.call(AccountTerms.t),
      orderByList: orderByList?.call(AccountTerms.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Deletes a single [AccountTerms].
  Future<AccountTerms> deleteRow(
    _is.DatabaseSession session,
    AccountTerms row, {
    _is.Transaction? transaction,
  }) async {
    return session.db.deleteRow<AccountTerms>(
      row,
      transaction: transaction,
    );
  }

  /// Deletes all rows matching the [where] expression.
  ///
  /// To specify the order of the returned rows use [orderBy] or [orderByList]
  /// when sorting by multiple columns.
  ///
  /// If [noReturn] is set to `true`, the deleted rows are not read back from
  /// the database and an empty list is returned. This avoids the overhead of
  /// transferring and deserializing the rows when the result is not needed.
  Future<List<AccountTerms>> deleteWhere(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AccountTermsTable> where,
    _is.OrderByBuilder<AccountTermsTable>? orderBy,
    _is.OrderByListBuilder<AccountTermsTable>? orderByList,
    _is.Transaction? transaction,
    bool noReturn = false,
  }) async {
    return session.db.deleteWhere<AccountTerms>(
      where: where(AccountTerms.t),
      orderBy: orderBy?.call(AccountTerms.t),
      orderByList: orderByList?.call(AccountTerms.t),
      transaction: transaction,
      noReturn: noReturn,
    );
  }

  /// Counts the number of rows matching the [where] expression. If omitted,
  /// will return the count of all rows in the table.
  Future<int> count(
    _is.DatabaseSession session, {
    _is.WhereExpressionBuilder<AccountTermsTable>? where,
    int? limit,
    _is.Transaction? transaction,
  }) async {
    return session.db.count<AccountTerms>(
      where: where?.call(AccountTerms.t),
      limit: limit,
      transaction: transaction,
    );
  }

  /// Acquires row-level locks on [AccountTerms] rows matching the [where] expression.
  Future<void> lockRows(
    _is.DatabaseSession session, {
    required _is.WhereExpressionBuilder<AccountTermsTable> where,
    required _is.LockMode lockMode,
    required _is.Transaction transaction,
    _is.LockBehavior lockBehavior = _is.LockBehavior.wait,
  }) async {
    return session.db.lockRows<AccountTerms>(
      where: where(AccountTerms.t),
      lockMode: lockMode,
      lockBehavior: lockBehavior,
      transaction: transaction,
    );
  }
}
