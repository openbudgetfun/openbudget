//! Shared UI primitives, formatting, validation, and session helpers for the
//! planning wizards (`Goals`, `Imagine`, and `What if I bought…`).
//!
//! Heavy widget builders are concrete (`#[inline(never)]`) behind tiny generic
//! wrappers so dozens of wizard fields and option groups do not monomorphize
//! `TextInput::on_change`, `entry_form::field`, or `calm_forms::radio_group`.

use std::future::Future;
use std::ops::RangeInclusive;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::Sign;
use openbudget_api::Client;
use openbudget_api::Error;
use openbudget_api::SourceView;

use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm_forms;
use crate::components::entry_form;
use crate::components::number_field;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::sketch::NumberLook;
use crate::navigation;
use crate::receipt_entry::open_link;
use crate::routes::More;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;
use crate::theme::GUTTER;

pub(crate) use crate::theme::TEXT_FUNDED_PEN;
pub(crate) use crate::theme::TEXT_INK_2;
pub(crate) use crate::theme::TEXT_OVERSPENT_PEN;

/// Lifecycle of an on-demand server calculation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Run {
	#[default]
	Idle,
	Pending,
	Failed,
}

/// Shared route, session, and currency context for a planning screen.
#[derive(Clone)]
pub(crate) struct ScreenBase {
	pub(crate) entity_id: String,
	pub(crate) navigation: Navigation,
	session: session::Session,
	generation: u64,
	pub(crate) currency: String,
}

impl ScreenBase {
	pub(crate) fn new(
		entity_id: impl Into<String>,
		navigation: &Navigation,
		session: &session::Session,
		currency: String,
	) -> Self {
		Self {
			entity_id: entity_id.into(),
			navigation: navigation.clone(),
			session: session.clone(),
			generation: session.generation(),
			currency,
		}
	}

	pub(crate) fn entity_currency(session: &session::Session, entity_id: &str) -> String {
		session
			.budget_entity(entity_id)
			.map(|entity| entity.base_currency_code)
			.unwrap_or_else(|| "GBP".into())
	}

	pub(crate) fn is_current(&self, route_matches: bool) -> bool {
		self.session.generation() == self.generation && route_matches
	}

	pub(crate) fn decimals(&self) -> u8 {
		currency_decimals_for_code(&self.currency)
	}

	pub(crate) fn money(&self, minor: i64) -> String {
		format_minor_for_code(minor, &self.currency)
	}

	/// An amount in the budget's currency, never below zero.
	pub(crate) fn amount(&self) -> Option<Kind> {
		Some(Kind::money(&self.currency, Sign::Unsigned))
	}

	/// Runs an authenticated RPC scoped to this screen's entity.
	pub(crate) async fn call<T, F, Fut>(&self, op: F) -> Result<T, session::SessionError>
	where
		T: 'static,
		F: Fn(Client, String, String) -> Fut,
		Fut: Future<Output = Result<T, Error>>,
	{
		let entity_id = self.entity_id.clone();
		self.session
			.request(move |client, token| op(client, token, entity_id.clone()))
			.await
	}
}

/// Opens an external reference or signpost link in a background task.
fn open_external(url: String) {
	tasks::spawn(async move {
		let _ = open_link(&url).await;
	});
}

/// Viewport width bucket matching [`crate::components::charts::canvas`].
pub(crate) fn chart_width_band() -> u8 {
	if navigation::full_sidebar_width() {
		2
	} else if navigation::table_width() {
		1
	} else {
		0
	}
}

#[inline(never)]
pub(crate) fn unavailable() -> Element {
	Alert(session::unavailable_message()).class(GUTTER)
}

#[inline(never)]
pub(crate) fn hint(text: &str) -> Element {
	Text(text).class("text-sm").class(TEXT_INK_2)
}

#[inline(never)]
pub(crate) fn status_line(text: &str) -> Element {
	Status(text).class("text-base")
}

#[inline(never)]
pub(crate) fn labelled(label: &str, body: Element) -> Element {
	View()
		.class("w-full gap-1")
		.child(Text(label).class("w-full text-base font-semibold"))
		.child(body)
}

