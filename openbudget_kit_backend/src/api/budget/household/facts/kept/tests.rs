//! Whatever is written, in whatever order it commits, facts read through the
//! kept ones equal facts added up from nothing in the same snapshot.

use openbudget_db::Connection;
use openbudget_db::Db;

use super::super::super::tests::Book;
use super::super::super::tests::account_row;
use super::*;

/// A small, repeatable source of choices.
struct Dice(u64);

impl Dice {
	fn roll(&mut self, sides: usize) -> usize {
		self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
		usize::try_from((self.0 >> 33) % sides as u64).unwrap()
	}

	fn pick<T: Copy>(&mut self, from: &[T]) -> T {
		from[self.roll(from.len())]
	}
}

/// The ids a test writes to.
#[derive(Clone)]
struct World {
	budgets: [Uuid; 2],
	/// Three accounts of the first budget, then two of the second. The last
	/// of each starts off budget.
	accounts: Vec<(Uuid, Uuid)>,
	envelopes: Vec<Uuid>,
	transactions: Vec<Uuid>,
}

async fn world(book: &Book) -> World {
	let second = book.add_entity(|e| e.name = "Second".into()).await;
	let mut accounts = vec![];
	for (entity, on_budget) in [
		(&book.entity, true),
		(&book.entity, true),
		(&book.entity, false),
		(&second, true),
		(&second, false),
	] {
		let mut row = account_row(entity);
		row.name = format!("Account {}", accounts.len());
		row.on_budget = on_budget;
		let row = row.insert(&book.state.db).await.unwrap();
		accounts.push((row.id.uuid(), entity.id.uuid()));
	}
	let envelopes = vec![
		book.add_envelope("Rent").await.id.uuid(),
		book.add_envelope("Food").await.id.uuid(),
		book.add_envelope("Fun").await.id.uuid(),
	];
	World {
		budgets: [book.entity.id.uuid(), second.id.uuid()],
		accounts,
		envelopes,
		transactions: vec![],
	}
}

async fn run(db: &impl Connection, sql: &str, args: Vec<Value>) -> u64 {
	let sql = match db.dialect() {
		Dialect::Postgres => sql.to_owned(),
		Dialect::Sqlite => sql.replace('$', "?"),
	};
	db.execute(Statement { sql: sql.clone(), args }).await.unwrap_or_else(|error| panic!("{sql}: {error}"))
}

fn moment(dice: &mut Dice) -> Value {
	let (month, day) = (dice.roll(6), dice.roll(28));
	let at = chrono::NaiveDate::from_ymd_opt(2026, 7 + u32::try_from(month).unwrap(), 1 + u32::try_from(day).unwrap());
	// Late in the day, so a month read in any other time zone would differ.
	Value::Timestamp(at.unwrap().and_hms_opt(23, 30, 0).unwrap().and_utc())
}

/// One write, straight to the tables: the triggers, not the services, must
/// say what changed. Returns a new transaction's id.
async fn write(db: &impl Connection, world: &World, dice: &mut Dice) -> Option<Uuid> {
	let amount = Value::Int(i64::try_from(dice.roll(2_000)).unwrap() - 1_000);
	let envelope = |dice: &mut Dice| match dice.roll(4) {
		0 => Value::Null,
		_ => Value::Uuid(dice.pick(&world.envelopes)),
	};
	let what = dice.roll(14);
	if world.transactions.len() < 6 || what < 4 {
		let (account, budget) = dice.pick(&world.accounts);
		let (id, at) = (Uuid::new_v4(), moment(dice));
		let kind = if dice.roll(8) == 0 { "fxRevaluation" } else { "standard" };
		run(
			db,
			"INSERT INTO \"transaction\" (id, entity_id, account_id, date, amount_minor, base_amount_minor, fx_rate,
				fx_rate_date, fx_rate_source, kind, status, description, revision, created_at, updated_at)
			VALUES ($1, $2, $3, $4, $5, $5, '1', $4, 'identity', $6, 'uncleared', '', 0, $4, $4)",
			vec![
				Value::Uuid(id),
				Value::Uuid(budget),
				Value::Uuid(account),
				at,
				amount.clone(),
				Value::Text(kind.into()),
			],
		)
		.await;
		for order in 0..dice.roll(3) {
			line(db, id, &amount, envelope(dice), order).await;
		}
		return Some(id);
	}
	let one = Value::Uuid(dice.pick(&world.transactions));
	match what {
		4 => drop(run(db, "DELETE FROM \"transaction\" WHERE id = $1", vec![one]).await),
		5 => drop(run(db, "UPDATE \"transaction\" SET date = $2 WHERE id = $1", vec![one, moment(dice)]).await),
		6 => drop(run(db, "UPDATE \"transaction\" SET base_amount_minor = $2 WHERE id = $1", vec![one, amount]).await),
		7 => {
			let (account, budget) = dice.pick(&world.accounts);
			let args = vec![one, Value::Uuid(account), Value::Uuid(budget)];
			run(db, "UPDATE \"transaction\" SET account_id = $2, entity_id = $3 WHERE id = $1", args).await;
		}
		8 => {
			let args = vec![one, envelope(dice), amount];
			run(db, "UPDATE transaction_line SET envelope_id = $2, base_amount_minor = $3 WHERE transaction_id = $1", args).await;
		}
		9 => drop(run(db, "DELETE FROM transaction_line WHERE transaction_id = $1", vec![one]).await),
		10 => {
			// Two transactions neither of which is a leg already.
			let sql = "INSERT INTO transfer (id, from_transaction_id, to_transaction_id, created_at)
				SELECT $1, a.id, b.id, $4 FROM \"transaction\" a, \"transaction\" b WHERE a.id = $2 AND b.id = $3 AND a.id <> b.id
				AND NOT EXISTS (SELECT 1 FROM transfer t WHERE t.from_transaction_id IN (a.id, b.id) OR t.to_transaction_id IN (a.id, b.id))";
			let other = Value::Uuid(dice.pick(&world.transactions));
			run(db, sql, vec![Value::Uuid(Uuid::new_v4()), one, other, moment(dice)]).await;
		}
		11 => {
			let sql = "DELETE FROM transfer WHERE from_transaction_id = $1 OR to_transaction_id = $1";
			run(db, sql, vec![one]).await;
		}
		12 => {
			let account = Value::Uuid(dice.pick(&world.accounts).0);
			run(db, "UPDATE account SET on_budget = NOT on_budget WHERE id = $1", vec![account]).await;
		}
		_ => {
			let (envelope, month) = (Value::Uuid(dice.pick(&world.envelopes)), 202_607 + i64::try_from(dice.roll(6)).unwrap());
			let args = vec![envelope.clone(), Value::Int(month)];
			run(db, "DELETE FROM monthly_allocation WHERE envelope_id = $1 AND month = $2", args).await;
			if dice.roll(4) > 0 {
				let sql = "INSERT INTO monthly_allocation (id, entity_id, envelope_id, month, allocated_minor, created_at, updated_at)
					VALUES ($1, $2, $3, $4, $5, $6, $6)";
				let budget = Value::Uuid(world.budgets[0]);
				let args = vec![Value::Uuid(Uuid::new_v4()), budget, envelope, Value::Int(month), amount, moment(dice)];
				run(db, sql, args).await;
			}
		}
	}
	None
}

