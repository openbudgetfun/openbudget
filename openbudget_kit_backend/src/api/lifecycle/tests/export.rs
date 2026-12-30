//! The whole-account export: the link, the document and its limits.


use axum::http::StatusCode;
use axum::http::header;
use chrono::Duration;
use chrono::Utc;
use openbudget_db::Account;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::NewEntityMember;
use openbudget_db::NewTransaction;
use serde_json::Value;
use serde_json::json;

use super::*;
use crate::api::lifecycle::export;
use crate::api::lifecycle::export::Payload;

async fn link(state: &BackendState, person: &Person) -> String {
	ok(rpc(state, Some(&person.token), "settings", "createExportLink", json!({})).await)
		.as_str()
		.expect("link")
		.to_owned()
}

/// The path part of a link.
fn path(link: &str) -> &str {
	link.strip_prefix("https://app.openbudget.test").expect("origin")
}

async fn download(state: &BackendState, link: &str) -> Value {
	let (status, headers, body) = get(state, path(link)).await;
	assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
	assert_eq!(
		headers[header::CONTENT_TYPE],
		"application/json; charset=utf-8"
	);
	assert_eq!(headers[header::CACHE_CONTROL], "no-store");
	assert!(
		headers[header::CONTENT_DISPOSITION]
			.to_str()
			.unwrap()
			.starts_with("attachment; filename=\"openbudget-export-")
	);
	serde_json::from_slice(&body).expect("one valid JSON document")
}

/// Arrays sorted by their rows' text, so documents compare without
/// depending on the order of rows that tie.
fn canonical(value: &Value) -> Value {
	match value {
		Value::Array(rows) => {
			let mut rows: Vec<Value> = rows.iter().map(canonical).collect();
			rows.sort_by_key(|row| row.to_string());
			Value::Array(rows)
		}
		Value::Object(map) => Value::Object(
			map.iter()
				.filter(|(key, _)| key.as_str() != "exportedAt")
				.map(|(key, value)| (key.clone(), canonical(value)))
				.collect(),
		),
		other => other.clone(),
	}
}

async fn spend(state: &BackendState, person: &Person, entity: &Value, description: &str, amount: i64) {
	let entity_id: Id<Entity> = id_of(entity);
	let account = Account::query()
		.filter(|a| a.entity_id.eq(entity_id))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();
	ok(rpc(
		state,
		Some(&person.token),
		"transaction",
		"create",
		json!({"input": {
			"accountId": account.id,
			"date": "2026-06-10",
			"amountMinor": amount,
			"description": description,
			"lines": [{"amountMinor": amount}],
		}}),
	)
	.await);
}

#[tokio::test]
async fn every_owned_budget_comes_in_the_earlier_per_budget_format() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	let friend = sign_up(&state).await;
	let home = create_book(&state, &owner, "Home", "individual").await;
	let work = create_book(&state, &owner, "Work", "soleTrader").await;
	spend(&state, &owner, &home, "Groceries", -4500).await;
	spend(&state, &owner, &work, "Train", -1250).await;
	// A budget the owner only belongs to is not theirs to export.
	let shared = create_book(&state, &friend, "Friend's", "individual").await;
	NewEntityMember {
		entity_id: id_of(&shared),
		user_id: owner.user,
		role: "editor".into(),
		invited_by_id: Some(friend.user),
	}
	.insert(&state.db)
	.await
	.unwrap();

	let link = link(&state, &owner).await;
	assert!(link.starts_with("https://app.openbudget.test/account/export/"));
	assert!(link.ends_with(".json"));
	let document = download(&state, &link).await;

	assert_eq!(document["format"], "openbudget.accountExport");
	assert_eq!(document["exportVersion"], 2);
	assert!(document["exportedAt"].as_str().unwrap().ends_with('Z'));
	assert_eq!(document["files"], export::FILES_NOTE);
	assert!(document["account"].is_object());
	let budgets = document["budgets"].as_array().unwrap();
	assert_eq!(budgets.len(), 2);
	for budget in budgets {
		let id = budget["entity"]["id"].as_str().unwrap();
		assert_ne!(id, shared["id"].as_str().unwrap());
		let earlier: Value = serde_json::from_str(
			ok(rpc(
				&state,
				Some(&owner.token),
				"entity",
				"exportData",
				json!({"entityId": id}),
			)
			.await)
			.as_str()
			.unwrap(),
		)
		.unwrap();
		assert_eq!(earlier["exportVersion"], 2);
		assert_eq!(budget["exportVersion"], 2);
		// The earlier document's fields come first and unchanged; the
		// sections after them are new.
		let earlier_keys: Vec<&String> = earlier.as_object().unwrap().keys().collect();
		let leading: serde_json::Map<String, Value> = budget
			.as_object()
			.unwrap()
			.iter()
			.filter(|(key, _)| earlier_keys.contains(key))
			.map(|(key, value)| (key.clone(), value.clone()))
			.collect();
		assert_eq!(leading.len(), earlier_keys.len());
		assert_eq!(canonical(&Value::Object(leading)), canonical(&earlier));
		for section in export::BUDGET_SECTIONS {
			assert!(budget[section.key].is_array(), "{} in every budget", section.key);
		}
		assert_eq!(budget["transactions"].as_array().unwrap().len(), 2, "the opening balance and the spend");
	}
}

