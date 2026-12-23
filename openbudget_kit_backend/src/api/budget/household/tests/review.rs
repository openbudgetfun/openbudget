//! Findings of the review of main's earlier household arms, each driven
//! through the router with a signed-in caller so the reports read what the
//! household writes. Only exchange rates are seeded directly: the rate
//! endpoints fetch from a provider, and tests never touch the network.

use chrono::Duration;
use chrono::Utc;
use serde_json::Value;
use serde_json::json;

use super::*;

/// A signed-up caller with no books yet.
async fn person() -> (BackendState, String) {
	let state = new_state().await;
	let (_, token) = signed_up(&state).await;
	(state, token)
}

async fn rpc(state: &BackendState, token: &str, endpoint: &str, method: &str, args: Value) -> Value {
	call_signed_in(state, token, endpoint, method, args.clone())
		.await
		.unwrap_or_else(|e| panic!("{endpoint}/{method} {args}: {} {}", e.code, e.message))
}

/// Creates a book through `entity/create`, answering its id.
async fn book(state: &BackendState, token: &str, kind: &str, currency: &str) -> String {
	let created = rpc(
		state,
		token,
		"entity",
		"create",
		json!({
			"name": format!("{kind} {currency}"),
			"kind": kind,
			"countryCode": "GB",
			"baseCurrencyCode": currency,
			"timeZone": "UTC",
		}),
	)
	.await;
	s(&created, "id")
}

/// Stores a units-per-USD rate the way the daily refresh does.
async fn seed_rate(state: &BackendState, code: &str, on: Timestamp, rate: &str) {
	NewFxRate {
		rate_date: on,
		currency_code: code.into(),
		rate: rate.into(),
		provider: "currencyapi".into(),
		fetched_at: on + Duration::hours(2),
	}
	.insert(&state.db)
	.await
	.expect("rate");
}

fn today() -> chrono::NaiveDate {
	Utc::now().date_naive()
}

/// Finding 1: an opening balance in another currency is converted at the
/// market rate and stored with a line, so income and spending reports count
/// its base value, not its native amount.
#[tokio::test]
async fn a_foreign_currency_opening_balance_is_converted_for_every_report() {
	let (state, token) = person().await;
	let entity = book(&state, &token, "individual", "USD").await;
	let on = date(2026, 6, 3);
	seed_rate(&state, "USD", on, "1").await;
	seed_rate(&state, "JPY", on, "150").await;
	let account = rpc(
		&state,
		&token,
		"account",
		"create",
		json!({
			"entityId": entity,
			"name": "Yen wallet",
			"kind": "checking",
			"currencyCode": "JPY",
			"onBudget": true,
			"openingBalanceMinor": 10_000,
			"openingDate": "2026-06-03",
		}),
	)
	.await;
	assert_eq!(n(&account, "balanceMinor"), 10_000);
	// JPY 10,000 at 150 per USD is USD 66.67.
	let base = 6_667;
	let opening = Transaction::query()
		.filter(|t| t.account_id.eq(Id::from_uuid(s(&account, "id").parse().unwrap())))
		.one(&state.db)
		.await
		.expect("opening");
	assert_eq!((opening.amount_minor, opening.base_amount_minor), (10_000, base));
	assert_eq!(opening.fx_rate_source, "market");
	let lines = openbudget_db::TransactionLine::query()
		.filter(|l| l.transaction_id.eq(opening.id))
		.all(&state.db)
		.await
		.expect("lines");
	assert_eq!(lines.iter().map(|l| l.base_amount_minor).collect::<Vec<_>>(), vec![base]);

	let summaries = rpc(
		&state,
		&token,
		"report",
		"monthSummaries",
		json!({"entityId": entity, "fromMonth": 202606, "toMonth": 202606}),
	)
	.await;
	assert_eq!(n(&summaries[0], "incomeMinor"), base);
	assert_eq!(n(&summaries[0], "startingMinor"), base);
	let spending = rpc(
		&state,
		&token,
		"report",
		"spending",
		json!({"entityId": entity, "fromMonth": 202606, "toMonth": 202606, "grouping": "envelope", "byMonth": false}),
	)
	.await;
	let inflow: i64 = spending.as_array().unwrap().iter().map(|r| n(r, "inflowMinor")).sum();
	assert_eq!(inflow, 0, "nothing came in: it was in the account already");
	let month = rpc(&state, &token, "budget", "getMonth", json!({"entityId": entity, "month": 202606})).await;
	assert_eq!(n(&month["summary"], "incomeMinor"), base);
	assert_eq!(n(&month["summary"], "readyToAssignMinor"), base);
}

