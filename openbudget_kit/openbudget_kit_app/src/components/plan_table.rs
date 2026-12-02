//! The responsive ledger for a single month of Plan.

use std::collections::BTreeSet;
use std::sync::Arc;

use leptoskit::native::EventOutcome;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::InkScaling;
use openbudget_serverpod_client::BudgetMonth;
use openbudget_serverpod_client::EnvelopeMonth;

use crate::components::balances::budget_amount;
use crate::components::calm::Rule;
use crate::components::calm::{self};
use crate::components::ledger_icons::Icon;
use crate::components::plan_money::Money;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::theme::*;

#[derive(Clone)]
pub(crate) struct Selection {
	pub(crate) navigation: Navigation,
	pub(crate) route: Plan,
	pub(crate) focused: RwSignal<Option<String>>,
	pub(crate) focus: FocusRequest,
	pub(crate) docked: bool,
	pub(crate) table_layout: bool,
}

impl Selection {
	pub(crate) fn open(&self, id: &str) {
		let next = Plan {
			cat: Some(id.to_owned()),
			..self.route.clone()
		};
		self.focused.set(Some(id.to_owned()));
		if self.docked || self.route.cat.is_some() {
			self.navigation.replace(next);
		} else {
			self.navigation.navigate(next);
		}
	}

	pub(crate) fn open_sheet(&self, sheet: &str, id: Option<&str>) {
		let url = match id {
			Some(id) => format!("{sheet}:{id}"),
			None => sheet.to_owned(),
		};
		let next = Plan {
			sheet: Some(url),
			..self.route.clone()
		};
		if self.route.sheet.is_some() {
			self.navigation.replace(next);
		} else {
			self.navigation.navigate(next);
		}
	}

	pub(crate) fn close_sheet(&self) {
		let parent = Plan {
			sheet: None,
			..self.route.clone()
		};
		crate::navigation::return_to(&self.navigation, parent);
		self.focus.request();
	}

	pub(crate) fn close(&self) {
		let parent = Plan {
			cat: None,
			..self.route.clone()
		};
		crate::navigation::return_to(&self.navigation, parent);
		self.focus.request();
	}

	fn move_focus(&self, id: &str) {
		if self.docked {
			self.open(id);
		} else {
			self.focused.set(Some(id.to_owned()));
		}
		self.focus.request();
	}
}

const NAME: &str =
	"min-w-0 flex-1 min-[900px]:flex-none min-[900px]:w-[22%] min-[900px]:max-w-[13rem]";
const PROGRESS: &str = "min-w-0 w-full min-[900px]:w-auto min-[900px]:flex-1";
const TARGET: &str = "hidden min-[1600px]:flex min-[1600px]:w-[7rem] min-[1600px]:pl-3";
const DESKTOP: &str = "hidden min-[900px]:flex";
const MONEY_COLUMN: &str =
	"min-w-0 shrink-0 min-[900px]:w-[6.5rem] min-[900px]:pl-3 min-[1600px]:w-[7.5rem]";
const ROW: &str =
	"min-h-10 flex-row items-center px-3 min-[900px]:min-h-[2.3125rem] min-[900px]:flex-nowrap";

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Filter {
	#[default]
	All,
	Needs,
	Overspent,
	Available,
}

impl Filter {
	const ALL: [Self; 4] = [Self::All, Self::Needs, Self::Overspent, Self::Available];

	pub(crate) fn from_query(query: Option<&str>) -> Self {
		match query {
			Some("warn") => Self::Needs,
			Some("over") => Self::Overspent,
			Some("good") => Self::Available,
			_ => Self::All,
		}
	}

	fn query(self) -> Option<String> {
		match self {
			Self::All => None,
			Self::Needs => Some("warn".into()),
			Self::Overspent => Some("over".into()),
			Self::Available => Some("good".into()),
		}
	}

	fn label(self) -> &'static str {
		match self {
			Self::All => "All",
			Self::Needs => "Needs money",
			Self::Overspent => "Overspent",
			Self::Available => "Money available",
		}
	}

	pub(crate) fn matches(self, row: &EnvelopeMonth) -> bool {
		match self {
			Self::All => true,
			Self::Needs => state(row) == MoneyState::NeedsMoney,
			Self::Overspent => state(row) == MoneyState::Overspent,
			Self::Available => row.available_minor > 0,
		}
	}
}

