//! The migration that makes where a budget pays tax an answer, run forward
//! over an earlier release's rows, back, and forward again.

use leptoskit_db::Db;
use openbudget_db::Connection;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;

const NAME: &str = "_tax_countries";

fn sql(sql: &str) -> Statement {
	Statement { sql: sql.into(), args: vec![] }
}

/// Every budget by name: its country, whether it has said, the countries it
/// pays tax in, and its profiles with the country each is for.
async fn state(db: &Db) -> Vec<String> {
	db.fetch(sql(
		"SELECT concat_ws(' ', e.name, e.country_code, e.tax_country_known,
			(SELECT string_agg(c.country_code, ',') FROM tax_country c WHERE c.entity_id = e.id),
			(SELECT string_agg(p.country_code || '=' || p.profile_json, ',' ORDER BY p.country_code)
				FROM tax_profile p WHERE p.entity_id = e.id))
		FROM entity e ORDER BY e.name",
	))
	.await
	.unwrap()
	.into_iter()
	.map(|row| match &row[0] {
		Sql::Text(text) => text.clone(),
		other => panic!("{other:?}"),
	})
	.collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn the_migration_carries_saved_profiles_over_and_can_be_undone() {
	let folder = std::env::var("HISTORY_SOCKET").unwrap().replace('/', "%2F");
	let name = format!("{}_tax", std::env::var("HISTORY_DB").unwrap());
	let url = |db: &str| format!("postgres://synthetic@{folder}:5432/{db}?sslmode=disable");
	let admin = Db::connect(&url("postgres")).await.unwrap();
	admin.execute(sql(&format!("CREATE DATABASE {name}"))).await.unwrap();
	let db = Db::connect(&url(&name)).await.unwrap();
	let migrations = openbudget_db::MIGRATIONS;
	let at = migrations.iter().position(|m| m.name.ends_with(NAME)).expect("tax countries migration");
	db.migrate(&migrations[..at]).await.unwrap();

	// The reported budget, one that saved a profile, and one with neither.
	let owner = "00000000-0000-0000-0000-000000000001";
	db.run_script(&format!(
		"INSERT INTO auth.accounts (id, created_at) VALUES ('{owner}', now());
		INSERT INTO entity (id, owner_id, name, kind, country_code, base_currency_code, time_zone,
			fiscal_year_end_month, fiscal_year_end_day, created_at, updated_at)
		SELECT gen_random_uuid(), '{owner}', b.name, 'individual', b.country, 'GBP', 'Europe/London', 4, 5, now(), now()
		FROM (VALUES ('Answered', 'GB'), ('Guessed', 'US'), ('Kenyan', 'KE')) b(name, country);
		INSERT INTO tax_profile (id, entity_id, profile_json, created_at, updated_at)
		SELECT gen_random_uuid(), id, 'kept', now(), now() FROM entity WHERE name = 'Answered';"
	))
	.await
	.unwrap();

	let carried = ["Answered GB t GB GB=kept", "Guessed US f", "Kenyan KE f"];
	db.migrate(migrations).await.unwrap();
	assert_eq!(state(&db).await, carried);

	// Answers only this release can hold.
	db.run_script(
		"UPDATE entity SET country_code = 'GB', tax_country_known = true WHERE name = 'Guessed';
		INSERT INTO tax_country (id, entity_id, country_code, basis, created_at, updated_at)
		SELECT gen_random_uuid(), e.id, c.code, 'resident', now(), now()
		FROM entity e, (VALUES ('GB'), ('US')) c(code) WHERE e.name = 'Guessed';
		INSERT INTO tax_profile (id, entity_id, country_code, profile_json, created_at, updated_at)
		SELECT gen_random_uuid(), id, 'US', 'american', now(), now() FROM entity WHERE name = 'Answered';",
	)
	.await
	.unwrap();

	// Undone: each budget keeps its own country and that country's profile.
	let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../migrations").join(migrations[at].name.as_ref() as &str);
	db.run_script(&std::fs::read_to_string(folder.join("down.sql")).unwrap()).await.unwrap();
	db.run_script(&format!("DELETE FROM _leptoskit_migrations WHERE name LIKE '%{NAME}'")).await.unwrap();
	let left = db
		.fetch(sql(
			"SELECT concat_ws(' ', e.name, e.country_code, p.profile_json)
			FROM entity e LEFT JOIN tax_profile p ON p.entity_id = e.id ORDER BY e.name",
		))
		.await
		.unwrap();
	let left: Vec<String> = left.into_iter().map(|row| format!("{:?}", row[0])).collect();
	assert_eq!(left, [r#"Text("Answered GB kept")"#, r#"Text("Guessed GB")"#, r#"Text("Kenyan KE")"#]);

	db.migrate(migrations).await.unwrap();
	assert_eq!(state(&db).await, ["Answered GB t GB GB=kept", "Guessed GB f", "Kenyan KE f"]);
	drop(db);
	admin.execute(sql(&format!("DROP DATABASE {name} WITH (FORCE)"))).await.unwrap();
}
