//! What is filed by itself, what waits for the person, and what neither ever
//! touches.

use openbudget_db::Connection as _;
use openbudget_db::Envelope;
use openbudget_db::NewCategory;
use openbudget_db::NewEnvelope;
use openbudget_db::TransactionLine;

use super::*;

/// Where one payment is, and the mark on it.
type Filed = (Option<String>, Option<String>);

fn by(envelope: &str, filing: &str) -> Filed {
	(Some(envelope.to_owned()), Some(filing.to_owned()))
}

fn theirs(envelope: &str) -> Filed {
	(Some(envelope.to_owned()), None)
}

/// An answer apart from its way back, which has its own scenarios.
fn counts(mut answer: Value) -> Value {
	assert!(answer.as_object_mut().unwrap().remove("undo").is_some());
	answer
}

const NOWHERE: Filed = (None, None);

fn taken_back() -> Filed {
	(None, Some("undone".into()))
}

/// The month's activity of `envelope`, wherever in the plan it is listed.
fn activity(plan: &Value, envelope: &str) -> Option<i64> {
	match plan {
		Value::Object(map) if plan["envelope"]["id"] == envelope => map["activityMinor"].as_i64(),
		Value::Object(map) => map.values().find_map(|v| activity(v, envelope)),
		Value::Array(items) => items.iter().find_map(|v| activity(v, envelope)),
		_ => None,
	}
}

impl Book {
	async fn envelope(&self, name: &str) -> String {
		self.envelope_in(self.entity, name).await
	}

	async fn envelope_in(&self, entity: Id<Entity>, name: &str) -> String {
		let category = NewCategory {
			entity_id: entity,
			name: format!("{name} group"),
			sort_order: 0,
			is_hidden: false,
		}
		.insert(&self.state.db)
		.await
		.unwrap();
		NewEnvelope {
			entity_id: entity,
			category_id: category.id,
			name: name.into(),
			sort_order: 0,
			note: None,
			tax_category_code: None,
			default_ledger_account_id: None,
			is_hidden: false,
		}
		.insert(&self.state.db)
		.await
		.unwrap()
		.id
		.to_string()
	}

	/// A payment the person enters, in an envelope or none.
	async fn paid(
		&self,
		account: &str,
		ago: i64,
		minor: i64,
		payee: &str,
		envelope: Option<&str>,
	) -> String {
		let made = self
			.ok(
				"transaction",
				"create",
				json!({"input": {
					"accountId": account, "date": self.date(ago), "amountMinor": minor,
					"payeeName": payee, "description": payee,
					"lines": [{"amountMinor": minor, "envelopeId": envelope}],
				}}),
			)
			.await;
		made["transaction"]["id"].as_str().unwrap().to_owned()
	}

	/// Three payments of £20 on three days, which is enough to be sure.
	async fn usual(&self, account: &str, payee: &str, envelope: &str) {
		for ago in [150, 140, 130] {
			self.paid(account, ago, -2_000, payee, Some(envelope)).await;
		}
	}

	async fn sorting(&self, method: &str, extra: Value) -> Value {
		let mut args = json!({"entityId": self.entity});
		args.as_object_mut()
			.unwrap()
			.extend(extra.as_object().unwrap().clone());
		self.ok("sorting", method, args).await
	}

	async fn unsorted(&self) -> Value {
		self.sorting("list", json!({})).await
	}

	/// The group called `name` in the list, or null.
	async fn group(&self, name: &str) -> Value {
		self.unsorted().await["items"]
			.as_array()
			.unwrap()
			.iter()
			.find(|item| item["name"] == name)
			.cloned()
			.unwrap_or_default()
	}

	async fn place(&self, id: &str) -> Filed {
		let lines = TransactionLine::query()
			.filter(|l| {
				l.transaction_id
					.eq(parse_id::<Transaction>(id, "transactionId").unwrap())
			})
			.all(&self.state.db)
			.await
			.unwrap();
		assert_eq!(lines.len(), 1, "not a plain payment");
		(
			lines[0].envelope_id.map(|e| e.to_string()),
			lines[0].filing.clone(),
		)
	}

	async fn bank_place(&self, id: &str) -> Filed {
		let row = self.row(id).await.unwrap();
		self.place(&row.id.to_string()).await
	}

	async fn payee_id(&self, name: &str) -> String {
		let payees = self
			.ok("payee", "list", json!({"entityId": self.entity}))
			.await;
		payees
			.as_array()
			.unwrap()
			.iter()
			.find(|p| p["name"] == name)
			.unwrap()["id"]
			.as_str()
			.unwrap()
			.to_owned()
	}

	async fn rule(&self, payee: &str, envelope: &str, enabled: bool) {
		self.ok(
			"transactionRule",
			"upsert",
			json!({"entityId": self.entity, "payeeId": self.payee_id(payee).await,
				"envelopeId": envelope}),
		)
		.await;
		if !enabled {
			let rules = self
				.ok("transactionRule", "list", json!({"entityId": self.entity}))
				.await;
			let rule = rules
				.as_array()
				.unwrap()
				.iter()
				.find(|r| r["envelopeId"] == envelope)
				.unwrap()["id"]
				.clone();
			self.ok(
				"transactionRule",
				"update",
				json!({"ruleId": rule, "enabled": false}),
			)
			.await;
		}
	}

	/// What the plan says of `envelope` in this month, and of what no
	/// envelope has.
	async fn spent(&self, envelope: &str) -> (i64, i64) {
		let plan = self.plan(self.month(0)).await;
		(
			activity(&plan, envelope).expect("the envelope is in the plan"),
			plan["summary"]["uncategorizedMinor"].as_i64().unwrap(),
		)
	}

	/// The person's own edit of a payment's amount and envelope.
	async fn edit(&self, account: &str, id: &str, ago: i64, minor: i64, envelope: Option<&str>) {
		let before = self
			.ok("transaction", "get", json!({"transactionId": id}))
			.await;
		self.ok(
			"transaction",
			"update",
			json!({"transactionId": id, "input": {
				"accountId": account, "date": self.date(ago), "amountMinor": minor,
				"payeeId": before["transaction"]["payeeId"],
				"lines": [{"amountMinor": minor, "envelopeId": envelope}],
			}}),
		)
		.await;
	}
}

