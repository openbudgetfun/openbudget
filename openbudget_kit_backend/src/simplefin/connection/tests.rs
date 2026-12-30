//! Banks connected with a pasted token, from a made-up provider, against a
//! budget used through its real routes.
//!
//! Every scenario runs on SQLite here and, from [`postgres`], on the
//! database production uses.

mod fake;
mod scenarios;

#[cfg(feature = "history-rehearsal")]
mod postgres;

use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::header;
use openbudget_db::Account;
use openbudget_db::Db;
use openbudget_db::NewEntity;
use openbudget_db::NewEntityMember;
use openbudget_db::Transaction;

use self::fake::Bridge;
use self::fake::HOST;
use self::fake::holds;
use self::fake::paid;
use self::fake::paid_to;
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
			it_is_off_until_the_server_has_its_settings,
			a_pasted_token_becomes_accounts_that_update_themselves,
			a_token_is_claimed_once,
			a_failed_claim_keeps_nothing,
			a_claimed_token_is_kept_when_the_person_closes_the_page,
			the_person_says_what_each_account_is_and_confirms_one_they_have,
			reading_the_same_payments_twice_adds_nothing,
			a_usual_payee_is_filed_and_the_rest_waits_without_a_bank_category,
			one_bad_account_or_failed_bank_stops_no_other,
			two_currencies_are_never_added_together,
			at_most_twelve_requests_a_day,
			a_balance_that_is_days_old_leaves_out_what_was_paid_since,
			a_balance_from_later_in_a_read_is_not_used,
			an_account_that_goes_missing_is_said_unless_it_is_unwanted,
			one_reader_at_a_time,
			nobody_else_can_use_a_connection,
			access_ends_and_a_new_token_goes_on_from_there,
			an_unpaid_subscription_rests_and_comes_back,
			no_secret_is_answered_exported_or_left_behind,
			a_person_who_leaves_a_budget_takes_their_connection,
			deleting_a_budget_or_an_account_deletes_the_address,
			the_schedule_reads_what_is_due_and_rests_after_a_failure,
		);
	};
}
#[cfg(feature = "history-rehearsal")]
use every_scenario;

every_scenario!(on_sqlite);

#[test]
fn a_day_without_a_time_is_that_day_in_america_too() {
	let at = |text: &str| text.parse::<Day>().unwrap();
	for (sent, taken) in [
		("2026-12-29T00:00:00Z", "2026-12-29T12:00:00Z"),
		("2026-12-29T00:00:01Z", "2026-12-29T00:00:01Z"),
		("2026-12-29T12:00:00Z", "2026-12-29T12:00:00Z"),
	] {
		assert_eq!(read::moment(at(sent)), at(taken), "{sent}");
	}
}

#[test]
fn an_account_is_called_after_its_bank_once() {
	for (bank, account, name) in [
		("Example Bank", "Savings", "Example Bank Savings"),
		(
			"Example Bank",
			"EXAMPLE BANK Savings",
			"EXAMPLE BANK Savings",
		),
		("Example Bank", "", "Example Bank"),
		("", "Savings", "Savings"),
		("", "", "Bank account"),
	] {
		assert_eq!(read::title(bank, account), name);
	}
	assert_eq!(read::title("é", &"x".repeat(300)).chars().count(), 100);
}

struct Person {
	user: User,
	headers: HeaderMap,
}

/// A person with a budget, on a server that can reach the provider.
struct Home {
	state: BackendState,
	bridge: Bridge,
	config: Config,
	me: Person,
	entity: Id<Entity>,
}

/// A server with these two settings: the hosts it allows and the key.
fn server(db: Db, hosts: Option<&'static str>, key: Option<&'static str>) -> BackendState {
	BackendState::new_with_providers(db, ORIGIN, b"synthetic-test-key", None, move |name| {
		match name {
			"SIMPLEFIN_ALLOWED_HOSTS" => hosts.map(str::to_owned),
			"SIMPLEFIN_TOKEN_ENCRYPTION_KEY" => key.map(str::to_owned),
			"OPENBUDGET_SELF_SERVE_ACCOUNT_DELETION" => Some("true".into()),
			_ => None,
		}
	})
	.unwrap()
}

