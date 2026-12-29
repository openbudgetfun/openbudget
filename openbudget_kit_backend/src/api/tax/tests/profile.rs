//! Port of `tax_profile_test.dart`.

use openbudget_core::tax::model::EntityKind;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_core::tax::profile::TaxProfile;
use openbudget_db::Envelope;
use openbudget_db::TaxProfile as TaxProfileRow;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::Book;
use super::Spec;
use super::at;
use super::code;
use super::message;

fn stored(view: &Value) -> Map<String, Value> {
	serde_json::from_str(view["profileJson"].as_str().unwrap()).unwrap()
}

async fn profile_count(book: &Book, entity: &openbudget_db::Entity) -> usize {
	TaxProfileRow::query()
		.filter(|t| t.entity_id.eq(entity.id))
		.all(&book.state.db)
		.await
		.unwrap()
		.len()
}

fn get(book: &Book, entity: &openbudget_db::Entity) -> impl Future<Output = super::Result<Value>> {
	book.call("getProfile", json!({"entityId": entity.id.to_string()}))
}

#[tokio::test]
async fn an_anonymous_caller_is_rejected_before_any_tax_read_or_write() {
	let book = Book::new().await;
	for method in [
		"getProfile",
		"saveProfile",
		"getReport",
		"setLineTax",
		"createExportLink",
	] {
		let status = super::anonymous(
			&book,
			method,
			json!({"entityId": book.entity.id.to_string()}),
		)
		.await;
		assert_eq!(status, "AuthenticationRequiredException", "{method}");
	}
}

#[tokio::test]
async fn another_user_cannot_read_or_write_any_tax_data() {
	let book = Book::new().await;
	let (stranger, other) = book.stranger(Spec::default()).await;
	let envelope = book.envelope(&other, "Theirs").await;
	let account = book.account(&other, "GBP").await;
	let their_line = book.plain(&account).await;
	let id = json!(other.id.to_string());
	for (method, args) in [
		("getProfile", json!({"entityId": id})),
		(
			"saveProfile",
			json!({"entityId": id, "jurisdiction": "GB", "entityKind": "individual", "profileJson": "{}"}),
		),
		("listCategories", json!({"entityId": id})),
		("getReport", json!({"entityId": id})),
		("getSummary", json!({"entityId": id})),
		("listDeadlines", json!({"entityId": id})),
		("createExportLink", json!({"entityId": id})),
		(
			"setEnvelopeTaxCategory",
			json!({"envelopeId": envelope.id.to_string(), "code": "gb.ind.employment"}),
		),
		(
			"setLineTax",
			json!({"transactionLineId": their_line.id.to_string(), "taxCategoryCode": "gb.ind.employment"}),
		),
	] {
		assert_eq!(
			code(book.call(method, args).await),
			"ForbiddenException",
			"{method}"
		);
	}
	// The owner still reads their own books.
	assert!(
		book.call_as(stranger, "getProfile", json!({"entityId": id}))
			.await
			.is_ok()
	);
	assert_eq!(profile_count(&book, &other).await, 0);
}

#[tokio::test]
async fn without_a_profile_get_profile_is_null() {
	let book = Book::new().await;
	assert_eq!(get(&book, &book.entity).await.unwrap(), Value::Null);
}

#[tokio::test]
async fn without_a_profile_categories_and_report_are_not_found() {
	let book = Book::new().await;
	let args = json!({"entityId": book.entity.id.to_string()});
	assert_eq!(
		code(book.call("listCategories", args.clone()).await),
		"NotFoundException"
	);
	assert_eq!(
		code(book.call("getReport", args).await),
		"NotFoundException"
	);
}

#[tokio::test]
async fn a_saved_profile_round_trips() {
	let book = Book::new().await;
	let saved = book.save_profile(&book.entity).await.unwrap();
	let loaded = get(&book, &book.entity).await.unwrap();
	assert_eq!(loaded["id"], saved["id"]);
	assert_eq!(loaded["profileJson"], saved["profileJson"]);
	assert_eq!(loaded["entityId"], json!(book.entity.id.to_string()));
	let json = stored(&saved);
	assert_eq!(json["jurisdiction"], "GB");
	assert_eq!(json["entityKind"], "individual");
}

#[tokio::test]
async fn a_forged_identity_is_rewritten_from_the_entity() {
	let book = Book::new().await;
	let saved = book
		.save_profile_json(
			&book.entity,
			&json!({
				"jurisdiction": "US",
				"entityKind": "company",
				"scottishTaxpayer": true,
				"notAField": "dropped",
			})
			.to_string(),
		)
		.await
		.unwrap();
	let json = stored(&saved);
	assert_eq!(json["jurisdiction"], "GB");
	assert_eq!(json["entityKind"], "individual");
	assert_eq!(json["scottishTaxpayer"], true);
	assert!(!json.contains_key("notAField"));
	assert_eq!(json["accountingPeriodEndMonth"], 4);
	assert_eq!(json["accountingPeriodEndDay"], 5);
}

