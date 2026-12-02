//! Manage recurring schedules and act on their occurrences.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDate;
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_money::Currency;
use openbudget_money::MAX_SAFE_MINOR;
use openbudget_money::currency_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_units;
use openbudget_money::parse_minor_units;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::CreateRecurring;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::RecurrenceFrequency;
use openbudget_serverpod_client::RecurringField;
use openbudget_serverpod_client::RecurringReference;
use openbudget_serverpod_client::RecurringTransaction;
use openbudget_serverpod_client::UpdateRecurring;

use crate::components::calendar::DatePicker;
use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::RecurringCalendar;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::initial_date;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::session::{self};
use crate::services::tasks;
use crate::theme;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Recurring {
	pub entity_id: String,
}

struct Snapshot {
	schedules: Vec<RecurringTransaction>,
	accounts: HashMap<String, Account>,
	due: usize,
}

#[derive(Clone, Copy)]
enum FormMode {
	Add,
	Edit(usize),
}

impl FormMode {
	fn original(self, snapshot: &Snapshot) -> Option<&RecurringTransaction> {
		match self {
			Self::Add => None,
			Self::Edit(index) => Some(&snapshot.schedules[index]),
		}
	}
}

#[derive(Clone)]
struct Draft {
	account_id: Option<String>,
	description: String,
	amount: String,
	expense: bool,
	frequency: RecurrenceFrequency,
	next_date: String,
	end_date: String,
	payee_id: Option<String>,
	envelope_id: Option<String>,
	memo: String,
	error: Option<&'static str>,
	open_picker: Option<ReferenceKind>,
	details: bool,
	account_open: bool,
}

impl Draft {
	fn new() -> Self {
		Self {
			account_id: None,
			description: String::new(),
			amount: String::new(),
			expense: true,
			frequency: RecurrenceFrequency::Monthly,
			next_date: initial_date(),
			end_date: String::new(),
			payee_id: None,
			envelope_id: None,
			memo: String::new(),
			error: None,
			open_picker: None,
			details: false,
			account_open: false,
		}
	}

	fn edit(original: &RecurringTransaction, currency: &Currency) -> Self {
		Self {
			account_id: Some(original.account_id.clone()),
			description: original.description.clone(),
			amount: format_minor_units(original.amount_minor, currency.decimals)
				.trim_start_matches('-')
				.to_owned(),
			expense: original.amount_minor < 0,
			frequency: original.frequency,
			next_date: date_label(&original.next_date).to_owned(),
			end_date: original
				.end_date
				.as_deref()
				.map_or("", date_label)
				.to_owned(),
			payee_id: original.payee_id.clone(),
			envelope_id: original.envelope_id.clone(),
			memo: original.memo.clone().unwrap_or_default(),
			error: None,
			open_picker: None,
			details: false,
			account_open: false,
		}
	}

	fn prepare(&self, snapshot: &Snapshot, mode: FormMode) -> Result<Save, &'static str> {
		let account_id = self.account_id.as_deref().ok_or("Choose an account.")?;
		let currency = snapshot
			.accounts
			.get(account_id)
			.and_then(schedule_currency)
			.ok_or("Choose an open transactions account with a supported currency.")?;
		let description = self.description.trim();
		if description.is_empty() {
			return Err("Enter a description.");
		}

		let amount = parse_minor_units(&self.amount, currency.decimals)
			.filter(|amount| (1..=MAX_SAFE_MINOR).contains(amount))
			.ok_or("Enter a positive amount within the currency’s precision and allowed range.")?;
		let amount_minor = if self.expense { -amount } else { amount };
		let next_date =
			civil_date(&self.next_date).ok_or("Enter a valid schedule date as YYYY-MM-DD.")?;
		let end_date = if self.end_date.trim().is_empty() {
			None
		} else {
			Some(civil_date(&self.end_date).ok_or("Enter a valid end date as YYYY-MM-DD.")?)
		};
		if end_date.is_some_and(|end| end < next_date) {
			return Err("The end date must be on or after the schedule date.");
		}

