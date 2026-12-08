/// The paid plans OpenBudget sells.
///
/// The price is the same on every rail. Stores may show a local equivalent,
/// but the server meters the agent allowance in US dollars.
abstract final class BillingPlan {
  /// OpenBudget Plus: identifier used by every rail's product or price
  /// configuration. An entitlement with no plan id is Plus.
  static const String id = 'openbudget_plus_monthly';

  /// OpenBudget Private: Plus with privacy mode. Stripe checkouts carry it
  /// as `plan` metadata, and store products use it as their product id.
  static const String privateId = 'openbudget_private_monthly';

  /// Monthly price of Private in US cents. $30.00.
  static const int privateMonthlyPriceUsdCents = 3000;

  /// The plan ids the rails may report.
  static const Set<String> ids = {id, privateId};

  /// Whether [planId] includes privacy mode.
  static bool includesPrivacy(String? planId) => planId == privateId;

  /// Monthly price in US cents. $20.00.
  static const int monthlyPriceUsdCents = 2000;

  /// Built-in agent usage included in each billing period, in micro-dollars
  /// (one millionth of a US dollar). $5.00.
  static const int includedAgentUsageMicroUsd = 5000000;
}