pub(crate) fn state(row: &EnvelopeMonth) -> MoneyState {
	MoneyState::of_envelope(row.available_minor, row.goal_underfunded_minor)
}

pub(crate) fn status(row: &EnvelopeMonth, currency: &str) -> String {
	match state(row) {
		MoneyState::Funded if row.goal.is_none() => "Money available".into(),
		MoneyState::Funded => "Funded".into(),
		MoneyState::NeedsMoney => {
			let amount = budget_amount(row.goal_underfunded_minor, currency);
			let due = row
				.goal
				.as_ref()
				.and_then(|goal| goal.target_date.as_deref())
				.and_then(|date| date.get(..10))
				.and_then(|date| chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok());
			match due {
				Some(due) => format!("{amount} more by {}", due.format("%-d %b")),
				None => format!("{amount} more this month"),
			}
		}
		MoneyState::Overspent => {
			format!(
				"Overspent by {}",
				budget_amount(row.available_minor.saturating_neg(), currency)
			)
		}
		MoneyState::NothingLeft if row.activity_minor < 0 => "Paid".into(),
		MoneyState::NothingLeft => "Nothing left".into(),
	}
}

pub(crate) fn rows(month: &BudgetMonth) -> impl Iterator<Item = &EnvelopeMonth> {
	month.envelopes.iter().filter(|row| {
		!row.envelope.is_hidden
			&& !month.categories.iter().any(|group| {
				group.is_hidden && group.id.as_deref() == Some(row.envelope.category_id.as_str())
			})
	})
}

pub(crate) fn filters(month: &BudgetMonth, active: Filter, selection: &Selection) -> [Element; 4] {
	Filter::ALL.map(|choice| {
		let count = rows(month).filter(|row| choice.matches(row)).count();
		let select = selection.clone();
		let label = format!("{} ({count})", choice.label());
		let selected = choice == active;
		let badge = match choice {
			Filter::Needs => MoneyState::NeedsMoney.marker(),
			Filter::Overspent => MoneyState::Overspent.marker(),
			Filter::All | Filter::Available => MIST_2,
		};
		Pressable(label)
			.aria_pressed(choice == active)
			.class("min-h-11 shrink-0 items-center justify-center rounded-full min-[900px]:min-h-8")
			.child(
				View()
					.aria_hidden(true)
					.class("min-h-7 flex-row items-center gap-1 rounded-full border px-2 py-0.5")
					.class(tone_class(
						"border",
						if selected { BALLPOINT } else { CONTROL },
					))
					.class(tone_class("bg", if selected { SELECT } else { PAPER }))
					.child(Text(choice.label()).class("text-xs font-semibold"))
					.child(
						Text(count.to_string())
							.class("rounded-full px-1 text-xs font-bold")
							.class(tone_class("bg", badge))
							.class(tone_class("text", OPENBUDGET.on(badge))),
					),
			)
			.on_press(move || {
				select.navigation.replace(Plan {
					f: choice.query(),
					..select.route.clone()
				})
			})
	})
}

fn column(label: &str, class: &str, right: bool) -> Element {
	View()
		.role(Role::ColumnHeader)
		.class(class)
		.class(if right { "items-end pr-1" } else { "" })
		.child(Text(label.to_owned()).class("text-xs font-bold"))
}

fn header(has_targets: bool) -> Element {
	View()
		.class("hidden shrink-0 min-[900px]:flex")
		.class(tone_class("bg", MIST))
		.child(
			View()
				.role(Role::Row)
				.class(ROW)
				.child(column("Category", NAME, false))
				.child(column("This month's target", PROGRESS, false))
				.children(has_targets.then(|| column("Target", TARGET, true)))
				.child(column("Assigned", MONEY_COLUMN, true))
				.child(column("Activity", MONEY_COLUMN, true))
				.child(column("Available", MONEY_COLUMN, true)),
		)
		.child(calm::rule(Rule::Light))
}

fn figure(minor: i64, currency: &str) -> Element {
	Text(budget_amount(minor, currency))
		.class(FIGURES)
		.class("text-end pr-1 text-sm")
}

fn cell(class: &str, value: Option<Element>) -> Element {
	View()
		.role(Role::Cell)
		.class(class)
		.class("items-end")
		.children(value)
}