		let memo = self.memo.trim();
		if let Some(original) = mode.original(snapshot) {
			let id = original.id.clone().ok_or("This schedule is unavailable.")?;
			let original_end = original.end_date.as_deref().map(date_label);
			let end_change = match end_date {
				Some(date) if Some(date) != original_end => RecurringField::Set(utc_midnight(date)),
				None if original_end.is_some() => RecurringField::Clear,
				_ => RecurringField::Keep,
			};
			let input = UpdateRecurring {
				description: (description != original.description).then(|| description.to_owned()),
				amount_minor: (amount_minor != original.amount_minor).then_some(amount_minor),
				frequency: (self.frequency != original.frequency).then_some(self.frequency),
				// A background posting may have advanced the date since the form opened.
				next_date: (next_date != date_label(&original.next_date))
					.then(|| utc_midnight(next_date)),
				payee: reference_change(&self.payee_id, &original.payee_id),
				envelope: reference_change(&self.envelope_id, &original.envelope_id),
				memo: (memo != original.memo.as_deref().unwrap_or_default())
					.then(|| memo.to_owned()),
				end_date: end_change,
			};
			if input == UpdateRecurring::default() {
				return Err("Change a field before saving.");
			}

			return Ok(Save::Edit {
				id,
				account_id: account_id.to_owned(),
				input,
			});
		}

		Ok(Save::Add(CreateRecurring {
			account_id: account_id.to_owned(),
			description: description.to_owned(),
			amount_minor,
			frequency: self.frequency,
			next_date: utc_midnight(next_date),
			payee_id: self.payee_id.clone(),
			envelope_id: self.envelope_id.clone(),
			memo: (!memo.is_empty()).then(|| memo.to_owned()),
			end_date: end_date.map(utc_midnight),
		}))
	}
}

fn schedule_currency(account: &Account) -> Option<&'static Currency> {
	if account.balance_source != "transactions" || account.closed_at.is_some() {
		return None;
	}

	currency_for_code(&account.currency_code)
}

fn reference_change(value: &Option<String>, original: &Option<String>) -> RecurringField<String> {
	match value {
		_ if value == original => RecurringField::Keep,
		Some(id) => RecurringField::Set(id.clone()),
		None => RecurringField::Clear,
	}
}

fn date_label(date: &str) -> &str {
	date.split_once('T').map_or(date, |(day, _)| day)
}

fn civil_date(text: &str) -> Option<&str> {
	let text = text.trim();
	let day = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
	(text.len() == 10 && text >= "1900-01-01" && day.to_string() == text).then_some(text)
}

#[cfg(test)]
mod date_validation_tests {
	use super::*;

	#[test]
	fn required_date_still_rejects_empty_and_invalid_dates() {
		let account: Account = serde_json::from_value(serde_json::json!({
			"id": "account", "entityId": "entity", "name": "Savings", "kind": "checking",
			"currencyCode": "KWD", "balanceSource": "transactions", "balanceMinor": 0,
			"onBudget": true
		}))
		.unwrap();
		let snapshot = Snapshot {
			schedules: vec![],
			accounts: HashMap::from([("account".into(), account)]),
			due: 0,
		};
		let mut draft = Draft::new();
		draft.account_id = Some("account".into());
		draft.description = "Contract fees".into();
		draft.amount = "12.345".into();
		for value in ["", "2027-02-29"] {
			draft.next_date = value.into();
			assert!(matches!(
				draft.prepare(&snapshot, FormMode::Add),
				Err("Enter a valid schedule date as YYYY-MM-DD.")
			));
		}
	}
}

fn utc_midnight(date: &str) -> String {
	format!("{date}T00:00:00.000Z")
}

enum Save {
	Add(CreateRecurring),
	Edit {
		id: String,
		account_id: String,
		input: UpdateRecurring,
	},
}

struct References {
	payees: Vec<RecurringReference>,
	envelopes: Vec<RecurringReference>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReferenceKind {
	Payee,
	Envelope,
}

#[derive(Clone)]
enum ReferenceLoad {
	Loading,
	Ready(Arc<References>),
	Unavailable,
}

#[derive(Clone, PartialEq, Eq)]
enum Action {
	PostDue,
	Skip { id: String, date: String },
}

#[derive(Clone, Copy)]
enum Outcome {
	Posted(usize),
	Skipped,
	Added,
	Edited,
}

#[derive(Clone)]
enum Stage {
	Loading,
	Unavailable,
	Ready(Arc<Snapshot>),
	Confirming(Arc<Snapshot>, Arc<Action>),
	Editing(Arc<Snapshot>, Arc<FormMode>),
	Submitting,
	RecoveryRequired,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
	All,
	Expenses,
	Income,
}

impl Filter {
	fn includes(self, schedule: &RecurringTransaction) -> bool {
		match self {
			Self::All => true,
			Self::Expenses => schedule.amount_minor < 0,
			Self::Income => schedule.amount_minor > 0,
		}
	}
}

#[derive(Clone)]
struct Screen {
	navigation: Navigation,
	route: Recurring,
	session: Session,
	generation: u64,
	budget_accounts: BudgetAccounts,
	stage: RwSignal<Stage>,
	outcome: RwSignal<Option<Outcome>>,
	draft: RwSignal<Draft>,
	references: RwSignal<ReferenceLoad>,
	date_picker: DatePicker,
	/// The label of the button that opened the schedule form, and the focus
	/// request that sends focus back to it when the form closes.
	returning: RwSignal<Option<String>>,
	opener: FocusRequest,
}

impl Screen {
	fn is_current(&self) -> bool {
		self.navigation.current() == self.route.clone().into()
			&& self.stage.try_get_untracked().is_some()
	}

