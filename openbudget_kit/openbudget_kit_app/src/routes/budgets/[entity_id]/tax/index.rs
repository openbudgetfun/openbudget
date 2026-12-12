//! Taxes for an entity, laid out as a report: the year, the one figure that
//! matters (Balance due), the notes that travel with every figure, and the
//! ruled calculation behind it. All calculations are supplied by Serverpod;
//! this screen only sets them out.
use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::tax::Caveat;
use openbudget_serverpod_client::tax::Report;

use crate::components::budget_navigation::back_to_more;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm_ledger;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchButton;
use crate::navigation;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::TaxProfile;
use crate::services::session;
use crate::services::tasks;
use crate::theme::BALLPOINT;
use crate::theme::BODY;
use crate::theme::FIGURES;
use crate::theme::INK;
use crate::theme::INK_2;
use crate::theme::LARGE_LEADING;
use crate::theme::MIST;
use crate::theme::SUN;
use crate::theme::PAPER;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Tax {
	pub entity_id: String,
}

#[derive(Clone)]
enum State {
	Loading,
	Missing(Entity, Option<SoFar>),
	Unsupported(Entity),
	Ready(Entity, Report),
	Error(Option<i32>),
}

/// A company's profit in its books for the year it is in, before any tax
/// setup: what the year has earned since its last year end.
#[derive(Clone, Debug, PartialEq)]
struct SoFar {
	profit_minor: i64,
	currency: String,
	since: NaiveDate,
}

