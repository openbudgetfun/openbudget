//! A playable envelope budget for people who have not signed up yet.
//!
//! A note of money waits above three envelopes. Each press moves one slice of
//! it into an envelope until every unit has a job. The state is local to the
//! screen: nothing is sent, saved, or tied to an account.
use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::KeyPress;
use leptoskit::native::Role;
use leptoskit::native::motion::Motion;
use leptoskit::native::motion::Pose;
use leptoskit::native::motion::Spring;
use leptoskit::prelude::*;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::HighlightKind;
use leptoskit_skribble::Shape;
use leptoskit_skribble::Tone;
use leptoskit_skribble::WiredHighlight;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::Canvas;
use leptoskit_skribble::skribble_core::Ink;
use leptoskit_skribble::skribble_core::InkDrawing;
use leptoskit_skribble::skribble_core::InkShape;
use leptoskit_skribble::skribble_core::Scribble;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;

use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::theme::BALLPOINT;
use crate::theme::BODY;
use crate::theme::CATEGORY_ACCENTS;
use crate::theme::CONTROL;
use crate::theme::DISPLAY;
use crate::theme::ENVELOPE_OPEN;
use crate::theme::FIGURES;
use crate::theme::FUNDED_MARKER;
use crate::theme::MIST_2;
use crate::theme::NOTHING_LEFT_MARKER;
use crate::theme::OPENBUDGET;

/// The envelopes the visitor fills, in order.
pub(crate) const ENVELOPES: [&str; 3] = ["Rent", "Food", "Fun"];

/// How many equal slices the arriving money is cut into.
const SLICES: u8 = 5;

/// The arriving money, in major units of the visitor's currency.
const ARRIVING: i64 = 100;

/// Which envelope holds how many slices. Every slice is either still waiting
/// or in exactly one envelope, so the parts always add up to the whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Jobs {
	given: [u8; ENVELOPES.len()],
	/// The envelope that received the latest slice, for its entrance.
	latest: Option<usize>,
}

impl Jobs {
	/// Slices still waiting for a job.
	pub(crate) fn waiting(self) -> u8 {
		SLICES - self.given.iter().sum::<u8>()
	}

	/// Slices in the envelope at `index`.
	pub(crate) fn held(self, index: usize) -> u8 {
		self.given[index]
	}

	pub(crate) fn is_done(self) -> bool {
		self.waiting() == 0
	}

	/// Moves one waiting slice into the envelope at `index`, if any is left.
	#[must_use]
	/// The envelopes given money so far.
	pub(crate) fn play(self) -> crate::services::setup::SketchPlay {
		crate::services::setup::SketchPlay {
			envelopes: ENVELOPES
				.iter()
				.zip(self.given)
				.filter(|(_, held)| *held > 0)
				.map(|(name, _)| (*name).to_owned())
				.collect(),
		}
	}

	pub(crate) fn give(mut self, index: usize) -> Self {
		if !self.is_done() && index < ENVELOPES.len() {
			self.given[index] += 1;
			self.latest = Some(index);
		}
		self
	}
}

/// The currency the demonstration counts in and the size of one slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Money {
	code: &'static str,
	slice_minor: i64,
}

impl Money {
	pub(crate) fn new(code: &'static str) -> Self {
		let unit = 10_i64.pow(u32::from(currency_decimals_for_code(code)));
		Self {
			code,
			slice_minor: ARRIVING * unit / i64::from(SLICES),
		}
	}

	/// `slices` slices, formatted as the rest of the app formats money.
	pub(crate) fn slices(self, slices: u8) -> String {
		format_minor_for_code(self.slice_minor * i64::from(slices), self.code)
	}

	/// The minor units in `slices` slices.
	#[cfg(test)]
	pub(crate) fn minor(self, slices: u8) -> i64 {
		self.slice_minor * i64::from(slices)
	}

	/// "Every pound has a job." in the visitor's currency.
	fn finished(self) -> String {
		every_unit_has_a_job(self.code)
	}
}

/// The everyday name of one unit of the currency `code`, when it has one:
/// "pound", "dollar", "naira".
pub(crate) fn unit_name(code: &str) -> Option<&'static str> {
	Some(match code {
		"GBP" => "pound",
		"EUR" => "euro",
		"USD" | "CAD" | "AUD" | "NZD" | "SGD" | "HKD" => "dollar",
		"JPY" => "yen",
		"NGN" => "naira",
		"INR" => "rupee",
		"ZAR" => "rand",
		_ => return None,
	})
}