	fn active(&self) -> bool {
		self.is_current() && self.session.generation() == self.generation
	}

	fn load(&self) {
		self.stage.set(Stage::Loading);
		let screen = self.clone();
		tasks::spawn(async move {
			if !screen.active() {
				return;
			}
			let result = screen
				.session
				.request(|client, token| {
					let screen = &screen;
					let entity = &screen.route.entity_id;
					async move {
						if !screen.active() {
							return Err(Error::Transport);
						}
						let schedules = client.list_recurring(&token, entity).await?;
						if schedules.iter().any(|item| item.entity_id != *entity) {
							return Err(Error::InvalidPayload);
						}
						if !screen.active() {
							return Err(Error::Transport);
						}
						let due = client.count_recurring_due(&token, entity).await?;
						if !screen.active() {
							return Err(Error::Transport);
						}
						let accounts = client.list_accounts(&token, entity).await?;
						if screen.active() {
							screen.budget_accounts.publish(accounts.clone());
						}
						let accounts = accounts
							.into_iter()
							.filter(|account| account.entity_id == *entity)
							.filter_map(|account| Some((account.id.clone()?, account)))
							.collect();
						Ok(Snapshot {
							schedules,
							accounts,
							due,
						})
					}
				})
				.await;
			if !screen.is_current() {
				return;
			}
			if matches!(result, Err(SessionError::SignedOut)) && !screen.session.is_signed_in() {
				screen.navigation.replace(Login);
			} else if screen.active() {
				screen.stage.set(match result {
					Ok(data) => Stage::Ready(Arc::new(data)),
					Err(_) => Stage::Unavailable,
				});
			}
		});
	}

	fn refresh_button(&self, label: &str) -> Element {
		let screen = self.clone();
		calm::action(label).on_press(move || screen.reload())
	}

	fn reload(&self) {
		if self.active()
			&& matches!(
				self.stage.get_untracked(),
				Stage::Ready(_) | Stage::Unavailable | Stage::RecoveryRequired
			) {
			self.load();
		}
	}

	fn edit_button(&self, snapshot: &Arc<Snapshot>, mode: FormMode, label: String) -> Element {
		let screen = self.clone();
		let snapshot = snapshot.clone();
		let returning = self.returning.get_untracked().as_ref() == Some(&label);
		let opened = label.clone();
		let button = if matches!(mode, FormMode::Add) {
			SketchPrimary(label)
		} else {
			calm::action(label)
		};
		let button = if returning {
			button.focus_on(self.opener)
		} else {
			button
		};
		button.on_press(move || {
			if !screen.active()
				|| !matches!(screen.stage.get_untracked(), Stage::Ready(current)
					if Arc::ptr_eq(&current, &snapshot))
			{
				return;
			}

			let draft = match mode.original(&snapshot) {
				Some(original) => {
					let Some(currency) = snapshot
						.accounts
						.get(&original.account_id)
						.and_then(schedule_currency)
					else {
						return;
					};
					Draft::edit(original, currency)
				}
				None => Draft::new(),
			};
			screen.returning.set(Some(opened.clone()));
			let mode = Arc::new(mode);
			screen.draft.set(draft);
			screen
				.stage
				.set(Stage::Editing(snapshot.clone(), mode.clone()));
			screen.load_references(&mode);
		})
	}

	fn is_editing(&self, mode: &Arc<FormMode>) -> bool {
		self.active()
			&& matches!(self.stage.get_untracked(), Stage::Editing(_, current)
				if Arc::ptr_eq(&current, mode))
	}