#[cfg(test)]
thread_local! {
	/// Whether a test answers the two trial balance reads behind a
	/// company's profit so far. Off by default, so the Taxes tests need not.
	pub(crate) static READS_PROFIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn reads_profit() -> bool {
	#[cfg(test)]
	return READS_PROFIT.get();
	#[cfg(not(test))]
	true
}

/// The company's year end in `year`, or the month's last day when the day
/// doesn't exist that year (a 29 February year end).
fn year_end_in(year: i32, month: i32, day: i32) -> Option<NaiveDate> {
	let month = u32::try_from(month).ok()?;
	let day = u32::try_from(day).ok()?;
	NaiveDate::from_ymd_opt(year, month, day).or_else(|| {
		(1..day).rev().find_map(|day| NaiveDate::from_ymd_opt(year, month, day))
	})
}

/// The last year end before `today`.
fn last_year_end(today: NaiveDate, month: i32, day: i32) -> Option<NaiveDate> {
	(today.year() - 1..=today.year())
		.rev()
		.filter_map(|year| year_end_in(year, month, day))
		.find(|end| *end < today)
}

/// Income less costs between two trial balances: what was earned after the
/// first date up to the second. A year-end close inside the span moves
/// both balances alike, so the difference holds either way.
fn earned(report: &openbudget_serverpod_client::ledger::TrialBalance) -> i64 {
	report
		.rows
		.iter()
		.map(|row| match row.account_type.as_str() {
			"income" | "expense" => row.credit_minor - row.debit_minor,
			_ => 0,
		})
		.sum()
}

async fn profit_so_far(
	client: &openbudget_serverpod_client::Client,
	token: &str,
	entity: &Entity,
) -> Option<SoFar> {
	let id = entity.id.as_deref()?;
	let today = crate::services::entity_today(&entity.time_zone)?;
	let end = last_year_end(today, entity.fiscal_year_end_month, entity.fiscal_year_end_day)?;
	let wire = crate::services::books::wire_date;
	let now = client.trial_balance(token, id, &wire(today)).await.ok()?;
	let then = client.trial_balance(token, id, &wire(end)).await.ok()?;
	(now.entity_id == id && then.entity_id == id && now.currency_code == then.currency_code)
		.then(|| SoFar {
			profit_minor: earned(&now) - earned(&then),
			currency: now.currency_code.clone(),
			since: end + chrono::Duration::days(1),
		})
}

/// A company's coming Corporation Tax dates after `today`, soonest first:
/// the tax is due 9 months and a day after each year end, and the Company
/// Tax Return 12 months after it (uk-company-tax skill, core rule 11).
fn company_dates(today: NaiveDate, month: i32, day: i32) -> Vec<(NaiveDate, String)> {
	let mut dates = Vec::new();
	for year in today.year() - 1..=today.year() + 1 {
		let Some(end) = year_end_in(year, month, day) else {
			continue;
		};
		let named = end.format("%-d %B %Y");
		if let Some(pay) = end.checked_add_months(chrono::Months::new(9)) {
			dates.push((
				pay + chrono::Duration::days(1),
				format!("Corporation Tax due for the year to {named}"),
			));
		}
		if let Some(file) = end.checked_add_months(chrono::Months::new(12)) {
			dates.push((file, format!("Company Tax Return (CT600) due for the year to {named}")));
		}
		// Companies Act 2006 s442 and s443: a private company files its
		// accounts 9 months after the year end, to the month's last day when
		// the year ends on one. First accounts can differ.
		if let Some(accounts) = end.checked_add_months(chrono::Months::new(9)) {
			let month_end = |date: NaiveDate| date.succ_opt().is_some_and(|next| next.month() != date.month());
			let accounts = if month_end(end) {
				NaiveDate::from_ymd_opt(accounts.year(), accounts.month(), 1)
					.and_then(|first| first.checked_add_months(chrono::Months::new(1)))
					.and_then(|next| next.pred_opt())
					.unwrap_or(accounts)
			} else {
				accounts
			};
			dates.push((accounts, format!("Accounts due at Companies House for the year to {named}")));
		}
	}
	dates.retain(|(day, _)| *day >= today);
	dates.sort_by_key(|(day, _)| *day);
	dates.truncate(3);
	dates
}

/// The profit so far as a sticker beside the setup, so an admin sees a
/// figure before answering any questions.
fn so_far(so_far: &SoFar) -> Element {
	let loss = so_far.profit_minor < 0;
	let figure = crate::components::balances::budget_amount(so_far.profit_minor.abs(), &so_far.currency);
	let label = if loss { "Loss so far this year" } else { "Profit so far this year" };
	let note = format!(
		"In the books since {}, before tax. Finish setup to see the Corporation Tax on it.",
		so_far.since.format("%-d %B %Y")
	);
	let hue = if loss { crate::theme::ORANGE } else { crate::theme::SUN };
	let face = View()
		.class("gap-1 px-4 py-3")
		.aria_label(format!("{label}: {figure}. {note}"))
		.child(Text(label).aria_hidden(true).class("text-sm font-bold"))
		.child(Text(figure).aria_hidden(true).class(FIGURES).class("text-3xl"))
		.child(Text(note).aria_hidden(true).class("text-sm").class(tone_class("text", INK_2)));
	View()
		.class("w-full max-w-[56rem]")
		.test_id("tax-profit-so-far")
		.child(crate::components::sketch::sticker(hue, 331, face))
}

/// The tax year a report covers, kept while the next one loads so the year
/// bar, and the focus on its buttons, stay put.
#[derive(Clone, Debug, PartialEq)]
struct Year {
	start: i32,
	label: String,
	period: String,
}

impl Year {
	fn of(report: &Report) -> Self {
		Self {
			start: report.start_year,
			label: report.year_label.clone(),
			period: period(report),
		}
	}
}

/// The three lines that travel with every tax figure. Their wording is
/// fixed: change none of it.
const PREVIEW: &str = "Preview: these figures have not yet been checked by a tax professional.";
const GUIDANCE: &str =
	"Guidance only, not tax advice. Check figures with a qualified adviser before filing.";
const NOT_FILED: &str = "OpenBudget prepares figures; it does not file a return.";

/// The year's dates in words: "6 April 2025 to 5 April 2026". The report's
/// end is the first day after the year.
fn period(report: &Report) -> String {
	let words = |date: chrono::NaiveDate| date.format("%-d %B %Y").to_string();
	let start = crate::services::books::stored_date(&report.year_start)
		.map(words)
		.unwrap_or_else(|| crate::components::calm_forms::display_date(&report.year_start));
	let end = crate::services::books::stored_date(&report.year_end)
		.and_then(|date| date.pred_opt())
		.map(words)
		.unwrap_or_else(|| crate::components::calm_forms::display_date(&report.year_end));
	format!("{start} to {end}")
}

/// The notes every report carries, set out in full and never behind a
/// control. Each line is a block the width of the note, so no host can
/// squeeze one shorter than its lines.
fn notices(preview: bool) -> Element {
	View()
		.role(Role::Note)
		.aria_label("About these figures")
		.test_id("tax-notices")
		.class("relative w-full gap-1 min-[900px]:gap-1.5 rounded-lg border-2 px-3.5 py-2.5 min-[900px]:px-4 min-[900px]:py-3")
		.class(tone_class("border", BALLPOINT))
		.class(tone_class("bg", MIST))
		.children(preview.then(|| {
			Text(PREVIEW)
				.test_id("tax-notice-preview")
				.class("w-full text-base font-semibold")
				.class(tone_class("text", INK))
		}))
		.child(
			Text(GUIDANCE)
				.test_id("tax-notice-guidance")
				.class("w-full text-sm")
				.class(tone_class("text", INK_2)),
		)
		.child(
			Text(NOT_FILED)
				.test_id("tax-notice-filing")
				.class("w-full text-sm")
				.class(tone_class("text", INK_2)),
		)
}

/// What the rules could not check for this year, closed until asked for.
fn caveats(caveats: &[Caveat], open: RwSignal<bool>) -> Element {
	if caveats.is_empty() {
		return View();
	}
	let shown = open.get();
	View()
		.test_id("tax-caveats")
		.class("w-full gap-2")
		.child(
			Pressable(format!("What we could not verify ({})", caveats.len()))
				.aria_expanded(shown)
				.class("min-h-11 flex-row items-center gap-2 self-start rounded-lg px-2")
				.class(tone_class("hover:bg", MIST))
				.on_press(move || open.update(|value| *value = !*value))
				.child(
					if shown { Icon::Down } else { Icon::Right }
						.draw("size-4 shrink-0", BALLPOINT)
						.test_id("plan-button-icon"),
				)
				.child(
					Text(format!("What we could not verify ({})", caveats.len()))
						.class(crate::theme::BODY)
						.class("min-w-0 shrink text-base font-semibold")
						.class(tone_class("text", BALLPOINT)),
				),
		)
		.children(shown.then(|| {
			View()
				.role(Role::List)
				.class("w-full gap-2.5 rounded-lg border px-4 py-3")
				.class(tone_class("border", crate::theme::RULE))
				.class(tone_class("bg", MIST))
				.children(caveats.iter().map(|caveat| {
					Text(format!(
						"{}{}",
						if caveat.announced { "Announced: " } else { "" },
						caveat.text
					))
					.role(Role::ListItem)
					.class("w-full text-sm")
				}))
		}))
}

/// One line of the calculation. A wide window sets the reference in its own
/// column; a phone sets it under the label, and the figure stays on the
/// right either way.
fn line(
	label: &str,
	reference: Option<&str>,
	value: &str,
	wide: bool,
	total: bool,
	deducted: bool,
	highlighted: bool,
) -> Element {
	if !wide && !total {
		return calm_ledger::report_row(label, reference, value);
	}
	let phrase = [Some(label), reference, Some(&calm::spoken_amount(value))]
		.into_iter()
		.flatten()
		.collect::<Vec<_>>()
		.join(", ");
	let weight = if total { "font-bold" } else { "" };
	let amount_cell = if deducted {
		View()
			.class("shrink-0 flex-row items-center justify-end min-[900px]:w-32")
			.child(
				Text("−")
					.aria_hidden(true)
					.class(FIGURES)
					.class("text-lg")
					.class(LARGE_LEADING)
					.class(tone_class("text", crate::theme::FUNDED_PEN)),
			)
			.child(
				Text(value.to_owned())
					.class(FIGURES)
					.class("text-end text-lg")
					.class(LARGE_LEADING)
					.class(tone_class("text", crate::theme::FUNDED_PEN)),
			)
	} else {
		Text(value.to_owned())
			.class(FIGURES)
			.class("shrink-0 text-end text-lg min-[900px]:w-32")
			.class(LARGE_LEADING)
	};
	let mut row = View()
		.class("relative min-h-12 w-full flex-row items-center gap-4 px-3 py-2.5")
		.child(calm::row_rule(if total {
			Rule::Strong
		} else {
			Rule::Light
		}))
		.child(
			View()
				.class("min-w-0 flex-1 gap-1")
				.child(Text(label.to_owned()).class("text-base").class(weight))
				.children(
					(!wide)
						.then_some(reference)
						.flatten()
						.map(|text| Text(text.to_owned()).class("text-sm")),
				),
		)
		.children(wide.then(|| {
			Text(reference.unwrap_or_default().to_owned())
				.class("w-36 shrink-0 text-sm")
				.class(tone_class("text", INK_2))
		}))
		.child(amount_cell);
	if highlighted {
		row = row.class("rounded-md").class(tone_class("bg", MIST));
	}
	calm::spoken(row.role(Role::Group), phrase)
}

/// The ruled calculation: the report's lines with their box references,
/// the liabilities they come to, and the totals the server worked out.
fn calculation(
	report: &Report,
	wide: bool,
	navigation: &Navigation,
	entity_id: &str,
	company: bool,
) -> Element {
	let money = |amount| openbudget_money::format_minor_for_code(amount, &report.currency_code);
	let mut view = View().test_id("tax-calculation").class("w-full gap-6");
	if !report.lines.is_empty() {
		let mut lines = View()
			.class("w-full gap-2")
			.child(calm::section_heading("Report lines"));
		if wide {
			lines = lines.child(
				View()
					.aria_hidden(true)
					.class("min-h-9 flex-row items-center gap-4 rounded-md px-3")
					.class(tone_class("bg", MIST))
					.child(ledger_layout::column("Line", "min-w-0 flex-1", false))
					.child(ledger_layout::column("Box reference", "w-36 shrink-0", false))
					.child(ledger_layout::column("Amount", "w-32 shrink-0", true)),
			);
		}
		for item in &report.lines {
			lines = lines.child(line(
				&item.label,
				item.report_reference.as_deref(),
				&money(item.amount_minor),
				wide,
				false,
				false,
				false,
			));
		}
		view = view.child(lines);
	}
	if !report.liabilities.is_empty() {
		let mut liabilities = View()
			.class("w-full")
			.child(calm::section_heading("Liabilities"));
		for liability in &report.liabilities {
			liabilities = liabilities.child(line(
				&liability.label,
				None,
				&money(liability.amount_minor),
				wide,
				false,
				false,
				false,
			));
		}
		view = view.child(liabilities);
	}
	view.child(
		View()
			.class("w-full")
			.child(line(
				"Total liability",
				None,
				&money(report.total_liability_minor),
				wide,
				true,
				false,
				false,
			))
			.child(line(
				"Already paid",
				None,
				&money(report.already_paid_minor),
				wide,
				true,
				report.already_paid_minor > 0,
				false,
			))
			.child(line(
				"Balance due",
				None,
				&money(report.balance_due_minor),
				wide,
				true,
				false,
				true,
			)),
	)
	.child(uncategorised(report.uncategorized_count, navigation, entity_id, company))
}

/// How many entries the report could not place. Any at all is marked, since
/// each one may change the figures.
/// The next Self Assessment dates after `today`, soonest first: the
/// online return and balancing payment on 31 January, the second payment
/// on account on 31 July, and 5 October, the last day to tell HMRC you
/// need to file for the first time. Dates from GOV.UK, as recorded in the
/// uk-personal-tax skill.
fn self_assessment_dates(today: NaiveDate) -> Vec<(NaiveDate, String)> {
	let mut dates = Vec::new();
	for year in today.year()..=today.year() + 1 {
		// The tax year that ended on 5 April before each date.
		let span = |end: i32| format!("{}/{:02}", end - 1, end % 100);
		if let Some(day) = NaiveDate::from_ymd_opt(year, 1, 31) {
			dates.push((
				day,
				format!(
					"Online return and balancing payment for {}, and the first payment on account for {}",
					span(year - 1),
					span(year)
				),
			));
		}
		if let Some(day) = NaiveDate::from_ymd_opt(year, 7, 31) {
			dates.push((day, format!("Second payment on account for {}", span(year))));
		}
		if let Some(day) = NaiveDate::from_ymd_opt(year, 10, 5) {
			dates.push((
				day,
				format!("Last day to tell HMRC you need to file for {}, if it's your first return", span(year)),
			));
		}
	}
	dates.retain(|(day, _)| *day >= today);
	dates.sort_by_key(|(day, _)| *day);
	dates.truncate(3);
	dates
}

/// The coming Self Assessment dates as three stickers, so a page that
/// isn't set up yet still says something true about the person's year.
fn key_dates(today: NaiveDate, dates: Vec<(NaiveDate, String)>, heading: &str, beside: bool) -> Element {
	let tiles = dates.into_iter().enumerate().map(|(index, (day, what))| {
		let days = (day - today).num_days();
		let when = match days {
			0 => "Today".to_owned(),
			1 => "Tomorrow".to_owned(),
			n => format!("In {n} days"),
		};
		let hue = if index == 0 { crate::theme::ORANGE } else { crate::theme::SUN };
		let face = View()
			.class("gap-1 px-4 py-3")
			.aria_label(format!("{}, {}. {what}", day.format("%-d %B %Y"), when.to_lowercase()))
			.child(
				Text(day.format("%-d %b %Y").to_string())
					.aria_hidden(true)
					.class(FIGURES)
					.class("text-xl font-bold"),
			)
			.child(
				Text(when)
					.aria_hidden(true)
					.class("text-sm font-semibold")
					.class(tone_class("text", hue.pen)),
			)
			.child(Text(what).aria_hidden(true).class("text-sm"));
		View()
			.class(if beside { "min-w-0 flex-1 basis-0" } else { "w-full" })
			.child(crate::components::sketch::tall_sticker(hue, 301 + index as i64, face))
	});
	View()
		.class("w-full max-w-[56rem] gap-2 pt-2")
		.test_id("tax-key-dates")
		.child(Text(heading.to_owned()).class("text-sm font-bold"))
		.child(
			View()
				.class(if beside { "flex-row items-stretch gap-4" } else { "gap-3" })
				.children(tiles),
		)
}

fn uncategorised(
	count: i64,
	navigation: &Navigation,
	entity_id: &str,
	company: bool,
) -> Element {
	let label = format!("Uncategorised entries: {count}");
	let text = Text(label.clone()).class("min-w-0 shrink text-sm");
	if count == 0 {
		return text.class(tone_class("text", INK_2));
	}
	let link = if company {
		navigation.link(
			crate::routes::Journals::new(entity_id),
			format!("{label}. Review in Books"),
		)
	} else {
		navigation.link(
			crate::routes::Reflect {
				entity_id: entity_id.to_owned(),
				period: Some("month".into()),
				from: None,
				to: None,
				cat: Some("none".into()),
			},
			format!("{label}. Review"),
		)
	};
	link.role(Role::Link)
		.class("self-start min-h-11 flex-row flex-wrap items-center gap-2 rounded-lg border px-3 py-1.5")
		.class(tone_class("border", SUN.pen))
		.class(tone_class("bg", SUN.wash))
		.child(Icon::Alert.draw("size-4 shrink-0", SUN.pen))
		.child(text.class("font-semibold").class(tone_class("text", INK)))
		.child(
			Text("Review →")
				.class("text-sm font-semibold")
				.class(tone_class("text", SUN.pen)),
		)
}

fn load(
	session: session::Session,
	navigation: Navigation,
	id: String,
	year: Option<i32>,
	state: RwSignal<State>,
	generation: RwSignal<u64>,
	shown: RwSignal<Option<Year>>,
) {
	let session_generation = session.generation();
	let next = generation.get_untracked().wrapping_add(1);
	generation.set(next);
	state.set(State::Loading);
	tasks::spawn(async move {
		let entity_id = id.clone();
		let result = session
			.request(move |client, token| {
				let entity_id = entity_id.clone();
				async move {
					let entity = client.entity(&token, &entity_id).await?;
					if entity.country_code != "GB"
						|| !matches!(
							entity.kind,
							openbudget_serverpod_client::EntityKind::Individual
								| openbudget_serverpod_client::EntityKind::Company
						) {
						return Ok(State::Unsupported(entity));
					}
					if client.tax_profile(&token, &entity_id).await?.is_none() {
						// A company's books already know this year's profit,
						// so the page can say so before any setup.
						let so_far = if matches!(entity.kind, openbudget_serverpod_client::EntityKind::Company)
							&& reads_profit()
						{
							profit_so_far(&client, &token, &entity).await
						} else {
							None
						};
						return Ok(State::Missing(entity, so_far));
					}
					let report = client.tax_report(&token, &entity_id, year).await?;
					Ok(State::Ready(entity, report))
				}
			})
			.await;
		if navigation.current() != crate::routes::Route::Tax(Tax { entity_id: id })
			|| generation.get() != next
			|| session.generation() != session_generation
		{
			return;
		}
		let result = result.unwrap_or(State::Error(year));
		if let State::Ready(_, report) = &result {
			shown.set(Some(Year::of(report)));
		}
		state.set(result);
	});
}

#[component]
pub fn Page(route: &Tax, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if session.signed_out() {
		let nav = navigation.clone();
		return View()
			.child(Text("Sign in to see your taxes."))
			.child(SketchButton("Sign in").on_press(move || nav.replace(Login)));
	}
	let state = remember_keyed(&route.entity_id, || State::Loading);
	let generation = remember_keyed(&route.entity_id, || 0_u64);
	let caveats_open = remember_keyed(&route.entity_id, || false);
	let shown = remember_keyed(&route.entity_id, || None::<Year>);
	// The year last asked for, which a failed read leaves unreached.
	let asked = remember_keyed(&route.entity_id, || None::<i32>);
	let init_session = session.clone();
	let init_nav = navigation.clone();
	let init_id = route.entity_id.clone();
	let _started = remember_keyed(&route.entity_id, move || {
		load(
			init_session,
			init_nav,
			init_id,
			None,
			state,
			generation,
			shown,
		);
		true
	});
	let wide = navigation::table_width();
	// The summary sits beside the calculation only where both keep room:
	// the width that docks an inspector elsewhere.
	let beside = navigation::inspector_docks();

	let step = {
		let session = session.clone();
		let navigation = navigation.clone();
		let id = route.entity_id.clone();
		move |offset: i32| {
			let last = shown.get_untracked().map(|year| year.start);
			// Step from the year on screen, or from one still loading or
			// that failed to load.
			let from = match state.get_untracked() {
				State::Ready(..) => last,
				_ => asked.get_untracked().or(last),
			};
			let Some(year) = from.and_then(|year| year.checked_add(offset)) else {
				return;
			};
			asked.set(Some(year));
			load(
				session.clone(),
				navigation.clone(),
				id.clone(),
				Some(year),
				state,
				generation,
				shown,
			);
		}
	};

	// Built once a year has arrived, then kept: stepping years changes its
	// words, not its buttons, so focus stays on the button pressed.
	let year_bar = For(
		move || vec![shown.with(Option::is_some)],
		|has| *has,
		move |has| {
			if !has {
				return View();
			}
			let earlier = step.clone();
			let later = step.clone();
			let label = move || {
				shown.with(|year| {
					year.as_ref()
						.map(|year| year.label.clone())
						.unwrap_or_default()
				})
			};
			let period = move || {
				shown.with(|year| {
					year.as_ref()
						.map(|year| year.period.clone())
						.unwrap_or_default()
				})
			};
			View()
				.role(Role::Group)
				.aria_label("Tax year")
				.test_id("tax-year")
				.class("gap-1")
				.class(if wide { "items-end" } else { "w-full" })
				.child(
					View()
						.class("flex-row items-center gap-2")
						.class(if wide { "" } else { "w-full" })
						.child(
							ledger_layout::icon_button("Previous year", Icon::Left)
								.on_press(move || earlier(-1)),
						)
						.child(
							Text(label)
								.class(FIGURES)
								.class("text-center text-2xl")
								.class(if wide {
									"min-w-[6rem]"
								} else {
									"min-w-0 flex-1"
								})
								.class(LARGE_LEADING),
						)
						.child(
							ledger_layout::icon_button("Next year", Icon::Right)
								.on_press(move || later(1)),
						),
				)
				.child(
					// Said when it changes, so stepping years is heard.
					Text(period)
						.aria_live(leptoskit::native::Live::Polite)
						.class("text-sm")
						.class(if wide {
							"text-end"
						} else {
							"w-full text-center"
						})
						.class(tone_class("text", INK_2)),
				)
		},
	);
	let profile_nav = navigation.clone();
	let profile_id = route.entity_id.clone();
	let profile = For(
		move || vec![shown.with(Option::is_some)],
		|has| *has,
		move |has| {
			if !has {
				return View();
			}
			let nav = profile_nav.clone();
			let id = profile_id.clone();
			let open_profile = move || {
				nav.navigate(TaxProfile {
					entity_id: id.clone(),
				})
			};
			if wide {
				ledger_layout::quiet_action("Tax profile", Icon::Settings).on_press(open_profile)
			} else {
				ledger_layout::quiet_action("Profile", Icon::Settings)
					.aria_label("Tax profile")
					.on_press(open_profile)
			}
		},
	);

	let title = calm::title_in("Taxes", crate::theme::ORANGE);
	let header = if wide {
		View()
			.class("w-full flex-row flex-wrap items-center justify-between gap-x-6 gap-y-3")
			.child(title)
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-6 gap-y-2")
					.child(year_bar)
					.child(profile),
			)
	} else {
		View()
			.class("w-full gap-3")
			.child(calm::page_head(
				Some(back_to_more(navigation, &route.entity_id)),
				View()
					.class("w-full flex-row items-center justify-between gap-3")
					.child(title)
					.child(profile),
			))
			.child(year_bar)
	};

	let render_nav = navigation.clone();
	let render_id = route.entity_id.clone();
	let body = For(
		move || vec![state.get()],
		|s| {
			match s {
				State::Loading => 0,
				State::Missing(..) => 1,
				State::Unsupported(_) => 2,
				State::Ready(_, r) => i64::from(r.start_year) + 10,
				State::Error(y) => i64::from(y.unwrap_or(0)) - 10000,
			}
		},
		move |current_state| {
			let navigation = render_nav.clone();
			let entity_id = render_id.clone();
			match current_state {
				State::Loading => calm::status("Loading taxes…"),
				State::Error(year) => {
					let s = session.clone();
					calm::error_retry(
						"Could not load taxes. Retry, or choose another year.",
						move || {
							load(
								s.clone(),
								navigation.clone(),
								entity_id.clone(),
								year,
								state,
								generation,
								shown,
							)
						},
					)
				}
				State::Unsupported(entity) => {
					let place = match entity.country_code.as_str() {
						"GB" => None,
						"US" => Some("the US".to_owned()),
						"DE" => Some("Germany".to_owned()),
						"NG" => Some("Nigeria".to_owned()),
						other => Some(other.to_owned()),
					};
					let named = place.clone().unwrap_or_else(|| "the UK".to_owned());
					let sentence = match place.clone() {
						Some(place) => format!(
							"Tax figures for {place} aren't here yet. OpenBudget works out UK tax for people and limited companies today, and more countries are on the way."
						),
						None => "Tax figures for sole traders aren't here yet. OpenBudget works out UK tax for people and limited companies today.".to_owned(),
					};
					let nav = navigation.clone();
					let guide_entity = entity.id.clone().unwrap_or_default();
					let ask = crate::components::sketch::SketchButton("Ask the Money Guide")
						.class("max-w-xs")
						.on_press(move || {
							nav.navigate(crate::routes::Assistant {
								entity_id: guide_entity.clone(),
							})
						});
					let headline = match &place {
						Some(place) => format!("Taxes for {place} are on the way"),
						None => "Sole trader taxes are on the way".to_owned(),
					};
					View()
						.class("w-full gap-3")
						.child(
							Text(format!(
								"{} is set up as a {} budget in {named}",
								entity.name,
								crate::components::budget_picker::kind_name(entity.kind).to_lowercase(),
							))
							.class("text-sm")
							.class(tone_class("text", INK_2)),
						)
						.child(calm::empty_hero(
							Icon::Taxes,
							crate::theme::SKY,
							&headline,
							sentence,
							Some(ask),
							&[
								(Icon::Guide, "Ask anything", "The Money Guide can explain allowances and deadlines in plain words."),
								(Icon::Books, "Keep good records", "Categorised spending now makes any return easier later."),
								(Icon::Reflect, "See the year", "Reflect already shows the year's income and spending."),
							],
						))
				}
				State::Missing(entity, profit) => {
					let nav = navigation.clone();
					View()
						.class("w-full gap-3")
						.child(Text(format!("{} · {}", entity.name, match entity.country_code.as_str() {
							"GB" => "United Kingdom",
							"US" => "United States",
							"DE" => "Germany",
							"NG" => "Nigeria",
							other => other,
						})).class("text-sm").class(tone_class("text", INK_2)))
						// The books' own figure leads, before any questions.
						.children(profit.as_ref().map(so_far))
						.child(calm::empty_hero(
							Icon::Taxes,
							crate::theme::ORANGE,
							"Set up taxes",
							if matches!(entity.kind, openbudget_serverpod_client::EntityKind::Company) {
								"Answer a few questions about the company, such as VAT, so OpenBudget can work out its tax from the books."
							} else {
								"Answer a few questions about how you file, then tag envelopes and transactions so OpenBudget can work out your tax position."
							},
							Some(
								crate::components::sketch::SketchPrimary("Start setup")
									.class("max-w-xs")
									.on_press(move || {
										nav.navigate(TaxProfile {
											entity_id: entity_id.clone(),
										})
									}),
							),
							&[
								(Icon::Taxes, "Balance due", "What you owe for the year, kept up to date as money moves."),
								(Icon::Books, "Line-by-line workings", "Every figure shows how it was worked out."),
								(Icon::Alert, "Things to check", "Uncategorised spending and caveats, flagged before they matter."),
							],
						))
						.children(
							(entity.country_code == "GB")
								.then(|| crate::services::entity_today(&entity.time_zone))
								.flatten()
								.map(|today| {
									if matches!(entity.kind, openbudget_serverpod_client::EntityKind::Company) {
										key_dates(
											today,
											company_dates(today, entity.fiscal_year_end_month, entity.fiscal_year_end_day),
											"Coming up for the company",
											beside,
										)
									} else {
										key_dates(
											today,
											self_assessment_dates(today),
											"Coming up, if you file Self Assessment",
											beside,
										)
									}
								}),
						)
				}
				State::Ready(entity, report) => {
					let company = matches!(
						entity.kind,
						openbudget_serverpod_client::EntityKind::Company
					);
					let money = openbudget_money::format_minor_for_code(
						report.balance_due_minor,
						&report.currency_code,
					);
					let deadline_note = company.then(|| {
						let exact = crate::services::books::stored_date(&report.year_end)
							.and_then(|date| date.pred_opt())
							.and_then(|end| end.checked_add_months(chrono::Months::new(9)))
							.map(|date| date + chrono::Duration::days(1));
						match exact {
							Some(due) => format!("Payment due {}", due.format("%-d %B %Y")),
							None => "Payment due 9 months and 1 day after accounting period end".to_owned(),
						}
					});
					// If the budget has a dedicated tax-reserve account in the same
					// currency, reassure the director whether the balance due is covered.
					let tax_pot = (company && report.balance_due_minor > 0).then(|| {
						let budget_accounts =
							crate::services::budget_accounts::BudgetAccounts::for_budget(&session, &entity_id);
						if reads_profit() {
							budget_accounts.ensure(&session, &navigation, &entity_id);
						}
						match budget_accounts.state() {
							crate::services::budget_accounts::AccountsState::Ready(accounts) => {
								accounts
									.into_iter()
									.find(|acc| {
										acc.closed_at.is_none()
											&& acc.currency_code == report.currency_code
											&& acc.name.to_lowercase().contains("tax")
											&& acc.balance_minor > 0
									})
									.map(|acc| {
										let covered = acc.balance_minor >= report.balance_due_minor;
										let held = openbudget_money::format_minor_for_code(
											acc.balance_minor,
											&acc.currency_code,
										);
										let hue = if covered { crate::theme::MINT } else { crate::theme::SUN };
										let text = if covered {
											format!("Covered by {} ({held})", acc.name)
										} else {
											format!("{} holds {held} towards this", acc.name)
										};
										View()
											.class("mt-1 self-start flex-row items-center gap-1.5 rounded-md border px-2 py-1")
											.class(tone_class("border", hue.pen))
											.class(tone_class("bg", hue.wash))
											.child(
												(if covered { Icon::Check } else { Icon::Wallet })
													.draw("size-3.5 shrink-0", hue.pen),
											)
											.child(
												Text(text)
													.class("text-[0.8125rem] font-semibold")
													.class(tone_class("text", INK)),
											)
									})
							}
							_ => None,
						}
					}).flatten();
					let summary = View()
						.test_id("tax-summary")
						.class("gap-3.5 min-[900px]:gap-5")
						.class(if beside {
							"w-[24rem] shrink-0"
						} else {
							"w-full max-w-[40rem]"
						})
						.child(crate::components::sketch::sticker(
							crate::theme::ORANGE,
							311,
							View()
								.class("w-full gap-1 min-[900px]:gap-1.5 px-4 py-3 min-[900px]:px-5 min-[900px]:py-4")
								.child(
									Text(entity.name.clone())
										.class("w-full text-sm font-semibold")
										.class(tone_class("text", crate::theme::ORANGE.pen)),
								)
								.child(
									Heading(2, "BALANCE DUE")
										.class("text-[0.8125rem] font-bold tracking-wider")
										.class(tone_class("text", INK_2)),
								)
								.child(
									Text(money)
										.class(FIGURES)
										.class("text-[2rem]")
										.class(LARGE_LEADING),
								)
								.children(deadline_note.map(|note| {
									Text(note)
										.class("w-full text-[0.8125rem] font-medium")
										.class(tone_class("text", INK_2))
								}))
								.children(tax_pot),
						))
						.child(notices(report.maturity == "preview"))
						.child(caveats(&report.caveats, caveats_open));
					if beside {
						View()
							.class("w-full flex-row items-start gap-12")
							.child(summary)
							.child(
								View()
									.class("min-w-0 flex-1")
									.child(calculation(&report, true, &navigation, &entity_id, company)),
							)
					} else {
						View()
							.class("w-full gap-4 min-[900px]:gap-8")
							.child(summary)
							.child(calculation(&report, wide, &navigation, &entity_id, company))
					}
				}
			}
		},
	);

	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(tone_class("bg", PAPER))
		.child(
			ScrollView().class("min-h-0 min-w-0 flex-1").child(
				calm::column("max-w-[72rem]")
					.class("gap-4 min-[900px]:gap-6")
					.child(header)
					.child(body),
			),
		)
}