#[inline(never)]
pub(crate) fn with_hint(field: Element, help: Option<&str>) -> Element {
	View().class("gap-1").child(field).children(help.map(hint))
}

#[inline(never)]
pub(crate) fn pair(first: Element, second: Element) -> Element {
	View()
		.class("gap-4 min-[600px]:flex-row")
		.child(View().class("min-w-0 min-[600px]:flex-1").child(first))
		.child(View().class("min-w-0 min-[600px]:flex-1").child(second))
}

#[inline(never)]
pub(crate) fn back_to_more(navigation: &Navigation, entity_id: &str) -> Element {
	calm::back(navigation, "More", More { entity_id: entity_id.to_owned() })
}

#[inline(never)]
pub(crate) fn scroll_page(
	max_width: &str,
	back: Option<Element>,
	title: &str,
	before_intro: Option<Element>,
	intro_text: &str,
	sections: Vec<Element>,
) -> Element {
	ScrollView().class("h-full w-full shrink-0").child(
		calm::column(max_width)
			.class("gap-6 pb-12")
			.child(calm::page_head(back, calm::title(title)))
			.children(before_intro)
			.child(Text(intro_text).class("text-base").class(TEXT_INK_2))
			.children(sections),
	)
}

/// Concrete core for a labelled text input field, avoiding per-field
/// monomorphization of `TextInput::on_change` and `entry_form::field`.
#[inline(never)]
fn input_boxed(
	label: &str,
	value: &str,
	kind: Option<Kind>,
	error: Option<String>,
	seed: i64,
	on_change: Box<dyn Fn(String) + Send + Sync>,
) -> Element {
	if let Some(kind) = kind {
		return number(label, value, kind, "", "", seed, on_change);
	}
	let field = TextInput()
		.value(value.to_owned())
		.on_change(move |text| on_change(text.to_owned()));
	entry_form::field(label, field, error, seed)
}

/// Concrete core for a labelled number field.
#[inline(never)]
fn number(
	label: &str,
	value: &str,
	kind: Kind,
	symbol: &str,
	empty: &str,
	seed: i64,
	on_change: Box<dyn Fn(String) + Send + Sync>,
) -> Element {
	let look = NumberLook {
		symbol,
		hero: false,
		seed,
	};
	NumberField::of(&("planning", label, seed), kind, value, on_change)
		.field(label, look, value, empty, None, None)
}

/// An amount field with the currency symbol before it and an example
/// figure while it is empty.
pub(crate) fn money_input(
	label: &str,
	value: &str,
	currency: &str,
	example: &str,
	seed: i64,
	on_change: impl Fn(String) + Send + Sync + 'static,
) -> Element {
	number(
		label,
		value,
		Kind::money(currency, Sign::Unsigned),
		&openbudget_money::currency_symbol_for_code(currency),
		example,
		seed,
		Box::new(on_change),
	)
}

/// A labelled field: a number of `kind`, or text without one.
#[inline]
pub(crate) fn input(
	label: &str,
	value: &str,
	kind: Option<Kind>,
	seed: i64,
	on_change: impl Fn(String) + Send + Sync + 'static,
) -> Element {
	input_boxed(label, value, kind, None, seed, Box::new(on_change))
}

/// A number field that names what an empty answer means, such as "Typical
/// rate", while nothing is typed.
pub(crate) fn input_hinted(
	label: &str,
	value: &str,
	kind: Kind,
	empty: &str,
	seed: i64,
	on_change: impl Fn(String) + Send + Sync + 'static,
) -> Element {
	number(label, value, kind, "", empty, seed, Box::new(on_change))
}

#[inline]
pub(crate) fn input_with_error(
	label: &str,
	value: &str,
	kind: Option<Kind>,
	error: Option<String>,
	seed: i64,
	on_change: impl Fn(String) + Send + Sync + 'static,
) -> Element {
	input_boxed(label, value, kind, error, seed, Box::new(on_change))
}

