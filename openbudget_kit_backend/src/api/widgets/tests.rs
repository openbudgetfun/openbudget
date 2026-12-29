//! Widgets through the whole router, on a small budget with known figures.
//!
//! The day is pinned to Monday 15 June 2026.

mod agents;
mod compose;
mod edits;
mod figures;
mod gallery;
mod keeping;
mod live;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;

use axum::http::StatusCode;
use chrono::TimeZone;
use openbudget_db::NewFxRate;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::capabilities;
use serde_json::Value;
use serde_json::json;

use crate::api::access_tests::World;
use crate::api::access_tests::big_stack;
use crate::api::guide::clock;
use crate::api::state::BackendState;

/// The owner's budget: £1,000 to start with, £2,000 of pay, three envelopes
/// and a week or two of spending.
pub(crate) struct Home {
	world: World,
	/// The accounts and envelopes, by name.
	ids: BTreeMap<&'static str, String>,
	/// What `OPENBUDGET_GALLERY` is set to.
	gallery: Arc<Mutex<Option<&'static str>>>,
}

impl Home {
	/// The people and an empty budget.
	pub(crate) async fn empty() -> Self {
		Self::asking("zen-test-key").await
	}

	/// As [`Home::empty`], with the key the AI is asked with.
	async fn asking(key: &str) -> Self {
		let key = key.to_owned();
		let gallery: Arc<Mutex<Option<&'static str>>> = Arc::default();
		let setting = Arc::clone(&gallery);
		let state = BackendState::new_with_providers(
			openbudget_db::open_in_memory().await.unwrap(),
			"https://app.openbudget.test",
			b"synthetic-widget-key",
			None,
			move |name| match name {
				"OPENCODE_ZEN_API_KEY" => Some(key.clone()),
				super::gallery::SETTING => setting.lock().unwrap().map(str::to_owned),
				_ => None,
			},
		)
		.unwrap();
		clock::pin(
			&state,
			Some(chrono::Utc.with_ymd_and_hms(2026, 6, 15, 12, 0, 0).unwrap()),
		);
		Self {
			world: World::on(state).await,
			ids: BTreeMap::new(),
			gallery,
		}
	}

	async fn new() -> Self {
		Self::empty().await.filled().await
	}

	/// The budget the tests read, in place of an empty one.
	async fn filled(self) -> Self {
		let mut home = self;
		let budget = home.budget();
		let day = chrono::Utc.with_ymd_and_hms(2026, 4, 1, 0, 0, 0).unwrap();
		for (currency, rate) in [("GBP", "0.8"), ("EUR", "0.9")] {
			NewFxRate {
				rate_date: day,
				currency_code: currency.into(),
				rate: rate.into(),
				provider: "currencyapi".into(),
				fetched_at: day,
			}
			.insert(&home.world.state.db)
			.await
			.unwrap();
		}
		for (name, kind, currency, on_budget, opening) in [
			("Current", "checking", "GBP", true, 100_000),
			("Card", "creditCard", "GBP", true, 0),
			("Euros", "savings", "EUR", false, 20_000),
		] {
			let account = home
				.ok(
					"/account/create",
					json!({
						"entityId": budget, "name": name, "kind": kind, "currencyCode": currency, "onBudget": on_budget,
						"openingBalanceMinor": opening, "openingDate": "2026-04-01",
					}),
				)
				.await;
			home.keep(name, &account);
		}
		for (group, names) in [("House", ["Rent", "Food"].as_slice()), ("Fun", &["Trips"])] {
			let category = home
				.ok(
					"/category/create",
					json!({"entityId": budget, "name": group}),
				)
				.await;
			home.keep(group, &category);
			for name in names {
				let args = json!({"entityId": budget, "categoryId": category["id"], "name": name});
				let envelope = home.ok("/envelope/create", args).await;
				home.keep(name, &envelope);
			}
		}
		home.assign(202_605, &[("Food", 10_000)]).await;
		home.assign(
			202_606,
			&[("Rent", 80_000), ("Food", 30_000), ("Trips", 10_000)],
		)
		.await;
		home.spend(
			"Current",
			"2026-05-20",
			-10_000,
			"Corner shop",
			Some("Food"),
		)
		.await;
		home.spend("Current", "2026-06-01", 200_000, "Acme", None)
			.await;
		home.spend("Current", "2026-06-02", -80_000, "Landlord", Some("Rent"))
			.await;
		home.spend(
			"Current",
			"2026-06-10",
			-35_025,
			"Corner shop",
			Some("Food"),
		)
		.await;
		home.spend("Card", "2026-06-12", -1_250, "Mystery", None)
			.await;
		for (account, text, amount, next) in [
			("Current", "Rent", -80_000, "2026-07-02"),
			("Euros", "Club", -1_000, "2026-06-20"),
		] {
			let args = json!({
				"accountId": home.id(account), "description": text, "amountMinor": amount, "frequency": "monthly", "nextDate": next,
			});
			home.ok("/recurringTransaction/create", args).await;
		}
		home
	}

