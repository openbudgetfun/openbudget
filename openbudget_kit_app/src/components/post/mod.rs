//! The day's post: every payment with no envelope, as one letter for each
//! payee, to be put in an envelope one press at a time.
//!
//! One letter is drawn however many wait, so a hundred of them open as fast
//! as one. Each press says what it does, and the line under the letter undoes
//! the last one, with the rule it made.

mod desk;
mod letter;
mod pile;
mod waiting;

use leptoskit::native::EventOutcome;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::nest::Reaction;
use crate::components::sketch;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Post;
use crate::services::session;
use crate::theme::*;
use desk::Desk;
use desk::Done;
use desk::Envelope;
use desk::Load;
use desk::Screen;

#[cfg(test)]
pub(crate) use waiting::COUNTS;
pub(crate) use waiting::plan_chip;
pub(crate) use waiting::waiting;

/// The search field in the list of envelopes.
const SEARCH: &str = "post-find-envelope";
/// With this many envelopes or fewer, there is nothing to search.
const FEW: usize = 8;

pub(crate) fn page(route: &Post, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (&route.entity_id, generation, "post");
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session,
		generation,
		desk: remember_keyed(&key, Desk::default),
		to_letter: FocusRequest::new(),
		to_press: FocusRequest::new(),
		to_undo: FocusRequest::new(),
		to_choose: FocusRequest::new(),
		to_beside: FocusRequest::new(),
		wide: crate::navigation::full_sidebar_width(),
	};
	let first = screen.clone();
	remember_keyed(&key, move || first.fetch());
	let desk = screen.desk.get();

	let body = match desk.load {
		Load::Pending => calm::status(En.post_loading()),
		Load::Failed => {
			let screen = screen.clone();
			calm::error_retry(En.post_load_failed(), move || screen.fetch())
		}
		Load::Ready => sorting(&screen, &desk),
	};
	let chooser = desk.choosing.then(|| chooser(&screen, &desk));
	View()
		.class(BODY)
		.class("h-full w-full")
		.class(BG_PAPER)
		.child(
			ScrollView().class("h-full w-full shrink-0").child(
				calm::column("max-w-[76rem]")
					.test_id("post")
					.class("gap-5")
					.child(
						View()
							.class("w-full gap-1.5")
							.child(calm::title_in(En.post_title(), PINK))
							.child(
								Text(En.post_lead())
									.class("max-w-2xl text-base")
									.class(LARGE_LEADING)
									.class(TEXT_INK_2),
							),
					)
					// Always here, so a screen reader hears it change.
					.child(
						Text(desk.said.clone())
							.role(Role::Status)
							.test_id("post-said")
							.class("absolute size-px overflow-hidden"),
					)
					.child(body),
			),
		)
		.children(chooser)
}

fn sorting(screen: &Screen, desk: &Desk) -> Element {
	let wide = screen.wide;
	let on_desk = View()
		.class("w-full min-w-0 gap-4")
		.children(desk.problem.map(|problem| {
			let screen = screen.clone();
			View()
				.class("flex-row flex-wrap items-center gap-x-4")
				.child(
					Alert(problem)
						.class("min-w-0 shrink text-base")
						.class(TEXT_OVERSPENT_PEN),
				)
				.child(calm::action(En.post_fetch_again()).on_press(move || screen.fetch()))
		}))
		.children(ready(screen, desk))
		.child(match desk.letter() {
			Some(letter) => letter::letter(screen, desk, letter),
			None => empty(screen, desk),
		})
		.children(desk.done.last().map(|done| last_press(screen, desk, done)));
	let on_desk = keys(screen, on_desk);
	let pile = pile::section(screen, desk);
	let envelopes = (wide && desk.letter().is_some()).then(|| {
		View()
			.test_id("post-envelopes")
			.class("min-w-0 max-w-[26rem] grow basis-[20rem] gap-3")
			.child(calm::section_heading(En.post_envelopes()))
			.child(envelopes(screen, desk, true))
	});
	View()
		.class("w-full gap-8")
		.child(
			View()
				.class("w-full gap-8")
				.class(if wide {
					"flex-row flex-wrap items-start"
				} else {
					""
				})
				.child(on_desk.class(if wide {
					"min-w-0 max-w-[40rem] grow basis-[26rem]"
				} else {
					"max-w-[40rem]"
				}))
				.children(envelopes),
		)
		.children(pile)
}

