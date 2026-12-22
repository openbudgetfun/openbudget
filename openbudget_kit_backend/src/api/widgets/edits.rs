//! What a widget's button may change, asked about first.
//!
//! A press changes nothing. The server reads it as one of a fixed list of
//! edits, checks every id against the budget the widget is for, and answers
//! in its own words what would change, before and after. The person's yes
//! names that answer. It is worked out again before anything is written, so
//! a yes to figures that have since moved is refused, and it works once.
//!
//! Every write goes through the writer the app's own screens use, with its
//! role check, locks and rules.

use chrono::DateTime;
use chrono::Datelike;
use chrono::Duration;
use chrono::Months;
use chrono::NaiveDate;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_core::budgeting::month_key_of;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewWidgetEdit;
use openbudget_db::Widget;
use openbudget_db::WidgetEdit;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_widgets::Change;
use openbudget_widgets::Edit;
use openbudget_widgets::EditPreview;
use openbudget_widgets::GoalKind;
use openbudget_widgets::Press;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::is_edit;
use openbudget_widgets::server;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;

use super::figures::Reader;
use crate::api::budget;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

type User = Id<AuthAccount>;
type Result<T> = std::result::Result<T, ApiError>;

const WAITING: &str = "waiting";
const APPLIED: &str = "applied";

/// How long a person has to answer.
const MINUTES: i64 = 15;
/// How long an answered or forgotten question is kept.
const KEPT_DAYS: i64 = 30;
/// The most envelopes a preview names one by one.
const MOST_CHANGES: usize = 40;

/// One write, as its handler takes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Write {
	endpoint: String,
	method: String,
	args: Value,
}

/// An edit worked out against the budget as it is now.
struct Plan {
	title: String,
	changes: Vec<Change>,
	warnings: Vec<String>,
	write: Write,
}

impl Plan {
	/// Everything the person agrees to, and exactly what is then written.
	fn basis(&self) -> String {
		json!([self.title, self.changes, self.write]).to_string()
	}
}

fn refused(message: impl Into<String>) -> ApiError {
	ApiError::validation(message)
}

fn moved() -> ApiError {
	refused("Something in this budget changed since you were asked. Look at it again.")
}

fn gone(what: &str) -> ApiError {
	refused(format!("That {what} is not in this budget."))
}

fn month_name(key: i32) -> String {
	NaiveDate::from_ymd_opt(key / 100, u32::try_from(key % 100).unwrap_or(1), 1)
		.map(|day| day.format("%B").to_string())
		.unwrap_or_default()
}

fn day_name(day: NaiveDate) -> String {
	format!("{} {}", day.day(), day.format("%B %Y"))
}

/// Reads a budget and says what an edit would do to it.
struct Planner<'a> {
	reader: Reader<'a>,
	state: &'a BackendState,
	user: User,
}

/// An envelope in the month an edit is for.
#[derive(Clone)]
struct Pot {
	name: String,
	assigned: i64,
	available: i64,
}