#[tokio::test]
async fn jurisdiction_and_kind_parameters_cannot_disagree() {
	let book = Book::new().await;
	let id = book.entity.id.to_string();
	for (jurisdiction, kind) in [
		("US", "individual"),
		("GB", "company"),
		("GB", "partnership"),
	] {
		let result = book
			.call(
				"saveProfile",
				json!({"entityId": id, "jurisdiction": jurisdiction, "entityKind": kind, "profileJson": "{}"}),
			)
			.await;
		assert_eq!(code(result), "ValidationException", "{jurisdiction} {kind}");
	}
	assert_eq!(profile_count(&book, &book.entity).await, 0);
}

#[tokio::test]
async fn an_unsupported_entity_country_has_no_fallback() {
	let book = Book::new().await;
	let elsewhere = book
		.add_entity(Spec {
			name: "Elsewhere",
			country: "ZZ",
			..Spec::default()
		})
		.await;
	let saved = book.save_profile_json(&elsewhere, "{}").await;
	assert!(message(saved).contains("No tax rules are available for ZZ"));
	assert_eq!(code(get(&book, &elsewhere).await), "ValidationException");
}

#[tokio::test]
async fn malformed_json_is_rejected_without_storing_a_default() {
	let book = Book::new().await;
	for raw in ["{not-json", "[]"] {
		assert_eq!(
			code(book.save_profile_json(&book.entity, raw).await),
			"ValidationException",
			"{raw}"
		);
	}
	assert_eq!(profile_count(&book, &book.entity).await, 0);
}

#[tokio::test]
async fn a_malformed_stored_profile_fails_instead_of_defaulting() {
	let book = Book::new().await;
	book.save_profile(&book.entity).await.unwrap();
	let mut row = TaxProfileRow::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.one(&book.state.db)
		.await
		.unwrap();
	row.profile_json = "{broken".into();
	row.save(&book.state.db).await.unwrap();
	assert_eq!(code(get(&book, &book.entity).await), "ValidationException");
}

#[tokio::test]
async fn a_fiscal_year_change_rewrites_the_stored_profile_on_read() {
	let book = Book::new().await;
	let company = book
		.add_entity(Spec {
			name: "Company",
			kind: EntityKind::Company,
			year_end: (3, 31),
			..Spec::default()
		})
		.await;
	book.save_profile_json(
		&company,
		&json!({"jurisdiction": "GB", "entityKind": "company", "accountingPeriodEndMonth": 12, "accountingPeriodEndDay": 12})
			.to_string(),
	)
	.await
	.unwrap();
	let company = book
		.edit(&company, |e| {
			e.fiscal_year_end_month = 6;
			e.fiscal_year_end_day = 30;
		})
		.await;
	let json = stored(&get(&book, &company).await.unwrap());
	assert_eq!(json["accountingPeriodEndMonth"], 6);
	assert_eq!(json["accountingPeriodEndDay"], 30);
}

#[tokio::test]
async fn a_country_and_kind_change_rewrites_identity_on_read() {
	let book = Book::new().await;
	book.save_profile_json(
		&book.entity,
		&json!({"jurisdiction": "GB", "entityKind": "individual", "scottishTaxpayer": true, "salesTaxRegistered": true})
			.to_string(),
	)
	.await
	.unwrap();
	// As an earlier release stored it, when a budget had one profile and it
	// was for whatever country the budget is in.
	let mut row = TaxProfileRow::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.one(&book.state.db)
		.await
		.unwrap();
	row.country_code = None;
	row.save(&book.state.db).await.unwrap();
	let entity = book
		.edit(&book.entity, |e| {
			e.country_code = "US".into();
			e.kind = "company".into();
		})
		.await;
	let json = stored(&get(&book, &entity).await.unwrap());
	assert_eq!(json["jurisdiction"], "US");
	assert_eq!(json["entityKind"], "company");
	assert_eq!(json["salesTaxRegistered"], true);
	assert!(!json.contains_key("scottishTaxpayer"));
	assert!(matches!(
		TaxProfile::from_json_for(TaxJurisdiction::Us, &json).unwrap(),
		TaxProfile::Us(_)
	));
}

