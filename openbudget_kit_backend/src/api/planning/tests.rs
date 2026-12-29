use chrono::Datelike;
use chrono::Duration;
use chrono::Months;
use chrono::NaiveDate as Day;
use openbudget_db::*;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use super::service::*;
use super::*;

fn day(s: &str) -> Day {
	s.parse().unwrap()
}
fn now() -> Time {
	"2026-06-15T12:00:00Z".parse().unwrap()
}
fn values(rows: &Value, key: &str) -> Value {
	Value::Array(
		rows.as_array()
			.unwrap()
			.iter()
			.map(|r| r[key].clone())
			.collect(),
	)
}

async fn state() -> BackendState {
	BackendState::new_with_providers(
		open_in_memory().await.unwrap(),
		"https://app.openbudget.test",
		b"synthetic-planning-test-signing-key",
		None,
		|_| None,
	)
	.unwrap()
}
async fn user(db: &Db) -> User {
	let uuid = Uuid::new_v4();
	db.execute(Statement {
		sql: if db.dialect() == openbudget_db::Dialect::Postgres {
			"INSERT INTO auth.accounts(id,created_at) VALUES ($1,$2)"
		} else {
			"INSERT INTO auth_accounts(id,created_at) VALUES (?1,?2)"
		}
		.into(),
		args: vec![
			openbudget_db::Value::Uuid(uuid),
			openbudget_db::Value::Timestamp(now()),
		],
	})
	.await
	.unwrap();
	Id::from_uuid(uuid)
}
async fn entity(db: &Db, owner_id: User, n: i32) -> Entity {
	NewEntity {
		owner_id,
		name: format!("Book {n}"),
		kind: "individual".into(),
		base_currency_code: "GBP".into(),
		country_code: "GB".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: n,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(db)
	.await
	.unwrap()
}

struct Book {
	state: BackendState,
	user: User,
	e: Entity,
}
impl Book {
	async fn new() -> Self {
		let state = state().await;
		let user = user(&state.db).await;
		let e = entity(&state.db, user, 0).await;
		Self { state, user, e }
	}

	fn db(&self) -> &Db {
		&self.state.db
	}

	async fn foreign(&self) -> Entity {
		entity(self.db(), user(self.db()).await, 9).await
	}

	async fn account(&self, e: &Entity, kind: &str, code: &str, n: i64) -> Account {
		let valuation = matches!(kind, "crypto" | "property");
		NewAccount {
			entity_id: e.id,
			name: format!("{code} {kind}"),
			kind: kind.into(),
			currency_code: code.into(),
			balance_source: if valuation {
				"valuations"
			} else {
				"transactions"
			}
			.into(),
			balance_minor: n,
			on_budget: !valuation,
			institution_id: None,
			plaid_connection_id: None,
			plaid_account_id: None,
			reported_balance_minor: None,
			reported_balance_at: None,
			ledger_account_id: None,
			reconciled_through_date: None,
			note: None,
			sort_order: 0,
			closed_at: None,
		}
		.insert(self.db())
		.await
		.unwrap()
	}

	async fn cash(&self, code: &str, n: i64) -> Account {
		self.account(&self.e, "checking", code, n).await
	}

	async fn movement(&self, a: &Account, d: &str, n: i64) -> Transaction {
		let date = midnight(day(d));
		NewTransaction {
			entity_id: a.entity_id,
			account_id: a.id,
			date,
			amount_minor: n,
			base_amount_minor: n,
			fx_rate: "1".into(),
			fx_rate_date: date,
			fx_rate_source: "identity".into(),
			kind: "standard".into(),
			status: "cleared".into(),
			flag: None,
			payee_id: None,
			description: "Seed".into(),
			memo: None,
			external_id: None,
			recurring_transaction_id: None,
			revision: 0,
		}
		.insert(self.db())
		.await
		.unwrap()
	}

	async fn rates(&self, d: &str, extra: &[(&str, &str)]) {
		seed(
			self.db(),
			d,
			"USD",
			"1",
			midnight(day(d)) + Duration::hours(2),
		)
		.await;
		for &(c, r) in extra {
			seed(self.db(), d, c, r, midnight(day(d)) + Duration::hours(2)).await
		}
	}

	async fn rpc(&self, ep: &str, m: &str, mut v: Value) -> Result<Value> {
		if v["entityId"].is_null() && !matches!((ep, m), ("notice", "delete" | "update")) {
			v["entityId"] = json!(self.e.id.to_string());
		}
		Box::pin(call(&self.state, self.user, ep, m, &v)).await
	}

	async fn run(&self, ep: &str, m: &str, v: Value) -> Value {
		self.rpc(ep, m, v).await.unwrap()
	}

	async fn invalid(&self, ep: &str, m: &str, v: Value) {
		assert_eq!(
			self.rpc(ep, m, v).await.unwrap_err().code,
			"ValidationException"
		)
	}

	async fn guide(&self, name: &str, mut args: Value) -> Result<Value> {
		args["entityId"] = json!(self.e.id.to_string());
		Box::pin(guide_call(&self.state, self.user, true, name, &args)).await
	}

	async fn apply(&self, v: &Value) {
		let id = parse_id::<AgentProposal>(v["proposalId"].as_str().unwrap(), "id").unwrap();
		let row = AgentProposal::query()
			.filter(|p| p.id.eq(id))
			.one(self.db())
			.await
			.unwrap();
		apply_planning_proposal(&self.state, self.user, &row)
			.await
			.unwrap();
	}

	async fn household() -> (Self, Vec<String>) {
		let b = Self::new().await;
		let a = b.cash("GBP", 4_800_000).await;
		let cat = NewCategory {
			entity_id: b.e.id,
			name: "Monthly".into(),
			sort_order: 0,
			is_hidden: false,
		}
		.insert(b.db())
		.await
		.unwrap();
		let mut ids = vec![];
		let now = today(&b.e).unwrap();
		for (name, n) in [
			("Rent", -110000),
			("Groceries", -40000),
			("Eating out", -30000),
			("Holidays", -20000),
			("Salary", 300000),
		] {
			let env = if n < 0 {
				let row = NewEnvelope {
					entity_id: b.e.id,
					category_id: cat.id,
					name: name.into(),
					sort_order: ids.len() as i32,
					note: None,
					tax_category_code: None,
					default_ledger_account_id: None,
					is_hidden: false,
				}
				.insert(b.db())
				.await
				.unwrap();
				ids.push(row.id.to_string());
				Some(row.id)
			} else {
				None
			};
			for back in 1..=3 {
				let date = now.with_day(2).unwrap() - Months::new(back);
				let t = b.movement(&a, &date.to_string(), n).await;
				NewTransactionLine {
					transaction_id: t.id,
					amount_minor: n,
					base_amount_minor: n,
					envelope_id: env,
					ledger_account_id: None,
					tax_category_code: None,
					business_use_percent: None,
					sales_tax_minor: None,
					memo: None,
					sort_order: 0,
					filing: None,
				}
				.insert(b.db())
				.await
				.unwrap();
			}
		}
		b.movement(&a, &now.to_string(), 4_500_000).await;
		(b, ids)
	}
}
async fn seed(db: &Db, d: &str, c: &str, r: &str, fetched_at: Time) {
	NewFxRate {
		rate_date: midnight(day(d)),
		currency_code: c.into(),
		rate: r.into(),
		provider: "currencyapi".into(),
		fetched_at,
	}
	.insert(db)
	.await
	.unwrap();
}

// The unified router builds a large dispatcher future in debug builds.
// Keep that stack allocation local to the full HTTP integration tests.
async fn request(app: axum::Router, req: axum::http::Request<axum::body::Body>) -> Response {
	use tower::ServiceExt;

	let runtime = tokio::runtime::Handle::current();
	let (send, receive) = tokio::sync::oneshot::channel();
	let thread = std::thread::Builder::new()
		.stack_size(8 * 1024 * 1024)
		.spawn(move || {
			let response = runtime.block_on(app.oneshot(req)).unwrap();
			send.send(response).unwrap();
		})
		.unwrap();
	let response = receive.await.unwrap();
	thread.join().unwrap();
	response
}

fn travel(cost: i64) -> Value {
	json!({
		"request": {
			"kind": "travel", "title": "Visit 10 countries", "answers": {
				"trips": 10, "costPerTrip": cost}, "months": 12}
	})
}
fn find<'a>(v: &'a Value, k: &str, id: &str) -> &'a Value {
	v.as_array().unwrap().iter().find(|x| x[k] == id).unwrap()
}
fn has(v: &Value, k: &str, id: &str) -> bool {
	v.as_array().unwrap().iter().any(|x| x[k] == id)
}
#[tokio::test]
async fn every_template_and_goals_the_spending_points_to() {
	let (b, _) = Book::household().await;
	let r = b.run("goal", "start", json!({})).await;
	decode::<openbudget_api::GoalStartView>(&r).unwrap();
	assert_eq!(r["currencyCode"], "GBP");
	assert_eq!(
		values(&r["templates"], "kind"),
		json!(openbudget_api::LifeGoalKind::ALL)
	);
	assert_eq!(
		values(&r["templates"][0]["inputs"], "id"),
		json!(["trips", "costPerTrip"])
	);
	assert_eq!(r["essentialsMonthlyMinor"], 150000);
	assert_eq!(
		values(&r["suggestions"], "kind"),
		json!(["travel", "firstHome", "invest"])
	);
}
#[tokio::test]
async fn plans_travel_from_the_ledger() {
	let (b, ids) = Book::household().await;
	let p = b.run("goal", "plan", travel(80000)).await;
	decode::<openbudget_api::GoalPlanView>(&p).unwrap();
	assert_eq!(p["targetMinor"], 800000);
	assert_eq!(p["monthlyNeededMinor"], 66667);
	assert_eq!(p["surplusNowMinor"], 100000);
	assert_eq!(p["pace"], "onTrack");
	assert_eq!(p["adjustments"], json!([]));
	assert_eq!(p["monthsAtCurrentPace"], 8);
	assert!(!p["workings"].as_array().unwrap().is_empty());
	assert_eq!(p["disclaimerKey"], "gb");
	let q = &p["spendingQuestions"];
	assert_eq!(values(q, "name"), json!(["Eating out", "Holidays"]));
	assert_eq!(q[0]["envelopeId"], ids[2]);
	assert_eq!(q[0]["questionKey"], format!("spending.{}", ids[2]));
	assert!(q[0]["enjoys"].is_null());
}
#[tokio::test]
async fn trims_what_the_person_does_not_enjoy_first() {
	let (b, ids) = Book::household().await;
	let key = format!("spending.{}", ids[3]);
	let answer = |yes| json!({"questionKey":key,"yes":yes});
	b.run("goal", "answer", answer(true)).await;
	let p = b.run("goal", "plan", travel(138000)).await;
	assert_eq!(p["gapMinor"], 15000);
	assert_eq!(p["pace"], "needsTrims");
	assert_eq!(values(&p["adjustments"], "name"), json!(["Eating out"]));
	assert_eq!(p["adjustments"][0]["trimMinor"], 15000);
	assert_eq!(p["spendingQuestions"][1]["enjoys"], true);
	b.run("goal", "answer", answer(false)).await;
	let prefs = b.run("purchase", "listPreferences", json!({})).await;
	assert_eq!(values(&prefs, "questionKey"), json!([key]));
	assert!(
		prefs[0]["statement"]
			.as_str()
			.unwrap()
			.contains("spend less on Holidays")
	);
}
#[tokio::test]
async fn a_million_in_ten_years_needs_income() {
	let (b, _) = Book::household().await;
	let r = b
		.run(
			"goal",
			"plan",
			json!({
				"request": {
					"kind": "savingsTarget", "answers": {
						"target": 100000000}, "savedMinor": 4800000}
			}),
		)
		.await;
	assert_eq!(r["title"], "Reach a savings target");
	assert_eq!(r["months"], 120);
	assert_eq!(r["pace"], "needsIncome");
	assert!(r["incomeNeededMinor"].as_i64().unwrap() > 500000);
	assert!(r["monthsAtCurrentPace"].as_i64().unwrap() > 120);
	assert!(has(&r["signposts"], "id", "moneyhelper-debt-save-invest"));
}
fn investment() -> Value {
	json!({"request":{"kind":"invest","answers":{"target":1200000}}})
}
#[tokio::test]
async fn investing_shows_illustrations_and_is_not_advice() {
	let (b, _) = Book::household().await;
	let r = b.run("goal", "plan", investment()).await;
	assert_eq!(
		values(&r["illustrations"], "rateBps"),
		json!([200, 500, 800])
	);
	for t in ["not a recommendation", "fall as well as rise"] {
		assert!(r["assumptions"].to_string().contains(t))
	}
	assert_eq!(values(&r["sources"], "id"), json!(["fca-projection-rates"]));
	assert_eq!(r["sources"][0]["grade"], "secondary");
}
#[tokio::test]
async fn safety_net_uses_the_bills() {
	let (b, _) = Book::household().await;
	assert_eq!(
		b.run(
			"goal",
			"plan",
			json!({"request":{"kind":"emergencyFund","answers":{}}})
		)
		.await["targetMinor"],
		450000
	);
}
#[tokio::test]
async fn refuses_missing_figures_and_zero_months() {
	let b = Book::new().await;
	b.invalid(
		"goal",
		"plan",
		json!({"request":{"kind":"firstHome","answers":{}}}),
	)
	.await;
	let mut req = travel(80000);
	req["request"]["months"] = json!(0);
	b.invalid("goal", "plan", req).await;
}
#[tokio::test]
async fn saves_a_goal_as_an_envelope_with_a_target_date() {
	let (b, _) = Book::household().await;
	let r = b.run("goal", "save", travel(80000)).await;
	decode::<openbudget_api::LifeGoalView>(&r).unwrap();
	let g = &r["goal"];
	assert_eq!(g["title"], "Visit 10 countries");
	assert_eq!(g["currencyCode"], "GBP");
	assert_eq!(r["envelopeName"], g["title"]);
	assert_eq!(r["savedMinor"], 0);
	assert_eq!(r["monthsLeft"], 12);
	assert_eq!(r["monthlyNeededMinor"], 66667);
	assert_eq!(r["pace"], "onTrack");
	let id = parse_id::<Envelope>(g["envelopeId"].as_str().unwrap(), "id").unwrap();
	let env = Envelope::query()
		.filter(|x| x.id.eq(id))
		.one(b.db())
		.await
		.unwrap();
	let category = Category::query()
		.filter(|c| c.id.eq(env.category_id))
		.one(b.db())
		.await
		.unwrap();
	assert_eq!(category.name, "Goals");
	let target = || EnvelopeGoal::query().filter(|x| x.envelope_id.eq(id));
	let t = target().one(b.db()).await.unwrap();
	assert_eq!(t.kind, "targetByDate");
	assert_eq!(t.amount_minor, 800000);
	assert_eq!(json!(t.target_date), g["targetDate"]);
	let second = b
		.run(
			"goal",
			"save",
			json!({
				"request": {
					"kind": "custom", "title": "New laptop", "answers": {
						"target": 150000}, "months": 6}
			}),
		)
		.await;
	let id2 = parse_id::<Envelope>(second["goal"]["envelopeId"].as_str().unwrap(), "id").unwrap();
	assert_eq!(
		Envelope::query()
			.filter(|x| x.id.eq(id2))
			.one(b.db())
			.await
			.unwrap()
			.category_id,
		category.id
	);
	let listed = b.run("goal", "list", json!({})).await;
	assert_eq!(listed.as_array().unwrap().len(), 2);
	assert_eq!(listed[0]["goal"]["id"], second["goal"]["id"]);
	let mut req = travel(100000);
	req["id"] = g["id"].clone();
	assert_eq!(
		b.run("goal", "save", req).await["goal"]["envelopeId"],
		g["envelopeId"]
	);
	assert_eq!(target().one(b.db()).await.unwrap().amount_minor, 1000000);
	b.run("goal", "delete", json!({"id":g["id"]})).await;
	assert_eq!(
		b.run("goal", "list", json!({}))
			.await
			.as_array()
			.unwrap()
			.len(),
		1
	);
	assert!(
		Envelope::query()
			.filter(|x| x.id.eq(id))
			.first(b.db())
			.await
			.unwrap()
			.is_some()
	);
	assert!(target().first(b.db()).await.unwrap().is_none());
}
#[tokio::test]
async fn ranks_income_ideas_by_enjoyment() {
	let (b, _) = Book::household().await;
	let ideas = b.run("goal", "incomeIdeas", json!({})).await;
	decode::<openbudget_api::IncomeIdeasView>(&ideas).unwrap();
	assert_eq!(ideas["countryCode"], "GB");
	assert_eq!(ideas["ideas"][0]["id"], "pay-review");
	assert_eq!(ideas["payBenchmarks"].as_array().unwrap().len(), 28);
	assert!(ideas["sectorId"].is_null());
	assert!(
		find(&ideas["ideas"], "id", "tutoring")["taxNote"]
			.to_string()
			.contains("£1,000")
	);
	assert!(has(&ideas["sources"], "id", "findtutors-2026"));
	for (key, yes) in [("income.streaming", true), ("income.pay-review", false)] {
		b.run("goal", "answer", json!({"questionKey":key,"yes":yes}))
			.await;
	}
	b.run(
		"goal",
		"setSector",
		json!({"benchmarkId":"gb.industry.education"}),
	)
	.await;
	let r = b.run("goal", "incomeIdeas", json!({})).await;
	assert_eq!(r["ideas"][0]["id"], "streaming");
	assert_eq!(r["ideas"][0]["enjoys"], true);
	assert_eq!(r["ideas"][9]["id"], "pay-review");
	assert_eq!(r["sectorId"], "gb.industry.education");
	b.run("goal", "setSector", json!({"benchmarkId":null}))
		.await;
	assert!(b.run("goal", "incomeIdeas", json!({})).await["sectorId"].is_null());
	b.invalid(
		"goal",
		"answer",
		json!({"questionKey":"income.lottery","yes":true}),
	)
	.await;
	b.invalid("goal", "setSector", json!({"benchmarkId":"gb.nonsense"}))
		.await;
}
#[tokio::test]
async fn outside_uk_no_uk_figures_or_sources() {
	let mut b = Book::new().await;
	b.e.country_code = "US".into();
	b.e.base_currency_code = "USD".into();
	b.e.save(&b.state.db).await.unwrap();
	let r = b.run("goal", "incomeIdeas", json!({})).await;
	assert_eq!(r["countryCode"], "US");
	assert_eq!(r["payBenchmarks"][0]["currencyCode"], "USD");
	for i in r["ideas"].as_array().unwrap() {
		assert!(!i["earnings"].to_string().contains('£'));
		assert!(i["taxNote"].is_null());
		assert!(!i["sourceIds"].to_string().contains("hmrc-online-income"))
	}
	for id in ["bls-oews-2025", "twitch-monetization-2026"] {
		assert!(has(&r["sources"], "id", id))
	}
	assert!(!has(&r["sources"], "countryCode", "GB"));
	let p = b.run("goal", "plan", investment()).await;
	assert_eq!(values(&p["sources"], "id"), json!(["fca-projection-rates"]));
	assert_eq!(p["signposts"], json!([]))
}
#[tokio::test]
async fn guide_plans_goals_and_proposes_one() {
	let (b, _) = Book::household().await;
	for name in [
		"list_goal_templates",
		"plan_goal",
		"list_life_goals",
		"get_income_ideas",
		"propose_set_goal",
	] {
		assert!(guide_names(true).any(|n| n == name))
	}
	assert!(!guide_names(false).any(|n| n == "propose_set_goal"));
	let r = b.guide("list_goal_templates", json!({})).await.unwrap();
	assert_eq!(r["templates"].as_array().unwrap().len(), 7);
	let mut args = travel(80000)["request"].clone();
	let p = b.guide("plan_goal", args.clone()).await.unwrap();
	assert!(p.get("error").is_none());
	assert_eq!(p["monthlyNeededMinor"], 66667);
	assert_eq!(p["disclaimerKey"], "gb");
	assert!(
		b.guide("plan_goal", json!({"kind":"yacht"}))
			.await
			.unwrap_err()
			.message
			.contains("kind")
	);
	assert_eq!(
		b.guide("get_income_ideas", json!({})).await.unwrap()["ideas"]
			.as_array()
			.unwrap()
			.len(),
		10
	);
	args["title"] = json!("See 10 countries");
	let proposal = b.guide("propose_set_goal", args).await.unwrap();
	assert_eq!(proposal["status"], "pending");
	assert_eq!(
		proposal["summary"],
		"Set the goal \"See 10 countries\": £8,000.00 in 12 months, saving £666.67 a month."
	);
	assert_eq!(b.run("goal", "list", json!({})).await, json!([]));
	b.apply(&proposal).await;
	let list = b.run("goal", "list", json!({})).await;
	assert_eq!(list[0]["goal"]["title"], "See 10 countries");
	assert!(!list[0]["goal"]["envelopeId"].is_null());
	assert_eq!(
		b.guide("list_life_goals", json!({})).await.unwrap()["goals"]
			.as_array()
			.unwrap()
			.len(),
		1
	);
}

