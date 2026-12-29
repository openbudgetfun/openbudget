//! A widget's figures, read from the budget of the person who opens it.
//!
//! A widget names a source and the settings that narrow it; it never names a
//! row. Every value here comes from the reads the app's own screens use, for
//! the caller's own role, and nothing is kept.

use std::collections::BTreeMap;
use std::collections::HashMap;

use chrono::Datelike;
use chrono::Days;
use chrono::Months;
use chrono::NaiveDate;
use leptoskit_auth::Account as AuthAccount;
use openbudget_api::BudgetSummary;
use openbudget_core::budgeting::month_key_of;
use openbudget_core::budgeting::step_recurrence;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_units;
use openbudget_widgets::Choices;
use openbudget_widgets::Figures;
use openbudget_widgets::MovementKind;
use openbudget_widgets::MovementOrder;
use openbudget_widgets::Query;
use openbudget_widgets::Row;
use openbudget_widgets::Setting;
use openbudget_widgets::SettingKind;
use openbudget_widgets::SpendingBy;
use openbudget_widgets::WITH_GOAL;
use openbudget_widgets::WhichAccounts;
use openbudget_widgets::WhichEnvelopes;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::limits;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use crate::api::budget;
use crate::api::budget::AccountWire;
use crate::api::budget::BudgetMonthResponse;
use crate::api::budget::EnvelopeMonthWire;
use crate::api::budget::RecurringWire;
use crate::api::budget::reports;
use crate::api::codec::ApiError;
use crate::api::guide::clock;
use crate::api::guide::jurisdiction::entity_today;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

type User = Id<AuthAccount>;
type Result<T> = std::result::Result<T, ApiError>;

/// The most rows of a list without a limit of its own.
const MOST_ROWS: usize = 200;
/// The most times one bill is listed.
const MOST_TIMES: usize = 32;
/// The most pages of the register read to fill one list.
const MOST_PAGES: usize = 4;

/// Reads one budget for one person, each thing once however many widgets of
/// a dashboard ask for it.
pub struct Reader<'a> {
	state: &'a BackendState,
	user: User,
	entity: Entity,
	role: String,
	today: NaiveDate,
	months: HashMap<i32, BudgetMonthResponse>,
	/// The first month the budget was used in, once looked up.
	began: Option<i32>,
	accounts: Option<Vec<AccountWire>>,
	recurring: Option<Vec<RecurringWire>>,
	/// Each query already answered, by itself and the rows it was narrowed to.
	answers: HashMap<String, Value>,
}

fn wire<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
	serde_json::from_value(value).map_err(|error| ApiError::internal(error.to_string()))
}

/// The first day of the month `key` (`YYYYMM`) names.
fn first_day(key: i32) -> NaiveDate {
	NaiveDate::from_ymd_opt(key / 100, u32::try_from(key % 100).unwrap_or(1), 1).unwrap_or_default()
}

/// The last `count` months, oldest first, this one included.
fn last_months(today: NaiveDate, count: u32) -> Vec<i32> {
	let first = today.with_day(1).unwrap_or(today);
	(0..count)
		.rev()
		.filter_map(|back| first.checked_sub_months(Months::new(back)))
		.map(month_key_of)
		.collect()
}

/// An account's kind as a person reads it.
fn kind_name(kind: &str) -> &'static str {
	match kind {
		"cash" => "Cash",
		"checking" => "Current account",
		"savings" => "Savings",
		"creditCard" => "Credit card",
		"mortgage" => "Mortgage",
		"loan" => "Loan",
		"otherLiability" => "Debt",
		"investment" => "Investments",
		"pension" => "Pension",
		"property" => "Property",
		"crypto" => "Crypto",
		_ => "Account",
	}
}

fn owes(kind: &str) -> bool {
	matches!(kind, "creditCard" | "mortgage" | "loan" | "otherLiability")
}

fn goal_kind(kind: &str) -> &'static str {
	match kind {
		"monthlyFunding" => "monthly",
		"targetByDate" => "byDate",
		_ => "balance",
	}
}

fn day_of(timestamp: &str) -> Result<NaiveDate> {
	Ok(budget::parse_timestamp(timestamp)?.date_naive())
}

impl<'a> Reader<'a> {
	/// A reader of the budget `entity_id`, for someone who may look at it.
	///
	/// # Errors
	///
	/// The access errors of the budget.
	pub async fn open(state: &'a BackendState, user: User, entity_id: Id<Entity>) -> Result<Self> {
		let (entity, role) = state
			.require_entity(user, entity_id, RoleLevel::Viewer)
			.await?;
		let today = entity_today(&entity.time_zone, clock::now(state));
		Ok(Self {
			state,
			user,
			entity,
			role,
			today,
			months: HashMap::new(),
			began: None,
			accounts: None,
			recurring: None,
			answers: HashMap::new(),
		})
	}

