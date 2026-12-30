//! A made-up bank, read the way a provider reads a real one, against a
//! budget used through its real routes.
//!
//! Every scenario runs on SQLite here and, from [`postgres`], on the
//! database production uses.

mod scenarios;
mod sorting;

#[cfg(feature = "history-rehearsal")]
mod postgres;

use axum::http::HeaderValue;
use axum::http::header;
use openbudget_db::Db;
use openbudget_db::NewEntity;
use serde_json::json;

use super::*;

/// Runs each scenario of [`scenarios`] on a fresh in-memory database.
macro_rules! on_sqlite {
	($($name:ident),+ $(,)?) => {
		$(
			#[tokio::test]
			async fn $name() {
				Box::pin(scenarios::$name(Book::new().await)).await;
			}
		)+
	};
}

/// Every scenario, so neither database can be left without one.
macro_rules! every_scenario {
	($run:ident) => {
		$run!(
			an_empty_account_starts_from_the_banks_balance,
			a_payment_pending_when_linked_still_moves_the_balance,
			typed_entries_stand_for_the_banks_and_nothing_is_added_twice,
			an_uncertain_match_waits_for_the_person,
			two_years_of_history_change_no_balance_and_no_plan,
			a_pending_payment_settles_higher_and_is_then_reversed,
			what_the_bank_changes_about_history_moves_no_balance,
			an_edited_field_stays_as_the_person_left_it,
			a_reconciled_row_stays_until_it_is_unlocked,
			importing_the_same_again_changes_nothing,
			moving_the_opening_balance_sorts_history_again,
			a_deleted_row_is_not_brought_back_and_a_deleted_account_lets_go,
			linking_again_picks_up_without_duplicates,
			a_reconciled_or_closed_period_holds_new_transactions_back,
			a_missing_exchange_rate_holds_a_transaction_until_it_is_known,
			an_opening_balance_waits_for_the_banks_whole_list,
			one_connection_can_hold_banks_that_share_transaction_ids,
			an_opening_balance_leaves_out_only_what_was_paid_since,
			only_the_right_account_and_person_can_link,
			coded_history_counts_for_tax,
			one_press_reconciles_an_account_its_bank_agrees_with,
			an_entry_a_waiting_payment_might_be_is_not_locked_by_chance,
			a_difference_is_explained_and_never_made_up_without_asking,
			a_bank_only_connects_by_itself_where_it_works_for_this_person,
			a_new_servers_first_lists_can_all_be_asked_for_at_once,
			a_payee_always_in_one_envelope_is_filed_as_it_arrives,
			a_mixed_payee_waits_for_the_person,
			a_missing_envelope_or_a_rule_turned_off_stops_filing,
			a_late_bank_change_keeps_a_filed_payment_in_place,
			what_was_filed_can_be_taken_back,
			what_is_settled_some_other_way_is_never_filed,
			a_reconciled_payment_is_sorted_without_unlocking_it,
			what_an_app_filed_is_not_the_persons_choice,
			a_rule_for_a_hidden_envelope_files_nothing,
			days_are_counted_by_the_calendar,
			another_budget_and_a_viewer_change_nothing,
			the_list_groups_every_account_by_payee,
			a_filing_is_undone_with_the_rule_it_made,
			the_sorted_pile_says_who_filed_and_goes_back_pile_by_pile,
			the_count_on_the_way_in_is_the_lists_own,
			two_thousand_payments_are_sorted_at_once,
		);
	};
}
#[cfg(feature = "history-rehearsal")]
use every_scenario;

every_scenario!(on_sqlite);

type Said = (&'static str, i64, i64, &'static str);

/// What the bank would answer now: one bank account's balance and
/// transactions, each an id, how many days ago, an amount and a description.
struct Bank {
	connection: Uuid,
	external_id: &'static str,
	currency: &'static str,
	kind: &'static str,
	balance: Option<i64>,
	/// How many days ago the balance was true.
	balance_age: i64,
	said: Vec<Said>,
	pending: Vec<&'static str>,
	category: Option<&'static str>,
	gone: Vec<&'static str>,
	/// Whether this is the whole list.
	listed: bool,
	/// Whether a bank account not seen before gets an account of its own.
	open: bool,
}

impl Bank {
	fn holding(balance: i64, said: &[Said]) -> Self {
		Self {
			connection: Uuid::now_v7(),
			external_id: "current",
			currency: "GBP",
			kind: "checking",
			balance: Some(balance),
			balance_age: 0,
			said: said.to_vec(),
			pending: Vec::new(),
			category: None,
			gone: Vec::new(),
			listed: true,
			open: false,
		}
	}
}

