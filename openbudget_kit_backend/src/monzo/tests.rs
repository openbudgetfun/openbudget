//! Monzo linked and read over HTTP, from a fake one, against a budget used
//! through its real routes.
//!
//! Every scenario runs on SQLite here and, from [`postgres`], on the
//! database production uses.

mod fake;
mod scenarios;

#[cfg(feature = "history-rehearsal")]
mod postgres;

use axum::http::HeaderValue;
use axum::http::header;
use openbudget_db::Db;
use openbudget_db::EntityMember;
use openbudget_db::NewEntity;
use openbudget_db::NewEntityMember;
use openbudget_db::Transaction;

use self::fake::Monzo;
use self::fake::paid;
use self::fake::with;
use super::*;

const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
const ORIGIN: &str = "https://app.openbudget.test";

macro_rules! on_sqlite {
	($($name:ident),+ $(,)?) => {
		$(
			#[tokio::test]
			async fn $name() {
				Box::pin(scenarios::$name(Home::new().await)).await;
			}
		)+
	};
}

/// Every scenario, so neither database can be left without one.
macro_rules! every_scenario {
	($run:ident) => {
		$run!(
			monzo_updates_the_account_the_person_named,
			the_server_waits_for_the_approval_by_itself,
			a_forged_reused_or_late_sign_in_is_refused,
			nobody_else_can_use_a_connection,
			only_people_the_server_names_can_link,
			an_approval_that_never_comes_ends_it,
			an_interrupted_first_read_goes_on_where_it_stopped,
			a_first_read_cut_off_by_monzo_is_finished_by_connecting_again,
			reads_at_once_spend_a_refresh_token_once,
			a_token_given_to_a_connection_that_went_is_ended,
			a_call_from_monzo_only_says_to_look,
			access_ends_and_comes_back_without_gaps_or_duplicates,
			pots_declined_pending_and_foreign_payments,
			each_account_counts_only_its_own_pots,
			a_list_that_comes_newest_first_is_read_whole,
			a_payment_made_during_a_read_is_in_the_balance_or_waits,
			a_balance_is_never_newer_than_a_payment_it_lacks,
			a_payment_counts_once_where_the_day_is_ahead_of_london,
			a_payment_counts_once_where_the_day_is_behind_london,
			a_client_that_cannot_stay_connected_is_refused,
			connecting_anew_takes_up_the_same_account,
			no_secret_is_answered_exported_or_left_behind,
			leaving_logs_out_even_when_monzo_is_down_at_first,
			a_person_who_leaves_a_budget_takes_their_monzo,
			deleting_an_account_ends_the_monzo_in_its_own_budget,
			a_person_who_left_leaves_no_client_behind,
			the_schedule_ends_a_monzo_exactly_when_its_person_cannot_edit,
			another_client_never_breaks_a_link_that_works,
			a_server_with_the_wrong_key_rests_between_tries,
			the_schedule_reads_what_is_due,
			one_press_updates_from_monzo_and_reconciles,
			a_joint_account_two_people_see_is_added_once,
		);
	};
}
#[cfg(feature = "history-rehearsal")]
use every_scenario;

every_scenario!(on_sqlite);

/// London's day ends an hour earlier by UTC in summer.
#[test]
fn a_payment_is_dated_by_the_day_in_london() {
	for (at, day) in [
		("2026-12-29T23:59:59.999Z", "2026-12-29"),
		("2026-12-30T00:00:00Z", "2026-12-30"),
		("2026-06-30T22:59:59.999Z", "2026-06-30"),
		("2026-06-30T23:00:00Z", "2026-07-01"),
	] {
		assert_eq!(day_in_london(at.parse().unwrap()).to_string(), day, "{at}");
	}
}

struct Person {
	user: User,
	headers: HeaderMap,
}

/// A person with a budget and a Monzo of their own.
struct Home {
	state: BackendState,
	monzo: Monzo,
	me: Person,
	/// The address of someone else the server lets link a Monzo.
	friend: String,
	entity: Id<Entity>,
}

fn server(db: Db, monzo: &Monzo, allowed: String) -> BackendState {
	let address = monzo.address.clone();
	BackendState::new_with_providers(db, ORIGIN, b"synthetic-monzo-test-key", None, move |name| {
		match name {
			"MONZO_ALLOWED_EMAILS" => Some(allowed.clone()),
			"MONZO_TOKEN_ENCRYPTION_KEY" => Some(KEY.into()),
			"MONZO_BASE_URL" | "MONZO_AUTH_URL" => Some(address.clone()),
			"OPENBUDGET_SELF_SERVE_ACCOUNT_DELETION" => Some("true".into()),
			_ => None,
		}
	})
	.unwrap()
}

