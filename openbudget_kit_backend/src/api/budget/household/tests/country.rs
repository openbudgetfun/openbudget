//! A budget's country through `entity/update`: who may change it, what
//! moves with it, and each saved thing that holds it where it is.

use openbudget_db::NewInvoiceProfile;
use openbudget_db::NewTaxProfile;
use serde_json::Value;
use serde_json::json;

use super::*;

/// The reported budget: suggested the United States by an American English
/// browser in London, and kept in pounds.
async fn american_in_pounds() -> Book {
	Book::with(|row| {
		row.country_code = "US".into();
		row.fiscal_year_end_month = 12;
		row.fiscal_year_end_day = 31;
	})
	.await
}

async fn to_country(book: &Book, country: &str) -> Result<Value, ApiError> {
	book.call("entity", "update", json!({"entityId": book.entity.id.to_string(), "countryCode": country}))
		.await
}

/// The change is refused with `reason`, and the budget is as it was.
async fn stays(book: &Book, country: &str, reason: &str) {
	let before = book.ok("entity", "get", json!({"entityId": book.entity.id.to_string()})).await;
	let error = expect_code(to_country(book, country).await, VALIDATION);
	assert_eq!(error.reason, Some(reason), "{}", error.message);
	assert!(!error.message.is_empty());
	let after = book.ok("entity", "get", json!({"entityId": book.entity.id.to_string()})).await;
	assert_eq!(after, before);
}

#[tokio::test]
async fn a_personal_budget_moves_country_and_its_tax_year_goes_with_it() {
	let book = american_in_pounds().await;
	let envelope = book.add_envelope("Food").await;
	let account = book.add_account(|_| {}).await;
	book.write(&account, date(2026, 12, 1), -1_250, &[(-1_250, Some(&envelope))]).await;

	let moved = to_country(&book, " gb ").await.expect("moved");
	assert_eq!(s(&moved, "countryCode"), "GB");
	assert_eq!((n(&moved, "fiscalYearEndMonth"), n(&moved, "fiscalYearEndDay")), (4, 5));
	assert_eq!(s(&moved, "baseCurrencyCode"), "GBP");
	assert_eq!(s(&moved, "timeZone"), "Europe/London");
	let kept = openbudget_db::Transaction::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.one(&book.state.db)
		.await
		.expect("the entry");
	assert_eq!(kept.amount_minor, -1_250);

	let back = to_country(&book, "US").await.expect("back");
	assert_eq!(s(&back, "countryCode"), "US");
	assert_eq!((n(&back, "fiscalYearEndMonth"), n(&back, "fiscalYearEndDay")), (12, 31));
}

#[tokio::test]
async fn a_year_end_someone_set_stays_and_one_sent_with_the_country_wins() {
	// A personal year end that is not its country's own was set by someone.
	let book = Book::with(|row| {
		row.country_code = "US".into();
		row.fiscal_year_end_month = 6;
		row.fiscal_year_end_day = 30;
	})
	.await;
	let moved = to_country(&book, "GB").await.expect("moved");
	assert_eq!((n(&moved, "fiscalYearEndMonth"), n(&moved, "fiscalYearEndDay")), (6, 30));
	let sent = book
		.ok(
			"entity",
			"update",
			json!({"entityId": book.entity.id.to_string(), "countryCode": "DE",
				"fiscalYearEndMonth": 4, "fiscalYearEndDay": 5}),
		)
		.await;
	assert_eq!((n(&sent, "fiscalYearEndMonth"), n(&sent, "fiscalYearEndDay")), (4, 5));

	// A business keeps the year end it has.
	let trader = Book::with(|row| {
		row.kind = "soleTrader".into();
		row.country_code = "US".into();
		row.fiscal_year_end_month = 12;
		row.fiscal_year_end_day = 31;
	})
	.await;
	let moved = to_country(&trader, "GB").await.expect("moved");
	assert_eq!((n(&moved, "fiscalYearEndMonth"), n(&moved, "fiscalYearEndDay")), (12, 31));
}

#[tokio::test]
async fn only_a_known_and_served_country_is_accepted() {
	let book = Book::new().await;
	for country in ["ZZ", "", "GBR", "RU", "IR"] {
		stays(&book, country, "countryNotServed").await;
	}
}

#[tokio::test]
async fn only_the_owner_changes_the_country() {
	let book = american_in_pounds().await;
	for role in ["editor", "accountant", "viewer"] {
		let member = book.stranger().await;
		openbudget_db::NewEntityMember {
			entity_id: book.entity.id,
			user_id: member,
			role: role.into(),
			invited_by_id: Some(book.user),
		}
		.insert(&book.state.db)
		.await
		.expect("member");
		let args = json!({"entityId": book.entity.id.to_string(), "countryCode": "GB"});
		expect_code(call(&book.state, member, "entity", "update", args).await, FORBIDDEN);
	}
	let stranger = book.stranger().await;
	let args = json!({"entityId": book.entity.id.to_string(), "countryCode": "GB"});
	expect_code(call(&book.state, stranger, "entity", "update", args).await, FORBIDDEN);
}

