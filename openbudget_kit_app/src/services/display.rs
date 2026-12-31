//! Presentation preferences belong to this installation, across sign-ins.
//! Restore before opening authenticated routes, including the extension.
use std::cell::Cell;

use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::DisplayStyle;
use serde_json::Value;
use serde_json::json;

use crate::components::calm;
use crate::components::calm_forms;
use crate::remember_keyed;

mod notes;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct Preferences {
	pub money: DisplayStyle,
	appearance: Option<leptoskit::appearance::Appearance>,
	pub contrast: bool,
	pub bars: bool,
	date: usize,
	unread_notes: bool,
	failed: bool,
}

fn release() -> &'static str {
	#[cfg(test)]
	if let Some((version, _)) = TEST_NOTES.get() {
		return version;
	}
	crate::VERSION
}

#[cfg(test)]
thread_local! {static TEST_NOTES:Cell<Option<(&'static str,Option<&'static str>)>>=const {Cell::new(None)};}
#[cfg(target_arch = "wasm32")]
const KEY: &str = "openbudget.display";

thread_local! {
	static CURRENT: Cell<Preferences> = Default::default();
	static REVISION: Cell<Option<RwSignal<u32>>> = const { Cell::new(None) };
	static WRITING: Cell<bool> = const {Cell::new(false)};
}

impl Preferences {
	#[cfg(any(
		test,
		all(target_arch = "wasm32", any(feature = "web", feature = "native"))
	))]
	fn decode(data: &Value) -> Self {
		let seen = data["seen"].as_str();
		Self {
			appearance: data["appearance"].as_str().and_then(|s| s.parse().ok()),
			money: DisplayStyle {
				hidden: data["hidden"] == true,
				european: data["european"] == true,
				suffix: data["suffix"] == true,
			},
			contrast: data["contrast"] == true,
			bars: data["bars"] == true,
			date: data["date"]
				.as_u64()
				.filter(|n| *n <= 3)
				.unwrap_or_default() as usize,
			unread_notes: seen.is_some_and(|v| v != release()) && notes::current().is_some(),
			failed: false,
		}
	}

	fn encode(self) -> Value {
		json!({
			"hidden": self.money.hidden,
			"european": self.money.european,
			"suffix": self.money.suffix,
			"bars": self.bars,
			"contrast": self.contrast,
			"date": self.date,
			"appearance":self.appearance.map(|a|a.as_str()),
			"seen": if self.unread_notes { "" } else { release() }
		})
	}
}

pub(crate) fn get() -> Preferences {
	CURRENT.get()
}

fn apply(value: Preferences) {
	CURRENT.set(value);
	openbudget_money::set_display_style(value.money);
	if let Some(revision) = REVISION.get() {
		let _ = revision.try_update(|n| *n = n.wrapping_add(1));
	}
}

fn edit(change: impl FnOnce(&mut Preferences)) {
	let mut value = get();
	change(&mut value);
	value.failed = false;
	apply(value);
	if !WRITING.replace(true) {
		super::tasks::spawn(async {
			loop {
				let data = get().encode();
				let success = save(&data).await;
				if get().encode() == data {
					WRITING.set(false);
					if !success {
						apply(Preferences {
							failed: true,
							..get()
						});
					}
					break;
				}
			}
		});
	}
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) async fn restore() {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	let stored = super::appearance::storage("getItem").and_then(|(s, f)| {
		let raw = f.call1(&s, &KEY.into()).ok()?;
		if raw.is_null() {
			Some(Value::Null)
		} else {
			serde_json::from_str::<Value>(&raw.as_string()?).ok()
		}
	});
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	let stored = async {
		let store = leptoskit_plugin_store::guest::Store::new().ok()?;
		store.load().await.ok()?;
		Some(store.get(KEY).await.ok()?.unwrap_or_default())
	}
	.await;
	#[cfg(not(target_arch = "wasm32"))]
	let stored = Some(TEST_STORE.with(|s| s.borrow().clone().unwrap_or_default()));
	// Never overwrite a previous privacy choice on a failed read.
	let Some(data) = stored else {
		let mut prefs = Preferences {
			failed: true,
			..Default::default()
		};
		prefs.money.hidden = true;
		apply(prefs);
		return;
	};
	let value = Preferences::decode(&data);
	if let Some(theme) = value.appearance {
		leptoskit::appearance::set(theme);
	}
	apply(value);
	if !value.unread_notes && data["seen"] != release() && !save(&value.encode()).await {
		apply(Preferences {
			failed: true,
			..value
		});
	}
}

#[cfg(test)]
thread_local! {static TEST_STORE:std::cell::RefCell<Option<Value>>=const {std::cell::RefCell::new(None)};}

