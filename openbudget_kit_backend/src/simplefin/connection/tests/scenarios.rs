//! What a pasted token brings to a person's budget.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::future::join_all;
use openbudget_db::NewCategory;
use openbudget_db::NewEnvelope;
use openbudget_db::NewFxRate;
use openbudget_db::TransactionLine;

use super::super::held::Held;
use super::super::read::upkeep;
use super::fake::CANARY;
use super::fake::Payment;
use super::*;

/// One payment of a pound every 60 days for more than two years: `p_000` just
/// now, then `p_060` and so on.
fn two_years() -> Vec<Payment> {
	(0..=14)
		.map(|n| paid(&format!("p_{:03}", n * 60), n * 60, "-1.00", "Cafe"))
		.collect()
}

fn hours(count: i64) -> chrono::Duration {
	chrono::Duration::hours(count)
}

async fn until(happened: impl Fn() -> bool) {
	tokio::time::timeout(std::time::Duration::from_secs(20), async {
		while !happened() {
			tokio::time::sleep(std::time::Duration::from_millis(5)).await;
		}
	})
	.await
	.expect("it never happened");
}

/// Yesterday's requests do not count today.
fn tomorrow(row: &mut SimplefinConnection) {
	row.requests_on = row.requests_on.map(|day| day - chrono::Duration::days(1));
}

pub(super) async fn it_is_off_until_the_server_has_its_settings(h: Home) {
	for (hosts, key, error) in [
		(None, None, SimplefinError::Off),
		(Some(HOST), None, SimplefinError::Off),
		(None, Some(KEY), SimplefinError::Off),
		(Some(" , "), Some(KEY), SimplefinError::Off),
		(
			Some("https://bridge.example.org"),
			Some(KEY),
			SimplefinError::InvalidSetting,
		),
		(Some(HOST), Some("short"), SimplefinError::InvalidSetting),
	] {
		let found = Config::load(&server(h.state.db.clone(), hosts, key)).err();
		assert_eq!(found, Some(error), "{hosts:?} {key:?}");
	}

	// This server has neither, and says so before it reads the token.
	let entity = json!({"entityId": h.entity});
	assert_eq!(
		h.does("simplefin", "offer", entity.clone()).await,
		json!({"available": false, "hosts": []})
	);
	let error = h
		.route(&h.me, "simplefin", "connect", h.paste(&h.bridge.token()))
		.await
		.unwrap_err();
	assert_eq!(error.message, SimplefinError::Off.to_string());
	assert_eq!(h.stored().await, 0);

	// One that has both offers it to whoever can edit the budget.
	let ready = server(h.state.db.clone(), Some(HOST), Some(KEY));
	let config = Config::load(&ready).unwrap();
	let offered = handle(&ready, Some(&config), h.me.user, "offer", &entity)
		.await
		.unwrap();
	assert_eq!(offered, json!({"available": true, "hosts": [HOST]}));

	// Taken away again, what was connected is still shown and can be let go.
	h.bridge
		.set(|world| world.accounts = vec![holds("Example Bank", "1", "10.00", vec![])]);
	let id = h.link().await;
	let connection = json!({"connectionId": id});
	let error = h
		.route(&h.me, "simplefin", "sync", connection.clone())
		.await
		.unwrap_err();
	assert_eq!(error.message, SimplefinError::Off.to_string());
	let feed = json!({"feedId": h.feed("Example Bank Current").await["id"]});
	let error = h.route(&h.me, "bankFeed", "update", feed).await;
	assert_eq!(
		error.unwrap_err().message,
		SimplefinError::Off.to_string(),
		"the same from the list of banks"
	);
	let shown = h.does("simplefin", "connections", entity).await;
	assert_eq!(shown[0]["id"], json!(id));
	h.does("simplefin", "disconnect", connection).await;
	assert_eq!(h.stored().await, 0);
}

pub(super) async fn a_pasted_token_becomes_accounts_that_update_themselves(h: Home) {
	h.bridge.set(|world| {
		let mut savings = holds("Example Bank", "2", "5000.00", vec![]);
		savings.name = "Rainy day";
		world.accounts = vec![holds("Example Bank", "1", "1200.00", two_years()), savings];
	});
	let id = h.connect().await;
	assert_eq!(h.read(id).await, Read::Done);
	let asked = h.bridge.asked();
	assert_eq!(asked, [90, 175, 260, 345, 430, 515, 600, 685, 730]);
	assert_eq!(h.brought().await.len(), 13, "two years and no more");

	let shown = h.shown().await;
	assert_eq!(
		(&shown["status"], &shown["host"]),
		(&json!("linked"), &json!(HOST))
	);
	assert_eq!(
		(&shown["transactions"], &shown["requestsLeft"]),
		(&json!(13), &json!(3))
	);
	assert_eq!(shown["problems"], json!([]));

	// The person sees what it covers, and nothing has touched their budget.
	let feed = h.feed("Example Bank Current").await;
	for (field, value) in [
		("state", json!("choose")),
		("provider", json!("simplefin")),
		("kind", json!("")),
		("currencyCode", json!("GBP")),
		("balanceMinor", json!(120_000)),
		("accountId", Value::Null),
		("link", json!("working")),
		("mine", json!(true)),
	] {
		assert_eq!(feed[field], value, "{field}");
	}
	let current = h.open("Example Bank Current", "checking").await;
	let savings = h.open("Example Bank Rainy day", "savings").await;
	assert_eq!(h.balance(&current).await, 120_000);
	assert_eq!(h.balance(&savings).await, 500_000);
	let made = h
		.does("account", "get", json!({"accountId": savings}))
		.await;
	assert_eq!(made["kind"], "savings");

	// From then on one request brings what is new.
	h.bridge.set(|world| {
		let current = world.account("1");
		current.balance = "1180.00";
		current.payments.push(paid("lunch", 0, "-20.00", "Pret"));
	});
	let synced = h.ok("sync", json!({"connectionId": id})).await;
	assert_eq!(synced["transactions"], 14);
	assert_eq!(h.bridge.asked(), [5]);
	assert_eq!(h.balance(&current).await, 118_000);
	assert_eq!(h.balance(&savings).await, 500_000);
}