/// The account export says which payments OpenBudget or an app filed and which
/// the person took back, beside the earlier format and never inside it.
#[tokio::test]
async fn what_was_filed_without_asking_is_marked_beside_the_earlier_format() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	let home = create_book(&state, &owner, "Home", "individual").await;
	let entity_id: Id<Entity> = id_of(&home);
	let account = Account::query()
		.filter(|a| a.entity_id.eq(entity_id))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();
	let groceries = Envelope::query()
		.filter(|e| e.entity_id.eq(entity_id))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();
	let call = |endpoint: &'static str, method: &'static str, args: Value| {
		let (state, token) = (state.clone(), owner.token.clone());
		async move { ok(rpc(&state, Some(&token), endpoint, method, args).await) }
	};
	let pay = |date: &'static str, envelope: Option<Id<Envelope>>| {
		call(
			"transaction",
			"create",
			json!({"input": {
				"accountId": account.id, "date": date, "amountMinor": -2000,
				"payeeName": "Corner Shop", "description": "Corner Shop",
				"lines": [{"amountMinor": -2000, "envelopeId": envelope}],
			}}),
		)
	};
	for date in ["2026-06-01", "2026-06-08", "2026-06-15"] {
		pay(date, Some(groceries.id)).await;
	}
	let kept = pay("2026-06-22", None).await["transaction"]["id"].clone();
	let back = pay("2026-06-23", None).await["transaction"]["id"].clone();
	let filed = call("sorting", "fileKnown", json!({"entityId": entity_id})).await;
	assert_eq!(filed["filedCount"], 2, "{filed}");
	call(
		"sorting",
		"undo",
		json!({"entityId": entity_id, "transactionIds": [back]}),
	)
	.await;

	let asked = pay("2026-06-24", None).await["transaction"]["id"].clone();
	let payee = openbudget_db::Payee::query()
		.filter(|p| p.entity_id.eq(entity_id))
		.one(&state.db)
		.await
		.unwrap();
	let args = json!({"entityId": entity_id, "payeeId": payee.id, "envelopeId": groceries.id});
	Box::pin(crate::api::budget::file_by_app(&state, owner.user, &args))
		.await
		.unwrap();

	let document = download(&state, &link(&state, &owner).await).await;
	let budget = &document["budgets"][0];
	let marks = budget["filings"].as_array().unwrap();
	assert_eq!(marks.len(), 3, "the person's own filings carry no mark: {marks:?}");
	let mark = |id: &Value| marks.iter().find(|m| m["transactionId"] == *id).unwrap();
	assert_eq!(mark(&kept)["filing"], "history");
	assert_eq!(mark(&kept)["envelopeId"], json!(groceries.id));
	assert_eq!(mark(&asked)["filing"], "app");
	assert_eq!(mark(&back)["filing"], "undone");
	assert_eq!(mark(&back)["envelopeId"], Value::Null);

	for transaction in budget["transactions"].as_array().unwrap() {
		for line in transaction["lines"].as_array().unwrap() {
			assert!(line.get("filing").is_none(), "the earlier line gained a field: {line}");
		}
	}
	let earlier = call("entity", "exportData", json!({"entityId": entity_id})).await;
	assert!(!earlier.as_str().unwrap().contains("filing"));
}