	fn load_references(&self, mode: &Arc<FormMode>) {
		self.references.set(ReferenceLoad::Loading);
		let screen = self.clone();
		let mode = mode.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let screen = &screen;
					let mode = &mode;
					async move {
						let entity = &screen.route.entity_id;
						if !screen.is_editing(mode) {
							return Err(Error::Transport);
						}
						let mut payees = client.list_payees(&token, entity).await?;
						if !screen.is_editing(mode) {
							return Err(Error::Transport);
						}
						let mut envelopes = client.list_envelopes(&token, entity).await?;
						for options in [&mut payees, &mut envelopes] {
							options.retain(|item| item.entity_id == *entity && item.id.is_some());
						}
						Ok(References { payees, envelopes })
					}
				})
				.await;
			if screen.is_editing(&mode) {
				screen.references.set(match result {
					Ok(options) => ReferenceLoad::Ready(Arc::new(options)),
					Err(_) => ReferenceLoad::Unavailable,
				});
			} else if screen.is_current()
				&& matches!(result, Err(SessionError::SignedOut))
				&& !screen.session.is_signed_in()
			{
				screen.navigation.replace(Login);
			}
		});
	}

	fn change(&self, mode: &Arc<FormMode>, action: impl FnOnce(&mut Draft)) {
		if self.is_editing(mode) {
			self.draft.update(|draft| {
				action(draft);
				draft.error = None;
			});
		}
	}

	fn save(&self, mode: &Arc<FormMode>) {
		if !self.is_editing(mode) {
			return;
		}
		let Stage::Editing(snapshot, _) = self.stage.get_untracked() else {
			return;
		};
		let save = match self.draft.get_untracked().prepare(&snapshot, **mode) {
			Ok(save) => save,
			Err(error) => {
				self.draft.update(|draft| draft.error = Some(error));
				return;
			}
		};
		let entity = self.route.entity_id.clone();
		self.mutate(move |client, token| {
			async move {
				let (schedule, outcome) = match save {
					Save::Add(input) => {
						let created = client.create_recurring(&token, &input).await?;
						if created.account_id != input.account_id
							|| created.id.as_deref().is_none_or(str::is_empty)
						{
							return Err(Error::InvalidPayload);
						}
						(created, Outcome::Added)
					}
					Save::Edit {
						id,
						account_id,
						input,
					} => {
						let updated = client.update_recurring(&token, &id, &input).await?;
						if updated.id.as_ref() != Some(&id) || updated.account_id != account_id {
							return Err(Error::InvalidPayload);
						}
						(updated, Outcome::Edited)
					}
				};
				if schedule.entity_id != entity {
					return Err(Error::InvalidPayload);
				}
				Ok(outcome)
			}
		});
	}

	fn mutate<F, Fut>(&self, operation: F)
	where
		F: FnOnce(Client, String) -> Fut + 'static,
		Fut: std::future::Future<Output = Result<Outcome, Error>>,
	{
		self.stage.set(Stage::Submitting);
		self.outcome.set(None);
		let screen = self.clone();
		tasks::spawn(async move {
			if !screen.active() {
				return;
			}
			let result = screen
				.session
				.request_once(screen.generation, operation)
				.await;
			if !screen.active() {
				return;
			}
			match result {
				Ok(outcome) => {
					screen.outcome.set(Some(outcome));
					screen.load();
				}
				Err(_) => screen.stage.set(Stage::RecoveryRequired),
			}
		});
	}

	fn offer(&self, snapshot: &Arc<Snapshot>, action: Action, label: String) -> Element {
		let screen = self.clone();
		let snapshot = snapshot.clone();
		calm::action(label).on_press(move || {
			if screen.active()
				&& let Stage::Ready(current) = screen.stage.get_untracked()
				&& Arc::ptr_eq(&current, &snapshot)
			{
				screen
					.stage
					.set(Stage::Confirming(current, Arc::new(action.clone())));
			}
		})
	}

	fn confirmation(&self, action: &Arc<Action>, prompt: String, label: &str) -> Element {
		let screen = self.clone();
		let cancel = self.clone();
		let selected = action.clone();
		let cancelled = action.clone();
		View()
			.role(Role::Group)
			.aria_label("Confirm occurrence action")
			.class("gap-2")
			.child(Text(prompt))
			.child(SketchPrimary(label).on_press(move || screen.submit(&selected)))
			.child(calm::action("Cancel").on_press(move || {
				if cancel.active()
					&& let Stage::Confirming(data, current) = cancel.stage.get_untracked()
					&& Arc::ptr_eq(&current, &cancelled)
				{
					cancel.stage.set(Stage::Ready(data));
				}
			}))
	}

	fn submit(&self, action: &Arc<Action>) {
		if !self.active()
			|| !matches!(self.stage.get_untracked(), Stage::Confirming(_, current)
				if Arc::ptr_eq(&current, action))
		{
			return;
		}
		let entity = self.route.entity_id.clone();
		let action = action.clone();
		self.mutate(move |client, token| {
			async move {
				match action.as_ref() {
					Action::PostDue => {
						client
							.post_recurring_due(&token, &entity)
							.await
							.map(Outcome::Posted)
					}
					Action::Skip { id, date } => {
						let updated = client.skip_recurring_occurrence(&token, id, date).await?;
						if updated.id.as_ref() != Some(id) || updated.entity_id != entity {
							return Err(Error::InvalidPayload);
						}
						Ok(Outcome::Skipped)
					}
				}
			}
		});
	}
}