/// "Every pound has a job." in the currency `code`, when it has a common
/// everyday name, and "All of it has a job." otherwise.
pub(crate) fn every_unit_has_a_job(code: &str) -> String {
	match unit_name(code) {
		Some(unit) => format!("Every {unit} has a job."),
		None => "All of it has a job.".to_owned(),
	}
}

/// "Give every pound a job" in the currency `code`, and "Give all of it a
/// job" when it has no everyday name.
pub(crate) fn give_every_unit_a_job(code: &str) -> String {
	match unit_name(code) {
		Some(unit) => format!("Give every {unit} a job"),
		None => "Give all of it a job".to_owned(),
	}
}

/// The currency a visitor most likely thinks in, from a region subtag such
/// as `GB` in `en-GB`. Regions outside the most common currencies count in
/// pounds, as does a host that exposes no locale.
pub(crate) fn currency_for_region(region: Option<&str>) -> &'static str {
	let Some(region) = region else {
		return "GBP";
	};
	match region.to_ascii_uppercase().as_str() {
		"US" => "USD",
		"AT" | "BE" | "CY" | "DE" | "EE" | "ES" | "FI" | "FR" | "GR" | "HR" | "IE" | "IT"
		| "LT" | "LU" | "LV" | "MT" | "NL" | "PT" | "SI" | "SK" => "EUR",
		"JP" => "JPY",
		"NG" => "NGN",
		"CA" => "CAD",
		"AU" => "AUD",
		"NZ" => "NZD",
		"CH" => "CHF",
		"SE" => "SEK",
		"NO" => "NOK",
		"DK" => "DKK",
		"PL" => "PLN",
		"CN" => "CNY",
		"HK" => "HKD",
		"SG" => "SGD",
		"KR" => "KRW",
		"IN" => "INR",
		"AE" => "AED",
		"ZA" => "ZAR",
		"KE" => "KES",
		"GH" => "GHS",
		"BR" => "BRL",
		"MX" => "MXN",
		_ => "GBP",
	}
}

/// Extracts the uppercased BCP-47 region subtag (such as `GB` from `en-GB`
/// or `HK` from `zh-Hant-HK`).
#[cfg(any(test, all(target_arch = "wasm32", feature = "web")))]
fn bcp47_region(tag: &str) -> Option<String> {
	let mut subtags = tag.trim().split(['-', '_']);
	let language = subtags.next()?;
	if !(2..=8).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_alphabetic()) {
		return None;
	}
	let mut extlangs = 0u8;
	let mut saw_script = false;
	for subtag in subtags {
		let len = subtag.len();
		if len == 2 && subtag.bytes().all(|b| b.is_ascii_alphabetic()) {
			return Some(subtag.to_ascii_uppercase());
		}
		if len == 3 && subtag.bytes().all(|b| b.is_ascii_digit()) {
			return Some(subtag.to_owned());
		}
		if !saw_script && len == 4 && subtag.bytes().all(|b| b.is_ascii_alphabetic()) {
			saw_script = true;
			continue;
		}
		if !saw_script
			&& extlangs < 3
			&& len == 3
			&& subtag.bytes().all(|b| b.is_ascii_alphabetic())
		{
			extlangs += 1;
			continue;
		}
		return None;
	}
	None
}

/// The region of the browser's preferred language. Only the browser exposes
/// one to this app; native hosts and the server answer `None`.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) fn host_region() -> Option<String> {
	let navigator = js_sys::Reflect::get(&js_sys::global(), &"navigator".into()).ok()?;
	let language = js_sys::Reflect::get(&navigator, &"language".into())
		.ok()?
		.as_string()?;
	bcp47_region(&language)
}

/// Keeps what was played for the session: it is offered as the first
/// categories after signing up.
fn remember_play(jobs: Jobs) {
	if let Some(session) = crate::services::session::current() {
		session.setup().sketch.set(Some(jobs.play()));
	}
}