async fn line(db: &impl Connection, transaction: Uuid, amount: &Value, envelope: Value, order: usize) {
	run(
		db,
		"INSERT INTO transaction_line (id, transaction_id, amount_minor, base_amount_minor, envelope_id, sort_order)
		VALUES ($1, $2, $3, $3, $4, $5)",
		vec![
			Value::Uuid(Uuid::new_v4()),
			Value::Uuid(transaction),
			amount.clone(),
			envelope,
			Value::Int(i64::try_from(order).unwrap()),
		],
	)
	.await;
}

/// Reads both budgets through the kept facts and from nothing, in one
/// transaction.
async fn compare(db: &Db, kept: &KeptFacts, world: &World, step: usize) {
	let ids = world.budgets.map(Id::<Entity>::from_uuid);
	let reader = kept.reader();
	let tx = db.begin_serializable().await.unwrap();
	let cutoff = chrono::NaiveDate::from_ymd_opt(2027, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc();
	let through = reader.read(&tx, &ids, cutoff).await.unwrap();
	let mut afresh = super::super::totals(&tx, Rows::Of(&world.budgets, &[])).await.unwrap();
	tx.commit().await.unwrap();
	for budget in world.budgets {
		assert_eq!(*through[&budget], afresh.remove(&budget).unwrap_or_default(), "after write {step}");
	}
}

/// `steps` random writes, each followed by a read that is checked.
pub(in crate::api::budget::household) async fn follow(book: &Book, steps: usize) {
	let mut world = world(book).await;
	let mut dice = Dice(7);
	let (db, kept) = (&book.state.db, KeptFacts::default());
	compare(db, &kept, &world, 0).await;
	for step in 1..=steps {
		if dice.roll(10) == 0 {
			// Writes that come to nothing change nothing.
			let tx = db.begin().await.unwrap();
			write(&tx, &world, &mut dice).await;
			tx.rollback().await.unwrap();
		} else {
			let tx = db.begin().await.unwrap();
			for _ in 0..=dice.roll(3) {
				let new = write(&tx, &world, &mut dice).await;
				world.transactions.extend(new);
			}
			tx.commit().await.unwrap();
		}
		compare(db, &kept, &world, step).await;
	}
	// The kept facts are used, not read again each time.
	assert!(kept.shelf().budgets.len() == 2);
}

/// Two writers whose transactions overlap a read: what the read could not
/// see is noticed by the next, though its transaction began first. SQLite has
/// one connection, so only the PostgreSQL rehearsal can overlap them.
#[cfg(feature = "history-rehearsal")]
pub(in crate::api::budget::household) async fn follow_overlapping_writers(book: &Book, steps: usize) {
	let mut world = world(book).await;
	let mut dice = Dice(11);
	let (db, kept) = (&book.state.db, KeptFacts::default());
	compare(db, &kept, &world, 0).await;
	for step in 1..=steps {
		// With no transaction to change, a write adds one.
		let empty = World { transactions: vec![], ..world.clone() };
		let early = db.begin().await.unwrap();
		let first = write(&early, &empty, &mut dice).await;
		compare(db, &kept, &world, step).await;
		let late = db.begin().await.unwrap();
		let second = write(&late, &empty, &mut dice).await;
		late.commit().await.unwrap();
		compare(db, &kept, &world, step).await;
		early.commit().await.unwrap();
		compare(db, &kept, &world, step).await;
		world.transactions.extend(first.into_iter().chain(second));
	}
}

#[tokio::test]
async fn kept_facts_equal_facts_added_up_from_nothing_after_any_write() {
	follow(&Book::new().await, 300).await;
}