#[tokio::test]
async fn the_updated_time_moves_on_every_save() {
	let book = Book::new().await;
	let first = book.save_profile(&book.entity).await.unwrap();
	// Push the stored stamp into the past so the next save must move it.
	let mut row = TaxProfileRow::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.one(&book.state.db)
		.await
		.unwrap();
	let old = at(2020, 1, 1);
	row.updated_at = old;
	row.save(&book.state.db).await.unwrap();
	let second = book.save_profile(&book.entity).await.unwrap();
	let updated: chrono::DateTime<chrono::Utc> =
		second["updatedAt"].as_str().unwrap().parse().unwrap();
	assert!(updated > old);
	assert_eq!(second["createdAt"], first["createdAt"]);
	assert_eq!(second["id"], first["id"]);
}

#[tokio::test]
async fn concurrent_saves_leave_exactly_one_row() {
	let book = Book::new().await;
	let saves = (0..12).map(|index| {
		let json = json!({"scottishTaxpayer": index % 2 == 0}).to_string();
		let book = &book;
		async move { book.save_profile_json(&book.entity, &json).await }
	});
	for result in futures_util::future::join_all(saves).await {
		result.unwrap();
	}
	assert_eq!(profile_count(&book, &book.entity).await, 1);
	assert_ne!(get(&book, &book.entity).await.unwrap(), Value::Null);
}

#[tokio::test]
async fn an_archived_entity_rejects_a_profile() {
	let book = Book::new().await;
	let entity = book
		.edit(&book.entity, |e| e.archived_at = Some(super::frozen()))
		.await;
	assert_eq!(
		code(book.save_profile(&entity).await),
		"ValidationException"
	);
	assert_eq!(profile_count(&book, &entity).await, 0);
}

#[tokio::test]
async fn categories_are_only_those_of_the_entity_kind() {
	let book = Book::new().await;
	let company = book
		.add_entity(Spec {
			name: "Company",
			kind: EntityKind::Company,
			..Spec::default()
		})
		.await;
	book.save_profile(&book.entity).await.unwrap();
	book.save_profile(&company).await.unwrap();
	let codes = |list: Value| -> Vec<String> {
		list.as_array()
			.unwrap()
			.iter()
			.map(|c| c["code"].as_str().unwrap().to_owned())
			.collect()
	};
	let personal = codes(
		book.call(
			"listCategories",
			json!({"entityId": book.entity.id.to_string()}),
		)
		.await
		.unwrap(),
	);
	let business = codes(
		book.call(
			"listCategories",
			json!({"entityId": company.id.to_string()}),
		)
		.await
		.unwrap(),
	);
	assert!(personal.contains(&"gb.ind.employment".to_owned()));
	assert!(!personal.contains(&"gb.co.turnover".to_owned()));
	assert!(business.contains(&"gb.co.turnover".to_owned()));
	assert!(!business.contains(&"gb.ind.employment".to_owned()));
}

#[tokio::test]
async fn an_envelope_default_rejects_unknown_or_foreign_kind_codes() {
	let book = Book::new().await;
	book.save_profile(&book.entity).await.unwrap();
	let envelope = book.envelope(&book.entity, "Bills").await;
	for bad in ["gb.unknown", "gb.co.turnover"] {
		let result = book
			.call(
				"setEnvelopeTaxCategory",
				json!({"envelopeId": envelope.id.to_string(), "code": bad}),
			)
			.await;
		assert_eq!(code(result), "ValidationException", "{bad}");
	}
}

#[tokio::test]
async fn an_archived_entity_rejects_an_envelope_default() {
	let book = Book::new().await;
	book.save_profile(&book.entity).await.unwrap();
	let envelope = book.envelope(&book.entity, "Bills").await;
	book.edit(&book.entity, |e| e.archived_at = Some(super::frozen()))
		.await;
	let result = book
		.call(
			"setEnvelopeTaxCategory",
			json!({"envelopeId": envelope.id.to_string(), "code": "gb.ind.employment"}),
		)
		.await;
	assert_eq!(code(result), "ValidationException");
	let stored = Envelope::query()
		.filter(|e| e.id.eq(envelope.id))
		.one(&book.state.db)
		.await
		.unwrap();
	assert_eq!(stored.tax_category_code, None);
}

#[tokio::test]
async fn an_individual_cannot_link_another_personal_entity() {
	let book = Book::new().await;
	let linked = book
		.add_entity(Spec {
			name: "Other personal",
			..Spec::default()
		})
		.await;
	let individual = book
		.add_entity(Spec {
			name: "Individual with link",
			linked: Some(linked.id),
			..Spec::default()
		})
		.await;
	assert_eq!(
		code(book.save_profile(&individual).await),
		"ValidationException"
	);
}