async fn save(data: &Value) -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	return super::appearance::storage("setItem")
		.is_some_and(|(s, f)| f.call2(&s, &KEY.into(), &data.to_string().into()).is_ok());
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	{
		use leptoskit_plugin_store::Change;
		use leptoskit_plugin_store::Save;
		let Ok(store) = leptoskit_plugin_store::guest::Store::new() else {
			return false;
		};
		return store
			.apply(&[Change::Set(KEY.into(), data.clone())], Save::Commit)
			.await
			.is_ok();
	}
	#[cfg(test)]
	TEST_STORE.with(|s| s.replace(Some(data.clone())));
	#[cfg(not(target_arch = "wasm32"))]
	{
		let _ = data;
		true
	}
}

pub(crate) fn date(day: chrono::NaiveDate) -> Option<String> {
	let pattern = match get().date {
		1 => "%m/%d/%Y",
		2 => "%d/%m/%Y",
		3 => "%Y-%m-%d",
		_ => return None,
	};
	Some(day.format(pattern).to_string())
}

pub(crate) fn watch() {
	let revision = remember_keyed(&"display", || 0u32);
	REVISION.set(Some(revision));
	revision.get();
}

pub(crate) fn toggle() -> Element {
	let label = if get().money.hidden {
		En.prefs_show()
	} else {
		En.prefs_hide()
	};
	calm::action(label).on_press(|| edit(|p| p.money.hidden = !p.money.hidden))
}

fn choices(
	title: &str,
	labels: &[&str],
	current: usize,
	change: fn(&mut Preferences, usize),
) -> Element {
	View()
		.class("gap-1")
		.child(Text(title.to_owned()))
		.child(calm_forms::choice_group(
			title,
			labels.iter().enumerate().map(|(i, label)| {
				calm_forms::choice(label, i == current).on_press(move || edit(|p| change(p, i)))
			}),
		))
}

pub(crate) fn options(notes: RwSignal<bool>) -> Element {
	let p = get();
	let mut whats_new = calm::action(En.whats_new_title());
	if p.unread_notes {
		whats_new = whats_new
			.aria_label(notes::title())
			.class("self-start flex-row items-center gap-2")
			.child(
				View()
					.aria_hidden(true)
					.class("rounded-[1rem] px-2 py-0.5")
					.class(crate::theme::BG_SELECT)
					.child(
						Text(release())
							.class("text-sm font-semibold")
							.class(crate::theme::TEXT_BALLPOINT),
					),
			);
	}
	View()
		.class("gap-3")
		.child(calm::section_heading(En.prefs_display()))
		.child(Text(En.prefs_device()))
		.children(p.failed.then(|| Alert(En.prefs_storage())))
		.child(choices(
			En.prefs_style(),
			&[En.prefs_normal(), En.prefs_contrast()],
			p.contrast as usize,
			|p, i| p.contrast = i == 1,
		))
		.child(calm::section_heading(En.prefs_privacy()))
		.child(
			View()
				.class("flex-row items-center")
				.child(Text(En.prefs_hide()))
				.child(calm_forms::check(En.prefs_hide(), p.money.hidden, |b| {
					edit(|p| p.money.hidden = b)
				})),
		)
		.child(
			View()
				.class("flex-row items-center")
				.child(Text(En.prefs_bars()))
				.child(calm_forms::check(En.prefs_bars(), p.bars, |b| {
					edit(|p| p.bars = b)
				})),
		)
		.child(choices(
			En.prefs_numbers(),
			&[En.prefs_standard(), En.prefs_european()],
			p.money.european as usize,
			|p, i| p.money.european = i == 1,
		))
		.child(choices(
			En.prefs_date(),
			&[
				En.prefs_default_date(),
				En.prefs_mdy(),
				En.prefs_dmy(),
				En.prefs_ymd(),
			],
			p.date,
			|p, i| p.date = i,
		))
		.child(choices(
			En.prefs_placement(),
			&[En.prefs_before(), En.prefs_after()],
			p.money.suffix as usize,
			|p, i| p.money.suffix = i == 1,
		))
		.child(Text(format!("{} {}", En.prefs_version(), release())))
		.child(whats_new.on_press(move || {
			notes.set(true);
			if get().unread_notes {
				edit(|p| p.unread_notes = false);
			}
		}))
}

pub(crate) fn sheet(notes: RwSignal<bool>) -> Element {
	use crate::components::ledger_layout;
	let close = move || notes.set(false);
	ledger_layout::sheet(
		&notes::title(),
		"notes-sheet",
		ledger_layout::Form::Fit,
		ledger_layout::Parts::new(ledger_layout::pane(notes::content()))
			.header(notes::header(close))
			.footer(calm::action(En.whats_new_done()).on_press(close)),
		close,
	)
}

#[cfg(test)]
mod tests;

/// Server-authored explanations can contain formatted amounts even when
/// the local formatter has masked every structured field.
fn contains_money(text: &str) -> bool {
	!money_spans(text).is_empty()
}