#[tokio::test]
async fn a_large_budget_is_written_in_pages_in_date_order() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	let home = create_book(&state, &owner, "Home", "individual").await;
	let entity_id: Id<Entity> = id_of(&home);
	let account = Account::query()
		.filter(|a| a.entity_id.eq(entity_id))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();
	let count = export::PAGE * 2 + 1;
	let start = chrono::NaiveDate::from_ymd_opt(2026, 1, 1)
		.unwrap()
		.and_hms_opt(0, 0, 0)
		.unwrap()
		.and_utc();
	for n in 0..count {
		// Several rows share each date, so the id breaks ties across pages.
		let date = start + Duration::days((n % 7) as i64);
		NewTransaction {
			entity_id,
			account_id: account.id,
			date,
			amount_minor: -(n as i64) - 1,
			base_amount_minor: -(n as i64) - 1,
			fx_rate: "1".into(),
			fx_rate_date: date,
			fx_rate_source: "identity".into(),
			kind: "standard".into(),
			status: "cleared".into(),
			flag: None,
			payee_id: None,
			description: format!("Row {n}"),
			memo: None,
			external_id: None,
			recurring_transaction_id: None,
			revision: 0,
		}
		.insert(&state.db)
		.await
		.unwrap();
	}

	let link = link(&state, &owner).await;
	let document = download(&state, &link).await;
	let rows = document["budgets"][0]["transactions"].as_array().unwrap();
	// The opening balance is a transaction too.
	assert_eq!(rows.len(), count + 1);
	let keys: Vec<(String, String)> = rows
		.iter()
		.map(|r| (r["date"].as_str().unwrap().to_owned(), r["id"].as_str().unwrap().to_owned()))
		.collect();
	let mut sorted = keys.clone();
	sorted.sort();
	sorted.dedup();
	assert_eq!(keys, sorted, "ordered by date then id, each row once");
}

#[tokio::test]
async fn an_account_with_no_budgets_exports_an_empty_list() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	let document = download(&state, &link(&state, &owner).await).await;
	assert_eq!(document["budgets"], json!([]));
}

#[tokio::test]
async fn signed_out_callers_get_no_link() {
	let state = new_state().await;
	let refused = rpc(&state, None, "settings", "createExportLink", json!({}))
		.await
		.unwrap_err();
	assert_eq!(refused.code, AUTH_REQUIRED);
}

#[tokio::test]
async fn an_expired_tampered_or_foreign_link_is_not_found() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	create_book(&state, &owner, "Home", "individual").await;
	let key = export::testing::key(&state);

	let expired = Payload {
		user: owner.user,
		expires_at: Utc::now() - Duration::seconds(1),
	}
	.mint(&key);
	let (status, _, _) = get(&state, &format!("/account/export/{expired}.json")).await;
	assert_eq!(status, StatusCode::NOT_FOUND);

	let good = link(&state, &owner).await;
	let token = path(&good)
		.strip_prefix("/account/export/")
		.unwrap()
		.strip_suffix(".json")
		.unwrap();
	let (body, signature) = token.split_once('.').unwrap();
	let mut flipped = signature.as_bytes().to_vec();
	flipped[0] = if flipped[0] == b'A' { b'B' } else { b'A' };
	let tampered = format!("{body}.{}", String::from_utf8(flipped).unwrap());
	let (status, _, _) = get(&state, &format!("/account/export/{tampered}.json")).await;
	assert_eq!(status, StatusCode::NOT_FOUND);

	// Signed with the server key but not for this purpose.
	let foreign = Payload {
		user: owner.user,
		expires_at: Utc::now() + Duration::minutes(5),
	}
	.mint(&state.signing_key);
	let (status, _, _) = get(&state, &format!("/account/export/{foreign}.json")).await;
	assert_eq!(status, StatusCode::NOT_FOUND);

	// Another person's link opens only their own data.
	let other = sign_up(&state).await;
	let theirs = download(&state, &link(&state, &other).await).await;
	assert_eq!(theirs["budgets"], json!([]));
}

#[tokio::test]
async fn a_link_stops_working_once_the_account_is_deleted() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	create_book(&state, &owner, "Home", "individual").await;
	let link = link(&state, &owner).await;
	ok(rpc(&state, Some(&owner.token), "settings", "deleteAccount", json!({})).await);

	let (status, _, _) = get(&state, path(&link)).await;
	assert_eq!(status, StatusCode::NOT_FOUND);
}

fn token_of(link: &str) -> String {
	path(link)
		.strip_prefix("/account/export/")
		.unwrap()
		.to_owned()
}

fn limits(concurrent: usize, deadline_ms: u64, idle_ms: u64) -> export::Limits {
	export::Limits {
		concurrent,
		deadline: std::time::Duration::from_millis(deadline_ms),
		idle: std::time::Duration::from_millis(idle_ms),
	}
}

#[tokio::test]
async fn a_busy_server_asks_to_try_again() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	let token = token_of(&link(&state, &owner).await);

	let none = export::Gate::new(limits(0, 60_000, 60_000));
	let response = export::download_at(&state, &token, Utc::now(), &none).await;
	assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(response.headers()[header::RETRY_AFTER], "60");

	// The place is held for the whole body and given back after it.
	let one = export::Gate::new(limits(1, 60_000, 60_000));
	let response = export::download_at(&state, &token, Utc::now(), &one).await;
	assert_eq!(response.status(), StatusCode::OK);
	assert_eq!(one.running(), 1);
	axum::body::to_bytes(response.into_body(), usize::MAX)
		.await
		.unwrap();
	assert_eq!(one.running(), 0);
}

