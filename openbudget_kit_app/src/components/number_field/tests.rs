use std::sync::Mutex;

use leptoskit::native::KeyPress;
use leptoskit::native::NativeEvent;
use leptoskit::reactive::Owner;
use leptoskit::remember::ScreenState;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;

use super::*;
use crate::services::display::hide_amounts_for_test;
use crate::test_api::absent;
use crate::test_api::button;

const LABEL: &str = "Amount";

/// The control called `name`, to send it what the tester has no call for.
fn node(tester: &WidgetTester, name: &str) -> leptoskit::yoga::NodeId {
	let surface = tester.surface();
	let mut pending: Vec<_> = surface.root().into_iter().collect();
	while let Some(id) = pending.pop() {
		if surface.props(id).accessibility_label.as_deref() == Some(name) {
			return id;
		}
		pending.extend(surface.children(id).iter().copied());
	}
	panic!("no {name}\n{}", tester.describe());
}

/// A form of one number field, and what each submit read from it.
struct Form {
	tester: WidgetTester,
	text: RwSignal<String>,
	saved: Arc<Mutex<Vec<Result<i64, Problem>>>>,
	_owner: Owner,
}

impl Form {
	/// The field `wide` enough for a keyboard, or on a phone's keypad.
	fn new(kind: Kind, text: &str, wide: bool) -> Self {
		hide_amounts_for_test(false);
		let width = if wide { 1024.0 } else { 390.0 };
		crate::navigation::TEST_WIDTH.set(width);
		let owner = Owner::new();
		let (state, text) =
			owner.with(|| (ScreenState::new(), RwSignal::new(text.to_owned())));
		let saved = Arc::new(Mutex::new(Vec::new()));
		let log = saved.clone();
		let scope = owner.clone();
		let build = move || {
			let typed = text.get();
			let field = NumberField::new(
				&"amount",
				kind.clone(),
				move || text.try_get_untracked(),
				move |next| text.set(next),
			);
			let submit = {
				let (field, log, kind) = (field.clone(), log.clone(), kind.clone());
				move || {
					if field.settle() {
						let typed = text.get_untracked();
						log.lock().unwrap().push(kind.value(&typed, 0));
					}
				}
			};
			let drawn = if wide {
				let entered = submit.clone();
				let look = NumberLook {
					symbol: "£",
					hero: false,
					seed: 1,
				};
				field.editor(LABEL, look, &typed, None, |input| {
					crate::components::calm_forms::submits(input, entered)
				})
			} else {
				let pad = Pad {
					label: LABEL,
					..Pad::default()
				};
				field.pad(pad, &typed, submit.clone(), Some(Box::new(submit.clone())))
			};
			View()
				.class("w-full p-4 gap-4")
				.child(drawn)
				.child(sketch::SketchPrimary("Save").on_press(submit))
		};
		let tester = WidgetTester::new(
			move || {
				scope.with(|| {
					state.provide();
					state.build(&build)
				})
			},
			width,
			844.0,
		)
		.unwrap();
		Self {
			tester,
			text,
			saved,
			_owner: owner,
		}
	}

	fn input() -> Finder {
		Finder::label(LABEL)
	}

	fn send(&mut self, event: &NativeEvent) {
		let id = node(&self.tester, LABEL);
		self.tester.surface().dispatch_event(id, event);
		self.tester.pump();
	}

	/// Focuses the field and types `text` over what it held.
	fn type_over(&mut self, text: &str) {
		self.send(&NativeEvent::Focus);
		self.tester.enter_text(&Self::input(), text).unwrap();
	}

	fn leave(&mut self) {
		self.send(&NativeEvent::Blur);
	}

	fn enter(&mut self) {
		// As a browser does: the key first, then the submit it was not
		// kept from.
		let id = node(&self.tester, LABEL);
		let surface = self.tester.surface();
		let key = NativeEvent::Key(KeyPress::new("Enter"));
		if surface.dispatch_event(id, &key) == EventOutcome::Unhandled {
			surface.dispatch_event(
				id,
				&NativeEvent::Submit {
					value: String::new(),
				},
			);
		}
		self.tester.pump();
	}

