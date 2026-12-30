//! The Plan's month tools, restored from the earlier app: copying last
//! month's plan, templates, quick budget, the ready to assign breakdown,
//! the month summary with "Cost to be me", age of money and the credit
//! card payments section.
//!
//! Each part that reads something loads on its own and shows its own
//! retry, so one failing read never blanks the Plan.

#[cfg(test)]
use std::cell::Cell;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::BudgetMonth;
use openbudget_api::Client;
use openbudget_api::Error;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm;
use crate::components::ledger_layout;
use crate::components::plan_inspector;
use crate::components::plan_money::Money;
use crate::components::plan_table::Selection;
use crate::components::sketch;
use crate::remember_keyed;
use crate::routes::budgets::entity_id::plan::adjacent;
use crate::routes::budgets::entity_id::plan::month_date;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::DISPLAY;
use crate::theme::TEXT_INK_2;

pub(crate) mod cards;
mod quick;
mod summary;
mod templates;
#[cfg(test)]
mod tests;


#[cfg(test)]
thread_local! {
	/// Tests opt in to the Plan's optional reads (age of money, the card
	/// accounts and their spending): the fakes of other tests answer each
	/// request in turn.
	pub(crate) static READS_DEPTH: Cell<bool> = const { Cell::new(false) };
}

/// Whether the Plan makes its optional reads now.
pub(crate) fn reads_depth() -> bool {
	#[cfg(test)]
	return READS_DEPTH.get();
	#[cfg(not(test))]
	true
}

/// "December 2026" for a month key, or the key itself when it is not one.
pub(crate) fn month_name(key: i32) -> String {
	month_date(key).map_or_else(|| key.to_string(), |date| date.format("%B %Y").to_string())
}

/// A write that answers with the month it changed.
#[derive(Clone)]
enum MonthWrite {
	Copy { from: i32, to: i32 },
	Apply { template: String, month: i32 },
}

impl MonthWrite {
	async fn send(&self, client: Client, token: &str, entity: &str) -> Result<BudgetMonth, Error> {
		match self {
			Self::Copy { from, to } => client.copy_month(token, entity, *from, *to).await,
			Self::Apply { template, month } => {
				client.apply_budget_template(token, template, *month).await
			}
		}
	}
}

/// The month tools' shared state: one write at a time, its error beside
/// the control that made it, and a notice once the month on show has
/// taken the server's answer.
#[derive(Clone)]
pub(crate) struct Depth {
	session: Session,
	selection: Selection,
	snapshot: RwSignal<Option<BudgetMonth>>,
	busy: RwSignal<bool>,
	error: RwSignal<String>,
	notice: RwSignal<String>,
}

impl Depth {
	pub(crate) fn new(
		session: &Session,
		selection: &Selection,
		snapshot: RwSignal<Option<BudgetMonth>>,
	) -> Self {
		let key = (
			session.generation(),
			&selection.route.entity_id,
			"plan-depth",
		);
		Self {
			session: session.clone(),
			selection: selection.clone(),
			snapshot,
			busy: remember_keyed(&key, || false),
			error: remember_keyed(&key, String::new),
			notice: remember_keyed(&key, String::new),
		}
	}

	pub(crate) fn notice(&self) -> Option<Element> {
		let notice = self.notice.get();
		(!notice.is_empty()).then(|| Text(notice).role(Role::Status).class("text-sm"))
	}

	/// Why a write that replaces the month's plan cannot run now.
	fn blocked(&self, money: &Money) -> Option<String> {
		if money.read_only {
			Some(En.plan_write_closed().into())
		} else if money.blocked() || self.busy.get() {
			Some(En.plan_write_waiting().into())
		} else {
			None
		}
	}

