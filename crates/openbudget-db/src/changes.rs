//! Commit-visible change counters per budget and area, shared by every
//! server instance.
//!
//! A database trigger on every budget table notes each write in the writing
//! transaction, so no writer can forget to. Readers compare the counters with
//! the ones they last saw; the values themselves mean nothing.
//!
//! PostgreSQL writers never touch a shared row. Each transaction appends one
//! `budget_change` row per budget it wrote, with a bit per area, from
//! statement-level triggers. Two writers in one budget therefore never wait
//! for each other or fail a serializable check because of the counters, and
//! a bulk insert costs one trigger call per statement, not per row. A job
//! ([`fold_budget_changes`]) moves committed notes into `budget_revision`;
//! a reader adds both, so the sum never goes backwards.
//!
//! SQLite runs one writer at a time, so its row triggers add to
//! `budget_revision` directly and `budget_change` stays empty.

use leptoskit_db::Connection;
use leptoskit_db::DbError;
use leptoskit_db::Dialect;
use leptoskit_db::Id;
use leptoskit_db::Statement;
use leptoskit_db::table;

/// Folded counters, one row per budget that has changed, keyed by the
/// budget's UUID. A budget without a row reads as zero.
#[table(name = "budget_revision")]
#[derive(Clone)]
pub struct BudgetRevision {
	pub id: Id<Self>,
	#[db(default = 0)]
	pub budget: i64,
	#[db(default = 0)]
	pub accounts: i64,
	#[db(default = 0)]
	pub register: i64,
	#[db(default = 0)]
	pub plan: i64,
	#[db(default = 0)]
	pub books: i64,
	#[db(default = 0)]
	pub members: i64,
	#[db(default = 0)]
	pub recurring: i64,
	#[db(default = 0)]
	pub tax: i64,
	#[db(default = 0)]
	pub planning: i64,
	#[db(default = 0)]
	pub proposals: i64,
}

/// One transaction's writes to one budget on PostgreSQL, waiting to be folded
/// into budget_revision. Bit n of areas is set when area n changed. No foreign
/// key, so writers never lock the budget row for it.
#[table(name = "budget_change", unique(budget_id, tx))]
#[derive(Clone)]
pub struct BudgetChange {
	pub id: Id<Self>,
	pub budget_id: uuid::Uuid,
	pub tx: i64,
	pub areas: i64,
}

/// Counter names in bit order. The wire, both tables and the read use them.
pub const AREAS: [&str; 10] = [
	"budget",
	"accounts",
	"register",
	"plan",
	"books",
	"members",
	"recurring",
	"tax",
	"planning",
	"proposals",
];

/// (area, tables with an `entity_id`). The budget itself uses its primary key.
const DIRECT: &[(&str, &str)] = &[
	("budget", "entity"),
	("accounts", "account plaid_connection wallet"),
	("register", "transaction payee transaction_rule"),
	(
		"plan",
		"budget_template category envelope envelope_goal monthly_allocation",
	),
	(
		"books",
		"contact data_import data_import_link document_link invoice invoice_profile journal ledger_account ledger_period_lock receipt_attachment",
	),
	("members", "entity_member entity_invite"),
	("recurring", "recurring_transaction"),
	("tax", "tax_profile"),
	(
		"planning",
		"imagined_scenario life_goal life_preference notice project_draft purchase_decision purchase_reference spending_cut_target",
	),
	("proposals", "agent_proposal"),
];

/// As [`DIRECT`], for tables added since the `budget_revisions` migration
/// shipped. Each one's own migration carries its trigger.
const ADDED: &[(&str, &str)] = &[("tax", "tax_country")];

/// (area, child, parent, foreign key). When the parent is deleted its own
/// trigger covers the cascade, even though the child no longer resolves it.
const CHILDREN: &[(&str, &str, &str, &str)] = &[
	("accounts", "account_valuation", "account", "account_id"),
	("accounts", "wallet_holding", "wallet", "wallet_id"),
	("accounts", "wallet_network_state", "wallet", "wallet_id"),
	("accounts", "wallet_transaction", "wallet", "wallet_id"),
	(
		"register",
		"transaction_line",
		"transaction",
		"transaction_id",
	),
	("register", "transfer", "transaction", "from_transaction_id"),
	("register", "transfer", "transaction", "to_transaction_id"),
	(
		"plan",
		"budget_template_line",
		"budget_template",
		"template_id",
	),
	("books", "invoice_delivery", "invoice", "invoice_id"),
	("books", "invoice_line", "invoice", "invoice_id"),
	("books", "invoice_payment", "invoice", "invoice_id"),
	("books", "journal_line", "journal", "journal_id"),
	("books", "data_import_blob", "data_import", "data_import_id"),
];