impl Planner<'_> {
	fn money(&self, minor: i64) -> String {
		format_minor_for_code(minor, &self.reader.entity().base_currency_code)
	}

	fn entity_id(&self) -> String {
		self.reader.entity().id.to_string()
	}

	fn month(&self, ahead: u32) -> i32 {
		let first = self.reader.today().with_day(1).unwrap_or_default();
		month_key_of(
			first
				.checked_add_months(Months::new(ahead))
				.unwrap_or(first),
		)
	}

	async fn pot(&mut self, month: i32, id: &str) -> Result<Pot> {
		self.reader
			.month(month)
			.await?
			.envelopes
			.iter()
			.find(|row| row.envelope.id == id)
			.map(|row| Pot {
				name: row.envelope.name.clone(),
				assigned: row.allocated_minor,
				available: row.available_minor,
			})
			.ok_or_else(|| gone("envelope"))
	}

	async fn ready(&mut self, month: i32) -> Result<i64> {
		Ok(self
			.reader
			.month(month)
			.await?
			.summary
			.plan
			.ready_to_assign_minor)
	}

	fn change(&self, label: String, before: i64, after: i64) -> Change {
		Change {
			label,
			before: Some(self.money(before)),
			after: self.money(after),
		}
	}

	/// " in January" for a month other than this one.
	fn when(ahead: u32, month: i32) -> String {
		if ahead == 0 {
			String::new()
		} else {
			format!(" in {}", month_name(month))
		}
	}

	async fn plan(&mut self, edit: &Edit) -> Result<Plan> {
		match edit {
			Edit::MoveMoney {
				from,
				to,
				amount_minor,
				months_ahead,
			} => {
				self.move_money(from, to, *amount_minor, *months_ahead)
					.await
			}
			Edit::AssignMoney {
				envelope,
				amount_minor,
				months_ahead,
			} => {
				self.assign_money(envelope, *amount_minor, *months_ahead)
					.await
			}
			Edit::SetBudgets {
				budgets,
				months_ahead,
			} => self.set_budgets(budgets, *months_ahead).await,
			Edit::SetGoal {
				envelope,
				kind,
				amount_minor,
				date,
			} => {
				self.set_goal(envelope, *kind, *amount_minor, date.as_deref())
					.await
			}
			Edit::RemoveGoal { envelope } => self.remove_goal(envelope).await,
			Edit::AddTransaction { .. } => self.add_transaction(edit).await,
			Edit::Categorise {
				transaction,
				envelope,
			} => self.categorise(transaction, envelope).await,
		}
	}

	async fn move_money(&mut self, from: &str, to: &str, amount: i64, ahead: u32) -> Result<Plan> {
		let month = self.month(ahead);
		let source = self.pot(month, from).await?;
		let target = self.pot(month, to).await?;
		let left = source
			.available
			.checked_sub(amount)
			.ok_or_else(|| refused("That amount is too large."))?;
		let gained = target
			.available
			.checked_add(amount)
			.ok_or_else(|| refused("That amount is too large."))?;
		let warnings = if left < 0 && source.available >= 0 {
			vec![format!("{} would go below zero.", source.name)]
		} else {
			Vec::new()
		};
		Ok(Plan {
			title: format!(
				"Move {} from {} to {}{}",
				self.money(amount),
				source.name,
				target.name,
				Self::when(ahead, month)
			),
			changes: vec![
				self.change(format!("Left in {}", source.name), source.available, left),
				self.change(format!("Left in {}", target.name), target.available, gained),
			],
			warnings,
			write: Write {
				endpoint: "budget".to_owned(),
				method: "moveMoney".to_owned(),
				args: json!({
					"entityId": self.entity_id(),
					"month": month,
					"fromEnvelopeId": from,
					"toEnvelopeId": to,
					"amountMinor": amount,
				}),
			},
		})
	}

	/// What `ready` becomes once `more` is given out, with a warning when
	/// that is more than there is.
	fn ready_change(&self, ready: i64, more: i64, warnings: &mut Vec<String>) -> Change {
		let after = ready.saturating_sub(more);
		if after < 0 && more > 0 {
			warnings.push(format!(
				"That is {} more than is ready to assign.",
				self.money(after.saturating_neg())
			));
		}
		self.change("Ready to assign".to_owned(), ready, after)
	}

	async fn assign_money(&mut self, envelope: &str, amount: i64, ahead: u32) -> Result<Plan> {
		let month = self.month(ahead);
		let pot = self.pot(month, envelope).await?;
		let ready = self.ready(month).await?;
		let after = pot
			.available
			.checked_add(amount)
			.ok_or_else(|| refused("That amount is too large."))?;
		let mut warnings = Vec::new();
		let ready = self.ready_change(ready, amount, &mut warnings);
		if after < 0 && pot.available >= 0 {
			warnings.push(format!("{} would go below zero.", pot.name));
		}
		let when = Self::when(ahead, month);
		// Without a source or a target, moving money takes it from, or gives
		// it back to, what is ready to assign.
		let (title, side) = if amount > 0 {
			(
				format!("Give {} {} more{when}", pot.name, self.money(amount)),
				"toEnvelopeId",
			)
		} else {
			(
				format!(
					"Take {} back from {}{when}",
					self.money(amount.saturating_neg()),
					pot.name
				),
				"fromEnvelopeId",
			)
		};
		let mut args = json!({
			"entityId": self.entity_id(),
			"month": month,
			"amountMinor": amount.saturating_abs(),
		});
		args[side] = json!(envelope);
		Ok(Plan {
			title,
			changes: vec![
				self.change(format!("Left in {}", pot.name), pot.available, after),
				ready,
			],
			warnings,
			write: Write {
				endpoint: "budget".to_owned(),
				method: "moveMoney".to_owned(),
				args,
			},
		})
	}

	async fn set_budgets(
		&mut self,
		budgets: &std::collections::BTreeMap<String, i64>,
		ahead: u32,
	) -> Result<Plan> {
		let month = self.month(ahead);
		let mut changes = Vec::new();
		let mut allocations = Vec::new();
		let mut more = 0_i64;
		// In the plan's order, so the person reads them as they know them.
		let mut order: Vec<&String> = budgets.keys().collect();
		let known: Vec<String> = self
			.reader
			.month(month)
			.await?
			.envelopes
			.iter()
			.map(|row| row.envelope.id.clone())
			.collect();
		order.sort_by_key(|id| known.iter().position(|known| known == *id));
		for id in order {
			let pot = self.pot(month, id).await?;
			let amount = budgets[id];
			if amount == pot.assigned {
				continue;
			}
			more = more.saturating_add(amount.saturating_sub(pot.assigned));
			changes.push(self.change(pot.name, pot.assigned, amount));
			allocations.push(json!({"envelopeId": id, "allocatedMinor": amount}));
		}
		if allocations.is_empty() {
			return Err(refused("Those envelopes already have these amounts."));
		}
		if allocations.len() > MOST_CHANGES {
			return Err(refused(format!(
				"Change at most {MOST_CHANGES} envelopes at once."
			)));
		}
		let ready = self.ready(month).await?;
		let mut warnings = Vec::new();
		let count = allocations.len();
		changes.push(self.ready_change(ready, more, &mut warnings));
		Ok(Plan {
			title: if count == 1 {
				format!(
					"Change what {} is given in {}",
					changes[0].label,
					month_name(month)
				)
			} else {
				format!(
					"Change what {count} envelopes are given in {}",
					month_name(month)
				)
			},
			changes,
			warnings,
			write: Write {
				endpoint: "budget".to_owned(),
				method: "setAllocations".to_owned(),
				args: json!({"entityId": self.entity_id(), "month": month, "allocations": allocations}),
			},
		})
	}

	fn goal_words(&self, kind: &str, amount: i64, date: Option<NaiveDate>) -> String {
		let amount = self.money(amount);
		match (kind, date) {
			("monthlyFunding", _) => format!("{amount} every month"),
			("targetByDate", Some(day)) => format!("{amount} by {}", day_name(day)),
			_ => format!("{amount} in it"),
		}
	}

	async fn goal(&mut self, envelope: &str) -> Result<Option<(String, String)>> {
		let month = self.month(0);
		let found = self
			.reader
			.month(month)
			.await?
			.envelopes
			.iter()
			.find(|row| row.envelope.id == envelope)
			.ok_or_else(|| gone("envelope"))?
			.goal
			.as_ref()
			.map(|goal| {
				(
					goal.id.clone(),
					goal.kind.clone(),
					goal.amount_minor,
					goal.target_date.clone(),
				)
			});
		Ok(found.map(|(id, kind, amount, date)| {
			let date = date
				.and_then(|date| budget::parse_timestamp(&date).ok())
				.map(|date| date.date_naive());
			(id, self.goal_words(&kind, amount, date))
		}))
	}

	async fn set_goal(
		&mut self,
		envelope: &str,
		kind: GoalKind,
		amount: i64,
		date: Option<&str>,
	) -> Result<Plan> {
		let pot = self.pot(self.month(0), envelope).await?;
		let before = self.goal(envelope).await?.map(|(_, words)| words);
		let day = date.and_then(|date| date.parse::<NaiveDate>().ok());
		if day.is_some_and(|day| day <= self.reader.today()) {
			return Err(refused("A goal's day has to be after today."));
		}
		let kind = match kind {
			GoalKind::Monthly => "monthlyFunding",
			GoalKind::Balance => "targetBalance",
			GoalKind::ByDate => "targetByDate",
		};
		let after = self.goal_words(kind, amount, day);
		if before.as_ref() == Some(&after) {
			return Err(refused(format!("{} already has this goal.", pot.name)));
		}
		Ok(Plan {
			title: format!(
				"{} for {}",
				if before.is_some() {
					"Change the goal"
				} else {
					"Set a goal"
				},
				pot.name
			),
			changes: vec![Change {
				label: "Goal".to_owned(),
				before,
				after,
			}],
			warnings: Vec::new(),
			write: Write {
				endpoint: "envelopeGoal".to_owned(),
				method: "upsert".to_owned(),
				args: json!({
					"envelopeId": envelope,
					"kind": kind,
					"amountMinor": amount,
					"targetDate": day.map(|day| day.to_string()),
				}),
			},
		})
	}

	async fn remove_goal(&mut self, envelope: &str) -> Result<Plan> {
		let pot = self.pot(self.month(0), envelope).await?;
		let (id, before) = self
			.goal(envelope)
			.await?
			.ok_or_else(|| refused(format!("{} has no goal.", pot.name)))?;
		Ok(Plan {
			title: format!("Remove the goal for {}", pot.name),
			changes: vec![Change {
				label: "Goal".to_owned(),
				before: Some(before),
				after: "None".to_owned(),
			}],
			warnings: Vec::new(),
			write: Write {
				endpoint: "envelopeGoal".to_owned(),
				method: "delete".to_owned(),
				args: json!({"goalId": id}),
			},
		})
	}

	async fn add_transaction(&mut self, edit: &Edit) -> Result<Plan> {
		let Edit::AddTransaction {
			income,
			account,
			envelope,
			payee,
			amount_minor,
			date,
			note,
		} = edit
		else {
			return Err(ApiError::internal("Not a transaction"));
		};
		let base = self.reader.entity().base_currency_code.clone();
		let found = self
			.reader
			.accounts()
			.await?
			.iter()
			.find(|found| found.id == *account)
			.map(|found| {
				(
					found.name.clone(),
					found.currency_code.clone(),
					found.balance_minor,
					found.on_budget,
				)
			})
			.ok_or_else(|| gone("account"))?;
		let (account_name, currency, balance, on_budget) = found;
		if currency != base {
			return Err(refused(format!(
				"{account_name} is in {currency}. Add this from the account instead."
			)));
		}
		if envelope.is_some() && !on_budget {
			return Err(refused(format!(
				"{account_name} is not in the plan, so nothing on it goes in an envelope."
			)));
		}
		let day = match date {
			Some(date) => date
				.parse::<NaiveDate>()
				.map_err(|_| refused("That is not a day."))?,
			None => self.reader.today(),
		};
		if day > self.reader.today() {
			return Err(refused("That day is still to come."));
		}
		let signed = if *income {
			*amount_minor
		} else {
			amount_minor.saturating_neg()
		};
		let after = balance
			.checked_add(signed)
			.ok_or_else(|| refused("That amount is too large."))?;
		let mut changes = vec![self.change(account_name, balance, after)];
		let mut warnings = Vec::new();
		if let Some(id) = envelope {
			let pot = self.pot(self.month(0), id).await?;
			if month_key_of(day) == self.month(0) {
				let left = pot.available.saturating_add(signed);
				if left < 0 && pot.available >= 0 {
					warnings.push(format!("{} would go below zero.", pot.name));
				}
				changes.push(self.change(format!("Left in {}", pot.name), pot.available, left));
			} else {
				changes.push(Change {
					label: "Envelope".to_owned(),
					before: None,
					after: pot.name,
				});
			}
		}
		changes.push(Change {
			label: "Day".to_owned(),
			before: None,
			after: day_name(day),
		});
		if let Some(note) = note {
			changes.push(Change {
				label: "Note".to_owned(),
				before: None,
				after: note.clone(),
			});
		}
		let amount = self.money(*amount_minor);
		Ok(Plan {
			title: if *income {
				format!("Add {amount} from {payee}")
			} else {
				format!("Add {amount} spent at {payee}")
			},
			changes,
			warnings,
			write: Write {
				endpoint: "transaction".to_owned(),
				method: "create".to_owned(),
				args: json!({"input": {
					"accountId": account,
					"date": day.to_string(),
					"amountMinor": signed,
					"payeeName": payee,
					"description": payee,
					"memo": note,
					"lines": [{"amountMinor": signed, "envelopeId": envelope}],
				}}),
			},
		})
	}

	async fn categorise(&mut self, transaction: &str, envelope: &str) -> Result<Plan> {
		let pot = self.pot(self.month(0), envelope).await?;
		let view = Box::pin(budget::register_call(
			self.state,
			self.user,
			"transaction",
			"get",
			&json!({"transactionId": transaction}),
		))
		.await
		.map_err(|_| gone("transaction"))?;
		let header = &view["transaction"];
		if header["entityId"].as_str() != Some(self.entity_id().as_str()) {
			return Err(gone("transaction"));
		}
		if !view["transferPeer"].is_null() {
			return Err(refused("A transfer between accounts goes in no envelope."));
		}
		let lines = view["lines"].as_array().cloned().unwrap_or_default();
		let split = lines.len() > 1;
		if split && !lines.iter().any(|line| line["envelopeId"].is_null()) {
			return Err(refused(
				"This transaction is split between envelopes. Change it from the account.",
			));
		}
		let mut held = None;
		let coded: Vec<Value> = if lines.is_empty() {
			vec![json!({"amountMinor": header["amountMinor"], "envelopeId": envelope})]
		} else {
			lines
				.into_iter()
				.map(|mut line| {
					if !split {
						held = line["envelopeId"].as_str().map(str::to_owned);
					}
					// Only the part of a split that no envelope holds yet.
					if !split || line["envelopeId"].is_null() {
						line["envelopeId"] = json!(envelope);
					}
					line
				})
				.collect()
		};
		if held.as_deref() == Some(envelope) {
			return Err(refused(format!("It is already in {}.", pot.name)));
		}
		let before = match held {
			Some(id) => self.pot(self.month(0), &id).await.ok().map(|pot| pot.name),
			None => None,
		};
		let currency = view["accountCurrencyCode"].as_str().unwrap_or_default();
		let amount = format_minor_for_code(
			header["amountMinor"].as_i64().unwrap_or(0).saturating_abs(),
			currency,
		);
		let name = view["payeeName"]
			.as_str()
			.or_else(|| header["description"].as_str())
			.map(str::trim)
			.filter(|name| !name.is_empty())
			.unwrap_or("this transaction");
		Ok(Plan {
			title: format!("Put {amount} at {name} in {}", pot.name),
			changes: vec![Change {
				label: "Envelope".to_owned(),
				before: before.or_else(|| Some("None".to_owned())),
				after: pot.name,
			}],
			warnings: Vec::new(),
			write: Write {
				endpoint: "transaction".to_owned(),
				method: "update".to_owned(),
				args: json!({
					"transactionId": transaction,
					"input": {
						"accountId": header["accountId"],
						"date": header["date"].as_str().map(|date| date.get(..10).unwrap_or(date).to_owned()),
						"amountMinor": header["amountMinor"],
						"status": header["status"],
						"flag": header["flag"],
						"payeeId": header["payeeId"],
						"description": header["description"],
						"memo": header["memo"],
						"lines": coded,
					},
				}),
			},
		})
	}
}