pub(super) async fn a_token_is_claimed_once(h: Home) {
	h.bridge
		.set(|world| world.slow = std::time::Duration::from_millis(30));
	let token = h.bridge.token();
	// A second press while the first is still on its way.
	let presses = join_all((0..6).map(|_| h.ask("connect", h.paste(&token)))).await;
	let mut made = Vec::new();
	for press in presses {
		match press {
			Ok(connection) => made.push(connection["id"].clone()),
			Err(error) => assert_eq!(error.message, BUSY),
		}
	}
	made.dedup();
	assert_eq!(made.len(), 1);
	assert_eq!(
		(h.bridge.set(|world| world.claims), h.stored().await),
		(1, 1)
	);

	// Sent again later, wrapped as an email wraps it.
	let wrapped = format!(" {}\n{} ", &token[..20], &token[20..]);
	let again = h.ok("connect", h.paste(&wrapped)).await;
	assert_eq!(again["id"], made[0]);
	// By someone else who shares the budget.
	let editor = person(&h.state, "editor").await;
	join(&h.state, h.entity, editor.user, "editor").await;
	let used = h.ask_as(&editor, "connect", h.paste(&token)).await;
	assert_eq!(
		used.unwrap_err().message,
		SimplefinError::TokenUsed.to_string()
	);
	assert_eq!(h.bridge.set(|world| world.claims), 1);

	// A budget has room for only so many.
	while h.stored().await < MOST {
		let hash = Uuid::new_v4().to_string();
		Held::reserve(&h.state.db, h.entity, h.me.user, hash)
			.await
			.unwrap();
	}
	let error = h.ask("connect", h.paste(&h.bridge.token())).await;
	assert!(error.unwrap_err().message.starts_with("A budget can have"));
	assert_eq!(h.bridge.set(|world| world.claims), 1);
}

pub(super) async fn a_failed_claim_keeps_nothing(h: Home) {
	let refused = async |token: &str| {
		let error = h.ask("connect", h.paste(token)).await.unwrap_err();
		assert_eq!(h.stored().await, 0, "{}", error.message);
		error.message
	};
	for (answer, error) in [
		((403, ""), SimplefinError::TokenUsed),
		((500, ""), SimplefinError::Status(500)),
		((200, "nonsense"), SimplefinError::RefusedAddress),
		(
			(200, "https://user:pass@elsewhere.example/simplefin"),
			SimplefinError::RefusedAddress,
		),
	] {
		h.bridge.set(|world| world.claim = Some(answer));
		assert_eq!(refused(&h.bridge.token()).await, error.to_string());
	}
	h.bridge
		.set(|world| (world.claim, world.down) = (None, true));
	assert_eq!(
		refused(&h.bridge.token()).await,
		SimplefinError::ClaimInterrupted.to_string()
	);
	h.bridge.set(|world| world.down = false);

	// Text that is no token, or one from elsewhere, is not sent anywhere.
	let claims = h.bridge.set(|world| world.claims);
	let elsewhere = STANDARD.encode("https://elsewhere.example/claim/1");
	assert_eq!(
		refused("hello").await,
		SimplefinError::InvalidToken.to_string()
	);
	assert_eq!(
		refused(&elsewhere).await,
		SimplefinError::UnsupportedProvider.to_string()
	);
	assert_eq!(h.bridge.set(|world| world.claims), claims);

	// The budget goes while the provider is answering, and the address with
	// it. Until it has answered there is no connection to show.
	h.bridge
		.set(|world| world.slow = std::time::Duration::from_millis(200));
	let token = h.bridge.token();
	let gone = async {
		until(|| h.bridge.set(|world| world.claims > claims)).await;
		let shown = h.ok("connections", json!({"entityId": h.entity})).await;
		assert_eq!(shown, json!([]));
		h.does(
			"entity",
			"delete",
			json!({"entityId": h.entity, "confirmName": "Household"}),
		)
		.await;
	};
	let (error, ()) = tokio::join!(refused(&token), gone);
	assert_eq!(error, UNSAVED);
}

