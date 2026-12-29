//! Tests ported from the earlier server's guide suites, each under its old
//! file's name.

mod abandoned_turn;
mod agent_chat_complete;
mod agent_endpoint;
mod agent_usage_estimate;
mod budget_view;
mod citation_resolver;
mod context_budget;
mod eval;
mod eval_grader;
mod eval_report;
mod golden_schema;
mod knowledge_cards;
mod knowledge_index;
mod money_guide_citations;
mod money_guide_cost_controls;
mod money_guide_eval;
mod money_guide_prompt;
mod money_guide_read_tools;
mod planning_proposals;
// These need the disposable PostgreSQL that `recovery/rehearse.py` starts.
#[cfg(feature = "history-rehearsal")]
mod postgres;
mod prompt_privacy;
mod reader_usage;
mod search_knowledge;
mod start_year;
mod tax_proposals;

pub mod support {
	//! A fresh in-memory backend, people, budgets and a scripted provider.

	use std::sync::Arc;

	use axum::Router;
	use axum::body::Body;
	use axum::body::to_bytes;
	use axum::http::Request;
	use axum::http::StatusCode;
	use axum::http::header;
	use chrono::Duration;
	use chrono::Utc;
	use leptoskit_auth::Account as AuthAccount;
	use openbudget_db::Entity;
	use openbudget_db::Id;
	use openbudget_db::NewEntitlement;
	use openbudget_db::NewEntity;
	use serde_json::Value;
	use tower::ServiceExt;

	use crate::api::guide::testing::ScriptedTransport;
	use crate::api::guide::transport;
	use crate::api::state::BackendState;

	/// A test key for sealing provider keys: 32 zero bytes, base64.
	pub const SEALING_KEY: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

	/// A backend with the built-in provider and sealing key configured.
	pub async fn state() -> BackendState {
		state_with(|name| match name {
			"OPENCODE_ZEN_API_KEY" => Some("zen-test-key".to_owned()),
			"AGENT_KEY_ENCRYPTION_KEY" => Some(SEALING_KEY.to_owned()),
			_ => None,
		})
		.await
	}

	/// A backend whose settings come from `lookup`.
	pub async fn state_with(lookup: impl Fn(&str) -> Option<String> + Send + Sync + 'static) -> BackendState {
		let db = openbudget_db::open_in_memory().await.expect("database");
		BackendState::new_with_providers(db, "https://app.openbudget.test", b"guide-test-key", None, lookup)
			.expect("state")
	}

	/// Routes the guide's provider calls through `transport`.
	pub fn script(state: &BackendState, transport: &Arc<ScriptedTransport>) {
		transport::install(state, Arc::clone(transport) as Arc<dyn transport::GuideTransport>);
	}

	/// A registered person and their session token.
	/// Runs `future` to completion on a 16 MiB thread. Unoptimised builds keep
	/// every arm of the router and the tool dispatcher in one future, which
	/// overflows a test thread's default stack; the reports and MCP tenancy
	/// tests use the same remedy.
	pub async fn big_stack<F>(future: F) -> F::Output
	where
		F: std::future::Future + Send + 'static,
		F::Output: Send + 'static,
	{
		let runtime = tokio::runtime::Handle::current();
		let (send, receive) = tokio::sync::oneshot::channel();
		let thread = std::thread::Builder::new()
			.stack_size(16 * 1024 * 1024)
			.spawn(move || {
				let _ = send.send(runtime.block_on(future));
			})
			.expect("thread");
		let out = receive.await.expect("big-stack result");
		thread.join().expect("join");
		out
	}

	pub async fn person(state: &BackendState, email: &str) -> (Id<AuthAccount>, String) {
		let state = state.clone();
		let email = email.to_owned();
		let registered = tokio::spawn(async move {
			crate::api::auth::register_email_password(
				&state,
				&email,
				"Example-password-ForTests-47!",
				&leptoskit_auth::RequestInfo::default(),
			)
			.await
			.expect("register")
		})
		.await
		.expect("join");
		let id = Id::from_uuid(uuid::Uuid::parse_str(&registered.auth_user_id).expect("uuid"));
		(id, registered.token)
	}

	pub async fn user(state: &BackendState, email: &str) -> Id<AuthAccount> {
		person(state, email).await.0
	}

	/// A budget owned by `owner`.
	pub async fn entity_row(state: &BackendState, owner_id: Id<AuthAccount>, name: &str, kind: &str, country: &str) -> Entity {
		let (currency, time_zone, end) = match country {
			"US" => ("USD", "America/New_York", (12, 31)),
			"DE" => ("EUR", "Europe/Berlin", (12, 31)),
			"NG" => ("NGN", "Africa/Lagos", (12, 31)),
			_ => ("GBP", "Europe/London", (4, 5)),
		};
		NewEntity {
			owner_id,
			name: name.into(),
			kind: kind.into(),
			country_code: country.into(),
			base_currency_code: currency.into(),
			time_zone: time_zone.into(),
			accounting_mode: "envelope".into(),
			fiscal_year_end_month: end.0,
			fiscal_year_end_day: end.1,
			include_in_net_worth: true,
			linked_personal_entity_id: None,
			sort_order: 0,
			archived_at: None,
			tax_country_known: true,
		}
		.insert(&state.db)
		.await
		.expect("entity")
	}