fn progress(row: &EnvelopeMonth, currency: &str, class: &str) -> Element {
	View()
		.role(Role::Cell)
		.class(class)
		.class("flex-row items-center justify-between gap-2 min-[900px]:pl-2")
		.child(
			bar(row)
				.test_id(format!(
					"plan-bar-{}",
					row.envelope.id.as_deref().unwrap_or_default()
				))
				.class("min-w-0 flex-1"),
		)
		.child(
			Text(status(row, currency))
				.class("min-w-0 max-w-[52%] shrink-0 truncate text-end text-xs")
				.class(tone_class(
					"text",
					match state(row) {
						MoneyState::Funded | MoneyState::NothingLeft => INK_3,
						other => other.pen(),
					},
				)),
		)
}

pub(crate) fn bar(row: &EnvelopeMonth) -> Element {
	let mut drawing = InkDrawing::new(100.0, 9.0, InkScaling::Stretch);
	let track = "M1 1.7 Q51 2.4 99 1.4 L98.8 7.6 Q49 6.8 1.3 7.7 Z";
	drawing.push_fill(track.into(), MIST_2);
	drawing.push_stroke(track.into(), CONTROL, 0.65);
	if row.goal.is_some() || row.available_minor < 0 {
		let supplied = row.allocated_minor.max(0) as f64;
		let short = row.goal_underfunded_minor.max(0) as f64;
		let fraction = if supplied + short > 0.0 {
			supplied / (supplied + short)
		} else {
			1.0
		};
		let end = if row.available_minor < 0 {
			99.0
		} else {
			1.0 + fraction * 98.0
		};
		if row.available_minor < 0 {
			let mut hatch = String::new();
			for x in (3..97).step_by(4) {
				use std::fmt::Write;
				let _ = write!(hatch, "M{x} 7 l2 -5 ");
			}
			drawing.push_stroke(hatch, state(row).pen(), 1.3);
		} else if end > 1.0 {
			drawing.push_stroke(
				format!("M1 4.7 Q{} 3.8 {end} 4.5", (end + 1.0) / 2.0),
				state(row).pen(),
				5.2,
			);
		}
		if row.goal.is_some() {
			drawing.push_stroke("M98 0.6 L98 8.3".into(), CONTROL, 1.0);
		}
	}
	View()
		.aria_hidden(true)
		.class("relative h-2.5 w-full")
		.child(layer(&drawing))
}

fn row_name(name: &str) -> Element {
	let first = name.chars().next().unwrap_or_default();
	let emoji = matches!(first, '\u{1f000}'..='\u{1faff}' | '\u{2300}'..='\u{23ff}' | '\u{2600}'..='\u{27bf}');
	let (mark, label) = if emoji {
		name.split_once(' ').map_or_else(
			|| (name.to_owned(), ""),
			|(icon, rest)| (icon.to_owned(), rest),
		)
	} else {
		(first.to_uppercase().collect(), name)
	};
	let slot = View()
		.aria_hidden(true)
		.class("size-6 shrink-0 items-center justify-center rounded-md");
	let icon = if emoji {
		slot.child(Text(mark).class("text-base"))
	} else {
		slot.class(tone_class("bg", MIST_2)).child(
			Text(mark)
				.class("text-xs font-semibold")
				.class(tone_class("text", INK_3)),
		)
	};
	View()
		.class("min-w-0 flex-row items-center gap-2")
		.child(icon)
		.child(Text(label.to_owned()).class("min-w-0 shrink text-sm min-[900px]:truncate"))
}

fn more(name: &str, kind: &'static str, id: &str, selection: &Selection) -> Element {
	let selection = selection.clone();
	let id = id.to_owned();
	Pressable(format!("More actions for {name}"))
		.class(
			"min-h-11 min-w-11 items-center justify-center min-[900px]:min-h-9 min-[900px]:min-w-8",
		)
		.child(Icon::More.draw("size-4", INK_3).test_id("plan-button-icon"))
		.on_press(move || {
			if kind == "manage" {
				selection.focused.set(Some(id.clone()));
			}
			selection.open_sheet(kind, Some(&id));
		})
}