/// Finding 1, the refusal: with no quote the opening is not guessed at an
/// identity rate, and nothing is created.
#[tokio::test]
async fn a_foreign_currency_opening_balance_without_a_quote_creates_nothing() {
	let (state, token) = person().await;
	let entity = book(&state, &token, "individual", "USD").await;
	let refused = call_signed_in(
		&state,
		&token,
		"account",
		"create",
		json!({
			"entityId": entity,
			"name": "Yen wallet",
			"kind": "checking",
			"currencyCode": "JPY",
			"onBudget": true,
			"openingBalanceMinor": 10_000,
			"openingDate": "2026-06-03",
		}),
	)
	.await;
	let error = expect_code(refused, FX_UNAVAILABLE);
	assert_eq!(error.message, "Exchange rate not available");
	assert_eq!(json!(error.details), json!({"fromCurrencyCode":"JPY","toCurrencyCode":"USD","date":"2026-06-03T00:00:00.000Z"}));
	assert!(state.fx_cache.read().unwrap().contains_key(&("backfill".into(), "2026-06-03".into())));
	let accounts = rpc(&state, &token, "account", "list", json!({"entityId": entity})).await;
	assert_eq!(accounts.as_array().unwrap().len(), 0);
	assert_eq!(Transaction::query().count(&state.db).await.expect("count"), 0);
}

/// Current net worth and the last point of the history, which must agree.
async fn worth_now_and_last_point(state: &BackendState, token: &str, entity: &str) -> (i64, i64) {
	let now = rpc(
		state,
		token,
		"report",
		"netWorth",
		json!({"entityIds": [entity], "currencyCode": "GBP"}),
	)
	.await;
	let history = rpc(
		state,
		token,
		"report",
		"netWorthHistory",
		json!({
			"entityIds": [entity],
			"currencyCode": "GBP",
			"granularity": "day",
			"fromDate": (today() - Duration::days(3)).to_string(),
			"toDate": today().to_string(),
		}),
	)
	.await;
	let last = history["points"].as_array().unwrap().last().unwrap().clone();
	(n(&now, "netWorthMinor"), n(&last, "netWorthMinor"))
}