#[cfg(test)]
mod tests {
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;

	use super::*;

	#[test]
	fn company_dates_follow_the_year_end() {
		let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
		// A 31 March year end: tax on 1 January, the return on 31 March.
		let dates = company_dates(day(2026, 12, 9), 3, 31);
		assert_eq!(
			dates,
			vec![
				(
					day(2026, 12, 31),
					"Accounts due at Companies House for the year to 31 March 2026".to_owned()
				),
				(day(2027, 1, 1), "Corporation Tax due for the year to 31 March 2026".to_owned()),
				(
					day(2027, 3, 31),
					"Company Tax Return (CT600) due for the year to 31 March 2026".to_owned()
				),
			]
		);
		// A 31 December year end: last year's return on 31 December, then
		// this year's accounts on 30 September and its tax on 1 October.
		let december = company_dates(day(2026, 12, 9), 12, 31);
		assert_eq!(december[0].0, day(2026, 12, 31));
		assert_eq!(december[1].0, day(2027, 9, 30));
		assert_eq!(december[2].0, day(2027, 10, 1));
		// A year ending on 30 June files by 31 March, the month's last day.
		let june = company_dates(day(2026, 12, 9), 6, 30);
		assert!(june.contains(&(
			day(2027, 3, 31),
			"Accounts due at Companies House for the year to 30 June 2026".to_owned()
		)));
		assert_eq!(last_year_end(day(2026, 12, 9), 3, 31), Some(day(2026, 3, 31)));
		assert_eq!(last_year_end(day(2026, 3, 31), 3, 31), Some(day(2025, 3, 31)));
		assert_eq!(last_year_end(day(2027, 3, 1), 2, 29), Some(day(2027, 2, 28)));
	}