/// Tables that belong to a budget but advance no counter, and why. A test
/// fails when a budget table is in neither list.
pub const EXEMPT: &[(&str, &str)] = &[
	(
		"agent_conversation",
		"private to its author even when a budget supplies its context",
	),
	("agent_message", "part of a private conversation"),
	(
		"agent_view",
		"a rendered answer private to the person who asked for it",
	),
	(
		"audit_event",
		"written beside a write another table already notes",
	),
	(
		"bank_entry",
		"what the bank said; the register rows made from it are noted by their own table",
	),
	(
		"bank_feed",
		"written beside its account or its connection, which are noted by their own tables",
	),
	("budget_change", "the notes themselves"),
	("budget_month_change", "the notes of which months moved"),
	("budget_revision", "the counters themselves"),
	("dashboard", "private to the person who arranged it"),
	(
		"monzo_connection",
		"changes on every read; the accounts and entries it brings are noted by their own tables",
	),
	("notification", "what one person was told, which changes nothing in the budget"),
	("over_budget_look", "how the plan looked to a job; the plan's own tables note what moves it"),
	(
		"simplefin_connection",
		"changes on every read; the accounts and entries it brings are noted by their own tables",
	),
	("widget", "private to the person who keeps it, and it holds no figures"),
	("widget_edit", "a question to one person; what they confirm is noted by the table it changes"),
	("widget_revision", "how a private widget was before a change"),
];

/// Every (area, table, parent, key). An empty parent means `key` is the
/// budget's id.
pub fn sources() -> impl Iterator<Item = Source> {
	shipped().chain(added())
}

/// (area, table, parent, key) of one noted table.
type Source = (&'static str, &'static str, &'static str, &'static str);

/// The sources whose triggers came with the `budget_revisions` migration.
fn shipped() -> impl Iterator<Item = Source> {
	direct(DIRECT).chain(CHILDREN.iter().copied())
}

/// The sources added since.
fn added() -> impl Iterator<Item = Source> {
	direct(ADDED)
}

fn direct(tables: &'static [(&'static str, &'static str)]) -> impl Iterator<Item = Source> {
	tables
		.iter()
		.flat_map(|&(area, tables)| {
			tables.split_whitespace().map(move |table| {
				(
					area,
					table,
					"",
					if table == "entity" { "id" } else { "entity_id" },
				)
			})
		})
}

fn bit(area: &str) -> i64 {
	let index = AREAS.iter().position(|name| *name == area);
	1 << index.expect("every source names a known area")
}

/// Every table the `budget_revisions` migration notes, once, in name order:
/// the order it locks them in.
pub fn noted_tables() -> Vec<&'static str> {
	let mut tables: Vec<_> = shipped().map(|(_, table, _, _)| table).collect();
	tables.sort_unstable();
	tables.dedup();
	tables
}

/// The PostgreSQL functions and triggers, exactly as the migration that adds
/// them must contain them. Each function's statements are planned once per
/// session, which a shared dynamic-SQL function could not offer.
///
/// Creating a trigger blocks writes to its table until the migration
/// commits. So the migration first takes every table's lock in one
/// statement, in [`noted_tables`] order, and gives up after half a second:
/// shorter than PostgreSQL's one-second deadlock check, so a running write
/// never waits long and is never the one cancelled. Startup then tries the
/// migration again (`ensure_schema`).
pub fn postgres_triggers() -> String {
	let tables = noted_tables()
		.iter()
		.map(|table| format!("public.\"{table}\""))
		.collect::<Vec<_>>()
		.join(", ");
	let mut sql = format!(
		"SET LOCAL lock_timeout = '500ms';\nLOCK TABLE {tables} IN SHARE ROW EXCLUSIVE MODE;\n"
	);
	sql.push_str(&postgres_triggers_on(shipped()));
	sql
}

/// The functions and triggers of the tables added since, exactly as their
/// own migrations must contain them. A new table is empty, so it needs no
/// lock first.
pub fn postgres_triggers_added() -> String {
	postgres_triggers_on(added())
}