#[tokio::test]
async fn a_sole_trader_must_link_an_individual() {
	let book = Book::new().await;
	let company = book.add_entity(Spec::kind(EntityKind::Company)).await;
	let business = book
		.add_entity(Spec {
			linked: Some(company.id),
			..Spec::kind(EntityKind::SoleTrader)
		})
		.await;
	assert_eq!(
		code(book.save_profile(&business).await),
		"ValidationException"
	);
}

#[tokio::test]
async fn a_sole_trader_must_link_the_same_country() {
	let book = Book::new().await;
	let personal = book.add_entity(Spec::us()).await;
	let business = book
		.add_entity(Spec {
			linked: Some(personal.id),
			..Spec::kind(EntityKind::SoleTrader)
		})
		.await;
	assert_eq!(
		code(book.save_profile(&business).await),
		"ValidationException"
	);
}

#[tokio::test]
async fn another_owners_personal_entity_cannot_be_linked() {
	let book = Book::new().await;
	let (_, theirs) = book.stranger(Spec::default()).await;
	let business = book
		.add_entity(Spec {
			linked: Some(theirs.id),
			..Spec::kind(EntityKind::SoleTrader)
		})
		.await;
	assert_eq!(
		code(book.save_profile(&business).await),
		"ForbiddenException"
	);
}

#[tokio::test]
async fn an_owned_individual_in_the_same_country_can_be_linked() {
	let book = Book::new().await;
	let business = book
		.add_entity(Spec {
			linked: Some(book.entity.id),
			..Spec::kind(EntityKind::SoleTrader)
		})
		.await;
	let saved = book.save_profile(&business).await.unwrap();
	assert_eq!(saved["entityId"], json!(business.id.to_string()));
	assert_eq!(stored(&saved)["entityKind"], "soleTrader");
}

#[tokio::test]
async fn a_us_profile_keeps_its_fields() {
	let book = Book::new().await;
	let entity = book.add_entity(Spec::us()).await;
	let profile = json!({
		"jurisdiction": "US",
		"entityKind": "individual",
		"filingStatus": "qualifyingSurvivingSpouse",
		"homeOfficeMethod": "regular",
		"specifiedServiceTrade": true,
		"foreignEarnedIncomeExclusionMinor": 500000,
		"taxpayer65OrOlder": true,
		"spouse65OrOlder": true,
		"dependents": [
			{"underSeventeen": true, "hasValidSsn": true},
			{"underSeventeen": false, "hasValidSsn": false},
		],
	});
	let saved = book
		.save_profile_json(&entity, &profile.to_string())
		.await
		.unwrap();
	let json = stored(&saved);
	assert_eq!(json["filingStatus"], "qualifyingSurvivingSpouse");
	assert_eq!(json["homeOfficeMethod"], "regular");
	assert_eq!(json["specifiedServiceTrade"], true);
	assert_eq!(json["foreignEarnedIncomeExclusionMinor"], 500000);
	let dependents = json["dependents"].as_array().unwrap();
	assert_eq!(dependents.len(), 2);
	assert_eq!(dependents[0]["hasValidSsn"], true);
	assert_eq!(dependents[1]["hasValidSsn"], false);
}

#[tokio::test]
async fn a_nigerian_profile_keeps_its_fields() {
	let book = Book::new().await;
	let entity = book
		.add_entity(Spec {
			name: "Lagos Ltd",
			country: "NG",
			currency: "NGN",
			kind: EntityKind::Company,
			..Spec::default()
		})
		.await;
	let profile = json!({"smallCompanyCeiling": "ntaaIntended", "mneGroupMember": true});
	let json = stored(
		&book
			.save_profile_json(&entity, &profile.to_string())
			.await
			.unwrap(),
	);
	assert_eq!(json["smallCompanyCeiling"], "ntaaIntended");
	assert_eq!(json["mneGroupMember"], true);
}

#[tokio::test]
async fn a_german_profile_keeps_its_fields() {
	let book = Book::new().await;
	let entity = book
		.add_entity(Spec {
			name: "Freelance",
			country: "DE",
			currency: "EUR",
			kind: EntityKind::SoleTrader,
			..Spec::default()
		})
		.await;
	let mut input = TaxProfile::default_for(TaxJurisdiction::De, EntityKind::SoleTrader).to_json();
	for (key, value) in [
		("churchTax", json!(true)),
		("churchTaxState", json!("bayern")),
		("einkunftsArt", json!("freiberuflich")),
		("children", json!(2)),
		("statutoryPensionMinor", json!(600000)),
		("previousYearTurnoverMinor", json!(2000000)),
		("commuteKmOneWay", json!(18)),
		("commuteDays", json!(210)),
	] {
		input.insert(key.into(), value);
	}
	let json = stored(
		&book
			.save_profile_json(&entity, &Value::Object(input.clone()).to_string())
			.await
			.unwrap(),
	);
	assert_eq!(json, input);
}
