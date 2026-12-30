//! What must hold whatever a bank says.

pub(super) use super::sorting::a_filing_is_undone_with_the_rule_it_made;
pub(super) use super::sorting::a_late_bank_change_keeps_a_filed_payment_in_place;
pub(super) use super::sorting::a_missing_envelope_or_a_rule_turned_off_stops_filing;
pub(super) use super::sorting::a_mixed_payee_waits_for_the_person;
pub(super) use super::sorting::a_payee_always_in_one_envelope_is_filed_as_it_arrives;
pub(super) use super::sorting::a_reconciled_payment_is_sorted_without_unlocking_it;
pub(super) use super::sorting::a_rule_for_a_hidden_envelope_files_nothing;
pub(super) use super::sorting::another_budget_and_a_viewer_change_nothing;
pub(super) use super::sorting::days_are_counted_by_the_calendar;
pub(super) use super::sorting::the_count_on_the_way_in_is_the_lists_own;
pub(super) use super::sorting::the_list_groups_every_account_by_payee;
pub(super) use super::sorting::the_sorted_pile_says_who_filed_and_goes_back_pile_by_pile;
pub(super) use super::sorting::two_thousand_payments_are_sorted_at_once;
pub(super) use super::sorting::what_an_app_filed_is_not_the_persons_choice;
pub(super) use super::sorting::what_is_settled_some_other_way_is_never_filed;
pub(super) use super::sorting::what_was_filed_can_be_taken_back;
use super::*;

/// An account with nothing in it holds what the bank says it holds, with
/// what happened before today as history.
pub(super) async fn an_empty_account_starts_from_the_banks_balance(b: Book) {
	let account = b.account("Everyday", None).await;
	let mut bank = Bank::holding(
		94_300,
		&[
			("old", 40, -2_000, "Bookshop"),
			("pay", 12, 150_000, "Employer"),
			("yesterday", 1, -700, "Bakery"),
			("today", 0, -500, "Cafe"),
		],
	);
	let feed = b.link(&bank, &account).await;
	assert_eq!(feed["state"], "linked");
	assert_eq!(feed["accountId"], account.as_str());
	assert_eq!(b.balance(&account).await, 94_300);
	let rows = b.rows(&account).await;
	let kinds: Vec<_> = rows
		.iter()
		.map(|t| (t.kind.as_str(), t.amount_minor))
		.collect();
	assert_eq!(
		kinds[..3],
		[("history", -2_000), ("history", 150_000), ("history", -700)]
	);
	assert!(kinds.contains(&("openingBalance", 94_800)), "{kinds:?}");
	assert!(kinds.contains(&("standard", -500)), "{kinds:?}");
	assert_eq!(
		rows.iter()
			.find(|t| t.kind == "openingBalance")
			.unwrap()
			.date,
		b.today()
	);

	// What the bank says next counts.
	bank.balance = Some(93_100);
	bank.said.push(("later", 0, -1_200, "Market"));
	assert_eq!(b.read(&bank).await.unwrap(), 0);
	assert_eq!(b.balance(&account).await, 93_100);
	let shown = b.ok("account", "get", json!({"accountId": account})).await;
	assert_eq!(shown["reportedBalanceMinor"], 93_100);

	// A bank account with no account named gets one of its own.
	let mut savings = Bank::holding(5_000, &[("in", 3, 5_000, "Transfer in")]);
	(savings.kind, savings.open) = ("savings", true);
	b.read(&savings).await.unwrap();
	let feeds = b.feeds().await;
	let own = feeds[1]["accountId"].as_str().unwrap();
	assert_eq!(b.balance(own).await, 5_000);
	let own = b.ok("account", "get", json!({"accountId": own})).await;
	assert_eq!(
		(&own["name"], &own["kind"], &own["onBudget"]),
		(&json!("Current account"), &json!("savings"), &json!(true))
	);
}

/// The owner's case: an account opened with £1,000 and a few typed entries,
/// then linked.
pub(super) async fn typed_entries_stand_for_the_banks_and_nothing_is_added_twice(b: Book) {
	let account = b.account("Monzo", Some((100_000, 10))).await;
	let lunch = b.typed(&account, 6, -1_250, "Lunch with Sam").await;
	let train = b.typed(&account, 4, -4_500, "Train").await;
	assert_eq!(b.balance(&account).await, 94_250);
	let bank = Bank::holding(
		92_250,
		&[
			("before", 30, -9_900, "Dentist"),
			("lunch", 5, -1_250, "DISHOOM SHOREDITCH"),
			("train", 4, -4_500, "LNER"),
			("new", 2, -2_000, "Bookshop"),
		],
	);
	let feed = b.link(&bank, &account).await;
	assert_eq!((&feed["toReview"], &feed["held"]), (&json!(0), &json!(0)));
	assert_eq!(b.balance(&account).await, 92_250);
	assert_eq!(
		b.rows(&account).await.len(),
		5,
		"an opening balance, two typed, one new and one of history"
	);
	for (id, row, name, ago) in [
		("lunch", &lunch, "Lunch with Sam", 6),
		("train", &train, "Train", 4),
	] {
		let kept = b.row(id).await.unwrap();
		assert_eq!(kept.id.to_string(), *row, "{id} is the person's own entry");
		assert_eq!(
			(kept.description.as_str(), kept.date),
			(name, b.day(ago)),
			"their words and day stay"
		);
		assert_eq!(kept.kind, "standard");
		assert!(b.entry(id).await.joined);
	}
	assert_eq!(b.row("before").await.unwrap().kind, "history");
	assert_eq!(b.row("new").await.unwrap().kind, "standard");

	// The bank can still settle a joined payment for more.
	let mut settled = Bank::holding(92_000, &[("lunch", 5, -1_500, "DISHOOM SHOREDITCH")]);
	settled.connection = bank.connection;
	b.read(&settled).await.unwrap();
	let kept = b.row("lunch").await.unwrap();
	assert_eq!(
		(kept.amount_minor, kept.description.as_str(), kept.date),
		(-1_500, "Lunch with Sam", b.day(6))
	);
	assert_eq!(b.balance(&account).await, 92_000);
}