fn postgres_triggers_on(sources: impl Iterator<Item = Source>) -> String {
	use std::fmt::Write;
	let mut sql = String::new();
	for (area, table, parent, key) in sources {
		let name = format!("budget_note_{table}_{key}");
		// A child row's budget is its parent's: one primary-key lookup per
		// distinct parent. OFFSET 0 keeps PostgreSQL from turning the lookups
		// into a join over the whole parent table.
		let budgets = |rows: &str| {
			if parent.is_empty() && rows == "old_rows" {
				// A row deleted along with its budget notes nothing: the
				// budget's own trigger has removed its notes, and cascades
				// run after it.
				format!(
					"SELECT DISTINCT c.{key} AS id FROM {rows} c
            WHERE EXISTS (SELECT 1 FROM public.entity e WHERE e.id = c.{key})"
				)
			} else if parent.is_empty() {
				format!("SELECT DISTINCT c.{key} AS id FROM {rows} c")
			} else {
				format!(
					"SELECT DISTINCT p.entity_id AS id FROM (SELECT DISTINCT c.{key} AS k FROM {rows} c) c
            CROSS JOIN LATERAL (SELECT entity_id FROM public.\"{parent}\" WHERE id = c.k OFFSET 0) p"
				)
			}
		};
		let note = |rows: &str| {
			format!(
				"INSERT INTO public.budget_change (id, budget_id, tx, areas)
        SELECT gen_random_uuid(), b.id, pg_current_xact_id()::text::bigint, {bit}
        FROM ({budgets}) b WHERE b.id IS NOT NULL
        ON CONFLICT (budget_id, tx) DO UPDATE SET areas = budget_change.areas | EXCLUDED.areas
        WHERE budget_change.areas & EXCLUDED.areas <> EXCLUDED.areas;",
				bit = bit(area),
				budgets = budgets(rows),
			)
		};
		// A deleted budget takes its notes and counters with it; the rows
		// its delete cascades to note nothing (see `budgets`). Notes a
		// running fold is removing are skipped rather than waited for: the
		// fold waits for this delete instead.
		let delete = if table == "entity" {
			"DELETE FROM public.budget_change WHERE id IN (
            SELECT id FROM public.budget_change WHERE budget_id IN (SELECT id FROM old_rows)
            FOR UPDATE SKIP LOCKED);
        DELETE FROM public.budget_revision WHERE id IN (SELECT id FROM old_rows);"
				.to_owned()
		} else {
			note("old_rows")
		};
		writeln!(
			sql,
			"
CREATE FUNCTION public.{name}() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        {insert}
    ELSIF TG_OP = 'DELETE' THEN
        {delete}
    ELSE
        {update}
    END IF;
    RETURN NULL;
END;
$$;",
			insert = note("new_rows"),
			update = note(&format!(
				"(SELECT {key} FROM old_rows UNION ALL SELECT {key} FROM new_rows)"
			)),
		)
		.unwrap();
		for (op, tables) in [
			("insert", "NEW TABLE AS new_rows"),
			("update", "OLD TABLE AS old_rows NEW TABLE AS new_rows"),
			("delete", "OLD TABLE AS old_rows"),
		] {
			writeln!(
				sql,
				"CREATE TRIGGER budget_note_{key}_{op} AFTER {upper} ON public.\"{table}\"
    REFERENCING {tables} FOR EACH STATEMENT EXECUTE FUNCTION public.{name}();",
				upper = op.to_uppercase(),
			)
			.unwrap();
		}
	}
	sql
}

/// Removes everything [`postgres_triggers`] creates (dropping a function
/// drops its triggers).
pub fn postgres_triggers_down() -> String {
	shipped()
		.map(|(_, table, _, key)| format!("DROP FUNCTION public.budget_note_{table}_{key}() CASCADE;\n"))
		.collect()
}

/// The SQLite triggers, created on every start like the rest of its schema.
/// SQLite writes one at a time, so each row adds to the counters directly.
pub(super) fn sqlite_triggers() -> String {
	use std::fmt::Write;
	let mut sql = String::from(
		"CREATE TRIGGER IF NOT EXISTS budget_note_remove AFTER DELETE ON entity
		BEGIN DELETE FROM budget_revision WHERE id = OLD.id; END;\n",
	);
	for (area, table, parent, key) in sources() {
		// The budget a row belongs to. A written row's foreign key already
		// says its budget exists; a deleted row's budget may be going in the
		// same cascade, so that one is looked up.
		let written = |row: &str| {
			if parent.is_empty() {
				format!("SELECT {row}.{key} AS id WHERE {row}.{key} IS NOT NULL")
			} else {
				format!("SELECT entity_id AS id FROM \"{parent}\" WHERE id = {row}.{key}")
			}
		};
		let add = |budgets: &str| {
			format!(
				r#"INSERT INTO budget_revision (id, "{area}") SELECT id, 1 FROM ({budgets}) WHERE true
				ON CONFLICT (id) DO UPDATE SET "{area}" = "{area}" + 1;"#
			)
		};
		let deleted = if parent.is_empty() {
			format!("SELECT id FROM entity WHERE id = OLD.{key}")
		} else {
			format!(
				"SELECT id FROM entity WHERE id = (SELECT entity_id FROM \"{parent}\" WHERE id = OLD.{key})"
			)
		};
		// A row moved to another budget changes both.
		let moved = format!(
			"SELECT id FROM ({old}) WHERE id IS NOT (SELECT id FROM ({new}))",
			old = written("OLD"),
			new = written("NEW"),
		);
		for (op, body) in [
			("INSERT", add(&written("NEW"))),
			("UPDATE", format!("{}\n\t\t\t\t{}", add(&written("NEW")), add(&moved))),
			("DELETE", add(&deleted)),
		] {
			writeln!(
				sql,
				r#"CREATE TRIGGER IF NOT EXISTS budget_note_{table}_{key}_{lower}
				AFTER {op} ON "{table}" BEGIN
				{body}
			END;"#,
				lower = op.to_lowercase(),
			)
			.unwrap();
		}
	}
	sql
}