fn category(
	row: &EnvelopeMonth,
	month: &BudgetMonth,
	has_targets: bool,
	selection: &Selection,
	order: &Arc<[EnvelopeMonth]>,
	money: &Money,
) -> Element {
	let currency = &month.currency_code;
	let name = &row.envelope.name;
	let available = budget_amount(row.available_minor, currency);
	let spoken_state = match state(row) {
		MoneyState::Funded => "funded".to_owned(),
		MoneyState::NothingLeft => "nothing left".to_owned(),
		_ => status(row, currency).to_lowercase(),
	};
	let phrase = format!(
		"{name}, {} available, {spoken_state}, assigned {}, activity {}",
		calm::spoken_amount(&available),
		calm::spoken_amount(&budget_amount(row.allocated_minor, currency)),
		calm::spoken_amount(&budget_amount(row.activity_minor, currency))
	);
	let category_marker = || {
		let marker = calm::money_marker(
			state(row),
			&available,
			"text-sm",
			"size-3.5",
			60 + i64::from(row.envelope.sort_order),
		);
		if let Some(id) = row
			.envelope
			.id
			.clone()
			.filter(|_| row.available_minor < 0 && !money.blocked())
		{
			let select = selection.clone();
			Pressable(format!("Cover the overspending on {name}"))
				.class("min-h-11 justify-center items-end min-[900px]:min-h-9")
				.child(marker.test_id("plan-button-marker"))
				.on_press(move || {
					select.focused.set(Some(id.clone()));
					select.open_sheet("cover", Some(&id));
				})
		} else {
			marker
		}
	};
	let id = row.envelope.id.clone();
	let selected = id.is_some() && selection.route.cat == id;
	let focused = selection
		.focused
		.get()
		.filter(|id| order.iter().any(|row| row.envelope.id.as_ref() == Some(id)))
		.or_else(|| {
			selection
				.route
				.cat
				.clone()
				.filter(|id| order.iter().any(|row| row.envelope.id.as_ref() == Some(id)))
		})
		.or_else(|| order.first().and_then(|row| row.envelope.id.clone()));
	let tab = id.is_some() && id == focused;
	let selector = |class: &str, responsive: &str, desktop: bool| {
		let Some(id) = id.clone() else {
			return row_name(name).class(class).class(responsive);
		};
		let selection = selection.clone();
		let keys = selection.clone();
		let order = order.clone();
		let money = money.clone();
		let row = row.clone();
		let ready = month.summary.ready_to_assign_minor;
		let mut button = Pressable(phrase.clone())
			.class(class)
			.class(responsive)
			.class("min-h-11 justify-center min-[900px]:min-h-9")
			.tab_index(if tab { 0 } else { -1 })
			.test_id(format!("plan-category-{id}"))
			.child(row_name(name));
		if tab && selection.table_layout == desktop {
			button = button.focus_on(selection.focus);
		}
		let pressed = id.clone();
		button
			.on_press(move || selection.open(&pressed))
			.on_key(move |key| {
				if !key.ctrl
					&& !key.meta
					&& !(key.alt && key.shift)
					&& (key.alt || key.shift)
					&& matches!(key.key.as_str(), "ArrowLeft" | "ArrowRight")
				{
					let scale = 10_i64.pow(u32::from(
						openbudget_money::currency_decimals_for_code(&money.currency),
					));
					let step = scale
						* if key.shift { 10 } else { 1 }
						* if key.key == "ArrowLeft" { -1 } else { 1 };
					money.nudge(&row, step);
					return EventOutcome::Handled;
				}
				if key.alt || key.ctrl || key.meta || key.shift {
					return EventOutcome::Unhandled;
				}
				let Some(index) = order
					.iter()
					.position(|row| row.envelope.id.as_deref() == Some(id.as_str()))
				else {
					return EventOutcome::Unhandled;
				};
				let next = match key.key.as_str() {
					"Enter" | "F2" => {
						money.edit(&row, None);
						return EventOutcome::Handled;
					}
					"m" if !money.blocked() && row.available_minor > 0 => {
						keys.open_sheet("move", Some(&id));
						return EventOutcome::Handled;
					}
					"c" if !money.blocked() && row.available_minor < 0 => {
						keys.open_sheet("cover", Some(&id));
						return EventOutcome::Handled;
					}
					"=" | "t" => {
						money.target(&row);
						return EventOutcome::Handled;
					}
					"r" => {
						money.nudge(&row, ready.max(0));
						return EventOutcome::Handled;
					}
					digit if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() => {
						money.edit(&row, Some(digit));
						return EventOutcome::Handled;
					}
					"ArrowDown" | "j" => order.get(index + 1),
					"ArrowUp" | "k" => index.checked_sub(1).and_then(|index| order.get(index)),
					"Home" => order.first(),
					"End" => order.last(),
					_ => return EventOutcome::Unhandled,
				};
				if let Some(next) = next.and_then(|row| row.envelope.id.as_ref()) {
					keys.move_focus(next);
				}
				EventOutcome::Handled
			})
	};
	let step = {
		let money = money.clone();
		let selection = selection.clone();
		let ordered = order.clone();
		let id = row.envelope.id.clone();
		move |direction: i32, keep_editing: bool| {
			let Some(index) = ordered.iter().position(|row| row.envelope.id == id) else {
				return;
			};
			let next = index
				.checked_add_signed(direction as isize)
				.and_then(|index| ordered.get(index))
				.unwrap_or(&ordered[index]);
			let Some(next_id) = next.envelope.id.as_ref() else {
				return;
			};
			if keep_editing {
				selection.focused.set(Some(next_id.clone()));
				money.edit(next, None);
			} else {
				selection.move_focus(next_id);
			}
		}
	};
	let assigned = money.edit_cell(row, month, selection.table_layout, step.clone());
	let row_error = id.as_deref().and_then(|id| money.failure_on(id));
	let menu = || id.as_deref().map(|id| more(name, "manage", id, selection));
	let mut content = View().role(Role::Row).aria_selected(selected)
		.test_id(format!("plan-row-{}", id.as_deref().unwrap_or_default()))
		.class(tone_class("bg", if selected { SELECT } else { PAPER }))
		.class(tone_class("hover:bg", if selected { SELECT } else { MIST_2 }))

		.class(ROW).class("max-[900px]:min-h-[60px] max-[900px]:flex-col max-[900px]:items-stretch max-[900px]:justify-center max-[900px]:gap-0.5 max-[900px]:pb-2")
		.child(View().class("min-[900px]:hidden min-h-11 flex-row items-center gap-2")
			.test_id("plan-phone-row-heading")
			.child(selector("flex-1 min-w-0", "min-[900px]:hidden", false))
			.child(View().class("shrink-0 justify-center").test_id("plan-phone-available").child(category_marker()))
			.children(menu()))
		.child(View().role(Role::Cell).class(NAME).class("hidden min-[900px]:flex flex-row items-center").child(selector("min-w-0 flex-1", "max-[900px]:hidden", true)).children(menu()))
		.child(progress(row, currency, PROGRESS))
		.children(has_targets.then(|| cell(TARGET, row.goal.as_ref().map(|goal| figure(goal.amount_minor, currency)))))
		.child(cell(MONEY_COLUMN, Some(assigned)).class(DESKTOP))
		.child(cell(MONEY_COLUMN, Some(figure(row.activity_minor, currency))).class(DESKTOP))
		.child(cell(MONEY_COLUMN, Some(
			View().class("w-full flex-row items-center justify-end").child(category_marker())
		)).class(DESKTOP));
	if let Some(id) = id.clone() {
		let select = selection.clone();
		content = content.on_press(move || select.open(&id));
	}
	View()
		.child(content)
		.children(
			id.as_deref()
				.filter(|id| money.is_editing(id) && !selected)
				.map(|_| {
					money
						.edit_cell(row, month, !selection.table_layout, step)
						.class("min-[900px]:hidden px-3 pb-2")
				}),
		)
		.children(row_error)
}