/// The playable sketch: the arriving money, the envelopes, and the finished
/// note with its way to start again.
pub(crate) fn envelope_demo() -> Element {
	let jobs = remember(Jobs::default);
	let currency = remember(|| "GBP");
	// The server renders pounds; the browser switches to its own currency
	// once the page is live, so hydration sees the markup it expects.
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	remember(move || {
		crate::services::tasks::spawn(async move {
			let code = currency_for_region(host_region().as_deref());
			if code != currency.get_untracked() {
				currency.set(code);
			}
		});
	});
	let to_again = FocusRequest::new();
	let to_first = FocusRequest::new();
	let state = jobs.get();
	let money = Money::new(currency.get());

	let envelopes = ENVELOPES.iter().enumerate().map(|(index, name)| {
		let give = move || {
			let next = jobs.get_untracked().give(index);
			jobs.set(next);
			remember_play(next);
			if next.is_done() {
				to_again.request();
			}
		};
		let envelope =
			envelope(index, name, state, money)
				.on_press(give)
				.on_key(move |key: &KeyPress| {
					if matches!(key.key.as_str(), "Enter" | " ") {
						give();
						EventOutcome::Handled
					} else {
						EventOutcome::Unhandled
					}
				});
		if index == 0 {
			envelope.focus_on(to_first)
		} else {
			envelope
		}
	});
	let again = move || {
		jobs.set(Jobs::default());
		remember_play(Jobs::default());
		to_first.request();
	};

	View()
		.role(Role::Group)
		.aria_label(format!("Try it: give {} a job", money.slices(SLICES)))
		.class(BODY)
		.class("w-full gap-4 lg:gap-6")
		.test_id("envelope-demo")
		.child(note(state, money, again, to_again))
		.child(
			View()
				.class("w-full flex-row items-start gap-3 md:gap-4 lg:gap-6")
				.children(envelopes),
		)
}

/// What is still waiting for a job, or the finished line once nothing is.
fn note(
	jobs: Jobs,
	money: Money,
	again: impl Fn() + Send + Sync + 'static,
	to_again: FocusRequest,
) -> Element {
	let waiting = jobs.waiting();
	// One live region in both states, so screen readers hear each change.
	let status = View().role(Role::Status).class("gap-1");
	let frame = View().class("min-h-[104px] gap-2 lg:min-h-[136px]");

	if jobs.is_done() {
		let stamp = Ink::outline(
			InkShape::Ellipse,
			Canvas::new(48.0, 48.0).inset(3.0),
			6,
			OPENBUDGET,
		)
		.outlined(OPENBUDGET.on_marker())
		.filled(FillStyle::Solid, FUNDED_MARKER);
		let tick = Ink::outline(InkShape::Check, Canvas::new(48.0, 48.0), 7, OPENBUDGET)
			.outlined(OPENBUDGET.on_marker());
		return frame
			.child(
				status.child(
					View()
						.class("flex-row items-center gap-3")
						.child(
							View()
								.aria_hidden(true)
								.class("size-12 shrink-0 lg:size-16")
								.child(layer(&stamp.drawing()))
								.child(layer(&tick.drawing())),
						)
						.child(
							View()
								.class("min-w-0 flex-1 gap-0.5")
								.child(
									WiredHighlight::builder()
										.theme(OPENBUDGET)
										.kind(HighlightKind::Marker)
										.color(FUNDED_MARKER)
										.seed(37)
										.children(Fragment::new().with(
											Text(money.finished()).class(DISPLAY).class(
												"px-1 text-2xl leading-8 lg:text-3xl lg:leading-10",
											),
										))
										.build()
										.test_id("demo-finished-line"),
								)
								.child(
									Text("That is the whole idea.").class("text-base lg:text-lg"),
								),
						),
				),
			)
			.child(
				calm::action("Start again")
					.class("self-start")
					.focus_on(to_again)
					.on_press(again),
			);
	}

	let figure = WiredHighlight::builder()
		.theme(OPENBUDGET)
		.kind(HighlightKind::Marker)
		.color(FUNDED_MARKER)
		.seed(31)
		.children(
			Fragment::new().with(Text(money.slices(waiting)).class(FIGURES).class(
				"text-[1.75rem] leading-9 md:text-[2rem] lg:text-[2.75rem] lg:leading-[3.25rem]",
			)),
		)
		.build();
	let slips = (0..SLICES).map(|slot| slip(slot < waiting, i64::from(slot)));

	frame
		.child(
			status.child(
				View()
					.class("flex-row flex-wrap items-end gap-x-2")
					.child(figure)
					.child(Text("to give a job").class("pb-2 text-lg lg:text-xl")),
			),
		)
		.child(
			View()
				.aria_hidden(true)
				.class("flex-row gap-1.5")
				.children(slips),
		)
		.children((waiting == SLICES).then(|| nudge(money)))
}