/// A payee the person always put in one envelope is filed as the bank brings
/// it, up to twice the largest they filed. Nothing else is.
pub(super) async fn a_payee_always_in_one_envelope_is_filed_as_it_arrives(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let food = b.envelope("Groceries").await;
	b.usual(&account, "TESCO", &food).await;
	b.paid(&account, 120, -500, "Kiosk", Some(&food)).await;
	let bank = Bank::holding(
		0,
		&[
			("usual", 0, -4_000, "TESCO"),
			("huge", 0, -4_001, "TESCO"),
			("refund", 0, 300, "TESCO"),
			("once", 0, -250, "Kiosk"),
			("never", 0, -700, "Bookshop"),
		],
	);
	b.link(&bank, &account).await;
	assert_eq!(b.bank_place("usual").await, by(&food, "history"));
	for id in ["huge", "refund", "once", "never"] {
		assert_eq!(b.bank_place(id).await, NOWHERE, "{id}");
	}
	let (_, unsorted) = b.spent(&food).await;
	assert_eq!(unsorted.abs(), 4_001 + 250 + 700);

	let list = b.unsorted().await;
	assert_eq!(
		(
			&list["groupCount"],
			&list["entryCount"],
			&list["readyCount"]
		),
		(&json!(3), &json!(3), &json!(0))
	);
	assert_eq!(list["filedCount"], 1);
	let huge = b.group("TESCO").await;
	assert_eq!(huge["suggestion"]["envelopeName"], "Groceries");
	assert_eq!(huge["suggestion"]["steady"], true, "every earlier choice");
	assert_eq!(
		huge["suggestion"]["reason"],
		"You put all 3 earlier payments there."
	);
	assert_eq!(b.group("Bookshop").await["suggestion"], Value::Null);

	// What OpenBudget filed is not evidence: only the person's three are.
	let shown = b
		.ok(
			"transaction",
			"list",
			json!({"query": {"entityId": b.entity, "filedAutomatically": true}}),
		)
		.await;
	assert_eq!(shown["items"].as_array().unwrap().len(), 1);
	assert_eq!(shown["items"][0]["lines"][0]["filing"], "history");
}

/// One payee that sells two kinds of things is only ever a suggestion, until
/// the person makes a rule.
pub(super) async fn a_mixed_payee_waits_for_the_person(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let (home, gifts) = (b.envelope("Household").await, b.envelope("Gifts").await);
	for ago in 100..110 {
		b.paid(&account, ago, -1_000, "Amazon", Some(&home)).await;
	}
	b.paid(&account, 190, -1_000, "Amazon", Some(&gifts)).await;
	let bank = Bank::holding(0, &[("next", 1, -900, "Amazon")]);
	b.link(&bank, &account).await;
	assert_eq!(b.bank_place("next").await, NOWHERE);
	let group = b.group("Amazon").await;
	assert_eq!(group["suggestion"]["envelopeId"], home.as_str());
	assert_eq!(group["suggestion"]["sure"], false);
	assert_eq!(group["suggestion"]["steady"], false);
	assert_eq!(
		group["suggestion"]["reason"],
		"You put 10 of 11 earlier payments there."
	);
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 0);

	let filed = b
		.sorting(
			"file",
			json!({"payeeId": group["payeeId"], "envelopeId": gifts, "remember": true}),
		)
		.await;
	assert_eq!(
		counts(filed),
		json!({"filedCount": 1, "lockedCount": 0, "skippedCount": 0, "remembered": true})
	);
	assert_eq!(b.bank_place("next").await, theirs(&gifts));
	let mut later = Bank::holding(0, &[("later", 0, -99_000, "Amazon")]);
	later.connection = bank.connection;
	b.read(&later).await.unwrap();
	assert_eq!(b.bank_place("later").await, by(&gifts, "rule"));
}

/// An envelope that is hidden or gone, and a rule turned off, stop filing.
pub(super) async fn a_missing_envelope_or_a_rule_turned_off_stops_filing(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let mut envelopes = Vec::new();
	for (payee, name) in [("Gym", "Fitness"), ("Cinema", "Films"), ("Baker", "Bread")] {
		let envelope = b.envelope(name).await;
		b.usual(&account, payee, &envelope).await;
		envelopes.push(envelope);
	}
	Envelope::update()
		.filter(|e| e.id.eq(parse_id::<Envelope>(&envelopes[0], "id").unwrap()))
		.set(|e| e.is_hidden, true)
		.run(&b.state.db)
		.await
		.unwrap();
	let other = b.envelope("Fun").await;
	b.ok(
		"envelope",
		"delete",
		json!({"envelopeId": envelopes[1], "reassignToEnvelopeId": other}),
	)
	.await;
	b.rule("Baker", &envelopes[2], false).await;
	let bank = Bank::holding(
		0,
		&[
			("gym", 1, -2_000, "Gym"),
			("cinema", 1, -2_000, "Cinema"),
			("baker", 1, -2_000, "Baker"),
		],
	);
	b.link(&bank, &account).await;
	assert_eq!(b.bank_place("gym").await, NOWHERE);
	assert_eq!(b.group("Gym").await["suggestion"], Value::Null);
	assert_eq!(
		b.bank_place("cinema").await,
		by(&other, "history"),
		"the person moved every one of these when they deleted the envelope"
	);
	assert_eq!(b.bank_place("baker").await, NOWHERE);
	let baker = b.group("Baker").await;
	assert_eq!(
		(&baker["suggestion"]["why"], &baker["suggestion"]["sure"]),
		(&json!("history"), &json!(false))
	);

	// Deleted with nowhere to go, the earlier payments have no envelope and
	// say nothing.
	let brief = b.envelope("Brief").await;
	b.usual(&account, "Florist", &brief).await;
	b.state
		.db
		.execute(openbudget_db::Statement {
			sql: match b.state.db.dialect() {
				openbudget_db::Dialect::Postgres => "DELETE FROM envelope WHERE id=$1",
				openbudget_db::Dialect::Sqlite => "DELETE FROM envelope WHERE id=?1",
			}
			.into(),
			args: vec![openbudget_db::Value::Uuid(brief.parse().unwrap())],
		})
		.await
		.unwrap();
	b.paid(&account, 1, -2_000, "Florist", None).await;
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 0);
	assert_eq!(b.group("Florist").await["suggestion"], Value::Null);
}

