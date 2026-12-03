//! Category spending and monthly budget figures for one entity.

use chrono::Datelike;
use chrono::Months;
use chrono::NaiveDate;
use leptoskit::native::Invalid;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit::yoga::Dimension;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::WiredProgress;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::format_minor_total_for_code;
use openbudget_serverpod_client::BudgetSummary;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::ReportGrouping;
use openbudget_serverpod_client::SpendingRow;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::HandButton;
use crate::components::sketch::labeled_editor;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;
use crate::theme::DISPLAY;
use crate::theme::FIGURES;
use crate::theme::INK_2;
use crate::theme::MoneyState;
use crate::theme::OPENBUDGET;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Reflect {
	pub entity_id: String,
}

const PRESETS: [(u32, &str); 4] = [
	(1, "1 month"),
	(3, "3 months"),
	(6, "6 months"),
	(12, "12 months"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Period {
	first: NaiveDate,
	last: NaiveDate,
}

impl Period {
	fn ending(last: NaiveDate, count: u32) -> Option<Self> {
		let first = last.checked_sub_months(Months::new(count.checked_sub(1)?))?;
		// Match Serverpod's MonthKey, including the start of a multi-month range.
		(first.year() >= 1900 && last.year() <= 9999).then_some(Self { first, last })
	}

	fn from_input(input: &str, count: u32) -> Option<Self> {
		let (year, month) = input.trim().split_once('-')?;

		if year.len() != 4
			|| month.len() != 2
			|| !year
				.bytes()
				.chain(month.bytes())
				.all(|byte| byte.is_ascii_digit())
		{
			return None;
		}

		let last = NaiveDate::from_ymd_opt(year.parse().ok()?, month.parse().ok()?, 1)?;
		Self::ending(last, count)
	}

	fn label(self) -> String {
		if self.first == self.last {
			return self.last.format("%B %Y").to_string();
		}

		format!(
			"{} – {}",
			self.first.format("%b %Y"),
			self.last.format("%b %Y")
		)
	}

	fn months(self) -> impl Iterator<Item = NaiveDate> {
		std::iter::successors(Some(self.first), |date| {
			date.checked_add_months(Months::new(1))
		})
		.take_while(move |date| *date <= self.last)
	}
}

fn month_key(date: NaiveDate) -> i32 {
	date.year() * 100 + date.month() as i32
}

struct Report {
	entity_name: String,
	currency: String,
	period: Period,
	spending: Vec<SpendingRow>,
	months: Vec<BudgetSummary>,
}

impl Report {
	async fn read(
		client: Client,
		token: String,
		entity_id: String,
		period: Option<Period>,
	) -> Result<Self, Error> {
		let (entity, period) = if let Some(period) = period {
			(client.entity(&token, &entity_id).await?, period)
		} else {
			// The server supplies the entity's current civil month on every platform.
			let summary = client
				.list_entity_summaries(&token)
				.await?
				.into_iter()
				.find(|summary| summary.entity.id.as_deref() == Some(entity_id.as_str()))
				.ok_or(Error::InvalidPayload)?;
			let last =
				NaiveDate::from_ymd_opt(summary.month / 100, (summary.month % 100) as u32, 1)
					.ok_or(Error::InvalidPayload)?;
			let period = Period::ending(last, 1).ok_or(Error::InvalidPayload)?;
			(summary.entity, period)
		};
		let first = month_key(period.first);
		let last = month_key(period.last);
		let (mut spending, mut months) = futures::try_join!(
			client.report_spending(
				&token,
				&entity_id,
				first,
				last,
				ReportGrouping::Category,
				false
			),
			client.report_month_summaries(&token, &entity_id, first, last),
		)?;

		// A missing month cannot contribute a reliable income total.
		months.sort_unstable_by_key(|month| month.month);
		if !months
			.iter()
			.map(|month| month.month)
			.eq(period.months().map(month_key))
		{
			return Err(Error::InvalidPayload);
		}

		spending.retain(|row| row.outflow_minor < 0);
		spending.sort_by_key(|row| row.outflow_minor);

		Ok(Self {
			entity_name: entity.name,
			currency: entity.base_currency_code,
			period,
			spending,
			months,
		})
	}
}

enum LoadState {
	Loading(Option<Period>),
	Failed(Option<Period>),
	Ready(Report),
}

#[derive(Clone, Copy)]
struct ScreenState {
	report: RwSignal<LoadState>,
	request_id: RwSignal<u64>,
	ending_month: RwSignal<String>,
	session_generation: u64,
}

impl ScreenState {
	fn load(
		self,
		session: session::Session,
		navigation: Navigation,
		route: Reflect,
		period: Option<Period>,
	) {
		let expected_route = crate::routes::Route::Reflect(route.clone());

		if session.generation() != self.session_generation
			|| navigation.current() != expected_route
			|| self.report.with_untracked(
				|state| matches!(state, LoadState::Loading(active) if *active == period),
			) {
			return;
		}

		let request_id = self.request_id.get_untracked().wrapping_add(1);
		self.request_id.set(request_id);
		self.report.set(LoadState::Loading(period));

		tasks::spawn(async move {
			if session.generation() != self.session_generation
				|| navigation.current() != expected_route
				|| self.request_id.try_get_untracked() != Some(request_id)
			{
				return;
			}

			let result = session
				.request(|client, token| {
					Report::read(client, token, route.entity_id.clone(), period)
				})
				.await;

			if navigation.current() != expected_route
				|| self.request_id.try_get_untracked() != Some(request_id)
			{
				return;
			}

			if session.generation() != self.session_generation {
				if matches!(result, Err(session::SessionError::SignedOut))
					&& !session.is_signed_in()
				{
					navigation.replace(Login);
				}

				return;
			}

			match result {
				Ok(report) => {
					if self.ending_month.get_untracked().is_empty() {
						self.ending_month
							.set(report.period.last.format("%Y-%m").to_string());
					}

					self.report.set(LoadState::Ready(report));
				}
				Err(_) => self.report.set(LoadState::Failed(period)),
			}
		});
	}
}

fn button(
	label: &str,
	seed: i64,
	variant: ButtonVariant,
	on_press: impl Fn() + Send + Sync + 'static,
) -> Element {
	HandButton::builder()
		.theme(OPENBUDGET)
		.label(label)
		.seed(seed)
		.variant(variant)
		.class(format!("{} min-h-11 px-3 py-2", crate::theme::HAND))
		.on_press(on_press)
		.build()
}

fn measure(label: &str, amount: impl Into<i128>, currency: &str) -> Element {
	let amount = amount.into();
	// Figures that say where money stands are written in the pen of their
	// state: kept or left over in green, overspent in red-pink, none in grey.
	let pen = match label {
		"Net income" | "Available" | "Ready to assign" => {
			Some(MoneyState::of(amount.signum() as i64).pen())
		}
		"Overspent last month" => Some(MoneyState::Overspent.pen()),
		_ => None,
	};
	View()
		.class("min-w-[6.5rem] max-w-full gap-0.5")
		.child(Text(label).class("text-sm"))
		.child(
			Text(format_minor_total_for_code(amount, currency))
				.class(FIGURES)
				.class("text-base")
				.class(pen.map(|pen| tone_class("text", pen)).unwrap_or_default()),
		)
}

/// The spending bars measure shares, not the state of any money, so they
/// are drawn in the secondary ink rather than a status highlighter.
const SHARE_BARS: leptoskit_skribble::Theme = leptoskit_skribble::Theme {
	light: leptoskit_skribble::Palette {
		marker: INK_2.light,
		..OPENBUDGET.light
	},
	dark: leptoskit_skribble::Palette {
		marker: INK_2.dark,
		..OPENBUDGET.dark
	},
	..OPENBUDGET
};

fn spending(report: &Report) -> Element {
	let outflow = |row: &SpendingRow| -i128::from(row.outflow_minor);
	let spending: i128 = report.spending.iter().map(outflow).sum();
	let income: i128 = report
		.months
		.iter()
		.map(|month| i128::from(month.income_minor))
		.sum();
	let currency = &report.currency;
	// A summary cannot be pressed, so it is not boxed: Spending is the one
	// headline figure, with income and net income set quietly beside it.
	let overview = View()
		.class("gap-2")
		.child(calm::headline(
			"Spending",
			&format_minor_total_for_code(spending, currency),
		))
		.child(Text(format!("{} · {}", report.entity_name, currency)).class("text-sm"))
		.child(
			View()
				.class("flex-row flex-wrap gap-x-5 gap-y-2")
				.children([
					measure("Income", income, currency),
					measure("Net income", income - spending, currency),
				]),
		);

	let mut section = View().class("gap-2").child(overview).child(
		Heading(2, "Spending by category")
			.class(DISPLAY)
			.class("text-xl"),
	);

	if report.spending.is_empty() {
		return section.child(Text("No spending in this period."));
	}

	let show_bars = report.spending.len() > 1;
	let rows = report.spending.iter().enumerate().map(|(index, row)| {
		let name = if row.group_id.is_none() {
			"Uncategorised"
		} else {
			&row.name
		};
		let amount = outflow(row);
		let mut item = View()
			.role(Role::ListItem)
			.class("gap-1 py-2")
			.child(crate::components::calm::row_rule(
				crate::components::calm::Rule::Light,
			))
			.child(Text(name).class("text-base font-semibold"))
			.child(Text(format_minor_total_for_code(amount, currency)).class(FIGURES));

		if show_bars {
			item = item.child(
				WiredProgress::builder()
					.label(name)
					.value(amount as f64 / spending as f64)
					.theme(SHARE_BARS)
					.seed(70 + index as i64)
					.build()
					.with_style(|style| style.height = Dimension::Points(12.0))
					.aria_hidden(true),
			);
		}

		item
	});

	section = section.child(View().role(Role::List).children(rows));
	section
}

fn monthly_summaries(report: &Report) -> Element {
	let rows = report
		.period
		.months()
		.zip(&report.months)
		.map(|(date, month)| {
			let mut figures = vec![
				("Income", month.income_minor),
				("Assigned", month.allocated_minor),
				("Envelope activity", month.activity_minor),
				("Available", month.available_minor),
				("Ready to assign", month.ready_to_assign_minor),
			];
			figures.extend(
				[
					("Uncategorised outflows", month.uncategorized_minor),
					("FX difference", month.fx_difference_minor),
					("Overspent last month", month.overspent_last_month_minor),
					("Assigned in future months", month.assigned_in_future_minor),
				]
				.into_iter()
				.filter(|(_, amount)| *amount != 0),
			);

			View()
				.role(Role::ListItem)
				.class("gap-2 py-3")
				.child(crate::components::calm::row_rule(
					crate::components::calm::Rule::Light,
				))
				.child(
					Heading(3, date.format("%B %Y").to_string())
						.class(DISPLAY)
						.class("text-lg"),
				)
				.child(
					View().class("flex-row flex-wrap gap-x-5 gap-y-2").children(
						figures
							.into_iter()
							.map(|(label, amount)| measure(label, amount, &report.currency)),
					),
				)
		});

	View()
		.class("gap-1")
		.child(
			Heading(2, "Monthly summaries")
				.class(DISPLAY)
				.class("text-xl"),
		)
		.child(View().role(Role::List).children(rows))
}

fn period_controls(
	key: &(&str, u64),
	ending_month: RwSignal<String>,
	period_label: Option<&str>,
	apply: impl Fn(Option<Period>) + Send + Sync + 'static,
) -> Element {
	let expanded = remember_keyed(key, || false);
	let count = remember_keyed(key, || 1);
	let invalid = remember_keyed(key, || false);
	let editing = expanded.get();
	let toggle = calm::action(if editing {
		"Hide period filters"
	} else {
		"Change period"
	})
	.on_press(move || expanded.set(!editing))
	.aria_expanded(editing)
	.class("self-start");
	let mut header = View().class("flex-row flex-wrap items-center justify-between gap-2");
	if let Some(label) = period_label {
		header = header.child(calm::section_heading(label));
	}
	header = header.child(toggle);

	if !editing {
		return header;
	}

	let selected = count.get();
	let presets = PRESETS.into_iter().map(|(months, label)| {
		let active = selected == months;
		calm_forms::choice(label, active).on_press(move || {
			count.set(months);
			invalid.set(false);
		})
	});
	let input = TextInput()
		.placeholder("YYYY-MM")
		.value(ending_month.get())
		.aria_invalid(if invalid.get() {
			Invalid::True
		} else {
			Invalid::False
		})
		.on_change(move |value| {
			ending_month.set(value.to_owned());
			invalid.set(false);
		});
	let mut filters = View()
		.role(Role::Group)
		.aria_label("Report period")
		.class("gap-2")
		.child(header)
		.child(labeled_editor("Ending month (YYYY-MM)", input, 60))
		.child(crate::components::calm_forms::radio_group(
			"Period length",
			"gap-1",
			presets,
		));

	if invalid.get() {
		filters = filters.child(
			Text("Enter a month as YYYY-MM and keep the range within 1900–9999.").role(Role::Alert),
		);
	}

	filters.child(button(
		"Apply period",
		61,
		ButtonVariant::Primary,
		move || {
			let Some(period) =
				Period::from_input(&ending_month.get_untracked(), count.get_untracked())
			else {
				invalid.set(true);
				return;
			};

			invalid.set(false);
			expanded.set(false);
			apply(Some(period));
		},
	))
}

#[component]
pub fn Page(route: &Reflect, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};

	if !session.is_signed_in() {
		let navigation = navigation.clone();
		return View()
			.class("gap-3 p-4")
			.child(calm::title("Reflect"))
			.child(Text("Sign in to see your reports."))
			.child(button("Sign in", 55, ButtonVariant::Primary, move || {
				navigation.replace(Login)
			}));
	}

	let session_generation = session.generation();
	let key = (route.entity_id.as_str(), session_generation);
	let state = ScreenState {
		report: remember_keyed(&key, || LoadState::Failed(None)),
		request_id: remember_keyed(&key, || 0),
		ending_month: remember_keyed(&key, String::new),
		session_generation,
	};
	let reload = {
		let navigation = navigation.clone();
		let route = route.clone();
		move |period| state.load(session.clone(), navigation.clone(), route.clone(), period)
	};
	let initial_load = reload.clone();
	remember_keyed(&key, move || initial_load(None));

	let period_label = state.report.with(|current| {
		match current {
			LoadState::Ready(report) => Some(report.period.label()),
			_ => None,
		}
	});
	let filters = period_controls(
		&key,
		state.ending_month,
		period_label.as_deref(),
		reload.clone(),
	);
	let report = state.report.with(|current| {
		match current {
			LoadState::Loading(period) => {
				let message = period.map_or_else(
					|| "Loading current report…".into(),
					|period| format!("Loading {}…", period.label()),
				);
				calm::status(message)
			}
			LoadState::Failed(period) => {
				let period = *period;
				let message = period.map_or_else(
					|| "Could not load the current report.".into(),
					|period| format!("Could not load {}.", period.label()),
				);

				calm::error_retry(message, move || reload(period))
			}
			LoadState::Ready(report) => {
				View()
					.class("gap-4")
					.child(spending(report))
					.child(monthly_summaries(report))
			}
		}
	});

	calm::page(
		None,
		None,
		"Reflect",
		View().class("gap-4").child(filters).child(report),
	)
}