	#[must_use]
	pub fn entity(&self) -> &Entity {
		&self.entity
	}

	/// The day it is where the budget is kept.
	#[must_use]
	pub fn today(&self) -> NaiveDate {
		self.today
	}

	/// Whether the person may change the budget.
	#[must_use]
	pub fn can_edit(&self) -> bool {
		self.entity.archived_at.is_none() && RoleLevel::Editor.granted_by(&self.role)
	}

	/// An amount in the budget's currency, in whole units, as documents read
	/// amounts. It is only ever shown or sent back as a request: a request is
	/// rounded once to minor units before anything is added up here.
	fn amount(&self, minor: i64) -> Value {
		let decimals = currency_decimals_for_code(&self.entity.base_currency_code);
		format_minor_units(minor, decimals)
			.parse::<f64>()
			.map_or(Value::Null, |amount| json!(amount))
	}

	/// The plan of the month `key`.
	///
	/// # Errors
	///
	/// When it cannot be read.
	pub async fn month(&mut self, key: i32) -> Result<&BudgetMonthResponse> {
		if !self.months.contains_key(&key) {
			let month = Box::pin(budget::month_for(self.state, &self.entity, key)).await?;
			self.months.insert(key, month);
		}
		self.months
			.get(&key)
			.ok_or_else(|| ApiError::internal("Missing month"))
	}

	/// The budget's accounts in the order the app lists them, closed ones
	/// left out.
	///
	/// # Errors
	///
	/// When they cannot be read.
	pub async fn accounts(&mut self) -> Result<&[AccountWire]> {
		if self.accounts.is_none() {
			let args = json!({"entityId": self.entity.id.to_string()});
			let found = Box::pin(budget::household_call(
				self.state, self.user, "account", "list", &args,
			))
			.await?;
			let mut accounts: Vec<AccountWire> = wire(found)?;
			accounts.retain(|account| account.closed_at.is_none());
			self.accounts = Some(accounts);
		}
		Ok(self.accounts.as_deref().unwrap_or_default())
	}

	async fn recurring(&mut self) -> Result<&[RecurringWire]> {
		if self.recurring.is_none() {
			let args = json!({"entityId": self.entity.id.to_string()});
			let found = Box::pin(budget::household_call(
				self.state,
				self.user,
				"recurringTransaction",
				"list",
				&args,
			))
			.await?;
			self.recurring = Some(wire(found)?);
		}
		Ok(self.recurring.as_deref().unwrap_or_default())
	}

	/// What a setting of `kind` can be.
	async fn rows(&mut self, kind: SettingKind) -> Result<Vec<Row>> {
		let now = month_key_of(self.today);
		let row = |id: &str, name: &str| Row {
			id: id.to_owned(),
			name: name.to_owned(),
		};
		Ok(match kind {
			SettingKind::Envelope => self
				.month(now)
				.await?
				.envelopes
				.iter()
				.filter(|found| !found.envelope.is_hidden)
				.map(|found| row(&found.envelope.id, &found.envelope.name))
				.collect(),
			SettingKind::Group => self
				.month(now)
				.await?
				.categories
				.iter()
				.filter(|found| !found.is_hidden)
				.map(|found| row(&found.id, &found.name))
				.collect(),
			SettingKind::Account => self
				.accounts()
				.await?
				.iter()
				.map(|found| row(&found.id, &found.name))
				.collect(),
			_ => Vec::new(),
		})
	}

	/// The settings of `spec` that `names` answer: each envelope, group or
	/// account setting takes the first name the budget has one for. The
	/// second list holds the names that are neither.
	///
	/// # Errors
	///
	/// When the budget cannot be read.
	pub async fn named(
		&mut self,
		spec: &WidgetSpec,
		names: &[String],
	) -> Result<(Choices, Vec<String>)> {
		let mut choices = Choices::new();
		let mut known = vec![false; names.len()];
		let mut taken: Vec<String> = Vec::new();
		let kinds: Vec<_> = spec
			.settings
			.iter()
			.filter(|setting| setting.kind.is_row())
			.collect();
		if kinds.is_empty() || names.is_empty() {
			return Ok((choices, Vec::new()));
		}
		for setting in kinds {
			let rows = self.rows(setting.kind).await?;
			for (name, known) in names.iter().zip(&mut known) {
				let Some(row) = row_called(&rows, name) else {
					continue;
				};
				*known = true;
				if !choices.contains_key(&setting.name) && !taken.contains(&row.id) {
					choices.insert(setting.name.clone(), json!(row.id));
					taken.push(row.id.clone());
				}
			}
		}
		let unknown = names
			.iter()
			.zip(known)
			.filter(|(_, known)| !known)
			.map(|(name, _)| name.clone())
			.collect();
		Ok((choices, unknown))
	}