pub(crate) fn table(
	month: &BudgetMonth,
	filter: Filter,
	collapsed: RwSignal<BTreeSet<String>>,
	selection: &Selection,
	money: &Money,
) -> Element {
	let currency = &month.currency_code;
	let has_targets = rows(month).any(|row| row.goal.is_some());
	let collapsed_groups = collapsed.get();
	let matching: Vec<_> = rows(month).filter(|row| filter.matches(row)).collect();
	let known = |id: &str| {
		month
			.categories
			.iter()
			.any(|group| group.id.as_deref() == Some(id))
	};
	let order: Arc<[EnvelopeMonth]> = matching
		.iter()
		.filter(|row| !collapsed_groups.contains(&row.envelope.category_id))
		.map(|row| (*row).clone())
		.collect();
	let mut groups = View().role(Role::RowGroup).class("min-w-0");
	for (group_id, name) in month
		.categories
		.iter()
		.filter(|group| !group.is_hidden)
		.filter_map(|group| Some((group.id.as_deref()?, group.name.as_str())))
		.chain([("", "Uncategorised")])
	{
		let group_rows: Vec<_> = matching
			.iter()
			.copied()
			.filter(|row| {
				if group_id.is_empty() {
					!known(&row.envelope.category_id)
				} else {
					row.envelope.category_id == group_id
				}
			})
			.collect();
		if group_rows.is_empty() && (filter != Filter::All || group_id.is_empty()) {
			continue;
		}
		let sum = |value: fn(&EnvelopeMonth) -> i64| {
			group_rows
				.iter()
				.map(|row| value(row))
				.fold(0_i64, i64::saturating_add)
		};
		let closed = collapsed_groups.contains(group_id);
		let menu = (!group_id.is_empty()).then(|| more(name, "group", group_id, selection));
		let group_id = group_id.to_owned();
		let toggle = Pressable(name.to_owned())
			.aria_expanded(!closed)
			.class("min-h-11 min-w-0 flex-row items-center gap-1.5 min-[900px]:min-h-9")
			.child(
				if closed { Icon::Right } else { Icon::Down }
					.draw("size-4", INK_3)
					.test_id("plan-button-icon"),
			)
			.child(Text(name.to_owned()).class("min-w-0 shrink text-sm font-bold"))
			.on_press(move || {
				collapsed.update(|groups| {
					if !groups.remove(&group_id) {
						groups.insert(group_id.clone());
					}
				});
			});
		groups = groups
			.child(
				View()
					.role(Role::Row)
					.class(ROW)
					.class(tone_class("bg", MIST))
					.child(
						View()
							.role(Role::Cell)
							.class(NAME)
							.class("flex-row items-center")
							.child(toggle.class("flex-1"))
							.children(menu),
					)
					.child(View().role(Role::Cell).class(PROGRESS).class(DESKTOP))
					.children(has_targets.then(|| cell(TARGET, None)))
					.child(
						cell(
							MONEY_COLUMN,
							Some(figure(sum(|row| row.allocated_minor), currency)),
						)
						.class(DESKTOP),
					)
					.child(
						cell(
							MONEY_COLUMN,
							Some(figure(sum(|row| row.activity_minor), currency)),
						)
						.class(DESKTOP),
					)
					.child(cell(
						MONEY_COLUMN,
						Some(figure(sum(|row| row.available_minor), currency)),
					)),
			)
			.child(calm::rule(Rule::Light));
		if !closed {
			groups = groups.children(group_rows.into_iter().map(|row| {
				View()
					.child(category(row, month, has_targets, selection, &order, money))
					.child(calm::rule(Rule::Light))
			}));
		}
	}
	View()
		.role(Role::Table)
		.aria_label("Categories")
		.class("min-h-0 min-w-0 flex-1")
		.child(header(has_targets))
		.child(
			ScrollView()
				.test_id("plan-list")
				.class("min-h-0 flex-1")
				.child(if matching.is_empty() && filter != Filter::All {
					calm::empty("No categories match this filter.", None).class("p-3")
				} else {
					groups
				}),
		)
}