#[inline(never)]
fn error_retry_boxed(message: &str, on_retry: Box<dyn Fn() + Send + Sync>) -> Element {
	calm::error_retry(message, move || on_retry())
}

#[inline]
pub(crate) fn error_retry(message: &str, on_retry: impl Fn() + Send + Sync + 'static) -> Element {
	error_retry_boxed(message, Box::new(on_retry))
}

#[inline]
pub(crate) fn load_notice(
	loaded: bool,
	failed: bool,
	loading_message: &str,
	error_message: &str,
	on_retry: impl Fn() + Send + Sync + 'static,
) -> Option<Element> {
	if failed {
		Some(error_retry_boxed(error_message, Box::new(on_retry)))
	} else if !loaded {
		Some(calm::status(loading_message))
	} else {
		None
	}
}

#[inline]
pub(crate) fn run_failed(
	run: Run,
	message: &str,
	on_retry: impl Fn() + Send + Sync + 'static,
) -> Option<Element> {
	(run == Run::Failed).then(|| error_retry_boxed(message, Box::new(on_retry)))
}

#[inline(never)]
fn primary_boxed(
	label: &str,
	busy_label: &str,
	busy: bool,
	press: Box<dyn Fn() + Send + Sync>,
) -> Element {
	entry_form::primary(label, busy_label, busy, move || press())
}

#[inline]
pub(crate) fn primary(
	label: &str,
	busy_label: &str,
	busy: bool,
	press: impl Fn() + Send + Sync + 'static,
) -> Element {
	primary_boxed(label, busy_label, busy, Box::new(press))
}

#[inline(never)]
fn action_labelled_boxed(
	label: &str,
	aria_label: String,
	on_press: Box<dyn Fn() + Send + Sync>,
) -> Element {
	calm::action(label)
		.aria_label(aria_label)
		.on_press(move || on_press())
}

#[inline]
pub(crate) fn action_labelled(
	label: &str,
	aria_label: String,
	on_press: impl Fn() + Send + Sync + 'static,
) -> Element {
	action_labelled_boxed(label, aria_label, Box::new(on_press))
}

#[inline]
pub(crate) fn forget_action(
	item_name: &str,
	on_press: impl Fn() + Send + Sync + 'static,
) -> Element {
	action_labelled_boxed("Forget", format!("Forget {item_name}"), Box::new(on_press))
}

#[inline(never)]
fn radio_list_vec(label: &str, class: &str, options: Vec<calm_forms::Choice>) -> Element {
	calm_forms::radio_group(label, class, options)
}

#[inline]
pub(crate) fn radio_list(
	label: &str,
	class: &str,
	options: impl IntoIterator<Item = calm_forms::Choice>,
) -> Element {
	radio_list_vec(label, class, options.into_iter().collect())
}

#[inline]
pub(crate) fn labelled_radios(
	label: &str,
	options: impl IntoIterator<Item = calm_forms::Choice>,
) -> Element {
	labelled(label, radio_list_vec(label, "gap-0", options.into_iter().collect()))
}

#[inline]
pub(crate) fn labelled_wrap_radios(
	label: &str,
	options: impl IntoIterator<Item = calm_forms::Choice>,
) -> Element {
	labelled(
		label,
		radio_list_vec(label, "flex-row flex-wrap gap-x-4", options.into_iter().collect()),
	)
}

/// Tiles in one row on a wide screen and two by two on a phone.
#[inline(never)]
pub(crate) fn labelled_tiles(label: &str, options: Vec<calm_forms::Choice>) -> Element {
	labelled(
		label,
		radio_list_vec(label, "w-full flex-row flex-wrap gap-3", options),
	)
}

#[inline(never)]
fn labelled_choices_vec(label: &str, options: Vec<calm_forms::Choice>) -> Element {
	labelled(label, calm_forms::choice_group(label, options))
}

#[inline]
pub(crate) fn labelled_choices(
	label: &str,
	options: impl IntoIterator<Item = calm_forms::Choice>,
) -> Element {
	labelled_choices_vec(label, options.into_iter().collect())
}