	/// Where a setting nobody has chosen starts: on what its `default` looks
	/// for, and never on a row another setting is on, since moving money from
	/// an envelope to itself, say, shows nothing. `taken` are those rows. The
	/// second part says whether that is a guess: there are several, and
	/// nothing points to one.
	async fn start(
		&mut self,
		setting: &Setting,
		rows: &[Row],
		taken: &[String],
	) -> Result<(Option<Row>, bool)> {
		let sought = setting.default.as_ref().and_then(Value::as_str);
		let free: Vec<&Row> = rows.iter().filter(|row| !taken.contains(&row.id)).collect();
		let found = match sought {
			Some(WITH_GOAL) if setting.kind == SettingKind::Envelope => {
				let month = self.month(month_key_of(self.today)).await?;
				free.iter().find(|row| {
					month
						.envelopes
						.iter()
						.any(|pot| pot.goal.is_some() && pot.envelope.id == row.id)
				})
			}
			Some(words) => words
				.split(',')
				.map(|word| word.trim().to_lowercase())
				.filter(|word| !word.is_empty())
				.find_map(|word| {
					free.iter()
						.find(|row| row.name.to_lowercase().contains(&word))
				}),
			None => None,
		};
		let guessed = found.is_none() && rows.len() > 1;
		let row = found
			.or_else(|| free.first())
			.copied()
			.or_else(|| rows.first());
		Ok((row.cloned(), guessed))
	}

	/// Everything `spec`'s document reads, with what the person chose. A
	/// setting they have not chosen, or whose row is gone, starts on the
	/// first there is that no other setting is on. In a widget that changes
	/// the budget that would put money where nobody said, so it is left for
	/// them to answer.
	///
	/// # Errors
	///
	/// When the budget cannot be read.
	pub async fn figures(&mut self, spec: &WidgetSpec, chosen: &Choices) -> Result<Figures> {
		let mut settings = Choices::new();
		let mut shown = Map::new();
		let mut options: BTreeMap<String, Vec<Row>> = BTreeMap::new();
		let mut missing = None;
		let mut unanswered = Vec::new();
		// What the person chose, so that a setting before it does not start
		// on the same row.
		let mut taken: Vec<String> = spec
			.settings
			.iter()
			.filter(|setting| setting.kind.is_row())
			.filter_map(|setting| Some(chosen.get(&setting.name)?.as_str()?.to_owned()))
			.collect();
		for setting in &spec.settings {
			if setting.kind.is_row() {
				if !options.contains_key(setting.kind.name()) {
					let rows = self.rows(setting.kind).await?;
					options.insert(setting.kind.name().to_owned(), rows);
				}
				let rows = &options[setting.kind.name()];
				let wanted = chosen.get(&setting.name).and_then(Value::as_str);
				let (row, guessed) = match rows.iter().find(|row| Some(row.id.as_str()) == wanted) {
					Some(row) => (Some(row.clone()), false),
					None => self.start(setting, rows, &taken).await?,
				};
				if let Some(row) = &row {
					taken.push(row.id.clone());
					settings.insert(setting.name.clone(), json!(row.id));
				} else if missing.is_none() {
					missing = Some(setting.kind);
				}
				if guessed {
					unanswered.push(setting.name.clone());
				}
				shown.insert(
					setting.name.clone(),
					row.map_or(Value::Null, |row| json!({"id": row.id, "name": row.name})),
				);
			} else {
				let value = typed(setting, chosen.get(&setting.name));
				settings.insert(setting.name.clone(), value.clone());
				shown.insert(setting.name.clone(), value);
			}
		}
		let mut data = Map::new();
		for (name, query) in &spec.queries {
			let answer = self.answer(query, &settings).await?;
			data.insert(name.clone(), answer);
		}
		data.insert("settings".to_owned(), Value::Object(shown));
		if !unanswered.is_empty()
			&& openbudget_widgets::server::permissions_of(spec)
				.edits
				.is_empty()
		{
			unanswered.clear();
		}
		for name in &unanswered {
			settings.remove(name);
		}
		Ok(Figures {
			currency_code: self.entity.base_currency_code.clone(),
			data,
			settings,
			options,
			missing,
			unanswered,
			can_edit: self.can_edit(),
		})
	}

