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
//! A screen keeps the text, as it does for any field, and is told each time
//! it changes. The text always stands alone: `+50` typed over 100 reaches the
//! screen as `100.00+50`, while the field goes on showing what was typed. So
//! a form can read a sum still in the field with [`amount`] or [`whole`],
//! without knowing what the field held. Not every host takes focus from a
//! field when a button is pressed, so a form may well be sent one.
//!
//! [`NumberField::field`] is the labelled field for a form at any width.
//! [`NumberField::cell`] is the small one for a row of fields, and
//! [`NumberField::tag`] the same on a coloured row.

use std::cell::Cell;
use std::hash::Hash;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use leptoskit::native::EventOutcome;
use leptoskit::native::Keyboard;
use leptoskit::native::NativeEventSlot;
use leptoskit::native::Reveal;
use leptoskit::native::Role;
use leptoskit::native::ScrollAlign;
use leptoskit::prelude::*;
use leptoskit::reactive::UpdateUntracked;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::tone_class;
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
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::sketch;
use crate::components::sketch::NumberLook;
use crate::navigation;
use crate::theme::*;

/// How many whole units Shift with an arrow key steps by.
const BIG_STEP: i64 = 10;

/// Reads an amount or a sum of amounts from a form, in minor units with
/// `decimals` minor digits. A plain amount is read as strictly as
/// [`openbudget_money::parse_money_input`] reads it.
pub(crate) fn amount(text: &str, decimals: u8, allow_negative: bool) -> Option<i64> {
	let sign = if allow_negative { Sign::Signed } else { Sign::Unsigned };
	evaluate_input(text, decimals, sign, 0).ok()
}

/// Reads a whole number, or a sum that comes to one, from a form.
pub(crate) fn whole(text: &str) -> Option<i64> {
	if is_calculation(text, Sign::Unsigned) {
		amount(text, 0, false)
	} else {
		text.trim().parse().ok()
	}
}

/// `text` with a sum in it worked out, for a plain number that is sent as it
/// is written, such as an exchange rate.
pub(crate) fn worked_out(text: &str, kind: &Kind) -> String {
	let text = text.trim();
	if !kind.is_sum(text, 0) {
		return text.to_owned();
	}
	kind.value(text, 0)
		.map_or_else(|_| text.to_owned(), |minor| kind.text(minor))
}

/// What the sum in `text` comes to, such as `= £1,100.00`, for a figure
/// typed on a keypad that a screen draws itself.
pub(crate) fn comes_to(text: &str, kind: &Kind) -> Option<String> {
	if kind.hidden() || !kind.is_sum(text, 0) {
		return None;
	}
	let minor = kind.value(text, 0).ok()?;
	Some(En.number_result(&kind.shown(minor)))
}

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
	/// Whether a comma is read as the decimal point rather than ignored.
	comma: bool,
}

impl Kind {
	/// Money in the currency `code`.
	pub(crate) fn money(code: &str, sign: Sign) -> Self {
		Self {
			decimals: currency_decimals_for_code(code),
			sign,
			currency: Some(code.to_owned()),
			suffix: "",
			comma: false,
		}
	}

	/// A whole count, such as months.
	pub(crate) fn count() -> Self {
		Self::number(0, Sign::Unsigned, "")
	}

	/// A percentage to the hundredth, which basis points hold.
	pub(crate) fn percent(sign: Sign) -> Self {
		Self::number(2, sign, "%")
	}

	/// A plain number with up to `decimals` decimal places, and `suffix`
	/// after it where its result shows.
	pub(crate) fn number(decimals: u8, sign: Sign, suffix: &'static str) -> Self {
		Self {
			decimals,
			sign,
			currency: None,
			suffix,
			comma: false,
		}
	}

	/// The same number, where a comma is typed for the decimal point.
	pub(crate) fn with_decimal_comma(mut self) -> Self {
		self.comma = true;
		self
	}

	fn keyboard(&self) -> Keyboard {
		if self.decimals == 0 {
			Keyboard::Number
		} else {
			Keyboard::Decimal
		}
	}

	/// Written before a figure of money.
	fn symbol(&self) -> String {
		self.currency
			.as_deref()
			.map(currency_symbol_for_code)
			.unwrap_or_default()
	}

	/// Whether figures of this kind are hidden with the amounts.
	fn hidden(&self) -> bool {
		self.currency.is_some() && crate::services::display::get().money.hidden
	}

	fn shown(&self, minor: i64) -> String {
		match &self.currency {
			Some(code) => budget_amount(minor, code),
			None => format!("{}{}", self.text(minor), self.suffix),
		}
	}

