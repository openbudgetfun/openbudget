//! The app's own amount keypad for phones.
//!
//! A phone's system keyboard covers half the screen, offers letters the
//! amount cannot take and hides the sheet's pinned action. Below the table
//! width every amount is typed on this keypad instead: it sits in the sheet,
//! takes only what the currency allows and, in a sheet, stays in view after
//! the amount is entered, so the figure and the action that uses it are both
//! on screen. Where the keypad shares the screen with other fields, a Done key
//! puts it away. A hardware keyboard still types into the focused figure.
//!
//! A number field's keypad also has the four signs of a sum, down the right
//! edge as on a calculator. [`super::number_field`] works the sum out.

use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;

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

/// The signs of a sum, from the top of the keypad's right edge down, in the
/// order a calculator has them.
const OPERATORS: [&str; 4] = ["÷", "×", "−", "+"];

/// The longest figure the keypad builds, sign and point included.
const MAX_LEN: usize = 20;

/// The longest sum the keypad builds.
const MAX_SUM: usize = 40;

/// The most decimal places a factor takes, such as the `1.175` that adds a
/// 17.5% tax: it may be finer than the currency.
const FACTOR_PLACES: usize = 6;

fn is_operator(ch: char) -> bool {
	matches!(ch, '+' | '−' | '×' | '÷')
}

/// The figure `amount` ends with, which the next key extends: all of a plain
/// amount, or what follows the last sign of a sum.
fn last_figure(amount: &str) -> &str {
	amount.rsplit(is_operator).next().unwrap_or(amount)
}

/// How many decimal places the figure `amount` ends with may have.
fn places(amount: &str, decimals: u8) -> usize {
	let joined_by = amount.chars().rev().find(|ch| is_operator(*ch));
	if matches!(joined_by, Some('×' | '÷')) {
		FACTOR_PLACES.max(usize::from(decimals))
	} else {
		usize::from(decimals)
	}
}

/// `amount` after pressing `key`, for a currency with `decimals` minor
/// digits. Digits append within the currency's precision, or a factor's, the
/// point appears once in each figure and only where it can have decimals,
/// `Backspace` removes the last character and `Minus` toggles a leading
/// minus sign. A sign joins two figures, and one pressed after another
/// replaces it.
pub(crate) fn press(amount: &str, key: &str, decimals: u8) -> String {
	let mut next = amount.to_owned();
	let figure = last_figure(amount);
	let places = places(amount, decimals);
	let room = figure.chars().count() < MAX_LEN && amount.chars().count() < MAX_SUM;
	match key {
		"Backspace" => {
			next.pop();
		}
		"Minus" => {
			next = match amount.strip_prefix('-') {
				Some(unsigned) => unsigned.to_owned(),
				None => format!("-{}", amount.trim_start_matches(is_operator)),
			};
		}
		"+" | "−" | "×" | "÷" => {
			let sum = amount
				.trim_end_matches('.')
				.trim_end_matches(|ch| is_operator(ch) || ch == '-');
			if sum.chars().count() + 1 < MAX_SUM {
				// A minus with nothing before it is the figure's own sign.
				let sign = if sum.is_empty() && key == "−" { "-" } else { key };
				next = format!("{sum}{sign}");
			}
		}
		"." if places > 0 && !figure.contains('.') && room => {
			if figure.trim_start_matches('-').is_empty() {
				next.push('0');
			}
			next.push('.');
		}
		digit
			if digit.len() == 1
				&& digit.chars().all(|c| c.is_ascii_digit())
				&& room && figure
				.split_once('.')
				.is_none_or(|(_, fraction)| fraction.len() < places) =>
		{
			// A leading zero gives way to the first digit typed after it.
			if figure.trim_start_matches('-') == "0" {
				next.pop();
			}
			next.push_str(digit);
		}
		_ => {}
	}
	next
}

