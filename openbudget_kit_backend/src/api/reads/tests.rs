//! Kept answers through the whole router: used while nothing changed, and
//! never after a write, a lost role or a change somewhere they do not cover.

use serde_json::json;

use super::*;
use crate::api::access_tests::World;
use crate::api::access_tests::big_stack;
use crate::api::state::Reach;
use crate::api::state::as_connection;

impl World {
	async fn ok(&self, token: &str, path: &str, args: Value) -> Value {
		let (status, answer) = self.call(token, path, args).await;
		assert_eq!(status, StatusCode::OK, "{path}: {answer}");
		answer
	}

	fn hits(&self) -> usize {
		self.state.kept_answers.hits()
	}
}

#[test]
fn an_unchanged_read_comes_from_memory_and_every_write_is_seen() {
	big_stack(async || {
		let world = World::new().await;
		let (owner, member) = (&world.owner.0, &world.member.0);
		let budget = json!(world.entity.to_string());
		let month = json!({"entityId": budget, "month": 202_612});
		let category = world.ok(owner, "/category/create", json!({"entityId": budget, "name": "Home"})).await;
		let args = json!({"entityId": budget, "categoryId": category["id"], "name": "Rent"});
		let envelope = world.ok(owner, "/envelope/create", args).await;

		let first = world.ok(member, "/budget/getMonth", month.clone()).await;
		assert_eq!(world.hits(), 0);
		assert_eq!(world.ok(member, "/budget/getMonth", month.clone()).await, first);
		assert_eq!(world.hits(), 1);
		// Another month and another person are other questions.
		world.ok(member, "/budget/getMonth", json!({"entityId": budget, "month": 202_611})).await;
		world.ok(owner, "/budget/getMonth", month.clone()).await;
		assert_eq!(world.hits(), 1);

		let set = json!({"entityId": budget, "month": 202_612, "allocations": [{"envelopeId": envelope["id"], "allocatedMinor": 700}]});
		world.ok(owner, "/budget/setAllocations", set).await;
		let second = world.ok(member, "/budget/getMonth", month).await;
		assert_eq!(second["summary"]["allocatedMinor"], 700);
		assert_eq!(world.hits(), 1);

		// The home screen depends on every budget, a new one included.
		let home = world.ok(owner, "/entity/listSummaries", json!({})).await;
		assert_eq!(world.ok(owner, "/entity/listSummaries", json!({})).await, home);
		assert_eq!(world.hits(), 2);
		let new = json!({"name": "New", "kind": "individual", "countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London"});
		world.ok(owner, "/entity/create", new).await;
		let both = world.ok(owner, "/entity/listSummaries", json!({})).await;
		assert_eq!(both.as_array().unwrap().len(), home.as_array().unwrap().len() + 1);
		assert_eq!(world.hits(), 2);
	});
}

#[test]
fn someone_removed_from_a_budget_gets_nothing_from_memory() {
	big_stack(async || {
		let world = World::new().await;
		let member = &world.member.0;
		let budget = json!({"entityId": world.entity.to_string()});
		world.ok(member, "/category/list", budget.clone()).await;
		world.ok(member, "/category/list", budget.clone()).await;
		assert_eq!(world.hits(), 1);
		world.remove_member().await;
		// The handler's own check may go by the old role for a few seconds.
		// What it answers then is not kept.
		world.call(member, "/category/list", budget.clone()).await;
		world.call(member, "/category/list", budget).await;
		assert_eq!(world.hits(), 1);
		assert!(!world.state.kept_answers.shelf().answers.keys().any(|key| key.user != world.member.1.uuid()));
	});
}

#[test]
fn a_page_that_shows_another_budget_is_not_kept() {
	big_stack(async || {
		let world = World::new().await;
		let owner = &world.owner.0;
		let budget = json!(world.entity.to_string());
		let new = json!({"name": "New", "kind": "individual", "countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London"});
		let other = world.ok(owner, "/entity/create", new).await["id"].clone();
		let account = async |budget: &Value, name: &str| {
			let args = json!({"entityId": budget, "name": name, "kind": "checking", "currencyCode": "GBP", "onBudget": true});
			world.ok(owner, "/account/create", args).await["id"].clone()
		};
		let (here, there) = (account(&budget, "Here").await, account(&other, "There").await);
		let list = json!({"query": {"entityId": budget}});
		let transfer = json!({"input": {"fromAccountId": here, "toAccountId": there, "date": "2026-12-01", "fromAmountMinor": 500}});
		world.ok(owner, "/transaction/createTransfer", transfer).await;
		let peer = async || {
			world.ok(owner, "/transaction/list", list.clone()).await["items"][0]["transferPeer"]["accountName"].clone()
		};
		assert_eq!(peer().await, "There");
		// Nothing in the first budget changes with this.
		world.ok(owner, "/account/update", json!({"accountId": there, "name": "Renamed"})).await;
		assert_eq!(peer().await, "Renamed");
		assert_eq!(world.hits(), 0);
	});
}