#[inline(never)]
pub(crate) fn saved_item_row(
	title: &str,
	detail: &str,
	wrap: bool,
	spoken: bool,
	actions: Vec<Element>,
) -> Element {
	let class = if wrap {
		"relative flex-row flex-wrap items-center gap-3 py-2"
	} else {
		"relative flex-row items-center gap-3 py-2"
	};
	let row = View()
		.role(Role::ListItem)
		.class(class)
		.child(calm::row_rule(Rule::Light))
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(Text(title).class("text-base"))
				.child(hint(detail)),
		)
		.children(actions);
	if spoken { calm::spoken(row, format!("{title}: {detail}")) } else { row }
}

#[inline(never)]
pub(crate) fn titled_list(
	test_id: Option<&str>,
	heading: &str,
	aria_label: &str,
	lead_hint: Option<&str>,
	rows: Vec<Element>,
	trail_hint: Option<&str>,
) -> Element {
	let view = match test_id {
		Some(id) => View().class("gap-1").test_id(id),
		None => View().class("gap-1"),
	};
	view.child(calm::section_heading(heading))
		.children(lead_hint.map(hint))
		.child(View().role(Role::List).aria_label(aria_label).children(rows))
		.children(trail_hint.map(hint))
}

#[inline(never)]
pub(crate) fn figure_rows(heading: Option<&str>, rows: Vec<(&str, String)>) -> Element {
	View()
		.class("gap-0")
		.children(heading.map(calm::section_heading))
		.children(rows.into_iter().map(|(label, value)| calm::data_row(label, None, &value)))
}

#[inline(never)]
pub(crate) fn chart_section(heading: &str, chart: Element) -> Element {
	View().class("gap-2").child(calm::section_heading(heading)).child(chart)
}

#[inline(never)]
pub(crate) fn body_lines(lines: Vec<String>) -> Vec<Element> {
	lines.into_iter().map(|line| Text(line).class("text-base")).collect()
}

#[inline(never)]
pub(crate) fn external_link(title: String, url: String) -> Element {
	calm::forward_action(title)
		.role(Role::Link)
		.class("self-start")
		.on_press(move || open_external(url.clone()))
}

#[inline(never)]
pub(crate) fn source_links(
	heading: &str,
	rows: &[SourceView],
	secondary_note: Option<&str>,
) -> Option<Element> {
	(!rows.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading(heading))
			.children(rows.iter().map(|row| {
				let title = match secondary_note {
					Some(note) if row.grade == "secondary" => format!("{} ({note})", row.title),
					_ => row.title.clone(),
				};
				external_link(title, row.url.clone())
			}))
	})
}

#[inline(never)]
pub(crate) fn footer(
	assumptions: &[String],
	sources: &[SourceView],
	signposts: &[SourceView],
	secondary_note: Option<&str>,
	guidance: &str,
) -> Element {
	View()
		.class("gap-4")
		.children(source_links("Free, impartial help", signposts, secondary_note))
		.child(
			View()
				.class("gap-1")
				.child(calm::section_heading("How this was worked out"))
				.children(assumptions.iter().map(|line| hint(line))),
		)
		.children(source_links("Sources", sources, secondary_note))
		.child(hint(guidance))
}

/// The number a question of `kind` asks for, which takes a minus where
/// `percent` does.
pub(crate) fn number_kind(kind: &str, currency: &str, percent: Sign) -> Option<Kind> {
	Some(match kind {
		"money" => Kind::money(currency, Sign::Unsigned),
		"percent" => Kind::percent(percent),
		_ => Kind::count(),
	})
}

/// A rate in basis points as a percentage, to the hundredth where it has
/// one: 619 is "6.19%", 620 "6.2%" and 600 "6%", so the rate shown is the
/// rate the figures beside it were worked out with.
pub(crate) fn percent_text(bps: i64) -> String {
	let sign = if bps < 0 { "-" } else { "" };
	let (whole, rest) = (bps.unsigned_abs() / 100, bps.unsigned_abs() % 100);
	let fraction = format!("{rest:02}");
	let fraction = fraction.trim_end_matches('0');
	if fraction.is_empty() {
		format!("{sign}{whole}%")
	} else {
		format!("{sign}{whole}.{fraction}%")
	}
}