#[tokio::test]
async fn a_released_app_that_sends_no_country_changes_nothing_else() {
	let book = american_in_pounds().await;
	for args in [
		json!({"name": "Home"}),
		json!({"timeZone": "Europe/Paris"}),
		json!({"countryCode": null, "sortOrder": 2}),
	] {
		let mut args = args;
		args["entityId"] = json!(book.entity.id.to_string());
		let saved = book.ok("entity", "update", args).await;
		assert_eq!(s(&saved, "countryCode"), "US");
		assert_eq!((n(&saved, "fiscalYearEndMonth"), n(&saved, "fiscalYearEndDay")), (12, 31));
	}
}

#[tokio::test]
async fn saved_tax_details_hold_the_country() {
	let book = american_in_pounds().await;
	NewTaxProfile {
		entity_id: book.entity.id,
		country_code: Some("US".into()),
		profile_json: r#"{"jurisdiction":"US","entityKind":"individual"}"#.into(),
	}
	.insert(&book.state.db)
	.await
	.expect("profile");
	stays(&book, "GB", "countryTaxProfile").await;
	// Naming the country it already has is not a change.
	assert_eq!(s(&to_country(&book, "US").await.expect("same"), "countryCode"), "US");
}

#[tokio::test]
async fn books_and_invoices_hold_the_country() {
	let state = new_state().await;
	let user = new_user(&state).await;
	let company = call(
		&state,
		user,
		"entity",
		"create",
		json!({"name": "Studio", "kind": "company", "countryCode": "US",
			"baseCurrencyCode": "GBP", "timeZone": "Europe/London"}),
	)
	.await
	.expect("company");
	let id = openbudget_db::Id::from_uuid(s(&company, "id").parse().expect("id"));
	let entity = Entity::query().filter(|e| e.id.eq(id)).one(&state.db).await.expect("row");
	stays(&Book { state, user, entity }, "GB", "countryBooks").await;

	let trader = Book::with(|row| row.kind = "soleTrader".into()).await;
	NewInvoiceProfile {
		entity_id: trader.entity.id,
		trading_name: "Studio".into(),
		legal_name: None,
		address: None,
		email: None,
		phone: None,
		website: None,
		tax_registered: false,
		tax_number: None,
		company_number: None,
		payment_details: None,
		footer: None,
		accent_color: "#0F766E".into(),
		logo_path: None,
		logo_mime_type: None,
		logo_token: None,
		payment_terms_days: 30,
		default_tax_rate_basis_points: 0,
		tax_rounding: "perLine".into(),
		number_prefix: "INV-".into(),
		number_width: 4,
		next_number: 1,
		reminders_enabled: true,
	}
	.insert(&trader.state.db)
	.await
	.expect("invoice profile");
	stays(&trader, "US", "countryBooks").await;
}

#[tokio::test]
async fn a_linked_budget_in_the_old_country_holds_it_from_either_side() {
	let book = american_in_pounds().await;
	let trader = book
		.add_entity(|row| {
			row.kind = "soleTrader".into();
			row.country_code = "US".into();
			row.linked_personal_entity_id = Some(book.entity.id);
		})
		.await;
	stays(&book, "GB", "countryLinkedBudget").await;
	let business = Book {
		state: book.state.clone(),
		user: book.user,
		entity: trader.clone(),
	};
	stays(&business, "GB", "countryLinkedBudget").await;

	// Without the link each can move, and the two can be linked again.
	let unlink = json!({"entityId": trader.id.to_string(), "clearLinkedPersonalEntity": true});
	book.ok("entity", "update", unlink).await;
	to_country(&book, "GB").await.expect("personal moved");
	to_country(&business, "GB").await.expect("business moved");
	let link = json!({"entityId": trader.id.to_string(), "linkedPersonalEntityId": book.entity.id.to_string()});
	book.ok("entity", "update", link).await;
}

#[tokio::test]
async fn categories_from_the_old_country_hold_it_and_universal_ones_do_not() {
	let book = american_in_pounds().await;
	let mut envelope = book.add_envelope("Giving").await;
	let account = book.add_account(|_| {}).await;
	let written = book
		.write(&account, date(2026, 12, 1), -2_000, &[(-2_000, Some(&envelope))])
		.await;
	let mut line = openbudget_db::TransactionLine::query()
		.filter(|l| l.transaction_id.eq(written.id))
		.one(&book.state.db)
		.await
		.expect("line");

	// An envelope, then an entry, tagged with an American code.
	let american = openbudget_core::tax::rules::pack_for(openbudget_core::tax::model::TaxJurisdiction::Us)
		.categories_for(openbudget_core::tax::model::EntityKind::Individual)[0]
		.code;
	envelope.tax_category_code = Some(american.to_owned());
	envelope.save(&book.state.db).await.expect("tag");
	stays(&book, "GB", "countryTaxCategories").await;
	envelope.tax_category_code = None;
	envelope.save(&book.state.db).await.expect("clear");
	line.tax_category_code = Some(american.to_owned());
	line.save(&book.state.db).await.expect("tag");
	stays(&book, "GB", "countryTaxCategories").await;

	// A universal code means the same everywhere, so it goes along.
	let universal = openbudget_core::tax::universal::universal_categories_for(
		openbudget_core::tax::model::EntityKind::Individual,
	)[0]
	.code;
	line.tax_category_code = Some(universal.to_owned());
	line.save(&book.state.db).await.expect("tag");
	to_country(&book, "GB").await.expect("moved");
	let kept = openbudget_db::TransactionLine::query()
		.filter(|l| l.id.eq(line.id))
		.one(&book.state.db)
		.await
		.expect("line");
	assert_eq!(kept.tax_category_code.as_deref(), Some(universal));
}