pub(super) async fn a_claimed_token_is_kept_when_the_person_closes_the_page(h: Home) {
	h.bridge.set(|world| {
		world.accounts = vec![holds("Example Bank", "1", "10.00", vec![])];
		world.slow = std::time::Duration::from_millis(200);
	});
	let token = h.bridge.token();
	tokio::select! {
		_ = h.ask("connect", h.paste(&token)) => panic!("it answered before the page was closed"),
		() = until(|| h.bridge.set(|world| world.claims == 1)) => {}
	}
	tokio::time::timeout(std::time::Duration::from_secs(20), async {
		while h.ask("connect", h.paste(&token)).await.is_err() {
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the address was lost");
	let id = id::<SimplefinConnection>(&h.shown().await, "id").unwrap();
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.bridge.set(|world| world.claims), 1);
	assert_eq!(h.feeds().await.len(), 1);
}

pub(super) async fn the_person_says_what_each_account_is_and_confirms_one_they_have(h: Home) {
	let mine = h.account("Holiday", 100_000, 10).await;
	h.bridge.set(|world| {
		let payments = vec![
			paid("older", 30, "-4.00", "Cafe"),
			paid("newer", 3, "-12.50", "Cafe"),
		];
		world.accounts = vec![
			holds("Example Bank", "1", "987.50", payments),
			holds("Other Bank", "2", "-300.00", vec![]),
		];
	});
	let id = h.link().await;
	let feed = h.feed("Example Bank Current").await["id"].clone();
	let ask = async |method: &str, args: Value| h.route(&h.me, "bankFeed", method, args).await;

	for kind in [
		Value::Null,
		json!(""),
		json!("property"),
		json!("spaceship"),
	] {
		let error = ask("open", json!({"feedId": feed, "kind": kind}))
			.await
			.unwrap_err();
		assert_eq!(error.message, "Choose what type of account this is.");
	}
	for confirmed in [Value::Null, json!(false), json!("yes")] {
		let args = json!({"feedId": feed, "accountId": mine, "confirmed": confirmed});
		let error = ask("attach", args).await.unwrap_err();
		assert_eq!(error.reason, Some("confirm"));
		assert_eq!(
			error.message,
			"This bank account will add its transactions to Holiday. Confirm it first."
		);
	}
	assert_eq!(h.feed("Example Bank Current").await["state"], "choose");
	assert_eq!(h.rows(&mine).await.len(), 1, "nothing was added");

	let args = json!({"feedId": feed, "accountId": mine, "confirmed": true});
	ask("attach", args).await.unwrap();
	assert_eq!(h.balance(&mine).await, 98_750);
	assert_eq!(h.rows(&mine).await.len(), 3);
	let card = h.open("Other Bank Current", "creditCard").await;
	assert_eq!(h.balance(&card).await, -30_000);

	// What they said outlasts the next read, which does not know better.
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.feed("Example Bank Current").await["kind"], "savings");
	assert_eq!(h.feed("Other Bank Current").await["kind"], "creditCard");
}

pub(super) async fn reading_the_same_payments_twice_adds_nothing(h: Home) {
	h.bridge.set(|world| {
		// Two banks with the same id for their account and its payments.
		let payments = vec![
			paid("1", 0, "-2.00", "Cafe"),
			paid("2", 100, "-3.00", "Cafe"),
		];
		world.accounts = vec![
			holds("Alpha Bank", "1", "10.00", payments.clone()),
			holds("Beta Bank", "1", "20.00", payments),
		];
	});
	let id = h.link().await;
	let alpha = h.open("Alpha Bank Current", "checking").await;
	let beta = h.open("Beta Bank Current", "checking").await;
	let now = async || {
		let rows = (h.rows(&alpha).await.len(), h.rows(&beta).await.len());
		let balances = (h.balance(&alpha).await, h.balance(&beta).await);
		(rows, balances, h.brought().await)
	};
	let before = now().await;
	assert_eq!(before.0, (3, 3), "an opening balance and two payments");
	assert_eq!(before.1, (1_000, 2_000));
	assert_eq!(before.2, ["1", "1", "2", "2"]);
	for _ in 0..3 {
		assert_eq!(h.read(id).await, Read::Done);
	}
	// All of it again, as if it had never been read to the end.
	let feeds = BankFeed::query().filter(|f| f.connection_id.eq(Some(id.uuid())));
	for mut feed in feeds.all(&h.state.db).await.unwrap() {
		feed.read_to = None;
		feed.save(&h.state.db).await.unwrap();
	}
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(now().await, before);
}

/// This provider names no category, and only some of its banks say who was
/// paid. A payee the person always put in one envelope is filed. Anything else
/// waits to be sorted, with nothing suggested from a category that is not
/// there.
pub(super) async fn a_usual_payee_is_filed_and_the_rest_waits_without_a_bank_category(h: Home) {
	let mine = h.account("Everyday", 900_000, 200).await;
	let category = NewCategory {
		entity_id: h.entity,
		name: "Living".into(),
		sort_order: 0,
		is_hidden: false,
	}
	.insert(&h.state.db)
	.await
	.unwrap();
	let food = NewEnvelope {
		entity_id: h.entity,
		category_id: category.id,
		name: "Groceries".into(),
		sort_order: 0,
		note: None,
		tax_category_code: None,
		default_ledger_account_id: None,
		is_hidden: false,
	}
	.insert(&h.state.db)
	.await
	.unwrap()
	.id;
	for ago in [150, 140, 130] {
		let day = (leptoskit_db::now() - hours(24 * ago)).date_naive();
		let input = json!({
			"accountId": mine, "date": day.to_string(), "amountMinor": -2_000, "payeeName": "TESCO",
			"lines": [{"amountMinor": -2_000, "envelopeId": food}],
		});
		h.does("transaction", "create", json!({"input": input}))
			.await;
	}

	h.bridge.set(|world| {
		world.accounts = vec![holds(
			"Example Bank",
			"1",
			"100.00",
			vec![
				paid_to("usual", 1, "-40.00", "TESCO"),
				paid_to("large", 1, "-40.01", "TESCO"),
				paid_to("new", 1, "-7.00", "Bookshop"),
				paid("nameless", 1, "-3.00", "TESCO"),
			],
		)]
	});
	let id = h.link().await;
	let account = h.open("Example Bank Current", "checking").await;
	let kept = BankEntry::query()
		.filter(|b| b.entity_id.eq(h.entity))
		.all(&h.state.db)
		.await
		.unwrap();
	assert_eq!(kept.len(), 4);
	assert!(kept.iter().all(|b| b.category.is_none()));

	let places = async || {
		let mut places = Vec::new();
		for row in h.rows(&account).await {
			if row.kind == "openingBalance" {
				continue;
			}
			let line = TransactionLine::query()
				.filter(|l| l.transaction_id.eq(row.id))
				.first(&h.state.db)
				.await
				.unwrap()
				.unwrap();
			places.push((row.amount_minor, line.envelope_id, line.filing));
		}
		places.sort_by_key(|(minor, ..)| *minor);
		places
	};
	let expected = [
		(-4_001, None, None),
		(-4_000, Some(food), Some("history".to_owned())),
		(-700, None, None),
		(-300, None, None),
	];
	assert_eq!(places().await, expected);
	assert_eq!(h.balance(&account).await, 10_000);

	let list = h
		.does("sorting", "list", json!({"entityId": h.entity}))
		.await;
	let waiting = list["items"].as_array().unwrap();
	assert_eq!(waiting.len(), 3, "{list}");
	let bookshop = waiting.iter().find(|i| i["name"] == "Bookshop").unwrap();
	assert_eq!(bookshop["suggestion"], Value::Null);

	// Reading the bank again files nothing more and moves nothing.
	h.ok("sync", json!({"connectionId": id})).await;
	assert_eq!(places().await, expected);
}

pub(super) async fn one_bad_account_or_failed_bank_stops_no_other(h: Home) {
	h.bridge.set(|world| {
		let mut points = holds("Gamma Bank", "d", "900", vec![]);
		(points.name, points.currency) = ("Points", "https://points.example/miles");
		world.accounts = vec![
			// First, so that it would stop those after it.
			holds("Gamma Bank", "c", "30.00", vec![]),
			points,
			holds("Alpha Bank", "a", "10.00", vec![]),
			holds("Beta Bank", "b", "20.00", vec![]),
		];
	});
	let id = h.link().await;
	let unsupported = ("unsupported".to_owned(), "Gamma Bank Points".to_owned());
	assert_eq!(h.problems().await, std::slice::from_ref(&unsupported));
	assert_eq!(h.feeds().await.len(), 3);
	let alpha = h.open("Alpha Bank Current", "checking").await;
	let beta = h.open("Beta Bank Current", "checking").await;

	h.bridge.set(|world| {
		world.account("c").currency = "USD";
		world.errors = vec![
			json!({"code": "con.auth", "msg": "Sign in to Beta Bank again", "conn_id": "Beta Bank"}),
			json!({"code": "act.missingdata", "msg": "Some are late", "conn_id": "Alpha Bank", "account_id": "a"}),
			json!({"code": "gen.", "msg": "Slow down"}),
		];
		let alpha = world.account("a");
		alpha.balance = "9.00";
		alpha.payments = vec![paid("bus", 0, "-1.00", "Bus")];
	});
	assert_eq!(h.read(id).await, Read::Done);
	let mut problems = h.problems().await;
	problems.sort();
	let said = |kind: &str, name: &str| (kind.to_owned(), name.to_owned());
	assert_eq!(
		problems,
		[
			said("account", "Gamma Bank Current"),
			said("incomplete", "Alpha Bank Current"),
			said("provider", ""),
			said("signIn", "Beta Bank"),
			unsupported.clone(),
		]
	);
	assert_eq!(h.balance(&alpha).await, 900);
	assert_eq!(h.shown().await["failing"], false);

	// The person signs in at the second bank again two months later. It is
	// read back to where it was last whole.
	let feed = BankFeed::query()
		.filter(|f| f.name.eq("Beta Bank Current".to_owned()))
		.filter(|f| f.connection_id.eq(Some(id.uuid())));
	let mut feed = feed.first(&h.state.db).await.unwrap().unwrap();
	let last = leptoskit_db::now() - chrono::Duration::days(120);
	(feed.read_to, feed.opens_on) = (Some(last), Some(held::midnight(last)));
	feed.save(&h.state.db).await.unwrap();
	h.bridge.set(|world| {
		world.errors.clear();
		world.account("c").currency = "GBP";
		let beta = world.account("b");
		beta.balance = "15.00";
		beta.payments = vec![paid("missed", 100, "-5.00", "Shop")];
	});
	h.bridge.asked();
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.bridge.asked(), [90, 125]);
	assert_eq!(h.problems().await, [unsupported]);
	assert!(h.brought().await.contains(&"missed".to_owned()));
	assert_eq!(h.rows(&beta).await.len(), 2);
}

