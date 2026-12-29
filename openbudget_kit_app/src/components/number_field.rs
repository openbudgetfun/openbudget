//! The app's number field: money or a plain number, typed as a figure or as
//! a sum.
//!
//! A sum such as `1000+100` or `90*1.175` is worked out when the field loses
//! focus and when Enter is pressed, and its result replaces it. While it is
//! typed, what it comes to shows quietly beside it. A sum that cannot be
//! worked out stays as it was typed, with a short reason by the field, and
//! nothing is saved from it. The arithmetic is
//! [`openbudget_money::evaluate_input`]'s.
//!
//! In a window wide enough for tables the field is a text input with step
//! buttons at its end ([`NumberField::editor`]); below it, the app's own
//! keypad with the four signs ([`NumberField::pad`]).
//!
//! A screen keeps the typed text, as it does for any field, and gives this
//! one a way to read and write it. Not every host takes focus from a field
//! when a button is pressed, so whatever submits the text calls
//! [`NumberField::settle`] first, and reads it with [`NumberField::value`]
//! while it draws.

use std::hash::Hash;
use std::sync::Arc;

use leptoskit::native::EventOutcome;
use leptoskit::native::Keyboard;
use leptoskit::native::NativeEventSlot;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::Problem;
use openbudget_money::Sign;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::currency_symbol_for_code;
use openbudget_money::evaluate_input;
use openbudget_money::format_minor_units;
use openbudget_money::is_calculation;

use crate::components::amount_pad;
use crate::components::amount_pad::AmountPad;
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::components::sketch;
use crate::components::sketch::NumberLook;
use crate::navigation;
use crate::theme::*;

/// How many whole units Shift with an arrow key steps by.
const BIG_STEP: i64 = 10;

/// What a number field holds, in units of its last decimal place: pence for
/// pounds, or tenths for a percentage with one decimal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kind {
	decimals: u8,
	sign: Sign,
	/// The currency, for money.
	currency: Option<String>,
	/// Written after a plain number, such as `%`.
	suffix: &'static str,
}

impl Kind {
	/// Money in the currency `code`.
	pub(crate) fn money(code: &str, sign: Sign) -> Self {
		Self {
			decimals: currency_decimals_for_code(code),
			sign,
			currency: Some(code.to_owned()),
			suffix: "",
		}
	}

	/// A plain number with `decimals` decimal places and `suffix` after it:
	/// `0` and `""` for a whole count, `"%"` for a percentage.
	#[cfg_attr(
		not(test),
		expect(dead_code, reason = "counts and percentages move to this field next")
	)]
	pub(crate) fn number(decimals: u8, sign: Sign, suffix: &'static str) -> Self {
		Self {
			decimals,
			sign,
			currency: None,
			suffix,
		}
	}

	fn keyboard(&self) -> Keyboard {
		if self.decimals == 0 {
			Keyboard::Number
		} else {
			Keyboard::Decimal
		}
	}

	/// Whether figures of this kind are hidden with the amounts.
	fn hidden(&self) -> bool {
		self.currency.is_some() && crate::services::display::get().money.hidden
	}

	fn shown(&self, minor: i64) -> String {
		match &self.currency {
			Some(code) => budget_amount(minor, code),
			None => format!("{}{}", format_minor_units(minor, self.decimals), self.suffix),
		}
	}

	/// Whether `text` is a sum. The figure a field already holds is not one,
	/// even where a leading minus takes away.
	fn is_sum(&self, text: &str, held: i64) -> bool {
		is_calculation(text, self.sign) && !self.is_held(text, held)
	}

	fn is_held(&self, text: &str, held: i64) -> bool {
		text.trim() == format_minor_units(held, self.decimals)
	}

	/// The figure `text` stands for in a field that held `held`.
	pub(crate) fn value(&self, text: &str, held: i64) -> Result<i64, Problem> {
		if self.is_held(text, held) {
			return Ok(held);
		}
		evaluate_input(text, self.decimals, self.sign, held)
	}

	/// `text` changed by `steps` whole units. A sum is worked out first, an
	/// empty field steps from zero, and one that takes no negatives stops
	/// there.
	fn stepped(&self, text: &str, held: i64, steps: i64) -> Result<i64, Problem> {
		let from = match self.value(text, held) {
			Err(Problem::Empty) => 0,
			value => value?,
		};
		let next = 10_i64
			.checked_pow(u32::from(self.decimals))
			.and_then(|unit| unit.checked_mul(steps))
			.and_then(|change| from.checked_add(change))
			.ok_or(Problem::TooLarge)?;
		Ok(if self.sign == Sign::Unsigned { next.max(0) } else { next })
	}

	/// Why text cannot be worked out, in the person's words.
	fn reason(&self, problem: Problem) -> String {
		match problem {
			Problem::Empty | Problem::Invalid => En.number_invalid().into(),
			Problem::TooPrecise => En.number_too_precise(self.decimals.into()),
			Problem::Unfinished => En.number_unfinished().into(),
			Problem::DivideByZero => En.number_divide_by_zero().into(),
			Problem::TooLarge => En.number_too_large().into(),
			Problem::BelowZero => En.number_below_zero().into(),
		}
	}
}

