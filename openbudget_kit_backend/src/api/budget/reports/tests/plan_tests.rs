use super::*;

struct Plan {
	b: Book,
	a: Account,
	env: Vec<Id<Envelope>>,
}
impl Plan {
	async fn new() -> Self {
		let b = Book::new().await;
		let a = b.cash("USD", 0).await;
		let mut env = vec![];
		for i in 0..2 {
			let c = b
				.write(
					"category",
					"create",
					json!({"entityId":b.e.id,"name":format!("Category {i}")}),
				)
				.await;
			let envelope = b
				.write(
					"envelope",
					"create",
					json!({"categoryId":c["id"],"name":format!("Envelope {i}")}),
				)
				.await;
			env.push(parse_id(envelope["id"].as_str().unwrap(), "envelopeId").unwrap());
		}
		Self { b, a, env }
	}

	async fn post(&self, a: &Account, d: &str, lines: &[(usize, i64)]) -> Transaction {
		let n: i64 = lines.iter().map(|(_, n)| n).sum();
		let parts: Vec<_> = lines
			.iter()
			.filter_map(|(i, n)| {
				self.env
					.get(*i)
					.map(|id| json!({"envelopeId":id,"amountMinor":n}))
			})
			.collect();
		let mut input =
			json!({"accountId":a.id,"date":d,"amountMinor":n,"description":"Seed","lines":parts});
		if a.currency_code == "EUR" {
			input["fxRate"] = json!("1.25");
		}
		self.b.post(input).await
	}

	async fn transfer(&self, peer: &Account, d: &str, n: i64, env: usize) {
		let v=self.b.write("transaction","createTransfer",json!({"input":{"fromAccountId":self.a.id,"toAccountId":peer.id,"date":d,"fromAmountMinor":n,"envelopeId":self.env.get(env)}})).await;
		assert_eq!(v.as_array().unwrap().len(), 2);
	}

	async fn age_post(&self, ago: i64, n: i64) {
		self.post(&self.a, &ago_date(ago), &[(if n > 0 { 2 } else { 0 }, n)])
			.await;
	}

	async fn age(&self) -> Value {
		self.b.read("ageOfMoney", json!({})).await
	}

	async fn reporting() -> Self {
		let p = Self::new().await;
		let savings = p.b.cash("USD", 0).await;
		let v =
			p.b.write(
				"account",
				"create",
				json!({"entityId":p.b.e.id,"name":"Brokerage","kind":"checking","currencyCode":p.b.e.base_currency_code,"onBudget":false}),
			)
			.await;
		let id = parse_id(v["id"].as_str().unwrap(), "accountId").unwrap();
		let brokerage = Account::query()
			.filter(|a| a.id.eq(id))
			.one(p.b.db())
			.await
			.unwrap();
		let v=p.b.write("entity","create",json!({"name":"Other book","countryCode":"US","baseCurrencyCode":"USD","timeZone":"UTC","kind":"individual"})).await;
		let id = parse_id(v["id"].as_str().unwrap(), "entityId").unwrap();
		let other = Entity::query()
			.filter(|e| e.id.eq(id))
			.one(p.b.db())
			.await
			.unwrap();
		let second = p.b.account(&other, "checking", "USD", 0).await;
		let euro = p.b.cash("EUR", 0).await;
		let shop =
			p.b.write(
				"payee",
				"create",
				json!({"entityId":p.b.e.id,"name":"Shop"}),
			)
			.await;
		p.post(&p.a, "2026-06-01", &[(2, 10000)]).await;
		p.post(&p.a, "2026-06-02", &[(0, -3000)]).await;
		p.post(&p.a, "2026-06-03", &[(0, -1000), (1, -2000)]).await;
		p.transfer(&savings, "2026-06-04", 5000, 2).await;
		p.transfer(&brokerage, "2026-06-05", 700, 0).await;
		p.transfer(&second, "2026-06-06", 200, 1).await;
		p.b.post(json!({"accountId":p.a.id,"date":"2026-06-07","amountMinor":-900,"description":"Shop","payeeId":shop["id"],"lines":[{"amountMinor":-900,"envelopeId":p.env[0]}]})).await;
		p.post(&euro, "2026-06-08", &[(0, -1000)]).await;
		for (d, n) in [
			("2026-06-30", -400),
			("2026-05-31", -1500),
			("2026-07-01", -1200),
		] {
			p.post(&p.a, d, &[(0, n)]).await;
		}
		p
	}

