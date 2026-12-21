//! A budget's country reference: the material comes from the budget's own
//! country, for anyone who may read the budget, and a country the research
//! does not cover answers `none` rather than an error.

use openbudget_core::tax::reference::reference;
use openbudget_db::NewEntityMember;
use serde_json::Value;
use serde_json::json;

use super::Book;
use super::Spec;
use super::code;

async fn lookup(book: &Book, args: Value) -> super::Result<Value> {
	book.call("getCountryReference", args).await
}

#[tokio::test]
async fn a_kenyan_budget_reads_kenyas_material_as_the_research_wrote_it() {
	let book = Book::new().await;
	let kenya = book.add_entity(Spec::kenya()).await;
	let view = lookup(&book, json!({"entityId": kenya.id.to_string()}))
		.await
		.unwrap();
	assert_eq!(view["entityId"], json!(kenya.id.to_string()));
	assert_eq!(view["countryCode"], "KE");
	assert_eq!(view["status"], "found");
	assert_eq!(
		view["reference"],
		serde_json::to_value(reference("KE").unwrap()).unwrap()
	);
	assert_eq!(view["reference"]["name"], "Kenya");
	assert_eq!(
		view["reference"]["indirectTax"]["rates"][1]["ratePerMillion"],
		160_000
	);
}

#[tokio::test]
async fn the_country_is_the_budgets_whatever_the_caller_sends() {
	let book = Book::new().await;
	let kenya = book.add_entity(Spec::kenya()).await;
	let view = lookup(
		&book,
		json!({"entityId": kenya.id.to_string(), "countryCode": "IN"}),
	)
	.await
	.unwrap();
	assert_eq!(view["countryCode"], "KE");
	assert_eq!(view["reference"]["name"], "Kenya");
	// A budget moved to another country reads that country next time.
	let moved = book.edit(&kenya, |e| e.country_code = "IN".into()).await;
	let view = lookup(&book, json!({"entityId": moved.id.to_string()}))
		.await
		.unwrap();
	assert_eq!(view["reference"]["name"], "India");
}

#[tokio::test]
async fn a_rule_pack_country_or_one_never_researched_has_no_reference() {
	let book = Book::new().await;
	let view = lookup(&book, json!({"entityId": book.entity.id.to_string()}))
		.await
		.unwrap();
	assert_eq!(
		view,
		json!({"entityId": book.entity.id.to_string(), "countryCode": "GB", "status": "none", "reference": null})
	);
	let unknown = book
		.add_entity(Spec {
			country: "ZZ",
			..Spec::kenya()
		})
		.await;
	let view = lookup(&book, json!({"entityId": unknown.id.to_string()}))
		.await
		.unwrap();
	assert_eq!(view["status"], "none");
	assert_eq!(view["reference"], Value::Null);
	assert_eq!(view["countryCode"], "ZZ");
}

#[tokio::test]
async fn a_viewer_reads_it_and_a_stranger_does_not() {
	let book = Book::new().await;
	let kenya = book.add_entity(Spec::kenya()).await;
	let (viewer, _) = book.stranger(Spec::default()).await;
	let args = json!({"entityId": kenya.id.to_string()});
	assert_eq!(
		code(book.call_as(viewer, "getCountryReference", args.clone()).await),
		"ForbiddenException"
	);
	NewEntityMember {
		entity_id: kenya.id,
		user_id: viewer,
		role: "viewer".into(),
		invited_by_id: Some(book.user),
	}
	.insert(&book.state.db)
	.await
	.unwrap();
	book.state.invalidate_entity(kenya.id);
	let view = book
		.call_as(viewer, "getCountryReference", args)
		.await
		.unwrap();
	assert_eq!(view["status"], "found");
}

#[tokio::test]
async fn a_missing_malformed_or_unknown_budget_is_refused() {
	let book = Book::new().await;
	assert_eq!(code(lookup(&book, json!({})).await), "ValidationException");
	assert_eq!(
		code(lookup(&book, json!({"entityId": "not-an-id"})).await),
		"ValidationException"
	);
	assert_eq!(
		code(lookup(&book, json!({"entityId": uuid::Uuid::new_v4().to_string()})).await),
		"NotFoundException"
	);
	let status = super::anonymous(
		&book,
		"getCountryReference",
		json!({"entityId": book.entity.id.to_string()}),
	)
	.await;
	assert_eq!(status, "AuthenticationRequiredException");
}