/// Finding 2: a valuation account opens with a valuation, a same-date value
/// corrects rather than duplicates, and set and delete keep the cached
/// balance on the latest valuation, so both net worth reports agree.
#[tokio::test]
async fn valuation_accounts_keep_current_and_historical_net_worth_in_step() {
	let (state, token) = person().await;
	let entity = book(&state, &token, "individual", "GBP").await;
	let account = rpc(
		&state,
		&token,
		"account",
		"create",
		json!({
			"entityId": entity,
			"name": "Home",
			"kind": "property",
			"currencyCode": "GBP",
			"openingBalanceMinor": 30_000_000,
			"openingDate": "2026-02-01",
		}),
	)
	.await;
	let id = s(&account, "id");
	assert_eq!(s(&account, "balanceSource"), "valuations");
	assert_eq!(n(&account, "balanceMinor"), 30_000_000);
	assert_eq!(Transaction::query().count(&state.db).await.expect("count"), 0);
	assert_eq!(worth_now_and_last_point(&state, &token, &entity).await, (30_000_000, 30_000_000));

	// A backdated value is history, not the current value.
	rpc(
		&state,
		&token,
		"account",
		"setValuation",
		json!({"accountId": id, "valuationDate": "2026-01-15", "valueMinor": 25_000_000}),
	)
	.await;
	assert_eq!(worth_now_and_last_point(&state, &token, &entity).await, (30_000_000, 30_000_000));

	// A second value on the opening date corrects it.
	rpc(
		&state,
		&token,
		"account",
		"setValuation",
		json!({"accountId": id, "valuationDate": "2026-02-01", "valueMinor": 32_000_000}),
	)
	.await;
	let listed = rpc(&state, &token, "account", "listValuations", json!({"accountId": id})).await;
	assert_eq!(listed.as_array().unwrap().len(), 2);
	assert_eq!(worth_now_and_last_point(&state, &token, &entity).await, (32_000_000, 32_000_000));

	// Future dates and unsafe amounts are refused and change nothing.
	let tomorrow = (today() + Duration::days(1)).to_string();
	for bad in [
		json!({"accountId": id, "valuationDate": tomorrow, "valueMinor": 1}),
		json!({"accountId": id, "valuationDate": "2026-03-01", "valueMinor": 9_007_199_254_740_992_i64}),
	] {
		expect_code(call_signed_in(&state, &token, "account", "setValuation", bad).await, VALIDATION);
	}
	assert_eq!(worth_now_and_last_point(&state, &token, &entity).await, (32_000_000, 32_000_000));

	// Deleting the latest falls back to the backdated value.
	let latest = listed
		.as_array()
		.unwrap()
		.iter()
		.find(|v| v["valueMinor"] == json!(32_000_000))
		.map(|v| s(v, "id"))
		.expect("latest valuation");
	rpc(&state, &token, "account", "deleteValuation", json!({"valuationId": latest})).await;
	let account = rpc(&state, &token, "account", "get", json!({"accountId": id})).await;
	assert_eq!(n(&account, "balanceMinor"), 25_000_000);
	assert_eq!(worth_now_and_last_point(&state, &token, &entity).await, (25_000_000, 25_000_000));
}

/// Finding 3: a company starts outside personal net worth, and the owner
/// can bring it in through `entity/update`.
#[tokio::test]
async fn a_company_starts_outside_net_worth_until_its_owner_includes_it() {
	let (state, token) = person().await;
	let home = book(&state, &token, "individual", "GBP").await;
	let company = book(&state, &token, "company", "GBP").await;
	for (id, included) in [(&home, true), (&company, false)] {
		let read = rpc(&state, &token, "entity", "get", json!({"entityId": id})).await;
		assert_eq!(read["includeInNetWorth"], json!(included));
	}
	let scoped = |worth: &Value| -> Vec<String> {
		worth["entities"].as_array().unwrap().iter().map(|e| s(e, "entityId")).collect()
	};
	let worth = rpc(&state, &token, "report", "netWorth", json!({"currencyCode": "GBP"})).await;
	assert_eq!(scoped(&worth), vec![home.clone()]);

	let updated = rpc(
		&state,
		&token,
		"entity",
		"update",
		json!({"entityId": company, "includeInNetWorth": true}),
	)
	.await;
	assert_eq!(updated["includeInNetWorth"], json!(true));
	let worth = rpc(&state, &token, "report", "netWorth", json!({"currencyCode": "GBP"})).await;
	let mut both = vec![home.clone(), company.clone()];
	both.sort();
	let mut seen = scoped(&worth);
	seen.sort();
	assert_eq!(seen, both);

	rpc(
		&state,
		&token,
		"entity",
		"update",
		json!({"entityId": company, "includeInNetWorth": false}),
	)
	.await;
	let worth = rpc(&state, &token, "report", "netWorth", json!({"currencyCode": "GBP"})).await;
	assert_eq!(scoped(&worth), vec![home]);
}