	async fn spending(&self, g: &str, by_month: bool) -> Value {
		let v=self.b.read("spending",json!({"fromMonth":if by_month{202605}else{202606},"toMonth":if by_month{202607}else{202606},"grouping":g,"byMonth":by_month})).await;
		serde_json::from_value::<Vec<openbudget_api::SpendingRow>>(v.clone()).unwrap();
		v
	}

	async fn allocated() -> Self {
		let p = Self::new().await;
		let euro = p.b.cash("EUR", 0).await;
		for (m, i, n) in [(202606, 0, 30000), (202607, 1, 20000), (202608, 0, 10000)] {
			p.b.write("budget","setAllocations",json!({"entityId":p.b.e.id,"month":m,"allocations":[{"envelopeId":p.env[i],"allocatedMinor":n}]})).await;
		}
		for (d, i, n) in [
			("2026-06-01", 2, 100000),
			("2026-06-02", 0, -40000),
			("2026-07-01", 2, 50000),
			("2026-07-02", 1, -5000),
			("2026-08-31", 0, -7000),
			("2026-05-31", 0, -1500),
			("2026-09-01", 0, -9000),
		] {
			p.post(&p.a, d, &[(i, n)]).await;
		}
		p.post(&euro, "2026-06-03", &[(0, -1000)]).await;
		p
	}

	async fn months(&self) -> Value {
		self.b
			.read(
				"monthSummaries",
				json!({"fromMonth":202606,"toMonth":202608}),
			)
			.await
	}
}
fn ago_date(ago: i64) -> String {
	(now().date_naive() - Duration::days(ago)).to_string()
}

#[tokio::test]
async fn age_no_outflows() {
	let p = Plan::new().await;
	p.age_post(10, 1000).await;
	assert!(p.age().await.is_null());
}
#[tokio::test]
async fn age_fifo() {
	let p = Plan::new().await;
	p.age_post(10, 1000).await;
	p.age_post(5, -400).await;
	p.age_post(2, -600).await;
	assert_eq!(p.age().await, 7);
	let tx = p.b.db().begin().await.unwrap();
	assert_eq!(
		plan::age(&tx, p.b.e.id, now().date_naive()).await.unwrap(),
		7
	);
	tx.commit().await.unwrap();
}
#[tokio::test]
async fn age_split_lines_once() {
	let p = Plan::new().await;
	p.age_post(20, 1000).await;
	p.post(&p.a, &ago_date(10), &[(0, -300), (0, -400)]).await;
	p.age_post(5, -300).await;
	assert_eq!(p.age().await, 12);
}
#[tokio::test]
async fn age_366_excluded() {
	let p = Plan::new().await;
	p.age_post(366, 1000).await;
	p.age_post(0, -500).await;
	assert!(p.age().await.is_null());
	p.age_post(300, 1000).await;
	assert_eq!(p.age().await, 300);
}
#[tokio::test]
async fn age_365_included() {
	let p = Plan::new().await;
	p.age_post(365, 100).await;
	p.age_post(0, -100).await;
	assert_eq!(p.age().await, 365);
}
#[tokio::test]
async fn age_internal_transfer_ignored() {
	let p = Plan::new().await;
	p.age_post(20, 500).await;
	p.transfer(&p.b.cash("USD", 0).await, &ago_date(10), 500, 2)
		.await;
	p.age_post(0, -1000).await;
	assert_eq!(p.age().await, 20);
}
#[tokio::test]
async fn age_last_ten() {
	let p = Plan::new().await;
	p.age_post(30, 1000).await;
	for i in (0..12).rev() {
		p.age_post(i, -50).await
	}
	assert_eq!(p.age().await, 26);
}
async fn foreign(method: &str) {
	let b = Book::new().await;
	let e = b.foreign().await;
	assert_eq!(b.rpc(method,json!({"entityId":e.id.to_string(),"fromMonth":202606,"toMonth":202608,"grouping":"envelope","byMonth":false})).await.unwrap_err().code,"ForbiddenException");
}
#[tokio::test]
async fn age_foreign() {
	foreign("ageOfMoney").await
}
#[tokio::test]
async fn spending_foreign() {
	foreign("spending").await
}
#[tokio::test]
async fn summaries_foreign() {
	foreign("monthSummaries").await
}
#[tokio::test]
async fn spending_splits_fx_and_transfers() {
	let p = Plan::reporting().await;
	let v = p.spending("envelope", false).await;
	assert_eq!(
		values(&v, "name"),
		json!(["Envelope 0", "Envelope 1", "No envelope"])
	);
	assert_eq!(
		values(&v, "groupId"),
		json!([p.env[0].to_string(), p.env[1].to_string(), null])
	);
	assert_eq!(values(&v, "transactionCount"), json!([6, 2, 1]));
	assert_eq!(values(&v, "outflowMinor"), json!([-7250, -2200, 0]));
	assert_eq!(values(&v, "inflowMinor"), json!([0, 0, 10000]));
	assert_eq!(values(&v, "month"), json!([null, null, null]));
}
#[tokio::test]
async fn spending_boundary_months() {
	let p = Plan::reporting().await;
	let v = p.spending("envelope", true).await;
	assert_eq!(
		values(&v, "month"),
		json!([202605, 202606, 202606, 202606, 202607])
	);
	assert_eq!(v[0]["name"], "Envelope 0");
	assert_eq!(
		values(&v, "outflowMinor"),
		json!([-1500, -7250, -2200, 0, -1200])
	);
}
#[tokio::test]
async fn spending_category_payee_split_counts_once() {
	let p = Plan::reporting().await;
	let v = p.spending("category", false).await;
	assert_eq!(
		values(&v, "name"),
		json!(["Category 0", "Category 1", "No category"])
	);
	assert_eq!(values(&v, "outflowMinor"), json!([-7250, -2200, 0]));
	assert_eq!(v[2]["inflowMinor"], 10000);
	let v = p.spending("payee", false).await;
	assert_eq!(values(&v, "name"), json!(["No payee", "Shop"]));
	assert_eq!(values(&v, "outflowMinor"), json!([-8550, -900]));
	assert_eq!(v[0]["inflowMinor"], 10000);
	assert_eq!(values(&v, "transactionCount"), json!([7, 1]));
}
#[tokio::test]
async fn spending_empty() {
	assert_eq!(
		Plan::new().await.spending("envelope", false).await,
		json!([])
	)
}
#[tokio::test]
async fn spending_endpoint() {
	let p = Plan::reporting().await;
	let v = p.spending("envelope", false).await;
	assert_eq!(values(&v, "outflowMinor"), json!([-7250, -2200, 0]))
}