/// The arrow keys turn the letters and U undoes, wherever focus is on the
/// desk. Nothing here is typed in, so no key is taken from a field.
fn keys(screen: &Screen, desk: Element) -> Element {
	let screen = screen.clone();
	desk.on_key(move |key| {
		if key.ctrl || key.alt || key.meta || key.shift {
			return EventOutcome::Unhandled;
		}
		match key.key.as_str() {
			"ArrowRight" => screen.turn(true),
			"ArrowLeft" => screen.turn(false),
			"u" => screen.undo(),
			_ => return EventOutcome::Unhandled,
		}
		EventOutcome::Handled
	})
}

/// One press for everything the person's own rules and choices place.
fn ready(screen: &Screen, desk: &Desk) -> Option<Element> {
	(desk.ready_count > 0).then(|| {
		let screen = screen.clone();
		sketch::sticker(
			MINT,
			83,
			View()
				.test_id("post-ready")
				.class("gap-3 px-5 py-4 min-[600px]:flex-row min-[600px]:items-center")
				.child(
					Text(En.post_ready(desk.ready_count))
						.class("min-w-0 flex-1 text-base")
						.class(LARGE_LEADING),
				)
				.child(
					View()
						.class("w-full min-[600px]:w-60 min-[600px]:shrink-0")
						.child(
							sketch::SketchButton(En.post_ready_press(desk.ready_count))
								.unavailable(desk.busy.then_some(En.post_wait()))
								.on_press(move || screen.file_known()),
						),
				),
		)
	})
}

/// What the last press did, and its undo.
fn last_press(screen: &Screen, desk: &Desk, done: &Done) -> Element {
	let press = screen.clone();
	View()
		.test_id("post-last-press")
		.class("w-full flex-row items-center gap-3 rounded-lg px-3 py-1")
		.class(BG_MIST)
		.children(
			done.envelope
				.as_deref()
				.map(|envelope| letter::tucked_in(hue_for(envelope), desk.done.len() as u64)),
		)
		.child(
			Text(done.said.clone())
				.class("min-w-0 flex-1 text-base")
				.class(LARGE_LEADING),
		)
		.child(
			calm::action(En.post_undo())
				.class("shrink-0")
				.focus_on(screen.to_undo)
				.unavailable(desk.busy.then_some(En.post_wait()))
				.on_press(move || press.undo()),
		)
}

/// The end of the post.
fn empty(screen: &Screen, desk: &Desk) -> Element {
	let line = |count: i64, words: fn(i64) -> String| {
		(count > 0).then(|| {
			Text(words(count))
				.class("text-sm")
				.class(LARGE_LEADING)
				.class(TEXT_INK_2)
		})
	};
	let art = if desk.put_away > 0 {
		Reaction::Celebrate
	} else {
		Reaction::Sleep
	};
	sketch::sticker(
		MINT,
		85,
		View()
			.test_id("post-empty")
			.class("gap-4 px-5 py-6 min-[600px]:flex-row min-[600px]:items-center")
			.child(art.show("size-20"))
			.child(
				View()
					.class("min-w-0 flex-1 gap-2")
					.child(
						Heading(2, En.post_empty())
							.focus_on(screen.to_letter)
							.class(DISPLAY)
							.class("text-2xl")
							.class(LARGE_LEADING),
					)
					.child(
						Text(En.post_empty_done(desk.put_away))
							.class("text-base")
							.class(LARGE_LEADING),
					)
					.children(line(desk.locked_count, |count| En.post_locked_left(count)))
					.children(line(desk.other_count, |count| En.post_other_left(count))),
			),
	)
}