	/// An active paid plan for `user_id` with `plan_id`, for 30 days.
	pub async fn subscribe(state: &BackendState, user_id: Id<AuthAccount>, plan_id: &str) {
		let now = Utc::now();
		NewEntitlement {
			user_id,
			source: "stripe".into(),
			external_id: format!("sub_{}", uuid::Uuid::new_v4().simple()),
			status: "active".into(),
			plan_id: Some(plan_id.to_owned()),
			current_period_start: now - Duration::days(1),
			current_period_end: now + Duration::days(29),
			provider_event_at: None,
		}
		.insert(&state.db)
		.await
		.expect("entitlement");
	}

	/// Calls `/agent/<method>` with JSON and returns the status and body.
	pub async fn rpc(state: &BackendState, token: &str, method: &str, args: Value) -> (StatusCode, Value) {
		call(state, token, &format!("/agent/{method}"), args).await
	}

	/// Calls any RPC path with JSON and returns the status and body.
	pub async fn call(state: &BackendState, token: &str, path: &str, args: Value) -> (StatusCode, Value) {
		let router: Router = crate::api::router::<()>(state.clone());
		let request = Request::post(path)
			.header(header::AUTHORIZATION, format!("Bearer {token}"))
			.header(header::CONTENT_TYPE, "application/json")
			.header(header::ACCEPT, "application/json")
			.body(Body::from(args.to_string()))
			.expect("request");
		let response = big_stack(router.oneshot(request)).await.expect("response");
		let status = response.status();
		let bytes = to_bytes(response.into_body(), usize::MAX).await.expect("body");
		(status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
	}

	/// Calls an RPC path that must succeed and returns its body.
	pub async fn ok(state: &BackendState, token: &str, path: &str, args: Value) -> Value {
		let (status, body) = call(state, token, path, args).await;
		assert_eq!(status, StatusCode::OK, "{path}: {body}");
		body
	}

	/// The id string of a JSON row.
	pub fn id_of(row: &Value) -> String {
		row["id"].as_str().expect("id").to_owned()
	}

	/// A category and envelopes named `names` in `entity`, returning the
	/// envelope ids in order.
	pub async fn envelopes(state: &BackendState, token: &str, entity: &Entity, names: &[&str]) -> Vec<String> {
		let eid = entity.id.to_string();
		let category = ok(state, token, "/category/create", serde_json::json!({"entityId": eid, "name": "Everyday"})).await;
		let mut ids = Vec::new();
		for name in names {
			let row = ok(
				state,
				token,
				"/envelope/create",
				serde_json::json!({"entityId": eid, "categoryId": id_of(&category), "name": name}),
			)
			.await;
			ids.push(id_of(&row));
		}
		ids
	}

	/// An on-budget account in `entity`.
	pub async fn account(state: &BackendState, token: &str, entity: &Entity) -> String {
		id_of(
			&ok(
				state,
				token,
				"/account/create",
				serde_json::json!({"entityId": entity.id.to_string(), "name": "Checking", "kind": "checking",
					"currencyCode": entity.base_currency_code, "onBudget": true}),
			)
			.await,
		)
	}

	/// A dated transaction with `lines` and its stored body.
	pub async fn transaction(state: &BackendState, token: &str, account: &str, date: &str, amount: i64, description: &str, lines: Value) -> Value {
		ok(
			state,
			token,
			"/transaction/create",
			serde_json::json!({"input": {
				"accountId": account,
				"date": date,
				"amountMinor": amount,
				"description": description,
				"lines": lines,
			}}),
		)
		.await
	}

	/// Sets one allocation row directly.
	pub async fn allocate(state: &BackendState, entity: &Entity, envelope: &str, month: i32, amount: i64) {
		openbudget_db::NewMonthlyAllocation {
			entity_id: entity.id,
			envelope_id: Id::parse(envelope).expect("envelope"),
			month,
			allocated_minor: amount,
		}
		.insert(&state.db)
		.await
		.expect("allocation");
	}

	/// The stored allocation of `envelope` in `month`; zero without a row.
	pub async fn allocated(state: &BackendState, envelope: &str, month: i32) -> i64 {
		let id: Id<openbudget_db::Envelope> = Id::parse(envelope).expect("envelope");
		openbudget_db::MonthlyAllocation::query()
			.filter(|a| a.envelope_id.eq(id) & a.month.eq(month))
			.first(&state.db)
			.await
			.expect("read")
			.map_or(0, |a| a.allocated_minor)
	}
}
