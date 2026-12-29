//! PostgreSQL lock tests for agent access, membership and emailed codes,
//! run serially in a disposable rehearsal database: the access-token cap
//! holds under concurrent creation, a removed member's write is refused even
//! by a server whose cache still holds the membership, concurrent guesses at
//! an emailed code compare at most five codes and match once, wrong guesses
//! at an address's codes stop at its budget, and a finish token works once.
//!
//! Each test holds the guarding lock until the racers queue behind it, for at
//! most a few seconds, then asserts what they did: without the guard the
//! racers do not queue and the outcome is wrong.

use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentAccessToken;
use openbudget_db::Db;
use openbudget_db::EntityMember;
use openbudget_db::Id;
use openbudget_db::NewEntity;
use openbudget_db::NewEntityMember;
use openbudget_db::Read;
use openbudget_db::Statement;
use openbudget_db::Value;
use serde_json::json;
use tower::ServiceExt;

use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

async fn database() -> Db {
	// Sole database transport is the private Unix socket created by the harness.
	let folder = std::env::var("HISTORY_SOCKET").unwrap();
	let token = folder.strip_prefix("/tmp/native-history-").unwrap();
	assert!(
		!token.is_empty()
			&& token
				.bytes()
				.all(|c| c.is_ascii_alphanumeric() || c == b'_')
	);
	let directory = std::path::Path::new(&folder);
	assert_eq!(directory.canonicalize().unwrap(), directory);
	let name = std::env::var("HISTORY_DB").unwrap();
	let suffix = name.strip_prefix("synthetic_history_").unwrap();
	assert!(suffix.len() == 32 && suffix.bytes().all(|c| c.is_ascii_hexdigit()));
	let socket = folder.replace('/', "%2F");
	let url = format!("postgres://synthetic@{socket}:5432/{name}?sslmode=disable");
	openbudget_db::connect_and_migrate(&url, 30).await.unwrap()
}

