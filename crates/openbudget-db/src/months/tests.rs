use super::*;

#[test]
fn facts_are_forgotten_long_before_their_notes() {
	// The gap is the longest a transaction may stay open after its write.
	assert!(NOTES_KEPT - FACTS_KEPT >= Duration::from_secs(2 * 60 * 60));
}

#[test]
fn every_fact_source_notes_each_operation_that_can_move_a_month() {
	let sql = postgres_month_triggers();
	for (name, table) in FUNCTIONS {
		assert!(sql.contains(&format!("CREATE FUNCTION public.{name}() RETURNS trigger")));
		for op in ["insert", "update", "delete"] {
			let trigger = format!(
				"CREATE TRIGGER budget_month_note_{op} AFTER {} ON public.\"{table}\"",
				op.to_uppercase()
			);
			// An account's transactions are noted by their own triggers.
			assert_eq!(sql.contains(&trigger), table != "account" || op == "update", "{table} {op}");
		}
	}
	assert_eq!(sql.matches("CREATE TRIGGER").count(), 13);
	let mut lines = sql.lines();
	assert_eq!(lines.next(), Some("SET LOCAL lock_timeout = '500ms';"));
	assert_eq!(
		lines.next(),
		Some(
			"LOCK TABLE public.\"account\", public.\"monthly_allocation\", public.\"transaction\", \
			 public.\"transaction_line\", public.\"transfer\" IN SHARE ROW EXCLUSIVE MODE;"
		)
	);
}

#[cfg(feature = "postgres")]
#[test]
fn the_migration_adds_and_removes_every_month_trigger() {
	let migration = crate::MIGRATIONS
		.iter()
		.find(|m| m.name.ends_with("_budget_month_changes"))
		.unwrap();
	assert!(
		migration.sql.contains(&postgres_month_triggers()),
		"paste months::postgres_month_triggers() into the budget_month_changes migration"
	);
	let down = std::fs::read_to_string(
		std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../migrations")
			.join(migration.name.as_ref() as &str)
			.join("down.sql"),
	)
	.unwrap();
	assert!(down.contains(&postgres_month_triggers_down()));
	assert!(down.contains("DROP TABLE \"budget_month_change\";"));
}

#[test]
fn the_statements_number_their_arguments_in_order() {
	let (a, b) = (uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
	let changed = changed_months(&[(a, "1:2:"), (b, "3:4:")]);
	assert!(changed.sql.contains("(VALUES ($1::uuid, $2::text), ($3::uuid, $4::text)) k(id, seen)"));
	assert_eq!(changed.args.len(), 4);
	let counters = sqlite_fact_counters(&[a, b]);
	assert!(counters.sql.ends_with("WHERE id IN (?1, ?2)"));
}