/// Two entries that could each be the payment are the person's to tell
/// apart. Until then the payment is in no balance.
pub(super) async fn an_uncertain_match_waits_for_the_person(b: Book) {
	let account = b.account("Everyday", Some((50_000, 30))).await;
	let coffee = b.typed(&account, 9, -500, "Coffee").await;
	let ticket = b.typed(&account, 7, -500, "Bus ticket").await;
	let distant = b.typed(&account, 20, -900, "Lunch").await;
	let bank = Bank::holding(
		0,
		&[
			("maybe", 8, -500, "SUMUP *7731"),
			("far", 14, -900, "PRET"),
			("sure", 3, -100, "Shop"),
		],
	);
	let feed = b.link(&bank, &account).await;
	assert_eq!((&feed["toReview"], &feed["held"]), (&json!(2), &json!(0)));
	assert_eq!(b.balance(&account).await, 50_000 - 500 - 500 - 900 - 100);
	assert!(b.row("maybe").await.is_none());

	let waiting = b.waiting().await;
	let names = |entry: &Value| {
		let mut names: Vec<_> = entry["candidates"]
			.as_array()
			.unwrap()
			.iter()
			.map(|c| c["transaction"]["description"].as_str().unwrap().to_owned())
			.collect();
		names.sort();
		names
	};
	let maybe = waiting
		.iter()
		.find(|w| w["description"] == "SUMUP *7731")
		.unwrap();
	let far = waiting.iter().find(|w| w["description"] == "PRET").unwrap();
	assert_eq!(
		(&maybe["reason"], names(maybe)),
		(&json!("match"), vec!["Bus ticket".into(), "Coffee".into()])
	);
	assert_eq!(names(far), ["Lunch"]);

	// Reading the bank again asks nothing new and adds nothing.
	assert_eq!(b.read(&bank).await.unwrap(), 0);
	assert_eq!(b.waiting().await.len(), 2);

	// An entry that could not be it is refused.
	let wrong = json!({"entryId": maybe["id"], "action": "join", "transactionId": distant});
	assert_eq!(
		b.ask("bankFeed", "resolve", wrong).await.unwrap_err().code,
		"ValidationException"
	);
	let joined = b
		.ok(
			"bankFeed",
			"resolve",
			json!({"entryId": maybe["id"], "action": "join", "transactionId": ticket}),
		)
		.await;
	assert_eq!(joined["toReview"], 1);
	assert_eq!(b.row("maybe").await.unwrap().id.to_string(), ticket);
	let again = json!({"entryId": maybe["id"], "action": "join", "transactionId": coffee});
	assert_eq!(
		b.ask("bankFeed", "resolve", again).await.unwrap_err().code,
		"ValidationException"
	);

	// The other was a second lunch, so the person adds it.
	b.ok(
		"bankFeed",
		"resolve",
		json!({"entryId": far["id"], "action": "add"}),
	)
	.await;
	assert_eq!(
		b.balance(&account).await,
		50_000 - 500 - 500 - 900 - 100 - 900
	);
	assert!(b.waiting().await.is_empty());

	// One the person leaves out stays out.
	let extra = Bank {
		connection: bank.connection,
		..Bank::holding(0, &[("again", 4, -500, "SUMUP *7731")])
	};
	b.read(&extra).await.unwrap();
	let waiting = b.waiting().await;
	assert_eq!(names(&waiting[0]), ["Coffee"], "the ticket is spoken for");
	b.ok(
		"bankFeed",
		"resolve",
		json!({"entryId": waiting[0]["id"], "action": "ignore"}),
	)
	.await;
	b.read(&extra).await.unwrap();
	assert!(b.row("again").await.is_none());
	assert_eq!(
		b.balance(&account).await,
		50_000 - 500 - 500 - 900 - 100 - 900
	);
}

/// Drops what history adds beside the plan, so the rest can be compared.
fn without_history(mut value: Value) -> Value {
	fn strip(value: &mut Value) {
		match value {
			Value::Object(map) => {
				map.remove("historyMinor");
				map.remove("historyIncomeMinor");
				map.values_mut().for_each(strip);
			}
			Value::Array(list) => list.iter_mut().for_each(strip),
			_ => {}
		}
	}
	strip(&mut value);
	value
}

/// Two years arrive on an account in use, some of it in categories, and no
/// figure of any plan, balance or net worth moves by a penny.
pub(super) async fn two_years_of_history_change_no_balance_and_no_plan(b: Book) {
	let account = b.account("Everyday", Some((100_000, 60))).await;
	let category = b
		.ok(
			"category",
			"create",
			json!({"entityId": b.entity, "name": "Everyday"}),
		)
		.await;
	let envelope = b
		.ok(
			"envelope",
			"create",
			json!({"entityId": b.entity, "categoryId": category["id"], "name": "Groceries"}),
		)
		.await;
	// A payee the person has a rule for, so history lands in a category.
	let payee = b
		.ok(
			"payee",
			"create",
			json!({"entityId": b.entity, "name": "Grocer"}),
		)
		.await;
	b.ok(
		"transactionRule",
		"create",
		json!({"entityId": b.entity, "payeeId": payee["id"], "envelopeId": envelope["id"]}),
	)
	.await;
	b.typed(&account, 20, -3_000, "Market").await;
	b.ok(
		"budget",
		"setAllocations",
		json!({"entityId": b.entity, "month": b.month(0), "allocations": [{"envelopeId": envelope["id"], "allocatedMinor": 20_000}]}),
	)
	.await;

	let months: Vec<i32> = [0, 1, 2, 3, 13].iter().map(|back| b.month(*back)).collect();
	let worth = json!({
		"entityIds": [b.entity], "currencyCode": "GBP", "granularity": "month",
		"fromDate": b.date(420), "toDate": b.date(0),
	});
	let snapshot = async || {
		let mut figures = vec![json!(b.balance(&account).await)];
		for month in &months {
			figures.push(without_history(b.plan(*month).await));
		}
		figures.push(
			b.ok("report", "ageOfMoney", json!({"entityId": b.entity}))
				.await,
		);
		figures.push(b.ok("report", "netWorth", worth.clone()).await);
		figures.push(b.ok("report", "netWorthHistory", worth.clone()).await);
		figures.push(json!(
			b.ok(
				"transaction",
				"list",
				json!({"query": {"entityId": b.entity, "uncategorizedOnly": true}})
			)
			.await["items"]
				.as_array()
				.unwrap()
				.len()
		));
		figures
	};
	let before = snapshot().await;

	let ids: Vec<&'static str> = (0..1_400)
		.map(|n| &*Box::leak(format!("history-{n}").into_boxed_str()))
		.collect();
	let mut said: Vec<Said> = ids
		.iter()
		.enumerate()
		.map(|(n, id)| {
			let (n, ago) = (n as i64, 61 + n as i64 / 2);
			match n % 28 {
				0 => (*id, ago, 210_037, "Employer"),
				1..=9 => (*id, ago, -(1_111 + n % 977), "Grocer"),
				_ => (*id, ago, -(300 + n % 641), "Shop"),
			}
		})
		.collect();
	let past: i64 = said.iter().map(|s| s.2).sum();
	assert_ne!(past, 0);
	// Only the £30 typed since the opening balance is the bank's news.
	said.push(("market", 20, -3_000, "MARKET STALL"));
	let feed = b.link(&Bank::holding(97_000, &said), &account).await;
	assert_eq!((&feed["toReview"], &feed["held"]), (&json!(0), &json!(0)));

	assert_eq!(b.rows(&account).await.len(), said.len() + 1);
	let after = snapshot().await;
	for (was, is) in before.iter().zip(&after) {
		assert_eq!(was, is);
	}

	// It is still a record: it shows in the register and in search, and
	// counts in what was spent and in what a category usually takes.
	let month = b.month(6);
	let spent = b
		.ok(
			"report",
			"spending",
			json!({"entityId": b.entity, "fromMonth": month, "toMonth": month, "grouping": "envelope", "byMonth": false}),
		)
		.await;
	let groceries = spent
		.as_array()
		.unwrap()
		.iter()
		.find(|g| g["name"] == "Groceries")
		.expect("history is spending");
	let plan = b.plan(month).await;
	let came_in: i64 = said
		.iter()
		.filter(|s| s.2 > 0 && b.date(s.1)[..7].replace('-', "") == month.to_string())
		.map(|s| s.2)
		.sum();
	assert!(came_in > 0);
	assert_eq!(plan["summary"]["historyIncomeMinor"], came_in);
	assert_eq!(plan["summary"]["incomeMinor"], 0);
	let row = plan["envelopes"]
		.as_array()
		.unwrap()
		.iter()
		.find(|e| e["envelope"]["name"] == "Groceries")
		.unwrap();
	assert_eq!(row["historyMinor"], groceries["outflowMinor"]);
	assert_eq!(
		(&row["activityMinor"], &row["availableMinor"]),
		(&json!(0), &json!(0))
	);
	let found = b
		.ok(
			"transaction",
			"list",
			json!({"query": {"entityId": b.entity, "search": "Employer", "limit": 5}}),
		)
		.await;
	let shown = &found["items"][0]["transaction"];
	// Installed apps know no kind called history.
	assert_eq!(
		(&shown["kind"], &shown["history"]),
		(&json!("standard"), &json!(true))
	);
	let typed = b
		.ok(
			"transaction",
			"list",
			json!({"query": {"entityId": b.entity, "search": "Market", "limit": 5}}),
		)
		.await;
	assert!(typed["items"][0]["transaction"].get("history").is_none());
}

