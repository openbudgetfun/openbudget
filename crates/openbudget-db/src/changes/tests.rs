use std::collections::BTreeMap;
use std::collections::BTreeSet;

use leptoskit_db::Read;
use leptoskit_db::Value;
use serde_json::Value as Json;

use super::*;

/// The typed schema's public tables: name → (columns, [(column, referenced table)]).
fn typed_tables() -> BTreeMap<String, (BTreeSet<String>, Vec<(String, String)>)> {
	let schema = leptoskit_db::schema(Dialect::Sqlite).unwrap().without_rename_hints();
	let schema = serde_json::to_value(&schema).unwrap();
	let mut tables = BTreeMap::new();
	for table in schema["tables"].as_array().unwrap() {
		if !table["name"]["namespace"].is_null() {
			continue;
		}
		let columns = table["columns"]
			.as_array()
			.unwrap()
			.iter()
			.map(|column| column["name"].as_str().unwrap().to_owned())
			.collect();
		let keys = table["foreign_keys"]
			.as_array()
			.map(Vec::as_slice)
			.unwrap_or_default()
			.iter()
			.filter(|key| key["references"]["namespace"].is_null())
			.map(|key: &Json| {
				(
					key["columns"][0].as_str().unwrap().to_owned(),
					key["references"]["name"].as_str().unwrap().to_owned(),
				)
			})
			.collect();
		tables.insert(
			table["name"]["name"].as_str().unwrap().to_owned(),
			(columns, keys),
		);
	}
	tables
}

/// Tables holding a budget's data: the budget, every table with an
/// `entity_id`, and every table with a foreign key into one of those.
fn budget_tables() -> BTreeSet<String> {
	let tables = typed_tables();
	let mut found: BTreeSet<String> = tables
		.iter()
		.filter(|(name, (columns, _))| *name == "entity" || columns.contains("entity_id"))
		.map(|(name, _)| name.clone())
		.collect();
	loop {
		let more: Vec<String> = tables
			.iter()
			.filter(|(name, (_, keys))| {
				!found.contains(*name) && keys.iter().any(|(_, parent)| found.contains(parent))
			})
			.map(|(name, _)| name.clone())
			.collect();
		if more.is_empty() {
			return found;
		}
		found.extend(more);
	}
}

#[test]
fn every_budget_table_notes_its_changes_or_says_why_not() {
	let tables = typed_tables();
	let noted: BTreeSet<&str> = sources().map(|(_, table, ..)| table).collect();
	let exempt: BTreeSet<&str> = EXEMPT.iter().map(|(table, _)| *table).collect();
	for table in budget_tables() {
		assert!(
			noted.contains(table.as_str()) || exempt.contains(table.as_str()),
			"{table} belongs to a budget: add it to DIRECT or CHILDREN in changes.rs, or to EXEMPT with the reason"
		);
		assert!(
			!(noted.contains(table.as_str()) && exempt.contains(table.as_str())),
			"{table} is both noted and exempt"
		);
	}
	for table in exempt {
		assert!(tables.contains_key(table), "{table} is exempt but no longer exists");
	}
	for (area, table, parent, key) in sources() {
		assert!(AREAS.contains(&area));
		let (columns, keys) = &tables[table];
		assert!(columns.contains(key), "{table}.{key} does not exist");
		if !parent.is_empty() {
			assert!(
				keys.contains(&(key.to_owned(), parent.to_owned())),
				"{table}.{key} does not reference {parent}"
			);
			assert!(
				tables[parent].0.contains("entity_id"),
				"{parent} has no entity_id to resolve {table}"
			);
		}
	}
	// Coverage on this schema, so a reviewer sees what moved.
	assert_eq!(noted.len(), 48);
	assert_eq!(sources().count(), 49);
}

fn every_trigger() -> BTreeSet<(String, String, String)> {
	sources()
		.flat_map(|(_, table, _, key)| {
			["insert", "update", "delete"]
				.map(|op| (table.to_owned(), key.to_owned(), op.to_owned()))
		})
		.collect()
}