fn count_unit(count: i32, one: &str) -> String {
	if count == 1 { format!("1 {one}") } else { format!("{count} {one}s") }
}

pub(crate) fn months_words(months: i32) -> String {
	match (months / 12, months % 12) {
		(0, rest) => count_unit(rest, "month"),
		(years, 0) => count_unit(years, "year"),
		(years, rest) => format!("{} {}", count_unit(years, "year"), count_unit(rest, "month")),
	}
}

pub(crate) fn months_words_approx(months: i32) -> String {
	match (months / 12, months % 12) {
		(years, rest) if years >= 5 && rest > 0 => {
			count_unit(years + i32::from(rest >= 6), "year")
		}
		_ => months_words(months),
	}
}

pub(crate) fn year_label(year: i32, step: i32, zero_as_now: bool) -> String {
	if zero_as_now && year == 0 {
		"Now".to_owned()
	} else if year % step == 0 {
		format!("{year}y")
	} else {
		String::new()
	}
}

pub(crate) fn sentence_case(text: &str) -> String {
	let mut chars = text.chars();
	match chars.next() {
		Some(first) => first.to_uppercase().chain(chars).collect(),
		None => String::new(),
	}
}

/// An amount as typed: `2500` or `2500.50`, with no symbol or separators.
pub(crate) fn plain_amount(minor: i64, decimals: u8) -> String {
	let scale = 10_i64.pow(u32::from(decimals));
	if decimals == 0 || minor % scale == 0 {
		(minor / scale).to_string()
	} else {
		format!("{}.{:0width$}", minor / scale, (minor % scale).abs(), width = usize::from(decimals))
	}
}

/// Basis points parsed from `"10"`, `"10.5%"`, or `"-20"`.
pub(crate) fn parse_percent(text: &str) -> Option<i64> {
	number_field::amount(text.trim().trim_end_matches('%'), 2, true)
}

pub(crate) fn optional_money_example(
	text: &str,
	decimals: u8,
	label: &str,
	example: &str,
) -> Result<Option<i64>, String> {
	let text = text.trim();
	if text.is_empty() {
		return Ok(None);
	}
	number_field::amount(text, decimals, false)
		.filter(|v| *v >= 0)
		.map(Some)
		.ok_or_else(|| format!("{label} needs an amount, such as {example}."))
}

pub(crate) fn optional_money(text: &str, decimals: u8, label: &str) -> Result<Option<i64>, String> {
	optional_money_example(text, decimals, label, "250000")
}

pub(crate) fn required_money(text: &str, decimals: u8, label: &str) -> Result<i64, String> {
	optional_money(text, decimals, label)?
		.ok_or_else(|| format!("Enter the {}.", label.to_lowercase()))
}

pub(crate) fn optional_rate(text: &str, label: &str) -> Result<Option<i32>, String> {
	if text.trim().is_empty() {
		return Ok(None);
	}
	number_field::amount(text.trim_end_matches('%'), 2, false)
		.filter(|bps| *bps <= 5_000)
		.map(|bps| Some(bps as i32))
		.ok_or_else(|| format!("{label} needs a percentage, such as 4.5."))
}

pub(crate) fn parse_whole_i32(
	text: &str,
	range: RangeInclusive<i32>,
	problem: &str,
) -> Result<i32, String> {
	number_field::whole(text)
		.and_then(|value| i32::try_from(value).ok())
		.filter(|value| range.contains(value))
		.ok_or_else(|| problem.to_owned())
}

#[cfg(test)]
mod tests {

	use super::*;

	#[test]
	fn static_tone_classes_match_theme_tokens() {
		assert_eq!(TEXT_INK_2, crate::theme::TEXT_INK_2);
		assert_eq!(TEXT_FUNDED_PEN, crate::theme::TEXT_FUNDED_PEN);
		assert_eq!(TEXT_OVERSPENT_PEN, crate::theme::TEXT_OVERSPENT_PEN);
	}
}