pub(super) fn frequency_label(frequency: RecurrenceFrequency) -> &'static str {
	match frequency {
		RecurrenceFrequency::Daily => "Daily",
		RecurrenceFrequency::Weekly => "Weekly",
		RecurrenceFrequency::Biweekly => "Every two weeks",
		RecurrenceFrequency::Monthly => "Monthly",
		RecurrenceFrequency::Yearly => "Yearly",
	}
}

fn editor_field(
	screen: &Screen,
	mode: &Arc<FormMode>,
	label: &str,
	value: &str,
	placeholder: &str,
	keyboard: Keyboard,
	field: fn(&mut Draft) -> &mut String,
) -> Element {
	let submit = screen.clone();
	let submit_mode = mode.clone();
	let screen = screen.clone();
	let mode = mode.clone();
	labeled_editor(
		label,
		calm_forms::submits(
			TextInput()
				.placeholder(placeholder)
				.keyboard(keyboard)
				.value(value)
				.on_change(move |value| {
					screen.change(&mode, |draft| *field(draft) = value.to_owned());
				}),
			move || submit.save(&submit_mode),
		),
		3,
	)
}

fn editor_radio(
	screen: &Screen,
	mode: &Arc<FormMode>,
	label: String,
	selected: bool,
	change: impl Fn(&mut Draft) + Send + Sync + 'static,
) -> calm_forms::Choice {
	let screen = screen.clone();
	let mode = mode.clone();
	calm_forms::choice(&label, selected).on_press(move || screen.change(&mode, &change))
}

#[track_caller]
fn radio_group(label: &str, choices: impl IntoIterator<Item = calm_forms::Choice>) -> Element {
	View()
		.class("gap-1")
		.child(Text(label).class("text-base font-semibold"))
		.child(calm_forms::choice_group(label, choices))
}

fn reference_picker(
	screen: &Screen,
	mode: &Arc<FormMode>,
	draft: &Draft,
	kind: ReferenceKind,
	options: &[RecurringReference],
) -> Element {
	let (label, empty, unavailable, selected, field): (
		_,
		_,
		_,
		_,
		fn(&mut Draft) -> &mut Option<String>,
	) = match kind {
		ReferenceKind::Payee => {
			(
				"Payee",
				"No payee",
				"Current payee unavailable",
				&draft.payee_id,
				|draft| &mut draft.payee_id,
			)
		}
		ReferenceKind::Envelope => {
			(
				"Envelope",
				"No envelope",
				"Current envelope unavailable",
				&draft.envelope_id,
				|draft| &mut draft.envelope_id,
			)
		}
	};
	let current = selected.as_ref().map_or(empty, |id| {
		options
			.iter()
			.find(|option| option.id.as_ref() == Some(id))
			.map_or(unavailable, |option| option.name.as_str())
	});
	let sc = screen.clone();
	let editor = mode.clone();
	let open = draft.open_picker == Some(kind);
	let mut picker = View().class("gap-1").child(
		calm_forms::picker_row(label, current)
			.aria_expanded(open)
			.on_press(move || {
				sc.change(&editor, |draft| draft.open_picker = (!open).then_some(kind))
			}),
	);
	if open {
		let choices = std::iter::once((empty, None)).chain(
			options
				.iter()
				.map(|option| (option.name.as_str(), option.id.clone())),
		);
		picker = picker.child(radio_group(
			label,
			choices.map(|(name, id)| {
				editor_radio(
					screen,
					mode,
					name.to_owned(),
					*selected == id,
					move |draft| {
						*field(draft) = id.clone();
						draft.open_picker = None;
					},
				)
			}),
		));
	}
	picker
}