/// Every envelope a letter can go in, with a search once there are many.
fn envelopes(screen: &Screen, desk: &Desk, beside: bool) -> Element {
	match desk.envelopes_load {
		Load::Pending => return calm::status(En.post_envelopes_loading()),
		Load::Failed => {
			let screen = screen.clone();
			return calm::error_retry(En.post_envelopes_failed(), move || {
				screen.fetch_envelopes();
			});
		}
		Load::Ready if desk.envelopes.is_empty() => {
			return Text(En.post_no_envelopes())
				.class("text-base")
				.class(TEXT_INK_2);
		}
		Load::Ready => {}
	}
	let search = remember_keyed(&("post-search", beside, desk.turn), String::new);
	let text = search.get();
	let needle = text.trim().to_lowercase();
	let found: Vec<&Envelope> = desk
		.envelopes
		.iter()
		.filter(|envelope| envelope.name.to_lowercase().contains(&needle))
		.collect();
	let first = found.first().map(|envelope| (*envelope).clone());
	let many = desk.envelopes.len() > FEW;
	let field = many.then(|| {
		let screen = screen.clone();
		let input = TextInput();
		let input = if beside {
			input.focus_on(screen.to_beside)
		} else {
			input
		};
		sketch::sketch_input(
			input
				.id(if beside { "post-find-beside" } else { SEARCH })
				.aria_label(En.post_find_envelope())
				.placeholder(En.post_find_envelope())
				.class("min-h-11 w-full px-3")
				.value(&text)
				.on_change(move |value| search.set(value.to_owned()))
				.on_key(move |key| match &first {
					Some(first) if key.key == "Enter" => {
						screen.pick(first.clone());
						EventOutcome::Handled
					}
					_ => EventOutcome::Unhandled,
				}),
		)
	});
	let going = desk
		.letter()
		.and_then(|letter| desk::Destination::of(desk, letter))
		.map(|to| to.id);
	let tiles = found.iter().enumerate().map(|(at, envelope)| {
		let screen = screen.clone();
		let pick = (*envelope).clone();
		let tile = tile(envelope, going.as_ref() == Some(&envelope.id));
		let tile = if beside && !many && at == 0 {
			tile.focus_on(screen.to_beside)
		} else {
			tile
		};
		tile.unavailable(desk.busy.then_some(En.post_wait()))
			.on_press(move || screen.pick(pick.clone()))
			.key(&envelope.id)
	});
	View()
		.class("w-full gap-3")
		.children(field)
		.children(
			found
				.is_empty()
				.then(|| Status(En.post_no_match()).class("text-base")),
		)
		.child(
			View()
				.role(Role::Group)
				.aria_label(En.post_envelopes())
				.class("w-full flex-row flex-wrap justify-between gap-y-2")
				.children(tiles),
		)
}

/// An envelope to press, in the colour it has on every other screen.
fn tile(envelope: &Envelope, going: bool) -> Element {
	let hue = hue_for(&envelope.name);
	Pressable(envelope.name.clone())
		.aria_description(envelope.group.clone())
		.aria_pressed(going)
		.class(
			"min-h-14 w-[49%] min-w-[9.5rem] max-w-full flex-row items-center gap-2.5 rounded-lg border-2 px-2.5 py-2",
		)
		.class(if going { BG_SELECT } else { BG_PAPER })
		.class(tone_class("border", if going { BALLPOINT } else { RULE }))
		.class(HOVER_BG_MIST)
		.child(letter::envelope(hue, "h-[28px] w-[36px]"))
		.child(
			View()
				.class("min-w-0 flex-1")
				.child(
					Text(envelope.name.clone())
						.class("text-base font-semibold")
						.class("leading-5"),
				)
				.child(
					Text(envelope.group.clone())
						.class("text-[0.8125rem]")
						.class(TEXT_INK_2),
				),
		)
}

/// The envelopes over the page, where there is no room beside the letter.
fn chooser(screen: &Screen, desk: &Desk) -> Element {
	let close = {
		let screen = screen.clone();
		move || {
			screen.desk.update(|desk| desk.choosing = false);
			screen.to_choose.request();
		}
	};
	let shut = close.clone();
	let body = View()
		.class("gap-3 px-4 pb-6 pt-2")
		.child(
			View()
				.class("flex-row items-center justify-between")
				.child(calm::sheet_title(En.post_choose()))
				.child(
					ledger_layout::icon_button(En.post_close_envelopes(), Icon::Close)
						.on_press(move || shut()),
				),
		)
		.child(envelopes(screen, desk, false));
	let sheet = ledger_layout::sheet(
		En.post_choose(),
		"post-chooser",
		ledger_layout::Form::Full,
		ledger_layout::Parts::titled(body),
		close,
	);
	if desk.envelopes.len() > FEW {
		sheet.initial_focus(SEARCH)
	} else {
		sheet
	}
}

#[cfg(test)]
mod tests;