pub(super) async fn two_currencies_are_never_added_together(h: Home) {
	for (code, rate) in [("USD", "1"), ("GBP", "0.8"), ("EUR", "0.9")] {
		NewFxRate {
			currency_code: code.into(),
			rate: rate.into(),
			rate_date: held::midnight(leptoskit_db::now()),
			provider: "test".into(),
			fetched_at: leptoskit_db::now(),
		}
		.insert(&h.state.db)
		.await
		.unwrap();
	}
	h.bridge.set(|world| {
		let one = |id, name, currency, balance, amount| {
			let mut held = holds(
				"Example Bank",
				id,
				balance,
				vec![paid("x", 0, amount, "Cafe")],
			);
			(held.name, held.currency) = (name, currency);
			held
		};
		world.accounts = vec![
			one("1", "Pounds", "GBP", "100.00", "-1.00"),
			one("2", "Euros", "EUR", "50.00", "-2.00"),
			// No smaller unit, so 900 is 900.
			one("3", "Yen", "JPY", "900", "-30"),
		];
	});
	h.link().await;
	for (name, currency, minor) in [
		("Example Bank Pounds", "GBP", 10_000),
		("Example Bank Euros", "EUR", 5_000),
		("Example Bank Yen", "JPY", 900),
	] {
		let feed = h.feed(name).await;
		assert_eq!(
			(&feed["currencyCode"], &feed["balanceMinor"]),
			(&json!(currency), &json!(minor))
		);
	}
	let pounds = h.open("Example Bank Pounds", "checking").await;
	let euros = h.feed("Example Bank Euros").await["id"].clone();
	let args = json!({"feedId": euros, "accountId": pounds, "confirmed": true});
	let error = h
		.route(&h.me, "bankFeed", "attach", args)
		.await
		.unwrap_err();
	assert!(error.message.ends_with("this bank account is in EUR."));
	let euros = h.open("Example Bank Euros", "checking").await;
	assert_eq!(h.balance(&pounds).await, 10_000);
	assert_eq!(h.balance(&euros).await, 5_000);
	for (account, currency, minor) in [(&pounds, "GBP", -100), (&euros, "EUR", -200)] {
		let rows = h.rows(account).await;
		let shown = h
			.does("account", "get", json!({"accountId": account}))
			.await;
		assert_eq!(shown["currencyCode"], currency);
		assert!(rows.iter().any(|t| t.amount_minor == minor));
	}
}