	fn key(&mut self, key: KeyPress) {
		self.tester.press_key(&Self::input(), key).unwrap();
	}

	fn taps(&mut self, names: &[&str]) {
		for name in names {
			self.tester.tap(&button(name)).unwrap();
		}
	}

	fn text(&self) -> String {
		self.text.get_untracked()
	}

	fn saved(&self) -> Vec<Result<i64, Problem>> {
		self.saved.lock().unwrap().clone()
	}

	fn says(&self, text: &str) {
		self.tester
			.find(&Finder::text(text))
			.unwrap_or_else(|_| panic!("no {text:?}\n{}", self.tester.describe()));
	}

	fn no_problem(&self) {
		absent(&self.tester, &Finder::test_id("number-problem"));
	}
}

fn pounds(sign: Sign) -> Kind {
	Kind::money("GBP", sign)
}

#[test]
fn leaving_the_field_works_its_sum_out() {
	let mut form = Form::new(pounds(Sign::Unsigned), "1000", true);
	form.type_over("1000+100");
	form.says("= £1,100.00");
	assert_eq!(form.text(), "1000+100", "nothing changes while typing");
	form.leave();
	assert_eq!(form.text(), "1100.00");
	absent(&form.tester, &Finder::test_id("number-result"));

	// A sum that starts with a sign works from what the field held.
	form.type_over("+100");
	form.says("= £1,200.00");
	form.leave();
	assert_eq!(form.text(), "1200.00");
	form.type_over("-200");
	form.leave();
	assert_eq!(form.text(), "1000.00");

	// A plain figure is left exactly as typed.
	form.type_over("12.5");
	form.leave();
	assert_eq!(form.text(), "12.5");
}

#[test]
fn a_leading_sign_over_nothing_is_the_figure_itself() {
	let mut form = Form::new(pounds(Sign::Unsigned), "", true);
	form.type_over("+100");
	form.says("= £100.00");
	form.leave();
	assert_eq!(form.text(), "100.00");
}

#[test]
fn enter_works_the_sum_out_before_it_submits() {
	let mut form = Form::new(pounds(Sign::Unsigned), "", true);
	form.type_over("10/3");
	form.enter();
	assert_eq!(form.text(), "3.33");
	assert_eq!(form.saved(), [Ok(333)]);
}

/// Not every host moves focus out of a field when a button is pressed.
#[test]
fn a_form_submitted_mid_sum_saves_the_result() {
	let mut form = Form::new(pounds(Sign::Unsigned), "1000", true);
	form.type_over("+100*1.175");
	form.taps(&["Save"]);
	assert_eq!(form.text(), "1117.50");
	assert_eq!(form.saved(), [Ok(111_750)]);
}

#[test]
fn a_sum_that_cannot_be_worked_out_stays_and_says_why() {
	let mut form = Form::new(pounds(Sign::Unsigned), "", true);
	for (sum, reason) in [
		("100+", "Finish the sum, or delete the last sign."),
		("100/0", "A sum can't divide by zero."),
		("5-20", "This can't go below zero."),
		("1++2", "Use only digits and + − × ÷."),
		("99999999999999999*9999", "That number is too big."),
	] {
		form.type_over(sum);
		form.no_problem();
		absent(&form.tester, &Finder::test_id("number-result"));
		form.leave();
		form.says(reason);
		assert_eq!(form.text(), sum);
		form.enter();
		form.taps(&["Save"]);
		assert_eq!(form.saved(), [], "{sum} was submitted");
	}
	// Typing on clears the reason.
	form.type_over("5-2");
	form.no_problem();
}

#[test]
fn a_minus_is_a_negative_amount_where_the_field_takes_one() {
	let mut form = Form::new(pounds(Sign::Signed), "1000", true);
	form.type_over("-100");
	absent(&form.tester, &Finder::test_id("number-result"));
	form.leave();
	assert_eq!(form.text(), "-100");
	form.type_over("+30");
	form.says("= -£70.00");
	form.leave();
	assert_eq!(form.text(), "-70.00");
}

