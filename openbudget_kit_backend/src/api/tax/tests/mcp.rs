//! The assistant's tax tools answer with the app's own tax methods, and its
//! tax writes go through the same writers.

use chrono::Utc;
use openbudget_core::tax::model::EntityKind;
use openbudget_db::Envelope;
use openbudget_db::NewEntityMember;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;

use super::Book;
use super::Spec;
use crate::mcp::AccessLevel;

/// Runs one MCP tool as `user`. The tools use the production clock, so the
/// book's clock is moved to now before comparing.
pub(super) async fn tool(
	book: &Book,
	user: super::User,
	name: &'static str,
	args: Value,
) -> Result<Value, crate::api::codec::ApiError> {
	let state = book.state.clone();
	super::on_big_stack(async move {
		crate::mcp::native::run_native_tool(&state, user, AccessLevel::Write, None, name, args).await
	})
	.await
}

/// The tool result less what only the tool adds: the guidance block every
/// tax answer carries, and the key its sources are cited by.
fn figures(mut tool_result: Value) -> Value {
	let map = tool_result.as_object_mut().unwrap();
	let guidance = map.remove("guidance").expect("a tax answer carries its guidance");
	assert!(guidance["jurisdictionState"].is_string(), "{guidance}");
	map.remove("citeAs");
	tool_result
}

/// The summary tool lists the rule set's sources beside the figures.
fn without_sources(mut summary: Value) -> Value {
	summary.as_object_mut().unwrap().remove("sources");
	summary
}

async fn assert_report_agrees(book: &Book) {
	book.set_clock(Utc::now());
	let args = json!({"entityId": book.entity.id.to_string(), "startYear": 2026});
	let rpc = book.call("getReport", args.clone()).await.unwrap();
	let figures_present = rpc["lines"]
		.as_array()
		.unwrap()
		.iter()
		.any(|line| line["amountMinor"].as_i64().unwrap() != 0);
	assert!(figures_present, "{rpc}");
	let mcp = tool(book, book.user, "get_tax_report", args).await.unwrap();
	assert_eq!(mcp["citeAs"], "report-2026");
	for key in ["rulesVersion", "disclaimerKey", "professional"] {
		assert!(mcp["guidance"][key].is_string(), "{key}: {mcp}");
	}
	assert_eq!(figures(mcp), rpc);
}

#[tokio::test]
async fn the_report_tool_matches_get_report_for_a_gb_sole_trader() {
	let book = Book::with(Spec::kind(EntityKind::SoleTrader)).await;
	book.save_profile(&book.entity).await.unwrap();
	let account = book.account(&book.entity, "GBP").await;
	book.coded(&account, 6_500_000, "gb.se.turnover").await;
	book.coded(&account, -450_000, "gb.se.advertising").await;
	assert_report_agrees(&book).await;
}

#[tokio::test]
async fn the_report_tool_matches_get_report_for_a_us_individual() {
	let book = Book::with(Spec::us()).await;
	book.save_profile(&book.entity).await.unwrap();
	let account = book.account(&book.entity, "USD").await;
	book.coded(&account, 9_000_000, "us.ind.wages").await;
	assert_report_agrees(&book).await;
}

#[tokio::test]
async fn a_summary_without_a_rule_pack_carries_the_countrys_reference() {
	let book = Book::new().await;
	book.set_clock(Utc::now());
	let kenya = book.add_entity(Spec::kenya()).await;
	let id = json!({"entityId": kenya.id.to_string()});
	let summary = tool(&book, book.user, "get_tax_summary", id.clone())
		.await
		.unwrap();
	let reference = book.call("getCountryReference", id.clone()).await.unwrap();
	assert_eq!(summary["countryReference"], reference["reference"]);
	assert_eq!(summary["countryReference"]["name"], "Kenya");
	let mut got = figures(summary);
	got.as_object_mut().unwrap().remove("countryReference");
	let mut expected = book.call("getSummary", id).await.unwrap();
	for value in [&mut expected, &mut got] {
		value.as_object_mut().unwrap().remove("generatedAt");
	}
	assert_eq!(got, expected);
	// A rule-pack country's summary has no reference to add.
	let gb = json!({"entityId": book.entity.id.to_string()});
	let summary = tool(&book, book.user, "get_tax_summary", gb).await.unwrap();
	assert!(summary.get("countryReference").is_none());
}