pub(super) async fn at_most_twelve_requests_a_day(h: Home) {
	h.bridge
		.set(|world| world.accounts = vec![holds("Example Bank", "1", "10.00", two_years())]);
	let id = h.connect().await;
	h.edit(id, |row| {
		row.requests_on = Some(held::midnight(leptoskit_db::now()));
		row.requests_made = 10;
	})
	.await;
	assert_eq!(h.read(id).await, Read::Waiting);
	assert_eq!(h.bridge.asked(), [90, 175]);
	let shown = h.shown().await;
	assert_eq!(
		(&shown["status"], &shown["requestsLeft"]),
		(&json!("reading"), &json!(0))
	);
	assert_eq!(h.read(id).await, Read::Waiting);
	let error = h.ask("sync", json!({"connectionId": id})).await;
	assert_eq!(error.unwrap_err().message, SPENT_TODAY);
	assert!(h.bridge.asked().is_empty());
	let midnight = held::midnight(leptoskit_db::now()) + hours(24);
	let next = h.row(id).await.unwrap().next_at.unwrap();
	assert!((midnight..midnight + hours(1)).contains(&next));

	// The next day it goes on from there.
	h.edit(id, tomorrow).await;
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.bridge.asked(), [260, 345, 430, 515, 600, 685, 730]);
	assert_eq!(h.brought().await.len(), 13);

	// One that gets no answer counts too, and so does one a person asks for.
	h.bridge.set(|world| world.down = true);
	assert_eq!(h.read(id).await, Read::Failed);
	h.bridge.set(|world| world.down = false);
	let mut synced = 0;
	while h.ask("sync", json!({"connectionId": id})).await.is_ok() {
		synced += 1;
	}
	assert_eq!((h.bridge.asked().len(), synced), (5, 4));
}

pub(super) async fn a_balance_that_is_days_old_leaves_out_what_was_paid_since(h: Home) {
	h.bridge.set(|world| {
		let payments = vec![
			paid("before", 5, "-1.00", "Cafe"),
			paid("after", 2, "-20.00", "Shop"),
		];
		let mut held = holds("Example Bank", "1", "100.00", payments);
		held.age = 3;
		world.accounts = vec![held];
	});
	let id = h.link().await;
	let account = h.open("Example Bank Current", "checking").await;
	assert_eq!(h.balance(&account).await, 8_000);
	assert_eq!(
		h.feed("Example Bank Current").await["balanceMinor"],
		10_000,
		"the bank's own figure is shown as the bank gave it"
	);
	// One press reconciles what that figure has in it, and no more.
	let feed = json!({"feedId": h.feed("Example Bank Current").await["id"]});
	let shop = async || {
		let mut rows = h.rows(&account).await;
		rows.retain(|t| t.amount_minor == -2_000);
		rows.remove(0).status
	};
	let check = h.does("bankFeed", "reconcile", feed.clone()).await;
	assert_eq!(
		(&check["agrees"], &check["bankMinor"]),
		(&json!(true), &json!(10_000))
	);
	assert_ne!(shop().await, "reconciled");
	h.bridge.set(|world| {
		let held = world.account("1");
		(held.age, held.balance) = (0, "80.00");
	});
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.balance(&account).await, 8_000);
	assert_eq!(h.rows(&account).await.len(), 3);
	let check = h.does("bankFeed", "reconcile", feed).await;
	assert_eq!(
		(&check["agrees"], &check["bankMinor"]),
		(&json!(true), &json!(8_000))
	);
	assert_eq!(shop().await, "reconciled");
}

pub(super) async fn a_balance_from_later_in_a_read_is_not_used(h: Home) {
	h.bridge
		.set(|world| world.accounts = vec![holds("Example Bank", "1", "100.00", two_years())]);
	let id = h.connect().await;
	h.edit(id, |row| {
		row.requests_on = Some(held::midnight(leptoskit_db::now()));
		row.requests_made = 11;
	})
	.await;
	assert_eq!(h.read(id).await, Read::Waiting);
	// The person does not wait for the rest.
	let account = h.open("Example Bank Current", "checking").await;
	assert_eq!(h.feed("Example Bank Current").await["state"], "opening");

	// By the next day they have paid for something, which the bank's figure
	// then includes and the rest of this read does not list.
	h.edit(id, |row| {
		tomorrow(row);
		row.walk_began_at = row.walk_began_at.map(|at| at - hours(1));
	})
	.await;
	h.bridge.set(|world| {
		let held = world.account("1");
		held.balance = "70.00";
		held.payments.push(paid("new", 0, "-30.00", "Shop"));
	});
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.balance(&account).await, 10_000);
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.balance(&account).await, 7_000);
	assert_eq!(h.feed("Example Bank Current").await["balanceMinor"], 7_000);
}

pub(super) async fn an_account_that_goes_missing_is_said_unless_it_is_unwanted(h: Home) {
	let everything = vec![
		holds("Alpha Bank", "a", "10.00", vec![]),
		holds("Beta Bank", "b", "20.00", vec![]),
		holds("Gamma Bank", "c", "30.00", vec![]),
	];
	h.bridge.set(|world| world.accounts = everything.clone());
	let id = h.link().await;
	h.open("Beta Bank Current", "checking").await;
	let unwanted = h.feed("Gamma Bank Current").await["id"].clone();
	h.does("bankFeed", "unlink", json!({"feedId": unwanted}))
		.await;
	h.bridge.set(|world| world.accounts.truncate(1));
	assert_eq!(h.read(id).await, Read::Done);
	let missing = ("missing".to_owned(), "Beta Bank Current".to_owned());
	assert_eq!(h.problems().await, [missing]);
	h.bridge.set(|world| world.accounts = everything);
	assert_eq!(h.read(id).await, Read::Done);
	assert!(h.problems().await.is_empty());
}