fn schedule_form(screen: &Screen, snapshot: &Arc<Snapshot>, mode: &Arc<FormMode>) -> Element {
	let draft = screen.draft.get();
	let date = NaiveDate::parse_from_str(&draft.next_date, "%Y-%m-%d").ok();
	let change_screen = screen.clone();
	let change_mode = mode.clone();
	if let Some(calendar) =
		screen
			.date_picker
			.render_optional("Choose schedule date", date, move |day| {
				change_screen.change(&change_mode, |draft| draft.next_date = day.to_string());
			}) {
		return calendar;
	}
	let editing = matches!(**mode, FormMode::Edit(_));
	let heading = if editing {
		"Edit schedule"
	} else {
		"Add schedule"
	};
	let mut form = View()
		.role(Role::Group)
		.aria_label(heading)
		.class("gap-3")
		.child(calm::section_heading(heading));
	let account = draft
		.account_id
		.as_ref()
		.and_then(|id| snapshot.accounts.get(id));
	if editing {
		if let Some(account) = account {
			let direction = if draft.expense { "Expense" } else { "Income" };
			form = form
				.child(Text(account.name.clone()))
				.child(Text(direction));
		}
	} else {
		let mut accounts: Vec<_> = snapshot
			.accounts
			.iter()
			.filter_map(|(id, account)| Some((id, account, schedule_currency(account)?)))
			.collect();
		accounts.sort_by(|(id, account, _), (other_id, other, _)| {
			(&account.name, id).cmp(&(&other.name, other_id))
		});
		if accounts.is_empty() {
			form = form.child(
				Text("No open transactions accounts with a supported currency.").role(Role::Status),
			);
		} else {
			let sc = screen.clone();
			let editor = mode.clone();
			form = form.child(
				calm_forms::picker_row(
					"Account",
					account.map_or("Choose account", |account| account.name.as_str()),
				)
				.aria_expanded(draft.account_open)
				.on_press(move || {
					sc.change(&editor, |draft| draft.account_open = !draft.account_open)
				}),
			);
			if draft.account_open {
				form = form.child(radio_group(
					"Account",
					accounts.into_iter().map(|(id, account, currency)| {
						let id = id.clone();
						editor_radio(
							screen,
							mode,
							format!("{} ({})", account.name, currency.code),
							draft.account_id.as_ref() == Some(&id),
							move |draft| {
								if draft.account_id.as_ref() != Some(&id) {
									draft.account_id = Some(id.clone());
									draft.amount.clear();
								}
								draft.account_open = false;
							},
						)
					}),
				));
			}
		}
	}
	form = form.child(editor_field(
		screen,
		mode,
		"Description",
		&draft.description,
		"",
		Keyboard::Text,
		|draft| &mut draft.description,
	));
	if let Some(currency) = account.and_then(schedule_currency) {
		form = form.child(editor_field(
			screen,
			mode,
			&format!("Amount ({})", currency.code),
			&draft.amount,
			"",
			calm_forms::amount_keyboard(currency.code),
			|draft| &mut draft.amount,
		));
	}
	if !editing {
		form = form.child(radio_group(
			"Direction",
			[("Expense", true), ("Income", false)].map(|(label, expense)| {
				editor_radio(
					screen,
					mode,
					label.into(),
					draft.expense == expense,
					move |draft| draft.expense = expense,
				)
			}),
		));
	}
	let frequency = [
		RecurrenceFrequency::Daily,
		RecurrenceFrequency::Weekly,
		RecurrenceFrequency::Biweekly,
		RecurrenceFrequency::Monthly,
		RecurrenceFrequency::Yearly,
	];
	form = form.child(radio_group(
		"Frequency",
		frequency.map(|choice| {
			editor_radio(
				screen,
				mode,
				frequency_label(choice).into(),
				draft.frequency == choice,
				move |draft| draft.frequency = choice,
			)
		}),
	));
	let date_label = if editing { "Next date" } else { "Start date" };
	form = form.child(calm_forms::required_date_picker(
		screen.date_picker,
		date_label,
		date,
	));
	let sc = screen.clone();
	let editor = mode.clone();
	form = form.child(
		calm_forms::disclosure("More details", draft.details)
			.on_press(move || sc.change(&editor, |draft| draft.details = !draft.details)),
	);
	if draft.details {
		form = form
			.child(editor_field(
				screen,
				mode,
				"End date (optional)",
				&draft.end_date,
				"YYYY-MM-DD",
				Keyboard::Text,
				|draft| &mut draft.end_date,
			))
			.child(editor_field(
				screen,
				mode,
				"Memo (optional)",
				&draft.memo,
				"",
				Keyboard::Text,
				|draft| &mut draft.memo,
			));
	}
	form = match screen.references.get() {
		ReferenceLoad::Ready(options) => {
			form.child(reference_picker(
				screen,
				mode,
				&draft,
				ReferenceKind::Payee,
				&options.payees,
			))
			.child(reference_picker(
				screen,
				mode,
				&draft,
				ReferenceKind::Envelope,
				&options.envelopes,
			))
		}
		ReferenceLoad::Loading => form.child(calm::status("Loading payees and envelopes…")),
		ReferenceLoad::Unavailable => {
			let screen = screen.clone();
			let mode = mode.clone();
			form.child(calm::error_retry(
				"Could not load payees and envelopes.",
				move || {
					if screen.is_editing(&mode)
						&& matches!(
							screen.references.get_untracked(),
							ReferenceLoad::Unavailable
						) {
						screen.load_references(&mode);
					}
				},
			))
		}
	};
	if let Some(error) = draft.error {
		form = form.child(Text(error).role(Role::Alert));
	}
	let save = screen.clone();
	let save_mode = mode.clone();
	let cancel = screen.clone();
	let cancel_mode = mode.clone();
	let snapshot = snapshot.clone();
	let close = move || {
		if !cancel.is_editing(&cancel_mode) {
			return false;
		}
		cancel.stage.set(Stage::Ready(snapshot.clone()));
		true
	};
	let escape = close.clone();
	let form = form
		.child(SketchPrimary("Save schedule").on_press(move || save.save(&save_mode)))
		.child(calm::action("Cancel").on_press(move || {
			close();
		}));
	calm::closes_on_escape(form, Some(screen.opener), escape)
}

