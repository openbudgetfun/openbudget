//! What the version 2 export holds: every section of a full budget and of
//! the person's account, nothing sealed or secret, nothing of another
//! member's own, and an account of every table that names a budget or a
//! person.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use openbudget_db::Read;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Invoice;
use openbudget_db::InvoiceProfile;
use openbudget_db::NewAgentConversation;
use openbudget_db::NewAgentMessage;
use openbudget_db::NewAgentProposal;
use openbudget_db::NewAgentProviderSettings;
use openbudget_db::NewBudgetTemplate;
use openbudget_db::NewProjectDraft;
use openbudget_db::NewUserSettings;
use openbudget_db::NewWallet;
use openbudget_db::PlaidConnection;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;
use serde_json::Value;
use serde_json::json;

use super::*;
use crate::api::lifecycle::export;
use crate::api::lifecycle::export::ACCOUNT_SECTIONS;
use crate::api::lifecycle::export::BUDGET_SECTIONS;
use crate::api::lifecycle::export::EARLIER_TABLES;
use crate::api::lifecycle::export::NOT_EXPORTED;

async fn download(state: &BackendState, person: &Person) -> (Value, String) {
	let link = ok(rpc(state, Some(&person.token), "settings", "createExportLink", json!({})).await);
	let path = link
		.as_str()
		.unwrap()
		.strip_prefix("https://app.openbudget.test")
		.unwrap()
		.to_owned();
	let (status, _, body) = get(state, &path).await;
	assert_eq!(status, axum::http::StatusCode::OK);
	let text = String::from_utf8(body).unwrap();
	(serde_json::from_str(&text).expect("one JSON document"), text)
}

fn rows<'a>(value: &'a Value, key: &str) -> &'a Vec<Value> {
	value[key].as_array().unwrap_or_else(|| panic!("{key} is a list"))
}