#[test]
fn both_databases_note_the_same_tables_and_operations() {
	let postgres = postgres_triggers() + &postgres_triggers_added();
	let sqlite = sqlite_triggers();
	for (table, key, op) in every_trigger() {
		let upper = op.to_uppercase();
		assert!(postgres.contains(&format!(
			"CREATE TRIGGER budget_note_{key}_{op} AFTER {upper} ON public.\"{table}\""
		)));
		assert!(postgres.contains(&format!("EXECUTE FUNCTION public.budget_note_{table}_{key}();")));
		assert!(sqlite.contains(&format!(
			"CREATE TRIGGER IF NOT EXISTS budget_note_{table}_{key}_{op}\n\t\t\t\tAFTER {upper} ON \"{table}\""
		)));
	}
	assert_eq!(postgres.matches("CREATE TRIGGER").count(), every_trigger().len());
	assert_eq!(postgres.matches("CREATE FUNCTION").count(), sources().count());
	assert_eq!(sqlite.matches("CREATE TRIGGER").count(), every_trigger().len() + 1);
	assert_eq!(every_trigger().len(), 147);
}

/// A table noted since then gets its triggers from the migration that
/// creates it, which also takes them away.
#[cfg(feature = "postgres")]
#[test]
fn an_added_table_brings_its_triggers_with_it() {
	let migration = crate::MIGRATIONS
		.iter()
		.find(|m| m.name.ends_with("_tax_countries"))
		.unwrap();
	assert!(
		migration.sql.contains(postgres_triggers_added().trim()),
		"paste changes::postgres_triggers_added() into the tax_countries migration"
	);
	let down = std::fs::read_to_string(
		std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../migrations")
			.join(migration.name.as_ref() as &str)
			.join("down.sql"),
	)
	.unwrap();
	assert!(down.contains("DROP TABLE \"tax_country\";"));
	assert!(down.contains("DROP FUNCTION public.budget_note_tax_country_entity_id();"));
}

#[cfg(feature = "postgres")]
#[test]
fn the_migration_adds_and_removes_every_trigger() {
	let migration = crate::MIGRATIONS
		.iter()
		.find(|m| m.name.ends_with("_budget_revisions"))
		.unwrap();
	assert!(
		migration.sql.contains(&postgres_triggers()),
		"paste changes::postgres_triggers() into the budget_revisions migration"
	);
	let down = std::fs::read_to_string(
		std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../migrations")
			.join(migration.name.as_ref() as &str)
			.join("down.sql"),
	)
	.unwrap();
	assert!(down.contains(&postgres_triggers_down()));
	assert!(down.contains("DROP TABLE \"budget_change\", \"budget_revision\";"));
}

async fn names(db: &leptoskit_db::Db) -> BTreeSet<String> {
	db.fetch(Statement {
		sql: "SELECT name FROM sqlite_master WHERE type = 'trigger' AND name LIKE 'budget_note_%'".into(),
		args: vec![],
	})
	.await
	.unwrap()
	.into_iter()
	.map(|row| match &row[0] {
		Value::Text(name) => name.clone(),
		other => panic!("{other:?}"),
	})
	.collect()
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn sqlite_creates_every_trigger_once_and_counts_each_area() {
	let db = crate::open_in_memory().await.unwrap();
	crate::ensure_schema(&db).await.unwrap();
	let created = names(&db).await;
	assert_eq!(created.len(), every_trigger().len() + 1);
	for (table, key, op) in every_trigger() {
		assert!(created.contains(&format!("budget_note_{table}_{key}_{op}")));
	}
	assert_eq!(fold_budget_changes(&db).await.unwrap(), 0);
	let read = waiting_counts("budget_id = NULL");
	assert!(db.fetch(Statement { sql: read, args: vec![] }).await.unwrap().is_empty());
}

/// The migration takes every noted table's lock first, in one statement and
/// name order, and waits less than PostgreSQL's one-second deadlock check.
#[test]
fn the_trigger_migration_locks_every_table_up_front_with_a_short_wait() {
	let sql = postgres_triggers();
	let mut lines = sql.lines();
	assert_eq!(lines.next(), Some("SET LOCAL lock_timeout = '500ms';"));
	let lock = lines.next().unwrap();
	let tables = noted_tables();
	assert_eq!(tables.len(), 47);
	let listed = tables.iter().map(|t| format!("public.\"{t}\"")).collect::<Vec<_>>().join(", ");
	assert_eq!(lock, format!("LOCK TABLE {listed} IN SHARE ROW EXCLUSIVE MODE;"));
	assert!(!sql[sql.find("CREATE FUNCTION").unwrap()..].contains("LOCK TABLE"));
}
