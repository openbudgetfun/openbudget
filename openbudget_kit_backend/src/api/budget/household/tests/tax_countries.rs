//! Where a budget pays tax: not said, one country, several, and changing
//! the answer, through the endpoints the app calls.

use openbudget_db::NewEntityMember;
use openbudget_db::TaxCountry;
use serde_json::Value;
use serde_json::json;

use super::*;

/// The reported budget: made in the United States by a wrong guess, kept in
/// pounds, with nobody having said where it pays tax.
async fn guessed() -> Book {
	Book::with(|row| {
		row.country_code = "US".into();
		row.fiscal_year_end_month = 12;
		row.fiscal_year_end_day = 31;
		row.tax_country_known = false;
	})
	.await
}

impl Book {
	fn id(&self) -> String {
		self.entity.id.to_string()
	}

	async fn countries(&self) -> Value {
		self.ok("entity", "listTaxCountries", json!({"entityId": self.id()})).await
	}

	async fn save_countries(&self, countries: Value) -> Result<Value, ApiError> {
		self.call("entity", "saveTaxCountries", json!({"entityId": self.id(), "countries": countries}))
			.await
	}
}

/// The country codes of a reply, in order.
fn codes(reply: &Value) -> Vec<String> {
	reply["countries"].as_array().expect("countries").iter().map(|c| s(c, "countryCode")).collect()
}

fn new_budget(kind: &str, country: &str) -> Value {
	json!({"name": "New", "kind": kind, "countryCode": country,
		"baseCurrencyCode": "GBP", "timeZone": "Europe/London"})
}

#[tokio::test]
async fn a_new_budget_has_not_said_where_it_pays_tax_until_someone_does() {
	let book = Book::new().await;
	// A released app sends nothing, and deciding later sends an empty list.
	for countries in [None, Some(json!([]))] {
		let mut args = new_budget("individual", "GB");
		if let Some(countries) = countries {
			args["taxCountries"] = countries;
		}
		let made = book.ok("entity", "create", args).await;
		assert_eq!(made["taxCountryCode"], Value::Null);
		assert_eq!(s(&made, "countryCode"), "GB");
		// The suggestion still sets the year.
		assert_eq!((n(&made, "fiscalYearEndMonth"), n(&made, "fiscalYearEndDay")), (4, 5));
		let reply = book.ok("entity", "listTaxCountries", json!({"entityId": s(&made, "id")})).await;
		assert!(codes(&reply).is_empty());
	}
}

#[tokio::test]
async fn setup_can_say_one_country_or_several_at_once() {
	let book = Book::new().await;
	let mut one = new_budget("individual", "GB");
	one["taxCountries"] = json!([{"countryCode": "gb"}]);
	let made = book.ok("entity", "create", one).await;
	assert_eq!(s(&made, "taxCountryCode"), "GB");

	let mut two = new_budget("company", "GB");
	two["taxCountries"] = json!([{"countryCode": "GB", "basis": "resident"}, {"countryCode": "KE", "basis": "liable"}]);
	let made = book.ok("entity", "create", two).await;
	let reply = book.ok("entity", "listTaxCountries", json!({"entityId": s(&made, "id")})).await;
	assert_eq!(codes(&reply), ["GB", "KE"]);
	assert_eq!(reply["countries"][1]["basis"], "liable");

	// The first is the budget's own country, or nothing is made.
	let before = book.ok("entity", "list", json!({})).await;
	let mut wrong = new_budget("individual", "GB");
	wrong["taxCountries"] = json!([{"countryCode": "US"}]);
	expect_code(book.call("entity", "create", wrong).await, VALIDATION);
	assert_eq!(book.ok("entity", "list", json!({})).await, before);
}

/// The owner's budget: the United States, in pounds, with no tax profile.
/// Answering the United Kingdom moves it there and loses nothing.
#[tokio::test]
async fn answering_the_united_kingdom_moves_a_wrongly_guessed_budget_there() {
	let book = guessed().await;
	let envelope = book.add_envelope("Food").await;
	let account = book.add_account(|_| {}).await;
	book.write(&account, date(2026, 12, 1), -1_250, &[(-1_250, Some(&envelope))]).await;
	let plan = |month| json!({"entityId": book.id(), "month": month});
	let before = book.ok("budget", "getMonth", plan(202_612)).await;
	assert!(codes(&book.countries().await).is_empty());

	let reply = book.save_countries(json!([{"countryCode": "GB"}])).await.expect("answered");
	assert_eq!(codes(&reply), ["GB"]);
	assert_eq!(reply["countries"][0]["isMain"], true);
	assert_eq!(reply["countries"][0]["basis"], Value::Null, "how is not asked for one country");
	let entity = &reply["entity"];
	assert_eq!((s(entity, "countryCode"), s(entity, "taxCountryCode")), ("GB".into(), "GB".into()));
	assert_eq!((s(entity, "baseCurrencyCode"), s(entity, "timeZone")), ("GBP".into(), "Europe/London".into()));
	assert_eq!((n(entity, "fiscalYearEndMonth"), n(entity, "fiscalYearEndDay")), (4, 5));
	assert_eq!(book.ok("budget", "getMonth", plan(202_612)).await, before);
}