fn read_press(action: &str, value: &Value, entity: &Entity) -> Result<Edit> {
	// The action's own rules name fields a person never sees, so what they
	// read is one plain sentence.
	match Press::read(
		action,
		value,
		currency_decimals_for_code(&entity.base_currency_code),
	) {
		Ok(Press::Edit(edit)) => Ok(edit),
		Ok(_) => Err(refused("That button changes nothing.")),
		Err(_) => Err(refused(
			"Fill in the rest first: something this needs is missing or is not an amount.",
		)),
	}
}

/// Says what a press would change. Nothing has changed yet.
///
/// `spec` is the widget the button is in: a button it does not have is
/// refused, whatever the app sends.
///
/// # Errors
///
/// The access errors of the budget, and `ValidationException` for a press
/// that cannot be done.
pub async fn preview(
	state: &BackendState,
	user: User,
	entity_id: Id<Entity>,
	widget: Option<Id<Widget>>,
	spec: &WidgetSpec,
	action: &str,
	value: &Value,
) -> Result<EditPreview> {
	state
		.require_entity(user, entity_id, RoleLevel::Editor)
		.await?;
	if !is_edit(action) || !server::permissions_of(spec).edits.contains(action) {
		return Err(refused("This widget has no such button."));
	}
	let reader = Reader::open(state, user, entity_id).await?;
	let edit = read_press(action, value, reader.entity())?;
	let plan = Box::pin(
		Planner {
			reader,
			state,
			user,
		}
		.plan(&edit),
	)
	.await?;
	if server::has_hidden(&plan.title)
		|| plan
			.changes
			.iter()
			.any(|change| server::has_hidden(&change.after))
	{
		return Err(refused("That text has characters nobody can see."));
	}
	let now = Utc::now();
	// Old questions are nobody's any more.
	WidgetEdit::query()
		.filter(|e| e.user_id.eq(user) & e.created_at.lt(now - Duration::days(KEPT_DAYS)))
		.delete(&state.db)
		.await?;
	let row = NewWidgetEdit {
		user_id: user,
		entity_id,
		widget_id: widget,
		action: action.to_owned(),
		value_json: value.to_string(),
		summary: plan.title.clone(),
		basis: plan.basis(),
		status: WAITING.to_owned(),
		expires_at: now + Duration::minutes(MINUTES),
		applied_at: None,
	}
	.insert(&state.db)
	.await?;
	Ok(EditPreview {
		id: row.id.to_string(),
		title: plan.title,
		changes: plan.changes,
		warnings: plan.warnings,
	})
}