pub(super) async fn one_reader_at_a_time(h: Home) {
	h.bridge.set(|world| {
		world.accounts = vec![holds(
			"Example Bank",
			"1",
			"10.00",
			vec![paid("a", 1, "-1.00", "Cafe")],
		)];
		world.slow = std::time::Duration::from_millis(20);
	});
	let id = h.connect().await;
	let reads = join_all((0..6).map(|_| h.read(id))).await;
	assert!(reads.contains(&Read::Done));
	assert!(
		reads
			.iter()
			.all(|read| matches!(read, Read::Done | Read::Busy))
	);
	// "Update now" waits for its turn instead.
	h.edit(id, tomorrow).await;
	let (_, synced) = tokio::join!(h.read(id), h.ask("sync", json!({"connectionId": id})));
	assert_eq!(synced.unwrap()["status"], "linked");
	assert_eq!(h.bridge.set(|world| world.most_at_once), 1);
	assert_eq!(h.brought().await, ["a"]);

	// One left behind by a server that stopped does not hold it for long.
	h.edit(id, |row| {
		row.lease = Some(Uuid::new_v4());
		row.lease_until = Some(leptoskit_db::now() + hours(1));
	})
	.await;
	assert_eq!(h.read(id).await, Read::Busy);
	h.edit(id, |row| {
		row.lease_until = Some(leptoskit_db::now() - hours(1));
	})
	.await;
	assert_eq!(h.read(id).await, Read::Done);
}

pub(super) async fn nobody_else_can_use_a_connection(h: Home) {
	h.bridge
		.set(|world| world.accounts = vec![holds("Example Bank", "1", "10.00", vec![])]);
	let id = h.link().await;
	let [outsider, viewer, editor] = [
		person(&h.state, "outsider").await,
		person(&h.state, "viewer").await,
		person(&h.state, "editor").await,
	];
	join(&h.state, h.entity, viewer.user, "viewer").await;
	join(&h.state, h.entity, editor.user, "editor").await;
	let (entity, connection) = (json!({"entityId": h.entity}), json!({"connectionId": id}));
	let paste = h.paste(&h.bridge.token());
	let refused = async |who: &Person, method: &str, args: &Value| {
		h.ask_as(who, method, args.clone()).await.unwrap_err().code
	};
	for (method, args) in [
		("offer", &entity),
		("connections", &entity),
		("connect", &paste),
		("sync", &connection),
		("disconnect", &connection),
	] {
		let code = refused(&outsider, method, args).await;
		assert_eq!(code, "ForbiddenException", "{method}");
	}
	// Someone who only looks sees that it is there.
	let offered = h.ask_as(&viewer, "offer", entity.clone()).await.unwrap();
	assert_eq!(offered["available"], false);
	let seen = h
		.ask_as(&viewer, "connections", entity.clone())
		.await
		.unwrap();
	assert_eq!(
		(&seen[0]["id"], &seen[0]["mine"]),
		(&json!(id), &json!(false))
	);
	for (method, args) in [
		("connect", &paste),
		("sync", &connection),
		("disconnect", &connection),
	] {
		let code = refused(&viewer, method, args).await;
		assert_eq!(code, "ForbiddenException", "{method}");
	}
	// Someone who edits can update it, and not end or replace it.
	h.ask_as(&editor, "sync", connection.clone()).await.unwrap();
	assert_eq!(
		refused(&editor, "disconnect", &connection).await,
		"ForbiddenException"
	);
	let mut replace = paste.clone();
	replace["connectionId"] = json!(id);
	assert_eq!(
		refused(&editor, "connect", &replace).await,
		"NotFoundException"
	);
	assert_eq!(h.bridge.set(|world| world.claims), 1, "no token was spent");

	// Theirs in turn is the owner's to end.
	let theirs = h.ask_as(&editor, "connect", paste).await.unwrap();
	h.ok("disconnect", json!({"connectionId": theirs["id"]}))
		.await;
	assert_eq!(h.shown().await["id"], json!(id));
	let nobody = Person {
		user: h.me.user,
		headers: HeaderMap::new(),
	};
	let error = h.route(&nobody, "simplefin", "sync", connection).await;
	assert_eq!(error.unwrap_err().code, "AuthenticationRequiredException");
}