/// While a deploy is under way the earlier release can still save a profile,
/// which names no country. It was for the budget's country then, and stays
/// that country's when the answer is another one.
#[tokio::test]
async fn a_profile_the_earlier_release_saved_stays_with_its_country() {
	let book = guessed().await;
	openbudget_db::NewTaxProfile {
		entity_id: book.entity.id,
		country_code: None,
		profile_json: "{}".into(),
	}
	.insert(&book.state.db)
	.await
	.expect("profile");
	book.save_countries(json!([{"countryCode": "GB"}])).await.expect("answered");
	let profiles = openbudget_db::TaxProfile::query().all(&book.state.db).await.expect("profiles");
	assert_eq!(profiles.len(), 1);
	assert_eq!(profiles[0].country_code.as_deref(), Some("US"));
}

/// The United Kingdom with each kind of second country: one of the other
/// rule packs, and one the universal layer serves.
#[tokio::test]
async fn two_countries_are_added_changed_swapped_removed_and_exported() {
	for second in ["US", "NG", "DE", "KE"] {
		let book = Book::with(|row| row.tax_country_known = false).await;
		book.save_countries(json!([{"countryCode": "GB"}])).await.expect("one");
		let first = book.countries().await["countries"][0]["id"].clone();

		// Added, and there again on the next read.
		let both = json!([{"countryCode": "GB", "basis": "resident"},
			{"countryCode": second, "basis": "liable", "startsOn": "2026-08-01"}]);
		let saved = book.save_countries(both).await.expect("two");
		assert_eq!(codes(&saved), ["GB", second]);
		assert_eq!(book.countries().await, saved);
		assert_eq!(saved["countries"][0]["id"], first, "a country that stays keeps its row");
		assert_eq!(at(&saved["countries"][1], "startsOn"), date(2026, 8, 1));
		assert_eq!(saved["countries"][1]["isMain"], false);

		// The second becomes the main one, and the budget's own country.
		let swapped = json!([{"countryCode": second, "basis": "resident"}, {"countryCode": "GB", "basis": "liable"}]);
		let saved = book.save_countries(swapped).await.expect("swapped");
		assert_eq!(codes(&saved), [second, "GB"]);
		assert_eq!(s(&saved["entity"], "countryCode"), second);
		assert_eq!(s(&saved["entity"], "taxCountryCode"), second);
		assert_eq!(saved["countries"][1]["id"], first);
		assert_eq!(saved["countries"][0]["startsOn"], Value::Null);

		// The export names both, the main one first.
		let export = book.ok("entity", "exportData", json!({"entityId": book.id()})).await;
		let export: Value = serde_json::from_str(export.as_str().expect("document")).expect("json");
		let exported: Vec<String> =
			export["taxCountries"].as_array().expect("countries").iter().map(|c| s(c, "countryCode")).collect();
		assert_eq!(exported, [second, "GB"]);
		assert_eq!(export["taxCountries"][1]["basis"], "liable");

		// And back to one.
		let saved = book.save_countries(json!([{"countryCode": "GB"}])).await.expect("one again");
		assert_eq!(codes(&saved), ["GB"]);
		assert_eq!(s(&saved["entity"], "countryCode"), "GB");
		assert_eq!(TaxCountry::query().all(&book.state.db).await.expect("rows").len(), 1);
	}
}

#[tokio::test]
async fn an_answer_that_makes_no_sense_is_refused_and_changes_nothing() {
	let book = Book::with(|row| row.tax_country_known = false).await;
	for wrong in [
		json!([]),
		json!("GB"),
		json!([{"basis": "resident"}]),
		json!([{"countryCode": "ZZ"}]),
		json!([{"countryCode": "RU"}]),
		json!([{"countryCode": "GB"}, {"countryCode": "gb"}]),
		json!([{"countryCode": "GB", "basis": "domiciled"}]),
		json!([{"countryCode": "GB", "startsOn": "2026-08-02", "endsOn": "2026-08-01"}]),
		json!([{"countryCode": "GB", "startsOn": "2026-08-02T10:00:00Z"}]),
	] {
		expect_code(book.save_countries(wrong.clone()).await, VALIDATION);
		assert!(codes(&book.countries().await).is_empty(), "{wrong}");
	}
	expect_code(book.call("entity", "saveTaxCountries", json!({"entityId": book.id()})).await, VALIDATION);
}