fn idea(id: &str) -> Value {
	json!({"request":{"ideaId":id,"answers":{},"changes":[]}})
}
#[tokio::test]
async fn every_idea_with_choices_in_budget_currency() {
	let (b, _) = Book::household().await;
	b.rates(&today(&b.e).unwrap().to_string(), &[("GBP", "0.8")])
		.await;
	let r = b.run("imagine", "start", json!({})).await;
	decode::<openbudget_api::ImagineStartView>(&r).unwrap();
	assert_eq!(r["currencyCode"], "GBP");
	assert_eq!(r["taxSupported"], true);
	assert_eq!(r["monthlyIncomeMinor"], 300000);
	assert_eq!(r["monthlySpendingMinor"], 200000);
	assert_eq!(r["cashMinor"], 4800000);
	assert_eq!(
		values(&r["ideas"], "id"),
		json!([
			"million",
			"raise",
			"dreamJob",
			"footballer",
			"fourDayWeek",
			"yearOff",
			"buildHouse",
			"buildCity"
		])
	);
	let football = &r["ideas"][3]["inputs"];
	assert_eq!(football.as_array().unwrap().len(), 1);
	let levels = &football[0]["choices"];
	assert_eq!(levels[0]["amountMinor"], 60000 * 52 * 100);
	let mls = find(levels, "id", "mlsMinimum");
	assert_eq!(mls["referenceCurrencyCode"], "USD");
	assert_eq!(mls["amountMinor"], 8320000);
	assert!(
		!r["ideas"][2]["inputs"][0]["choices"]
			.as_array()
			.unwrap()
			.is_empty()
	);
	assert!(!r["sources"].as_array().unwrap().is_empty());
	assert_eq!(r["disclaimerKey"], "gb");
}
#[tokio::test]
async fn earning_a_million_shows_tax_and_whole_month() {
	let (b, _) = Book::household().await;
	let r = b.run("imagine", "future", idea("million")).await;
	decode::<openbudget_api::ImaginedFutureView>(&r).unwrap();
	assert_eq!(r["title"], "What if I earned a million a year?");
	assert_eq!(values(&r["changes"], "kind"), json!(["salary"]));
	let p = &r["takeHomeImagined"];
	assert_eq!(p["grossAnnualMinor"], 100000000);
	assert_eq!(p["netAnnualMinor"], 54178640);
	assert!(!p["taxYearLabel"].as_str().unwrap().is_empty());
	assert_eq!(r["grossEstimated"], true);
	assert_eq!(r["todayGrossAnnualMinor"], 4511200);
	for section in ["pay", "deduction", "takeHome", "needs", "wants"] {
		assert!(has(&r["budget"], "section", section))
	}
	let left = find(&r["budget"], "section", "leftOver");
	assert_eq!(left["todayMinor"], 100000);
	assert!(left["imaginedMinor"].as_i64().unwrap() > 4000000);
	assert_eq!(r["years"].as_array().unwrap().len(), 11);
	assert_eq!(r["disclaimerKey"], "gb");
	assert!(!r["notes"].as_array().unwrap().is_empty());
}
#[tokio::test]
async fn city_needs_a_rate_and_says_the_pay_it_takes() {
	let (b, _) = Book::household().await;
	b.invalid("imagine", "future", idea("buildCity")).await;
	b.rates(&today(&b.e).unwrap().to_string(), &[("GBP", "0.8")])
		.await;
	let mut req = idea("buildCity");
	req["request"]["answers"]["residents"] = json!(1000);
	let r = b.run("imagine", "future", req).await;
	assert_eq!(
		values(&r["bigCosts"], "amountMinor"),
		json!([6400000000i64])
	);
	let cost = &r["bigCosts"][0];
	assert_eq!(cost["targetMonths"], 360);
	assert!(cost["grossAnnualNeededMinor"].as_i64().unwrap() > 100000000);
	assert!(r["notes"].to_string().contains("converted at"));
	assert_eq!(values(&r["sources"], "id"), json!(["telosa"]));
}
#[tokio::test]
async fn keeps_lists_and_forgets_a_future() {
	let (b, _) = Book::household().await;
	let mut req = idea("fourDayWeek");
	req["request"]["title"] = json!("Four days and a house");
	req["request"]["changes"] = json!([{"kind":"bigCost","label":"a cabin","amountMinor":15000000,"bps":0,"startMonth":0,"months":120,"work":"employed","essential":false,"keepsValue":true}]);
	let kept = b.run("imagine", "save", req.clone()).await;
	assert_eq!(kept["title"], "Four days and a house");
	assert!(kept["takeHomeMonthlyMinor"].as_i64().unwrap() < 300000);
	let rows = b.run("imagine", "list", json!({})).await;
	assert_eq!(values(&rows, "id"), json!([kept["id"]]));
	let again = decode::<openbudget_api::ImaginedScenario>(&rows[0])
		.unwrap()
		.request()
		.unwrap();
	assert_eq!(again.changes.len(), 1);
	assert_eq!(again.changes[0].label, "a cabin");
	req["id"] = kept["id"].clone();
	req["request"]["title"] = json!("Cabin");
	let renamed = b.run("imagine", "save", req).await;
	assert_eq!(renamed["id"], kept["id"]);
	assert_eq!(renamed["title"], "Cabin");
	b.run("imagine", "delete", json!({"id":kept["id"]})).await;
	assert_eq!(b.run("imagine", "list", json!({})).await, json!([]));
}
#[tokio::test]
async fn refuses_nothing_to_imagine_and_bad_figures() {
	let b = Book::new().await;
	b.invalid(
		"imagine",
		"future",
		json!({"request":{"answers":{},"changes":[]}}),
	)
	.await;
	let mut req = idea("million");
	req["request"]["years"] = json!(99);
	b.invalid("imagine", "future", req).await;
}
#[tokio::test]
async fn guide_imagines_futures_and_estimates_take_home() {
	let (b, _) = Book::household().await;
	for name in ["list_imagine_ideas", "imagine_future", "estimate_take_home"] {
		assert!(guide_names(false).any(|n| n == name))
	}
	let p = b
		.guide("estimate_take_home", json!({"grossAnnualMinor":100000000}))
		.await
		.unwrap();
	assert_eq!(p["netAnnualMinor"], 54178640);
	assert_eq!(p["disclaimerKey"], "gb");
	let r=b.guide("imagine_future",json!({
		"title": "The raise",
		"changes": [
			{"kind": "raise", "label": "A 20% raise", "bps": 2000}, {"kind": "newCost", "label": "A nicer flat", "amountMinor": 30000, "essential": true}]
	})).await.unwrap();
	assert!(r.get("error").is_none());
	assert_eq!(r["title"], "The raise");
	assert_eq!(r["disclaimerKey"], "gb");
	assert!(!r["notes"].as_array().unwrap().is_empty());
	assert!(
		b.guide(
			"imagine_future",
			json!({"changes":[{"kind":"lottery","label":"Win"}]})
		)
		.await
		.unwrap_err()
		.message
		.contains("kind")
	);
}