/// The counters for one budget: folded counts plus notes still waiting, in
/// [`AREAS`] order. Used inside the access check's statement.
pub fn counter_columns() -> String {
	AREAS
		.iter()
		.map(|area| format!("COALESCE(r.\"{area}\", 0) + COALESCE(c.\"{area}\", 0)"))
		.collect::<Vec<_>>()
		.join(", ")
}

/// The waiting notes that match `budgets`, a condition on `budget_id`: one
/// row per budget, one column per area.
pub fn waiting_counts(budgets: &str) -> String {
	let sums = AREAS
		.iter()
		.enumerate()
		.map(|(n, area)| format!("CAST(SUM((areas >> {n}) & 1) AS BIGINT) AS \"{area}\""))
		.collect::<Vec<_>>()
		.join(", ");
	format!("SELECT budget_id, {sums} FROM budget_change WHERE {budgets} GROUP BY budget_id")
}

/// Most notes one statement folds, so one run's transaction stays short.
const FOLD_BATCH: i64 = 5_000;

/// Moves committed notes into `budget_revision`, at most [`FOLD_BATCH`] per
/// call, and returns how many it moved. Each note leaves the log and adds to
/// the counters in one statement, so a reader sees it either way. Notes for
/// a deleted budget are dropped, and so are folded counters for one. Each
/// budget it adds to is held against deletion until it commits, and a
/// budget being deleted is waited for, so no counter outlives its budget.
/// Runs one instance at a time (the job runner's lock); on SQLite it does
/// nothing.
pub async fn fold_budget_changes(db: &impl Connection) -> Result<u64, DbError> {
	if db.dialect() != Dialect::Postgres {
		return Ok(0);
	}
	let sums = AREAS
		.iter()
		.enumerate()
		.map(|(n, area)| format!("SUM((areas >> {n}) & 1) AS \"{area}\""))
		.collect::<Vec<_>>()
		.join(", ");
	let columns = AREAS.map(|area| format!("\"{area}\"")).join(", ");
	let picked = AREAS.map(|area| format!("s.\"{area}\"")).join(", ");
	let add = AREAS
		.map(|area| format!("\"{area}\" = budget_revision.\"{area}\" + EXCLUDED.\"{area}\""))
		.join(", ");
	let rows = db
		.fetch(Statement {
			sql: format!(
				"WITH gone AS (
					DELETE FROM budget_change WHERE id IN (SELECT id FROM budget_change LIMIT {FOLD_BATCH})
					RETURNING budget_id, areas
				), sums AS (
					SELECT budget_id, {sums} FROM gone GROUP BY budget_id
				), added AS (
					INSERT INTO budget_revision (id, {columns})
					SELECT s.budget_id, {picked} FROM sums s JOIN entity e ON e.id = s.budget_id
					FOR KEY SHARE OF e
					ON CONFLICT (id) DO UPDATE SET {add}
				)
				SELECT count(*) FROM gone"
			),
			args: vec![],
		})
		.await?;
	let moved = match rows.first().and_then(|row| row.first()) {
		Some(leptoskit_db::Value::Int(count)) => u64::try_from(*count).unwrap_or(0),
		_ => 0,
	};
	db.execute(Statement {
		sql: "DELETE FROM budget_revision r WHERE NOT EXISTS (SELECT 1 FROM entity e WHERE e.id = r.id)"
			.into(),
		args: vec![],
	})
	.await?;
	Ok(moved)
}

#[cfg(test)]
mod tests;