	/// `minor` as the field's text. Money keeps its minor digits; a plain
	/// number drops the zeros it does not need.
	fn text(&self, minor: i64) -> String {
		let text = format_minor_units(minor, self.decimals);
		if self.currency.is_some() || self.decimals == 0 {
			return text;
		}
		text.trim_end_matches('0').trim_end_matches('.').to_owned()
	}

	/// `typed` with the figure it works from written before it, where it
	/// starts with a sign, so that it means the same to a reader that does
	/// not know what the field held. A [`Sign::Relative`] figure's reader
	/// always does.
	fn standing_alone(&self, typed: &str, held: i64) -> String {
		let sum = typed.trim_start();
		let works_from_held = match sum.chars().next() {
			Some('+' | '*' | '/' | '×' | '÷') => self.sign != Sign::Relative,
			Some('-' | '−') => self.sign == Sign::Unsigned,
			_ => false,
		};
		if works_from_held && held != 0 {
			format!("{}{sum}", self.text(held))
		} else {
			typed.to_owned()
		}
	}

	/// Whether `text` is a sum. The figure a field already holds is not one,
	/// even where a leading minus takes away.
	fn is_sum(&self, text: &str, held: i64) -> bool {
		is_calculation(text, self.sign) && !self.is_held(text, held)
	}

	fn is_held(&self, text: &str, held: i64) -> bool {
		text.trim() == self.text(held)
	}

