//! Which budget months a transaction touched, so a server can keep the month
//! facts it has already added up and count again only what changed.
//!
//! The Plan, the home screen and the plan reports add up a budget's whole
//! history of transactions and allocations. That sum moves only in the
//! months a write touched. On PostgreSQL, statement-level triggers append one
//! `budget_month_change` row per budget and month to the writing
//! transaction, beside the notes of [`crate::changes`], and nothing is ever
//! updated, so writers never wait for each other here.
//!
//! A reader remembers its facts with the database snapshot it read them in
//! ([`SNAPSHOT`]). Later, [`changed_months`] names the months written by any
//! transaction that snapshot could not see. Snapshots of one server only move
//! forward, so facts from an earlier snapshot plus those months again are
//! exactly the facts now, however the writers interleaved.
//!
//! Notes are removed after [`NOTES_KEPT`]. Facts must be forgotten after
//! [`FACTS_KEPT`], which is shorter by far more than any transaction runs, so
//! no note is removed while facts that miss it are still in use.
//!
//! On SQLite the table stays empty: a reader compares the counters of
//! `budget_revision` instead ([`sqlite_fact_counters`]).

use std::time::Duration;

use leptoskit_db::Connection;
use leptoskit_db::DbError;
use leptoskit_db::Dialect;
use leptoskit_db::Id;
use leptoskit_db::Statement;
use leptoskit_db::Timestamp;
use leptoskit_db::table;

/// One budget month a transaction wrote, on PostgreSQL. No foreign key, so
/// writers never lock the budget row for it.
#[table(name = "budget_month_change", unique(budget_id, tx, month), index(noted_at))]
#[derive(Clone)]
pub struct BudgetMonthChange {
	pub id: Id<Self>,
	pub budget_id: uuid::Uuid,
	pub tx: i64,
	/// `YYYYMM` in UTC, or 0 for every month.
	pub month: i32,
	pub noted_at: Timestamp,
}

/// The note for a change that can move any month, such as taking an account
/// off budget.
pub const EVERY_MONTH: i32 = 0;

/// How long a note is kept.
pub const NOTES_KEPT: Duration = Duration::from_secs(26 * 60 * 60);

/// How long facts may be kept and brought up to date from notes.
pub const FACTS_KEPT: Duration = Duration::from_secs(24 * 60 * 60);

/// Reads the statement's snapshot as text, for [`changed_months`], and when
/// the server started: a server that took over from another numbers its
/// transactions afresh, so the other's snapshots mean nothing to it.
pub const SNAPSHOT: &str = "SELECT pg_current_snapshot()::text, pg_postmaster_start_time()::text";

/// Reads the counters a budget's month facts depend on, on SQLite, as rows
/// of budget id, `register`, `accounts` and `plan`. A budget without a row
/// has not changed.
pub fn sqlite_fact_counters(budgets: &[uuid::Uuid]) -> Statement {
	let marks: Vec<String> = (1..=budgets.len()).map(|n| format!("?{n}")).collect();
	Statement {
		sql: format!("SELECT id, register, accounts, plan FROM budget_revision WHERE id IN ({})", marks.join(", ")),
		args: budgets.iter().map(|id| leptoskit_db::Value::Uuid(*id)).collect(),
	}
}

/// The budget months written since each `(budget, snapshot)`, as rows of
/// budget id and month. PostgreSQL only.
pub fn changed_months(known: &[(uuid::Uuid, &str)]) -> Statement {
	let mut args = Vec::with_capacity(known.len() * 2);
	let mut marks = Vec::with_capacity(known.len());
	for (budget, snapshot) in known {
		args.push(leptoskit_db::Value::Uuid(*budget));
		args.push(leptoskit_db::Value::Text((*snapshot).to_owned()));
		marks.push(format!("(${}::uuid, ${}::text)", args.len() - 1, args.len()));
	}
	Statement {
		sql: format!(
			"SELECT DISTINCT n.budget_id, n.month
			FROM (VALUES {}) k(id, seen)
			JOIN budget_month_change n ON n.budget_id = k.id
			WHERE NOT pg_visible_in_snapshot(n.tx::text::xid8, k.seen::pg_snapshot)",
			marks.join(", ")
		),
		args,
	}
}