#[test]
fn an_outside_connection_never_gets_the_persons_own_answers() {
	big_stack(async || {
		let world = World::new().await;
		let owner = &world.owner.0;
		let budget = json!({"entityId": world.entity.to_string()});
		world.ok(owner, "/category/list", budget.clone()).await;
		let reach = Reach::Only(Arc::new(vec![]));
		let (status, _) = as_connection(reach, world.call(owner, "/category/list", budget)).await;
		assert_eq!(status, StatusCode::FORBIDDEN);
		assert_eq!(world.hits(), 0);
	});
}

#[test]
fn reports_and_the_books_are_kept_too() {
	big_stack(async || {
		let world = World::new().await;
		let owner = &world.owner.0;
		let budget = json!(world.entity.to_string());
		let year = json!({"entityId": budget, "fromMonth": 202_601, "toMonth": 202_612});
		let mut spending = year.clone();
		spending["grouping"] = json!("category");
		spending["byMonth"] = json!(false);
		let reads = [
			("/budget/open", json!({"entityId": budget, "month": null})),
			("/report/monthSummaries", year),
			("/report/spending", spending),
			("/report/ageOfMoney", json!({"entityId": budget})),
			("/transaction/list", json!({"query": {"entityId": budget}})),
			("/report/netWorth", json!({"currencyCode": "GBP"})),
			("/report/netWorthHistory", json!({"currencyCode": "GBP", "fromDate": "2026-01-01T00:00:00.000Z", "toDate": "2026-03-31T00:00:00.000Z", "granularity": "month"})),
		];
		for (n, (path, args)) in reads.iter().enumerate() {
			let first = world.ok(owner, path, args.clone()).await;
			assert_eq!(world.hits(), n, "{path}");
			assert_eq!(world.ok(owner, path, args.clone()).await, first);
			assert_eq!(world.hits(), n + 1, "{path}");
		}
	});
}

/// The currency a person's reports are in is their own setting, and exchange
/// rates arrive on their own: neither moves a budget's counters.
#[test]
fn net_worth_follows_the_reporting_currency_and_exchange_rates() {
	big_stack(async || {
		let world = World::new().await;
		let owner = &world.owner.0;
		let account = json!({"entityId": world.entity.to_string(), "name": "Current", "kind": "checking", "currencyCode": "GBP", "onBudget": true, "openingBalanceMinor": 500});
		world.ok(owner, "/account/create", account).await;
		let worth = async || world.ok(owner, "/report/netWorth", json!({})).await["currencyCode"].clone();
		// The first read stores the setting, so the second starts from it.
		for (n, hits) in [0, 0, 1].into_iter().enumerate() {
			assert_eq!(worth().await, "GBP");
			assert_eq!(world.hits(), hits, "read {n}");
		}
		world.ok(owner, "/settings/setReportingCurrency", json!({"currencyCode": "EUR"})).await;
		// Pounds in euros need a rate, so nothing is kept.
		for _ in 0..2 {
			assert_eq!(worth().await, "EUR");
		}
		assert_eq!(world.hits(), 1);
	});
}

fn key(n: u8) -> Key {
	Key {
		user: Uuid::nil(),
		endpoint: "budget",
		method: "getMonth".into(),
		lkw: false,
		request: [n; 32],
	}
}

fn kept(bytes: usize, quarter: i64) -> Kept {
	Kept {
		version: vec![],
		quarter,
		kind: HeaderValue::from_static("application/json"),
		body: vec![0; bytes].into(),
		used: Instant::now(),
	}
}

#[test]
fn an_answer_is_not_used_past_its_quarter_hour() {
	let answers = KeptAnswers::default();
	answers.keep(key(1), kept(10, 7));
	assert!(answers.find(&key(1), &[], 7).is_some());
	assert!(answers.find(&key(1), &[], 8).is_none());
	assert_eq!(answers.shelf().bytes, 0);
}

#[test]
fn a_full_shelf_forgets_what_was_used_least_recently() {
	let answers = KeptAnswers::default();
	let size = MOST_BYTES / 10;
	for n in 0..9 {
		answers.keep(key(n), kept(size, 0));
	}
	assert!(answers.find(&key(0), &[], 0).is_some());
	for n in 9..12 {
		answers.keep(key(n), kept(size, 0));
	}
	let shelf = answers.shelf();
	assert!(shelf.bytes <= MOST_BYTES);
	assert_eq!(shelf.bytes, shelf.answers.values().map(|kept| kept.body.len() + ENTRY).sum::<usize>());
	assert!(shelf.answers.contains_key(&key(0)) && shelf.answers.contains_key(&key(11)));
	assert!(!shelf.answers.contains_key(&key(1)));
}