/// What a number field remembers between builds.
struct State {
	/// The figure the field held when it was focused, which a sum that
	/// starts with a sign works from.
	held: i64,
	/// Text that could not be worked out and why, from leaving the field.
	/// It is shown while the field still holds that text.
	problem: Option<(String, Problem)>,
}

type Read = Arc<dyn Fn() -> Option<String> + Send + Sync>;
type Write = Arc<dyn Fn(String) + Send + Sync>;

/// One number field on the screen. It is cheap to clone, so the handlers
/// that submit its text can keep one.
#[derive(Clone)]
pub(crate) struct NumberField {
	kind: Kind,
	state: RwSignal<State>,
	/// The figure a leading sign works from, where the screen knows it.
	from: Option<i64>,
	read: Read,
	write: Write,
}

impl NumberField {
	/// The field `key` names on its screen, for the text that `read` reads
	/// and `write` replaces. `read` returns `None` once the text is gone, as
	/// when leaving the field closes what it was in.
	///
	/// Call it on every build that keeps the field's text, also while the
	/// field itself is out of sight, or it forgets the figure it held.
	#[track_caller]
	#[inline]
	pub(crate) fn new(
		key: &impl Hash,
		kind: Kind,
		read: impl Fn() -> Option<String> + Send + Sync + 'static,
		write: impl Fn(String) + Send + Sync + 'static,
	) -> Self {
		let read: Read = Arc::new(read);
		let state = crate::remember_keyed(key, || State {
			held: read()
				.and_then(|text| kind.value(&text, 0).ok())
				.unwrap_or(0),
			problem: None,
		});
		Self {
			kind,
			state,
			from: None,
			read,
			write: Arc::new(write),
		}
	}

	/// Has a leading sign always work from `figure`, as an amount edited
	/// against the one already saved does.
	pub(crate) fn working_from(mut self, figure: i64) -> Self {
		self.from = Some(figure);
		self
	}

	/// The figure a leading sign works from.
	fn held(&self) -> i64 {
		self.from
			.unwrap_or_else(|| self.state.with(|state| state.held))
	}

	fn held_untracked(&self) -> i64 {
		self.from.unwrap_or_else(|| {
			self.state
				.try_with_untracked(|state| state.held)
				.unwrap_or(0)
		})
	}

	fn keep(&self, change: impl FnOnce(&mut State)) {
		let _ = self.state.try_update(change);
	}

	/// The figure `text` stands for, worked out if it is a sum.
	pub(crate) fn value(&self, text: &str) -> Result<i64, Problem> {
		self.kind.value(text, self.held())
	}

	/// Why `text`, a sum, cannot be worked out, for the reason a form's
	/// action waits. A plain figure is the form's own to judge.
	pub(crate) fn sum_problem(&self, text: &str) -> Option<String> {
		let held = self.held();
		self.kind
			.is_sum(text, held)
			.then(|| self.kind.value(text, held).err())
			.flatten()
			.map(|problem| self.kind.reason(problem))
	}

	/// What the sum in `text` comes to, such as `= £1,100.00`. Nothing for a
	/// plain figure, a sum that has no result yet or a hidden amount.
	pub(crate) fn preview(&self, text: &str) -> Option<String> {
		let held = self.held();
		if self.kind.hidden() || !self.kind.is_sum(text, held) {
			return None;
		}
		let minor = self.kind.value(text, held).ok()?;
		Some(En.number_result(&self.kind.shown(minor)))
	}

	/// Works out a sum left in the field and puts its result there. Returns
	/// whether the text can be submitted: `false` leaves the sum as it was
	/// typed, with the reason by the field. A plain figure is left alone.
	pub(crate) fn settle(&self) -> bool {
		let Some(text) = (self.read)() else {
			return true;
		};
		let held = self.held_untracked();
		if !self.kind.is_sum(&text, held) {
			return true;
		}
		match self.kind.value(&text, held) {
			Ok(minor) => {
				self.hold(minor);
				true
			}
			Err(problem) => {
				self.keep(|state| state.problem = Some((text, problem)));
				false
			}
		}
	}