/// The handwritten note pointing at the first envelope until it is pressed.
/// It hangs its arrow into the gap above the envelopes, so the layout does
/// not move when it goes.
fn nudge(money: Money) -> Element {
	View()
		.class("relative self-start")
		.test_id("demo-nudge")
		.child(
			Text(format!("Pick an envelope to give it {}.", money.slices(1)))
				.class(tone_class("text", BALLPOINT))
				.class("text-base font-medium lg:text-lg"),
		)
		.child(
			View()
				.aria_hidden(true)
				.class("absolute -bottom-7 left-14 size-7 lg:left-20")
				.child(Icon::Nudge.draw("size-7", BALLPOINT)),
		)
}

/// One green note in the waiting pile, or the grey place it left.
fn slip(waiting: bool, seed: i64) -> Element {
	let place = View().class("h-6 w-10 lg:h-8 lg:w-14").test_id(if waiting {
		"demo-note"
	} else {
		"demo-note-gap"
	});
	if waiting {
		return place.child(layer(&note_drawing(50 + seed)));
	}
	let gap = Scribble {
		fill_style: FillStyle::Solid,
		fill: NOTHING_LEFT_MARKER,
		stroke: CONTROL,
		theme: OPENBUDGET,
		seed: 50 + seed,
		..Scribble::new(40.0, 24.0, vec![Shape::rectangle(3.0, 3.0, 34.0, 18.0)])
	}
	.drawing()
	.expect("the gap shape is valid");
	place.child(layer(&gap))
}

/// The pressable envelope: notes rising out of its pocket as it fills, and
/// its name and amount written on the front, as on a real cash envelope.
fn envelope(index: usize, name: &str, jobs: Jobs, money: Money) -> Element {
	let held = jobs.held(index);
	let holds = money.slices(held);
	let label = if jobs.is_done() {
		format!("{name} holds {holds}.")
	} else {
		format!("Put {} in {name}. {name} holds {holds}.", money.slices(1))
	};
	let seed = 100 * index as i64;
	let notes = (0..held).map(|slot| {
		let note = banknote(slot, seed + i64::from(slot));
		if jobs.latest == Some(index) && slot + 1 == held {
			note.motion(
				Motion::enter(Pose::new().y(-40.0).opacity(0.0).rotate(-6.0))
					.spring(Spring::GENTLE),
			)
		} else {
			note
		}
	});
	let front = envelope_front(held);
	let front_ink = OPENBUDGET.on(front);
	let accent = CATEGORY_ACCENTS[index];

	Pressable(name.to_owned())
		.aria_label(label)
		.enabled(!jobs.is_done())
		// Native hover may only change colour, so a pointer resting on an
		// envelope lays a soft tile behind it; a press still shrinks it. The
		// tile stays square: rounding clips on the web, and would clip the
		// focus ring with it.
		.class("relative min-w-0 flex-1 aspect-square active:scale-95")
		.class(tone_class("hover:bg", MIST_2))
		.test_id(format!("envelope-{}", name.to_lowercase()))
		.child(sketch(envelope_back(front), front, seed + 1))
		.child(sketch(envelope_lining(accent), accent, seed + 3))
		.children(notes)
		.child(sketch(envelope_pocket(front), front, seed + 2))
		.child(
			View()
				.aria_hidden(true)
				.class(
					"absolute left-[6%] right-[6%] top-[42%] bottom-[5%] items-center justify-center gap-0.5",
				)
				.child(
					View()
						.class("flex-row items-center gap-1.5 lg:gap-2")
						.child(stamp(index, accent))
						.child(
							Text(name.to_owned())
								.class(tone_class("text", front_ink))
								.class(
									"text-sm font-semibold leading-5 md:text-base lg:text-lg lg:leading-6",
								),
						),
				)
				.child(
					Text(holds)
						.class(tone_class("text", front_ink))
						.class(FIGURES)
						.class("text-sm leading-5 md:text-base lg:text-xl lg:leading-7")
						.motion(
							Motion::enter(Pose::new().scale(1.3))
								.spring(Spring::BOUNCY)
								.key(u64::from(held)),
						),
				),
		)
}