	async fn answer(&mut self, query: &Query, settings: &Choices) -> Result<Value> {
		let chosen = |reference: Option<&String>| -> Option<String> {
			let name = reference?.strip_prefix('$')?;
			settings.get(name)?.as_str().map(str::to_owned)
		};
		let narrowed: Vec<Option<String>> = query
			.references()
			.iter()
			.map(|(name, _)| chosen(Some(&(*name).to_owned())))
			.collect();
		let key = format!(
			"{}|{narrowed:?}",
			serde_json::to_string(query).unwrap_or_default()
		);
		if let Some(answer) = self.answers.get(&key) {
			return Ok(answer.clone());
		}
		// A list narrowed to something the budget has none of is empty.
		let answer = if narrowed.contains(&None) {
			json!([])
		} else {
			Box::pin(self.read(query, &chosen)).await?
		};
		self.answers.insert(key, answer.clone());
		Ok(answer)
	}

	async fn read(
		&mut self,
		query: &Query,
		chosen: &(dyn Fn(Option<&String>) -> Option<String> + Sync),
	) -> Result<Value> {
		match query {
			Query::Budget { back } => self.budget(*back).await,
			Query::Envelopes {
				back,
				show,
				envelope,
				group,
			} => {
				self.envelopes(
					*back,
					*show,
					chosen(envelope.as_ref()),
					chosen(group.as_ref()),
				)
				.await
			}
			Query::Groups { back } => self.groups(*back).await,
			Query::Accounts { show, account } => {
				self.account_rows(*show, chosen(account.as_ref())).await
			}
			Query::Spending { by, months, limit } => self.spending(*by, *months, *limit).await,
			Query::DailySpending { days, envelope } => {
				self.daily(*days, chosen(envelope.as_ref())).await
			}
			Query::Months { months } => self.month_rows(*months).await,
			Query::EnvelopeMonths { envelope, months } => {
				self.envelope_months(chosen(Some(envelope)), *months).await
			}
			Query::NetWorth { months } => self.net_worth(*months).await,
			Query::Transactions {
				days,
				limit,
				show,
				order,
				envelope,
				account,
			} => {
				self.transactions(
					*days,
					*limit,
					*show,
					*order,
					chosen(envelope.as_ref()),
					chosen(account.as_ref()),
				)
				.await
			}
			Query::Upcoming { days } => self.upcoming(*days).await,
		}
	}

	fn months_back(&self, back: u32) -> i32 {
		last_months(self.today, back + 1)
			.first()
			.copied()
			.unwrap_or_else(|| month_key_of(self.today))
	}

	/// The last `count` months, oldest first, this one included, without
	/// those before the budget began. An average would count them as months
	/// in which nothing was spent.
	async fn months_so_far(&mut self, count: u32) -> Result<Vec<i32>> {
		let now = month_key_of(self.today);
		let began = if let Some(began) = self.began {
			began
		} else {
			let first = reports::widgets::first_month(self.state, self.entity.id).await?;
			*self.began.insert(first.unwrap_or(now).min(now))
		};
		let mut months = last_months(self.today, count);
		months.retain(|month| *month >= began);
		Ok(months)
	}

	/// Money out in each month from `from` to `to`, as Reflect counts it.
	async fn spent_by_month(&self, from: i32, to: i32) -> Result<HashMap<i32, i64>> {
		let args = json!({
			"entityId": self.entity.id.to_string(),
			"fromMonth": from,
			"toMonth": to,
			"grouping": "category",
			"byMonth": true,
		});
		let rows = Box::pin(reports::spending(self.state, self.user, &args)).await?;
		let mut out = HashMap::new();
		for row in rows.as_array().into_iter().flatten() {
			let month = row["month"]
				.as_i64()
				.and_then(|month| i32::try_from(month).ok())
				.unwrap_or(0);
			let slot = out.entry(month).or_insert(0_i64);
			*slot = slot.saturating_sub(row["outflowMinor"].as_i64().unwrap_or(0));
		}
		Ok(out)
	}