#[tokio::test]
async fn the_summary_calendar_and_category_tools_match_their_methods() {
	let book = Book::with(Spec::kind(EntityKind::SoleTrader)).await;
	book.set_clock(Utc::now());
	book.save_profile(&book.entity).await.unwrap();
	let account = book.account(&book.entity, "GBP").await;
	book.coded(&account, 6_500_000, "gb.se.turnover").await;
	let id = json!({"entityId": book.entity.id.to_string()});
	let year = json!({"entityId": book.entity.id.to_string(), "startYear": 2026});

	let summary = tool(&book, book.user, "get_tax_summary", year.clone())
		.await
		.unwrap();
	let mut expected = book.call("getSummary", year).await.unwrap();
	assert!(!summary["sources"].as_array().unwrap().is_empty(), "{summary}");
	let mut got = without_sources(figures(summary));
	// Each call stamps its own generation time.
	for value in [&mut expected, &mut got] {
		value.as_object_mut().unwrap().remove("generatedAt");
	}
	assert_eq!(got, expected);

	let calendar = tool(&book, book.user, "get_tax_calendar", id.clone())
		.await
		.unwrap();
	let deadlines = book.call("listDeadlines", id.clone()).await.unwrap();
	let next: Vec<Value> = deadlines.as_array().unwrap().iter().take(10).cloned().collect();
	assert!(!next.is_empty());
	assert_eq!(calendar["deadlines"], json!(next));

	let categories = tool(&book, book.user, "list_tax_categories", id.clone())
		.await
		.unwrap();
	assert_eq!(
		categories["categories"],
		book.call("listCategories", id).await.unwrap()
	);
}

#[tokio::test]
async fn the_coding_tool_refuses_a_code_the_pack_does_not_define() {
	let book = Book::new().await;
	book.save_profile(&book.entity).await.unwrap();
	let account = book.account(&book.entity, "GBP").await;
	let line = book.plain(&account).await;
	let args = json!({"transactionLineId": line.id.to_string(), "code": "gb.ind.not_a_box"});
	assert!(
		tool(&book, book.user, "set_transaction_tax_category", args)
			.await
			.is_err()
	);
	let ok = json!({"transactionLineId": line.id.to_string(), "code": "gb.ind.employment"});
	tool(&book, book.user, "set_transaction_tax_category", ok)
		.await
		.unwrap();
	let stored = TransactionLine::query()
		.filter(|l| l.id.eq(line.id))
		.one(&book.state.db)
		.await
		.unwrap();
	assert_eq!(
		stored.tax_category_code.as_deref(),
		Some("gb.ind.employment")
	);
}

#[tokio::test]
async fn an_editor_cannot_set_a_tax_code_through_the_envelope_edit_tool() {
	let book = Book::new().await;
	book.save_profile(&book.entity).await.unwrap();
	let envelope = book.envelope(&book.entity, "Salary").await;
	let (editor, _) = book.stranger(Spec::default()).await;
	NewEntityMember {
		entity_id: book.entity.id,
		user_id: editor,
		role: "editor".into(),
		invited_by_id: Some(book.user),
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	let args =
		json!({"envelopeId": envelope.id.to_string(), "taxCategoryCode": "gb.ind.employment"});
	assert!(tool(&book, editor, "update_envelope", args).await.is_err());
	let stored = Envelope::query()
		.filter(|e| e.id.eq(envelope.id))
		.one(&book.state.db)
		.await
		.unwrap();
	assert_eq!(stored.tax_category_code, None);
}