/// A Plan amount takes away with a leading minus and may be below zero, so
/// its text cannot say both: the figure it holds is never read as a sum,
/// and a sum below zero stays a sum.
#[test]
fn a_relative_figure_below_zero_is_never_taken_away_twice() {
	let mut form = Form::new(pounds(Sign::Relative), "0", true);
	form.type_over("-30");
	form.says("= -£30.00");
	form.leave();
	assert_eq!(form.text(), "-30");

	let field = pounds(Sign::Relative);
	assert!(!field.is_sum("-30.00", -3000));
	assert_eq!(field.value("-30.00", -3000), Ok(-3000));
	assert_eq!(field.value("-10", -3000), Ok(-4000));
}

#[test]
fn arrows_and_buttons_step_by_whole_units() {
	let mut form = Form::new(pounds(Sign::Unsigned), "", true);
	form.key(KeyPress::new("ArrowUp"));
	assert_eq!(form.text(), "1.00");
	form.key(KeyPress::new("ArrowUp").shift());
	assert_eq!(form.text(), "11.00");
	form.key(KeyPress::new("ArrowDown"));
	assert_eq!(form.text(), "10.00");
	form.taps(&["Add 1 to Amount", "Add 1 to Amount", "Take 1 from Amount"]);
	assert_eq!(form.text(), "11.00");
	// A field that takes no negatives stops at zero.
	form.type_over("0.40");
	form.taps(&["Take 1 from Amount"]);
	assert_eq!(form.text(), "0.00");
	form.key(KeyPress::new("ArrowDown").shift());
	assert_eq!(form.text(), "0.00");

	// A sum is worked out first; one that cannot be stays as it is.
	form.type_over("10+5");
	form.key(KeyPress::new("ArrowUp"));
	assert_eq!(form.text(), "16.00");
	form.type_over("10+");
	form.taps(&["Add 1 to Amount"]);
	assert_eq!(form.text(), "10+");
	form.says("Finish the sum, or delete the last sign.");

	for name in ["Add 1 to Amount", "Take 1 from Amount"] {
		let step = form.tester.find(&button(name)).unwrap();
		assert_eq!(step.props.aria().tab_index, Some(-1), "{name} is a Tab stop");
	}

	let mut signed = Form::new(pounds(Sign::Signed), "0.50", true);
	signed.key(KeyPress::new("ArrowDown"));
	assert_eq!(signed.text(), "-0.50");
}

#[test]
fn counts_and_percentages_step_and_add_up_too() {
	let mut count = Form::new(Kind::number(0, Sign::Unsigned, ""), "12", true);
	count.key(KeyPress::new("ArrowUp"));
	assert_eq!(count.text(), "13");
	count.type_over("12*2+1");
	count.says("= 25");
	count.leave();
	assert_eq!(count.text(), "25");
	count.type_over("7/2");
	count.says("= 4");
	count.type_over("1.5");
	count.taps(&["Add 1 to Amount"]);
	count.says("Use a whole number.");

	let mut percent = Form::new(Kind::number(1, Sign::Unsigned, "%"), "17.5", true);
	percent.type_over("17.5/2");
	percent.says("= 8.8%");
	percent.type_over("20");
	percent.key(KeyPress::new("ArrowDown"));
	assert_eq!(percent.text(), "19");
}

#[test]
fn hidden_amounts_stay_hidden() {
	let mut form = Form::new(pounds(Sign::Unsigned), "1000", true);
	form.type_over("1000+1");
	hide_amounts_for_test(true);
	form.text.update(|_| {});
	form.tester.pump();
	absent(&form.tester, &Finder::test_id("number-result"));
	assert!(!form.tester.describe().contains("1,001"));
	for name in ["Add 1 to Amount", "Take 1 from Amount"] {
		let step = form.tester.find(&button(name)).unwrap();
		assert_eq!(step.props.enabled, Some(false), "{name}");
	}
	form.key(KeyPress::new("ArrowUp"));
	assert_eq!(form.text(), "1000+1", "a hidden figure moved");
	hide_amounts_for_test(false);

	let mut phone = Form::new(pounds(Sign::Unsigned), "1000", false);
	hide_amounts_for_test(true);
	phone.text.update(|_| {});
	phone.tester.pump();
	absent(&phone.tester, &Finder::test_id("amount-keypad"));
	hide_amounts_for_test(false);
}