	async fn budget(&mut self, back: u32) -> Result<Value> {
		let key = self.months_back(back);
		let spent = self
			.spent_by_month(key, key)
			.await?
			.get(&key)
			.copied()
			.unwrap_or(0);
		let first = first_day(key);
		let next = first.checked_add_months(Months::new(1)).unwrap_or(first);
		let days_left = if back == 0 {
			(next - self.today).num_days()
		} else {
			0
		};
		let month = self.month(key).await?;
		let plan = &month.summary.plan;
		let (ready, income, assigned) = (
			plan.ready_to_assign_minor,
			plan.received_minor(),
			plan.allocated_minor,
		);
		let (available, overspent) = (plan.available_minor, month.summary.overspent_cash_minor);
		Ok(json!({
			"month": first.to_string(),
			"today": self.today.to_string(),
			"daysLeft": days_left,
			"days": (next - first).num_days(),
			"readyToAssign": self.amount(ready),
			"income": self.amount(income),
			"spent": self.amount(spent),
			"assigned": self.amount(assigned),
			"available": self.amount(available),
			"overspent": self.amount(overspent.saturating_neg()),
		}))
	}

	async fn envelopes(
		&mut self,
		back: u32,
		show: WhichEnvelopes,
		envelope: Option<String>,
		group: Option<String>,
	) -> Result<Value> {
		let key = self.months_back(back);
		self.month(key).await?;
		let month = &self.months[&key];
		let groups: HashMap<&str, &str> = month
			.categories
			.iter()
			.map(|group| (group.id.as_str(), group.name.as_str()))
			.collect();
		let wanted = |row: &&EnvelopeMonthWire| {
			let one = envelope.as_ref().is_none_or(|id| *id == row.envelope.id);
			let grouped = group
				.as_ref()
				.is_none_or(|id| *id == row.envelope.category_id);
			let kind = match show {
				WhichEnvelopes::All => true,
				WhichEnvelopes::Overspent => row.available_minor < 0,
				WhichEnvelopes::NeedsMoney => row.underfunded_minor > 0,
				WhichEnvelopes::WithGoal => row.goal.is_some(),
				WhichEnvelopes::WithMoney => row.available_minor > 0,
			};
			// One the person chose shows even once they hide it.
			one && grouped && kind && (envelope.is_some() || !row.envelope.is_hidden)
		};
		let rows = month
			.envelopes
			.iter()
			.filter(wanted)
			.take(MOST_ROWS)
			.map(|row| {
				let goal = row.goal.as_ref();
				json!({
					"id": row.envelope.id,
					"name": row.envelope.name,
					"group": groups.get(row.envelope.category_id.as_str()).copied().unwrap_or_default(),
					"assigned": self.amount(row.allocated_minor),
					"spent": self.amount(row.activity_minor.saturating_neg()),
					"available": self.amount(row.available_minor),
					"carried": self.amount(row.carryover_minor),
					"goal": goal.map(|goal| self.amount(goal.amount_minor)),
					"goalKind": goal.map(|goal| goal_kind(&goal.kind)),
					"goalDate": goal.and_then(|goal| goal.target_date.as_deref()).and_then(|date| day_of(date).ok()).map(|day| day.to_string()),
					"needed": self.amount(row.underfunded_minor),
				})
			})
			.collect();
		Ok(Value::Array(rows))
	}

	async fn groups(&mut self, back: u32) -> Result<Value> {
		let key = self.months_back(back);
		self.month(key).await?;
		let month = &self.months[&key];
		let rows = month
			.categories
			.iter()
			.filter(|group| !group.is_hidden)
			.take(MOST_ROWS)
			.map(|group| {
				let mut totals = (0_i64, 0_i64, 0_i64, 0_u32);
				for row in month
					.envelopes
					.iter()
					.filter(|row| row.envelope.category_id == group.id)
				{
					totals.0 = totals.0.saturating_add(row.allocated_minor);
					totals.1 = totals.1.saturating_sub(row.activity_minor);
					totals.2 = totals.2.saturating_add(row.available_minor);
					totals.3 += u32::from(!row.envelope.is_hidden);
				}
				json!({
					"id": group.id,
					"name": group.name,
					"assigned": self.amount(totals.0),
					"spent": self.amount(totals.1),
					"available": self.amount(totals.2),
					"envelopes": totals.3,
				})
			})
			.collect();
		Ok(Value::Array(rows))
	}