#[tokio::test]
async fn summaries_match_single_month_base_amounts() {
	let p = Plan::allocated().await;
	let rows = p.months().await;
	assert_eq!(values(&rows, "month"), json!([202606, 202607, 202608]));
	for (i, m) in (202606..=202608).enumerate() {
		let v =
			p.b.write("budget", "getMonth", json!({"entityId":p.b.e.id,"month":m}))
				.await;
		assert_eq!(rows[i].as_object().unwrap().len(), 12);
		for (key, value) in rows[i].as_object().unwrap() {
			assert_eq!(value, &v["summary"][key], "{m} {key}");
		}
	}
	for (k, want) in [
		("incomeMinor", [100000, 50000, 0]),
		("activityMinor", [-41250, -5000, -7000]),
		("allocatedMinor", [30000, 20000, 10000]),
		("overspentLastMonthMinor", [1500, 11250, 0]),
		("assignedInFutureMinor", [30000, 10000, 0]),
		("readyToAssignMinor", [38500, 77250, 77250]),
		("availableMinor", [-11250, 15000, 18000]),
		("uncategorizedMinor", [0; 3]),
		("fxDifferenceMinor", [0; 3]),
		("startingMinor", [0; 3]),
		("historyIncomeMinor", [0; 3]),
	] {
		assert_eq!(values(&rows, k), json!(want), "{k}");
	}
}
#[tokio::test]
async fn summaries_empty() {
	let p = Plan::new().await;
	let rows = p.months().await;
	assert_eq!(values(&rows, "month"), json!([202606, 202607, 202608]));
	for k in [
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
		assert_eq!(values(&rows, k), json!([0, 0, 0]))
	}
}
#[tokio::test]
async fn summaries_reversed() {
	let b = Book::new().await;
	assert_eq!(
		b.rpc(
			"monthSummaries",
			json!({"fromMonth":202608,"toMonth":202606})
		)
		.await
		.unwrap_err()
		.code,
		"ValidationException"
	)
}
#[tokio::test]
async fn summaries_endpoint() {
	let p = Plan::allocated().await;
	let rows = p.months().await;
	let typed = serde_json::from_value::<Vec<openbudget_api::BudgetSummary>>(rows.clone()).unwrap();
	assert_eq!(values(&rows, "month"), json!([202606, 202607, 202608]));
	assert_eq!(typed[0].ready_to_assign_minor, 38500);
}