	/// Puts `minor` in the field, as the figure it now holds.
	fn hold(&self, minor: i64) {
		self.keep(|state| state.held = minor);
		// Where a leading minus takes away, a result below zero would read
		// as another sum, so the sum that made it stays.
		if minor >= 0 || self.kind.sign != Sign::Relative {
			(self.write)(format_minor_units(minor, self.kind.decimals));
		}
	}

	/// Steps the figure by `steps` whole units.
	fn step(&self, steps: i64) {
		// A hidden figure must not move unseen, nor show itself by moving.
		if self.kind.hidden() {
			return;
		}
		let Some(text) = (self.read)() else {
			return;
		};
		match self.kind.stepped(&text, self.held_untracked(), steps) {
			Ok(minor) => self.hold(minor),
			Err(problem) => self.keep(|state| state.problem = Some((text, problem))),
		}
	}

	/// The reason `text` could not be worked out when the field was left, for
	/// a line under it.
	pub(crate) fn problem(&self, text: &str) -> Option<Element> {
		let problem = self.state.with(|state| {
			let (about, problem) = state.problem.as_ref()?;
			(about == text).then_some(*problem)
		})?;
		Some(
			Text(self.kind.reason(problem))
				.role(Role::Alert)
				.test_id("number-problem")
				.class("text-sm")
				.class(TEXT_OVERSPENT_PEN),
		)
	}

	/// The bare text input, holding `text`. With `steps`, the up and down
	/// arrows step the figure; without, they are left to the screen.
	#[inline(never)]
	pub(crate) fn input(&self, text: &str, steps: bool) -> Element {
		let typing = self.clone();
		let focused = self.clone();
		let left = self.clone();
		let keys = self.clone();
		TextInput()
			.keyboard(self.kind.keyboard())
			.class(FIGURES)
			.value(text.to_owned())
			.on_change(move |text| (typing.write)(text.to_owned()))
			.on(NativeEventSlot::Focus, move |_| {
				let text = (focused.read)().unwrap_or_default();
				let held = focused.held_untracked();
				// A sum still in the field works from what was held before it.
				if !focused.kind.is_sum(&text, held) {
					match focused.kind.value(&text, held) {
						Ok(held) => focused.keep(|state| state.held = held),
						Err(Problem::Empty) => focused.keep(|state| state.held = 0),
						Err(_) => {}
					}
				}
				EventOutcome::Unhandled
			})
			.on(NativeEventSlot::Blur, move |_| {
				left.settle();
				EventOutcome::Unhandled
			})
			.on_key(move |key| {
				if key.key == "Enter" {
					// What Enter submits comes after this, unless there is
					// nothing right to submit.
					return if keys.settle() {
						EventOutcome::Unhandled
					} else {
						EventOutcome::Handled
					};
				}
				let direction = match key.key.as_str() {
					"ArrowUp" => 1,
					"ArrowDown" => -1,
					_ => return EventOutcome::Unhandled,
				};
				if !steps || key.ctrl || key.alt || key.meta {
					return EventOutcome::Unhandled;
				}
				keys.step(if key.shift { direction * BIG_STEP } else { direction });
				EventOutcome::Handled
			})
	}

	/// The labelled field for a wide window, holding `text`: the input in its
	/// drawn box, with what a sum comes to and the step buttons at its end,
	/// and any problem under it. `dress` adds what the screen needs on the
	/// input, such as its id or what Enter submits.
	#[inline]
	pub(crate) fn editor(
		&self,
		label: &str,
		look: NumberLook<'_>,
		text: &str,
		unavailable: Option<&'static str>,
		dress: impl FnOnce(Element) -> Element,
	) -> Element {
		let input = dress(self.input(text, true)).unavailable(unavailable);
		self.framed(label, look, text, unavailable, input)
	}