/// Finding 4: the reporting currency is set once, from the first book or
/// USD, and settings and reports name the same one afterwards.
#[tokio::test]
async fn the_reporting_currency_is_initialised_once_and_shared_with_reports() {
	// No book yet: a report initialises USD, and a later book does not move it.
	let (state, token) = person().await;
	let worth = rpc(&state, &token, "report", "netWorth", json!({})).await;
	assert_eq!(s(&worth, "currencyCode"), "USD");
	book(&state, &token, "individual", "GBP").await;
	let settings = rpc(&state, &token, "settings", "get", json!({})).await;
	assert_eq!(s(&settings, "reportingCurrencyCode"), "USD");
	let worth = rpc(&state, &token, "report", "netWorth", json!({})).await;
	assert_eq!(s(&worth, "currencyCode"), "USD");

	// A first book sets it, and deleting that book does not move it.
	let (state, token) = person().await;
	let first = book(&state, &token, "individual", "EUR").await;
	book(&state, &token, "individual", "GBP").await;
	let settings = rpc(&state, &token, "settings", "get", json!({})).await;
	assert_eq!(s(&settings, "reportingCurrencyCode"), "EUR");
	rpc(&state, &token, "entity", "delete", json!({"entityId": first, "confirmName": "individual EUR"})).await;
	let worth = rpc(&state, &token, "report", "netWorth", json!({})).await;
	assert_eq!(s(&worth, "currencyCode"), "EUR");
	let settings = rpc(&state, &token, "settings", "get", json!({})).await;
	assert_eq!(s(&settings, "reportingCurrencyCode"), "EUR");

	// The caller's choice is what both answer afterwards.
	rpc(&state, &token, "settings", "setReportingCurrency", json!({"currencyCode": "gbp"})).await;
	let worth = rpc(&state, &token, "report", "netWorth", json!({})).await;
	assert_eq!(s(&worth, "currencyCode"), "GBP");
}

/// The Plan reads its own fold; the reports read `reports::single_month`.
/// Across allocations, categorised and uncategorised spending, an
/// overspent envelope and two months, the two give the same summary.
#[tokio::test]
async fn the_plan_month_and_the_month_summary_report_agree() {
	let (state, token) = person().await;
	let entity = book(&state, &token, "individual", "GBP").await;
	let account = rpc(
		&state,
		&token,
		"account",
		"create",
		json!({
			"entityId": entity,
			"name": "Current",
			"kind": "checking",
			"currencyCode": "GBP",
			"onBudget": true,
			"openingBalanceMinor": 200_000,
			"openingDate": "2026-05-01",
		}),
	)
	.await;
	let account = s(&account, "id");
	let group = rpc(&state, &token, "category", "create", json!({"entityId": entity, "name": "Bills"})).await;
	let mut envelopes = vec![];
	for name in ["Rent", "Food"] {
		let created = rpc(
			&state,
			&token,
			"envelope",
			"create",
			json!({"categoryId": s(&group, "id"), "name": name}),
		)
		.await;
		envelopes.push(s(&created, "id"));
	}
	rpc(
		&state,
		&token,
		"budget",
		"setAllocations",
		json!({"entityId": entity, "month": 202605, "allocations": [
			{"envelopeId": envelopes[0], "allocatedMinor": 90_000},
			{"envelopeId": envelopes[1], "allocatedMinor": 20_000},
		]}),
	)
	.await;
	for (date, amount, envelope) in [
		("2026-05-03", -90_000, Some(&envelopes[0])),
		("2026-05-09", -26_500, Some(&envelopes[1])),
		("2026-05-12", -4_000, None),
		("2026-06-02", 150_000, None),
		("2026-06-04", -3_000, Some(&envelopes[1])),
	] {
		let lines = match envelope {
			Some(id) => json!([{"amountMinor": amount, "envelopeId": id}]),
			None => json!([]),
		};
		rpc(
			&state,
			&token,
			"transaction",
			"create",
			json!({"input": {
				"accountId": account,
				"date": date,
				"amountMinor": amount,
				"description": "Spend",
				"lines": lines,
			}}),
		)
		.await;
	}
	rpc(
		&state,
		&token,
		"budget",
		"setAllocations",
		json!({"entityId": entity, "month": 202606, "allocations": [
			{"envelopeId": envelopes[1], "allocatedMinor": 10_000},
		]}),
	)
	.await;
	let report = rpc(
		&state,
		&token,
		"report",
		"monthSummaries",
		json!({"entityId": entity, "fromMonth": 202605, "toMonth": 202606}),
	)
	.await;
	for (index, month) in [202605, 202606].into_iter().enumerate() {
		let plan = rpc(&state, &token, "budget", "getMonth", json!({"entityId": entity, "month": month})).await;
		let summary = &plan["summary"];
		for key in [
			"month",
			"incomeMinor",
			"uncategorizedMinor",
			"fxDifferenceMinor",
			"allocatedMinor",
			"activityMinor",
			"overspentLastMonthMinor",
			"assignedInFutureMinor",
			"readyToAssignMinor",
			"availableMinor",
		] {
			assert_eq!(summary[key], report[index][key], "{month} {key}");
		}
		assert_eq!(summary["totalAllocatedMinor"], summary["allocatedMinor"]);
		assert_eq!(summary["totalActivityMinor"], summary["activityMinor"]);
		assert_eq!(summary["totalAvailableMinor"], summary["availableMinor"]);
		for row in plan["envelopes"].as_array().unwrap() {
			assert_eq!(row["goalUnderfundedMinor"], row["underfundedMinor"]);
		}
	}
	let may = rpc(&state, &token, "budget", "getMonth", json!({"entityId": entity, "month": 202605})).await;
	assert_eq!(n(&may["summary"], "overspentCashMinor"), -6_500);
	assert_eq!(n(&may["summary"], "overspentCreditMinor"), 0);
}