/// Every trigger function here, with the table it watches.
const FUNCTIONS: [(&str, &str); 5] = [
	("budget_month_note_account", "account"),
	("budget_month_note_monthly_allocation", "monthly_allocation"),
	("budget_month_note_transaction", "transaction"),
	("budget_month_note_transaction_line", "transaction_line"),
	("budget_month_note_transfer", "transfer"),
];

/// `YYYYMM` of a date column, in UTC like the reads that add months up.
fn month_of(date: &str) -> String {
	format!(
		"(extract(year FROM {date} AT TIME ZONE 'UTC') * 100 + extract(month FROM {date} AT TIME ZONE 'UTC'))::int"
	)
}

/// The PostgreSQL functions and triggers, exactly as the migration that adds
/// them must contain them. Like the triggers of [`crate::changes`], it takes
/// every lock first and gives up quickly; startup tries again.
pub fn postgres_month_triggers() -> String {
	use std::fmt::Write;
	let tables = FUNCTIONS
		.iter()
		.map(|(_, table)| format!("public.\"{table}\""))
		.collect::<Vec<_>>()
		.join(", ");
	let mut sql = format!(
		"SET LOCAL lock_timeout = '500ms';\nLOCK TABLE {tables} IN SHARE ROW EXCLUSIVE MODE;\n"
	);
	// `months` selects (budget, month) pairs. A budget being deleted takes
	// its rows with it and needs no note.
	let note = |months: &str| {
		format!(
			"INSERT INTO public.budget_month_change (id, budget_id, tx, month, noted_at)
        SELECT gen_random_uuid(), m.budget_id, pg_current_xact_id()::text::bigint, m.month, clock_timestamp()
        FROM (SELECT DISTINCT s.budget_id, s.month FROM ({months}) s(budget_id, month)) m
        WHERE EXISTS (SELECT 1 FROM public.entity e WHERE e.id = m.budget_id)
        ON CONFLICT (budget_id, tx, month) DO NOTHING;"
		)
	};
	let own = |rows: &str| format!("SELECT r.entity_id, {} FROM {rows} r", month_of("r.date"));
	// The months of the transactions `keys` selects.
	let of = |keys: &str| {
		format!(
			"SELECT t.entity_id, {} FROM (SELECT DISTINCT k.id FROM ({keys}) k(id)) k
        CROSS JOIN LATERAL (SELECT entity_id, date FROM public.\"transaction\" WHERE id = k.id OFFSET 0) t",
			month_of("t.date")
		)
	};
	let allocated = |rows: &str| format!("SELECT entity_id, month FROM {rows}");
	let both = |keys: &dyn Fn(&str) -> String| format!("{} UNION ALL {}", keys("old_rows"), keys("new_rows"));

	// Both legs of a transfer leave or join a budget's unassigned flows
	// together, so a transaction that moves to another account also touches
	// its other leg's month.
	let transaction_update = note(&format!(
		"WITH changed AS (
            SELECT n.id, o.entity_id AS old_entity, o.date AS old_date, n.entity_id AS new_entity, n.date AS new_date,
                (o.entity_id, o.account_id) IS DISTINCT FROM (n.entity_id, n.account_id) AS moved
            FROM old_rows o JOIN new_rows n ON n.id = o.id
            WHERE (o.entity_id, o.account_id, o.date, o.kind, o.base_amount_minor)
                IS DISTINCT FROM (n.entity_id, n.account_id, n.date, n.kind, n.base_amount_minor)
        ), peers AS (
            SELECT f.to_transaction_id AS id FROM changed c JOIN public.transfer f ON f.from_transaction_id = c.id WHERE c.moved
            UNION
            SELECT f.from_transaction_id FROM changed c JOIN public.transfer f ON f.to_transaction_id = c.id WHERE c.moved
        )
        SELECT old_entity, {old} FROM changed
        UNION ALL SELECT new_entity, {new} FROM changed
        UNION ALL SELECT p.entity_id, {peer} FROM peers JOIN public.\"transaction\" p ON p.id = peers.id",
		old = month_of("old_date"),
		new = month_of("new_date"),
		peer = month_of("p.date"),
	));
	let lines = |rows: &str| of(&format!("SELECT transaction_id FROM {rows}"));
	let line_update = note(&of(
		"SELECT unnest(ARRAY[o.transaction_id, n.transaction_id]) FROM old_rows o JOIN new_rows n ON n.id = o.id
            WHERE (o.transaction_id, o.envelope_id, o.base_amount_minor)
                IS DISTINCT FROM (n.transaction_id, n.envelope_id, n.base_amount_minor)",
	));
	let legs = |rows: &str| of(&format!("SELECT unnest(ARRAY[from_transaction_id, to_transaction_id]) FROM {rows}"));
	// Whether an account is on budget, and whose it is, decides which of its
	// transactions count in every month.
	let account_update = note(&format!(
		"WITH changed AS (
            SELECT n.id, o.entity_id AS old_entity, n.entity_id AS new_entity
            FROM old_rows o JOIN new_rows n ON n.id = o.id
            WHERE (o.entity_id, o.on_budget) IS DISTINCT FROM (n.entity_id, n.on_budget)
        )
        SELECT unnest(ARRAY[old_entity, new_entity]), {EVERY_MONTH} FROM changed
        UNION ALL SELECT t.entity_id, {EVERY_MONTH} FROM changed c JOIN public.\"transaction\" t ON t.account_id = c.id"
	));
	for (name, table) in FUNCTIONS {
		let (insert, update, delete) = match table {
			"transaction" => (Some(note(&own("new_rows"))), transaction_update.clone(), Some(note(&own("old_rows")))),
			"monthly_allocation" => (
				Some(note(&allocated("new_rows"))),
				note(&both(&allocated)),
				Some(note(&allocated("old_rows"))),
			),
			"transaction_line" => (Some(note(&lines("new_rows"))), line_update.clone(), Some(note(&lines("old_rows")))),
			"transfer" => (Some(note(&legs("new_rows"))), note(&both(&legs)), Some(note(&legs("old_rows")))),
			// A new account has no transactions, and a deleted one's leave
			// through their own trigger.
			_ => (None, account_update.clone(), None),
		};
		let mut body = String::new();
		let mut triggers = vec![("update", "OLD TABLE AS old_rows NEW TABLE AS new_rows")];
		if let (Some(insert), Some(delete)) = (&insert, &delete) {
			write!(
				body,
				"IF TG_OP = 'INSERT' THEN
        {insert}
    ELSIF TG_OP = 'DELETE' THEN
        {delete}
    ELSE
        {update}
    END IF;"
			)
			.unwrap();
			triggers.push(("insert", "NEW TABLE AS new_rows"));
			triggers.push(("delete", "OLD TABLE AS old_rows"));
		} else {
			body.push_str(&update);
		}
		writeln!(
			sql,
			"
CREATE FUNCTION public.{name}() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public AS $$
BEGIN
    {body}
    RETURN NULL;
END;
$$;"
		)
		.unwrap();
		for (op, tables) in triggers {
			writeln!(
				sql,
				"CREATE TRIGGER budget_month_note_{op} AFTER {upper} ON public.\"{table}\"
    REFERENCING {tables} FOR EACH STATEMENT EXECUTE FUNCTION public.{name}();",
				upper = op.to_uppercase(),
			)
			.unwrap();
		}
	}
	sql
}

/// Removes everything [`postgres_month_triggers`] creates.
pub fn postgres_month_triggers_down() -> String {
	FUNCTIONS
		.iter()
		.map(|(name, _)| format!("DROP FUNCTION public.{name}() CASCADE;\n"))
		.collect()
}

/// Removes notes older than [`NOTES_KEPT`] and returns how many. Does
/// nothing on SQLite.
pub async fn forget_month_changes(db: &impl Connection) -> Result<u64, DbError> {
	if db.dialect() != Dialect::Postgres {
		return Ok(0);
	}
	db.execute(Statement {
		sql: format!(
			"DELETE FROM budget_month_change WHERE noted_at < clock_timestamp() - interval '{} seconds'",
			NOTES_KEPT.as_secs()
		),
		args: vec![],
	})
	.await
}

#[cfg(test)]
mod tests;