	#[inline(never)]
	fn framed(
		&self,
		label: &str,
		look: NumberLook<'_>,
		text: &str,
		unavailable: Option<&'static str>,
		input: Element,
	) -> Element {
		let focus = FocusRequest::new();
		let withheld = self.kind.hidden().then(|| En.number_hidden());
		let steps = [
			(Icon::Higher, En.number_step_up(label), 1, "number-step-up"),
			(Icon::Down, En.number_step_down(label), -1, "number-step-down"),
		]
		.map(|(icon, name, step, test_id)| {
			let field = self.clone();
			Pressable(name)
				.test_id(test_id)
				// The arrow keys do the same from the field itself.
				.tab_index(-1)
				.unavailable(unavailable.or(withheld))
				.class("h-5 w-8 items-center justify-center rounded")
				.class(HOVER_BG_MIST_2)
				.child(icon.draw("size-4", INK_2))
				.on_press(move || {
					field.step(step);
					focus.request();
				})
		});
		let end = View()
			.class("min-w-0 shrink-0 max-w-[60%] flex-row items-center gap-2")
			// The preview keeps a place of its own while there is none. Pressing
			// a step button leaves the field, which works the sum out and takes
			// its preview away; were the buttons to move up into its place, the
			// browser would rebuild them under the pointer and lose the press.
			.child(View().class("min-w-0 shrink").children(self.preview(text).map(result)))
			// Too small for a finger, so only where a mouse is assumed.
			.children(
				navigation::table_width().then(|| View().class("shrink-0").children(steps)),
			);
		View()
			.class("gap-1")
			.child(sketch::number_editor(
				label,
				look,
				input.focus_on(focus),
				end,
			))
			.children(self.problem(text))
	}

	/// The keypad for a phone, holding `text`. `on_submit` runs on Enter in
	/// the figure and `done` on the keypad's Done key, each once a sum is
	/// worked out. With `whole`, `text` was put there for the person, so the
	/// first digit replaces it, while a sign carries on from it.
	#[inline(never)]
	pub(crate) fn pad(
		&self,
		pad: Pad<'_>,
		text: &str,
		on_submit: impl Fn() + Send + Sync + 'static,
		done: Option<amount_pad::Done>,
	) -> Element {
		if self.kind.hidden() {
			return crate::services::display::toggle();
		}
		let decimals = self.kind.decimals;
		let typing = self.clone();
		let whole = pad.whole.then(|| text.to_owned());
		let on_key: amount_pad::OnKey = Arc::new(move |key: &'static str| {
			let Some(text) = (typing.read)() else {
				return;
			};
			// The sign control changes the sign of the amount, not of the
			// first figure in the sum that makes it.
			if key == "Minus" && !typing.settle() {
				return;
			}
			let text = match key {
				"Minus" => (typing.read)().unwrap_or_default(),
				"+" | "−" | "×" | "÷" => text,
				_ if whole.as_ref() == Some(&text) => String::new(),
				_ => text,
			};
			// Unlike typing over a selection, a sign on an empty keypad has
			// nothing to work from.
			if text.is_empty() {
				typing.keep(|state| state.held = 0);
			}
			(typing.write)(amount_pad::press(&text, key, decimals));
		});
		let settled = |then: amount_pad::Done| -> amount_pad::Done {
			let field = self.clone();
			Box::new(move || {
				if field.settle() {
					then();
				}
			})
		};
		let symbol = self
			.kind
			.currency
			.as_deref()
			.map(currency_symbol_for_code)
			.unwrap_or_default();
		let negative = (self.kind.sign == Sign::Signed).then(|| {
			self.value(text)
				.map_or_else(|_| text.starts_with('-'), |minor| minor < 0)
		});
		AmountPad {
			label: pad.label,
			symbol: &symbol,
			decimals,
			text,
			negative,
			id: pad.id,
			focus: pad.focus,
			// The line keeps its place while empty, so a result does not move
			// the keys under a thumb.
			note: View()
				.class("min-h-5 justify-center px-1")
				.child(self.problem(text).or_else(|| self.preview(text).map(result)).unwrap_or_else(View)),
		}
		.draw(on_key, settled(Box::new(on_submit)), done.map(settled))
	}
}

/// Where a keypad goes and what it is called.
#[derive(Clone, Copy, Default)]
pub(crate) struct Pad<'a> {
	/// The accessible name of the figure, such as "Move amount".
	pub(crate) label: &'a str,
	/// The figure's id, for a sheet's initial focus.
	pub(crate) id: Option<&'a str>,
	pub(crate) focus: Option<FocusRequest>,
	/// Whether the text is a figure put there for the person.
	pub(crate) whole: bool,
}

/// What a sum comes to, in one quiet line.
pub(crate) fn result(preview: String) -> Element {
	calm::one_line(preview, calm::Line::Small, FIGURES)
		.test_id("number-result")
		.class(TEXT_INK_2)
}

#[cfg(test)]
mod tests;