/// What an account already held, or already owed, when it was added was
/// neither earned nor spent that month.
#[tokio::test]
async fn a_balance_an_account_came_with_is_neither_income_nor_spending() {
	let p = Plan::new().await;
	for minor in [1_000, -300] {
		let mut opening = p.post(&p.a, "2026-06-03", &[(2, minor)]).await;
		opening.kind = "openingBalance".into();
		opening.save(p.b.db()).await.unwrap();
	}
	p.post(&p.a, "2026-06-04", &[(2, 50)]).await;
	p.post(&p.a, "2026-06-05", &[(2, -20)]).await;
	let month = json!({"fromMonth":202606,"toMonth":202606,"grouping":"envelope","byMonth":true});
	let months = p.b.read("monthSummaries", month.clone()).await;
	assert_eq!(values(&months, "incomeMinor"), json!([1_050]));
	assert_eq!(values(&months, "startingMinor"), json!([1_000]));
	let typed = serde_json::from_value::<Vec<openbudget_api::BudgetSummary>>(months).unwrap();
	assert_eq!(typed[0].earned_minor(), 50);
	let spending = p.b.read("spending", month).await;
	assert_eq!(values(&spending, "outflowMinor"), json!([-20]));
	assert_eq!(values(&spending, "inflowMinor"), json!([50]));
}

#[tokio::test]
async fn fiscal_boundary_refunds_and_fx_stay_in_their_calendar_month() {
	let p = Plan::new().await;
	p.post(&p.a, "2026-04-05", &[(0, -500)]).await;
	p.post(&p.a, "2026-04-06", &[(0, 100)]).await;
	p.post(&p.a, "2026-04-30", &[(2, -50)]).await;
	let mut fx = p.post(&p.a, "2026-04-30", &[(2, 45)]).await;
	fx.kind = "fxRevaluation".into();
	fx.save(p.b.db()).await.unwrap();
	p.post(&p.a, "2026-05-01", &[(2, 500)]).await;
	let v =
		p.b.read(
			"monthSummaries",
			json!({"fromMonth":202604,"toMonth":202605}),
		)
		.await;
	assert_eq!(values(&v, "incomeMinor"), json!([0, 500]));
	assert_eq!(values(&v, "uncategorizedMinor"), json!([-50, 0]));
	assert_eq!(values(&v, "fxDifferenceMinor"), json!([45, 0]));
	assert_eq!(values(&v, "activityMinor"), json!([-400, 0]));
	let spending =
		p.b.read(
			"spending",
			json!({"fromMonth":202604,"toMonth":202604,"grouping":"envelope","byMonth":true}),
		)
		.await;
	assert_eq!(spending[0]["outflowMinor"], -500);
	assert_eq!(spending[0]["inflowMinor"], 100);
}

#[tokio::test]
async fn by_month_and_month_require_the_declared_types() {
	let b = Book::new().await;
	for bad in [
		None,
		Some(Value::Null),
		Some(json!(0)),
		Some(json!("false")),
	] {
		let mut args = json!({"fromMonth":202606,"toMonth":202606,"grouping":"category"});
		if let Some(value) = bad {
			args["byMonth"] = value;
		}
		assert_eq!(
			b.rpc("spending", args).await.unwrap_err().code,
			"ValidationException"
		);
	}
	for value in [
		Value::Null,
		json!("202606"),
		json!(4294967296_i64 + 202606),
		json!(202613),
	] {
		assert_eq!(
			b.invoke(
				b.user,
				"budget",
				"getMonth",
				json!({"entityId":b.e.id,"month":value})
			)
			.await
			.unwrap_err()
			.code,
			"ValidationException"
		);
	}
	assert_eq!(
		b.invoke(b.user, "budget", "getMonth", json!({"entityId":b.e.id}))
			.await
			.unwrap_err()
			.code,
		"ValidationException"
	);
}

#[tokio::test]
async fn plan_and_report_refuse_gross_fx_outside_the_safe_range_even_when_net_is_safe() {
	for sign in [-1, 1] {
		let p = Plan::new().await;
		// Revaluations are system facts. Post through the register, then mark
		// their kind because the client cannot choose it.
		for n in [MAX_SAFE_MINOR * sign, -MAX_SAFE_MINOR * sign, sign] {
			let mut row = p.post(&p.a, "2026-06-01", &[(2, n)]).await;
			row.kind = "fxRevaluation".into();
			row.save(p.b.db()).await.unwrap();
		}
		let report =
			p.b.rpc(
				"monthSummaries",
				json!({"fromMonth":202606,"toMonth":202606}),
			)
			.await
			.unwrap_err();
		let plan =
			p.b.invoke(
				p.b.user,
				"budget",
				"getMonth",
				json!({"entityId":p.b.e.id,"month":202606}),
			)
			.await
			.unwrap_err();
		assert_eq!(report.code, "ValidationException");
		assert_eq!(plan.code, report.code);
		assert_eq!(plan.message, report.message);
	}
}