/// Turns `from` into `to`, once, however many ask at the same time.
async fn turn(
	state: &BackendState,
	id: Id<WidgetEdit>,
	from: &str,
	to: &str,
	at: Option<DateTime<Utc>>,
) -> Result<bool> {
	let changed = WidgetEdit::update()
		.filter(|e| e.id.eq(id) & e.status.eq(from.to_owned()))
		.set(|e| e.status, to.to_owned())
		.set(|e| e.applied_at, at)
		.run(&state.db)
		.await?;
	Ok(changed > 0)
}

/// Makes the change the person was asked about, and answers what it was.
///
/// Asking twice about the same one, such as after a lost connection, answers
/// the same without doing it again.
///
/// # Errors
///
/// `NotFoundException` for someone else's question, `ValidationException`
/// when it is too old or the figures behind it moved, and whatever the
/// writer refuses; then nothing has changed.
pub async fn confirm(state: &BackendState, user: User, id: Id<WidgetEdit>) -> Result<String> {
	let row = WidgetEdit::query()
		.filter(|e| e.id.eq(id) & e.user_id.eq(user))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Change not found."))?;
	let (entity, _) = state
		.require_entity(user, row.entity_id, RoleLevel::Editor)
		.await?;
	if row.status == APPLIED {
		return Ok(row.summary);
	}
	if row.expires_at < Utc::now() {
		return Err(moved());
	}
	let value: Value = serde_json::from_str(&row.value_json)
		.map_err(|_| ApiError::internal("Invalid stored change"))?;
	let edit = read_press(&row.action, &value, &entity)?;
	let reader = Reader::open(state, user, row.entity_id).await?;
	let plan = Box::pin(
		Planner {
			reader,
			state,
			user,
		}
		.plan(&edit),
	)
	.await
	.map_err(|_| moved())?;
	if plan.basis() != row.basis {
		return Err(moved());
	}
	if !turn(state, id, WAITING, APPLIED, Some(Utc::now())).await? {
		return Ok(row.summary);
	}
	let Write {
		endpoint,
		method,
		args,
	} = &plan.write;
	let done = if endpoint == "transaction" {
		Box::pin(budget::register_call(state, user, endpoint, method, args)).await
	} else {
		Box::pin(budget::household_call(state, user, endpoint, method, args)).await
	};
	if let Err(error) = done {
		turn(state, id, APPLIED, WAITING, None).await?;
		return Err(error);
	}
	Ok(row.summary)
}