/// The same row follows the payment, and the balance follows the row.
pub(super) async fn a_pending_payment_settles_higher_and_is_then_reversed(b: Book) {
	let account = b.account("Everyday", Some((20_000, 5))).await;
	let mut bank = Bank::holding(19_000, &[("fuel", 1, -1_000, "Petrol")]);
	bank.pending = vec!["fuel"];
	bank.category = Some("transport");
	b.link(&bank, &account).await;
	let row = b.row("fuel").await.unwrap();
	assert!(b.entry("fuel").await.pending);
	assert_eq!(b.balance(&account).await, 19_000);
	// The bank's category is shown beside the transaction and is no category
	// of the person's.
	let shown = b
		.ok("transaction", "get", json!({"transactionId": row.id}))
		.await;
	assert_eq!(shown["bankCategory"], "transport");
	assert!(shown["lines"][0]["envelopeId"].is_null());

	bank.said = vec![("fuel", 1, -5_250, "Petrol station")];
	bank.pending.clear();
	assert_eq!(b.read(&bank).await.unwrap(), 0);
	let settled = b.row("fuel").await.unwrap();
	assert_eq!(settled.id, row.id);
	assert_eq!(
		(settled.amount_minor, settled.description.as_str()),
		(-5_250, "Petrol station")
	);
	assert_eq!(b.balance(&account).await, 14_750);
	assert!(!b.entry("fuel").await.pending);
	let line = b
		.ok("transaction", "get", json!({"transactionId": row.id}))
		.await;
	assert_eq!(
		line["lines"][0]["amountMinor"], -5_250,
		"the plan reads the line"
	);

	bank.said.clear();
	bank.gone = vec!["fuel", "never seen"];
	b.read(&bank).await.unwrap();
	let reversed = b.row("fuel").await.unwrap();
	assert_eq!((reversed.id, reversed.amount_minor), (row.id, 0));
	assert_eq!(b.balance(&account).await, 20_000);
	b.read(&bank).await.unwrap();
	assert_eq!(b.balance(&account).await, 20_000);

	// And it can come back.
	bank.gone.clear();
	bank.said = vec![("fuel", 1, -5_250, "Petrol station")];
	b.read(&bank).await.unwrap();
	assert_eq!(b.row("fuel").await.unwrap().id, row.id);
	assert_eq!(b.balance(&account).await, 14_750);
}

/// The opening balance already holds what history came to.
pub(super) async fn what_the_bank_changes_about_history_moves_no_balance(b: Book) {
	let account = b.account("Everyday", Some((20_000, 5))).await;
	let mut bank = Bank::holding(
		20_000,
		&[("old", 9, -1_000, "Hotel"), ("older", 12, -400, "Cafe")],
	);
	b.link(&bank, &account).await;
	bank.said = vec![("old", 9, -1_300, "Hotel")];
	bank.gone = vec!["older"];
	b.read(&bank).await.unwrap();
	assert_eq!(b.row("old").await.unwrap().amount_minor, -1_300);
	assert_eq!(b.row("older").await.unwrap().amount_minor, 0);
	assert_eq!(b.balance(&account).await, 20_000);
	// Dated again after the opening balance, it counts from then on.
	bank.gone.clear();
	bank.said = vec![("old", 3, -1_300, "Hotel")];
	b.read(&bank).await.unwrap();
	assert_eq!(b.row("old").await.unwrap().kind, "standard");
	assert_eq!(b.balance(&account).await, 18_700);
	bank.said = vec![("old", 9, -1_300, "Hotel")];
	b.read(&bank).await.unwrap();
	assert_eq!(b.row("old").await.unwrap().kind, "history");
	assert_eq!(b.balance(&account).await, 20_000);
}

/// Each field is the bank's until the person changes that field.
pub(super) async fn an_edited_field_stays_as_the_person_left_it(b: Book) {
	let account = b.account("Everyday", Some((20_000, 9))).await;
	let mut bank = Bank::holding(
		0,
		&[
			("name", 3, -1_000, "SQ *8841"),
			("sum", 3, -2_000, "Shared taxi"),
			("day", 3, -300, "Kiosk"),
		],
	);
	b.link(&bank, &account).await;
	let edit = async |id: &str, ago: i64, minor: i64, name: &str| {
		let row = b.row(id).await.unwrap();
		let input = json!({"accountId": account, "date": b.date(ago), "amountMinor": minor, "description": name});
		b.ok(
			"transaction",
			"update",
			json!({"transactionId": row.id, "input": input}),
		)
		.await;
	};
	edit("name", 3, -1_000, "Birthday dinner").await;
	edit("sum", 3, -1_200, "Shared taxi").await;
	edit("day", 2, -300, "Kiosk").await;
	bank.said = vec![
		("name", 3, -1_100, "SQ *8841 LTD"),
		("sum", 4, -2_200, "Shared taxi"),
		("day", 5, -350, "Kiosk Ltd"),
	];
	assert_eq!(b.read(&bank).await.unwrap(), 0);
	let now = async |id: &str| {
		let row = b.row(id).await.unwrap();
		(row.amount_minor, row.description, row.date)
	};
	assert_eq!(
		now("name").await,
		(-1_100, "Birthday dinner".into(), b.day(3))
	);
	assert_eq!(now("sum").await, (-1_200, "Shared taxi".into(), b.day(4)));
	assert_eq!(now("day").await, (-350, "Kiosk Ltd".into(), b.day(2)));
	assert_eq!(b.balance(&account).await, 20_000 - 1_100 - 1_200 - 350);
	// It is still theirs the next time the bank changes it.
	bank.said = vec![("sum", 4, -2_400, "Shared taxi")];
	b.read(&bank).await.unwrap();
	assert_eq!(now("sum").await.0, -1_200);
	assert_eq!(b.feed().await["held"], 0);
}

pub(super) async fn a_reconciled_row_stays_until_it_is_unlocked(b: Book) {
	let account = b.account("Everyday", Some((20_000, 9))).await;
	let mut bank = Bank::holding(
		18_000,
		&[("bill", 3, -2_000, "Water"), ("old", 20, -700, "Cafe")],
	);
	b.link(&bank, &account).await;
	let row = b.row("bill").await.unwrap();
	let ids: Vec<_> = b.rows(&account).await.iter().map(|t| t.id).collect();
	b.ok(
		"transaction",
		"bulkSetStatus",
		json!({"transactionIds": ids, "status": "cleared"}),
	)
	.await;
	// History is in no statement, so the bank's figure is what remains.
	let done = b
		.ok(
			"transaction",
			"reconcile",
			json!({"accountId": account, "statementDate": b.date(0), "statementBalanceMinor": 18_000, "createAdjustment": false}),
		)
		.await;
	assert_eq!(b.row("bill").await.unwrap().status, "reconciled", "{done}");
	bank.said = vec![("bill", 3, -2_300, "Water")];
	b.read(&bank).await.unwrap();
	assert_eq!(b.row("bill").await.unwrap().amount_minor, -2_000);
	assert_eq!(b.balance(&account).await, 18_000);
	assert_eq!(b.feed().await["held"], 1);
	b.ok(
		"transaction",
		"setStatus",
		json!({"transactionIds": [row.id], "status": "cleared"}),
	)
	.await;
	b.read(&bank).await.unwrap();
	assert_eq!(b.row("bill").await.unwrap().amount_minor, -2_300);
	assert_eq!(b.balance(&account).await, 17_700);
	assert_eq!(b.feed().await["held"], 0);
}