pub(super) async fn access_ends_and_a_new_token_goes_on_from_there(h: Home) {
	h.bridge.set(|world| {
		world.accounts = vec![holds(
			"Example Bank",
			"1",
			"10.00",
			vec![paid("a", 2, "-1.00", "Cafe")],
		)];
	});
	let id = h.link().await;
	let account = h.open("Example Bank Current", "checking").await;
	h.bridge.set(fake::World::revoke);
	assert_eq!(h.read(id).await, Read::Ended);
	let row = h.row(id).await.unwrap();
	assert_eq!((row.access_ciphertext, row.access_nonce), (None, None));
	assert_eq!(h.shown().await["status"], "ended");
	assert_eq!(h.feeds().await[0]["link"], "ended");
	assert_eq!(h.balance(&account).await, 1_000, "what it brought stays");
	h.bridge.asked();
	let error = h.ask("sync", json!({"connectionId": id})).await;
	assert_eq!(
		error.unwrap_err().message,
		SimplefinError::Reconnect.to_string()
	);
	let later = leptoskit_db::now() + hours(24 * 30);
	upkeep(&h.state, Some(&h.config), later).await.unwrap();
	assert!(h.bridge.asked().is_empty(), "it is left alone");

	// A token that does not work leaves it as it was.
	let reconnect = || {
		let mut args = h.paste(&h.bridge.token());
		args["connectionId"] = json!(id);
		args
	};
	h.bridge.set(|world| {
		world.claim = Some((500, ""));
		let held = world.account("1");
		held.balance = "7.00";
		held.payments.push(paid("b", 0, "-3.00", "Shop"));
	});
	h.ask("connect", reconnect()).await.unwrap_err();
	assert_eq!(h.shown().await["status"], "ended");
	h.bridge.set(|world| world.claim = None);
	let again = h.ok("connect", reconnect()).await;
	assert_eq!(
		(&again["id"], &again["status"]),
		(&json!(id), &json!("linked"))
	);
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.brought().await, ["a", "b"]);
	assert_eq!(h.balance(&account).await, 700);
	assert_eq!(h.feeds().await.len(), 1);

	// Nor does one break a connection that works.
	h.bridge.set(|world| world.claim = Some((403, "")));
	h.ask("connect", reconnect()).await.unwrap_err();
	assert_eq!(h.read(id).await, Read::Done);
}

pub(super) async fn an_unpaid_subscription_rests_and_comes_back(h: Home) {
	h.bridge
		.set(|world| world.accounts = vec![holds("Example Bank", "1", "10.00", vec![])]);
	let id = h.link().await;
	h.bridge.set(|world| world.status = Some(402));
	let error = h.ask("sync", json!({"connectionId": id})).await;
	assert_eq!(
		error.unwrap_err().message,
		SimplefinError::SubscriptionLapsed.to_string()
	);
	assert_eq!(h.shown().await["status"], "lapsed");
	assert_eq!(h.feeds().await[0]["link"], "failing");
	let row = h.row(id).await.unwrap();
	assert!(row.access_ciphertext.is_some());
	assert!(row.next_at.unwrap() > leptoskit_db::now() + hours(23));
	h.bridge.set(|world| world.status = None);
	let synced = h.ok("sync", json!({"connectionId": id})).await;
	assert_eq!(synced["status"], "linked");
}

pub(super) async fn no_secret_is_answered_exported_or_left_behind(h: Home) {
	h.bridge.set(|world| {
		world.accounts = vec![holds(
			"Example Bank",
			"1",
			"10.00",
			vec![paid("a", 1, "-1.00", "Cafe")],
		)];
	});
	let token = h.bridge.token();
	let clean = |what: &str, text: &str| {
		assert!(
			!text.contains(CANARY) && !text.contains(&token),
			"{what} holds a secret"
		);
	};
	let made = h.ok("connect", h.paste(&token)).await;
	clean("connect", &made.to_string());
	let connection = json!({"connectionId": made["id"]});
	let synced = h.ok("sync", connection.clone()).await;
	clean("sync", &synced.to_string());
	clean("connections", &h.shown().await.to_string());
	clean("the bank accounts", &json!(h.feeds().await).to_string());

	// Not in the database in the clear, whoever reads the row.
	let id = id::<SimplefinConnection>(&made, "id").unwrap();
	let row = h.row(id).await.unwrap();
	let sealed = row.access_ciphertext.unwrap();
	let address = secret_box::open(&sealed, row.access_nonce.as_ref().unwrap(), KEY).unwrap();
	assert!(address.contains(CANARY), "it is what is sealed");
	clean(
		"the row",
		&format!("{sealed} {:?} {}", row.access_nonce, row.token_hash),
	);

	let link = h.does("settings", "createExportLink", json!({})).await;
	let path = link.as_str().unwrap().strip_prefix(ORIGIN).unwrap();
	let export = h.get(path).await;
	clean("the export", &export);
	assert!(!export.contains(&sealed) && !export.contains(&row.token_hash));
	assert!(export.contains("\"bankTokenConnections\"") && export.contains(HOST));

	h.bridge.set(|world| world.down = true);
	let error = h.ask("sync", connection.clone()).await.unwrap_err();
	clean("an error", &format!("{error:?}"));
	let error = h.ask("connect", h.paste(&h.bridge.token())).await;
	clean("a failed claim", &format!("{:?}", error.unwrap_err()));

	// What it brought stays when it goes, and the address does not.
	h.open("Example Bank Current", "checking").await;
	h.ok("disconnect", connection).await;
	assert_eq!(h.stored().await, 0);
	assert_eq!(h.brought().await, ["a"]);
	assert_eq!(h.feeds().await[0]["connectionId"], Value::Null);
}