/// The nominal envelope the shapes are drawn on; the square box keeps it.
const ENVELOPE: f32 = 120.0;

/// An envelope's paper: the funded highlighter once it holds money, and an
/// open, waiting paper while it is empty (lighter than the ground in dark),
/// so an empty envelope invites a press rather than looking switched off.
pub(crate) fn envelope_front(held: u8) -> Tone {
	if held > 0 {
		FUNDED_MARKER
	} else {
		ENVELOPE_OPEN
	}
}

/// Hand-drawn Skribble vector icon for each landing envelope stamp: house for
/// Rent, basket for Food, star for Fun — matching the print ink aesthetic.
fn stamp_drawing(index: usize, ink: Tone) -> InkDrawing {
	let mut drawing = InkDrawing::new(24.0, 24.0, leptoskit_skribble::skribble_core::InkScaling::Fit);
	let paths: &[&str] = match index {
		// House (Rent)
		0 => &[
			"M3.5 11.5 L12 4.2 L20.5 11.5",
			"M6 10.5 L6 19.5 L18 19.5 L18 10.5",
			"M10.2 19.5 L10.2 14.3 L13.8 14.3 L13.8 19.5",
		],
		// Shopping basket (Food)
		1 => &[
			"M4 10.2 L20 10.2 L18.2 19.2 L5.8 19.2 Z",
			"M8.2 10.2 L10.4 4.8",
			"M15.8 10.2 L13.6 4.8",
			"M9.4 13 L9.9 16.8",
			"M14.6 13 L14.1 16.8",
		],
		// 5-point star (Fun)
		_ => &[
			"M12 3.8 L14.3 9.1 L20.1 9.7 L15.7 13.6 L17.0 19.4 L12 16.3 L7.0 19.4 L8.3 13.6 L3.9 9.7 L9.7 9.1 Z",
		],
	};
	for path in paths {
		drawing.push_stroke((*path).to_owned(), ink, 2.0);
	}
	drawing
}

/// The hand-drawn stamp on its frame in the envelope's accent.
fn stamp(index: usize, accent: Tone) -> Element {
	let ink = OPENBUDGET.on(accent);
	View()
		.class(
			"size-7 shrink-0 items-center justify-center rounded-md border-2 md:size-8 lg:size-11",
		)
		.class(tone_class("bg", accent))
		.class(tone_class("border", ink))
		.test_id("envelope-stamp")
		.child(
			View()
				.class("relative size-4 md:size-5 lg:size-6")
				.child(layer(&stamp_drawing(index, ink))),
		)
}

/// The lining inside the open flap, in the envelope's accent: the one place
/// on the envelope that colour shows, so the body stays green or open paper.
fn envelope_lining(accent: Tone) -> Scribble {
	Scribble {
		fill_style: FillStyle::Solid,
		fill: accent,
		..Scribble::new(
			ENVELOPE,
			ENVELOPE,
			vec![Shape::polygon([(22.0, 41.0), (60.0, 21.0), (98.0, 41.0)])],
		)
	}
}

/// The open flap behind the notes, in the same paper as the pocket.
fn envelope_back(front: Tone) -> Scribble {
	Scribble {
		fill_style: FillStyle::Solid,
		fill: front,
		..Scribble::new(
			ENVELOPE,
			ENVELOPE,
			vec![Shape::polygon([(8.0, 44.0), (60.0, 14.0), (112.0, 44.0)])],
		)
	}
}

/// The pocket in front of the notes, filled so it hides their lower half.
/// It is left plain so the name and amount written on it stay clear.
fn envelope_pocket(front: Tone) -> Scribble {
	Scribble {
		fill_style: FillStyle::Solid,
		fill: front,
		..Scribble::new(
			ENVELOPE,
			ENVELOPE,
			vec![Shape::rectangle(4.0, 43.0, 112.0, 73.0)],
		)
	}
}