pub(super) async fn importing_the_same_again_changes_nothing(b: Book) {
	let account = b.account("Everyday", Some((20_000, 9))).await;
	b.typed(&account, 4, -600, "Lunch").await;
	b.typed(&account, 6, -800, "One").await;
	b.typed(&account, 4, -800, "Two").await;
	let bank = Bank::holding(
		0,
		&[
			("history", 30, -100, "Cafe"),
			("joined", 4, -600, "PRET"),
			("unsure", 5, -800, "SUMUP"),
			("twin", 2, -250, "Bus"),
			("twin again", 2, -250, "Bus"),
		],
	);
	b.link(&bank, &account).await;
	let state = async || {
		let entries = BankEntry::query()
			.filter(|e| e.entity_id.eq(b.entity))
			.order_by(|e| e.external_id.asc())
			.all(&b.state.db)
			.await
			.unwrap();
		let entries: Vec<_> = entries
			.into_iter()
			.map(|e| (e.id, e.state, e.transaction_id, e.updated_at))
			.collect();
		let rows: Vec<_> = b
			.rows(&account)
			.await
			.into_iter()
			.map(|t| (t.id, t.amount_minor, t.kind, t.updated_at))
			.collect();
		(entries, rows, b.balance(&account).await)
	};
	let before = state().await;
	assert_eq!(before.1.len(), 7);
	assert_eq!(b.read(&bank).await.unwrap(), 0);
	assert_eq!(b.read(&bank).await.unwrap(), 0);
	assert_eq!(state().await, before);
}

/// Where history ends is the opening balance's day, wherever that moves.
pub(super) async fn moving_the_opening_balance_sorts_history_again(b: Book) {
	let account = b.account("Everyday", Some((20_000, 5))).await;
	b.typed(&account, 8, -50, "Typed before it").await;
	let bank = Bank::holding(
		0,
		&[("early", 9, -1_000, "Hotel"), ("late", 2, -500, "Cafe")],
	);
	b.link(&bank, &account).await;
	assert_eq!(b.balance(&account).await, 19_450);
	let opening = b
		.rows(&account)
		.await
		.into_iter()
		.find(|t| t.kind == "openingBalance")
		.unwrap();
	let move_to = async |ago: i64| {
		let input = json!({"accountId": account, "date": b.date(ago), "amountMinor": 20_000, "description": ""});
		b.ok(
			"transaction",
			"update",
			json!({"transactionId": opening.id, "input": input}),
		)
		.await;
	};
	move_to(12).await;
	assert_eq!(b.row("early").await.unwrap().kind, "standard");
	assert_eq!(b.balance(&account).await, 18_450);
	move_to(1).await;
	assert_eq!(b.row("early").await.unwrap().kind, "history");
	assert_eq!(b.row("late").await.unwrap().kind, "history");
	// What the person typed always counts.
	assert_eq!(b.balance(&account).await, 19_950);
	move_to(5).await;
	assert_eq!(b.balance(&account).await, 19_450);
	// The person can move one across the line by hand too.
	let late = b.row("late").await.unwrap();
	let input = json!({"accountId": account, "date": b.date(7), "amountMinor": -500, "description": "Cafe"});
	b.ok(
		"transaction",
		"update",
		json!({"transactionId": late.id, "input": input}),
	)
	.await;
	assert_eq!(b.balance(&account).await, 19_950);
	b.ok("transaction", "delete", json!({"transactionId": late.id}))
		.await;
	assert_eq!(b.balance(&account).await, 19_950);
}

pub(super) async fn a_deleted_row_is_not_brought_back_and_a_deleted_account_lets_go(b: Book) {
	let account = b.account("Everyday", Some((20_000, 9))).await;
	let mut bank = Bank::holding(
		0,
		&[("wanted", 3, -1_000, "Shop"), ("unwanted", 3, -70, "Fee")],
	);
	let feed = b.link(&bank, &account).await;
	let row = b.row("unwanted").await.unwrap();
	b.ok("transaction", "delete", json!({"transactionId": row.id}))
		.await;
	bank.said[1].2 = -90;
	b.read(&bank).await.unwrap();
	assert!(b.row("unwanted").await.is_none());
	assert_eq!(b.balance(&account).await, 19_000);
	// Not even by unlinking and linking again.
	b.ok("bankFeed", "unlink", json!({"feedId": feed["id"]}))
		.await;
	b.read(&bank).await.unwrap();
	b.ok(
		"bankFeed",
		"attach",
		json!({"feedId": feed["id"], "accountId": account}),
	)
	.await;
	assert!(b.row("unwanted").await.is_none());
	assert_eq!(b.balance(&account).await, 19_000);

	// Deleting the account is a different matter: the bank account is the
	// person's to place again, and everything it said goes with it.
	b.ok("account", "delete", json!({"accountId": account}))
		.await;
	let feed = b.feed().await;
	assert_eq!(
		(&feed["state"], &feed["accountId"]),
		(&json!("choose"), &Value::Null)
	);
	b.read(&bank).await.unwrap();
	let other = b.account("New", Some((5_000, 9))).await;
	b.ok(
		"bankFeed",
		"attach",
		json!({"feedId": feed["id"], "accountId": other}),
	)
	.await;
	assert_eq!(b.balance(&other).await, 4_000);
}

pub(super) async fn linking_again_picks_up_without_duplicates(b: Book) {
	let account = b.account("Everyday", Some((20_000, 9))).await;
	let mut bank = Bank::holding(
		0,
		&[
			("history", 30, -100, "Cafe"),
			("one", 3, -280, "Bus"),
			("two", 3, -280, "Bus"),
			("three", 2, -950, "Shop"),
		],
	);
	let feed = b.link(&bank, &account).await;
	let rows = async || {
		b.rows(&account)
			.await
			.into_iter()
			.map(|t| (t.id, t.amount_minor, t.kind))
			.collect::<Vec<_>>()
	};
	let before = rows().await;
	assert_eq!(b.balance(&account).await, 18_490);
	b.ok("bankFeed", "unlink", json!({"feedId": feed["id"]}))
		.await;
	assert_eq!(b.feed().await["state"], "ignored");
	// What happens meanwhile is kept, and added when it is linked again.
	bank.said.push(("meanwhile", 1, -40, "Kiosk"));
	b.read(&bank).await.unwrap();
	assert_eq!(rows().await, before);
	b.ok(
		"bankFeed",
		"attach",
		json!({"feedId": feed["id"], "accountId": account}),
	)
	.await;
	assert_eq!(b.balance(&account).await, 18_450);
	assert_eq!(rows().await.len(), before.len() + 1);

	// A new connection to the same bank can name everything afresh.
	let mut intake = Intake::begin(&b.state, b.user, b.entity).await.unwrap();
	intake.disconnect(bank.connection).await.unwrap();
	intake.finish(&b.state).await.unwrap();
	let before = rows().await;
	let fresh = Bank::holding(
		0,
		&[
			("a", 30, -100, "Cafe"),
			("b", 3, -280, "Bus"),
			("c", 3, -280, "Bus"),
			("d", 2, -950, "Shop"),
			("e", 1, -40, "Kiosk"),
			("f", 0, -10, "Kiosk"),
		],
	);
	let feed = b.link(&fresh, &account).await;
	assert_eq!(feed["toReview"], 0);
	assert_eq!(b.balance(&account).await, 18_440);
	assert_eq!(rows().await.len(), before.len() + 1);
	assert_eq!(b.row("a").await.unwrap().kind, "history");
}