/// Waits, for at most a few seconds, until `count` statements matching
/// `pattern` wait for a lock. Racers that do not queue, because nothing
/// guards them, are left to run, and the test's assertions catch them.
async fn waiting(db: &Db, pattern: &str, count: i64) {
	let sql = "SELECT count(*) FROM pg_stat_activity
        WHERE datname=current_database() AND wait_event_type='Lock' AND query LIKE $1";
	let _ = tokio::time::timeout(std::time::Duration::from_secs(3), async {
		loop {
			let rows = db
				.fetch(Statement::new(sql, vec![Value::Text(pattern.into())]))
				.await
				.unwrap();
			if rows[0][0] == Value::Int(count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await;
}

fn state(db: &Db) -> BackendState {
	BackendState::new(db.clone(), "https://app.openbudget.test", b"synthetic-race-key", None).unwrap()
}

async fn person(state: &BackendState) -> (String, Id<AuthAccount>) {
	let email = format!("race-{}@example.com", uuid::Uuid::new_v4().simple());
	let registered = crate::api::auth::register_email_password(
		state,
		&email,
		"Example-password-ForTests-47!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	(
		registered.token,
		Id::from_uuid(uuid::Uuid::parse_str(&registered.auth_user_id).unwrap()),
	)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn concurrent_token_creation_never_passes_ten_unrevoked_tokens() {
	let db = database().await;
	let state = state(&db);
	let (_, user) = person(&state).await;
	for index in 0..9 {
		crate::api::agent_tokens::create(&db, user, &format!("Client {index}"), false, false)
			.await
			.unwrap();
	}
	let gate = db.begin().await.unwrap();
	gate.fetch(Statement::new(
		"SELECT id FROM \"auth\".\"accounts\" WHERE id=$1 FOR UPDATE",
		vec![Value::Uuid(user.uuid())],
	))
	.await
	.unwrap();
	let creators: Vec<_> = (0..3)
		.map(|index| {
			let db = db.clone();
			tokio::spawn(async move {
				crate::api::agent_tokens::create(&db, user, &format!("Racer {index}"), true, false).await
			})
		})
		.collect();
	waiting(&db, "%auth%accounts%FOR UPDATE%", 3).await;
	gate.commit().await.unwrap();

	let mut created = 0;
	for creator in creators {
		match creator.await.unwrap() {
			Ok(_) => created += 1,
			Err(error) => assert_eq!(error.code, "ValidationException"),
		}
	}
	assert_eq!(created, 1);
	let active = AgentAccessToken::query()
		.filter(|t| t.user_id.eq(user) & t.revoked_at.is_null())
		.count(&db)
		.await
		.unwrap();
	assert_eq!(active, 10);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_removed_member_cannot_write_through_a_server_that_cached_the_membership() {
	let db = database().await;
	// Two servers on one database, each with its own membership cache.
	let first = state(&db);
	let second = state(&db);
	let (_, owner) = person(&first).await;
	let (session, member) = person(&first).await;
	let entity = NewEntity {
		owner_id: owner,
		name: "Shared".into(),
		kind: "company".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: 0,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(&db)
	.await
	.unwrap();
	NewEntityMember {
		entity_id: entity.id,
		user_id: member,
		role: "editor".into(),
		invited_by_id: None,
	}
	.insert(&db)
	.await
	.unwrap();

	// The first server caches the membership while serving a read.
	crate::api::state::as_cached_read(first.require_entity(member, entity.id, RoleLevel::Viewer))
		.await
		.unwrap();

	// The second server removes the member and commits.
	let removal = second.db.begin().await.unwrap();
	EntityMember::query()
		.filter(|m| m.entity_id.eq(entity.id) & m.user_id.eq(member))
		.delete(&removal)
		.await
		.unwrap();
	removal.commit().await.unwrap();

	// A write through the first server is refused.
	let api = crate::api::router::<()>(first.clone());
	let response = api
		.oneshot(
			Request::post("/category/create")
				.header(header::AUTHORIZATION, format!("Bearer {session}"))
				.header(header::CONTENT_TYPE, "application/json")
				.body(Body::from(
					json!({"entityId": entity.id.to_string(), "name": "After removal"}).to_string(),
				))
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(response.status(), StatusCode::FORBIDDEN);
	assert!(
		first
			.require_entity(member, entity.id, RoleLevel::Editor)
			.await
			.is_err()
	);
	// Outside a read-only request, even a read checks the database.
	assert!(
		first
			.require_entity(member, entity.id, RoleLevel::Viewer)
			.await
			.is_err()
	);
}

async fn code_request(state: &BackendState, code: &str) -> uuid::Uuid {
	let email = format!("race-{}@example.com", uuid::Uuid::new_v4().simple());
	crate::api::auth::email_codes::store(state, "register", &email, code)
		.await
		.unwrap()
}

/// Holds the request's row lock until `racers` checks wait behind it.
async fn guesses(
	db: &Db,
	state: &BackendState,
	id: uuid::Uuid,
	guess: &'static str,
	racers: usize,
) -> Vec<crate::api::auth::email_codes::Checked> {
	let gate = db.begin().await.unwrap();
	gate.fetch(Statement::new(
		"SELECT id FROM \"email_code\" WHERE id=$1 FOR UPDATE",
		vec![Value::Uuid(id)],
	))
	.await
	.unwrap();
	let checks: Vec<_> = (0..racers)
		.map(|_| {
			let state = state.clone();
			tokio::spawn(async move {
				crate::api::auth::email_codes::check(&state, id, "register", guess).await
			})
		})
		.collect();
	waiting(db, "%email_code%", i64::try_from(racers).unwrap()).await;
	gate.commit().await.unwrap();
	let mut results = Vec::new();
	for check in checks {
		results.push(check.await.unwrap().unwrap());
	}
	results
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn concurrent_wrong_guesses_never_compare_more_than_five_codes() {
	use crate::api::auth::email_codes::Checked;
	let db = database().await;
	let state = state(&db);
	let id = code_request(&state, "123456").await;
	let results = guesses(&db, &state, id, "000000", 8).await;
	let wrong = results.iter().filter(|r| **r == Checked::Wrong).count();
	let exhausted = results.iter().filter(|r| **r == Checked::Exhausted).count();
	let unknown = results.iter().filter(|r| **r == Checked::Unknown).count();
	assert_eq!(wrong, 4, "{results:?}");
	assert_eq!(exhausted, 1, "{results:?}");
	assert_eq!(unknown, 3, "{results:?}");
	let key: Id<openbudget_db::AuthEmailCode> = Id::from_uuid(id);
	let left = openbudget_db::AuthEmailCode::query()
		.filter(|r| r.id.eq(key))
		.count(&db)
		.await
		.unwrap();
	assert_eq!(left, 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn concurrent_right_guesses_match_only_once() {
	use crate::api::auth::email_codes::Checked;
	let db = database().await;
	let state = state(&db);
	let id = code_request(&state, "654321").await;
	let results = guesses(&db, &state, id, "654321", 4).await;
	let matched = results
		.iter()
		.filter(|r| matches!(r, Checked::Matched(_)))
		.count();
	let used = results.iter().filter(|r| **r == Checked::Used).count();
	assert_eq!(matched, 1, "{results:?}");
	assert_eq!(used, 3, "{results:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_finish_token_used_concurrently_finishes_once() {
	use crate::api::auth::email_codes::Checked;
	let db = database().await;
	let state = state(&db);
	let id = code_request(&state, "777777").await;
	let Checked::Matched(token) = crate::api::auth::email_codes::check(&state, id, "register", "777777")
		.await
		.unwrap()
	else {
		panic!("the code should match");
	};
	let gate = db.begin().await.unwrap();
	gate.fetch(Statement::new(
		"SELECT id FROM \"email_code\" WHERE id=$1 FOR UPDATE",
		vec![Value::Uuid(id)],
	))
	.await
	.unwrap();
	let finishers: Vec<_> = (0..3)
		.map(|_| {
			let state = state.clone();
			let token = token.clone();
			tokio::spawn(async move {
				crate::api::auth::email_codes::finish(&state, "register", &token).await
			})
		})
		.collect();
	waiting(&db, "%DELETE%email_code%", 3).await;
	gate.commit().await.unwrap();
	let mut finished = 0;
	for finisher in finishers {
		if finisher.await.unwrap().unwrap().is_some() {
			finished += 1;
		}
	}
	assert_eq!(finished, 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn concurrent_wrong_guesses_on_two_codes_of_one_address_stop_at_its_budget() {
	use crate::api::auth::email_codes::Checked;
	use crate::api::auth::email_codes::GUESS_BUDGET;
	let db = database().await;
	let state = state(&db);
	let email = format!("race-{}@example.com", uuid::Uuid::new_v4().simple());
	let first = crate::api::auth::email_codes::store(&state, "register", &email, "123456")
		.await
		.unwrap();
	// A second live code for the address, as two sends racing can leave.
	let email_hash = crate::api::auth::email_codes::address_hash(&state.signing_key[..], &email);
	let second = openbudget_db::NewAuthEmailCode {
		kind: "register".into(),
		email_hash: email_hash.clone(),
		email_sealed: "unread".into(),
		code_hash: "unmatched".into(),
		attempts: 0,
		finish_hash: None,
		expires_at: chrono::Utc::now() + chrono::Duration::minutes(15),
	}
	.insert(&db)
	.await
	.unwrap()
	.id
	.uuid();
	// One wrong guess left for the address.
	openbudget_db::AuthEmailGuess::update()
		.filter(|g| g.email_hash.eq(email_hash.clone()))
		.set(|g| g.failures, GUESS_BUDGET - 1)
		.set(|g| g.window_ends_at, chrono::Utc::now() + chrono::Duration::hours(1))
		.run(&db)
		.await
		.unwrap();

	let gate = db.begin().await.unwrap();
	gate.fetch(Statement::new(
		"SELECT id FROM \"email_code_guess\" WHERE email_hash=$1 FOR UPDATE",
		vec![Value::Text(email_hash.clone())],
	))
	.await
	.unwrap();
	let checks: Vec<_> = [first, second, first, second, first, second]
		.into_iter()
		.map(|id| {
			let state = state.clone();
			tokio::spawn(async move {
				crate::api::auth::email_codes::check(&state, id, "register", "000000").await
			})
		})
		.collect();
	waiting(&db, "%auth_email%", 6).await;
	gate.commit().await.unwrap();
	let mut results = Vec::new();
	for check in checks {
		results.push(check.await.unwrap().unwrap());
	}
	let wrong = results.iter().filter(|r| **r == Checked::Wrong).count();
	let limited = results.iter().filter(|r| **r == Checked::Limited).count();
	assert_eq!(wrong, 1, "{results:?}");
	assert_eq!(limited, 5, "{results:?}");
	let failures = openbudget_db::AuthEmailGuess::query()
		.filter(|g| g.email_hash.eq(email_hash.clone()))
		.first(&db)
		.await
		.unwrap()
		.unwrap()
		.failures;
	assert_eq!(failures, GUESS_BUDGET);
}
