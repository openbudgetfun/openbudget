//! Review recurring transactions and act on their occurrences.

use std::collections::HashMap;
use std::sync::Arc;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::WiredRadio;
use openbudget_money::currency_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::RecurrenceFrequency;
use openbudget_serverpod_client::RecurringTransaction;

use crate::components::budget_navigation::budget_navigation;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::sketch_card;
use crate::routes::Login;
use crate::routes::Navigation;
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

#[derive(Clone, PartialEq, Eq)]
enum Action {
	PostDue,
	Skip { id: String, date: String },
}

#[derive(Clone, Copy)]
enum Outcome {
	Posted(usize),
	Skipped,
}

#[derive(Clone)]
enum Stage {
	Loading,
	Unavailable,
	Ready(Arc<Snapshot>),
	Confirming(Arc<Snapshot>, Arc<Action>),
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
	stage: RwSignal<Stage>,
	outcome: RwSignal<Option<Outcome>>,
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
						let accounts = if schedules.is_empty() {
							HashMap::new()
						} else {
							if !screen.active() {
								return Err(Error::Transport);
							}
							client
								.list_accounts(&token, entity)
								.await?
								.into_iter()
								.filter(|account| account.entity_id == *entity)
								.filter_map(|account| Some((account.id.clone()?, account)))
								.collect()
						};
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
		SketchButton(label).on_press(move || {
			if screen.active()
				&& matches!(
					screen.stage.get_untracked(),
					Stage::Ready(_) | Stage::Unavailable | Stage::RecoveryRequired
				) {
				screen.load();
			}
		})
	}

	fn offer(&self, snapshot: &Arc<Snapshot>, action: Action, label: String) -> Element {
		let screen = self.clone();
		let snapshot = snapshot.clone();
		SketchButton(label).on_press(move || {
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
			.child(SketchButton("Cancel").on_press(move || {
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
		self.stage.set(Stage::Submitting);
		self.outcome.set(None);
		let screen = self.clone();
		let action = action.clone();
		tasks::spawn(async move {
			if !screen.active() {
				return;
			}
			let entity = &screen.route.entity_id;
			let result = screen
				.session
				.request_once(screen.generation, |client, token| {
					async move {
						match action.as_ref() {
							Action::PostDue => {
								client
									.post_recurring_due(&token, entity)
									.await
									.map(Outcome::Posted)
							}
							Action::Skip { id, date } => {
								let updated =
									client.skip_recurring_occurrence(&token, id, date).await?;
								if updated.id.as_ref() != Some(id) || updated.entity_id != *entity {
									return Err(Error::InvalidPayload);
								}
								Ok(Outcome::Skipped)
							}
						}
					}
				})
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
}

fn frequency_label(frequency: RecurrenceFrequency) -> &'static str {
	match frequency {
		RecurrenceFrequency::Daily => "Daily",
		RecurrenceFrequency::Weekly => "Weekly",
		RecurrenceFrequency::Biweekly => "Every two weeks",
		RecurrenceFrequency::Monthly => "Monthly",
		RecurrenceFrequency::Yearly => "Yearly",
	}
}

fn schedule_card(
	screen: &Screen,
	snapshot: &Arc<Snapshot>,
	schedule: &RecurringTransaction,
	confirmation: Option<&Arc<Action>>,
) -> Element {
	let account = snapshot.accounts.get(&schedule.account_id);
	let account_name = account.map_or("Account unavailable", |account| &account.name);
	let amount = account.map_or_else(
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
	);
	let date = schedule.next_date.split('T').next().unwrap_or_default();
	let cadence = frequency_label(schedule.frequency);
	let mut card = View()
		.class("gap-2")
		.child(
			View()
				.class("flex-row flex-wrap justify-between gap-2")
				.child(
					Heading(3, &schedule.description)
						.class("text-xl")
						.class(theme::DISPLAY),
				)
				.child(Text(amount).class("text-lg").class(theme::FIGURES)),
		)
		.child(Text(account_name.to_owned()));
	if schedule.is_active {
		card = card.child(Text(format!("{cadence} · Next {date}")));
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
		card = card.child(Text(format!("{cadence} · Inactive")));
	}
	sketch_card(card)
}

fn schedules(
	screen: &Screen,
	snapshot: &Arc<Snapshot>,
	filter: RwSignal<Filter>,
	confirmation: Option<&Arc<Action>>,
) -> Element {
	let due = match snapshot.due {
		0 => "No schedules due".to_owned(),
		1 => "1 schedule due".to_owned(),
		count => format!("{count} schedules due"),
	};
	let mut summary = View()
		.class("gap-2")
		.child(Heading(2, due).class(theme::DISPLAY));
	match confirmation {
		Some(action) if *action.as_ref() == Action::PostDue => {
			summary = summary.child(screen.confirmation(
				action,
				"Post all due occurrences for this entity, including missed dates?".into(),
				"Confirm posting",
			));
		}
		None => {
			if snapshot.due > 0 {
				summary = summary.child(screen.offer(snapshot, Action::PostDue, "Post due".into()));
			}
			summary = summary.child(screen.refresh_button("Refresh schedules"));
		}
		_ => {}
	}
	let mut content = View().class("gap-3").child(sketch_card(summary));
	if snapshot.schedules.is_empty() {
		return content.child(sketch_card(
			Heading(2, "No recurring transactions yet").class(theme::DISPLAY),
		));
	}
	let selected = filter.get();
	let filters = [
		("All", Filter::All),
		("Expenses", Filter::Expenses),
		("Income", Filter::Income),
	];
	content = content.child(
		View()
			.role(Role::RadioGroup)
			.aria_label("Filter recurring transactions")
			.class("flex-row flex-wrap gap-2")
			.children(filters.into_iter().map(|(label, choice)| {
				let screen = screen.clone();
				WiredRadio(
					label.to_owned(),
					selected == choice,
					move || {
						if screen.active()
							&& matches!(screen.stage.get_untracked(), Stage::Ready(_))
						{
							filter.set(choice);
						}
					},
					confirmation.is_some(),
					1,
					theme::OPENBUDGET,
					None,
				)
			})),
	);
	let mut matching = snapshot
		.schedules
		.iter()
		.filter(|item| selected.includes(item))
		.peekable();
	if matching.peek().is_none() {
		content.child(Text("No recurring transactions match this filter.").role(Role::Status))
	} else {
		content.children(matching.map(|item| schedule_card(screen, snapshot, item, confirmation)))
	}
}

fn outcome_label(outcome: Outcome) -> String {
	match outcome {
		Outcome::Posted(0) => "No transactions needed posting.".into(),
		Outcome::Posted(1) => "Posted 1 transaction.".into(),
		Outcome::Posted(count) => format!("Posted {count} transactions."),
		Outcome::Skipped => "Next occurrence skipped.".into(),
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
		session,
		generation,
		stage: remember_keyed(&key, || Stage::Loading),
		outcome: remember_keyed(&key, || None),
	};
	let filter = remember_keyed(&key, || Filter::All);
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load());

	let body = match screen.stage.get() {
		Stage::Loading => Text("Loading recurring transactions…").role(Role::Status),
		Stage::Unavailable => {
			sketch_card(
				View()
					.class("gap-3")
					.child(Text("Could not load recurring transactions.").role(Role::Alert))
					.child(screen.refresh_button("Retry loading schedules")),
			)
		}
		Stage::Ready(data) => schedules(&screen, &data, filter, None),
		Stage::Confirming(data, action) => schedules(&screen, &data, filter, Some(&action)),
		Stage::Submitting => Text("Updating recurring transactions…").role(Role::Status),
		Stage::RecoveryRequired => {
			sketch_card(
				View()
					.class("gap-3")
					.child(
						Text(
							"Could not confirm the action. Refresh schedules to check their current state.",
						)
						.role(Role::Alert),
					)
					.child(screen.refresh_button("Refresh schedules")),
			)
		}
	};
	ScrollView()
		.class("h-screen w-full shrink-0 items-center px-4 pt-3 pb-6")
		.child(
			View()
				.class("w-full max-w-2xl shrink-0 gap-4")
				.child(budget_navigation(navigation, &route.entity_id))
				.child(
					Heading(1, "Recurring transactions")
						.class("text-3xl")
						.class(theme::DISPLAY),
				)
				.children(
					screen
						.outcome
						.get()
						.map(|outcome| Text(outcome_label(outcome)).role(Role::Status))
						.into_iter()
						.chain([body]),
				),
		)
}