pub(super) async fn a_reconciled_or_closed_period_holds_new_transactions_back(b: Book) {
	let account = b.account("Everyday", Some((20_000, 30))).await;
	let typed = b.typed(&account, 12, -400, "Lunch").await;
	let id: Id<Account> = parse_id(&account, "accountId").unwrap();
	Account::update()
		.filter(|a| a.id.eq(id))
		.set(|a| a.reconciled_through_date, Some(b.day(10)))
		.run(&b.state.db)
		.await
		.unwrap();
	openbudget_db::NewLedgerPeriodLock {
		entity_id: b.entity,
		lock_date: b.day(40),
		set_by: b.user,
	}
	.insert(&b.state.db)
	.await
	.unwrap();
	let mut bank = Bank::holding(
		0,
		&[
			("closed", 45, -1, "Cafe"),
			("history", 35, -2, "Cafe"),
			("settled", 15, -3, "Cafe"),
			("typed", 12, -400, "PRET"),
			("open", 5, -5, "Cafe"),
		],
	);
	let feed = b.link(&bank, &account).await;
	assert_eq!((&feed["toReview"], &feed["held"]), (&json!(0), &json!(2)));
	assert_eq!(b.balance(&account).await, 20_000 - 400 - 5);
	assert_eq!(
		b.row("typed").await.unwrap().id.to_string(),
		typed,
		"a match changes nothing, so it is made"
	);
	assert_eq!(b.row("history").await.unwrap().kind, "history");
	assert_eq!(b.entry("closed").await.reason.as_deref(), Some("locked"));
	assert_eq!(
		b.entry("settled").await.reason.as_deref(),
		Some("reconciled")
	);
	let waiting = b.waiting().await;
	let find = |name: &str| waiting.iter().find(|w| w["reason"] == name).unwrap()["id"].clone();
	// The person can add to a reconciled stretch, as by typing it in, and
	// to a closed period they cannot.
	b.ok(
		"bankFeed",
		"resolve",
		json!({"entryId": find("reconciled"), "action": "add"}),
	)
	.await;
	assert_eq!(b.balance(&account).await, 20_000 - 400 - 5 - 3);
	// What the bank first lists after that has happened since, so it is
	// added though its day was reconciled in the meantime.
	bank.said.push(("later", 11, -7, "Cafe"));
	b.read(&bank).await.unwrap();
	assert_eq!(b.row("later").await.unwrap().kind, "standard");
	assert_eq!(b.balance(&account).await, 20_000 - 400 - 5 - 3 - 7);
	let refused = b
		.ask(
			"bankFeed",
			"resolve",
			json!({"entryId": find("locked"), "action": "add"}),
		)
		.await;
	assert_eq!(refused.unwrap_err().code, "ValidationException");
	// Opening the period lets it in by itself.
	openbudget_db::LedgerPeriodLock::query()
		.filter(|l| l.entity_id.eq(b.entity))
		.delete(&b.state.db)
		.await
		.unwrap();
	b.read(&bank).await.unwrap();
	assert_eq!(b.row("closed").await.unwrap().kind, "history");
	assert_eq!(b.feed().await["held"], 0);

	// A closed account refuses, and then nothing of that reading is kept.
	Account::update()
		.filter(|a| a.id.eq(id))
		.set(|a| a.closed_at, Some(leptoskit_db::now()))
		.run(&b.state.db)
		.await
		.unwrap();
	let mut more = Bank::holding(0, &[("more", 0, -9, "Cafe")]);
	more.connection = bank.connection;
	assert_eq!(
		b.read(&more).await.unwrap_err().message,
		"A closed account rejects imported transactions"
	);
	let kept = BankEntry::query()
		.filter(|e| e.external_id.eq("more".to_owned()))
		.exists(&b.state.db)
		.await
		.unwrap();
	assert!(!kept);
	assert_eq!(b.read(&bank).await.unwrap(), 0, "nothing new is no trouble");
}

pub(super) async fn a_missing_exchange_rate_holds_a_transaction_until_it_is_known(b: Book) {
	let mut bank = Bank::holding(
		10_000,
		&[("today", 0, -1_000, "Diner"), ("old", 40, -200, "Diner")],
	);
	(bank.currency, bank.open) = ("USD", true);
	assert_eq!(
		b.read(&bank).await.unwrap(),
		2,
		"the opening balance and the history"
	);
	let feed = b.feed().await;
	assert_eq!(feed["state"], "opening");
	let account = feed["accountId"].as_str().unwrap().to_owned();
	assert!(b.rows(&account).await.is_empty());
	for (code, rate, ago) in [
		("USD", "1", 0),
		("GBP", "0.8", 0),
		("USD", "1", 40),
		("GBP", "0.5", 40),
	] {
		openbudget_db::NewFxRate {
			currency_code: code.into(),
			rate: rate.into(),
			rate_date: b.day(ago),
			provider: "test".into(),
			fetched_at: leptoskit_db::now(),
		}
		.insert(&b.state.db)
		.await
		.unwrap();
	}
	assert_eq!(b.read(&bank).await.unwrap(), 0);
	assert_eq!(b.feed().await["state"], "linked");
	assert_eq!(b.balance(&account).await, 10_000);
	let row = b.row("today").await.unwrap();
	assert_eq!((row.base_amount_minor, row.fx_rate.as_str()), (-800, "0.8"));
	let row = b.row("old").await.unwrap();
	assert_eq!(
		(row.base_amount_minor, row.kind.as_str()),
		(-100, "history")
	);
	// Settled later for more, it keeps its day's rate.
	bank.said = vec![("today", 0, -1_500, "Diner")];
	b.read(&bank).await.unwrap();
	let row = b.row("today").await.unwrap();
	assert_eq!(
		(row.base_amount_minor, row.fx_rate.as_str()),
		(-1_200, "0.8")
	);
}

/// A first list can come in parts. Until it is whole, only what is certain
/// is added.
/// The account opens on the day of the oldest payment that could still
/// change, so the balance follows the bank's whatever becomes of it.
pub(super) async fn a_payment_pending_when_linked_still_moves_the_balance(b: Book) {
	let account = b.account("Everyday", None).await;
	let mut bank = Bank::holding(
		50_000,
		&[
			("stuck", 60, -900, "Never settled"),
			("pay", 12, 80_000, "Employer"),
			("hotel", 6, -20_000, "Hotel"),
			("cafe", 4, -400, "Cafe"),
			("petrol", 1, -100, "Petrol"),
		],
	);
	bank.pending = vec!["stuck", "hotel", "petrol"];
	b.link(&bank, &account).await;
	assert_eq!(b.balance(&account).await, 50_000);
	let kinds: Vec<_> = b
		.rows(&account)
		.await
		.iter()
		.map(|t| (t.kind.clone(), t.amount_minor, t.date))
		.collect();
	for (kind, minor, ago) in [
		("history", -900, 60),
		("history", 80_000, 12),
		("openingBalance", 70_500, 6),
		("standard", -20_000, 6),
		("standard", -400, 4),
		("standard", -100, 1),
	] {
		assert!(
			kinds.contains(&(kind.to_owned(), minor, b.day(ago))),
			"{kind} {minor}: {kinds:?}"
		);
	}

	// The petrol settles for what was pumped and the hotel lets its hold go.
	bank.said = vec![("petrol", 1, -6_240, "Petrol")];
	(bank.pending, bank.gone) = (Vec::new(), vec!["hotel"]);
	bank.balance = Some(50_000 + 20_000 - 6_140);
	b.read(&bank).await.unwrap();
	assert_eq!(b.balance(&account).await, bank.balance.unwrap());
}