	#[test]
	fn profit_is_income_less_costs_in_the_trial_balance() {
		let report: openbudget_serverpod_client::ledger::TrialBalance = serde_json::from_value(serde_json::json!({
			"entityId":"co", "currencyCode":"GBP", "asOf":"2026-12-09T00:00:00.000Z",
			"totalDebitMinor":0, "totalCreditMinor":0, "rows":[
				{"ledgerAccountId":"bank", "accountCode":"1", "accountName":"Bank", "accountType":"asset", "debitMinor":900000, "creditMinor":0, "netMinor":900000},
				{"ledgerAccountId":"sales", "accountCode":"2", "accountName":"Sales", "accountType":"income", "debitMinor":0, "creditMinor":1000000, "netMinor":-1000000},
				{"ledgerAccountId":"rent", "accountCode":"3", "accountName":"Rent", "accountType":"expense", "debitMinor":450500, "creditMinor":0, "netMinor":450500},
			]
		}))
		.unwrap();
		assert_eq!(earned(&report), 549500);
	}

	#[test]
	fn self_assessment_dates_come_soonest_first_from_today() {
		let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
		let dates = super::self_assessment_dates(today);
		let days: Vec<_> = dates.iter().map(|(day, _)| day.to_string()).collect();
		assert_eq!(days, ["2027-01-31", "2027-07-31", "2027-10-05"]);
		assert!(dates[0].1.contains("2025/26"), "{}", dates[0].1);
		assert!(dates[0].1.contains("first payment on account for 2026/27"));
		assert!(dates[1].1.contains("2026/27"));
		// On the day itself the date is still coming up.
		let due = chrono::NaiveDate::from_ymd_opt(2027, 1, 31).unwrap();
		assert_eq!(super::self_assessment_dates(due)[0].0, due);
	}