/// The bank can still settle a filed payment for more, or on another day. It
/// stays where it is and can still be taken back.
pub(super) async fn a_late_bank_change_keeps_a_filed_payment_in_place(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let food = b.envelope("Groceries").await;
	b.usual(&account, "TESCO", &food).await;
	let mut bank = Bank::holding(0, &[("shop", 1, -3_000, "TESCO")]);
	bank.pending = vec!["shop"];
	b.link(&bank, &account).await;
	assert_eq!(b.bank_place("shop").await, by(&food, "history"));
	bank.pending.clear();
	bank.said = vec![("shop", 0, -3_250, "TESCO")];
	b.read(&bank).await.unwrap();
	let row = b.row("shop").await.unwrap();
	assert_eq!((row.amount_minor, row.date), (-3_250, b.day(0)));
	assert_eq!(b.bank_place("shop").await, by(&food, "history"));
	assert_eq!(b.spent(&food).await.0.abs(), 3_250);
	assert_eq!(b.sorting("undo", json!({})).await["undoneCount"], 1);
	assert_eq!(b.spent(&food).await.0, 0);
	b.read(&bank).await.unwrap();
	assert_eq!(b.bank_place("shop").await, taken_back());
}

/// Taking filed payments back, one at a time or all at once, leaves what the
/// person has edited since, and nothing files them again by itself.
pub(super) async fn what_was_filed_can_be_taken_back(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let (food, fun) = (b.envelope("Groceries").await, b.envelope("Fun").await);
	b.usual(&account, "TESCO", &food).await;
	b.usual(&account, "Cinema", &fun).await;
	let mut made = Vec::new();
	for (ago, minor, payee) in [
		(1, -1_100, "TESCO"),
		(1, -1_200, "TESCO"),
		(1, -1_300, "TESCO"),
		(0, -1_400, "Cinema"),
	] {
		made.push(b.paid(&account, ago, minor, payee, None).await);
	}
	let balance = b.balance(&account).await;
	assert_eq!(b.unsorted().await["readyCount"], 4);
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 4);
	assert_eq!(
		b.sorting("fileKnown", json!({})).await["filedCount"],
		0,
		"running it again changes nothing"
	);
	for id in &made[..3] {
		assert_eq!(b.place(id).await, by(&food, "history"));
	}
	assert_eq!(b.unsorted().await["filedCount"], 4);

	// One.
	let undone = b
		.sorting("undo", json!({"transactionIds": [made[0]]}))
		.await;
	assert_eq!(
		counts(undone),
		json!({"undoneCount": 1, "lockedCount": 0})
	);
	assert_eq!(b.place(&made[0]).await, taken_back());
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 0);
	let group = b.group("TESCO").await;
	assert_eq!(
		(&group["takenBackCount"], &group["readyCount"]),
		(&json!(1), &json!(0))
	);
	assert_eq!(group["suggestion"]["sure"], false);

	// The amount is the person's and the envelope is still OpenBudget's
	// choice; another envelope is theirs, and undo leaves it.
	b.edit(&account, &made[1], 1, -1_250, Some(&food)).await;
	assert_eq!(b.place(&made[1]).await, by(&food, "history"));
	b.edit(&account, &made[2], 1, -1_300, Some(&fun)).await;
	assert_eq!(b.place(&made[2]).await, theirs(&fun));

	// The rest.
	assert_eq!(b.sorting("undo", json!({})).await["undoneCount"], 2);
	assert_eq!(b.sorting("undo", json!({})).await["undoneCount"], 0);
	assert_eq!(b.place(&made[1]).await, taken_back());
	assert_eq!(b.place(&made[2]).await, theirs(&fun));
	assert_eq!(b.place(&made[3]).await, taken_back());
	assert_eq!(b.balance(&account).await, balance - 50);

	// Emptying the envelope by hand takes it back too, and the rule does
	// not fill it again.
	b.rule("Cinema", &fun, true).await;
	let ruled = b.paid(&account, 0, -900, "Cinema", None).await;
	assert_eq!(b.place(&ruled).await, by(&fun, "rule"));
	b.edit(&account, &ruled, 0, -900, None).await;
	assert_eq!(b.place(&ruled).await, taken_back());
	b.edit(&account, &ruled, 0, -950, None).await;
	assert_eq!(b.place(&ruled).await, taken_back());
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 0);

	// Filing it by hand ends that, and the payee can be sure again.
	b.sorting(
		"file",
		json!({"payeeId": b.payee_id("Cinema").await, "envelopeId": fun}),
	)
	.await;
	assert_eq!(b.place(&ruled).await, theirs(&fun));
	assert_eq!(b.place(&made[3]).await, theirs(&fun));
}

/// Payments in a closed period, splits, transfers and income stay as they are,
/// whoever asks.
pub(super) async fn what_is_settled_some_other_way_is_never_filed(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let savings = b.account("Savings", Some((0, 200))).await;
	let food = b.envelope("Groceries").await;
	b.usual(&account, "TESCO", &food).await;
	let payee = b.payee_id("TESCO").await;
	let closed = b.paid(&account, 60, -1_000, "TESCO", None).await;
	let income = b.paid(&account, 5, 1_000, "TESCO", None).await;
	let free = b.paid(&account, 4, -1_000, "TESCO", None).await;
	b.ok(
		"transaction",
		"create",
		json!({"input": {
			"accountId": account, "date": b.date(3), "amountMinor": -1_000, "payeeId": payee,
			"lines": [{"amountMinor": -400}, {"amountMinor": -600}],
		}}),
	)
	.await;
	b.ok(
		"transaction",
		"createTransfer",
		json!({"input": {"fromAccountId": account, "toAccountId": savings, "date": b.date(2),
			"fromAmountMinor": 1_000, "payeeId": payee}}),
	)
	.await;
	let mut lock = openbudget_db::NewLedgerPeriodLock {
		entity_id: b.entity,
		lock_date: b.day(60),
		set_by: b.user,
	}
	.insert(&b.state.db)
	.await
	.unwrap();
	let list = b.unsorted().await;
	assert_eq!(
		(
			&list["entryCount"],
			&list["lockedCount"],
			&list["otherCount"]
		),
		(&json!(1), &json!(1), &json!(1))
	);
	let filed = b
		.sorting("file", json!({"payeeId": payee, "envelopeId": food}))
		.await;
	assert_eq!(
		(&filed["filedCount"], &filed["lockedCount"]),
		(&json!(1), &json!(1))
	);
	assert_eq!(b.place(&free).await, theirs(&food));
	assert_eq!(b.place(&closed).await, NOWHERE);
	assert_eq!(b.place(&income).await, NOWHERE);

	// A filed payment whose period closes afterwards is not taken back.
	let later = b.paid(&account, 1, -1_000, "TESCO", None).await;
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 1);
	lock.lock_date = b.day(1);
	lock.save(&b.state.db).await.unwrap();
	assert_eq!(
		counts(b.sorting("undo", json!({})).await),
		json!({"undoneCount": 0, "lockedCount": 1})
	);
	assert_eq!(b.place(&later).await, by(&food, "history"));
	b.paid(&account, 1, -1_000, "TESCO", None).await;
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 0);
}