pub(super) fn pencil_mark(path: &str, class: &str) -> Element {
	let mut drawing = InkDrawing::new(100.0, 26.0, InkScaling::Stretch);
	drawing.push_stroke(path.to_owned(), CONTROL, 0.8);
	View()
		.class("relative")
		.class(class)
		.aria_hidden(true)
		.child(layer(&drawing))
}

pub(crate) fn pencil() -> Element {
	let line = "M1 12 Q44 10 99 12";
	View()
		.test_id("plan-pencil")
		.child(
			Text("Sketching the page while your numbers arrive…")
				.test_id("plan-pencil-slow")
				.class("text-sm"),
		)
		.class("gap-3")
		.aria_label("Loading month")
		.child(pencil_mark(
			"M1 2 Q49 1 99 2 L99 24 Q49 25 1 24 Z M5 10 L27 10 M5 15 L40 15",
			"h-24 w-full",
		))
		.child(
			View()
				.class("flex-row gap-3")
				.children((0..4).map(|_| pencil_mark(line, "h-7 flex-1"))),
		)
		.children((0..6).map(|_| {
			View()
				.class("h-11 gap-1")
				.child(
					View()
						.class("flex-row justify-between")
						.child(pencil_mark(line, "h-4 w-1/3"))
						.child(pencil_mark(line, "h-4 w-1/6")),
				)
				.child(pencil_mark(line, "h-3 w-full"))
		}))
}