pub(super) async fn an_opening_balance_waits_for_the_banks_whole_list(b: Book) {
	let mut bank = Bank::holding(
		9_000,
		&[("old", 40, -100, "Cafe"), ("new", 0, -300, "Cafe")],
	);
	(bank.listed, bank.open) = (false, true);
	assert_eq!(b.read(&bank).await.unwrap(), 0);
	let feed = b.feed().await;
	assert_eq!(feed["state"], "opening");
	let account = feed["accountId"].as_str().unwrap().to_owned();
	assert_eq!(b.balance(&account).await, 0);
	assert_eq!(b.row("old").await.unwrap().kind, "history");
	assert!(b.row("new").await.is_none());
	bank.said = vec![("newer", 0, -700, "Shop")];
	(bank.listed, bank.balance) = (true, Some(8_300));
	b.read(&bank).await.unwrap();
	assert_eq!(b.feed().await["state"], "linked");
	assert_eq!(b.balance(&account).await, 8_300);
	assert_eq!(
		b.rows(&account)
			.await
			.iter()
			.find(|t| t.kind == "openingBalance")
			.unwrap()
			.amount_minor,
		9_300
	);
}

/// A connection can hold several banks. Their transaction ids are their
/// own, and a balance is true at the time it comes with.
pub(super) async fn one_connection_can_hold_banks_that_share_transaction_ids(b: Book) {
	let mut first = Bank::holding(1_000, &[("1", 5, -10, "Cafe"), ("2", 2, -20, "Cafe")]);
	(first.open, first.balance_age) = (true, 3);
	let mut second = Bank::holding(-4_000, &[("1", 0, -30, "Shop")]);
	(
		second.connection,
		second.external_id,
		second.kind,
		second.open,
	) = (first.connection, "card", "creditCard", true);
	b.read(&first).await.unwrap();
	b.read(&second).await.unwrap();
	let feeds = b.feeds().await;
	assert_eq!(feeds.len(), 2);
	let [first, second] = [0, 1].map(|n| feeds[n]["accountId"].as_str().unwrap().to_owned());
	assert_eq!(
		b.balance(&first).await,
		980,
		"what was paid since the bank's figure was true comes off it"
	);
	assert_eq!(b.balance(&second).await, -4_000);
	let rows = b.rows(&first).await;
	let opening = rows.iter().find(|t| t.kind == "openingBalance").unwrap();
	assert_eq!(opening.date, b.day(3), "the day the bank's figure was true");
	assert_eq!(rows.iter().filter(|t| t.kind == "history").count(), 1);
}

pub(super) async fn an_opening_balance_leaves_out_only_what_was_paid_since(b: Book) {
	// The bank's own day can be one ahead of the budget's. A payment that
	// came with the balance is in it all the same.
	let mut ahead = Bank::holding(1_000, &[("ahead", -1, -30, "Cafe"), ("now", 0, -5, "Bus")]);
	ahead.open = true;
	b.read(&ahead).await.unwrap();
	// A figure from days ago has what was paid on its own day, and not what
	// was paid after it, whenever that is read.
	let mut behind = Bank::holding(1_000, &[("same", 3, -7, "Bus"), ("since", 1, -20, "Shop")]);
	(behind.open, behind.balance_age, behind.listed) = (true, 3, false);
	b.read(&behind).await.unwrap();
	let feeds = b.feeds().await;
	let [ahead, account] = [0, 1].map(|n| feeds[n]["accountId"].as_str().unwrap().to_owned());
	assert_eq!(b.balance(&ahead).await, 1_000);
	assert_eq!(b.balance(&account).await, 0, "it waits for the whole list");
	behind.listed = true;
	behind.said.push(("today", 0, -100, "Shop"));
	b.read(&behind).await.unwrap();
	assert_eq!(b.balance(&account).await, 1_000 - 20 - 100);
	// Nor does one press take what was paid since for a difference.
	let feed = b.feeds().await[1]["id"].clone();
	let check = b.ok("bankFeed", "reconcile", json!({"feedId": feed})).await;
	assert_eq!(
		(&check["agrees"], &check["accountMinor"]),
		(&json!(true), &json!(1_000))
	);
	assert_eq!(b.row("same").await.unwrap().status, "reconciled");
	assert_ne!(b.row("since").await.unwrap().status, "reconciled");
	// The bank catches up, and says the same.
	(behind.balance, behind.balance_age) = (Some(880), 0);
	b.read(&behind).await.unwrap();
	assert_eq!(b.balance(&account).await, 880);
	assert_eq!(b.feeds().await[1]["balanceMinor"], 880);
}

pub(super) async fn only_the_right_account_and_person_can_link(b: Book) {
	let account = b.account("Everyday", Some((20_000, 9))).await;
	let bank = Bank::holding(0, &[("one", 3, -280, "Bus")]);
	b.read(&bank).await.unwrap();
	let feed = b.feed().await;
	let attach = |to: &str| json!({"feedId": feed["id"], "accountId": to});
	let refused = async |to: &str| b.ask("bankFeed", "attach", attach(to)).await.unwrap_err();

	let dollars = b
		.ok(
			"account",
			"create",
			json!({"entityId": b.entity, "name": "Dollars", "kind": "checking", "currencyCode": "USD"}),
		)
		.await;
	assert_eq!(
		refused(dollars["id"].as_str().unwrap()).await.message,
		"Dollars is in USD and this bank account is in GBP."
	);
	let house = b
		.ok(
			"account",
			"create",
			json!({"entityId": b.entity, "name": "House", "kind": "property", "currencyCode": "GBP"}),
		)
		.await;
	assert_eq!(
		refused(house["id"].as_str().unwrap()).await.code,
		"ValidationException"
	);
	let elsewhere = budget(&b.state, b.user).await;
	let other = b
		.ok(
			"account",
			"create",
			json!({"entityId": elsewhere, "name": "Other", "kind": "checking", "currencyCode": "GBP"}),
		)
		.await;
	assert_eq!(
		refused(other["id"].as_str().unwrap()).await.code,
		"NotFoundException"
	);

	// Someone else sees nothing, and a viewer changes nothing.
	let (viewer, headers) = person(&b.state).await;
	for (method, args) in [
		("list", json!({"entityId": b.entity})),
		("attach", attach(&account)),
		("open", json!({"feedId": feed["id"]})),
		("unlink", json!({"feedId": feed["id"]})),
		("waiting", json!({"feedId": feed["id"]})),
		(
			"resolve",
			json!({"entryId": b.entry("one").await.id, "action": "add"}),
		),
	] {
		let error = b
			.ask_as(&headers, "bankFeed", method, args)
			.await
			.unwrap_err();
		assert_eq!(error.code, "ForbiddenException", "{method}");
	}
	openbudget_db::NewEntityMember {
		entity_id: b.entity,
		user_id: viewer,
		role: "viewer".into(),
		invited_by_id: Some(b.user),
	}
	.insert(&b.state.db)
	.await
	.unwrap();
	b.state.invalidate_entity(b.entity);
	let seen = b
		.ask_as(&headers, "bankFeed", "list", json!({"entityId": b.entity}))
		.await
		.unwrap();
	assert_eq!(seen.as_array().unwrap().len(), 1);
	for (method, args) in [
		("attach", attach(&account)),
		("open", json!({"feedId": feed["id"]})),
		("unlink", json!({"feedId": feed["id"]})),
		(
			"resolve",
			json!({"entryId": b.entry("one").await.id, "action": "add"}),
		),
	] {
		let error = b
			.ask_as(&headers, "bankFeed", method, args)
			.await
			.unwrap_err();
		assert_eq!(error.code, "ForbiddenException", "a viewer cannot {method}");
	}
	assert_eq!(b.feed().await, feed, "nothing was linked");
	let error = b
		.ask_as(
			&HeaderMap::new(),
			"bankFeed",
			"list",
			json!({"entityId": b.entity}),
		)
		.await
		.unwrap_err();
	assert_eq!(error.code, "AuthenticationRequiredException");

	b.ok("bankFeed", "attach", attach(&account)).await;
	// Each bank account updates one account, and each account is updated by
	// one bank account.
	let spare = b.account("Spare", None).await;
	assert_eq!(
		refused(&spare).await.message,
		"This bank account already updates Everyday. Unlink it there first."
	);
	let second = Bank::holding(0, &[]);
	b.read(&second).await.unwrap();
	let second = b
		.feeds()
		.await
		.into_iter()
		.find(|f| f["id"] != feed["id"])
		.unwrap();
	let error = b
		.ask(
			"bankFeed",
			"attach",
			json!({"feedId": second["id"], "accountId": account}),
		)
		.await
		.unwrap_err();
	assert_eq!(
		error.message,
		"Everyday is already linked to a bank account. Unlink it first."
	);
	assert!(b.ask("bankFeed", "nonsense", json!({})).await.is_err());
}