struct Book {
	state: BackendState,
	user: User,
	headers: HeaderMap,
	entity: Id<Entity>,
}

async fn person(state: &BackendState) -> (User, HeaderMap) {
	let login = Box::pin(crate::api::auth::register_email_password(
		state,
		&format!("feed-{}@customer.example", Uuid::new_v4()),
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
	(parse_id(&login.auth_user_id, "userId").unwrap(), headers)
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

impl Book {
	async fn new() -> Self {
		Self::on(openbudget_db::open_in_memory().await.unwrap()).await
	}

	async fn on(db: Db) -> Self {
		let state = BackendState::new(
			db,
			"https://app.openbudget.test",
			b"synthetic-bank-feed-test-key",
			None,
		)
		.unwrap();
		let (user, headers) = person(&state).await;
		let entity = budget(&state, user).await;
		Self {
			state,
			user,
			headers,
			entity,
		}
	}

	/// One request through the routes, as the app makes it.
	async fn ask(&self, endpoint: &'static str, method: &str, args: Value) -> Result<Value> {
		self.ask_as(&self.headers, endpoint, method, args).await
	}

	async fn ask_as(
		&self,
		headers: &HeaderMap,
		endpoint: &'static str,
		method: &str,
		args: Value,
	) -> Result<Value> {
		let response = Box::pin(crate::api::dispatch_rpc(
			axum::extract::State(self.state.clone()),
			endpoint,
			method.to_owned(),
			headers.clone(),
			Bytes::from(args.to_string()),
		))
		.await?;
		let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
			.await
			.unwrap();
		Ok(serde_json::from_slice(&bytes).unwrap())
	}

	async fn ok(&self, endpoint: &'static str, method: &str, args: Value) -> Value {
		self.ask(endpoint, method, args)
			.await
			.unwrap_or_else(|error| panic!("{endpoint}/{method}: {error:?}"))
	}

	fn today(&self) -> Day {
		let today = jiff::Timestamp::now()
			.in_tz("Europe/London")
			.unwrap()
			.date()
			.to_string();
		crate::api::budget::parse_timestamp(&today).unwrap()
	}

	/// The calendar date `ago` days before the budget's today.
	fn date(&self, ago: i64) -> String {
		self.day(ago).date_naive().to_string()
	}

	fn day(&self, ago: i64) -> Day {
		self.today() - chrono::Duration::days(ago)
	}

	/// An account of the person's own, opened `opening.1` days ago with
	/// `opening.0`.
	async fn account(&self, name: &str, opening: Option<(i64, i64)>) -> String {
		let mut args = json!({
			"entityId": self.entity, "name": name, "kind": "checking", "currencyCode": "GBP", "onBudget": true,
		});
		if let Some((minor, ago)) = opening {
			args["openingBalanceMinor"] = json!(minor);
			args["openingDate"] = json!(format!("{}T00:00:00.000Z", self.date(ago)));
		}
		self.ok("account", "create", args).await["id"]
			.as_str()
			.unwrap()
			.to_owned()
	}

	/// An entry the person types.
	async fn typed(&self, account: &str, ago: i64, minor: i64, name: &str) -> String {
		let input = json!({
			"accountId": account, "date": self.date(ago), "amountMinor": minor, "description": name, "lines": [],
		});
		let made = self
			.ok("transaction", "create", json!({"input": input}))
			.await;
		made["transaction"]["id"].as_str().unwrap().to_owned()
	}

	/// Reads `bank` as a provider does, and answers how many of its
	/// transactions could not be added.
	async fn read(&self, bank: &Bank) -> Result<u32> {
		let mut intake = Intake::begin(&self.state, self.user, self.entity).await?;
		let link = Link {
			provider: "test",
			connection: bank.connection,
			lasting: false,
		};
		let seen = BankAccount {
			external_id: bank.external_id.into(),
			name: "Current account".into(),
			kind: bank.kind,
			currency_code: bank.currency.into(),
			institution: None,
			balance: bank.balance.map(|minor| {
				(
					minor,
					leptoskit_db::now() - chrono::Duration::days(bank.balance_age),
				)
			}),
			aside_minor: None,
		};
		let (mut feed, new) = intake.bank_account(&link, &seen).await?;
		let movements = bank
			.said
			.iter()
			.map(|(id, ago, minor, description)| Movement {
				external_id: (*id).into(),
				date: self.day(*ago).date_naive(),
				amount_minor: *minor,
				description: (*description).into(),
				merchant: Some((*description).into()),
				category: bank.category.map(str::to_owned),
				pending: bank.pending.contains(id),
				original: None,
			})
			.collect();
		intake.record(&feed, movements).await?;
		let gone = bank
			.gone
			.iter()
			.map(|id| (*id).to_owned())
			.collect::<Vec<_>>();
		intake.withdraw(&[feed.id], &gone).await?;
		if bank.listed {
			intake.listed(&mut feed).await?;
		}
		if new && bank.open {
			intake.open(&mut feed).await?;
		} else {
			intake.settle(&mut feed).await?;
		}
		intake.finish(&self.state).await
	}

	async fn feeds(&self) -> Vec<Value> {
		let feeds = self
			.ok("bankFeed", "list", json!({"entityId": self.entity}))
			.await;
		feeds.as_array().unwrap().clone()
	}

	/// The budget's only bank account.
	async fn feed(&self) -> Value {
		let mut feeds = self.feeds().await;
		assert_eq!(feeds.len(), 1);
		feeds.remove(0)
	}

	/// Reads `bank` for the first time and points it at `account`.
	async fn link(&self, bank: &Bank, account: &str) -> Value {
		self.read(bank).await.unwrap();
		let feeds = self.feeds().await;
		let feed = feeds
			.iter()
			.find(|f| f["connectionId"] == bank.connection.to_string())
			.unwrap();
		assert_eq!(feed["state"], "choose");
		self.ok(
			"bankFeed",
			"attach",
			json!({"feedId": feed["id"], "accountId": account}),
		)
		.await
	}

	async fn waiting(&self) -> Vec<Value> {
		let feed = self.feed().await;
		let waiting = self
			.ok("bankFeed", "waiting", json!({"feedId": feed["id"]}))
			.await;
		waiting.as_array().unwrap().clone()
	}

	/// The account's balance, which must be what its rows add up to.
	async fn balance(&self, account: &str) -> i64 {
		let stored = self
			.ok("account", "get", json!({"accountId": account}))
			.await["balanceMinor"]
			.as_i64()
			.unwrap();
		let rows = self.rows(account).await;
		let counted: i64 = rows
			.iter()
			.filter(|t| t.kind != openbudget_db::HISTORY)
			.map(|t| t.amount_minor)
			.sum();
		assert_eq!(
			stored, counted,
			"the balance is not what its rows add up to"
		);
		let split = self
			.ok("account", "getBalances", json!({"accountId": account}))
			.await;
		assert_eq!(
			split["clearedMinor"].as_i64().unwrap() + split["unclearedMinor"].as_i64().unwrap(),
			stored,
			"the cleared and uncleared parts are not the balance"
		);
		stored
	}

	/// The account's rows, oldest first.
	async fn rows(&self, account: &str) -> Vec<Transaction> {
		Transaction::query()
			.filter(|t| {
				t.account_id
					.eq(parse_id::<Account>(account, "accountId").unwrap())
			})
			.order_by(|t| t.date.asc())
			.order_by(|t| t.created_at.asc())
			.all(&self.state.db)
			.await
			.unwrap()
	}

	/// The row the bank's transaction `id` became.
	async fn row(&self, id: &str) -> Option<Transaction> {
		let entry = BankEntry::query()
			.filter(|b| b.entity_id.eq(self.entity) & b.external_id.eq(id.to_owned()))
			.first(&self.state.db)
			.await
			.unwrap()
			.unwrap_or_else(|| panic!("the bank never said {id}"));
		let row = entry.transaction_id?;
		Transaction::query()
			.filter(|t| t.id.eq(row))
			.first(&self.state.db)
			.await
			.unwrap()
	}

	async fn entry(&self, id: &str) -> BankEntry {
		BankEntry::query()
			.filter(|b| b.entity_id.eq(self.entity) & b.external_id.eq(id.to_owned()))
			.one(&self.state.db)
			.await
			.unwrap()
	}

	/// The `YYYYMM` key of the month `back` months before this one.
	fn month(&self, back: u32) -> i32 {
		use chrono::Datelike;
		let first = self.today().date_naive().with_day(1).unwrap();
		let month = first.checked_sub_months(chrono::Months::new(back)).unwrap();
		month.year() * 100 + month.month() as i32
	}

	async fn plan(&self, month: i32) -> Value {
		self.ok(
			"budget",
			"getMonth",
			json!({"entityId": self.entity, "month": month}),
		)
		.await
	}
}