	#[test]
	fn disclaimers_remain_visible_when_caveats_are_closed() {
		let owner = leptoskit::reactive::owner::Owner::new();
		let open = owner.with(|| RwSignal::new(false));
		let mut tester = WidgetTester::new(
			move || {
				For(
					move || vec![open.get()],
					|value| *value,
					move |_| {
						View().child(notices(true)).child(caveats(
							&[Caveat {
								text: "An unverified fact".into(),
								announced: false,
							}],
							open,
						))
					},
				)
			},
			390.0,
			844.0,
		)
		.unwrap();
		for disclaimer in [
			"Preview: these figures have not yet been checked by a tax professional.",
			"Guidance only, not tax advice. Check figures with a qualified adviser before filing.",
			"OpenBudget prepares figures; it does not file a return.",
		] {
			tester.get_by_text(disclaimer).unwrap();
		}
		assert!(
			tester
				.query_by_text("An unverified fact")
				.unwrap()
				.is_none()
		);
		tester
			.tap(&Finder::label("What we could not verify (1)"))
			.unwrap();
		tester.get_by_text("An unverified fact").unwrap();
	}

	#[test]
	fn long_report_labels_keep_figures_on_the_right() {
		let tester = WidgetTester::new(
			|| {
				calm_ledger::report_row(
					"Total profits before deductions and reliefs",
					Some("CT600 box 235"),
					"£123.45",
				)
			},
			342.0,
			844.0,
		)
		.unwrap();
		let label = tester
			.find(&Finder::text("Total profits before deductions and reliefs"))
			.unwrap()
			.frame;
		let amount = tester.find(&Finder::text("£123.45")).unwrap().frame;
		assert!(label.x + label.width <= amount.x);
		assert!((amount.x + amount.width - 342.0).abs() < 1.0);
	}
}