/// Where a currency mark meets a number, as byte ranges covering the mark,
/// any sign and the number: `£800.00`, `USD -123.45`, `1.234,56 €`. A bare
/// count (`3 uncategorized`) or date (`2026-01-02`) names no currency.
fn money_spans(text: &str) -> Vec<(usize, usize)> {
	let bytes = text.as_bytes();
	let mut spans: Vec<(usize, usize)> = Vec::new();
	let mut at = 0;
	while at < bytes.len() {
		if !bytes[at].is_ascii_digit() {
			at += 1;
			continue;
		}
		// One number: digits joined by grouping and decimal marks.
		let start = at;
		let mut end = at;
		while end < bytes.len() {
			if bytes[end].is_ascii_digit() {
				end += 1;
				continue;
			}
			let rest = &text[end..];
			let joiner = [",", ".", "'", " ", "\u{a0}", "\u{202f}"]
				.into_iter()
				.find(|joiner| rest.starts_with(joiner));
			match joiner {
				Some(joiner)
					if rest[joiner.len()..].starts_with(|c: char| c.is_ascii_digit()) =>
				{
					end += joiner.len();
				}
				_ => break,
			}
		}
		at = end;
		let before = &text[..start];
		let left = before.trim_end_matches([' ', '\u{a0}', '-', '−']);
		let after = &text[end..];
		let right = after.trim_start_matches([' ', '\u{a0}']);
		let mut span = None;
		for currency in openbudget_money::CURRENCIES {
			for mark in [currency.code, currency.symbol.trim()] {
				if mark.is_empty() {
					continue;
				}
				if left.ends_with(mark) {
					let from = left.len() - mark.len();
					let (low, high) = span.unwrap_or((from, end));
					span = Some((low.min(from), high));
				} else if right.starts_with(mark) {
					let to = text.len() - right.len() + mark.len();
					let (low, high) = span.unwrap_or((start, to));
					span = Some((low, high.max(to)));
				}
			}
		}
		if let Some(span) = span {
			match spans.last_mut() {
				Some(last) if last.1 >= span.0 => last.1 = last.1.max(span.1),
				_ => spans.push(span),
			}
		}
	}
	spans
}

/// `text` with each amount in it replaced, so the words around it stay
/// readable: "10 trips at •••• each."
fn mask_money(text: &str) -> Option<String> {
	let spans = money_spans(text);
	if spans.is_empty() {
		return None;
	}
	let mut masked = String::with_capacity(text.len());
	let mut from = 0;
	for (start, end) in spans {
		masked.push_str(&text[from..start]);
		masked.push_str("••••");
		from = end;
	}
	masked.push_str(&text[from..]);
	Some(masked)
}

fn redact(value: &mut Option<String>) {
	if let Some(masked) = value.as_deref().and_then(mask_money) {
		*value = Some(masked);
	}
}

#[cfg(test)]
pub(crate) fn hide_amounts_for_test(hidden: bool) {
	apply(Preferences {
		money: openbudget_money::DisplayStyle {
			hidden,
			..get().money
		},
		..get()
	});
}

/// While amounts are hidden, an original (a receipt, a scan, an invoice
/// PDF) would show its figures outside the app's masking, so the controls
/// that open one wait and say why.
pub(crate) fn originals_withheld() -> Option<&'static str> {
	get().money.hidden.then(|| En.prefs_originals())
}

/// An editable decimal is intentionally unformatted. Keep the draft in
/// memory but never send its value to a native control while hidden.
pub(crate) fn mask_amounts(element: &mut Element) {
	use leptoskit::native::Keyboard;
	let props = &mut element.props;
	redact(&mut props.text);
	redact(&mut props.accessibility_label);
	redact(&mut props.placeholder);
	if let Some(aria) = props.aria.as_mut() {
		redact(&mut aria.description);
		redact(&mut aria.value_text);
	}
	if props.value.is_some()
		&& (matches!(props.keyboard, Some(Keyboard::Number | Keyboard::Decimal))
			|| props.value.as_deref().is_some_and(contains_money))
	{
		props.value = Some("••••".into());
		props.enabled = Some(false);
		props.placeholder = None;
		if let Some(aria) = props.aria.as_mut() {
			aria.value_now = None;
			aria.value_text = None;
		}
	}
	for child in &mut element.children {
		mask_amounts(child);
	}
}

#[cfg(any(
	test,
	all(target_arch = "wasm32", feature = "native", not(feature = "web"))
))]
pub(super) fn remember_theme(theme: leptoskit::appearance::Appearance) {
	edit(|p| p.appearance = Some(theme));
}

/// Include presentation in the key so cached figures cannot outlive a change
/// to the privacy switch, even when the server snapshot stays the same.
#[track_caller]
pub(crate) fn memo(deps: impl std::hash::Hash, build: impl FnOnce() -> Element) -> Element {
	let p = get();
	Element::memo(
		(
			deps,
			p.money.hidden,
			p.money.european,
			p.money.suffix,
			p.date,
			p.bars,
			p.contrast,
		),
		build,
	)
}