async fn person(state: &BackendState, name: &str) -> Person {
	let login = Box::pin(crate::api::auth::register_email_password(
		state,
		&format!("{name}-{}@customer.example", Uuid::new_v4()),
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

async fn join(state: &BackendState, entity: Id<Entity>, user: User, role: &str) {
	NewEntityMember {
		entity_id: entity,
		user_id: user,
		role: role.into(),
		invited_by_id: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
}

impl Home {
	async fn new() -> Self {
		Self::on(openbudget_db::open_in_memory().await.unwrap()).await
	}

	async fn on(db: Db) -> Self {
		// On PostgreSQL the scenarios share one database, one after another.
		SimplefinConnection::query().delete(&db).await.unwrap();
		// The provider is reached through `config`, so nothing here can call
		// a real one: the server's own settings leave it off.
		let state = server(db, None, None);
		let bridge = Bridge::default();
		let me = person(&state, "me").await;
		let entity = budget(&state, me.user).await;
		Self {
			config: bridge.config(HOST),
			state,
			bridge,
			me,
			entity,
		}
	}

	/// One of the `simplefin` methods as `person`, without the read that a
	/// real request also starts.
	async fn ask_as(&self, person: &Person, method: &str, args: Value) -> Result<Value> {
		Box::pin(handle(
			&self.state,
			Some(&self.config),
			person.user,
			method,
			&args,
		))
		.await
	}

	async fn ask(&self, method: &str, args: Value) -> Result<Value> {
		self.ask_as(&self.me, method, args).await
	}

	async fn ok(&self, method: &str, args: Value) -> Value {
		self.ask(method, args)
			.await
			.unwrap_or_else(|error| panic!("simplefin/{method}: {error:?}"))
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
		assert_eq!(response.status(), axum::http::StatusCode::OK);
		let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
			.await
			.unwrap();
		String::from_utf8(bytes.to_vec()).unwrap()
	}

	fn paste(&self, token: &str) -> Value {
		json!({"entityId": self.entity, "token": token})
	}

	/// Connects with a new token, and reads nothing yet.
	async fn connect(&self) -> Id<SimplefinConnection> {
		let made = self.ok("connect", self.paste(&self.bridge.token())).await;
		assert_eq!(
			(&made["status"], &made["mine"]),
			(&json!("reading"), &json!(true))
		);
		id::<SimplefinConnection>(&made, "id").unwrap()
	}

	/// Connects with a new token and reads everything there is.
	async fn link(&self) -> Id<SimplefinConnection> {
		let id = self.connect().await;
		assert_eq!(self.read(id).await, Read::Done);
		self.bridge.asked();
		id
	}

	async fn read(&self, id: Id<SimplefinConnection>) -> Read {
		Box::pin(read::read(&self.state, &self.config, id))
			.await
			.unwrap()
	}

	async fn row(&self, id: Id<SimplefinConnection>) -> Option<SimplefinConnection> {
		SimplefinConnection::query()
			.filter(|c| c.id.eq(id))
			.first(&self.state.db)
			.await
			.unwrap()
	}

	/// Moves the connection's own clock: `change` is given the row.
	async fn edit(
		&self,
		id: Id<SimplefinConnection>,
		change: impl FnOnce(&mut SimplefinConnection),
	) {
		let mut row = self.row(id).await.unwrap();
		change(&mut row);
		row.save(&self.state.db).await.unwrap();
	}

	/// The budget's only connection, as the person sees it.
	async fn shown(&self) -> Value {
		let shown = self
			.ok("connections", json!({"entityId": self.entity}))
			.await;
		assert_eq!(shown.as_array().unwrap().len(), 1);
		shown[0].clone()
	}

	/// What stands in the way, each as its kind and whom it is about.
	async fn problems(&self) -> Vec<(String, String)> {
		let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
		let shown = self.shown().await;
		let problems = shown["problems"].as_array().unwrap();
		problems
			.iter()
			.map(|p| (text(&p["kind"]), text(&p["name"])))
			.collect()
	}

	async fn feeds(&self) -> Vec<Value> {
		let feeds = self
			.does("bankFeed", "list", json!({"entityId": self.entity}))
			.await;
		feeds.as_array().unwrap().clone()
	}

	async fn feed(&self, name: &str) -> Value {
		let feeds = self.feeds().await;
		feeds
			.into_iter()
			.find(|feed| feed["name"] == name)
			.unwrap_or_else(|| panic!("no bank account is called {name}"))
	}

	/// Makes an account of `kind` for the bank account called `name`.
	async fn open(&self, name: &str, kind: &str) -> String {
		let feed = self.feed(name).await;
		let args = json!({"feedId": feed["id"], "kind": kind});
		let opened = self.does("bankFeed", "open", args).await;
		opened["accountId"].as_str().unwrap().to_owned()
	}

	/// An account the person made, holding `minor` since `ago` days ago.
	async fn account(&self, name: &str, minor: i64, ago: i64) -> String {
		let day = (leptoskit_db::now() - chrono::Duration::days(ago)).date_naive();
		let args = json!({
			"entityId": self.entity, "name": name, "kind": "savings", "currencyCode": "GBP", "onBudget": true,
			"openingBalanceMinor": minor, "openingDate": format!("{day}T00:00:00.000Z"),
		});
		self.does("account", "create", args).await["id"]
			.as_str()
			.unwrap()
			.to_owned()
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

	/// The ids of every payment kept, in order.
	async fn brought(&self) -> Vec<String> {
		let mut ids: Vec<_> = BankEntry::query()
			.filter(|b| b.entity_id.eq(self.entity))
			.all(&self.state.db)
			.await
			.unwrap()
			.into_iter()
			.map(|b| b.external_id)
			.collect();
		ids.sort();
		ids
	}

	/// How many connections are stored, whatever state they are in.
	async fn stored(&self) -> u64 {
		SimplefinConnection::query()
			.count(&self.state.db)
			.await
			.unwrap()
	}
}