pub(super) fn schedule_amount(
	schedule: &RecurringTransaction,
	account: Option<&Account>,
) -> String {
	account.map_or_else(
		|| "Amount unavailable".to_owned(),
		|account| {
			if currency_for_code(&account.currency_code).is_some() {
				format_minor_for_code(schedule.amount_minor, &account.currency_code)
			} else {
				format!(
					"{} {} minor units",
					schedule.amount_minor, account.currency_code
				)
			}
		},
	)
}

fn schedule_card(
	screen: &Screen,
	snapshot: &Arc<Snapshot>,
	index: usize,
	confirmation: Option<&Arc<Action>>,
) -> Element {
	let schedule = &snapshot.schedules[index];
	let account = snapshot.accounts.get(&schedule.account_id);
	let account_name = account.map_or("Account unavailable", |account| &account.name);
	let amount = schedule_amount(schedule, account);
	let date = calm_forms::display_date(&schedule.next_date);
	let cadence = frequency_label(schedule.frequency);
	let mut card = View()
		.class("gap-2 py-3")
		.child(crate::components::calm::row_rule(
			crate::components::calm::Rule::Light,
		))
		.child(
			View()
				.class("flex-row flex-wrap justify-between gap-2")
				.child(
					Text(
						if schedule.description.trim().is_empty() {
							"No description"
						} else {
							&schedule.description
						}
						.to_owned(),
					)
					.class("text-base font-semibold"),
				)
				.child(
					Text(amount)
						.class("text-lg")
						.class(theme::FIGURES)
						.class(theme::LARGE_LEADING),
				),
		)
		.child(Text(account_name.to_owned()));
	if schedule.is_active {
		card = card
			.child(Text(cadence))
			.child(Text(format!("Next {date}")));
		if let Some(id) = &schedule.id {
			let skip = Action::Skip {
				id: id.clone(),
				date: schedule.next_date.clone(),
			};
			if let Some(action) = confirmation {
				if action.as_ref() == &skip {
					card = card.child(screen.confirmation(
						action,
						format!(
							"Skip the next occurrence of {} (shown for {date})?",
							schedule.description
						),
						"Confirm skip",
					));
				}
			} else {
				card = card.child(screen.offer(
					snapshot,
					skip,
					format!("Skip next occurrence for {}", schedule.description),
				));
			}
		}
	} else {
		card = card.child(Text(cadence)).child(Text("Inactive"));
	}
	if confirmation.is_none()
		&& schedule.id.is_some()
		&& account.and_then(schedule_currency).is_some()
	{
		card = card.child(screen.edit_button(
			snapshot,
			FormMode::Edit(index),
			format!("Edit schedule for {}", schedule.description),
		));
	}
	card
}