/// Books (#519): in a ledger-mode book a new transactions-tracked account is
/// linked to a new ledger account in the same transaction, with its audit
/// entry; a valuation-tracked account is not.
#[tokio::test]
async fn a_ledger_book_links_new_money_accounts_but_not_valued_assets() {
	let (state, token) = person().await;
	let company = book(&state, &token, "company", "GBP").await;
	let read = rpc(&state, &token, "entity", "get", json!({"entityId": company})).await;
	assert_eq!(s(&read, "accountingMode"), "ledger");
	let current = rpc(
		&state,
		&token,
		"account",
		"create",
		json!({"entityId": company, "name": "Business current", "kind": "checking", "currencyCode": "GBP"}),
	)
	.await;
	let link = s(&current, "ledgerAccountId");
	let ledger = openbudget_db::LedgerAccount::query()
		.filter(|l| l.id.eq(Id::from_uuid(link.parse().unwrap())))
		.one(&state.db)
		.await
		.expect("linked ledger account");
	assert_eq!(ledger.name, "Business current");
	assert_eq!(ledger.kind, "asset");
	let events: Vec<_> = openbudget_db::AuditEvent::query()
		.filter(|a| a.action.eq("ledgerAccountCreated".to_owned()))
		.all(&state.db)
		.await
		.expect("events")
		.into_iter()
		.filter(|a| a.subject_id == Some(ledger.id.uuid()))
		.collect();
	assert_eq!(events.len(), 1);
	assert!(events[0].payload_json.contains(&s(&current, "id")));

	let before = openbudget_db::LedgerAccount::query().count(&state.db).await.expect("count");
	let property = rpc(
		&state,
		&token,
		"account",
		"create",
		json!({"entityId": company, "name": "Office", "kind": "property", "currencyCode": "GBP", "openingBalanceMinor": 1_000_000, "openingDate": "2026-03-01"}),
	)
	.await;
	assert!(property["ledgerAccountId"].is_null());
	assert_eq!(openbudget_db::LedgerAccount::query().count(&state.db).await.expect("count"), before);
}