	async fn account_rows(
		&mut self,
		show: WhichAccounts,
		account: Option<String>,
	) -> Result<Value> {
		self.accounts().await?;
		let accounts = self.accounts.as_deref().unwrap_or_default();
		let rows = accounts
			.iter()
			.filter(|found| account.as_ref().is_none_or(|id| *id == found.id))
			.filter(|found| match show {
				WhichAccounts::All => true,
				WhichAccounts::OnBudget => found.on_budget,
				WhichAccounts::OffBudget => !found.on_budget,
			})
			.take(MOST_ROWS)
			.map(|found| {
				let same = found.currency_code == self.entity.base_currency_code;
				json!({
					"id": found.id,
					"name": found.name,
					"kind": kind_name(&found.kind),
					"balance": same.then(|| self.amount(found.balance_minor)),
					"balanceText": format_minor_for_code(found.balance_minor, &found.currency_code),
					"onBudget": found.on_budget,
					"owed": owes(&found.kind),
				})
			})
			.collect();
		Ok(Value::Array(rows))
	}

	async fn spending(&mut self, by: SpendingBy, months: u32, limit: u32) -> Result<Value> {
		let now = month_key_of(self.today);
		// An average is of the full months, unless there is only this one.
		let full = self.months_so_far(months).await?.len().saturating_sub(1);
		let full = i64::try_from(full).unwrap_or(0);
		let args = json!({
			"entityId": self.entity.id.to_string(),
			"fromMonth": self.months_back(months.saturating_sub(1)),
			"toMonth": now,
			"grouping": match by {
				SpendingBy::Envelope => "envelope",
				SpendingBy::Group => "category",
				SpendingBy::Payee => "payee",
			},
			"byMonth": true,
		});
		let found = Box::pin(reports::spending(self.state, self.user, &args)).await?;
		// By what was grouped: its name, and money out, payments and money out
		// in the month under way.
		let mut groups: HashMap<Option<&str>, (&str, i64, i64, i64)> = HashMap::new();
		for row in found.as_array().into_iter().flatten() {
			let group = groups.entry(row["groupId"].as_str()).or_default();
			let spent = row["outflowMinor"].as_i64().unwrap_or(0).saturating_neg();
			group.0 = row["name"].as_str().unwrap_or_default();
			group.1 = group.1.saturating_add(spent);
			group.2 += row["transactionCount"].as_i64().unwrap_or(0);
			if row["month"] == now {
				group.3 = group.3.saturating_add(spent);
			}
		}
		let mut rows: Vec<(String, i64, i64, i64)> = groups
			.into_iter()
			.map(|(id, (name, spent, transactions, spent_now))| {
				let name = if id.is_none() {
					if by == SpendingBy::Payee {
						"No name"
					} else {
						"Not in an envelope"
					}
				} else {
					name
				};
				let monthly = if full == 0 {
					spent
				} else {
					(spent - spent_now) / full
				};
				(name.to_owned(), spent, transactions, monthly)
			})
			.filter(|(_, spent, ..)| *spent > 0)
			.collect();
		let total: i64 = rows
			.iter()
			.fold(0, |sum, (_, spent, ..)| sum.saturating_add(*spent));
		rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
		rows.truncate(limit as usize);
		Ok(rows
			.into_iter()
			.map(|(name, spent, transactions, monthly)| {
				// A share is a ratio, never money.
				#[allow(clippy::cast_precision_loss)]
				let share = spent as f64 / total.max(1) as f64;
				json!({
					"name": name,
					"spent": self.amount(spent),
					"monthly": self.amount(monthly),
					"share": share,
					"transactions": transactions,
				})
			})
			.collect())
	}

	async fn daily(&mut self, days: u32, envelope: Option<String>) -> Result<Value> {
		let from = self
			.today
			.checked_sub_days(Days::new(u64::from(days.saturating_sub(1))))
			.unwrap_or(self.today);
		let envelope = envelope
			.map(|id| parse_id::<Envelope>(&id, "envelope"))
			.transpose()?;
		let spent =
			reports::widgets::daily(self.state, self.entity.id, from, self.today, envelope).await?;
		Ok(from
			.iter_days()
			.take_while(|day| *day <= self.today)
			.map(|day| {
				json!({
					"date": day.to_string(),
					"weekday": day.weekday().num_days_from_monday(),
					"spent": self.amount(spent.get(&day).copied().unwrap_or(0)),
				})
			})
			.collect())
	}

	async fn month_rows(&mut self, months: u32) -> Result<Value> {
		let keys = self.months_so_far(months).await?;
		let (Some(from), Some(to)) = (keys.first().copied(), keys.last().copied()) else {
			return Ok(json!([]));
		};
		let summaries: Vec<BudgetSummary> =
			reports::widgets::months(self.state, self.entity.id, from, to).await?;
		let spent = self.spent_by_month(from, to).await?;
		Ok(summaries
			.iter()
			.map(|month| {
				let spent = spent.get(&month.month).copied().unwrap_or(0);
				json!({
					"month": first_day(month.month).to_string(),
					"income": self.amount(month.received_minor()),
					"spent": self.amount(spent),
					"kept": self.amount(month.received_minor().saturating_sub(spent)),
					"assigned": self.amount(month.allocated_minor),
				})
			})
			.collect())
	}