#[test]
fn the_keypad_builds_a_sum_and_done_works_it_out() {
	let mut form = Form::new(pounds(Sign::Unsigned), "", false);
	form.taps(&["1", "0", "0", "Plus", "2", "0"]);
	form.says("£100 + 20");
	form.says("= £120.00");
	form.taps(&["Delete last digit", "Delete last digit"]);
	form.says("£100 +");
	// The last of two signs in a row wins.
	form.taps(&["Times", "Minus", "5"]);
	form.says("£100 − 5");
	form.taps(&["Delete last digit", "Delete last digit", "Divide by", "4"]);
	form.says("= £25.00");
	form.taps(&["Done"]);
	assert_eq!(form.text(), "25.00");
	assert_eq!(form.saved(), [Ok(2_500)]);
}

#[test]
fn an_unfinished_sum_keeps_the_keypad_open_and_says_why() {
	let mut form = Form::new(pounds(Sign::Unsigned), "", false);
	form.taps(&["5", "Plus", "Done"]);
	form.says("Finish the sum, or delete the last sign.");
	assert_eq!(form.text(), "5+");
	assert_eq!(form.saved(), []);
	form.taps(&["1", "Done"]);
	assert_eq!(form.saved(), [Ok(600)]);
}

#[test]
fn a_hardware_keyboard_types_a_sum_into_the_keypads_figure() {
	let mut form = Form::new(pounds(Sign::Unsigned), "", false);
	let id = node(&form.tester, "Amount £0");
	for key in ["9", "*", "3", "Enter"] {
		let event = NativeEvent::Key(KeyPress::new(key));
		form.tester.surface().dispatch_event(id, &event);
		form.tester.pump();
	}
	assert_eq!(form.saved(), [Ok(2_700)]);
}

#[test]
fn the_sign_control_changes_the_whole_amount() {
	let mut form = Form::new(pounds(Sign::Signed), "", false);
	form.taps(&["9", "Plus", "1", "Make the amount negative"]);
	assert_eq!(form.text(), "-10.00");
	form.taps(&["Make the amount positive"]);
	assert_eq!(form.text(), "10.00");
	// A minus on an empty keypad is the amount's own sign.
	let mut form = Form::new(pounds(Sign::Signed), "", false);
	form.taps(&["Minus", "5"]);
	form.says("−£5");
	form.taps(&["Save"]);
	assert_eq!(form.saved(), [Ok(-500)]);
}

/// The keys keep their size and place while a sum is typed: digits at least
/// as large as a touch target, and the result on a line of its own.
#[test]
fn the_keypad_holds_still_and_keeps_its_targets_on_the_narrowest_phone() {
	for width in [320.0, 390.0] {
		let mut form = Form::new(pounds(Sign::Unsigned), "", false);
		form.tester.resize(width, 844.0).unwrap();
		form.tester.pump();
		// A result fits the height the figure has always had.
		let figure = Finder::aria_role(Role::TextBox, "Amount £0");
		assert_eq!(form.tester.find(&figure).unwrap().frame.height, 48.0);
		let before = form.tester.find(&button("5")).unwrap().frame;
		assert!(before.width >= 60.0 && before.height >= 44.0, "{before:?}");
		form.taps(&["1", "0", "Plus", "5"]);
		assert_eq!(form.tester.find(&button("5")).unwrap().frame, before);
		let done = form.tester.find(&Finder::test_id("keypad-done")).unwrap();
		assert!(done.frame.height >= 44.0);
		assert_ne!(done.props.aria().tab_index, Some(-1));
	}
}