	/// Sends `write` and puts the month it answers in place of the one on
	/// show. A failure keeps the month as it was and says so.
	fn replace(&self, write: MonthWrite, done: String, failed: String) {
		if self.busy.get_untracked() {
			return;
		}
		let Some(snapshot) = self.snapshot.get_untracked() else {
			return;
		};
		self.busy.set(true);
		self.error.set(String::new());
		let action = self.clone();
		tasks::spawn(async move {
			let entity = snapshot.entity_id.clone();
			let result = action
				.session
				.request(move |client, token| {
					let (entity, write) = (entity.clone(), write.clone());
					async move { write.send(client, &token, &entity).await }
				})
				.await;
			if action.busy.try_get_untracked().is_none() {
				return;
			}
			action.busy.set(false);
			match result {
				Ok(month)
					if month.entity_id == snapshot.entity_id && month.month == snapshot.month =>
				{
					action.snapshot.try_update(|shown| {
						if shown.as_ref().is_some_and(|seen| {
							seen.month == month.month && seen.entity_id == month.entity_id
						}) {
							*shown = Some(month);
						}
					});
					action.notice.set(done);
					if action.selection.navigation.current()
						== action.selection.route.clone().into()
					{
						action.selection.close_sheet();
					}
				}
				_ => action.error.set(failed),
			}
		});
	}

	/// The sheets this module draws, by the kind in the Plan's `sheet`
	/// query: `None` for a kind it does not know.
	pub(crate) fn sheet(
		&self,
		month: &BudgetMonth,
		money: &Money,
		kind: &str,
		id: Option<&str>,
	) -> Option<Element> {
		let (title, body) = match kind {
			"tools" => (En.plan_tools_title().to_owned(), self.tools(month, money)),
			"copy" => (En.plan_tools_copy().to_owned(), self.copy(month, money)),
			"breakdown" => {
				(
					En.plan_breakdown_title().to_owned(),
					summary::breakdown(month),
				)
			}
			"summary" => {
				(
					En.plan_summary_title(&month_name(month.month)),
					summary::summary(month, &self.selection),
				)
			}
			"templates" => {
				(
					En.plan_templates_title().to_owned(),
					templates::sheet(self, month, money),
				)
			}
			"quick" => {
				let row = crate::components::plan_money::find_row(month, id?)?;
				(
					En.plan_quick_title(&row.envelope.name),
					quick::sheet(&self.session, &self.selection, month, row, money),
				)
			}
			_ => return None,
		};
		let close = self.selection.clone();
		let error = self.error.get();
		let header = View()
			.class("flex-row items-center justify-between gap-2")
			.child(
				Heading(2, title.clone())
					.class(DISPLAY)
					.class("min-w-0 flex-1")
					.class(crate::theme::SHEET_TITLE),
			)
			.child(plan_inspector::close_button("Close", move || {
				close.close_sheet()
			}));
		let contents = View()
			.class("gap-3")
			.children((!error.is_empty()).then(|| Text(error).role(Role::Alert)))
			.child(body);
		let parts = ledger_layout::Parts::new(plan_inspector::pane(contents)).header(header);
		let close = self.selection.clone();
		let sheet = if kind == "templates" {
			plan_inspector::tall_sheet
		} else {
			plan_inspector::sheet
		};
		Some(sheet(&title, parts, move || close.close_sheet()))
	}

	fn menu(&self, label: &str, kind: &'static str) -> Element {
		let selection = self.selection.clone();
		let error = self.error;
		calm::action(label).on_press(move || {
			error.set(String::new());
			selection.open_sheet(kind, None);
		})
	}

	fn tools(&self, _month: &BudgetMonth, money: &Money) -> Element {
		let mut view = View().role(Role::List).aria_label(En.plan_tools_title());
		if !money.read_only {
			view = view.child(self.menu(En.plan_tools_copy(), "copy"));
		}
		view.child(self.menu(En.plan_tools_templates(), "templates"))
			.child(self.menu(En.plan_tools_summary(), "summary"))
			.child(self.menu(En.plan_tools_breakdown(), "breakdown"))
	}