/// Maps a hardware key to the keypad key it stands for, with the signs of a
/// sum where the keypad has them.
pub(crate) fn typed(key: &str, operators: bool) -> Option<&'static str> {
	let sign = || {
		Some(match key {
			"+" => "+",
			"-" | "−" => "−",
			"*" | "×" => "×",
			"/" | "÷" => "÷",
			_ => return None,
		})
	};
	KEYS.iter()
		.copied()
		.find(|candidate| *candidate == key)
		.or_else(|| (key == ",").then_some("."))
		.or_else(|| operators.then(sign).flatten())
}

/// A figure or sum as the keypad shows it: the currency's symbol before the
/// first figure, and room around each sign that joins two, where a long sum
/// can wrap.
pub(crate) fn written(symbol: &str, text: &str) -> String {
	let mut chars = text.chars();
	let (leading, rest) = match chars.next() {
		Some('-') => ("−", chars.as_str()),
		Some('+') => ("+", chars.as_str()),
		// Twice or half of what was there: the figure after is not money.
		Some('×') => return format!("×{}", spaced(chars.as_str())),
		Some('÷') => return format!("÷{}", spaced(chars.as_str())),
		_ => ("", text),
	};
	format!("{leading}{symbol}{}", spaced(rest))
}

fn spaced(sum: &str) -> String {
	let mut out = String::with_capacity(sum.len() + 8);
	for ch in sum.chars() {
		if is_operator(ch) {
			out.push(' ');
			out.push(ch);
			out.push(' ');
		} else {
			out.push(ch);
		}
	}
	out.trim_end().to_owned()
}

/// The figure's type size: large while it fits one line beside its sign
/// control on the narrowest phone, then smaller, then wrapped.
fn figure_size(shown: &str) -> &'static str {
	match shown.chars().count() {
		0..=13 => "text-2xl leading-7",
		14..=17 => "text-xl leading-7",
		_ => "text-base leading-6",
	}
}

/// What the keypad's Done key runs: typically putting the keypad away.
pub(crate) type Done = Box<dyn Fn() + Send + Sync>;