	async fn envelope_months(&mut self, envelope: Option<String>, months: u32) -> Result<Value> {
		let Some(envelope) = envelope else {
			return Ok(json!([]));
		};
		let keys = self.months_so_far(months).await?;
		let envelope = parse_id::<Envelope>(&envelope, "envelope")?;
		let balances =
			reports::widgets::envelope(self.state, self.entity.id, envelope, &keys).await?;
		Ok(keys
			.iter()
			.zip(balances)
			.map(|(key, (balance, history))| {
				json!({
					"month": first_day(*key).to_string(),
					"assigned": self.amount(balance.allocated_minor),
					"spent": self.amount(balance.activity_minor.saturating_add(history).saturating_neg()),
					"available": self.amount(balance.available_minor),
				})
			})
			.collect())
	}

	async fn net_worth(&mut self, months: u32) -> Result<Value> {
		let from = self.months_back(months.saturating_sub(1));
		let held = reports::widgets::first_balance(self.state, self.entity.id).await?;
		let now = month_key_of(self.today);
		let from = first_day(held.unwrap_or(now).clamp(from, now));
		let history =
			reports::widgets::worth(self.state, self.user, &self.entity, from, self.today).await?;
		let minor = |point: &Value, key: &str| point[key].as_i64().unwrap_or(0);
		Ok(history["points"]
			.as_array()
			.into_iter()
			.flatten()
			.map(|point| {
				let day = point["date"]
					.as_str()
					.and_then(|day| day.parse::<NaiveDate>().ok())
					.unwrap_or(self.today);
				json!({
					"month": first_day(month_key_of(day)).to_string(),
					"assets": self.amount(minor(point, "assetsMinor")),
					"debts": self.amount(minor(point, "liabilitiesMinor").saturating_neg()),
					"net": self.amount(minor(point, "netWorthMinor")),
				})
			})
			.collect())
	}

	async fn transactions(
		&mut self,
		days: u32,
		limit: u32,
		show: MovementKind,
		order: MovementOrder,
		envelope: Option<String>,
		account: Option<String>,
	) -> Result<Value> {
		self.month(month_key_of(self.today)).await?;
		let names: HashMap<String, String> = self.months[&month_key_of(self.today)]
			.envelopes
			.iter()
			.map(|row| (row.envelope.id.clone(), row.envelope.name.clone()))
			.collect();
		let from = self
			.today
			.checked_sub_days(Days::new(u64::from(days.saturating_sub(1))))
			.unwrap_or(self.today);
		let limit = limit as usize;
		let largest = order == MovementOrder::Largest;
		let full = |rows: &Vec<Value>| !largest && rows.len() == limit;
		let mut query = json!({
			"entityId": self.entity.id.to_string(),
			"fromDate": from.to_string(),
			"envelopeId": envelope,
			"accountId": account,
			"uncategorizedOnly": show == MovementKind::Uncategorised,
			// Spending, income and the largest are picked out here, so ask for
			// more.
			"limit": if largest || matches!(show, MovementKind::Spending | MovementKind::Income) { 200 } else { limit.max(1) },
		});
		let mut rows = Vec::new();
		for _ in 0..MOST_PAGES {
			let page = Box::pin(budget::list_transactions(self.state, self.user, &query)).await?;
			for item in page["items"].as_array().into_iter().flatten() {
				let header = &item["transaction"];
				let amount = header["baseAmountMinor"].as_i64().unwrap_or(0);
				let moved = !item["transferPeer"].is_null();
				let fits = match show {
					MovementKind::All | MovementKind::Uncategorised => true,
					MovementKind::Spending => amount < 0 && !moved,
					MovementKind::Income => amount > 0 && !moved,
				};
				if !fits || full(&rows) {
					continue;
				}
				let mut held = item["lines"]
					.as_array()
					.into_iter()
					.flatten()
					.filter_map(|line| line["envelopeId"].as_str());
				let first = held.next();
				let split = held.any(|other| Some(other) != first);
				let in_envelope = if split {
					Some("Several")
				} else {
					first.and_then(|id| names.get(id)).map(String::as_str)
				};
				let written = |value: &Value| {
					value
						.as_str()
						.map(str::trim)
						.filter(|text| !text.is_empty())
						.map(str::to_owned)
				};
				let name = written(&item["payeeName"])
					.or_else(|| written(&header["description"]))
					.or_else(|| {
						written(&item["transferPeer"]["accountName"])
							.map(|account| format!("Transfer: {account}"))
					})
					.unwrap_or_else(|| "No name".to_owned());
				rows.push(json!({
					"id": header["id"],
					"date": header["date"].as_str().and_then(|date| day_of(date).ok()).unwrap_or(self.today).to_string(),
					"name": name,
					"envelope": in_envelope,
					"account": item["accountName"],
					"amount": self.amount(amount),
				}));
			}
			if full(&rows) || page["nextCursor"].is_null() {
				break;
			}
			query["cursor"] = page["nextCursor"].clone();
		}
		if largest {
			let size = |row: &Value| row["amount"].as_f64().unwrap_or(0.0).abs();
			rows.sort_by(|a, b| size(b).total_cmp(&size(a)));
			rows.truncate(limit);
		}
		Ok(Value::Array(rows))
	}