async fn person(state: &BackendState, email: &str) -> Person {
	let login = Box::pin(crate::api::auth::register_email_password(
		state,
		email,
		"Example-password-ForTests-47!",
		&Default::default(),
	))
	.await
	.unwrap();
	let mut headers = HeaderMap::new();
	headers.insert(
		header::AUTHORIZATION,
		HeaderValue::from_str(&format!("Bearer {}", login.token)).unwrap(),
	);
	Person {
		user: parse_id(&login.auth_user_id, "userId").unwrap(),
		headers,
	}
}

async fn budget(state: &BackendState, owner: User) -> Id<Entity> {
	NewEntity {
		owner_id: owner,
		name: "Household".into(),
		kind: "individual".into(),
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
	.insert(&state.db)
	.await
	.unwrap()
	.id
}

fn address(name: &str) -> String {
	format!("{name}-{}@customer.example", Uuid::new_v4())
}

impl Home {
	async fn new() -> Self {
		Self::on(openbudget_db::open_in_memory().await.unwrap()).await
	}

	async fn on(db: Db) -> Self {
		let (monzo, email, friend) = (Monzo::new().await, address("me"), address("friend"));
		// As a person types it into a setting: other addresses, spaces and
		// capitals.
		let allowed = format!("{friend}, {} ,", email.to_uppercase());
		let state = server(db, &monzo, allowed);
		let me = person(&state, &email).await;
		let entity = budget(&state, me.user).await;
		Self {
			state,
			monzo,
			me,
			friend,
			entity,
		}
	}

	fn config(&self) -> Config {
		Config::load(&self.state).unwrap()
	}

	/// One of the `monzo` methods as `person`, without the wait for the
	/// approval that a real request also starts.
	async fn ask_as(&self, person: &Person, method: &str, args: Value) -> Result<Value> {
		Box::pin(handle(&self.state, person.user, method, &args)).await
	}

	async fn ask(&self, method: &str, args: Value) -> Result<Value> {
		self.ask_as(&self.me, method, args).await
	}

	async fn ok(&self, method: &str, args: Value) -> Value {
		self.ask(method, args)
			.await
			.unwrap_or_else(|error| panic!("monzo/{method}: {error:?}"))
	}

	/// Any request through the real routes.
	async fn route(
		&self,
		person: &Person,
		endpoint: &'static str,
		method: &str,
		args: Value,
	) -> Result<Value> {
		let response = Box::pin(crate::api::dispatch_rpc(
			State(self.state.clone()),
			endpoint,
			method.to_owned(),
			person.headers.clone(),
			Bytes::from(args.to_string()),
		))
		.await?;
		let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
			.await
			.unwrap();
		Ok(serde_json::from_slice(&bytes).unwrap())
	}

	async fn does(&self, endpoint: &'static str, method: &str, args: Value) -> Value {
		self.route(&self.me, endpoint, method, args)
			.await
			.unwrap_or_else(|error| panic!("{endpoint}/{method}: {error:?}"))
	}

	/// A page of the server's, as a browser opens it.
	async fn get(&self, path: &str) -> String {
		use tower::ServiceExt as _;
		let request = axum::http::Request::get(path)
			.body(axum::body::Body::empty())
			.unwrap();
		let response = crate::api::router::<()>(self.state.clone())
			.oneshot(request)
			.await
			.unwrap();
		assert_eq!(response.status(), StatusCode::OK);
		let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
			.await
			.unwrap();
		String::from_utf8(bytes.to_vec()).unwrap()
	}

	/// An account the person made, holding `minor` since `ago` days ago.
	async fn account(&self, minor: i64, ago: i64) -> String {
		let day = (leptoskit_db::now() - chrono::Duration::days(ago)).date_naive();
		let args = json!({
			"entityId": self.entity, "name": "Monzo", "kind": "checking", "currencyCode": "GBP", "onBudget": true,
			"openingBalanceMinor": minor, "openingDate": format!("{day}T00:00:00.000Z"),
		});
		self.does("account", "create", args).await["id"]
			.as_str()
			.unwrap()
			.to_owned()
	}

	fn client(&self) -> Value {
		json!({"entityId": self.entity, "clientId": fake::CLIENT, "clientSecret": fake::SECRET})
	}

	/// Signs in at Monzo and comes back, leaving the approval to come.
	async fn sign_in(&self, args: Value) -> Id<MonzoConnection> {
		let started = self.ok("start", args).await;
		let (state, code) = self.monzo.sign_in(started["url"].as_str().unwrap());
		let done = self
			.ok("complete", json!({"state": state, "code": code}))
			.await;
		assert_eq!(done["status"], "approving");
		assert_eq!(done["id"], started["connectionId"]);
		parse_id(done["id"].as_str().unwrap(), "id").unwrap()
	}

	/// Links Monzo, approves it, and reads everything it has.
	async fn link(&self, account: Option<&str>) -> Id<MonzoConnection> {
		let mut args = self.client();
		args["accountId"] = json!(account);
		let id = self.sign_in(args).await;
		self.monzo.set(|bank| bank.approved = true);
		assert_eq!(self.read(id).await, Read::Done);
		id
	}

	async fn read(&self, id: Id<MonzoConnection>) -> Read {
		Box::pin(read::read(&self.state, &self.config(), id))
			.await
			.unwrap()
	}

	/// Waits until nobody is reading the connection.
	async fn quiet(&self, id: Id<MonzoConnection>) {
		tokio::time::timeout(std::time::Duration::from_secs(20), async {
			while self.row(id).await.unwrap().lease.is_some() {
				tokio::time::sleep(std::time::Duration::from_millis(5)).await;
			}
		})
		.await
		.expect("it is still being read");
	}

	/// Moves the connection's own clock: `change` is given the row.
	async fn edit(&self, id: Id<MonzoConnection>, change: impl FnOnce(&mut MonzoConnection)) {
		let mut row = self.row(id).await.unwrap();
		change(&mut row);
		row.save(&self.state.db).await.unwrap();
	}

	/// Moves everything read so far back to `at`, as if it was read then.
	async fn was_read_at(&self, at: Day) {
		BankFeed::update()
			.filter(|f| f.entity_id.eq(self.entity))
			.set(|f| f.balance_at, Some(at))
			.run(&self.state.db)
			.await
			.unwrap();
		BankEntry::update()
			.filter(|b| b.entity_id.eq(self.entity))
			.set(|b| b.created_at, at)
			.run(&self.state.db)
			.await
			.unwrap();
	}

	async fn row(&self, id: Id<MonzoConnection>) -> Option<MonzoConnection> {
		MonzoConnection::query()
			.filter(|c| c.id.eq(id))
			.first(&self.state.db)
			.await
			.unwrap()
	}

	async fn connections(&self) -> Vec<Value> {
		let shown = self
			.ok("connections", json!({"entityId": self.entity}))
			.await;
		shown.as_array().unwrap().clone()
	}

	async fn feeds(&self) -> Vec<Value> {
		let feeds = self
			.does("bankFeed", "list", json!({"entityId": self.entity}))
			.await;
		feeds.as_array().unwrap().clone()
	}

	async fn balance(&self, account: &str) -> i64 {
		let stored = self
			.does("account", "get", json!({"accountId": account}))
			.await["balanceMinor"]
			.as_i64()
			.unwrap();
		let counted: i64 = self
			.rows(account)
			.await
			.iter()
			.filter(|t| t.kind != openbudget_db::HISTORY)
			.map(|t| t.amount_minor)
			.sum();
		assert_eq!(
			stored, counted,
			"the balance is not what its rows add up to"
		);
		stored
	}

	async fn rows(&self, account: &str) -> Vec<Transaction> {
		Transaction::query()
			.filter(|t| {
				t.account_id
					.eq(parse_id::<Account>(account, "accountId").unwrap())
			})
			.order_by(|t| t.date.asc())
			.all(&self.state.db)
			.await
			.unwrap()
	}

	/// The names of what Monzo brought, oldest first.
	async fn brought(&self) -> Vec<String> {
		let mut entries = BankEntry::query()
			.filter(|b| b.entity_id.eq(self.entity))
			.order_by(|b| b.date.asc())
			.order_by(|b| b.created_at.asc())
			.all(&self.state.db)
			.await
			.unwrap();
		entries.sort_by_key(|b| (b.date, b.external_id.clone()));
		entries.into_iter().map(|b| b.external_id).collect()
	}

	async fn entry(&self, id: &str) -> Option<BankEntry> {
		BankEntry::query()
			.filter(|b| b.entity_id.eq(self.entity) & b.external_id.eq(id.to_owned()))
			.first(&self.state.db)
			.await
			.unwrap()
	}

	/// Someone who shares this budget.
	async fn member(&self, role: &str) -> Person {
		let member = person(&self.state, &address("member")).await;
		NewEntityMember {
			entity_id: self.entity,
			user_id: member.user,
			role: role.into(),
			invited_by_id: Some(self.me.user),
		}
		.insert(&self.state.db)
		.await
		.unwrap();
		member
	}
}