/// Reconciling says the amount and the day agree with the bank, not which
/// envelope paid. So a reconciled payment with no envelope can be given one,
/// and taken back, and nothing the bank agreed with moves.
pub(super) async fn a_reconciled_payment_is_sorted_without_unlocking_it(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let (food, fun) = (b.envelope("Groceries").await, b.envelope("Fun").await);
	let said: Vec<Said> = ["one", "two", "three", "four", "five"]
		.into_iter()
		.zip([
			(50, -1_000),
			(40, -1_100),
			(30, -1_200),
			(20, -1_300),
			(0, -1_400),
		])
		.map(|(id, (ago, minor))| (id, ago, minor, "TESCO"))
		.collect();
	let feed = b
		.link(&Bank::holding(900_000 - 6_000, &said), &account)
		.await["id"]
		.clone();
	let press = || b.ok("bankFeed", "reconcile", json!({"feedId": feed}));
	assert_eq!(press().await["agrees"], true);
	let agreed = press().await;
	assert_eq!(agreed["reconciledCount"], 0, "all of it is reconciled");
	let settled = async || {
		b.rows(&account)
			.await
			.into_iter()
			.map(|t| {
				(
					t.id,
					t.date,
					t.amount_minor,
					t.payee_id,
					t.account_id,
					t.status,
				)
			})
			.collect::<Vec<_>>()
	};
	let before = settled().await;
	assert!(before.iter().all(|t| t.5 == "reconciled"));
	let list = b.unsorted().await;
	assert_eq!(
		(&list["entryCount"], &list["lockedCount"]),
		(&json!(5), &json!(0))
	);

	// Three by hand, and then the rest are known.
	let mut ids = Vec::new();
	for (id, ..) in &said {
		ids.push(b.row(id).await.unwrap().id.to_string());
	}
	let payee = b.payee_id("TESCO").await;
	let filed = b
		.sorting(
			"file",
			json!({"payeeId": payee, "envelopeId": food, "transactionIds": ids[..3]}),
		)
		.await;
	assert_eq!(filed["filedCount"], 3);
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 2);
	assert_eq!(b.place(&ids[0]).await, theirs(&food));
	assert_eq!(b.place(&ids[4]).await, by(&food, "history"));
	let this_month = b.date(0)[..7].to_owned();
	let spent: i64 = said
		.iter()
		.filter(|s| b.date(s.1).starts_with(&this_month))
		.map(|s| -s.2)
		.sum();
	assert_eq!(b.spent(&food).await.0.abs(), spent);
	assert_eq!(settled().await, before);
	assert_eq!(b.balance(&account).await, 894_000);
	assert_eq!(press().await, agreed, "the bank still agrees, to the penny");

	// Everything else about them still needs an unlock, a chosen envelope
	// included.
	for (ago, minor, envelope) in [(50, -999, &food), (49, -1_000, &food), (50, -1_000, &fun)] {
		let input = json!({
			"accountId": account, "date": b.date(ago), "amountMinor": minor, "payeeId": payee,
			"status": "reconciled", "lines": [{"amountMinor": minor, "envelopeId": envelope}],
		});
		let error = b
			.ask(
				"transaction",
				"update",
				json!({"transactionId": ids[0], "input": input}),
			)
			.await
			.unwrap_err();
		assert_eq!(error.code, "ValidationException");
	}
	let moved = b
		.sorting("file", json!({"payeeId": payee, "envelopeId": fun}))
		.await;
	assert_eq!(moved["filedCount"], 0, "they all have an envelope");

	// Taking back what OpenBudget filed leaves the person's three.
	assert_eq!(
		counts(b.sorting("undo", json!({})).await),
		json!({"undoneCount": 2, "lockedCount": 0})
	);
	assert_eq!(b.place(&ids[0]).await, theirs(&food));
	assert_eq!(b.place(&ids[4]).await, taken_back());
	assert_eq!(settled().await, before);
	assert_eq!(press().await, agreed);

	// A closed period is still closed.
	openbudget_db::NewLedgerPeriodLock {
		entity_id: b.entity,
		lock_date: b.day(20),
		set_by: b.user,
	}
	.insert(&b.state.db)
	.await
	.unwrap();
	let filed = b
		.sorting("file", json!({"payeeId": payee, "envelopeId": food}))
		.await;
	assert_eq!(
		(&filed["filedCount"], &filed["lockedCount"]),
		(&json!(1), &json!(1))
	);
	assert_eq!(b.place(&ids[3]).await, taken_back());
	assert_eq!(settled().await, before);
}