/// It was real income and spending, so a tax year that reaches back past
/// the opening balance counts it once the person says what it was.
pub(super) async fn coded_history_counts_for_tax(b: Book) {
	use chrono::Datelike;
	let account = b.account("Everyday", Some((20_000, 9))).await;
	b.link(
		&Bank::holding(20_000, &[("pay", 40, 250_000, "Employer")]),
		&account,
	)
	.await;
	let row = b.row("pay").await.unwrap();
	assert_eq!(row.kind, "history");
	let day = row.date.date_naive();
	let started = (day.month(), day.day()) >= (4, 6);
	let year = if started { day.year() } else { day.year() - 1 };
	let profile = openbudget_core::tax::profile::TaxProfile::default_for(
		openbudget_core::tax::model::TaxJurisdiction::from_country_code("GB").unwrap(),
		openbudget_core::tax::model::EntityKind::parse("individual").unwrap(),
	);
	b.ok(
		"tax",
		"saveProfile",
		json!({
			"entityId": b.entity, "jurisdiction": "GB", "entityKind": "individual",
			"profileJson": profile.to_json_string(),
		}),
	)
	.await;
	let line = b
		.ok("transaction", "get", json!({"transactionId": row.id}))
		.await["lines"][0]["id"]
		.clone();
	b.ok(
		"tax",
		"setLineTax",
		json!({"transactionLineId": line, "taxCategoryCode": "gb.ind.employment"}),
	)
	.await;
	let report = b
		.ok(
			"tax",
			"getReport",
			json!({"entityId": b.entity, "startYear": year}),
		)
		.await;
	let counted = report["lines"]
		.as_array()
		.unwrap()
		.iter()
		.find(|l| l["code"] == "gb.ind.employment");
	assert_eq!(
		counted.expect("the income is in the year")["amountMinor"],
		250_000,
		"{report}"
	);
	assert_eq!(b.balance(&account).await, 20_000);
}

pub(super) async fn one_press_reconciles_an_account_its_bank_agrees_with(b: Book) {
	let account = b.account("Everyday", Some((20_000, 30))).await;
	let typed = b.typed(&account, 4, -400, "Pret").await;
	let mut bank = Bank::holding(
		20_000 - 400 - 1_250 - 700,
		&[
			("old", 60, -99, "Before"),
			("lunch", 4, -400, "PRET A MANGER"),
			("shop", 2, -1_250, "Tesco"),
			("fuel", 0, -700, "Shell"),
		],
	);
	bank.pending = vec!["fuel"];
	let feed = b.link(&bank, &account).await["id"].clone();
	let check = b.ok("bankFeed", "reconcile", json!({"feedId": feed})).await;
	assert_eq!(
		(
			&check["agrees"],
			&check["differenceMinor"],
			&check["pendingMinor"],
			&check["adjustmentMinor"]
		),
		(&json!(true), &json!(0), &json!(-700), &json!(0))
	);
	assert_eq!(
		check["reconciledCount"], 3,
		"the opening balance, the lunch they typed, and the shop"
	);
	assert_eq!(b.row("lunch").await.unwrap().id.to_string(), typed);
	for name in ["lunch", "shop"] {
		assert_eq!(b.row(name).await.unwrap().status, "reconciled", "{name}");
	}
	assert_eq!(
		b.row("fuel").await.unwrap().status,
		"uncleared",
		"its amount can still change"
	);
	// It settles higher, and another payment is made the same day.
	(bank.pending, bank.balance) = (vec![], Some(20_000 - 400 - 1_250 - 730 - 250));
	bank.said.retain(|said| said.0 != "fuel");
	bank.said
		.extend([("fuel", 0, -730, "Shell"), ("coffee", 0, -250, "Cafe")]);
	assert_eq!(
		b.read(&bank).await.unwrap(),
		0,
		"nothing is held back by the reconciled day"
	);
	assert_eq!(b.balance(&account).await, bank.balance.unwrap());
	let again = b.ok("bankFeed", "reconcile", json!({"feedId": feed})).await;
	assert_eq!(
		(&again["agrees"], &again["reconciledCount"]),
		(&json!(true), &json!(2))
	);
	let nothing = b.ok("bankFeed", "reconcile", json!({"feedId": feed})).await;
	assert_eq!(
		(&nothing["agrees"], &nothing["reconciledCount"]),
		(&json!(true), &json!(0))
	);
}

/// The lunch they typed and the bank's payment are too far apart to be
/// called one, so the person is asked. Each is on one side only and they
/// come to the same, so the balances agree whatever the answer will be.
pub(super) async fn an_entry_a_waiting_payment_might_be_is_not_locked_by_chance(b: Book) {
	for answer in ["join", "add", "ignore"] {
		let account = b.account(answer, Some((20_000, 30))).await;
		let lunch = b.typed(&account, 6, -400, "Lunch").await;
		let bank = Bank::holding(
			20_000 - 400 - 1_250,
			&[
				("maybe", 1, -400, "PRET A MANGER"),
				("shop", 2, -1_250, "Tesco"),
			],
		);
		let feed = b.link(&bank, &account).await["id"].clone();
		// Marking it cleared does not answer the question either.
		let status = if answer == "add" {
			b.ok(
				"transaction",
				"setStatus",
				json!({"transactionIds": [lunch], "status": "cleared"}),
			)
			.await;
			"cleared"
		} else {
			"uncleared"
		};
		let status_of = async |id: &str| {
			let rows = b.rows(&account).await;
			let row = rows.into_iter().find(|t| t.id.to_string() == id);
			row.unwrap().status
		};
		let press = || b.ok("bankFeed", "reconcile", json!({"feedId": feed}));

		let check = press().await;
		assert_eq!(
			(
				&check["agrees"],
				&check["reconciledCount"],
				&check["leftOpenCount"]
			),
			(&json!(true), &json!(2), &json!(1)),
			"{answer}: the opening balance and the shop are locked"
		);
		assert_eq!(status_of(&lunch).await, status, "{answer}");
		// Asking again changes nothing while the payment waits.
		let again = press().await;
		assert_eq!(
			(
				&again["agrees"],
				&again["reconciledCount"],
				&again["leftOpenCount"]
			),
			(&json!(true), &json!(0), &json!(1)),
			"{answer}"
		);

		let waiting = b
			.ok("bankFeed", "waiting", json!({"feedId": feed}))
			.await;
		assert_eq!(
			waiting[0]["candidates"][0]["transaction"]["id"],
			json!(lunch)
		);
		b.ok(
			"bankFeed",
			"resolve",
			json!({"entryId": waiting[0]["id"], "action": answer, "transactionId": lunch}),
		)
		.await;
		let check = press().await;
		assert_eq!(check["leftOpenCount"], 0, "{answer}");
		if answer == "add" {
			// Both were real, so the bank is short of the lunch, and it is
			// the lunch that is named.
			assert_eq!(
				(&check["agrees"], &check["differenceMinor"]),
				(&json!(false), &json!(400))
			);
			assert_eq!(
				(
					&check["gaps"][0]["kind"],
					&check["gaps"][0]["id"],
					&check["gaps"][1]
				),
				(&json!("onlyHere"), &json!(lunch), &Value::Null)
			);
			assert_eq!(status_of(&lunch).await, "cleared");
		} else {
			// It was the lunch, or the person wants no other entry for it.
			assert_eq!(
				(&check["agrees"], &check["reconciledCount"]),
				(&json!(true), &json!(1)),
				"{answer}"
			);
			assert_eq!(status_of(&lunch).await, "reconciled", "{answer}");
		}
	}
}

