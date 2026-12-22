//! The app's own amount keypad for phones.
//!
//! A phone's system keyboard covers half the screen, offers letters the
//! amount cannot take and hides the sheet's pinned action. Below the table
//! width every amount is typed on this keypad instead: it sits in the sheet,
//! takes only what the currency allows and, in a sheet, stays in view after
//! the amount is entered, so the figure and the action that uses it are both
//! on screen. Where the keypad shares the screen with other fields, a Done key
//! puts it away. A hardware keyboard still types into the focused figure.

use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;

use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::theme::*;

/// The keys in reading order, three to a row.
const KEYS: [&str; 12] = [
	"1",
	"2",
	"3",
	"4",
	"5",
	"6",
	"7",
	"8",
	"9",
	".",
	"0",
	"Backspace",
];

/// The longest amount the keypad builds, sign and point included.
const MAX_LEN: usize = 20;

/// `amount` after pressing `key`, for a currency with `decimals` minor
/// digits. Digits append within the currency's precision, the point appears
/// once and only where the currency has minor units, `Backspace` removes the
/// last character and `Minus` toggles a leading minus sign.
pub(crate) fn press(amount: &str, key: &str, decimals: u8) -> String {
	let mut next = amount.to_owned();
	match key {
		"Backspace" => {
			next.pop();
		}
		"Minus" => {
			next = match amount.strip_prefix('-') {
				Some(unsigned) => unsigned.to_owned(),
				None => format!("-{amount}"),
			};
		}
		"." if decimals > 0 && !amount.contains('.') && amount.len() < MAX_LEN => {
			if amount.trim_start_matches('-').is_empty() {
				next.push('0');
			}
			next.push('.');
		}
		digit
			if digit.len() == 1
				&& digit.chars().all(|c| c.is_ascii_digit())
				&& amount.len() < MAX_LEN
				&& amount
					.split_once('.')
					.is_none_or(|(_, fraction)| fraction.len() < usize::from(decimals)) =>
		{
			// A leading zero gives way to the first digit typed after it.
			if next.trim_start_matches('-') == "0" {
				next.pop();
			}
			next.push_str(digit);
		}
		_ => {}
	}
	next
}

/// Maps a hardware key to the keypad key it stands for.
pub(crate) fn typed(key: &str, signed: bool) -> Option<&'static str> {
	KEYS.iter()
		.copied()
		.find(|candidate| *candidate == key)
		.or_else(|| (key == ",").then_some("."))
		.or_else(|| (signed && matches!(key, "-" | "−")).then_some("Minus"))
}

/// What the keypad's Done key runs: typically putting the keypad away.
pub(crate) type Done = Box<dyn Fn() + Send + Sync>;