	/// Copy last month's plan, after saying what it replaces.
	fn copy(&self, month: &BudgetMonth, money: &Money) -> Element {
		let Some(from) = adjacent(month.month, -1) else {
			return Text(En.plan_copy_failed());
		};
		let (from_name, to_name) = (month_name(from), month_name(month.month));
		let reason = self.blocked(money);
		let action = self.clone();
		let to = month.month;
		let done = En.plan_copy_done(&from_name, &to_name);
		let copy = sketch::SketchPrimary(En.plan_tools_copy())
			.test_id("plan-copy-confirm")
			.on_press(move || {
				action.replace(
					MonthWrite::Copy { from, to },
					done.clone(),
					En.plan_copy_failed().into(),
				);
			});
		let cancel = self.selection.clone();
		View()
			.class("gap-3")
			.child(Text(En.plan_copy_body(&from_name, &to_name)).class("text-base"))
			.children(
				self.busy
					.get()
					.then(|| calm::status(En.plan_write_waiting())),
			)
			.child(calm::primary_with_reason(copy, reason))
			.child(calm::action(En.plan_copy_cancel()).on_press(move || cancel.close_sheet()))
	}

	/// The line under the ready to assign banner: age of money, and the
	/// breakdown and month tools that open from it.
	pub(crate) fn line(&self, month: &BudgetMonth) -> Element {
		let breakdown = self.selection.clone();
		let tools = self.selection.clone();
		let breakdown_opener = FocusRequest::new();
		let tools_opener = FocusRequest::new();
		View()
			.test_id("plan-depth-line")
			.class("flex-row flex-wrap items-center")
			.children(age_of_money(&self.session, &month.entity_id))
			.child(
				small_action(En.plan_breakdown_open())
					.focus_on(breakdown_opener)
					.on_press(move || {
						breakdown.open_sheet_from("breakdown", None, breakdown_opener)
					}),
			)
			.child(
				small_action(En.plan_tools_open())
					.test_id("plan-tools")
					.focus_on(tools_opener)
					.on_press(move || tools.open_sheet_from("tools", None, tools_opener)),
			)
	}
}

/// A quiet action at the line's small size, so age of money and both
/// actions share one line on a phone.
fn small_action(label: &str) -> Element {
	Pressable(label.to_owned())
		.class("min-h-11 min-w-11 justify-center rounded-lg px-1")
		.class(crate::theme::HOVER_BG_MIST)
		.child(
			Text(label.to_owned())
				.class("text-sm font-semibold")
				.class(crate::theme::TEXT_BALLPOINT),
		)
}

#[derive(Clone, Default)]
enum Read<T> {
	#[default]
	Unread,
	Reading,
	Done(T),
	Failed,
}

/// Age of money from `report.ageOfMoney`, read once per budget and sign-in.
/// Too little history says so plainly; a failed read offers a retry.
fn age_of_money(session: &Session, entity: &str) -> Option<Element> {
	let state = remember_keyed(
		&(session.generation(), entity, "plan-age-of-money"),
		Read::<Option<i32>>::default,
	);
	let load = {
		let session = session.clone();
		let entity = entity.to_owned();
		move || {
			state.set(Read::Reading);
			let session = session.clone();
			let entity = entity.clone();
			tasks::spawn(async move {
				let result = session
					.request(move |client, token| {
						let entity = entity.clone();
						async move { client.report_age_of_money(&token, &entity).await }
					})
					.await;
				let _ = state.try_set(match result {
					Ok(days) => Read::Done(days),
					Err(_) => Read::Failed,
				});
			});
		}
	};
	if matches!(state.get_untracked(), Read::Unread) && reads_depth() {
		load();
	}
	match state.get() {
		Read::Unread | Read::Reading => None,
		Read::Done(days) => {
			let words = match days {
				Some(days) => En.plan_age_of_money(i64::from(days)),
				None => En.plan_age_of_money_empty().to_owned(),
			};
			Some(
				Text(words)
					.test_id("plan-age-of-money")
					.aria_description(En.plan_age_of_money_hint())
					.class("max-w-full text-sm")
					.class(TEXT_INK_2),
			)
		}
		Read::Failed => Some(calm::error_retry(En.plan_age_of_money_failed(), load)),
	}
}