pub(super) async fn a_person_who_leaves_a_budget_takes_their_connection(h: Home) {
	h.bridge.set(|world| {
		world.accounts = vec![holds(
			"Example Bank",
			"1",
			"10.00",
			vec![paid("a", 1, "-1.00", "Cafe")],
		)];
	});
	let host = person(&h.state, "host").await;
	for what in ["read", "ended", "archived", "not offered"] {
		let shared = budget(&h.state, host.user).await;
		join(&h.state, shared, h.me.user, "editor").await;
		let args = json!({"entityId": shared, "token": h.bridge.token()});
		let made = h.ok("connect", args).await;
		let id = id::<SimplefinConnection>(&made, "id").unwrap();
		assert_eq!(h.read(id).await, Read::Done);
		let feeds = async || {
			let args = json!({"entityId": shared});
			h.route(&host, "bankFeed", "list", args).await.unwrap()
		};
		let open = json!({"feedId": feeds().await[0]["id"], "kind": "checking"});
		h.route(&host, "bankFeed", "open", open).await.unwrap();
		match what {
			"ended" => {
				h.bridge.set(fake::World::revoke);
				assert_eq!(h.read(id).await, Read::Ended);
			}
			"archived" => {
				let args = json!({"entityId": shared});
				h.route(&host, "entity", "archive", args).await.unwrap();
			}
			_ => {}
		}
		let config = (what != "not offered").then_some(&h.config);
		let now = leptoskit_db::now();
		// While they can edit the budget it is theirs to keep there.
		upkeep(&h.state, config, now).await.unwrap();
		assert!(h.row(id).await.is_some(), "{what}");

		openbudget_db::EntityMember::update()
			.filter(|m| m.entity_id.eq(shared) & m.user_id.eq(h.me.user))
			.set(|m| m.role, "viewer".to_owned())
			.run(&h.state.db)
			.await
			.unwrap();
		h.bridge.asked();
		if what == "read" {
			assert_eq!(h.read(id).await, Read::Ended);
		} else {
			upkeep(&h.state, config, now).await.unwrap();
		}
		assert!(h.row(id).await.is_none(), "{what}");
		assert!(h.bridge.asked().is_empty(), "{what}");
		// What it brought is that budget's.
		let left = feeds().await;
		assert_eq!(left[0]["connectionId"], Value::Null, "{what}");
		assert!(left[0]["accountId"].is_string(), "{what}");
	}
}

pub(super) async fn deleting_a_budget_or_an_account_deletes_the_address(h: Home) {
	h.bridge.set(|world| {
		world.accounts = vec![holds(
			"Example Bank",
			"1",
			"10.00",
			vec![paid("a", 1, "-1.00", "Cafe")],
		)];
	});
	let link = async |entity: Id<Entity>| {
		let args = json!({"entityId": entity, "token": h.bridge.token()});
		let made = h.ok("connect", args).await;
		let id = id::<SimplefinConnection>(&made, "id").unwrap();
		assert_eq!(h.read(id).await, Read::Done);
		id
	};
	let other = budget(&h.state, h.me.user).await;
	let (kept, gone) = (link(h.entity).await, link(other).await);
	h.does(
		"entity",
		"delete",
		json!({"entityId": other, "confirmName": "Household"}),
	)
	.await;
	assert!(h.row(gone).await.is_none() && h.row(kept).await.is_some());

	// Their account, with a budget of their own and one they share.
	let host = person(&h.state, "host").await;
	let shared = budget(&h.state, host.user).await;
	join(&h.state, shared, h.me.user, "editor").await;
	link(shared).await;
	let feeds = async || {
		let args = json!({"entityId": shared});
		h.route(&host, "bankFeed", "list", args).await.unwrap()
	};
	let open = json!({"feedId": feeds().await[0]["id"], "kind": "checking"});
	h.route(&host, "bankFeed", "open", open).await.unwrap();
	h.does("settings", "deleteAccount", json!({})).await;
	assert_eq!(h.stored().await, 0);
	let left = feeds().await;
	assert_eq!(left[0]["connectionId"], Value::Null);
	assert!(left[0]["accountId"].is_string());
	assert_eq!(h.bridge.set(|world| world.claims), 3);
}

pub(super) async fn the_schedule_reads_what_is_due_and_rests_after_a_failure(h: Home) {
	h.bridge
		.set(|world| world.accounts = vec![holds("Example Bank", "1", "10.00", vec![])]);
	let ran = async |config: &Config, after: chrono::Duration| {
		h.bridge.asked();
		let now = leptoskit_db::now() + after;
		let report = upkeep(&h.state, Some(config), now).await.unwrap();
		(report.done, report.failed, h.bridge.asked().len())
	};
	let rests = async |id| h.row(id).await.unwrap().next_at.unwrap() - leptoskit_db::now();
	// A first read the server was stopped in, then every six hours.
	let id = h.connect().await;
	assert_eq!(ran(&h.config, hours(0)).await, (1, 0, 2));
	assert!((hours(5)..hours(7)).contains(&rests(id).await));
	assert_eq!(ran(&h.config, hours(5)).await, (0, 0, 0));
	assert_eq!(ran(&h.config, hours(7)).await, (1, 0, 1));

	h.bridge.set(|world| world.down = true);
	assert_eq!(ran(&h.config, hours(7)).await, (0, 1, 1));
	assert!((hours(1)..hours(3)).contains(&rests(id).await));
	assert_eq!(h.shown().await["failing"], true);
	assert_eq!(ran(&h.config, hours(1)).await, (0, 0, 0));
	h.bridge.set(|world| world.down = false);
	assert_eq!(ran(&h.config, hours(3)).await, (1, 0, 1));
	assert_eq!(h.shown().await["failing"], false);

	// The server no longer allows the host, or has lost its key: nothing is
	// asked, and the address is kept for when that is put right.
	let other_key = STANDARD.encode([7; 32]);
	for config in [
		h.bridge.config("other.example"),
		Config::new(h.config.client.clone(), other_key).unwrap(),
	] {
		assert_eq!(ran(&config, hours(7)).await, (0, 1, 0));
		assert!(h.row(id).await.unwrap().access_ciphertext.is_some());
	}
	assert_eq!(ran(&h.config, hours(3)).await, (1, 0, 1));

	// Not an archived budget's.
	h.does("entity", "archive", json!({"entityId": h.entity}))
		.await;
	assert_eq!(ran(&h.config, hours(7)).await, (0, 0, 0));
	assert!(h.row(id).await.is_some());

	// A claim the server was stopped in leaves nothing.
	let hash = Uuid::new_v4().to_string();
	Held::reserve(&h.state.db, h.entity, h.me.user, hash)
		.await
		.unwrap();
	ran(&h.config, hours(0)).await;
	assert_eq!(h.stored().await, 2);
	ran(&h.config, hours(1)).await;
	assert_eq!(h.stored().await, 1);
}