	fn keep(&mut self, name: &'static str, row: &Value) {
		self.ids
			.insert(name, row["id"].as_str().unwrap().to_owned());
	}

	pub(crate) fn state(&self) -> &BackendState {
		&self.world.state
	}

	fn id(&self, name: &str) -> &str {
		&self.ids[name]
	}

	pub(crate) fn budget(&self) -> Value {
		json!(self.world.entity.to_string())
	}

	/// Calls as the owner.
	async fn call(&self, path: &str, args: Value) -> (StatusCode, Value) {
		self.world.call(&self.world.owner.0, path, args).await
	}

	pub(crate) async fn ok(&self, path: &str, args: Value) -> Value {
		self.ok_as(&self.world.owner.0, path, args).await
	}

	async fn ok_as(&self, token: &str, path: &str, args: Value) -> Value {
		let (status, answer) = self.world.call(token, path, args).await;
		assert_eq!(status, StatusCode::OK, "{path}: {answer}");
		answer
	}

	/// What the owner is told when a call is refused.
	async fn refused(&self, path: &str, args: Value) -> String {
		self.refused_as(&self.world.owner.0, path, args).await
	}

	async fn refused_as(&self, token: &str, path: &str, args: Value) -> String {
		let (status, answer) = self.world.call(token, path, args).await;
		assert!(status.is_client_error(), "{path}: {status} {answer}");
		answer["message"]
			.as_str()
			.unwrap_or_else(|| panic!("{path}: {answer}"))
			.to_owned()
	}

	async fn assign(&self, month: i32, amounts: &[(&str, i64)]) {
		let allocations: Vec<Value> = amounts
			.iter()
			.map(|(name, amount)| json!({"envelopeId": self.id(name), "allocatedMinor": amount}))
			.collect();
		let args = json!({"entityId": self.budget(), "month": month, "allocations": allocations});
		self.ok("/budget/setAllocations", args).await;
	}

	async fn spend(
		&self,
		account: &str,
		date: &str,
		amount: i64,
		payee: &str,
		envelope: Option<&str>,
	) -> String {
		let line = json!({"amountMinor": amount, "envelopeId": envelope.map(|name| self.id(name))});
		let input = json!({
			"accountId": self.id(account), "date": date, "amountMinor": amount, "payeeName": payee, "description": payee, "lines": [line],
		});
		let made = self
			.ok("/transaction/create", json!({"input": input}))
			.await;
		made["transaction"]["id"]
			.as_str()
			.or_else(|| made["id"].as_str())
			.unwrap()
			.to_owned()
	}

	/// What an envelope was given and has left this month.
	async fn pot(&self, name: &str) -> (i64, i64) {
		let month = self
			.ok(
				"/budget/getMonth",
				json!({"entityId": self.budget(), "month": 202_606}),
			)
			.await;
		let row = month["envelopes"]
			.as_array()
			.unwrap()
			.iter()
			.find(|row| row["envelope"]["id"] == self.id(name))
			.unwrap_or_else(|| panic!("{month}"));
		(
			row["allocatedMinor"].as_i64().unwrap(),
			row["availableMinor"].as_i64().unwrap(),
		)
	}

	async fn save(&self, spec: &Value) -> Value {
		self.ok(
			"/widget/save",
			json!({"entityId": self.budget(), "spec": spec}),
		)
		.await
	}
}

/// A widget that says `text` and does nothing.
fn plain(text: &str) -> Value {
	json!({"title": "Notes", "summary": "Some words.", "source": text})
}

/// A widget with one button that sends `action`, whatever its value.
fn button(action: &str) -> Value {
	json!({
		"title": "A button",
		"summary": "One button.",
		"source": format!("<Var name=\"what\" value={{null}} />\n\n<Button action=\"{action}\" value={{what}}>Do it</Button>"),
	})
}

fn spec(value: &Value) -> WidgetSpec {
	serde_json::from_value(value.clone()).unwrap()
}