type OnKey = std::sync::Arc<dyn Fn(&'static str) + Send + Sync>;

/// The keypad grid. `on_key` receives `"0"`–`"9"`, `"."` or `"Backspace"`.
/// With `done`, a tall Done key runs down the right edge, as a calculator's
/// equals key does, so the keypad can be put away once the amount is in.
#[inline]
pub(crate) fn keypad(
	test_id: &str,
	decimals: u8,
	on_key: impl Fn(&'static str) + Clone + Send + Sync + 'static,
	done: Option<Done>,
) -> Element {
	keypad_inner(test_id, decimals, std::sync::Arc::new(on_key), done)
}

#[inline(never)]
fn keypad_inner(test_id: &str, decimals: u8, on_key: OnKey, done: Option<Done>) -> Element {
	let mut keys = KEYS.into_iter();
	let digits = View()
		.class("min-w-0 flex-[3] gap-1")
		.children((0..4).map(|_| {
			View()
				.class("flex-row gap-1")
				.children(keys.by_ref().take(3).map(|key| {
					let on_key = on_key.clone();
					let label = match key {
						"." => "Decimal point",
						"Backspace" => "Delete last digit",
						digit => digit,
					};
					let enabled = key != "." || decimals > 0;
					Pressable(label)
						.unavailable(
							(!enabled).then_some("This currency has no amounts below one unit."),
						)
						.tab_index(-1)
						.class("min-h-11 flex-1 items-center justify-center rounded-lg")
						.class(crate::theme::BG_MIST_2)
						.child(match key {
							"Backspace" => Icon::Backspace.draw("size-6", INK_2),
							"." if !enabled => View(),
							key => Text(key).class(FIGURES).class("text-xl leading-7"),
						})
						.on_press(move || on_key(key))
				}))
		}));
	View()
		.test_id(test_id)
		.class("flex-row gap-1")
		.child(digits)
		.children(done.map(|done| {
			// Done stays in the Tab order, unlike the keys: a keyboard puts
			// the keypad away with it, and a sheet's Tab, which wraps after
			// its last control, needs a last control it can reach.
			Pressable("Done")
				.aria_description("Puts the keypad away.".to_owned())
				.test_id("keypad-done")
				.class("min-w-0 flex-1 items-center justify-center rounded-lg")
				.class(crate::theme::BG_SELECT)
				.child(
					Text("Done")
						.class("text-base leading-6 font-bold")
						.class(crate::theme::TEXT_BALLPOINT),
				)
				.on_press(done)
		}))
}

/// An amount typed on the app keypad: the figure as it stands, a sign
/// control where the amount may be negative, and the keypad below.
pub(crate) struct AmountPad<'a> {
	/// The accessible name of the figure, such as "Move amount".
	pub(crate) label: &'a str,
	pub(crate) currency_code: &'a str,
	/// The amount as typed, without symbol or grouping.
	pub(crate) text: &'a str,
	/// Whether the amount may be negative, as a statement balance may.
	pub(crate) signed: bool,
	/// The figure's id, for a sheet's initial focus.
	pub(crate) id: Option<&'a str>,
	pub(crate) focus: Option<FocusRequest>,
}

impl AmountPad<'_> {
	/// Draws the pad. `on_key` receives each key, including `"Minus"` for
	/// the sign control; apply it with [`press`]. `on_submit` runs on Enter
	/// in the figure, as Enter in a text field would.
	#[inline]
	pub(crate) fn render(
		self,
		on_key: impl Fn(&'static str) + Clone + Send + Sync + 'static,
		on_submit: impl Fn() + Send + Sync + 'static,
	) -> Element {
		self.draw_inner(std::sync::Arc::new(on_key), Box::new(on_submit), None)
	}

	/// As [`Self::render`], with the keypad's tall Done key running `done`:
	/// for an amount typed in place, where finishing the figure is what
	/// commits it, as leaving a spreadsheet cell does.
	#[inline]
	pub(crate) fn render_with_done(
		self,
		on_key: impl Fn(&'static str) + Clone + Send + Sync + 'static,
		on_submit: impl Fn() + Send + Sync + 'static,
		done: Done,
	) -> Element {
		self.draw_inner(std::sync::Arc::new(on_key), Box::new(on_submit), Some(done))
	}

	#[inline(never)]
	fn draw_inner(
		self,
		on_key: OnKey,
		on_submit: Box<dyn Fn() + Send + Sync>,
		done: Option<Done>,
	) -> Element {
		let decimals = openbudget_money::currency_decimals_for_code(self.currency_code);
		let symbol = openbudget_money::currency_symbol_for_code(self.currency_code);
		let empty = self.text.is_empty();
		if crate::services::display::get().money.hidden {
			return crate::services::display::toggle();
		}
		let shown = match self.text.strip_prefix('-') {
			Some(unsigned) => format!("−{symbol}{unsigned}"),
			None if empty => format!("{symbol}0"),
			None => format!("{symbol}{}", self.text),
		};
		let signed = self.signed;
		let typing = on_key.clone();
		// The underline is a fill, as every rule is: native hosts drop a
		// one-sided border.
		let mut figure = Pressable(format!("{} {shown}", self.label))
			.role(Role::TextBox)
			.class("relative min-h-12 min-w-0 flex-1 justify-center px-1")
			.child(
				Text(shown)
					.class(FIGURES)
					.class("text-2xl leading-8")
					.class(tone_class("text", if empty { INK_3 } else { INK })),
			)
			.child(
				View()
					.aria_hidden(true)
					.class("absolute bottom-0 left-0 h-0.5 w-full")
					.class(crate::theme::BG_BALLPOINT),
			)
			.on_key(move |key| {
				if key.meta || key.ctrl || key.alt {
					return EventOutcome::Unhandled;
				}
				if key.key == "Enter" {
					on_submit();
					return EventOutcome::Handled;
				}
				match typed(&key.key, signed) {
					Some(pressed) => {
						typing(pressed);
						EventOutcome::Handled
					}
					None => EventOutcome::Unhandled,
				}
			});
		if let Some(id) = self.id {
			figure = figure.id(id);
		}
		if let Some(focus) = self.focus {
			figure = figure.focus_on(focus);
		}
		let negative = self.text.starts_with('-');
		let sign = self.signed.then(|| {
			let on_key = on_key.clone();
			Pressable(if negative {
				"Make the amount positive"
			} else {
				"Make the amount negative"
			})
			.aria_pressed(negative)
			.class("min-h-11 min-w-11 items-center justify-center rounded-lg")
			.class(tone_class("bg", if negative { SELECT } else { MIST_2 }))
			.child(
				Icon::PlusMinus
					.draw("size-6", INK)
					.test_id("plan-button-icon"),
			)
			.on_press(move || on_key("Minus"))
		});
		View()
			.class("gap-3")
			.child(
				View()
					.class("flex-row items-end gap-2")
					.child(figure)
					.children(sign),
			)
			.child(keypad_inner("amount-keypad", decimals, on_key, done))
	}
}

#[cfg(test)]
mod tests {
	use super::press;
	use super::typed;

	fn keys(keys: &[&str], decimals: u8) -> String {
		keys.iter()
			.fold(String::new(), |amount, key| press(&amount, key, decimals))
	}

	#[test]
	fn keys_build_amounts_within_the_currency_precision() {
		assert_eq!(keys(&["1", "2", ".", "3", "4", "5"], 2), "12.34");
		assert_eq!(keys(&[".", "5"], 2), "0.5");
		assert_eq!(keys(&["0", "0", "7"], 2), "7");
		assert_eq!(keys(&["1", ".", ".", "2"], 2), "1.2");
		assert_eq!(keys(&["1", ".", "2"], 0), "12");
		assert_eq!(keys(&["1", "2", "Backspace"], 2), "1");
		assert_eq!(keys(&["Backspace"], 2), "");
		assert_eq!(keys(&["2", "Minus"], 2), "-2");
		assert_eq!(keys(&["2", "Minus", "Minus"], 2), "2");
		assert_eq!(keys(&["Minus", ".", "5"], 2), "-0.5");
		assert_eq!(keys(&["9"; 30], 2).len(), 20);
	}

	#[test]
	fn a_hardware_keyboard_types_the_same_keys() {
		assert_eq!(typed("7", false), Some("7"));
		assert_eq!(typed(",", false), Some("."));
		assert_eq!(typed("-", false), None);
		assert_eq!(typed("-", true), Some("Minus"));
		assert_eq!(typed("a", true), None);
	}
}