#[test]
fn a_tablets_keyboard_has_a_point_only_where_the_number_does() {
	for (code, keyboard) in [
		("GBP", Keyboard::Decimal),
		("JPY", Keyboard::Number),
		("XXX", Keyboard::Decimal),
	] {
		assert_eq!(Kind::money(code, Sign::Unsigned).keyboard(), keyboard);
	}
	assert_eq!(Kind::count().keyboard(), Keyboard::Number);
	assert_eq!(Kind::percent(Sign::Unsigned).keyboard(), Keyboard::Decimal);
}

/// A form reads the text on its own, so the figure a sum works from is
/// written into it, while the field goes on showing what was typed.
#[test]
fn the_form_is_sent_a_sum_that_stands_alone() {
	let mut form = Form::new(pounds(Sign::Unsigned), "100", true);
	form.type_over("+50");
	assert_eq!(form.text(), "100.00+50");
	assert_eq!(amount(&form.text(), 2, false), Some(15_000));
	let shown = form.tester.find(&Form::input()).unwrap();
	assert_eq!(shown.props.value.as_deref(), Some("+50"));

	assert_eq!(whole("12*2"), Some(24));
	assert_eq!(whole("12"), Some(12));
	assert_eq!(whole("1.5"), None);
	assert_eq!(amount("-5", 2, false), None);
	assert_eq!(amount("-5+2", 2, true), Some(-300));
	let rate = Kind::number(10, Sign::Unsigned, "");
	assert_eq!(worked_out("1/8", &rate), "0.125");
	assert_eq!(worked_out(" 1.25 ", &rate), "1.25");
	let comma = pounds(Sign::Unsigned).with_decimal_comma();
	assert_eq!(comma.value("1,50+2", 0), Ok(350));
	assert_eq!(comma.value("1,000.50", 0), Err(Problem::Invalid));
}

/// A part of a screen that updates on its own cannot find the width itself
/// in a browser, so it goes by the one the app was drawn at.
#[test]
fn a_part_that_updates_on_its_own_knows_the_windows_width() {
	let owner = Owner::new();
	owner.with(|| {
		for (width, wide_window) in [(1024.0, true), (390.0, false)] {
			crate::navigation::TEST_WIDTH.set(width);
			watch();
			crate::navigation::TEST_WIDTH.set(if wide_window { 390.0 } else { 1024.0 });
			assert_eq!(wide(), wide_window);
		}
	});
}

/// On a coloured row, what a sum comes to sits inside the tag, with the
/// figure and its step buttons, and the tag is no taller for it.
#[test]
fn a_tag_holds_what_its_sum_comes_to() {
	hide_amounts_for_test(false);
	crate::navigation::TEST_WIDTH.set(1024.0);
	let drawn = |text: &'static str| {
		let owner = Owner::new();
		let state = owner.with(ScreenState::new);
		WidgetTester::new(
			move || {
				owner.with(|| {
					state.provide();
					state.build(|| {
						let kind = Kind::money("GBP", Sign::Unsigned);
						let field = NumberField::of(&"tag", kind, text, |_| {});
						let tag = field.tag(LABEL, text, "£/month", crate::theme::TEAL.pen, "tag");
						View()
							.class("p-4")
							.child(View().test_id("tag").class("w-36").child(tag))
					})
				})
			},
			1024.0,
			844.0,
		)
		.unwrap()
	};
	let frame = |tester: &WidgetTester, id: &str| tester.get(&Finder::test_id(id)).unwrap().frame;
	let summing = drawn("100+50");
	let tag = frame(&summing, "tag");
	summing.get_by_text("= £150.00").unwrap();
	for part in ["number-result", "number-step-up", "number-step-down"] {
		let part_frame = frame(&summing, part);
		assert!(
			part_frame.x >= tag.x
				&& part_frame.y >= tag.y
				&& part_frame.x + part_frame.width <= tag.x + tag.width
				&& part_frame.y + part_frame.height <= tag.y + tag.height,
			"{part} {part_frame:?} is not inside {tag:?}"
		);
	}
	assert_eq!(tag.height, frame(&drawn("100"), "tag").height);
}