	async fn upcoming(&mut self, days: u32) -> Result<Value> {
		self.accounts().await?;
		self.recurring().await?;
		let accounts: HashMap<&str, &AccountWire> = self
			.accounts
			.as_deref()
			.unwrap_or_default()
			.iter()
			.map(|account| (account.id.as_str(), account))
			.collect();
		let last = self
			.today
			.checked_add_days(Days::new(u64::from(days)))
			.unwrap_or(self.today);
		let mut rows = Vec::new();
		for item in self
			.recurring
			.as_deref()
			.unwrap_or_default()
			.iter()
			.filter(|item| item.is_active)
		{
			let Some(account) = accounts.get(item.account_id.as_str()) else {
				continue;
			};
			let end = item.end_date.as_deref().map(day_of).transpose()?;
			let mut day = day_of(&item.next_date)?;
			for _ in 0..MOST_TIMES {
				if day > last || end.is_some_and(|end| day > end) {
					break;
				}
				let same = account.currency_code == self.entity.base_currency_code;
				rows.push((
					day,
					json!({
						"id": item.id,
						"date": day.to_string(),
						"daysAway": (day - self.today).num_days(),
						"name": item.description,
						"account": account.name,
						"amount": same.then(|| self.amount(item.amount_minor)),
						"amountText": format_minor_for_code(item.amount_minor, &account.currency_code),
						"repeats": item.frequency,
					}),
				));
				let next = step_recurrence(day, &item.frequency);
				if next <= day {
					break;
				}
				day = next;
			}
		}
		rows.sort_by_key(|(day, _)| *day);
		rows.truncate(MOST_ROWS);
		Ok(rows.into_iter().map(|(_, row)| row).collect())
	}
}

/// The row called `name`, whatever its case, or the only one whose name holds
/// it or is held by it: "eating out" for "Eating out 🍕".
fn row_called<'r>(rows: &'r [Row], name: &str) -> Option<&'r Row> {
	let wanted = name.trim().to_lowercase();
	if wanted.is_empty() {
		return None;
	}
	let called = |row: &&Row| row.name.trim().to_lowercase();
	rows.iter().find(|row| called(row) == wanted).or_else(|| {
		let mut near = rows.iter().filter(|row| {
			let name = called(row);
			!name.is_empty() && (name.contains(&wanted) || wanted.contains(&name))
		});
		near.next().filter(|_| near.next().is_none())
	})
}

/// What an amount, number, text or choice setting is: what the person chose
/// when it fits, else where it starts.
fn typed(setting: &Setting, chosen: Option<&Value>) -> Value {
	let fits = |value: &&Value| match setting.kind {
		SettingKind::Amount | SettingKind::Number => value
			.as_f64()
			.is_some_and(|n| n.is_finite() && n.abs() <= 1e12),
		SettingKind::Text => value
			.as_str()
			.is_some_and(|text| text.chars().count() <= limits::SETTING_TEXT),
		SettingKind::Choice => value
			.as_str()
			.is_some_and(|text| setting.choices.iter().any(|choice| choice == text)),
		_ => false,
	};
	chosen
		.filter(fits)
		.or(setting.default.as_ref())
		.cloned()
		.unwrap_or_else(|| match setting.kind {
			SettingKind::Amount | SettingKind::Number => json!(0),
			SettingKind::Choice => setting
				.choices
				.first()
				.map_or(Value::Null, |choice| json!(choice)),
			_ => json!(""),
		})
}