/// What a connected AI app files is marked as its own. It never makes a payee
/// known, it can be taken back like the rest, and an app does not file again
/// what the person took back.
pub(super) async fn what_an_app_filed_is_not_the_persons_choice(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let (food, fun) = (b.envelope("Groceries").await, b.envelope("Fun").await);
	let mut made = Vec::new();
	for ago in [150, 140, 130] {
		made.push(b.paid(&account, ago, -2_000, "TESCO", None).await);
	}
	let payee = b.payee_id("TESCO").await;
	let by_app = async |envelope: &str| {
		let args = json!({"entityId": b.entity, "payeeId": payee, "envelopeId": envelope});
		Box::pin(crate::api::budget::file_by_app(&b.state, b.user, &args))
			.await
			.unwrap()
	};
	assert_eq!(by_app(&fun).await["filedCount"], 3);
	for id in &made {
		assert_eq!(b.place(id).await, by(&fun, "app"));
	}

	// Three days in one envelope, and still nothing the person said.
	let bank = Bank::holding(0, &[("next", 1, -2_000, "TESCO")]);
	b.link(&bank, &account).await;
	assert_eq!(b.bank_place("next").await, NOWHERE);
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 0);
	assert_eq!(b.group("TESCO").await["suggestion"], Value::Null);
	let rules = b
		.ok(
			"transactionRule",
			"suggest",
			json!({"entityId": b.entity}),
		)
		.await;
	assert_eq!(rules, json!([]));

	// It is among what was filed for the person, and one press undoes it.
	let query = json!({"query": {"entityId": b.entity, "filedAutomatically": true}});
	let shown = b.ok("transaction", "list", query).await;
	assert_eq!(shown["items"].as_array().unwrap().len(), 3);
	assert_eq!(b.unsorted().await["filedCount"], 3);
	assert_eq!(b.sorting("undo", json!({})).await["undoneCount"], 3);
	assert_eq!(b.spent(&fun).await.0, 0);
	let again = by_app(&fun).await;
	assert_eq!(
		(&again["filedCount"], &again["skippedCount"]),
		(&json!(1), &json!(3)),
		"what the person took back waits for them"
	);
	for id in &made {
		assert_eq!(b.place(id).await, taken_back());
	}

	// The person's own choice counts, over the same payments.
	b.sorting("file", json!({"payeeId": payee, "envelopeId": food}))
		.await;
	for id in &made {
		assert_eq!(b.place(id).await, theirs(&food));
	}
	assert_eq!(b.bank_place("next").await, by(&fun, "app"));
	let later = b.paid(&account, 0, -2_000, "TESCO", None).await;
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 1);
	assert_eq!(b.place(&later).await, by(&food, "history"));
}

/// A rule whose envelope, or its group, is hidden leaves payments waiting and
/// is not offered: the money would go where the person cannot see it. An entry
/// they type themselves follows the rule as before.
pub(super) async fn a_rule_for_a_hidden_envelope_files_nothing(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let (fitness, films) = (b.envelope("Fitness").await, b.envelope("Films").await);
	b.paid(&account, 150, -100, "Gym", Some(&fitness)).await;
	b.paid(&account, 150, -100, "Cinema", Some(&films)).await;
	b.rule("Gym", &fitness, true).await;
	b.rule("Cinema", &films, true).await;
	let hide = async |hidden: bool| {
		Envelope::update()
			.filter(|e| e.id.eq(parse_id::<Envelope>(&fitness, "id").unwrap()))
			.set(|e| e.is_hidden, hidden)
			.run(&b.state.db)
			.await
			.unwrap();
		openbudget_db::Category::update()
			.filter(|c| c.entity_id.eq(b.entity) & c.name.eq("Films group".to_owned()))
			.set(|c| c.is_hidden, hidden)
			.run(&b.state.db)
			.await
			.unwrap();
	};
	hide(true).await;
	let bank = Bank::holding(
		0,
		&[("gym", 1, -2_000, "Gym"), ("cinema", 1, -2_000, "Cinema")],
	);
	b.link(&bank, &account).await;
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 0);
	for (id, name) in [("gym", "Gym"), ("cinema", "Cinema")] {
		assert_eq!(b.bank_place(id).await, NOWHERE, "{name}");
		let group = b.group(name).await;
		assert_eq!(
			(&group["suggestion"], &group["readyCount"]),
			(&Value::Null, &json!(0)),
			"{name}"
		);
	}
	assert_eq!(b.unsorted().await["readyCount"], 0);
	let typed = b.paid(&account, 0, -300, "Gym", None).await;
	assert_eq!(b.place(&typed).await, by(&fitness, "rule"));

	// In sight again, the rules go on.
	hide(false).await;
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 2);
	assert_eq!(b.bank_place("gym").await, by(&fitness, "rule"));
	assert_eq!(b.bank_place("cinema").await, by(&films, "rule"));
}

/// Three payments at different times of one day are one day.
pub(super) async fn days_are_counted_by_the_calendar(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let food = b.envelope("Groceries").await;
	for hour in [1, 9, 17] {
		let id = b.paid(&account, 100, -2_000, "TESCO", Some(&food)).await;
		Transaction::update()
			.filter(|t| t.id.eq(parse_id::<Transaction>(&id, "id").unwrap()))
			.set(|t| t.date, b.day(100) + chrono::Duration::hours(hour))
			.run(&b.state.db)
			.await
			.unwrap();
	}
	let bank = Bank::holding(0, &[("next", 1, -2_000, "TESCO")]);
	b.link(&bank, &account).await;
	assert_eq!(b.bank_place("next").await, NOWHERE);
	let suggestion = b.group("TESCO").await["suggestion"].clone();
	assert_eq!(
		(&suggestion["reason"], &suggestion["sure"]),
		(
			&json!("You put all 3 earlier payments there."),
			&json!(false)
		)
	);

	// Two more days make three.
	for ago in [99, 98] {
		b.paid(&account, ago, -2_000, "TESCO", Some(&food)).await;
	}
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 1);
	assert_eq!(b.bank_place("next").await, by(&food, "history"));
}