pub(super) async fn a_difference_is_explained_and_never_made_up_without_asking(b: Book) {
	let account = b.account("Everyday", Some((20_000, 30))).await;
	b.typed(&account, 3, -999, "Market stall").await;
	let mut bank = Bank::holding(
		20_000 - 1_250 - 500,
		&[("shop", 2, -1_250, "Tesco"), ("gone", 1, -500, "Cafe")],
	);
	let feed = b.link(&bank, &account).await["id"].clone();
	let gone = b.row("gone").await.unwrap().id;
	b.ok("transaction", "delete", json!({"transactionId": gone}))
		.await;
	let before = b.rows(&account).await.len();
	let check = b.ok("bankFeed", "reconcile", json!({"feedId": feed})).await;
	assert_eq!(
		(&check["agrees"], &check["differenceMinor"]),
		(&json!(false), &json!(499))
	);
	let gaps = check["gaps"]
		.as_array()
		.unwrap()
		.iter()
		.map(|g| {
			(
				g["kind"].as_str().unwrap(),
				g["effectMinor"].as_i64().unwrap(),
			)
		})
		.collect::<Vec<_>>();
	assert_eq!(gaps, [("onlyHere", 999), ("leftOut", -500)]);
	assert_eq!(
		(&check["unexplainedMinor"], &check["more"]),
		(&json!(0), &json!(0))
	);
	assert_eq!(
		b.row("shop").await.unwrap().status,
		"uncleared",
		"nothing changes while they differ"
	);
	assert_eq!(b.rows(&account).await.len(), before);

	// The person agreed to a figure that is no longer the difference.
	let stale = b
		.ok(
			"bankFeed",
			"reconcile",
			json!({"feedId": feed, "adjustMinor": 500}),
		)
		.await;
	assert_eq!(
		(&stale["agrees"], b.rows(&account).await.len()),
		(&json!(false), before)
	);

	// A difference nothing here accounts for is said to be that, and one
	// thing that is all of it comes first.
	bank.balance = Some(20_000 - 1_250 - 500 + 7);
	b.read(&bank).await.unwrap();
	let check = b.ok("bankFeed", "reconcile", json!({"feedId": feed})).await;
	assert_eq!(
		(&check["differenceMinor"], &check["unexplainedMinor"]),
		(&json!(506), &json!(7))
	);

	let done = b
		.ok(
			"bankFeed",
			"reconcile",
			json!({"feedId": feed, "adjustMinor": 506}),
		)
		.await;
	assert_eq!(
		(&done["agrees"], &done["adjustmentMinor"]),
		(&json!(true), &json!(506))
	);
	assert_eq!(b.balance(&account).await, bank.balance.unwrap());
	assert_eq!(b.rows(&account).await.len(), before + 1);
	assert_eq!(b.row("shop").await.unwrap().status, "reconciled");
}

/// The catalogue is filled in by whoever asks first. Someone who types before
/// the list has come asks twice, and both are answered.
pub(super) async fn a_new_servers_first_lists_can_all_be_asked_for_at_once(b: Book) {
	openbudget_db::InstitutionLocation::query()
		.delete(&b.state.db)
		.await
		.unwrap();
	let ask = || b.ok("bankFeed", "banks", json!({"entityId": b.entity}));
	let (first, second, third) = tokio::join!(ask(), ask(), ask());
	assert_eq!(first["banks"][0]["name"], "Monzo");
	assert_eq!(first, second);
	assert_eq!(first, third);
}

pub(super) async fn a_bank_only_connects_by_itself_where_it_works_for_this_person(b: Book) {
	let ways = |answer: &Value, name: &str| {
		let banks = answer["banks"].as_array().unwrap();
		banks
			.iter()
			.find(|bank| bank["name"] == name)
			.map(|bank| bank["ways"].clone())
	};
	// This server has no bank set up, so every bank is a file.
	let all = b
		.ok("bankFeed", "banks", json!({"entityId": b.entity}))
		.await;
	let names = all["banks"]
		.as_array()
		.unwrap()
		.iter()
		.map(|bank| bank["name"].as_str().unwrap())
		.collect::<Vec<_>>();
	assert_eq!(
		names[..3],
		["Monzo", "Revolut", "Wise"],
		"the most popular in the budget's country come first"
	);
	// N26 is more popular across Europe than Barclays is in the UK.
	let place = |name: &str| names.iter().position(|n| *n == name).unwrap();
	for own in ["Lloyds Bank", "Barclays", "HSBC", "Santander UK"] {
		assert!(place(own) < place("N26"), "{own}: {names:?}");
	}
	assert!(!names.contains(&"JPMorgan Chase"), "{names:?}");
	assert_eq!(ways(&all, "Monzo"), Some(json!(["file"])));
	assert_eq!(all["plaid"], false);
	// A search reaches banks elsewhere, by name or address.
	for query in ["chase", " CHASE.com "] {
		let found = b
			.ok(
				"bankFeed",
				"banks",
				json!({"entityId": b.entity, "query": query}),
			)
			.await;
		assert_eq!(
			ways(&found, "JPMorgan Chase"),
			Some(json!(["file"])),
			"{query}"
		);
	}
	let none = b
		.ok(
			"bankFeed",
			"banks",
			json!({"entityId": b.entity, "query": "no such bank"}),
		)
		.await;
	assert_eq!(none["banks"], json!([]));

	// Plaid is offered in the countries it is set up for, for the banks it
	// is known to have.
	let set_up = |countries: &'static str| {
		BackendState::new_with_providers(
			b.state.db.clone(),
			"https://app.openbudget.test",
			b"synthetic",
			None,
			move |name| match name {
				"PLAID_CLIENT_ID" | "PLAID_SECRET" => Some("synthetic".into()),
				"PLAID_TOKEN_ENCRYPTION_KEY" => {
					Some("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=".into())
				}
				"PLAID_COUNTRY_CODES" => Some(countries.into()),
				_ => None,
			},
		)
		.unwrap()
	};
	let mut entity = Entity::query()
		.filter(|e| e.id.eq(b.entity))
		.one(&b.state.db)
		.await
		.unwrap();
	let list = async |state: &BackendState, entity: &Entity, query: &str| {
		super::super::banks::banks(state, b.user, entity, query)
			.await
			.unwrap()
	};
	assert_eq!(list(&set_up("US"), &entity, "").await["plaid"], false);
	let elsewhere = list(&set_up("GB,US"), &entity, "chase").await;
	assert_eq!(
		(&elsewhere["plaid"], ways(&elsewhere, "JPMorgan Chase")),
		(&json!(true), Some(json!(["file"]))),
		"it is not a bank in the budget's country"
	);
	entity.country_code = "US".into();
	let here = list(&set_up("us,CA"), &entity, "").await;
	assert_eq!(
		(&here["plaid"], ways(&here, "JPMorgan Chase")),
		(&json!(true), Some(json!(["plaid", "file"])))
	);
	assert_eq!(
		ways(&here, "U.S. Bank"),
		Some(json!(["file"])),
		"Plaid's name for it is not known"
	);
	let away = list(&set_up("US"), &entity, "monzo").await;
	assert_eq!(ways(&away, "Monzo"), Some(json!(["file"])));
}