/// What holds a budget in its country holds the answer too, with the same
/// reasons, and a second country needs none of it to move.
#[tokio::test]
async fn a_new_main_country_is_refused_while_something_depends_on_the_old_one() {
	let book = Book::with(|row| {
		row.kind = "soleTrader".into();
		row.tax_country_known = false;
	})
	.await;
	book.save_countries(json!([{"countryCode": "GB"}])).await.expect("answered");
	let before = book.countries().await;
	book.add_ledger_account(&book.entity, |_| {}).await;
	let error = expect_code(
		book.save_countries(json!([{"countryCode": "US"}, {"countryCode": "GB"}])).await,
		VALIDATION,
	);
	assert_eq!(error.reason, Some("countryBooks"));
	assert_eq!(book.countries().await, before);
	let both = json!([{"countryCode": "GB", "basis": "resident"}, {"countryCode": "US", "basis": "liable"}]);
	assert_eq!(codes(&book.save_countries(both).await.expect("added")), ["GB", "US"]);
}

#[tokio::test]
async fn members_see_the_answer_and_only_the_owner_gives_it() {
	let book = guessed().await;
	book.save_countries(json!([{"countryCode": "GB"}])).await.expect("answered");
	let list = json!({"entityId": book.id()});
	let save = json!({"entityId": book.id(), "countries": [{"countryCode": "US"}]});
	for role in ["admin", "editor", "accountant", "viewer"] {
		let member = book.stranger().await;
		NewEntityMember {
			entity_id: book.entity.id,
			user_id: member,
			role: role.into(),
			invited_by_id: Some(book.user),
		}
		.insert(&book.state.db)
		.await
		.expect("member");
		let seen = call(&book.state, member, "entity", "listTaxCountries", list.clone()).await.expect(role);
		assert_eq!(codes(&seen), ["GB"]);
		expect_code(call(&book.state, member, "entity", "saveTaxCountries", save.clone()).await, FORBIDDEN);
	}
	let stranger = book.stranger().await;
	for (method, args) in [("listTaxCountries", list.clone()), ("saveTaxCountries", save.clone())] {
		expect_code(call(&book.state, stranger, "entity", method, args.clone()).await, FORBIDDEN);
		let refused = anonymous(&book.state, "entity", method, args).await.expect_err("signed out");
		assert_eq!(refused.code, AUTH_REQUIRED);
	}
	assert_eq!(codes(&book.countries().await), ["GB"]);
}

#[tokio::test]
async fn an_archived_budget_keeps_its_answer() {
	let book = guessed().await;
	book.ok("entity", "archive", json!({"entityId": book.id()})).await;
	expect_code(book.save_countries(json!([{"countryCode": "GB"}])).await, VALIDATION);
	assert!(codes(&book.countries().await).is_empty());
}

/// The first web release with a country control sends `entity/update`. Its
/// owner is correcting the country, so the old one leaves the answer too.
#[tokio::test]
async fn correcting_the_country_corrects_the_answer() {
	let book = guessed().await;
	let update = |country: &str| json!({"entityId": book.id(), "countryCode": country});
	// Before anyone has said, it is still only where the budget was made.
	let moved = book.ok("entity", "update", update("DE")).await;
	assert_eq!(moved["taxCountryCode"], Value::Null);

	book.save_countries(json!([{"countryCode": "DE"}, {"countryCode": "GB"}])).await.expect("two");
	let moved = book.ok("entity", "update", update("NG")).await;
	assert_eq!(s(&moved, "taxCountryCode"), "NG");
	assert_eq!(codes(&book.countries().await), ["NG", "GB"]);
	book.ok("entity", "update", update("GB")).await;
	assert_eq!(codes(&book.countries().await), ["GB"]);
}

#[tokio::test]
async fn deleting_the_budget_deletes_where_it_pays_tax() {
	let book = guessed().await;
	book.save_countries(json!([{"countryCode": "GB"}, {"countryCode": "US"}])).await.expect("two");
	let args = json!({"entityId": book.id(), "confirmName": book.entity.name});
	book.ok("entity", "delete", args).await;
	assert!(TaxCountry::query().all(&book.state.db).await.expect("rows").is_empty());
}