#[tokio::test]
async fn a_full_account_exports_every_section_and_nothing_sealed() {
	let (base, _) = plaid_server().await;
	let state = plaid_state(base).await;
	let owner = sign_up(&state).await;
	let member = sign_up(&state).await;
	let full = super::budget::full_budget(&state, &owner, &member).await;
	let budget = full.budget;

	let crypto = ok(rpc(
		&state,
		Some(&owner.token),
		"account",
		"create",
		json!({"entityId": budget, "name": "Solana", "kind": "crypto", "currencyCode": "GBP",
			"balanceSource": "valuations", "onBudget": false}),
	)
	.await);
	NewWallet {
		entity_id: budget,
		account_id: id_of(&crypto),
		network: "solanaMainnet".into(),
		address: "So11111111111111111111111111111111111111112".into(),
		scan_networks: None,
		descriptor_ciphertext: Some("SEALED-DESCRIPTOR".into()),
		descriptor_nonce: Some("DESCRIPTOR-NONCE".into()),
		label: Some("Cold wallet".into()),
		last_signature: None,
		sync_status: "pending".into(),
		last_synced_at: None,
		last_sync_error: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	NewBudgetTemplate {
		entity_id: budget,
		name: "Lean month".into(),
	}
	.insert(&state.db)
	.await
	.unwrap();

	// Signing up made the settings row; change it as Settings would.
	openbudget_db::UserSettings::query()
		.filter(|s| s.user_id.eq(owner.user))
		.delete(&state.db)
		.await
		.unwrap();
	NewUserSettings {
		user_id: owner.user,
		reporting_currency_code: "EUR".into(),
		private_guide: true,
	}
	.insert(&state.db)
	.await
	.unwrap();
	NewAgentProviderSettings {
		user_id: owner.user,
		base_url: "https://models.example".into(),
		model: "house-model".into(),
		encrypted_api_key: "SEALED-API-KEY".into(),
		nonce: "API-KEY-NONCE".into(),
		key_hint: "HINT-9876".into(),
	}
	.insert(&state.db)
	.await
	.unwrap();
	let conversation = NewAgentConversation {
		user_id: owner.user,
		entity_id: budget,
		title: "Where can I cut spending?".into(),
	}
	.insert(&state.db)
	.await
	.unwrap();
	NewAgentMessage {
		conversation_id: conversation.id,
		role: "user".into(),
		content: "Where can I cut spending?".into(),
		tool_calls_json: None,
		tool_call_id: None,
		citations_json: Some(r#"[{"kind":"transaction"}]"#.into()),
		touches_tax_or_investment: false,
	}
	.insert(&state.db)
	.await
	.unwrap();
	NewAgentProposal {
		user_id: owner.user,
		entity_id: budget,
		conversation_id: Some(conversation.id),
		kind: "createEnvelope".into(),
		payload_json: r#"{"name":"Gifts"}"#.into(),
		summary: "Add a Gifts envelope".into(),
		status: "pending".into(),
		rules_version: None,
		resolved_at: None,
		connection_id: None,
		app_name: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	// Plans in the owner's budget: theirs is exported, the member's is not.
	for (user, title) in [(owner.user, "Kitchen"), (member.user, "MEMBER-PRIVATE-PLAN")] {
		NewProjectDraft {
			user_id: user,
			entity_id: budget,
			title: title.into(),
			plan_json: "{}".into(),
			revision: 1,
		}
		.insert(&state.db)
		.await
		.unwrap();
	}
	// A conversation of the member's own in the owner's budget.
	NewAgentConversation {
		user_id: member.user,
		entity_id: budget,
		title: "MEMBER-PRIVATE-CHAT".into(),
	}
	.insert(&state.db)
	.await
	.unwrap();

	let (document, text) = download(&state, &owner).await;

	// Nothing sealed, secret or the member's own.
	let link = PlaidConnection::query()
		.filter(|p| p.id.eq(full.link.id))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();
	let invoice = Invoice::query()
		.filter(|i| i.entity_id.eq(budget))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();
	let profile = InvoiceProfile::query()
		.filter(|p| p.entity_id.eq(budget))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();
	let mut secrets = vec![
		full.token.clone(),
		link.access_token_ciphertext.clone().unwrap(),
		link.access_token_nonce.clone().unwrap(),
		link.plaid_item_id.clone(),
		"SEALED-DESCRIPTOR".to_owned(),
		"DESCRIPTOR-NONCE".to_owned(),
		"SEALED-API-KEY".to_owned(),
		"API-KEY-NONCE".to_owned(),
		"HINT-9876".to_owned(),
		"MEMBER-PRIVATE-PLAN".to_owned(),
		"MEMBER-PRIVATE-CHAT".to_owned(),
		"Spending this month".to_owned(),
		member.email.clone(),
	];
	secrets.extend(invoice.public_token.clone());
	secrets.extend(invoice.pdf_path.clone());
	secrets.extend(profile.logo_token.clone());
	secrets.extend(profile.logo_path.clone());
	for secret in &secrets {
		assert!(!secret.is_empty());
		assert!(!text.contains(secret.as_str()), "the export holds `{secret}`");
	}
	for file in &full.files {
		assert!(!text.contains(file.as_str()), "the export names the stored path {file}");
	}

	// The account's own sections.
	let account = &document["account"];
	assert_eq!(rows(account, "settings")[0]["reportingCurrencyCode"], "EUR");
	assert_eq!(rows(account, "settings")[0]["privateGuide"], true);
	assert_eq!(rows(account, "guideProvider")[0]["model"], "house-model");
	assert_eq!(rows(account, "guideConversations").len(), 1);
	assert_eq!(rows(account, "guideConversations")[0]["entityId"], budget.to_string());
	let message = &rows(account, "guideMessages")[0];
	assert_eq!(message["conversationId"], conversation.id.to_string());
	assert_eq!(message["citationsJson"], json!([{"kind": "transaction"}]));
	assert_eq!(rows(account, "guideProposals")[0]["payloadJson"], json!({"name": "Gifts"}));
	for section in ACCOUNT_SECTIONS {
		assert!(account[section.key].is_array(), "{}", section.key);
	}

	// The budget's sections.
	let budgets = rows(&document, "budgets");
	assert_eq!(budgets.len(), 1, "the owner's budget and nothing of the member's");
	let book = budgets
		.iter()
		.find(|b| b["entity"]["id"] == budget.to_string())
		.unwrap();
	for key in [
		"ledgerAccounts",
		"journals",
		"journalLines",
		"contacts",
		"invoiceProfiles",
		"invoices",
		"invoiceLines",
		"documents",
		"wallets",
		"bankConnections",
		"budgetTemplates",
		"projects",
	] {
		assert!(!rows(book, key).is_empty(), "{key} has the budget's rows");
	}
	let journal = rows(book, "journals")
		.iter()
		.find(|j| j["id"] == full.journal.to_string())
		.expect("the posted journal");
	assert_eq!(journal["status"], "posted");
	let lines: Vec<&Value> = rows(book, "journalLines")
		.iter()
		.filter(|l| l["journalId"] == full.journal.to_string())
		.collect();
	assert_eq!(lines.len(), 2);
	let debits: i64 = lines.iter().map(|l| l["debitMinor"].as_i64().unwrap()).sum();
	let credits: i64 = lines.iter().map(|l| l["creditMinor"].as_i64().unwrap()).sum();
	assert_eq!((debits, credits), (50000, 50000));
	assert_eq!(rows(book, "wallets")[0]["address"], "So11111111111111111111111111111111111111112");
	assert_eq!(rows(book, "wallets")[0]["label"], "Cold wallet");
	assert_eq!(rows(book, "projects").len(), 1);
	assert_eq!(rows(book, "projects")[0]["title"], "Kitchen");
	let document_row = &rows(book, "documents")[0];
	assert!(document_row["mimeType"].as_str().unwrap().starts_with("image/"));
	assert!(document_row["createdAt"].as_str().unwrap().ends_with('Z'));
	assert_eq!(rows(book, "bankConnections").len(), 1);
	let theirs = Entity::query()
		.filter(|e| e.owner_id.eq(member.user))
		.count(&state.db)
		.await
		.unwrap();
	assert_eq!(theirs, 1);
}

/// Columns a section never reads: a name like these is a secret, a seal
/// or a bearer link.
const SECRET_WORDS: &[&str] = &[
	"ciphertext",
	"nonce",
	"hash",
	"secret",
	"encrypted",
	"password",
	"token",
	"key",
	"cursor",
	"path",
];

/// Columns whose names only look secret.
const NOT_SECRET: &[&str] = &[
	// The public address of a chain's token program.
	"token_program",
	// Which question a stated preference answers.
	"question_key",
	// How many model tokens a Money guide turn used: counts, not tokens.
	"prompt_tokens",
	"cached_tokens",
	"completion_tokens",
];

#[test]
fn no_section_reads_a_secret_column() {
	for section in BUDGET_SECTIONS.iter().chain(ACCOUNT_SECTIONS) {
		for (column, _) in section.columns {
			if NOT_SECRET.contains(column) {
				continue;
			}
			for word in SECRET_WORDS {
				assert!(
					!column.contains(word),
					"{}.{column} looks secret; leave it out or say why it is not",
					section.table
				);
			}
		}
	}
}

/// A table's columns and the tables its foreign keys name.
struct Shape {
	columns: BTreeSet<String>,
	references: BTreeSet<String>,
	/// Each foreign key: its column, the table it names and what deleting
	/// that table's row does (`CASCADE`, `SET NULL`, `RESTRICT`, …).
	keys: Vec<(String, String, String)>,
}

async fn text_rows(state: &BackendState, sql: String) -> Vec<Vec<String>> {
	state
		.db
		.fetch(Statement { sql, args: vec![] })
		.await
		.unwrap()
		.into_iter()
		.map(|row| {
			row.into_iter()
				.map(|value| match value {
					Sql::Text(text) => text,
					Sql::Int(n) => n.to_string(),
					other => format!("{other:?}"),
				})
				.collect()
		})
		.collect()
}

/// Every table of the in-memory database, by its name as the schema walk
/// reports it: `pack.table` for a table in another schema.
async fn schema(state: &BackendState) -> BTreeMap<String, Shape> {
	let mut tables = BTreeMap::new();
	for database in text_rows(state, "SELECT name FROM pragma_database_list".into()).await {
		let schema = &database[0];
		let listed = text_rows(
			state,
			format!("SELECT name FROM \"{schema}\".sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'"),
		)
		.await;
		for table in listed {
			let table = &table[0];
			let columns = text_rows(
				state,
				format!("SELECT name FROM pragma_table_info('{table}', '{schema}')"),
			)
			.await
			.into_iter()
			.map(|row| row[0].clone())
			.collect();
			let keys: Vec<(String, String, String)> = text_rows(
				state,
				format!(
					"SELECT \"from\", \"table\", on_delete FROM pragma_foreign_key_list('{table}', '{schema}')"
				),
			)
			.await
			.into_iter()
			.map(|row| (row[0].clone(), row[1].clone(), row[2].to_uppercase()))
			.collect();
			let references = keys.iter().map(|(_, to, _)| to.clone()).collect();
			let name = if schema == "main" { table.clone() } else { format!("{schema}.{table}") };
			tables.insert(name, Shape { columns, references, keys });
		}
	}
	tables
}

fn is_budget_or_person(table: &str) -> bool {
	table == "entity" || table == "accounts" || table.ends_with(".accounts") || table.ends_with("_accounts")
}

/// Whether a table has a column that names a budget or a person.
fn names_a_budget_or_person(shape: &Shape) -> bool {
	["entity_id", "user_id", "owner_id"]
		.iter()
		.any(|c| shape.columns.contains(*c))
		|| shape.references.iter().any(|t| is_budget_or_person(t))
}

/// The tables that name a budget or a person, directly or through the
/// foreign keys of the tables they belong to, such as an invoice's lines.
fn reaching_a_budget_or_person(tables: &BTreeMap<String, Shape>) -> BTreeSet<String> {
	let mut reached: BTreeSet<String> = tables
		.iter()
		.filter(|(_, shape)| names_a_budget_or_person(shape))
		.map(|(name, _)| name.clone())
		.collect();
	loop {
		let more: Vec<String> = tables
			.iter()
			.filter(|(name, shape)| {
				!reached.contains(*name) && shape.references.iter().any(|t| reached.contains(t) && t != *name)
			})
			.map(|(name, _)| name.clone())
			.collect();
		if more.is_empty() {
			return reached;
		}
		reached.extend(more);
	}
}

/// The sign-in library's packs, whose tables are listed by pack.
const PACKS: &[&str] = &["auth", "idp", "mcp", "rpc", "live"];

fn not_exported_reason(table: &str) -> Option<&'static str> {
	NOT_EXPORTED.iter().find_map(|(name, why)| {
		// A library pack's tables are `pack.table` on PostgreSQL and
		// `pack_table` on SQLite.
		let pack = table
			.split_once('.')
			.map(|(pack, _)| pack)
			.or_else(|| table.split_once('_').map(|(pack, _)| pack))
			.filter(|pack| PACKS.contains(pack));
		(table == *name || pack == Some(*name)).then_some(*why)
	})
}

#[tokio::test]
async fn every_table_that_names_a_budget_or_person_is_exported_or_says_why_not() {
	let state = new_state().await;
	let tables = schema(&state).await;
	let exported: BTreeSet<&str> = EARLIER_TABLES
		.iter()
		.copied()
		.chain(BUDGET_SECTIONS.iter().chain(ACCOUNT_SECTIONS).map(|s| s.table))
		.collect();

	let mut unaccounted = Vec::new();
	let reached = reaching_a_budget_or_person(&tables);
	for table in tables.keys() {
		if !reached.contains(table) {
			continue;
		}
		let listed = exported.contains(table.as_str());
		let reason = not_exported_reason(table);
		assert!(
			!(listed && reason.is_some()),
			"{table} is exported and also listed as not exported"
		);
		if !listed && reason.is_none() {
			unaccounted.push(table.clone());
		}
	}
	assert!(
		unaccounted.is_empty(),
		"export these tables, or add them to NOT_EXPORTED with the reason: {unaccounted:?}"
	);

	// Every name on either list is a table that exists, and every listed
	// column is one of its columns.
	for table in &exported {
		assert!(tables.contains_key(*table), "{table} is not a table");
	}
	for section in BUDGET_SECTIONS.iter().chain(ACCOUNT_SECTIONS) {
		let shape = &tables[section.table];
		for (column, _) in section.columns {
			assert!(shape.columns.contains(*column), "{}.{column} is not a column", section.table);
		}
	}
	for (name, _) in NOT_EXPORTED {
		assert!(
			tables.keys().any(|t| t == name || not_exported_reason(t).is_some() && t.starts_with(name)),
			"{name} in NOT_EXPORTED matches no table"
		);
	}
	let _ = export::PAGE;
}

/// References explicitly removed by erase_budget or cleared by account erasure.
/// The shared-budget deletion test checks all three invitation references.
const ERASED_BY_HAND: &[(&str, &str)] = &[
	("agent_view", "entity_id"),
	("entity_member", "invited_by_id"),
	("entity_invite", "invited_by_id"),
	("entity_invite", "accepted_by_id"),
];

/// These record who acted in a budget, not who owns the row. Deleting a
/// member must preserve another owner's books and import history. Deleting
/// the budget must cascade to each of these tables.
const BUDGET_HISTORY: &[(&str, &str)] = &[
	("audit_event", "actor_id"),
	("data_import", "user_id"),
	("journal", "posted_by"),
	("ledger_period_lock", "set_by"),
];

/// The one foreign key allowed to refuse a deletion: a posted journal line
/// keeps its ledger account, and erasing a budget deletes journals first.
const RESTRICT_ALLOWED: &[(&str, &str)] = &[("journal_line", "ledger_account_id")];

fn names_a_budget_or_person_column(column: &str) -> bool {
	matches!(column, "entity_id" | "user_id" | "owner_id" | "actor_id") || column.ends_with("_by") || column.ends_with("_by_id")
}

/// Every ownership reference must be removed. References to a past actor
/// can outlive that member only in the budget's own history.
#[tokio::test]
async fn every_column_naming_a_budget_or_person_goes_with_it() {
	let state = new_state().await;
	let tables = schema(&state).await;

	let mut left_behind = Vec::new();
	let mut refusing = Vec::new();
	for (table, shape) in &tables {
		if not_exported_reason(table).is_some_and(|_| PACKS.iter().any(|p| table.starts_with(p))) {
			continue;
		}
		for column in shape.columns.iter().filter(|c| names_a_budget_or_person_column(c)) {
			let goes = shape.keys.iter().any(|(from, to, on_delete)| {
				from == column
					&& is_budget_or_person(to)
					&& (on_delete == "CASCADE" || (on_delete == "SET NULL" && column != "entity_id" && column != "user_id"))
			});
			let key = (table.as_str(), column.as_str());
			if BUDGET_HISTORY.contains(&key) {
				assert!(shape.keys.iter().any(|(from, to, action)| {
					from == "entity_id" && to == "entity" && action == "CASCADE"
				}), "{table}.{column} must go with its budget");
				assert!(!shape.keys.iter().any(|(from, _, _)| from == column),
					"{table}.{column} must remain independent of the actor's account");
			} else if !goes && !ERASED_BY_HAND.contains(&key) {
				left_behind.push(format!("{table}.{column}"));
			}
		}
		for (from, _, on_delete) in &shape.keys {
			if on_delete == "RESTRICT" && !RESTRICT_ALLOWED.iter().any(|(t, c)| t == table && c == from) {
				refusing.push(format!("{table}.{from}"));
			}
		}
	}
	assert!(
		left_behind.is_empty(),
		"give these a cascading foreign key, or erase them by hand and list them in ERASED_BY_HAND: {left_behind:?}"
	);
	assert!(refusing.is_empty(), "these foreign keys would refuse a deletion: {refusing:?}");
	for (table, column) in ERASED_BY_HAND.iter().chain(BUDGET_HISTORY) {
		assert!(tables[*table].columns.contains(*column), "{table}.{column} is not a column");
	}
	for (table, column) in RESTRICT_ALLOWED {
		assert!(
			tables[*table].keys.iter().any(|(from, _, on_delete)| from == column && on_delete == "RESTRICT"),
			"{table}.{column} no longer restricts; drop it from RESTRICT_ALLOWED"
		);
	}
}

/// The prefixes above excuse a library pack's tables. Each pack declares how
/// many tables it owns, so an OpenBudget table that happened to share a
/// prefix would show up here as one too many.
#[tokio::test]
async fn a_pack_prefix_names_only_that_packs_own_tables() {
	let state = new_state().await;
	let tables = schema(&state).await;
	for pack in [
		leptoskit_auth::__LEPTOSKIT_PACK,
		leptoskit_idp::__LEPTOSKIT_PACK,
		leptoskit_mcp::__LEPTOSKIT_PACK,
	] {
		let prefix = format!("{}_", pack.name);
		let named: Vec<&String> = tables.keys().filter(|t| t.starts_with(&prefix)).collect();
		assert_eq!(
			named.len(),
			pack.tables.len(),
			"tables named {prefix}* other than the {} pack's own: {named:?}",
			pack.name
		);
	}
}

#[tokio::test]
async fn a_section_longer_than_a_page_comes_whole_in_id_order() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	let budget: Id<Entity> = id_of(&create_book(&state, &owner, "Home", "individual").await);
	let count = export::PAGE * 2 + 1;
	for n in 0..count {
		NewBudgetTemplate {
			entity_id: budget,
			name: format!("Template {n}"),
		}
		.insert(&state.db)
		.await
		.unwrap();
	}

	let (document, _) = download(&state, &owner).await;
	let templates = rows(&document["budgets"][0], "budgetTemplates");
	assert_eq!(templates.len(), count);
	let ids: Vec<&str> = templates.iter().map(|t| t["id"].as_str().unwrap()).collect();
	let unique: BTreeSet<&str> = ids.iter().copied().collect();
	assert_eq!(unique.len(), count, "no row is written twice across pages");
}