#[tokio::test]
async fn one_account_runs_one_export_at_a_time() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	let first = token_of(&link(&state, &owner).await);
	let second = token_of(&link(&state, &owner).await);
	let gate = export::Gate::new(export::Limits::SERVER);

	let running = export::download_at(&state, &first, Utc::now(), &gate).await;
	assert_eq!(running.status(), StatusCode::OK);
	let again = export::download_at(&state, &second, Utc::now(), &gate).await;
	assert_eq!(again.status(), StatusCode::SERVICE_UNAVAILABLE);
	assert_eq!(again.headers()[header::RETRY_AFTER], "60");
	// The refusal took no place from anyone else.
	assert_eq!(gate.running(), 1);

	// Someone else's export still runs beside it.
	let other = sign_up(&state).await;
	let theirs = token_of(&link(&state, &other).await);
	let beside = export::download_at(&state, &theirs, Utc::now(), &gate).await;
	assert_eq!(beside.status(), StatusCode::OK);
	drop(beside);

	axum::body::to_bytes(running.into_body(), usize::MAX)
		.await
		.unwrap();
	let after = export::download_at(&state, &second, Utc::now(), &gate).await;
	assert_eq!(after.status(), StatusCode::OK);
	drop(after);
	assert_eq!(gate.running(), 0);
}

#[tokio::test]
async fn a_download_nobody_reads_gives_its_place_back_at_its_deadline() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	create_book(&state, &owner, "Household", "individual").await;
	let other = sign_up(&state).await;
	let gate = export::Gate::new(limits(1, 300, 60_000));

	// Answered, then never read: the body is not polled at all.
	let stalled = export::download_at(&state, &token_of(&link(&state, &owner).await), Utc::now(), &gate).await;
	assert_eq!(stalled.status(), StatusCode::OK);
	let theirs = token_of(&link(&state, &other).await);
	let refused = export::download_at(&state, &theirs, Utc::now(), &gate).await;
	assert_eq!(refused.status(), StatusCode::SERVICE_UNAVAILABLE);

	tokio::time::sleep(std::time::Duration::from_millis(400)).await;
	let admitted = export::download_at(&state, &theirs, Utc::now(), &gate).await;
	assert_eq!(admitted.status(), StatusCode::OK);

	// The stalled download ends unfinished when it is read at last, and
	// gives back nothing that is no longer its own.
	assert!(
		axum::body::to_bytes(stalled.into_body(), usize::MAX)
			.await
			.is_err()
	);
	assert_eq!(gate.running(), 1);
	axum::body::to_bytes(admitted.into_body(), usize::MAX)
		.await
		.unwrap();
	assert_eq!(gate.running(), 0);
}

#[tokio::test]
async fn a_download_that_stops_reading_gives_its_place_back_once_idle() {
	use http_body_util::BodyExt;

	let state = new_state().await;
	let owner = sign_up(&state).await;
	create_book(&state, &owner, "Household", "individual").await;
	let gate = export::Gate::new(limits(1, 60_000, 300));

	let token = token_of(&link(&state, &owner).await);
	let response = export::download_at(&state, &token, Utc::now(), &gate).await;
	let mut body = response.into_body();
	// The client reads the opening, then stops.
	body.frame().await.expect("a first piece").expect("written");
	assert_eq!(gate.running(), 1);

	tokio::time::sleep(std::time::Duration::from_millis(400)).await;
	assert_eq!(gate.running(), 0, "an idle export holds no place");
	// The same person may start again, and the idle download ends.
	let again = export::download_at(&state, &token_of(&link(&state, &owner).await), Utc::now(), &gate).await;
	assert_eq!(again.status(), StatusCode::OK);
	let rest = axum::body::to_bytes(body, usize::MAX).await;
	assert!(rest.is_err());
	assert_eq!(gate.running(), 1, "ending the idle download freed nothing of the new one");
}

#[tokio::test]
async fn a_download_still_reading_is_not_idle() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	create_book(&state, &owner, "Household", "individual").await;
	let gate = export::Gate::new(limits(1, 60_000, 300));

	let response = export::download_at(&state, &token_of(&link(&state, &owner).await), Utc::now(), &gate).await;
	let document: Value =
		serde_json::from_slice(&axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
	assert_eq!(document["budgets"].as_array().unwrap().len(), 1);
}