/// `scribble` drawn over its whole parent, outlined at full strength in the
/// ink that reads on `paper`: dark ink on green or white, light ink on the
/// open slate of a dark-mode envelope.
fn sketch(scribble: Scribble, paper: Tone, seed: i64) -> Element {
	let scribble = Scribble {
		seed,
		stroke: OPENBUDGET.on(paper),
		theme: OPENBUDGET,
		..scribble
	};
	layer(&scribble.drawing().expect("the envelope shapes are valid"))
}

/// A plain note: a frame around a portrait, washed in soft mint and outlined in
/// emerald ink so the bill reads like printed paper in both light and dark.
fn note_drawing(seed: i64) -> InkDrawing {
	let fill = crate::theme::MINT.wash;
	let pen = crate::theme::MINT.pen;
	let mut drawing = Scribble {
		fill_style: FillStyle::Solid,
		fill,
		stroke: pen,
		theme: OPENBUDGET,
		seed,
		..Scribble::new(70.0, 40.0, vec![Shape::rectangle(2.0, 2.0, 66.0, 36.0)])
	}
	.drawing()
	.expect("the note body is valid");
	let medallion = Scribble {
		fill_style: FillStyle::Solid,
		fill,
		stroke: pen,
		theme: OPENBUDGET,
		seed: seed + 1,
		..Scribble::new(
			70.0,
			40.0,
			vec![Shape::Circle {
				x: 35.0,
				y: 20.0,
				diameter: 15.0,
			}],
		)
	}
	.drawing()
	.expect("the note medallion is valid");
	drawing.paths.extend(medallion.paths);
	drawing
}

/// Where each note stands in the pocket: fanned so every one shows.
const FAN: [&str; SLICES as usize] = [
	"left-[21%] top-[18%]",
	"left-[10%] top-[13%] -rotate-6",
	"left-[32%] top-[9%] rotate-6",
	"left-[15%] top-[5%] -rotate-3",
	"left-[27%] top-[1%] rotate-3",
];

/// One green note in the pocket, in its place in the fan.
fn banknote(slot: u8, seed: i64) -> Element {
	View()
		.class("absolute h-[34%] w-[58%]")
		.class(FAN[usize::from(slot)])
		.child(layer(&note_drawing(seed)))
}

#[cfg(test)]
mod tests {
	use leptoskit::remember::ScreenState;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use leptoskit::reactive::Owner;

	use super::*;

	fn mount(width: f32, height: f32) -> WidgetTester {
		let owner = Owner::new();
		let screen = owner.with(ScreenState::new);
		WidgetTester::new(
			move || {
				owner.with(|| {
					screen.provide();
					screen.build(envelope_demo)
				})
			},
			width,
			height,
		)
		.unwrap()
	}

	fn envelope_named(name: &str) -> Finder {
		Finder::test_id(format!("envelope-{}", name.to_lowercase()))
	}

	fn accessible_name(tester: &WidgetTester, name: &str) -> String {
		tester
			.find(&envelope_named(name))
			.unwrap()
			.props
			.accessible_name()
			.unwrap()
			.to_owned()
	}

	#[test]
	fn every_order_of_presses_keeps_the_whole_amount() {
		let money = Money::new("GBP");
		let whole = money.minor(SLICES);
		assert_eq!(whole, 10_000);
		// Every sequence of five presses, including presses after the end.
		for code in 0..3_u32.pow(7) {
			let mut jobs = Jobs::default();
			let mut rest = code;
			for _ in 0..7 {
				jobs = jobs.give((rest % 3) as usize);
				rest /= 3;
				let held: i64 = (0..ENVELOPES.len())
					.map(|i| money.minor(jobs.held(i)))
					.sum();
				assert_eq!(held + money.minor(jobs.waiting()), whole, "{jobs:?}");
			}
			assert!(jobs.is_done());
		}
		assert_eq!(Jobs::default().give(ENVELOPES.len()), Jobs::default());
	}