fn schedules(
	screen: &Screen,
	snapshot: &Arc<Snapshot>,
	filter: RwSignal<Filter>,
	confirmation: Option<&Arc<Action>>,
) -> Element {
	if snapshot.schedules.is_empty() && confirmation.is_none() {
		return calm::empty(
			"No recurring transactions yet",
			Some(screen.edit_button(snapshot, FormMode::Add, "Add schedule".into())),
		);
	}
	let due = match snapshot.due {
		0 => "No schedules due".to_owned(),
		1 => "1 schedule due".to_owned(),
		count => format!("{count} schedules due"),
	};
	let mut summary = View().class("gap-2").child(calm::section_heading(&due));
	match confirmation {
		Some(action) if *action.as_ref() == Action::PostDue => {
			summary = summary.child(screen.confirmation(
				action,
				"Post all due occurrences for this entity, including missed dates?".into(),
				"Confirm posting",
			));
		}
		None => {
			summary =
				summary.child(screen.edit_button(snapshot, FormMode::Add, "Add schedule".into()));
			if snapshot.due > 0 {
				summary = summary.child(screen.offer(snapshot, Action::PostDue, "Post due".into()));
			}
		}
		_ => {}
	}
	let mut content = View().class("gap-3").child(summary);
	if snapshot.schedules.is_empty() {
		return content.child(Text("No recurring transactions yet"));
	}
	let selected = filter.get();
	let filters = [
		("All", Filter::All),
		("Expenses", Filter::Expenses),
		("Income", Filter::Income),
	];
	content = content.child(crate::components::calm_forms::radio_group(
		"Filter recurring transactions",
		"gap-1",
		filters.into_iter().map(|(label, choice)| {
			let screen = screen.clone();
			calm_forms::choice_disabled(label, selected == choice, confirmation.is_some()).on_press(
				move || {
					if screen.active() && matches!(screen.stage.get_untracked(), Stage::Ready(_)) {
						filter.set(choice);
					}
				},
			)
		}),
	));
	let mut matching = snapshot
		.schedules
		.iter()
		.enumerate()
		.filter(|(_, item)| selected.includes(item))
		.peekable();
	if matching.peek().is_none() {
		content.child(Text("No recurring transactions match this filter.").role(Role::Status))
	} else {
		content.children(
			matching.map(|(index, _)| schedule_card(screen, snapshot, index, confirmation)),
		)
	}
}

fn outcome_label(outcome: Outcome) -> String {
	match outcome {
		Outcome::Posted(0) => "No transactions needed posting.".into(),
		Outcome::Posted(1) => "Posted 1 transaction.".into(),
		Outcome::Posted(count) => format!("Posted {count} transactions."),
		Outcome::Skipped => "Next occurrence skipped.".into(),
		Outcome::Added => "Schedule added.".into(),
		Outcome::Edited => "Schedule updated.".into(),
	}
}

#[component]
pub fn Page(route: &Recurring, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message()).role(Role::Alert);
	};
	if !session.is_signed_in() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (&route.entity_id, generation);
	let screen = Screen {
		navigation: navigation.clone(),
		route: route.clone(),
		budget_accounts: BudgetAccounts::for_budget(&session, &route.entity_id),
		session,
		generation,
		stage: remember_keyed(&key, || Stage::Loading),
		outcome: remember_keyed(&key, || None),
		draft: remember_keyed(&key, Draft::new),
		references: remember_keyed(&key, || ReferenceLoad::Loading),
		date_picker: DatePicker::new(&key),
		returning: remember_keyed(&key, || None),
		opener: FocusRequest::new(),
	};
	let filter = remember_keyed(&key, || Filter::All);
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load());

	let stage = screen.stage.get();
	let calendar = matches!(stage, Stage::Ready(_)).then(|| {
		let screen = screen.clone();
		calm::action("Open recurring calendar ›")
			.aria_label("Open recurring calendar")
			.on_press(move || {
				if screen.active() && matches!(screen.stage.get_untracked(), Stage::Ready(_)) {
					screen.navigation.navigate(RecurringCalendar {
						entity_id: screen.route.entity_id.clone(),
					});
				}
			})
	});
	let body = match stage {
		Stage::Loading => calm::status("Loading recurring transactions…"),
		Stage::Unavailable => {
			let retry = screen.clone();
			calm::error_retry("Could not load recurring transactions.", move || {
				retry.reload()
			})
		}
		Stage::Ready(data) => schedules(&screen, &data, filter, None),
		Stage::Confirming(data, action) => schedules(&screen, &data, filter, Some(&action)),
		Stage::Editing(data, mode) => schedule_form(&screen, &data, &mode),
		Stage::Submitting => calm::status("Updating recurring transactions…"),
		Stage::RecoveryRequired => {
			View()
				.class("gap-3")
				.child(
					Text(
						"Could not confirm the action. Refresh schedules to check their current state.",
					)
					.role(Role::Alert),
				)
				.child(screen.refresh_button("Refresh schedules"))
		}
	};
	calm::page(
		Some(crate::components::budget_navigation::back_to_more(
			navigation,
			&route.entity_id,
		)),
		None,
		"Recurring",
		View().class("gap-4").children(
			calendar
				.into_iter()
				.chain(
					screen
						.outcome
						.get()
						.map(|outcome| Text(outcome_label(outcome)).role(Role::Status)),
				)
				.chain([body]),
		),
	)
}