pub(crate) type OnKey = std::sync::Arc<dyn Fn(&'static str) + Send + Sync>;

/// The keypad grid. `on_key` receives `"0"`–`"9"`, `"."` or `"Backspace"`.
/// or a sign of a sum. With `done`, a tall Done key runs down the right edge,
/// as a calculator's equals key does, so the keypad can be put away once the
/// amount is in. Its signs and Done are as narrow as a finger allows, so the
/// digits keep their room.
#[inline]
pub(crate) fn keypad(
	test_id: &str,
	text: &str,
	decimals: u8,
	on_key: impl Fn(&'static str) + Clone + Send + Sync + 'static,
	done: Option<Done>,
) -> Element {
	let done = done.map(|done| done_key(done).class("w-11 shrink-0"));
	let on_key: OnKey = std::sync::Arc::new(on_key);
	View()
		.test_id(test_id)
		.class("flex-row gap-1")
		.child(keys(places(text, decimals) > 0, "w-11 shrink-0", &on_key).class("flex-1"))
		.children(done)
}

/// The keys in rows of three, each with a sign of a sum at its end where the
/// keypad has them.
#[inline(never)]
fn keys(point: bool, sign_width: &str, on_key: &OnKey) -> Element {
	let mut keys = KEYS.into_iter();
	View()
		.class("min-w-0 gap-1")
		.children(OPERATORS.into_iter().map(|operator| {
			View()
				.class("flex-row gap-1")
				.children(keys.by_ref().take(3).map(|key| {
					let on_key = on_key.clone();
					let label = match key {
						"." => "Decimal point",
						"Backspace" => "Delete last digit",
						digit => digit,
					};
					let enabled = key != "." || point;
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
				.child({
					let on_key = on_key.clone();
					Pressable(match operator {
						"÷" => En.keypad_divide(),
						"×" => En.keypad_times(),
						"−" => En.keypad_minus(),
						_ => En.keypad_plus(),
					})
					.tab_index(-1)
					.class("min-h-11 items-center justify-center rounded-lg")
					.class(sign_width)
					.class(crate::theme::BG_SELECT)
					.child(
						Text(operator)
							.class(FIGURES)
							.class("text-2xl leading-7")
							.class(crate::theme::TEXT_BALLPOINT),
					)
					.on_press(move || on_key(operator))
				})
		}))
}

/// The key that puts the keypad away. It stays in the Tab order, unlike the
/// others: a keyboard puts the keypad away with it, and a sheet's Tab, which
/// wraps after its last control, needs a last control it can reach.
fn done_key(done: Done) -> Element {
	Pressable("Done")
		.aria_description("Puts the keypad away.".to_owned())
		.test_id("keypad-done")
		.class("min-h-11 items-center justify-center rounded-lg")
		.class(crate::theme::BG_SELECT)
		.child(
			Text("Done")
				.class("text-sm leading-6 font-bold")
				.class(crate::theme::TEXT_BALLPOINT),
		)
		.on_press(done)
}

/// A number typed on the app keypad: the figure or sum as it stands, a sign
/// control where the number may be negative, what the sum comes to, and the
/// keypad below. [`super::number_field::NumberField::pad`] draws it.
pub(crate) struct AmountPad<'a> {
	/// The accessible name of the figure, such as "Move amount".
	pub(crate) label: &'a str,
	/// Written before the figure, such as "£".
	pub(crate) symbol: &'a str,
	pub(crate) decimals: u8,
	/// The number or sum as typed, without symbol or grouping.
	pub(crate) text: &'a str,
	/// Whether the number may be negative, as a statement balance may, and
	/// if so whether it is.
	pub(crate) negative: Option<bool>,
	/// The figure's id, for a sheet's initial focus.
	pub(crate) id: Option<&'a str>,
	pub(crate) focus: Option<FocusRequest>,
	/// What the sum comes to, in one line.
	pub(crate) result: Option<Element>,
	/// Why the sum cannot be worked out.
	pub(crate) problem: Option<Element>,
}

impl AmountPad<'_> {
	/// Draws the pad. `on_key` receives each key, including `"Minus"` for
	/// the sign control; apply it with [`press`]. `on_submit` runs on Enter
	/// in the figure, as Enter in a text field would. With `done`, a Done key
	/// beside the figure runs it, for a number typed in place, where
	/// finishing the figure is what commits it. There it takes no room from
	/// the digits and adds no row to a screen the keypad already half fills.
	#[inline(never)]
	pub(crate) fn draw(
		self,
		on_key: OnKey,
		on_submit: Box<dyn Fn() + Send + Sync>,
		done: Option<Done>,
	) -> Element {
		let empty = self.text.is_empty();
		let shown = if empty {
			format!("{}0", self.symbol)
		} else {
			written(self.symbol, self.text)
		};
		let typing = on_key.clone();
		// The underline is a fill, as every rule is: native hosts drop a
		// one-sided border.
		let mut figure = Pressable(format!("{} {shown}", self.label))
			.role(Role::TextBox)
			.class("relative min-h-12 min-w-0 flex-1 justify-center px-1")
			.child(
				Text(shown.clone())
					.test_id("keypad-figure")
					.class(FIGURES)
					.class(figure_size(&shown))
					.class(tone_class("text", if empty { INK_3 } else { INK })),
			)
			// The result has its line inside the figure's own height, also
			// while there is none: the keypad takes no more of a phone's
			// screen for it, and the keys hold still under a thumb.
			.child(View().class("h-4").children(self.result))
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
				match typed(&key.key, true) {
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
		let sign = self.negative.map(|negative| {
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
		let point = places(self.text, self.decimals) > 0;
		View()
			.class("gap-3")
			.child(
				View()
					.class("flex-row items-end gap-2")
					.child(figure)
					.children(sign)
					.children(done.map(|done| done_key(done).class("shrink-0 px-3"))),
			)
			.children(self.problem)
			.child(keys(point, "flex-1", &on_key).test_id("amount-keypad"))
	}
}

#[cfg(test)]
mod tests {
	use super::press;
	use super::typed;
	use super::written;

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
	fn keys_build_a_sum_one_figure_at_a_time() {
		assert_eq!(
			keys(&["1", "0", "0", ".", "5", "+", "2", "0", ".", "2", "5", "9"], 2),
			"100.5+20.25"
		);
		assert_eq!(keys(&["8", "+", ".", "5"], 2), "8+0.5");
		assert_eq!(keys(&["8", "+", "0", "7"], 2), "8+7");
		// The last of two signs in a row wins, and a bare point goes.
		assert_eq!(keys(&["5", "+", "×"], 2), "5×");
		assert_eq!(keys(&["5", "×", "−", "2"], 2), "5−2");
		assert_eq!(keys(&["5", ".", "+"], 2), "5+");
		// Backspace takes a sign as it takes a digit.
		assert_eq!(keys(&["5", "×", "2", "Backspace"], 2), "5×");
		assert_eq!(keys(&["5", "×", "2", "Backspace", "Backspace"], 2), "5");
		assert_eq!(keys(&["5", "×", "Backspace", "6"], 2), "56");
	}

	#[test]
	fn a_sum_may_start_with_a_sign() {
		assert_eq!(keys(&["+", "5"], 2), "+5");
		assert_eq!(keys(&["−", "5"], 2), "-5");
		assert_eq!(keys(&["−", "+", "5"], 2), "+5");
		assert_eq!(keys(&["+", "−", "5"], 2), "-5");
		assert_eq!(keys(&["+", "5", "Minus"], 2), "-5");
		assert_eq!(keys(&["Minus", "5", "−", "2"], 2), "-5−2");
	}

	#[test]
	fn a_factor_may_be_finer_than_the_currency() {
		assert_eq!(keys(&["9", "×", "1", ".", "1", "7", "5"], 2), "9×1.175");
		assert_eq!(keys(&["9", "×", "1", ".", "0", "8"], 0), "9×1.08");
		assert_eq!(keys(&["9", "+", "1", ".", "1", "7", "5"], 2), "9+1.17");
		assert_eq!(keys(&["9", "+", "1", ".", "5"], 0), "9+15");
	}

	#[test]
	fn a_sum_stops_growing_before_it_outgrows_the_figure() {
		let long = keys(&["9", "9", "9", "9", "9", "9", "9", "9", "9", "+"].repeat(8), 2);
		assert!(long.chars().count() <= super::MAX_SUM, "{long}");
	}

	#[test]
	fn a_sum_reads_with_room_around_its_signs() {
		assert_eq!(written("£", "12.5"), "£12.5");
		assert_eq!(written("£", "-12.5"), "−£12.5");
		assert_eq!(written("£", "100+20×2"), "£100 + 20 × 2");
		assert_eq!(written("£", "100+"), "£100 +");
		assert_eq!(written("£", "-5−2"), "−£5 − 2");
		assert_eq!(written("£", "+50"), "+£50");
		assert_eq!(written("£", "×2"), "×2");
	}

	#[test]
	fn a_hardware_keyboard_types_the_same_keys() {
		assert_eq!(typed("7", false), Some("7"));
		assert_eq!(typed(",", false), Some("."));
		assert_eq!(typed("-", false), None);
		assert_eq!(typed("+", false), None);
		for (key, stands_for) in [("-", "−"), ("+", "+"), ("*", "×"), ("/", "÷"), ("÷", "÷")] {
			assert_eq!(typed(key, true), Some(stands_for), "{key}");
		}
		assert_eq!(typed("a", true), None);
	}
}