#[tokio::test]
async fn register_and_opening_use_the_same_long_market_legs() {
	let b = Book::new().await;
	b.rates(
		"2026-06-01",
		&[("EUR", "0.800000000000000000000000000000000000000001")],
	)
	.await;
	let a=b.write("account","create",json!({"entityId":b.e.id,"name":"Euro","kind":"checking","currencyCode":"EUR","onBudget":true,"openingDate":"2026-06-01","openingBalanceMinor":100})).await;
	b.post(json!({"accountId":a["id"],"date":"2026-06-01","amountMinor":100,"description":"Second","lines":[]})).await;
	let rows = Transaction::query()
		.filter(|t| t.entity_id.eq(b.e.id))
		.all(b.db())
		.await
		.unwrap();
	assert_eq!(rows.len(), 2);
	for row in rows {
		assert_eq!(row.base_amount_minor, 125);
		assert_eq!(row.fx_rate, "1.25");
		assert_eq!(row.fx_rate_source, "market");
		assert_eq!(row.fx_rate_date, midnight(day("2026-06-01")));
	}
}

#[tokio::test]
async fn plan_orders_tied_envelopes_by_category_then_id() {
	let p = Plan::new().await;
	let mut expected = vec![];
	for mut c in Category::query()
		.filter(|c| c.entity_id.eq(p.b.e.id))
		.all(p.b.db())
		.await
		.unwrap()
	{
		p.b.write(
			"envelope",
			"create",
			json!({"categoryId":c.id,"name":"Second"}),
		)
		.await;
		c.sort_order = 0;
		c.save(p.b.db()).await.unwrap();
	}
	for mut e in Envelope::query()
		.filter(|e| e.entity_id.eq(p.b.e.id))
		.all(p.b.db())
		.await
		.unwrap()
	{
		e.sort_order = 0;
		e.save(p.b.db()).await.unwrap();
		expected.push((e.category_id.to_string(), e.id.to_string()));
	}
	expected.sort();
	assert_eq!(expected.len(), 4);
	let plan =
		p.b.write(
			"budget",
			"getMonth",
			json!({"entityId":p.b.e.id,"month":202606}),
		)
		.await;
	let planning = serde_json::to_value(
		super::super::super::month_for(&p.b.state, &p.b.e, 202606)
			.await
			.unwrap(),
	)
	.unwrap();
	for v in [plan, planning] {
		assert_eq!(
			values(&v["categories"], "id"),
			json!([expected[0].0, expected[2].0])
		);
		let ids: Vec<_> = v["envelopes"]
			.as_array()
			.unwrap()
			.iter()
			.map(|e| e["envelope"]["id"].as_str().unwrap())
			.collect();
		assert_eq!(
			ids,
			expected
				.iter()
				.map(|(_, id)| id.as_str())
				.collect::<Vec<_>>()
		);
	}
}

pub(super) async fn overflowing_import(b: Book) {
	let a = b.cash("USD", 0).await;
	// Model an import with values the register would reject. The aggregate is
	// wider than i64, even before applying the stricter minor-unit limit.
	for _ in 0..2 {
		let row = b.movement(&a, "2026-06-01", 1).await;
		let mut line = TransactionLine::query()
			.filter(|l| l.transaction_id.eq(row.id))
			.one(b.db())
			.await
			.unwrap();
		line.base_amount_minor = i64::MAX;
		line.save(b.db()).await.unwrap();
	}
	for method in ["spending", "monthSummaries"] {
		let error = b
			.rpc(
				method,
				json!({"fromMonth":202606,"toMonth":202606,"grouping":"envelope","byMonth":true}),
			)
			.await
			.unwrap_err();
		assert_eq!(error.code, "ValidationException", "{error:?}");
	}
	let error = b
		.invoke(
			b.user,
			"budget",
			"getMonth",
			json!({"entityId":b.e.id,"month":202606}),
		)
		.await
		.unwrap_err();
	assert_eq!(error.code, "ValidationException", "{error:?}");
}

#[tokio::test]
async fn sqlite_integer_sum_overflow_is_a_validation_error() {
	overflowing_import(Book::new().await).await;
}
