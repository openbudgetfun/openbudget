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
			let c = NewCategory {
				entity_id: b.e.id,
				name: format!("Category {i}"),
				sort_order: i,
				is_hidden: false,
			}
			.insert(b.db())
			.await
			.unwrap();
			env.push(
				NewEnvelope {
					entity_id: b.e.id,
					category_id: c.id,
					name: format!("Envelope {i}"),
					sort_order: 0,
					note: None,
					tax_category_code: None,
					default_ledger_account_id: None,
					is_hidden: false,
				}
				.insert(b.db())
				.await
				.unwrap()
				.id,
			);
		}
		Self { b, a, env }
	}

	async fn post(&self, a: &Account, d: &str, lines: &[(usize, i64)]) -> Transaction {
		let n = lines.iter().map(|(_, n)| n).sum();
		let mut t = self.b.movement(a, d, n).await;
		if a.currency_code == "EUR" {
			t.base_amount_minor = n * 5 / 4;
			t.fx_rate = "1.25".into();
			t.fx_rate_source = "manual".into();
			t.save(self.b.db()).await.unwrap();
		}
		for (i, &(env, amount)) in lines.iter().enumerate() {
			NewTransactionLine {
				transaction_id: t.id,
				amount_minor: amount,
				base_amount_minor: if a.currency_code == "EUR" {
					amount * 5 / 4
				} else {
					amount
				},
				envelope_id: self.env.get(env).copied(),
				ledger_account_id: None,
				tax_category_code: None,
				business_use_percent: None,
				sales_tax_minor: None,
				memo: None,
				sort_order: i as i32,
			}
			.insert(self.b.db())
			.await
			.unwrap();
		}
		t
	}

	async fn transfer(&self, peer: &Account, d: &str, n: i64, env: usize) {
		let mut a = self.post(&self.a, d, &[(env, -n)]).await;
		let mut b = self.post(peer, d, &[(2, n)]).await;
		for t in [&mut a, &mut b] {
			t.kind = "transfer".into();
			t.save(self.b.db()).await.unwrap();
		}
		NewTransfer {
			from_transaction_id: a.id,
			to_transaction_id: b.id,
		}
		.insert(self.b.db())
		.await
		.unwrap();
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
		let brokerage = p.b.account(&p.b.e, "property", "USD", 0).await;
		let other = entity(p.b.db(), p.b.user, 1).await;
		let second = p.b.account(&other, "checking", "USD", 0).await;
		let euro = p.b.cash("EUR", 0).await;
		let shop = NewPayee {
			entity_id: p.b.e.id,
			name: "Shop".into(),
		}
		.insert(p.b.db())
		.await
		.unwrap();
		p.post(&p.a, "2026-06-01", &[(2, 10000)]).await;
		p.post(&p.a, "2026-06-02", &[(0, -3000)]).await;
		p.post(&p.a, "2026-06-03", &[(0, -1000), (1, -2000)]).await;
		p.transfer(&savings, "2026-06-04", 5000, 2).await;
		p.transfer(&brokerage, "2026-06-05", 700, 0).await;
		p.transfer(&second, "2026-06-06", 200, 1).await;
		let mut t = p.post(&p.a, "2026-06-07", &[(0, -900)]).await;
		t.payee_id = Some(shop.id);
		t.save(p.b.db()).await.unwrap();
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
			NewMonthlyAllocation {
				entity_id: p.b.e.id,
				envelope_id: p.env[i],
				month: m,
				allocated_minor: n,
			}
			.insert(p.b.db())
			.await
			.unwrap();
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
			p.b.read("monthSummaries", json!({"fromMonth":m,"toMonth":m}))
				.await;
		assert_eq!(rows[i], v[0]);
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