#[derive(Default)]
struct Index {
	asked: std::sync::Mutex<Vec<String>>,
	down: bool,
}
impl prices::Index for Index {
	async fn get(&self, url: &str) -> Result<(u16, String)> {
		self.asked.lock().unwrap().push(url.to_owned());
		if self.down {
			return Ok((503, "down".into()));
		}
		if !url.ends_with("2026-09.json") {
			return Ok((404, String::new()));
		}
		Ok((200,r#"{"result":{"primaryTopic":{"averagePrice":220123,"averagePriceFirstTimeBuyer":181500,"percentageAnnualChange":3.2,"refMonth":"2026-09","refRegion":{"label":[{"_lang":"en","_value":"North West"}]}}}}"#.into()))
	}
}
fn december() -> Time {
	midnight(day("2026-12-06"))
}
#[tokio::test]
async fn latest_published_month_in_pence_and_basis_points() {
	let index = Index::default();
	let r = prices::fetch(&index, "", "north-west", december())
		.await
		.unwrap();
	assert_eq!(
		*index.asked.lock().unwrap(),
		[
			"/data/ukhpi/region/north-west/month/2026-11.json",
			"/data/ukhpi/region/north-west/month/2026-10.json",
			"/data/ukhpi/region/north-west/month/2026-09.json"
		]
	);
	assert_eq!(r["regionName"], "North West");
	assert_eq!(r["month"], "2026-09");
	assert_eq!(r["averagePriceMinor"], 22012300);
	assert_eq!(r["annualChangeBps"], 320);
	assert_eq!(r["firstTimeBuyerAverageMinor"], 18150000);
	decode::<openbudget_api::HousePriceTrendView>(&r).unwrap();
	index.asked.lock().unwrap().clear();
	prices::fetch(&index, "", "north-west", december())
		.await
		.unwrap();
	assert!(index.asked.lock().unwrap().is_empty());
}
#[tokio::test]
async fn refuses_non_region_slugs() {
	let index = Index::default();
	for key in ["../../etc/passwd", "north west"] {
		assert_eq!(
			prices::fetch(&index, "", key, december())
				.await
				.unwrap_err()
				.code,
			"ValidationException"
		)
	}
	assert!(index.asked.lock().unwrap().is_empty())
}
#[tokio::test]
async fn unavailable_index_reports_failure() {
	let index = Index {
		down: true,
		..Default::default()
	};
	assert!(
		prices::fetch(&index, "", "london", december())
			.await
			.unwrap_err()
			.message
			.contains("503")
	);
	let b = Book::new().await;
	assert!(
		b.rpc(
			"purchase",
			"housePriceTrend",
			json!({"regionSlug":"london"})
		)
		.await
		.unwrap_err()
		.message
		.contains("not configured")
	);
}
fn five() -> Value {
	json!({
		"request": {
			"priceMinor": 25000000, "depositMinor": 1250000, "termMonths": 300, "initialMonths": 24, "repayment": "repayment", "buyerType": "firstTime", "taxRegion": "GB-ENG", "marketRegion": "north-west", "legalFeesMinor": 150000, "grossAnnualIncomeMinor": 4500000}
	})
}
#[tokio::test]
async fn five_percent_deposit_home_from_the_ledger() {
	let (b, ids) = Book::household().await;
	let trend = prices::fetch(
		&Index::default(),
		"https://fake.test",
		"north-west",
		december(),
	)
	.await
	.unwrap();
	let base = baseline::read(&b.state, &b.e, &Value::Null).await.unwrap();
	let r = purchase::home(&b.e, base, &five()["request"], 60, Some(trend)).unwrap();
	decode::<openbudget_api::HomePlanView>(&r).unwrap();
	assert_eq!(r["currencyCode"], "GBP");
	assert_eq!(r["loanMinor"], 23750000);
	assert_eq!(r["ltvBandBps"], 9500);
	assert_eq!(r["rateIsTypical"], true);
	assert_eq!(r["initialRateBps"], 637);
	assert_eq!(r["propertyTaxMinor"], 0);
	assert_eq!(r["upfrontCashMinor"], 1400000);
	// A year of payments per year of the term, repaying the whole loan.
	let years = r["paymentYears"].as_array().unwrap();
	assert_eq!(years.len(), 25);
	assert_eq!(years[0]["year"], 1);
	let repaid: i64 = years.iter().map(|y| y["capitalMinor"].as_i64().unwrap()).sum();
	assert_eq!(repaid, 23750000);
	assert_eq!(r["fixedMonths"], 24);
	assert_eq!(r["marketTrend"]["annualChangeBps"], 320);
	assert_eq!(
		values(&r["growthCases"], "annualGrowthBps"),
		json!([-80, 320, 620])
	);
	assert_eq!(r["loanToIncomeHundredths"], 528);
	assert_eq!(
		find(&r["checks"], "id", "loan-to-income")["status"],
		"notMet"
	);
	assert_eq!(
		find(&r["checks"], "id", "cash-for-upfront")["status"],
		"met"
	);
	let w = &r["whatIf"];
	assert_eq!(w["months"].as_array().unwrap().len(), 61);
	assert_eq!(w["months"][0]["baselineCashMinor"], 4800000);
	assert_eq!(w["months"][0]["scenarioCashMinor"], 3400000);
	assert_eq!(w["surplusNowMinor"], 100000);
	assert_eq!(
		w["surplusAfterMinor"],
		210000 - r["monthlyOwningMinor"].as_i64().unwrap()
	);
	if w["shortfallMinor"].as_i64().unwrap() > 0 {
		assert_eq!(w["cuts"][0]["name"], "Eating out");
		assert_eq!(w["cuts"][0]["envelopeId"], ids[2])
	}
	assert_eq!(r["rentVsBuy"].as_array().unwrap().len(), 10);
	assert_eq!(r["disclaimerKey"], "gb");
	assert!(has(&r["signposts"], "id", "fca-mortgage-advice"));
	assert!(r["assumptions"].to_string().contains("market average"));
}
#[tokio::test]
async fn interest_only_leaves_home_unowned() {
	let (b, _) = Book::household().await;
	let mut req = five();
	req["request"]["initialRateBps"] = json!(450);
	req["request"]["repayment"] = json!("interestOnly");
	let p = b.run("purchase", "planHome", req).await;
	assert_eq!(p["rateIsTypical"], false);
	assert!(p["monthsToOwn"].is_null());
	assert_eq!(p["balanceAtEndMinor"], 23750000);
	assert_eq!(p["initialPaymentMinor"], p["interestOnlyPaymentMinor"]);
}
#[tokio::test]
async fn missing_market_trend_discloses_flat_growth() {
	let (b, _) = Book::household().await;
	let r = b.run("purchase", "planHome", five()).await;
	assert!(r["marketTrend"].is_null());
	assert_eq!(
		find(&r["growthCases"], "id", "expected")["annualGrowthBps"],
		0
	);
	assert!(
		r["whatIf"]["baselineNotes"]
			.to_string()
			.contains("0% a year")
	);
}
#[tokio::test]
async fn costs_car_options_and_weighs_reasons_by_preferences() {
	let (b, _) = Book::household().await;
	b.run(
		"purchase",
		"savePreference",
		json!({
			"topic": "enjoyment",
			"statement": "Driving at weekends gives me energy for the week",
			"importance": 5
		}),
	)
	.await;
	let r=b.run("purchase","planCar",json!({
		"request": {
			"options": [
				{"label": "PCP", "type": "pcp", "priceMinor": 2000000, "depositMinor": 200000, "aprBps": 990, "termMonths": 48, "finalPaymentMinor": 800000}, {"label": "Cash", "type": "cash", "priceMinor": 2000000}], "used": false, "horizonMonths": 48, "insuranceMinor": 6000, "fuelMinor": 10000, "reasons": [
				{"topic": "enjoyment", "label": "Weekend drives"}, {"topic": "travel", "label": "Client visits", "monthlyValueMinor": 20000, "importance": 3}], "alternativeMonthlyCostMinor": 12000}
	})).await;
	decode::<openbudget_api::CarPlanView>(&r).unwrap();
	let opts = &r["options"];
	assert_eq!(opts.as_array().unwrap().len(), 2);
	assert_eq!(opts[0]["monthlyPaymentMinor"], 31915);
	assert_eq!(opts[0]["valueByYear"].as_array().unwrap().len(), 5);
	let why = &r["reasons"][0];
	assert_eq!(why["label"], "Weekend drives");
	assert_eq!(why["importance"], 5);
	assert_eq!(why["fromPreference"], true);
	assert_eq!(r["statedMonthlyValueMinor"], 20000);
	assert_eq!(
		opts[1]["extraOverAlternativeMinor"],
		opts[1]["netMonthlyCostMinor"].as_i64().unwrap() - 12000
	);
	assert_eq!(r["whatIfLabel"], "PCP");
	assert_eq!(r["whatIf"]["months"][0]["scenarioCashMinor"], 4600000);
	assert!(has(&r["signposts"], "id", "moneyhelper-pcp"))
}
fn pref() -> Value {
	json!({"topic":"family","statement":"Near my parents","importance":3})
}
#[tokio::test]
async fn saves_lists_updates_and_deletes_preferences() {
	let (b, _) = Book::household().await;
	let r = b.run("purchase", "savePreference", pref()).await;
	b.run(
		"purchase",
		"savePreference",
		json!({
			"id": r["id"],
			"topic": "family",
			"statement": "Near my parents and my sister",
			"importance": 4
		}),
	)
	.await;
	let list = b.run("purchase", "listPreferences", json!({})).await;
	assert_eq!(
		values(&list, "statement"),
		json!(["Near my parents and my sister"])
	);
	assert_eq!(list[0]["importance"], 4);
	b.invalid(
		"purchase",
		"savePreference",
		json!({"topic":"family","statement":"x","importance":9}),
	)
	.await;
	b.run("purchase", "deletePreference", json!({"id":r["id"]}))
		.await;
	assert_eq!(
		b.run("purchase", "listPreferences", json!({})).await,
		json!([])
	);
}
#[tokio::test]
async fn guide_plans_with_guardrails_and_proposes_preference() {
	let (b, _) = Book::household().await;
	for name in [
		"plan_home_purchase",
		"plan_car_purchase",
		"get_house_price_trend",
		"list_preferences",
		"propose_remember_preference",
	] {
		assert!(guide_names(true).any(|n| n == name))
	}
	assert!(!guide_names(false).any(|n| n == "propose_remember_preference"));
	let home = b
		.guide(
			"plan_home_purchase",
			json!({
				"priceMinor": 25000000,
				"depositMinor": 1250000,
				"termMonths": 300,
				"initialMonths": 24,
				"repayment": "repayment",
				"buyerType": "firstTime",
				"taxRegion": "GB-ENG"
			}),
		)
		.await
		.unwrap();
	assert!(home.get("error").is_none());
	assert_eq!(home["disclaimerKey"], "gb");
	for k in ["assumptions", "signposts"] {
		assert!(!home[k].as_array().unwrap().is_empty())
	}
	assert_eq!(home["whatIf"]["months"].as_array().unwrap().len(), 6);
	let proposal = b
		.guide(
			"propose_remember_preference",
			json!({
				"topic": "travel",
				"statement": "I visit clients outside the city every week",
				"importance": 4
			}),
		)
		.await
		.unwrap();
	assert_eq!(proposal["status"], "pending");
	assert_eq!(
		b.run("purchase", "listPreferences", json!({})).await,
		json!([])
	);
	b.apply(&proposal).await;
	let list = b.run("purchase", "listPreferences", json!({})).await;
	assert_eq!(values(&list, "topic"), json!(["travel"]));
	assert_eq!(list[0]["importance"], 4);
}

fn pcn() -> Value {
	json!({
		"draft": {
			"kind": "councilPcn", "issuer": "London Borough of Hackney", "reference": "HK12345678", "currencyCode": "GBP", "fullAmountMinor": 8000, "reducedAmountMinor": 4000, "issuedOn": "2026-12-01T00:00:00Z", "stages": [
				], "deadlines": [
				]}
	})
}
#[tokio::test]
async fn default_stages_and_deadlines_and_printed_dates_win() {
	let b = Book::new().await;
	let mut req = pcn();
	req["draft"]["deadlines"] = json!([{"action":"payReduced","dueOn":"2026-12-15T00:00:00Z"}]);
	let n = b.run("notice", "create", req).await;
	decode::<openbudget_api::Notice>(&n).unwrap();
	assert_eq!(n["status"], "open");
	assert_eq!(n["remindByEmail"], true);
	assert_eq!(
		values(&n["stages"], "amountMinor"),
		json!([4000, 8000, 12000])
	);
	let d = find(&n["deadlines"], "action", "payReduced");
	assert_eq!(
		crate::api::budget::parse_timestamp(d["dueOn"].as_str().unwrap()).unwrap(),
		midnight(day("2026-12-15"))
	);
	assert_eq!(d["fromLetter"], true);
	let list = b.run("notice", "list", json!({})).await;
	assert_eq!(values(&list, "id"), json!([n["id"]]));
	assert_eq!(list[0]["deadlines"], n["deadlines"]);
}
#[tokio::test]
async fn same_letter_updates_without_repeating() {
	let b = Book::new().await;
	let first = b.run("notice", "create", pcn()).await;
	b.run(
		"notice",
		"update",
		json!({"noticeId":first["id"],"remindByEmail":false}),
	)
	.await;
	let mut req = pcn();
	req["draft"]["reference"] = json!(" hk12345678 ");
	req["draft"]["steps"] = json!(["Pay online with the PCN number."]);
	let again = b.run("notice", "create", req).await;
	assert_eq!(first["id"], again["id"]);
	assert_eq!(again["steps"], json!(["Pay online with the PCN number."]));
	assert_eq!(again["remindByEmail"], false);
	let mut req = pcn();
	req["draft"]["issuer"] = json!("Camden Council");
	req["draft"]["reference"] = Value::Null;
	let a = b.run("notice", "create", req.clone()).await;
	assert_eq!(b.run("notice", "create", req.clone()).await["id"], a["id"]);
	req["draft"]["issuedOn"] = json!("2026-12-02");
	assert_ne!(b.run("notice", "create", req).await["id"], a["id"]);
	assert_eq!(
		b.run("notice", "list", json!({}))
			.await
			.as_array()
			.unwrap()
			.len(),
		3
	);
}
#[tokio::test]
async fn letter_steps_trimmed_and_too_many_refused() {
	let b = Book::new().await;
	let mut req = pcn();
	req["draft"]["steps"] = json!(["  Pay online with the PCN number.  ", "Keep the receipt."]);
	let n = b.run("notice", "create", req.clone()).await;
	assert_eq!(
		n["steps"],
		json!(["Pay online with the PCN number.", "Keep the receipt."])
	);
	req["draft"]["steps"] = json!(vec!["A step."; 9]);
	b.invalid("notice", "create", req).await;
}
#[tokio::test]
async fn paid_at_reduced_amount_leaves_open_list_and_counts_as_kept() {
	let b = Book::new().await;
	let today = today(&b.e).unwrap();
	let mut req = pcn();
	req["draft"]["issuedOn"] = json!(midnight(today - Duration::days(20)));
	let n = b.run("notice", "create", req).await;
	b.invalid(
		"notice",
		"update",
		json!({"noticeId":n["id"],"status":"paid"}),
	)
	.await;
	b.run(
		"notice",
		"update",
		json!({
			"noticeId": n["id"],
			"status": "paid",
			"paidMinor": 4000,
			"paidOn": midnight(today-Duration::days(15))
		}),
	)
	.await;
	assert_eq!(b.run("notice", "list", json!({})).await, json!([]));
	assert_eq!(
		values(
			&b.run("notice", "list", json!({"includeClosed":true})).await,
			"paidMinor"
		),
		json!([4000])
	);
	assert_eq!(
		values(
			&b.run("notice", "review", json!({})).await["currencies"],
			"hasSavedMinor"
		),
		json!([4000])
	);
}
#[tokio::test]
async fn refuses_non_civil_dates_unknown_currency_and_negative_amounts() {
	let b = Book::new().await;
	for (key, val) in [
		("issuedOn", json!("2026-12-01T09:00:00Z")),
		("currencyCode", json!("XXX")),
		("fullAmountMinor", json!(-1)),
	] {
		let mut req = pcn();
		req["draft"][key] = val;
		b.invalid("notice", "create", req).await
	}
}
#[tokio::test]
async fn fines_and_fees_totalled_per_currency_with_ceilings() {
	let b = Book::new().await;
	let gbp = b.cash("GBP", 0).await;
	let eur = b.cash("EUR", 0).await;
	let today = today(&b.e).unwrap();
	for (a, ago, n, description) in [
		(&gbp, 30, -7000, "LB HACKNEY PCN"),
		(&gbp, 60, -1200, "LATE PAYMENT FEE"),
		(&gbp, 61, -1999, "OVERDRAFT INTEREST"),
		(&gbp, 62, -5000, "TESCO STORES"),
		(&eur, 10, -2500, "Late fee"),
		(&gbp, 400, -7000, "PCN"),
		(&gbp, 5, 7000, "PCN refund"),
	] {
		let mut row = b
			.movement(a, &(today - Duration::days(ago)).to_string(), n)
			.await;
		row.description = description.into();
		row.save(b.db()).await.unwrap();
	}
	let r = b.run("notice", "review", json!({})).await;
	decode::<openbudget_api::FineReview>(&r).unwrap();
	assert_eq!(r["months"], 12);
	assert_eq!(r["to"], json!(midnight(today)));
	assert_eq!(
		values(&r["currencies"], "currencyCode"),
		json!(["EUR", "GBP"])
	);
	let p = &r["currencies"][1];
	assert_eq!(p["spentMinor"], 10199);
	assert_eq!(p["couldHaveSavedUpToMinor"], 4700);
	assert_eq!(p["monthlyUpToMinor"], 4700 / 12);
	assert!(find(&p["lines"], "kind", "overdraftCharge")["savingUpToMinor"].is_null());
	assert_eq!(r["currencies"][0]["couldHaveSavedUpToMinor"], 2500);
	assert!(!r["assumptions"].as_array().unwrap().is_empty());
	b.invalid("notice", "review", json!({"months":0})).await;
}
#[tokio::test]
async fn guide_reads_notices_and_review_with_guidance() {
	let b = Book::new().await;
	let mut req = pcn();
	req["draft"]["issuedOn"] = json!(midnight(today(&b.e).unwrap() - Duration::days(3)));
	b.run("notice", "create", req).await;
	let list = b.guide("list_notices", json!({})).await.unwrap();
	assert_eq!(list["notices"].as_array().unwrap().len(), 1);
	let n = &list["notices"][0];
	assert_eq!(n["dueNow"], "40.00 GBP");
	assert_eq!(n["missingThatDateCosts"], "40.00 GBP");
	assert_eq!(n["stepsReadFromLetter"], json!([]));
	assert!(list["guidance"].is_object());
	let r = b
		.guide("review_fines_and_fees", json!({"months":6}))
		.await
		.unwrap();
	assert_eq!(r["months"], 6);
	assert!(!r["assumptions"].as_array().unwrap().is_empty());
	let stranger = b.foreign().await;
	assert!(
		guide_call(
			&b.state,
			stranger.owner_id,
			false,
			"list_notices",
			&json!({"entityId":b.e.id.to_string()})
		)
		.await
		.is_err()
	);
}
async fn reminder_notice(speed: bool) -> (Book, Notice) {
	let b = Book::new().await;
	let mut req = pcn();
	let d = &mut req["draft"];
	d["issuer"] = json!("Hackney Council");
	d["reference"] = json!("HK1");
	d["reducedAmountMinor"] = Value::Null;
	d["fullAmountMinor"] = json!(if speed { 0 } else { 7000 });
	if speed {
		d["kind"] = json!("speedingNotice")
	}
	b.run("notice", "create", req).await;
	let n = Notice::query().one(b.db()).await.unwrap();
	(b, n)
}
fn reminder(n: &Notice, today: &str) -> openbudget_mail::Message {
	openbudget_mail::letters::notice_reminder(
		&notices::compose(n, day(today)).unwrap(),
		&n.entity_id.to_string(),
	)
}
#[tokio::test]
async fn three_days_out_names_date_amount_and_miss_cost() {
	let (_, n) = reminder_notice(false).await;
	let msg = reminder(&n, "2026-12-11");
	assert_eq!(
		msg.subject,
		"Pay the reduced amount by Mon 14 Dec 2026: Hackney Council"
	);
	for t in [
		"Pay the reduced amount in 3 days",
		"Due now: £35.00.",
		"it becomes £70.00: missing the date costs £35.00.",
		"Reference: HK1.",
		"guidance, not legal advice",
	] {
		assert!(msg.text.contains(t), "{t}")
	}
}
#[tokio::test]
async fn day_without_reminder_stays_quiet() {
	let (_, n) = reminder_notice(false).await;
	assert!(notices::compose(&n, day("2026-12-09")).is_none());
}
#[tokio::test]
async fn challenge_reminder_says_paying_ends_challenge() {
	let (_, n) = reminder_notice(false).await;
	let msg = reminder(&n, "2026-12-21");
	assert!(msg.subject.starts_with("Challenge or appeal by Mon 28 Dec"));
	assert!(msg.text.contains("Paying ends a challenge"));
}
#[tokio::test]
async fn speeding_notice_warns_about_section_172() {
	let (_, n) = reminder_notice(true).await;
	let msg = reminder(&n, "2026-12-27");
	assert!(msg.text.contains("Return the Section 172 notice tomorrow"));
	assert!(msg.text.contains("6 penalty points"));
	assert!(!msg.text.contains("Due now"));
}
#[tokio::test]
async fn reminder_requires_local_morning_active_opt_in_and_no_previous_delivery() {
	let (mut b, mut n) = reminder_notice(false).await;
	b.e.time_zone = "America/New_York".into();
	let at: Time = "2026-12-11T13:00:00Z".parse().unwrap();
	assert!(notices::select(&n, &b.e, at - Duration::minutes(1)).is_none());
	let (d, _) = notices::select(&n, &b.e, at).unwrap();
	assert_eq!(d, midnight(day("2026-12-11")));
	n.last_reminded_on = Some(d);
	assert!(notices::select(&n, &b.e, at).is_none());
	n.last_reminded_on = None;
	n.remind_by_email = false;
	assert!(notices::select(&n, &b.e, at).is_none());
	n.remind_by_email = true;
	n.status = "paid".into();
	assert!(notices::select(&n, &b.e, at).is_none());
	n.status = "challenged".into();
	assert!(notices::select(&n, &b.e, at).is_some());
	b.e.archived_at = Some(at);
	assert!(notices::select(&n, &b.e, at).is_none());
}
#[tokio::test]
async fn another_person_cannot_read_or_answer_goals() {
	let (b, ids) = Book::household().await;
	let stranger = b.foreign().await;
	for m in [
		"start",
		"plan",
		"save",
		"list",
		"incomeIdeas",
		"answer",
		"setSector",
		"delete",
	] {
		let mut req = travel(80000);
		req["entityId"] = json!(b.e.id.to_string());
		req["questionKey"] = json!(format!("spending.{}", ids[3]));
		req["yes"] = json!(true);
		assert_eq!(
			Box::pin(call(&b.state, stranger.owner_id, "goal", m, &req))
				.await
				.unwrap_err()
				.code,
			"ForbiddenException"
		)
	}
}
#[tokio::test]
async fn another_person_cannot_imagine_with_the_budget() {
	let b = Book::new().await;
	let stranger = b.foreign().await;
	for m in ["start", "list", "future", "takeHome", "save", "delete"] {
		let mut req = idea("million");
		req["entityId"] = json!(stranger.id.to_string());
		assert_eq!(
			b.rpc("imagine", m, req).await.unwrap_err().code,
			"ForbiddenException"
		)
	}
}
#[tokio::test]
async fn refuses_purchase_plan_for_another_entity() {
	let b = Book::new().await;
	let stranger = b.foreign().await;
	for m in [
		"planHome",
		"planCar",
		"listPreferences",
		"savePreference",
		"deletePreference",
	] {
		let mut req = five();
		req["entityId"] = json!(b.e.id.to_string());
		assert_eq!(
			Box::pin(call(&b.state, stranger.owner_id, "purchase", m, &req))
				.await
				.unwrap_err()
				.code,
			"ForbiddenException"
		)
	}
}
#[tokio::test]
async fn another_person_cannot_access_notice() {
	let b = Book::new().await;
	let stranger = b.foreign().await;
	let n = b.run("notice", "create", pcn()).await;
	for m in ["create", "list", "review", "delete", "update"] {
		let mut req = pcn();
		req["entityId"] = json!(b.e.id.to_string());
		req["noticeId"] = n["id"].clone();
		assert_eq!(
			Box::pin(call(&b.state, stranger.owner_id, "notice", m, &req))
				.await
				.unwrap_err()
				.code,
			"ForbiddenException"
		)
	}
	let id = &n["id"];
	for m in ["update", "delete"] {
		let by_id = json!({"noticeId":id});
		assert_eq!(
			Box::pin(call(&b.state, stranger.owner_id, "notice", m, &by_id))
				.await
				.unwrap_err()
				.code,
			"ForbiddenException"
		);
		for key in [id.clone(), json!(Uuid::new_v4().to_string())] {
			let args = json!({"entityId":stranger.id.to_string(),"noticeId":key});
			assert_eq!(
				Box::pin(call(&b.state, stranger.owner_id, "notice", m, &args))
					.await
					.unwrap_err()
					.code,
				"NotFoundException"
			);
		}
	}
	let updated = b
		.run(
			"notice",
			"update",
			json!({"noticeId":id,"note":"  Heeded  "}),
		)
		.await;
	assert_eq!(updated["note"], "Heeded");
	let cleared = b
		.run("notice", "update", json!({"noticeId":id,"clearNote":true}))
		.await;
	assert!(cleared["note"].is_null());
	assert_eq!(
		b.run("notice", "delete", json!({"noticeId":id})).await["id"],
		*id
	);
}
#[tokio::test]
async fn foreign_ids_in_own_budget_never_resolve() {
	let (b, ids) = Book::household().await;
	let other = b.foreign().await;
	let goal = b.run("goal", "save", travel(80000)).await;
	let pref = b.run("purchase", "savePreference", pref()).await;
	let future = b.run("imagine", "save", idea("million")).await;
	for (ep, m, mut v, id) in [
		("goal", "save", travel(80000), &goal["goal"]["id"]),
		("goal", "delete", json!({}), &goal["goal"]["id"]),
		(
			"purchase",
			"savePreference",
			json!({"topic":"work","statement":"X","importance":5}),
			&pref["id"],
		),
		("purchase", "deletePreference", json!({}), &pref["id"]),
		("imagine", "delete", json!({}), &future["id"]),
		("imagine", "save", idea("million"), &future["id"]),
		(
			"goal",
			"answer",
			json!({"questionKey":format!("spending.{}",ids[0]),"yes":true}),
			&Value::Null,
		),
		(
			"purchase",
			"planHome",
			json!({"request":{"essentialEnvelopeIds":[ids[1]]}}),
			&Value::Null,
		),
		(
			"purchase",
			"planCar",
			json!({"request":{"flexibleEnvelopeIds":[ids[1]]}}),
			&Value::Null,
		),
	] {
		v["entityId"] = json!(other.id.to_string());
		v["id"] = id.clone();
		assert_eq!(
			Box::pin(call(&b.state, other.owner_id, ep, m, &v))
				.await
				.unwrap_err()
				.code,
			"NotFoundException",
			"{ep}.{m}"
		);
	}
}

#[tokio::test]
async fn authenticated_app_calls_work_in_both_wire_formats() {
	use crate::api::codec::encode_lkw_bytes;
	let state = state().await;
	let auth = crate::api::auth::register_email_password(
		&state,
		"planning@example.test",
		"SyntheticPassphrase1!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	let owner = parse_id(&auth.auth_user_id, "owner").unwrap();
	let id = entity(&state.db, owner, 0).await.id.to_string();
	let app = crate::api::router::<()>(state);
	for binary in [false, true] {
		for (path, args) in [
			("/goal/start", json!({"entityId":id})),
			(
				"/goal/answer",
				json!({"entityId":id,"questionKey":"income.streaming","yes":true}),
			),
			(
				"/goal/setSector",
				json!({"entityId":id,"benchmarkId":"gb.industry.education"}),
			),
			("/imagine/start", json!({"entityId":id})),
		] {
			let (ty, bytes) = if binary {
				(
					leptoskit_wire::CONTENT_TYPE,
					encode_lkw_bytes(&args).unwrap(),
				)
			} else {
				("application/json", serde_json::to_vec(&args).unwrap())
			};
			let req = axum::http::Request::post(path)
				.header("Authorization", format!("Bearer {}", auth.token))
				.header("Content-Type", ty)
				.body(axum::body::Body::from(bytes))
				.unwrap();
			let response = request(app.clone(), req).await;
			assert_eq!(response.status(), 200, "{path}");
			let body = axum::body::to_bytes(response.into_body(), usize::MAX)
				.await
				.unwrap();
			let v = if binary {
				leptoskit_wire::to_json_value(&body).unwrap()
			} else {
				serde_json::from_slice(&body).unwrap()
			};
			match path {
				"/goal/start" => {
					decode::<openbudget_api::GoalStartView>(&v).unwrap();
				}
				"/goal/answer" => {
					decode::<openbudget_api::LifePreference>(&v).unwrap();
				}
				"/imagine/start" => {
					decode::<openbudget_api::ImagineStartView>(&v).unwrap();
				}
				_ => assert!(v.is_null()),
			}
		}
	}
}

#[tokio::test]
async fn all_ideas_with_defaults_round_trip_through_client() {
	let (b, _) = Book::household().await;
	b.rates(&today(&b.e).unwrap().to_string(), &[("GBP", "0.8")])
		.await;
	let start = b.run("imagine", "start", json!({})).await;
	for item in start["ideas"].as_array().unwrap() {
		let id = item["id"].as_str().unwrap();
		let r = b.run("imagine", "future", idea(id)).await;
		decode::<openbudget_api::ImaginedFutureView>(&r).unwrap();
	}
}

#[tokio::test]
async fn foreign_cash_does_not_inflate_plans_or_enter_uk_tax_bands() {
	let (mut b, _) = Book::household().await;
	b.cash("EUR", 90000000).await;
	let r = b.run("imagine", "start", json!({})).await;
	assert_eq!(r["cashMinor"], 4800000);
	let pay = json!({"grossAnnualMinor":100000000});
	let gross = b.run("imagine", "takeHome", pay.clone()).await;
	let p = decode::<openbudget_api::TakeHomeView>(&gross).unwrap();
	assert_eq!(p.net_annual_minor, 54178640);
	b.e.base_currency_code = "EUR".into();
	b.e.save(&b.state.db).await.unwrap();
	b.state.invalidate_entity(b.e.id);
	let r = b.run("imagine", "takeHome", pay).await;
	assert_eq!(r["supported"], false);
	assert_eq!(r["currencyCode"], "EUR");
	assert_eq!(r["netAnnualMinor"], r["grossAnnualMinor"]);
}

#[tokio::test]
async fn price_index_rounds_decimal_strings_without_binary_float() {
	struct Decimal;
	impl prices::Index for Decimal {
		async fn get(&self, _: &str) -> Result<(u16, String)> {
			Ok((200,r#"{"result":{"primaryTopic":{"averagePrice":{"_value":"123.455"},"percentageAnnualChange":-1.005}}}"#.into()))
		}
	}
	let row = prices::fetch(&Decimal, "https://decimal.test", "london", december())
		.await
		.unwrap();
	assert_eq!(row["averagePriceMinor"], 12346);
	assert_eq!(row["annualChangeBps"], -101);
}