	/// The figure `text` stands for in a field that held `held`.
	pub(crate) fn value(&self, text: &str, held: i64) -> Result<i64, Problem> {
		if self.is_held(text, held) {
			return Ok(held);
		}
		// A percentage may be typed with its sign.
		let text = if self.suffix.is_empty() {
			text
		} else {
			text.trim_end().trim_end_matches(self.suffix)
		};
		if self.comma && text.contains(',') {
			return if text.contains('.') {
				Err(Problem::Invalid)
			} else {
				evaluate_input(&text.replace(',', "."), self.decimals, self.sign, held)
			};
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
	/// The screen's text and what was typed for it, where the two differ.
	/// The field shows what was typed while the screen still has that text.
	typed: Option<(String, String)>,
	/// The screen's text, for the handlers of a field given no way to read
	/// it.
	text: String,
	/// Tells the field whose keypad is open from the others.
	id: u64,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// The field whose keypad is open, by its state, which goes when the field
/// does.
type Open = RwSignal<Option<RwSignal<State>>>;

thread_local! {
	static OPEN: Cell<Option<Open>> = const { Cell::new(None) };
	static WIDE: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Keeps which keypad is open for the whole app: one at a time, also across
/// the parts of a screen that update on their own. The app's root builds it.
///
/// It keeps the window's width for them too. In a browser such a part is not
/// drawn under the app's root, so it cannot find the width there itself, and
/// would take every window for a phone's.
pub(crate) fn watch() {
	WIDE.set(Some(navigation::table_width()));
	OPEN.set(Some(crate::remember_keyed(&"number-field-keypad", || None)));
}

/// Whether numbers are typed into text boxes, as the app was last drawn.
fn wide() -> bool {
	WIDE.get().unwrap_or_else(navigation::table_width)
}

fn open_keypad() -> Open {
	OPEN.get()
		.filter(|open| open.try_get_untracked().is_some())
		.unwrap_or_else(|| crate::remember_keyed(&"number-field-keypad", || None))
}

/// Whether a number field's keypad is open, for a screen with a keypad of
/// its own that makes way for it.
pub(crate) fn keypad_is_open() -> bool {
	open_keypad()
		.get()
		.is_some_and(|field| field.try_with_untracked(|_| ()).is_some())
}

/// Puts away whichever number field's keypad is open.
pub(crate) fn close_keypad() {
	let _ = open_keypad().try_set(None);
}

type Read = Arc<dyn Fn() -> Option<String> + Send + Sync>;
type Write = Arc<dyn Fn(String) + Send + Sync>;

/// What Enter in a field runs.
pub(crate) type Submit = Arc<dyn Fn() + Send + Sync>;

/// One number field on the screen. It is cheap to clone, so the handlers
/// that submit its text can keep one.
#[derive(Clone)]
pub(crate) struct NumberField {
	kind: Kind,
	state: RwSignal<State>,
	/// The figure a leading sign works from, where the screen knows it.
	from: Option<i64>,
	/// Moves focus back to the field from its buttons, and between its
	/// figure and its keypad.
	focus: FocusRequest,
	test_id: Option<String>,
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
			typed: None,
			text: String::new(),
			id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
		});
		Self {
			kind,
			state,
			from: None,
			focus: FocusRequest::new(),
			test_id: None,
			read,
			write: Arc::new(write),
		}
	}

	/// The field `key` names on its screen, holding `text`, for a screen that
	/// is told of each change with `write`.
	#[track_caller]
	#[inline]
	pub(crate) fn of(
		key: &impl Hash,
		kind: Kind,
		text: &str,
		write: impl Fn(String) + Send + Sync + 'static,
	) -> Self {
		let state = crate::remember_keyed(key, || State {
			held: kind.value(text, 0).unwrap_or(0),
			problem: None,
			typed: None,
			text: text.to_owned(),
			id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
		});
		Self::over(state, kind, text, Arc::new(write))
	}

	#[inline(never)]
	fn over(state: RwSignal<State>, kind: Kind, text: &str, write: Write) -> Self {
		if state.with_untracked(|state| state.text != text) {
			state.update_untracked(|state| text.clone_into(&mut state.text));
		}
		Self {
			kind,
			state,
			from: None,
			focus: FocusRequest::new(),
			test_id: None,
			read: Arc::new(move || state.try_with_untracked(|state| state.text.clone())),
			write: Arc::new(move |text: String| {
				let _ = state.try_update(|state| state.text.clone_from(&text));
				write(text);
			}),
		}
	}

	/// Has a leading sign always work from `figure`, as an amount edited
	/// against the one already saved does.
	pub(crate) fn working_from(mut self, figure: i64) -> Self {
		self.from = Some(figure);
		self
	}

	/// Names the field for tests, at every width.
	pub(crate) fn test_id(mut self, id: impl Into<String>) -> Self {
		self.test_id = Some(id.into());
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

	/// `text` as the field shows it: as it was typed.
	fn shown(&self, text: &str) -> String {
		self.state.with(|state| typed_for(state, text))
	}

	fn shown_untracked(&self) -> Option<String> {
		let text = (self.read)()?;
		self.state.try_with_untracked(|state| typed_for(state, &text))
	}

	/// Takes what was typed.
	fn take(&self, typed: String) {
		let text = self.kind.standing_alone(&typed, self.held_untracked());
		self.keep(|state| state.typed = (text != typed).then(|| (text.clone(), typed)));
		(self.write)(text);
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
			(self.write)(self.kind.text(minor));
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
		let mut input = TextInput();
		if let Some(id) = &self.test_id {
			input = input.test_id(id.clone());
		}
		input
			.keyboard(self.kind.keyboard())
			.class(FIGURES)
			.value(self.shown(text))
			.on_change(move |text| typing.take(text.to_owned()))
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

	/// The up and down buttons, which send focus back to the input.
	fn steps(&self, label: &str, unavailable: Option<&'static str>) -> [Element; 2] {
		self.steps_in(label, unavailable, INK_2, "h-5 w-8")
	}

	/// [`Self::steps`] with their arrows in `ink`, each the given `size`.
	fn steps_in(
		&self,
		label: &str,
		unavailable: Option<&'static str>,
		ink: Tone,
		size: &str,
	) -> [Element; 2] {
		let focus = self.focus;
		let withheld = self.kind.hidden().then(|| En.number_hidden());
		[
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
				.class("items-center justify-center rounded")
				.class(size)
				.class(HOVER_BG_MIST_2)
				.child(icon.draw("size-4", ink))
				.on_press(move || {
					field.step(step);
					focus.request();
				})
		})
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
		let steps = self.steps(label, unavailable);
		let end = View()
			.class("min-w-0 shrink-0 max-w-[60%] flex-row items-center gap-2")
			// The preview keeps a place of its own while there is none. Pressing
			// a step button leaves the field, which works the sum out and takes
			// its preview away; were the buttons to move up into its place, the
			// browser would rebuild them under the pointer and lose the press.
			.child(View().class("min-w-0 shrink").children(self.preview(text).map(result)))
			// Too small for a finger, so only where a mouse is assumed.
			.children(
				wide().then(|| View().class("shrink-0").children(steps)),
			);
		View()
			.class("gap-1")
			.child(sketch::number_editor(
				label,
				look,
				input.focus_on(self.focus),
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
			let Some(text) = typing.shown_untracked() else {
				return;
			};
			// The sign control changes the sign of the amount, not of the
			// first figure in the sum that makes it.
			if key == "Minus" && !typing.settle() {
				return;
			}
			let text = match key {
				"Minus" => typing.shown_untracked().unwrap_or_default(),
				"+" | "−" | "×" | "÷" => text,
				_ if whole.as_ref() == Some(&text) => String::new(),
				_ => text,
			};
			// Unlike typing over a selection, a sign on an empty keypad has
			// nothing to work from.
			if text.is_empty() {
				typing.keep(|state| state.held = 0);
			}
			typing.take(amount_pad::press(&text, key, decimals));
		});
		let settled = |then: amount_pad::Done| -> amount_pad::Done {
			let field = self.clone();
			Box::new(move || {
				if field.settle() {
					then();
				}
			})
		};
		let symbol = self.kind.symbol();
		let negative = (self.kind.sign == Sign::Signed).then(|| {
			self.value(text)
				.map_or_else(|_| text.starts_with('-'), |minor| minor < 0)
		});
		AmountPad {
			label: pad.label,
			symbol: &symbol,
			decimals,
			text: &self.shown(text),
			negative,
			id: pad.id,
			focus: pad.focus,
			result: self.preview(text).map(result),
			problem: self.problem(text),
		}
		.draw(on_key, settled(Box::new(on_submit)), done.map(settled))
	}

	/// The labelled field for a form, holding `text`: the text input in a
	/// window wide enough for tables, and on a phone the figure, which opens
	/// the keypad in its place when it is tapped. `submit` runs on Enter once
	/// a sum is worked out, as in the last field of a form.
	#[inline(never)]
	pub(crate) fn field(
		&self,
		label: &str,
		look: NumberLook<'_>,
		text: &str,
		placeholder: &str,
		unavailable: Option<&'static str>,
		submit: Option<Submit>,
	) -> Element {
		if wide() {
			return self.editor(label, look, text, unavailable, |input| {
				let input = input.placeholder(placeholder.to_owned());
				match submit {
					Some(submit) => calm_forms::submits(input, move || submit()),
					None => input,
				}
			});
		}
		let field = match self.open_pad(label, text, submit) {
			Some(pad) if unavailable.is_none() => pad,
			_ => {
				View()
					.class("gap-1")
					.child(self.figure(label, text, placeholder, unavailable))
					.children(self.problem(text))
			}
		};
		View()
			.class("gap-1")
			.child(Text(label).aria_hidden(true).class("text-base font-semibold"))
			.child(field)
	}

	/// The labelled field for one of a pair side by side, holding `text`, and
	/// its keypad while that is open on a phone, which needs the full width
	/// below them both.
	#[inline(never)]
	pub(crate) fn paired(
		&self,
		label: &str,
		look: NumberLook<'_>,
		text: &str,
		placeholder: &str,
	) -> (Element, Option<Element>) {
		if wide() {
			return (self.field(label, look, text, placeholder, None, None), None);
		}
		let field = View()
			.class("gap-1")
			.child(Text(label).aria_hidden(true).class("text-base font-semibold"))
			.child(self.figure(label, text, placeholder, None))
			.children(self.problem(text));
		(field, self.open_pad(label, text, None))
	}

	/// The small unlabelled field for a row of them, holding `text`. What a
	/// sum comes to hangs below it, over the page, so the row holds still. On
	/// a phone it is the figure alone: [`Self::open_pad`] is its keypad, which
	/// the row leaves room for below itself.
	#[inline(never)]
	pub(crate) fn cell(
		&self,
		label: &str,
		text: &str,
		placeholder: &str,
		unavailable: Option<&'static str>,
		dress: impl FnOnce(Element) -> Element,
	) -> Element {
		if !wide() {
			return self.figure(label, text, placeholder, unavailable);
		}
		let input = dress(
			self.input(text, true)
				.aria_label(label.to_owned())
				.placeholder(placeholder.to_owned())
				.class("min-w-0 w-full min-h-11 min-[900px]:min-h-8 rounded-md border pl-2 pr-7 text-sm")
				.class(BORDER_CONTROL)
				.class(BG_PAPER),
		)
		.unavailable(unavailable)
		.focus_on(self.focus);
		let hanging = self
			.problem(text)
			.or_else(|| self.preview(text).map(result));
		View()
			.class("relative min-w-0")
			.child(input)
			.child(
				View()
					.class("absolute top-0 right-0.5 bottom-0 justify-center")
					.children(self.steps(label, unavailable).map(|step| {
						step.class("h-4 w-6")
					})),
			)
			.child(
				View()
					.class("absolute top-full right-0 z-10")
					.children(hanging.map(|note| {
						View()
							.class("rounded-md px-2 py-1")
							.class(BG_MIST_2)
							.child(note)
					})),
			)
	}

	/// A [`Self::cell`] as a paper tag on a coloured row, outlined and marked
	/// in `edge`. What a sum comes to sits inside the tag, under the figure;
	/// only a reason it cannot be worked out hangs below.
	#[inline(never)]
	pub(crate) fn tag(
		&self,
		label: &str,
		text: &str,
		placeholder: &str,
		edge: Tone,
		key: impl Hash,
	) -> Element {
		if !wide() {
			return self.figure_in(edge, "rounded-xl px-1.5", label, text, placeholder, None);
		}
		let input = self
			.input(text, true)
			.aria_label(label.to_owned())
			.placeholder(placeholder.to_owned())
			.focus_on(self.focus);
		// The placeholder carries the symbol until there is a figure.
		let symbol = if text.is_empty() { String::new() } else { self.kind.symbol() };
		let problem = self.problem(text);
		let result = self.preview(text).filter(|_| problem.is_none()).map(result);
		let steps = View()
			.class("shrink-0")
			.children(self.steps_in(label, None, edge, "h-5 w-6"));
		View()
			.class("relative min-w-0")
			.child(sketch::amount_tag(&symbol, input, result, steps, edge, key))
			.child(
				View()
					.class("absolute top-full right-0 z-10")
					.children(problem.map(|problem| {
						View()
							.class("rounded-md px-2 py-1")
							.class(BG_MIST_2)
							.child(problem)
					})),
			)
	}

	/// The figure a phone shows for a field whose keypad is closed.
	fn figure(
		&self,
		label: &str,
		text: &str,
		placeholder: &str,
		unavailable: Option<&'static str>,
	) -> Element {
		self.figure_in(CONTROL, "rounded-lg px-2", label, text, placeholder, unavailable)
	}

	/// [`Self::figure`] outlined in `edge`, with its corners and side padding
	/// from `shape`.
	fn figure_in(
		&self,
		edge: Tone,
		shape: &str,
		label: &str,
		text: &str,
		placeholder: &str,
		unavailable: Option<&'static str>,
	) -> Element {
		let open = open_keypad();
		let state = self.state;
		let active = self.is_open(open);
		let shown = if self.kind.hidden() && !text.is_empty() {
			"••••".to_owned()
		} else if text.is_empty() {
			placeholder.to_owned()
		} else {
			amount_pad::written(&self.kind.symbol(), &self.shown(text))
		};
		let focus = self.focus;
		let reveal = Reveal::new();
		let mut figure = Pressable(label.to_owned());
		if let Some(id) = &self.test_id {
			figure = figure.test_id(id.clone());
		}
		figure
			.role(Role::TextBox)
			.aria_description(if text.is_empty() { En.number_empty().to_owned() } else { shown.clone() })
			.unavailable(unavailable)
			.class("min-h-11 min-w-0 w-full flex-row flex-wrap items-center justify-between gap-x-2 border-2")
			.class(shape)
			.class(tone_class("border", if active { BALLPOINT } else { edge }))
			.class(BG_PAPER)
			.focus_on(focus)
			.reveal_on(reveal, ScrollAlign::Nearest)
			.child(
				Text(shown)
					.aria_hidden(true)
					.class("min-w-0 shrink text-base")
					.class(FIGURES)
					.class(if text.is_empty() { TEXT_INK_3 } else { TEXT_INK }),
			)
			// The open keypad says what the sum comes to.
			.children((!active).then(|| self.preview(text).map(result)).flatten())
			.on_press(move || {
				open.set(Some(state));
				focus.request();
				reveal.request();
			})
	}

	/// This field's keypad while it is the one open on a phone. Done puts it
	/// away once a sum is worked out.
	#[inline(never)]
	pub(crate) fn open_pad(
		&self,
		label: &str,
		text: &str,
		submit: Option<Submit>,
	) -> Option<Element> {
		let open = open_keypad();
		if wide() || self.kind.hidden() || !self.is_open(open) {
			return None;
		}
		let focus = self.focus;
		let close = move || {
			let _ = open.try_set(None);
			focus.request();
		};
		Some(
			self.pad(
				Pad {
					label,
					focus: Some(focus),
					..Pad::default()
				},
				text,
				move || {
					close();
					if let Some(submit) = &submit {
						submit();
					}
				},
				Some(Box::new(close)),
			)
			.test_id("number-keypad")
			.class("py-2"),
		)
	}

	fn is_open(&self, open: Open) -> bool {
		let id = |state: RwSignal<State>| state.try_with_untracked(|state| state.id);
		open.get()
			.and_then(id)
			.is_some_and(|field| Some(field) == id(self.state))
	}

}

/// What was typed for `text`, or `text` itself.
fn typed_for(state: &State, text: &str) -> String {
	match &state.typed {
		Some((for_text, typed)) if for_text == text => typed.clone(),
		_ => text.to_owned(),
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