/// Filing stays inside one budget and needs the right to edit it.
pub(super) async fn another_budget_and_a_viewer_change_nothing(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let food = b.envelope("Groceries").await;
	b.usual(&account, "TESCO", &food).await;
	let waiting = b.paid(&account, 1, -1_000, "TESCO", None).await;
	let payee = b.payee_id("TESCO").await;

	// The same payee in another budget of theirs has no past there.
	let mut second = Book {
		state: b.state.clone(),
		user: b.user,
		headers: b.headers.clone(),
		entity: budget(&b.state, b.user).await,
	};
	let other = second.account("Shop account", Some((90_000, 200))).await;
	let theirs_too = second.paid(&other, 1, -1_000, "TESCO", None).await;
	assert_eq!(
		second.sorting("fileKnown", json!({})).await["filedCount"],
		0
	);
	assert_eq!(second.group("TESCO").await["suggestion"], Value::Null);
	let foreign = second.envelope("Stock").await;
	for args in [
		json!({"entityId": b.entity, "payeeId": payee, "envelopeId": foreign}),
		json!({"entityId": second.entity, "payeeId": payee, "envelopeId": foreign}),
	] {
		let error = b.ask("sorting", "file", args).await.unwrap_err();
		assert_eq!(error.code, "NotFoundException");
	}
	let crossed = b
		.sorting(
			"file",
			json!({"payeeId": payee, "envelopeId": food, "transactionIds": [theirs_too]}),
		)
		.await;
	assert_eq!(
		(&crossed["filedCount"], &crossed["skippedCount"]),
		(&json!(0), &json!(1))
	);
	assert_eq!(second.place(&theirs_too).await, NOWHERE);

	let (viewer, headers) = person(&b.state).await;
	let calls = [
		("list", json!({"entityId": b.entity})),
		("count", json!({"entityId": b.entity})),
		("sorted", json!({"entityId": b.entity})),
		("restore", json!({"entityId": b.entity, "undo": {"moves": []}})),
		(
			"file",
			json!({"entityId": b.entity, "payeeId": payee, "envelopeId": food}),
		),
		("fileKnown", json!({"entityId": b.entity})),
		("undo", json!({"entityId": b.entity})),
	];
	for (method, args) in calls.clone() {
		let error = b
			.ask_as(&headers, "sorting", method, args)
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
	for (method, args) in calls {
		let answer = b.ask_as(&headers, "sorting", method, args).await;
		if matches!(method, "list" | "count") {
			assert_eq!(answer.unwrap()["entryCount"], 1);
		} else if method == "sorted" {
			assert_eq!(answer.unwrap()["entryCount"], 0);
		} else {
			assert_eq!(answer.unwrap_err().code, "ForbiddenException", "{method}");
		}
	}
	assert_eq!(b.place(&waiting).await, NOWHERE);

	// An archived budget is read only.
	second.entity = b.entity;
	Entity::update()
		.filter(|e| e.id.eq(b.entity))
		.set(|e| e.archived_at, Some(b.day(0)))
		.run(&b.state.db)
		.await
		.unwrap();
	b.state.invalidate_entity(b.entity);
	let error = b
		.ask("sorting", "fileKnown", json!({"entityId": b.entity}))
		.await
		.unwrap_err();
	assert_eq!(error.code, "ValidationException");
}

/// Undoing a filing leaves no trace of it: the payments wait again, one the
/// person had taken back still says so, and the payee's rule is what it was.
/// What they changed since is theirs and stays.
pub(super) async fn a_filing_is_undone_with_the_rule_it_made(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let (food, fun) = (b.envelope("Groceries").await, b.envelope("Fun").await);
	b.usual(&account, "TESCO", &food).await;
	let taken = b.paid(&account, 3, -1_100, "TESCO", None).await;
	b.sorting("fileKnown", json!({})).await;
	b.sorting("undo", json!({})).await;
	let plain = b.paid(&account, 2, -1_200, "TESCO", None).await;
	let changed = b.paid(&account, 1, -1_300, "TESCO", None).await;
	let payee = b.payee_id("TESCO").await;
	let always = json!({"payeeId": payee, "envelopeId": fun, "remember": true});
	let rules = async || {
		b.ok("transactionRule", "list", json!({"entityId": b.entity}))
			.await
			.as_array()
			.unwrap()
			.iter()
			.map(|r| (r["envelopeId"].as_str().unwrap().to_owned(), r["enabled"] == true))
			.collect::<Vec<_>>()
	};

	// No rule before, and none after.
	let filed = b.sorting("file", always.clone()).await;
	assert_eq!(filed["filedCount"], 3);
	assert_eq!(rules().await, [(fun.clone(), true)]);
	let restored = b.sorting("restore", json!({"undo": filed["undo"]})).await;
	assert_eq!(
		restored,
		json!({"restoredCount": 3, "keptCount": 0, "ruleRestored": true})
	);
	assert!(rules().await.is_empty());
	assert_eq!(b.place(&taken).await, taken_back());
	assert_eq!(b.place(&plain).await, NOWHERE);
	assert_eq!(b.place(&changed).await, NOWHERE);
	assert_eq!(b.spent(&fun).await.0, 0);
	let again = b.sorting("restore", json!({"undo": filed["undo"]})).await;
	assert_eq!(
		again,
		json!({"restoredCount": 0, "keptCount": 3, "ruleRestored": false}),
		"a second undo finds nothing to do"
	);

	// The rule they had, turned off, comes back turned off. The payment they
	// moved since stays where they put it.
	b.rule("TESCO", &food, false).await;
	let filed = b.sorting("file", always.clone()).await;
	assert_eq!(rules().await, [(fun.clone(), true)]);
	b.edit(&account, &changed, 1, -1_300, Some(&food)).await;
	let restored = b.sorting("restore", json!({"undo": filed["undo"]})).await;
	assert_eq!(
		restored,
		json!({"restoredCount": 2, "keptCount": 1, "ruleRestored": true})
	);
	assert_eq!(rules().await, [(food.clone(), false)]);
	assert_eq!(b.place(&changed).await, theirs(&food));

	// A rule they changed since is theirs too.
	let filed = b.sorting("file", always).await;
	b.rule("TESCO", &food, true).await;
	let restored = b.sorting("restore", json!({"undo": filed["undo"]})).await;
	assert_eq!(restored["ruleRestored"], false);
	assert_eq!(rules().await, [(food.clone(), true)]);

	// It only puts back what sorting moves: never into an envelope as the
	// person's own choice, nor into another budget's.
	let other = budget(&b.state, b.user).await;
	let foreign = b.envelope_in(other, "Stock").await;
	for (was, code) in [
		(json!({"envelopeId": fun, "filing": null}), "ValidationException"),
		(json!({"envelopeId": fun, "filing": "undone"}), "ValidationException"),
		(json!({"envelopeId": null, "filing": "rule"}), "ValidationException"),
		(json!({"envelopeId": foreign, "filing": "rule"}), "NotFoundException"),
	] {
		let undo = json!({"moves": [{
			"was": was, "now": {"envelopeId": null, "filing": null}, "transactionIds": [plain],
		}]});
		let args = json!({"entityId": b.entity, "undo": undo});
		let error = b.ask("sorting", "restore", args).await.unwrap_err();
		assert_eq!(error.code, code, "{was}");
	}
	assert_eq!(b.place(&plain).await, NOWHERE);
}

/// What was filed without asking is a pile for each payee, envelope and who
/// filed it, and one pile goes back, and comes back, on its own.
pub(super) async fn the_sorted_pile_says_who_filed_and_goes_back_pile_by_pile(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let (food, fun) = (b.envelope("Groceries").await, b.envelope("Fun").await);
	b.usual(&account, "TESCO", &food).await;
	let habit = b.paid(&account, 3, -1_000, "TESCO", None).await;
	b.sorting("fileKnown", json!({})).await;
	let asked = b.paid(&account, 5, -1_000, "Cinema", None).await;
	let by_app = json!({"entityId": b.entity, "payeeId": b.payee_id("Cinema").await,
		"envelopeId": fun});
	let answer = Box::pin(crate::api::budget::file_by_app(&b.state, b.user, &by_app))
		.await
		.unwrap();
	assert_eq!(answer["undo"], Value::Null, "an app is not given the way back");
	b.rule("TESCO", &fun, true).await;
	let ruled = b.paid(&account, 1, -2_500, "TESCO", None).await;
	b.paid(&account, 0, -100, "Kiosk", None).await;

	let piles = async || {
		let sorted = b.sorting("sorted", json!({})).await;
		assert_eq!(sorted["groupCount"], sorted["items"].as_array().unwrap().len());
		assert_eq!(sorted["entryCount"], b.unsorted().await["filedCount"]);
		sorted["items"].clone()
	};
	let all = piles().await;
	let shown = all
		.as_array()
		.unwrap()
		.iter()
		.map(|pile| {
			(
				pile["name"].as_str().unwrap().to_owned(),
				pile["envelopeName"].as_str().unwrap().to_owned(),
				pile["filing"].as_str().unwrap().to_owned(),
				pile["totals"][0]["amountMinor"].as_i64().unwrap(),
			)
		})
		.collect::<Vec<_>>();
	let pile = |name: &str, envelope: &str, filing: &str, minor: i64| {
		(name.to_owned(), envelope.to_owned(), filing.to_owned(), minor)
	};
	assert_eq!(
		shown,
		[
			pile("TESCO", "Fun", "rule", -2_500),
			pile("TESCO", "Groceries", "history", -1_000),
			pile("Cinema", "Fun", "app", -1_000),
		]
	);
	assert_eq!(
		b.sorting("sorted", json!({"limit": 1})).await["groupCount"],
		3,
		"the count is of them all"
	);

	// One pile of a payee's two.
	let one = json!({"payeeId": all[1]["payeeId"], "envelopeId": food, "filing": "history"});
	let undone = b.sorting("undo", one).await;
	assert_eq!(undone["undoneCount"], 1);
	assert_eq!(b.place(&habit).await, taken_back());
	assert_eq!(b.place(&ruled).await, by(&fun, "rule"));
	b.sorting("restore", json!({"undo": undone["undo"]})).await;
	assert_eq!(b.place(&habit).await, by(&food, "history"));

	// All of them, and each back with its own mark.
	let undone = b.sorting("undo", json!({})).await;
	assert_eq!(undone["undoneCount"], 3);
	assert_eq!(piles().await, json!([]));
	let restored = b.sorting("restore", json!({"undo": undone["undo"]})).await;
	assert_eq!(restored["restoredCount"], 3);
	assert_eq!(piles().await, all);
	assert_eq!(b.place(&asked).await, by(&fun, "app"));
}

/// The way in counts what the list shows, and nothing it does not.
pub(super) async fn the_count_on_the_way_in_is_the_lists_own(b: Book) {
	let account = b.account("Everyday", Some((900_000, 200))).await;
	let food = b.envelope("Groceries").await;
	let counted = async || {
		let list = b.unsorted().await;
		let count = b.sorting("count", json!({})).await;
		assert_eq!(count["groupCount"], list["groupCount"]);
		assert_eq!(count["entryCount"], list["entryCount"]);
		(
			count["groupCount"].as_i64().unwrap(),
			count["entryCount"].as_i64().unwrap(),
		)
	};
	assert_eq!(counted().await, (0, 0));
	for (ago, payee) in [(1, "TESCO"), (2, "TESCO"), (3, "Kiosk")] {
		b.paid(&account, ago, -1_000, payee, None).await;
	}
	b.paid(&account, 1, -1_000, "TESCO", Some(&food)).await;
	b.paid(&account, 1, 5_000, "Work", None).await;
	b.ok(
		"transaction",
		"create",
		json!({"input": {
			"accountId": account, "date": b.date(1), "amountMinor": -900,
			"payeeName": "Market", "description": "Market",
			"lines": [{"amountMinor": -400, "envelopeId": food}, {"amountMinor": -500}],
		}}),
	)
	.await;
	assert_eq!(counted().await, (2, 3));
	assert_eq!(b.unsorted().await["otherCount"], 1);
}

/// The list goes payee by payee across every account, keeps currencies
/// apart, and says why it suggests what it does.
pub(super) async fn the_list_groups_every_account_by_payee(b: Book) {
	let everyday = b.account("Everyday", Some((900_000, 200))).await;
	let card = b.account("Card", Some((900_000, 200))).await;
	let (food, films) = (
		b.envelope("Groceries").await,
		b.envelope("Entertainment").await,
	);
	b.usual(&everyday, "Tesco", &food).await;
	for n in 0..5 {
		b.paid(&card, 10 - n, -1_000 - n, "TESCO STORES 3412", None)
			.await;
	}
	b.paid(&everyday, 1, -500, "TESCO STORES 3412", None).await;
	let first = b.typed(&everyday, 6, -100, "Chq 001").await;
	b.typed(&everyday, 7, -300, "Chq 001").await;
	let mut bank = Bank::holding(0, &[("film", 1, -1_500, "Odeon")]);
	bank.category = Some("entertainment");
	b.link(&bank, &everyday).await;

	let list = b.unsorted().await;
	let names: Vec<_> = list["items"]
		.as_array()
		.unwrap()
		.iter()
		.map(|i| (i["name"].as_str().unwrap(), i["count"].as_i64().unwrap()))
		.collect();
	assert_eq!(
		names,
		[("TESCO STORES 3412", 6), ("Chq 001", 2), ("Odeon", 1)]
	);
	let tesco = &list["items"][0];
	assert_eq!(
		tesco["totals"],
		json!([{"currencyCode": "GBP", "amountMinor": -5_510}])
	);
	assert_eq!(
		(&tesco["firstDate"], &tesco["lastDate"]),
		(&json!(b.date(10)), &json!(b.date(1)))
	);
	let samples = tesco["samples"].as_array().unwrap();
	assert_eq!(samples.len(), 3);
	assert_eq!(
		(&samples[0]["accountName"], &samples[1]["accountName"]),
		(&json!("Everyday"), &json!("Card"))
	);
	assert_eq!(tesco["suggestion"]["why"], "similar");
	assert_eq!(
		tesco["suggestion"]["reason"],
		"You put payments to Tesco there."
	);
	let odeon = &list["items"][2];
	assert_eq!(odeon["suggestion"]["envelopeId"], films.as_str());
	assert_eq!(
		odeon["suggestion"]["reason"],
		"Your bank calls this entertainment."
	);
	assert_eq!(list["readyCount"], 0, "neither is enough to file by itself");

	// Pages, and filing a group between two of them, skip nobody.
	let page = b.sorting("list", json!({"limit": 1})).await;
	assert_eq!(page["groupCount"], 3);
	b.sorting(
		"file",
		json!({"payeeId": tesco["payeeId"], "envelopeId": food}),
	)
	.await;
	let mut cursor = page["nextCursor"].clone();
	let mut rest = Vec::new();
	while !cursor.is_null() {
		let page = b
			.sorting("list", json!({"limit": 1, "cursor": cursor}))
			.await;
		rest.push(page["items"][0]["name"].clone());
		cursor = page["nextCursor"].clone();
	}
	assert_eq!(rest, ["Chq 001", "Odeon"]);

	// With no payee the group is what the payments say. It can be filed,
	// in part too, and never remembered or filed by itself.
	let cheques = json!({"description": "Chq 001", "envelopeId": films});
	let mut remembered = cheques.clone();
	remembered["remember"] = json!(true);
	remembered["entityId"] = json!(b.entity);
	let error = b.ask("sorting", "file", remembered).await.unwrap_err();
	assert_eq!(error.code, "ValidationException");
	let mut one = cheques.clone();
	one["transactionIds"] = json!([first]);
	assert_eq!(b.sorting("file", one).await["filedCount"], 1);
	assert_eq!(b.group("Chq 001").await["count"], 1);

	// Only what was there when the list was read.
	let as_of = b.unsorted().await["asOf"].clone();
	b.typed(&everyday, 1, -200, "Chq 001").await;
	let mut seen = cheques;
	seen["asOf"] = as_of;
	assert_eq!(b.sorting("file", seen).await["filedCount"], 1);
	assert_eq!(b.group("Chq 001").await["count"], 1);

	// Two currencies are two totals.
	let entity: Id<Entity> = b.entity;
	Account::update()
		.filter(|a| a.entity_id.eq(entity) & a.name.eq("Card".to_owned()))
		.set(|a| a.currency_code, "EUR".to_owned())
		.run(&b.state.db)
		.await
		.unwrap();
	b.typed(&everyday, 1, -200, "Kiosk").await;
	let euro = b.paid(&everyday, 1, -900, "Kiosk", None).await;
	Transaction::update()
		.filter(|t| t.id.eq(parse_id::<Transaction>(&euro, "id").unwrap()))
		.set(|t| t.account_id, parse_id::<Account>(&card, "id").unwrap())
		.set(|t| t.payee_id, None)
		.run(&b.state.db)
		.await
		.unwrap();
	assert_eq!(
		b.group("Kiosk").await["totals"],
		json!([
			{"currencyCode": "EUR", "amountMinor": -900},
			{"currencyCode": "GBP", "amountMinor": -200},
		])
	);
}

/// A first connection brings 2,000 payments from before the opening balance.
/// They can all be sorted, and that changes no balance and no plan.
pub(super) async fn two_thousand_payments_are_sorted_at_once(b: Book) {
	let account = b.account("Everyday", None).await;
	let food = b.envelope("Groceries").await;
	let ids: Vec<&'static str> = (0..2_000).map(|n| &*format!("p{n}").leak()).collect();
	let said: Vec<Said> = ids
		.iter()
		.enumerate()
		.map(|(n, id)| {
			let n = n as i64;
			let payee: &'static str = format!("Shop {}", (b'a' + (n % 20) as u8) as char).leak();
			(*id, 1 + n / 20, -1_000 - n % 7, payee)
		})
		.collect();
	b.link(&Bank::holding(500_000, &said), &account).await;
	let list = b.unsorted().await;
	assert_eq!(
		(
			&list["groupCount"],
			&list["entryCount"],
			&list["readyCount"]
		),
		(&json!(20), &json!(2_000), &json!(0))
	);
	assert_eq!(list["items"][0]["historyCount"], 100);
	let before = (
		b.balance(&account).await,
		b.plan(b.month(0)).await["summary"].clone(),
	);

	// Three by hand are enough for the other 97.
	let group = &list["items"][0];
	let samples: Vec<_> = group["samples"]
		.as_array()
		.unwrap()
		.iter()
		.map(|s| s["transactionId"].clone())
		.collect();
	b.sorting(
		"file",
		json!({"payeeId": group["payeeId"], "envelopeId": food, "transactionIds": samples}),
	)
	.await;
	assert_eq!(b.sorting("fileKnown", json!({})).await["filedCount"], 97);
	assert_eq!(b.sorting("undo", json!({})).await["undoneCount"], 97);
	// One press can move more than a bulk change may, and so can its undo.
	let rest = json!({"payeeId": list["items"][1]["payeeId"], "envelopeId": food});
	let filed = b.sorting("file", rest).await;
	let restored = b.sorting("restore", json!({"undo": filed["undo"]})).await;
	assert_eq!(restored["restoredCount"], filed["filedCount"]);
	for item in list["items"].as_array().unwrap() {
		b.sorting(
			"file",
			json!({"payeeId": item["payeeId"], "envelopeId": food, "remember": true}),
		)
		.await;
	}
	let after = b.unsorted().await;
	assert_eq!(after["entryCount"], 0);
	assert_eq!(
		(
			b.balance(&account).await,
			b.plan(b.month(0)).await["summary"].clone()
		),
		before
	);
}