	#[test]
	fn slices_use_each_currency_precision() {
		assert_eq!(Money::new("GBP").slices(1), "£20.00");
		assert_eq!(Money::new("JPY").slices(SLICES), "¥100");
		assert_eq!(Money::new("KWD").minor(SLICES), 100_000);
		assert_eq!(currency_for_region(None), "GBP");
		assert_eq!(currency_for_region(Some("us")), "USD");
		assert_eq!(currency_for_region(Some("DE")), "EUR");
		assert_eq!(currency_for_region(Some("AQ")), "GBP");
		assert_eq!(Money::new("USD").finished(), "Every dollar has a job.");
		assert_eq!(Money::new("CHF").finished(), "All of it has a job.");
		assert_eq!(bcp47_region("en-GB").as_deref(), Some("GB"));
		assert_eq!(bcp47_region("en-us").as_deref(), Some("US"));
		assert_eq!(bcp47_region("en_ng").as_deref(), Some("NG"));
		assert_eq!(bcp47_region("zh-Hant-HK").as_deref(), Some("HK"));
		assert_eq!(bcp47_region("zh-yue-Hant-HK").as_deref(), Some("HK"));
		assert_eq!(bcp47_region("es-419").as_deref(), Some("419"));
		assert_eq!(bcp47_region("de-CH-1996").as_deref(), Some("CH"));
		assert_eq!(bcp47_region("en"), None);
		assert_eq!(bcp47_region("en-Latn"), None);
		assert_eq!(bcp47_region("en-x-gb"), None);
		assert_eq!(bcp47_region("en-u-ca-gregory"), None);
		assert_eq!(bcp47_region(""), None);
		assert_eq!(bcp47_region("12-GB"), None);
	}

	#[test]
	fn giving_every_slice_finishes_and_start_again_resets() {
		let mut tester = mount(390.0, 844.0);
		let status = Finder::aria_role(Role::Status, "£100.00 to give a job");
		tester.get(&status).unwrap();
		tester
			.get_by_text("Pick an envelope to give it £20.00.")
			.unwrap();
		assert_eq!(
			accessible_name(&tester, "Rent"),
			"Put £20.00 in Rent. Rent holds £0.00."
		);
		let nudge = Finder::test_id("demo-nudge");
		tester.get(&nudge).unwrap();

		for (name, left) in [
			("Rent", "£80.00"),
			("Rent", "£60.00"),
			("Food", "£40.00"),
			("Fun", "£20.00"),
		] {
			tester.tap(&envelope_named(name)).unwrap();
			tester
				.get(&Finder::aria_role(
					Role::Status,
					format!("{left} to give a job"),
				))
				.unwrap();
			assert!(
				tester.query(&nudge).unwrap().is_none(),
				"the note pointing at an envelope goes after the first press"
			);
		}
		assert_eq!(
			accessible_name(&tester, "Rent"),
			"Put £20.00 in Rent. Rent holds £40.00."
		);
		assert_eq!(
			accessible_name(&tester, "Food"),
			"Put £20.00 in Food. Food holds £20.00."
		);

		tester.tap(&envelope_named("Food")).unwrap();
		tester
			.get(&Finder::aria_role(
				Role::Status,
				"Every pound has a job. That is the whole idea.",
			))
			.unwrap();
		assert!(tester.query_by_text("to give a job").unwrap().is_none());
		assert_eq!(accessible_name(&tester, "Rent"), "Rent holds £40.00.");
		assert_eq!(accessible_name(&tester, "Food"), "Food holds £40.00.");
		assert_eq!(accessible_name(&tester, "Fun"), "Fun holds £20.00.");
		assert!(
			tester.tap(&envelope_named("Fun")).is_err(),
			"a finished budget has nothing left to give"
		);

		tester
			.tap(&Finder::aria_role(Role::Button, "Start again"))
			.unwrap();
		tester.get(&status).unwrap();
		tester.get(&nudge).unwrap();
		for name in ENVELOPES {
			assert_eq!(
				accessible_name(&tester, name),
				format!("Put £20.00 in {name}. {name} holds £0.00.")
			);
		}
	}

	#[test]
	fn the_keyboard_can_finish_the_budget() {
		let mut tester = mount(390.0, 844.0);
		for (index, key) in ["Enter", " ", "Enter", " ", "Enter"]
			.into_iter()
			.enumerate()
		{
			let name = ENVELOPES[index % ENVELOPES.len()];
			tester
				.press_key(&envelope_named(name), KeyPress::new(key))
				.unwrap();
		}
		tester
			.get(&Finder::aria_role(
				Role::Status,
				"Every pound has a job. That is the whole idea.",
			))
			.unwrap();
		assert!(
			tester
				.press_key(&envelope_named("Rent"), KeyPress::new("Tab"))
				.is_err(),
			"other keys pass through to the platform"
		);
		assert_eq!(accessible_name(&tester, "Rent"), "Rent holds £40.00.");
		assert_eq!(accessible_name(&tester, "Fun"), "Fun holds £20.00.");
	}

	/// Every colour painted anywhere in `element` in one appearance.
	fn colours(element: &Element, dark: bool) -> Vec<leptoskit::native::Color> {
		fn walk(element: &Element, found: &mut Vec<leptoskit::native::Color>) {
			found.extend(element.props.color);
			found.extend(element.props.background);
			for child in &element.children {
				walk(child, found);
			}
		}
		let resolved = element.resolved(&leptoskit::native::tailwind::StyleContext {
			dark,
			..Default::default()
		});
		let mut found = Vec::new();
		walk(&resolved, &mut found);
		found
	}

	#[test]
	fn funded_envelopes_and_notes_carry_fills_in_both_appearances() {
		use leptoskit_skribble::colorway::Appearance;
		use leptoskit_skribble::ink::color;

		let money = Money::new("GBP");
		let jobs = Jobs::default().give(0).give(0);
		let done = jobs.give(1).give(1).give(2);
		let owner = Owner::new();
		for appearance in Appearance::ALL {
			let dark = appearance == Appearance::Dark;
			let paint = |tone: Tone| color(tone.get(appearance));

			let rent = colours(&envelope(0, "Rent", jobs, money), dark);
			assert!(
				rent.contains(&paint(FUNDED_MARKER)),
				"{appearance:?} Rent is filled"
			);
			assert!(
				rent.contains(&paint(crate::theme::MINT.pen)),
				"{appearance:?} Rent holds green notes"
			);
			assert!(
				rent.contains(&paint(OPENBUDGET.on(FUNDED_MARKER))),
				"{appearance:?} amount ink"
			);

			let food = colours(&envelope(1, "Food", jobs, money), dark);
			assert!(
				food.contains(&paint(ENVELOPE_OPEN)),
				"{appearance:?} Food is open paper"
			);
			assert!(
				food.contains(&paint(OPENBUDGET.on(ENVELOPE_OPEN))),
				"{appearance:?} Food is outlined and labelled at full strength"
			);
			assert!(
				!food.contains(&paint(FUNDED_MARKER))
					&& !food.contains(&paint(NOTHING_LEFT_MARKER)),
				"{appearance:?} Food is neither funded nor greyed out"
			);
			for (index, name) in ENVELOPES.iter().enumerate() {
				assert!(
					colours(&envelope(index, name, Jobs::default(), money), dark)
						.contains(&paint(CATEGORY_ACCENTS[index])),
					"{appearance:?} {name} carries its accent on the lining and stamp"
				);
			}

			assert!(colours(&slip(true, 0), dark).contains(&paint(crate::theme::MINT.pen)));
			assert!(colours(&slip(false, 0), dark).contains(&paint(NOTHING_LEFT_MARKER)));

			let waiting = owner.with(|| note(jobs, money, || {}, FocusRequest::new()));
			assert!(
				colours(&waiting, dark).contains(&paint(FUNDED_MARKER)),
				"{appearance:?} the amount to give a job sits on a swipe"
			);
			let finished = owner.with(|| note(done, money, || {}, FocusRequest::new()));
			assert!(
				colours(&finished, dark).contains(&paint(FUNDED_MARKER)),
				"{appearance:?} the finished line is highlighted"
			);
			for (index, name) in ENVELOPES.iter().enumerate() {
				assert!(
					colours(&envelope(index, name, done, money), dark)
						.contains(&paint(FUNDED_MARKER)),
					"{appearance:?} {name} is funded at the end"
				);
			}
		}
	}

	#[test]
	fn envelopes_keep_their_touch_targets_on_a_small_phone() {
		let tester = mount(288.0, 568.0);
		for name in ENVELOPES {
			let frame = tester.find(&envelope_named(name)).unwrap().frame;
			assert!(
				frame.width >= 44.0 && frame.height >= 44.0,
				"{name}: {frame:?}"
			);
			assert!(
				frame.x >= 0.0 && frame.x + frame.width <= 288.0,
				"{name}: {frame:?}"
			);
		}
	}
}
