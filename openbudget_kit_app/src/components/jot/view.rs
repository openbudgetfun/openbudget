//! Drawing Jot: the line at rest, the pad with its note, and the toast.

use chrono::Days;
use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::KeyPress;
use leptoskit::native::Live;
use leptoskit::native::NativeEventSlot;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::FocusOutline;
use leptoskit_skribble::Tone;
use leptoskit_skribble::focus::focus_drawing;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::Canvas;
use leptoskit_skribble::skribble_core::Ink;
use leptoskit_skribble::skribble_core::InkShape;
use openbudget_intake::sentence::Name;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_api::Account;
use leptoskit::reactive::UpdateUntracked;

use super::Jot;
use super::Load;
use super::Marks;
use super::Pad;
use super::act;
use super::note;
use super::note::Act;
use super::note::Budget;
use super::note::Button;
use super::note::Field;
use super::note::Kind;
use super::note::Note;
use super::note::Piece;
use crate::components::number_field::NumberField;
use crate::components::number_field;
use openbudget_money::Sign;
use crate::components::budget_navigation::books_available;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::budget_accounts::AccountsState;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::register;
use crate::services::session::Session;
use crate::theme::*;

/// The test id of the open pad.
pub(crate) const PAD: &str = "jot-pad";

/// Where the line at rest sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Line {
	/// The sidebar's first line under the budget switcher.
	Sidebar,
}

/// Draws focus by hand on a Jot control with no outline of its own: a
/// hand-drawn `shape` around it, in the ballpoint at the heavier focus
/// stroke, after the keyboard brings focus there. The host draws no ring.
/// A control with its own drawn outline redraws that instead, through
/// [`own_focus`].
pub(crate) fn draws_focus(
	id: &'static str,
	control: Element,
	shape: InkShape,
	seed: i64,
) -> Element {
	let ink = Ink::outline(shape, Canvas::new(120.0, 40.0), seed, OPENBUDGET).outlined(BALLPOINT);
	let focus = own_focus(id, &ink);
	let shown = focus.is_focused();
	focus.control(control.children(shown.then(|| {
		View()
			.test_id("jot-focus")
			.aria_hidden(true)
			.class("absolute -inset-1")
			.child(focus.indicator())
	})))
}

/// The focus outline of the Jot control `id`, whose own outline is `ink`:
/// its indicator goes beside the outline's layer, and the control passes
/// through [`FocusOutline::control`].
fn own_focus(id: &'static str, ink: &Ink) -> FocusOutline {
	FocusOutline::new(
		ink,
		BALLPOINT,
		FocusIndicator::WhileFocusVisible,
		("jot", id),
	)
}

/// The line at rest: a pen, "Jot anything" on a drawn hairline, `⌘K`, and a
/// paperclip for a file.
pub(crate) fn line(session: &Session, navigation: &Navigation, shape: Line) -> Element {
	let Line::Sidebar = shape;
	let opener = FocusRequest::new();
	let open = {
		let session = session.clone();
		let navigation = navigation.clone();
		move || super::open(&session, &navigation, "", Some(opener))
	};
	let rule = Ink::outline(
		InkShape::Underline,
		Canvas::new(160.0, 14.0),
		17,
		OPENBUDGET,
	)
	.outlined(RULE);
	let line_focus = own_focus("jot-line", &rule);
	let write = Pressable(En.jot_rest())
		.test_id("jot-line")
		.focus_on(opener)
		.class("relative min-h-10 min-w-0 flex-1 flex-row items-center gap-2 rounded-md px-1.5")
		.class(crate::theme::HOVER_BG_MIST_2)
		.child(Icon::Pen.draw("size-5", INK_3))
		.child(
			View()
				.class("relative min-w-0 flex-1 py-1")
				.child(
					Text(En.jot_rest())
						.class("truncate text-sm")
						.class(crate::theme::TEXT_INK_3),
				)
				.child(
					View()
						.aria_hidden(true)
						.class("absolute left-0 right-0 bottom-0 h-2")
						.child(layer(&rule.drawing()))
						.child(line_focus.indicator()),
				),
		)
		.child(kbd("⌘K"))
		.on_press(open);
	let attach = {
		let session = session.clone();
		let navigation = navigation.clone();
		let opener = FocusRequest::new();
		draws_focus(
			"jot-attach",
			ledger_layout::icon_button(En.jot_attach(), Icon::Paperclip)
				.test_id("jot-attach")
				.focus_on(opener)
				.on_press(move || {
					crate::components::intake::pick(
						&session,
						&navigation,
						crate::components::intake::Source::File,
						Some(opener),
					)
				}),
			InkShape::Ellipse,
			31,
		)
	};
	View()
		.class("flex-row items-center gap-1")
		.child(line_focus.control(write))
		.child(attach)
}

/// A key written as a keycap.
fn kbd(key: &str) -> Element {
	View()
		.aria_hidden(true)
		.class("shrink-0 rounded-[5px] border px-1.5")
		.class(crate::theme::BORDER_RULE)
		.class(crate::theme::BG_PAPER)
		.child(
			Text(key.to_owned())
				.class("text-[0.8125rem] leading-5")
				.class(crate::theme::TEXT_INK_3),
		)
}

/// Where the open pad is drawn.
pub(crate) enum Shown {
	/// A note floating at the top of the content column, with no scrim.
	Floating(Element),
	/// A sheet over the phone's screen.
	Sheet(Element),
}

/// The pad, while Jot is open in this budget.
pub(crate) fn pad(
	session: &Session,
	navigation: &Navigation,
	entity_id: &str,
	accounts: BudgetAccounts,
	route: &Route,
) -> Option<Shown> {
	let jot = session.jot();
	let Some(pad) = jot.pad.get() else {
		// Closed, however it closed: the Plan's marks go with the note.
		jot.mark(None);
		return None;
	};
	if pad.generation != session.generation() || pad.entity_id != entity_id {
		jot.park();
		jot.pad.try_update(|pad| *pad = None);
		jot.mark(None);
		return None;
	}
	accounts.ensure(session, navigation, entity_id);
	act::ensure_facts(session, entity_id);
	let facts = jot
		.facts
		.get()
		.filter(|facts| facts.generation == session.generation() && facts.entity_id == entity_id);
	let entity = session.budget_entity(entity_id);
	let today = entity
		.as_ref()
		.and_then(|entity| crate::services::entity_today(&entity.time_zone))
		.or_else(|| crate::services::entity_today("UTC"));
	let account_list: Vec<Account> = match accounts.state() {
		AccountsState::Ready(list) => {
			list.into_iter()
				.filter(|account| {
					register::is_writable(account, entity_id)
						&& !register::is_watched_wallet(account)
				})
				.collect()
		}
		_ => Vec::new(),
	};
	let accounts_ready = matches!(accounts.state(), AccountsState::Ready(_));
	let month = facts.as_ref().and_then(|facts| facts.month.clone());
	let categories = month.as_ref().map(act::categories).unwrap_or_default();
	let payees = facts
		.as_ref()
		.map(|facts| facts.payees.clone())
		.unwrap_or_default();
	let load = facts.as_ref().map_or(Load::Loading, |facts| facts.load);
	let currency = month
		.as_ref()
		.map(|month| month.currency_code.clone())
		.or_else(|| {
			entity
				.as_ref()
				.map(|entity| entity.base_currency_code.clone())
		})
		.unwrap_or_else(|| "GBP".into());
	let open_account = match route {
		Route::Accounts(active) => active.initial_account_id.clone(),
		_ => None,
	};
	let default_account = open_account.or_else(|| session.register_memory().last_account(entity_id));
	let phone = crate::navigation::phone_width();
	let budget = Budget {
		entity_id,
		today: today.unwrap_or_default(),
		currency: &currency,
		month: month.as_ref(),
		categories: &categories,
		accounts: &account_list,
		payees: &payees,
		default_account: default_account.as_deref(),
		books: entity.as_ref().is_some_and(books_available),
		ready: load == Load::Ready && accounts_ready && today.is_some(),
		phone,
		plan: matches!(route, Route::Plan(plan)
			if month.as_ref().is_some_and(|month| plan.m.is_none() || plan.m == plan_month(month.month))),
	};
	let read = jot.read.get().filter(|read| {
		pad.reading && read.generation == pad.generation && read.entity_id == entity_id
	});
	let mut note = match &read {
		Some(read) => {
			note::read_note(
				&read.material,
				&read.state,
				&read.tracked,
				&pad.edits,
				&budget,
			)
		}
		None => note::note(&pad.text, &pad.edits, &budget),
	};
	jot.mark(note.marks().map(|(month, rows)| {
		Marks {
			generation: pad.generation,
			entity_id: entity_id.to_owned(),
			month,
			rows,
		}
	}));
	if note.kind == Kind::Waiting && load == Load::Failed {
		note.sentence = vec![Piece::Words(En.jot_names_failed().into())];
	}

	let creates = session.register_memory().creates(entity_id);
	let run = {
		let session = session.clone();
		let navigation = navigation.clone();
		let origin = route.clone();
		let id = pad.id.clone();
		let edits = pad.edits.clone();
		let typed = pad.typed;
		let reading = pad.reading;
		let gate = creates.clone();
		let intent = creates.intent(&session, entity_id);
		move |act: Act| {
			let entry = matches!(act, Act::Add(_) | Act::Form(_));
			let current = session.jot().pad.with_untracked(|now| {
				now.as_ref().is_some_and(|now| {
					std::sync::Arc::ptr_eq(&now.id, &id)
						&& !now.busy && (!entry
						|| (now.typed == typed && now.edits == edits && now.reading == reading))
				})
			});
			if !current
				|| entry
					&& (navigation.current() != origin
						|| !intent.is_latest()
						|| gate.blocked().is_some())
			{
				return;
			}
			act::run(&session, &navigation, accounts, &intent, act);
		}
	};
	// Opened from the phone's tab, the sheet offers the camera and a file
	// until something is written.
	let capturing = phone && pad.capture && pad.text.trim().is_empty() && pad.receipt.is_none();
	let saving_receipt = pad.receipt.as_ref().is_some_and(|capture| !capture.saved());
	let input_focus = FocusRequest::new();
	if pad.focus_input {
		jot.pad.update_untracked(|pad| {
			if let Some(pad) = pad {
				pad.focus_input = false;
			}
		});
		input_focus.request();
	}
	let input = input_row(session, &pad, &note, input_focus, run.clone());
	let body = if let Some((account, _)) = creates
		.review()
		.filter(|_| note.entry().is_some() || pad.unconfirmed)
	{
		let navigation = navigation.clone();
		let closing = jot.clone();
		let entity = entity_id.to_owned();
		let id = pad.id.clone();
		let intent = creates.intent(session, entity_id);
		let origin = route.clone();
		let session = session.clone();
		View()
			.id("jot-note")
			.test_id("jot-note")
			.class("gap-2")
			.child(Alert(register::UNKNOWN).test_id("jot-error"))
			.child(calm::action("Check register").on_press(move || {
				if intent.is_latest()
					&& intent.current(&session)
					&& navigation.current() == origin
					&& closing.pad.with_untracked(|now| {
						now.as_ref()
							.is_some_and(|p| std::sync::Arc::ptr_eq(&id, &p.id))
					}) {
					closing.change(|p| p.unconfirmed = true);
					closing.close();
					navigation.navigate(crate::routes::Accounts::for_account(
						&entity,
						Some(account.clone()),
					));
				}
			}))
	} else if creates.busy() && note.entry().is_some() && !pad.busy {
		View().id("jot-note").test_id("jot-note").child(Status(
			"A transaction is being saved. Keep this draft until it finishes.",
		))
	} else if let Some(capture) = &pad.receipt {
		let status = capture.status(run.clone());
		if capture.saved() {
			View().class("gap-2").child(status).child(body(
				&jot,
				session,
				&pad,
				&note,
				&budget,
				run.clone(),
			))
		} else {
			View()
				.id("jot-note")
				.test_id("jot-note")
				.class("py-2")
				.child(status)
		}
	} else if capturing {
		View()
			.id("jot-note")
			.test_id("jot-note")
			.child(capture_actions(
				run.clone(),
				entity
					.as_ref()
					.is_some_and(crate::components::budget_navigation::receipt_inbox_available),
			))
	} else {
		body(&jot, session, &pad, &note, &budget, run.clone())
	};
	let live = Text(if !saving_receipt && pad.settled == pad.typed {
		note.spoken()
	} else {
		String::new()
	})
	.test_id("jot-live")
	.aria_live(Live::Polite)
	.class("absolute size-px overflow-hidden");
	// A move's actions stay pinned under its half sheet, in reach however
	// far its list scrolls.
	let footer = (phone && note.kind == Kind::Move)
		.then(|| actions(&pad, &note, run.clone()))
		.flatten();
	let keys = keys(session, &note, &pad, run);

	if phone {
		let closing = jot.clone();
		// A move is drawn on the Plan, so its sheet stops near halfway and
		// the first category it changes stays in sight above it.
		let half = note.kind == Kind::Move;
		// The tab's sheet is short, so the Plan stays in sight behind it.
		let short = half || capturing || saving_receipt;
		let mut parts = ledger_layout::Parts::new(
			ledger_layout::pane(body.child(live))
				.class(if half { "max-h-[28vh]" } else { "" })
				.on_key(keys.clone()),
		)
		.header(input.on_key(keys))
		.back(back_out(&jot));
		if let Some(footer) = footer {
			parts = parts.footer(footer.class("px-4 pb-2"));
		}
		let sheet = ledger_layout::sheet(
			En.jot_name(),
			PAD,
			if short {
				ledger_layout::Form::Fit
			} else {
				ledger_layout::Form::Full
			},
			parts,
			move || closing.close(),
		)
		.initial_focus("jot-input");
		return Some(Shown::Sheet(sheet));
	}

	let edge = Ink::outline(
		InkShape::Rectangle,
		Canvas::new(600.0, 240.0),
		41,
		OPENBUDGET,
	);
	Some(Shown::Floating(
		View()
			.test_id(PAD)
			.role(Role::Dialog)
			.aria_label(En.jot_name())
			.class("absolute top-2 left-3 right-3 max-w-[600px] rounded-[14px] min-[1200px]:left-6")
			.class(crate::theme::BG_PAPER)
			.on_key(keys)
			.child(
				View()
					.aria_hidden(true)
					.class("absolute inset-0")
					.child(layer(&edge.drawing())),
			)
			.child(input)
			.child(
				ScrollView()
					.class("max-h-[60vh] min-h-0")
					.child(body.class("px-3.5 pb-3")),
			)
			.child(hints(&note))
			.child(live),
	))
}

/// What the phone's tab offers while nothing is written: the camera and a
/// file, drawn side by side, then the form. The line above takes focus,
/// because the keyboard is the fastest way to "coffee 4.50". Nothing here
/// pretends to be a camera: Take a photo opens the device's own.
fn capture_actions(run: impl Fn(Act) + Clone + Send + Sync + 'static, inbox: bool) -> Element {
	// Tests stand in for a phone with a camera, as the file door's picked
	// file stands in for the picker.
	let camera = cfg!(test) || crate::receipt_entry::can_take_photo();
	let tile = |id: &'static str, label: String, icon: Icon, act: Act, seed: i64| {
		let run = run.clone();
		let edge = Ink::outline(
			InkShape::Rectangle,
			Canvas::new(170.0, 76.0),
			seed,
			OPENBUDGET,
		)
		.outlined(INK);
		let focus = own_focus(id, &edge);
		let control = Pressable(label.clone())
			.test_id(id)
			.class(
				"relative min-h-[4.75rem] min-w-0 flex-1 items-center justify-center gap-1.5 px-2 py-2",
			)
			.child(
				View()
					.aria_hidden(true)
					.class("absolute inset-0")
					.child(layer(&edge.drawing()))
					.child(focus.indicator()),
			)
			.child(icon.draw("size-[22px]", INK))
			.child(Text(label).class("text-center text-[0.9375rem] font-bold"))
			.on_press(move || run(act.clone()));
		focus.control(control)
	};
	let by_hand = {
		let run = run.clone();
		let rule = Ink::outline(
			InkShape::Underline,
			Canvas::new(220.0, 8.0),
			103,
			OPENBUDGET,
		)
		.outlined(INK);
		let focus = own_focus("jot-capture-by-hand", &rule);
		let control = Pressable(En.jot_by_hand())
			.test_id("jot-capture-by-hand")
			.class("relative min-h-11 shrink-0 items-center justify-center self-center px-2")
			.child(
				View()
					.class("relative pb-1")
					.child(
						Text(En.jot_by_hand())
							.class("text-[0.9375rem] font-bold")
							.class(crate::theme::TEXT_INK),
					)
					.child(
						View()
							.aria_hidden(true)
							.class("absolute left-0 right-0 bottom-0 h-1.5")
							.child(layer(&rule.drawing()))
							.child(focus.indicator()),
					),
			)
			.on_press(move || run(Act::Form(None)));
		focus.control(control)
	};
	View()
		.test_id(CAPTURE)
		.class("gap-2 pt-2")
		.child(
			View()
				.class("flex-row gap-3")
				.children((camera || inbox).then(|| {
					let (label, act) = if inbox {
						let label = if camera {
							En.receipt_scan_save()
						} else {
							En.receipt_choose_save()
						};
						(label, Act::CaptureReceipt { camera })
					} else {
						(En.jot_take_photo(), Act::Photo)
					};
					tile(
						"jot-capture-photo",
						label.into(),
						if camera {
							Icon::Camera
						} else {
							Icon::Paperclip
						},
						act,
						95,
					)
				}))
				.child(tile(
					"jot-capture-file",
					En.jot_choose_file().into(),
					Icon::Paperclip,
					Act::File,
					98,
				)),
		)
		.child(by_hand)
}

/// The test id of what the phone's tab offers before anything is written.
pub(crate) const CAPTURE: &str = "jot-capture";

/// Closes the open chooser, giving focus back to its blank, and says
/// whether one was open. On a phone the sheet's Escape asks this first, so a
/// browser's modal steps back one level too, wherever focus is in it.
fn back_out(jot: &Jot) -> impl Fn() -> bool + Send + Sync + 'static {
	let jot = jot.clone();
	move || {
		let choosing = jot
			.pad
			.with_untracked(|pad| pad.as_ref().is_some_and(|pad| pad.choosing.is_some()));
		if choosing {
			jot.change(|pad| pad.refocus = pad.choosing.take());
		}
		choosing
	}
}

/// The keys that work anywhere in the pad: Escape closes the chooser, then
/// Jot; `⌘Enter` opens the form filled from the note; the arrows move
/// through rows.
fn keys(
	session: &Session,
	note: &Note,
	pad: &Pad,
	run: impl Fn(Act) + Clone + Send + Sync + 'static,
) -> impl Fn(&KeyPress) -> EventOutcome + Clone + Send + Sync + 'static {
	let jot = session.jot();
	let entry = note.entry().cloned();
	let rows = note.rows.len();
	let choosing = pad.choosing.is_some();
	let saving_receipt = pad.receipt.as_ref().is_some_and(|capture| !capture.saved());
	move |key: &KeyPress| {
		let plain = !(key.ctrl || key.alt || key.meta || key.shift);
		match key.key.as_str() {
			"Escape" if plain => {
				if choosing {
					jot.change(|pad| {
						pad.refocus = pad.choosing.take();
					});
				} else {
					jot.close();
				}
				EventOutcome::Handled
			}
			"Enter" if !saving_receipt && (key.meta || key.ctrl) && !key.alt => {
				run(Act::Form(entry.clone()));
				EventOutcome::Handled
			}
			"ArrowDown" | "ArrowUp" if plain && rows > 1 => {
				let down = key.key == "ArrowDown";
				jot.change(|pad| {
					pad.highlight = if down {
						(pad.highlight + 1).min(rows - 1)
					} else {
						pad.highlight.saturating_sub(1)
					};
				});
				EventOutcome::Handled
			}
			_ => EventOutcome::Unhandled,
		}
	}
}

fn input_row(
	session: &Session,
	pad: &Pad,
	note: &Note,
	focus: FocusRequest,
	run: impl Fn(Act) + Clone + Send + Sync + 'static,
) -> Element {
	let jot = session.jot();
	let typing = jot.clone();
	let saving_receipt = pad.receipt.as_ref().is_some_and(|capture| !capture.saved());
	let enter = (!saving_receipt)
		.then(|| note.enter(pad.highlight).cloned())
		.flatten();
	let focused = jot.focused("jot-input");
	// The field's own underline is its outline: the same line redrawn
	// heavier in the ballpoint while the field holds focus, pointer or
	// keyboard.
	let underline = Ink::outline(
		InkShape::Underline,
		Canvas::new(400.0, 12.0),
		12,
		OPENBUDGET,
	)
	.outlined(RULE);
	let underline = if focused {
		focus_drawing(&underline, BALLPOINT)
	} else {
		underline.drawing()
	};
	let field = TextInput()
		.enabled(!saving_receipt && !pad.busy && !pad.unconfirmed)
		.draws_own_focus()
		.id("jot-input")
		.test_id("jot-input")
		.role(Role::ComboBox)
		.aria_label(En.jot_input_label())
		.aria_expanded(!pad.text.trim().is_empty())
		.aria_controls(["jot-note"])
		.placeholder(En.jot_placeholder())
		.value(pad.text.clone())
		.focus_on(focus)
		.class(BODY)
		.class("min-h-11 min-w-0 flex-1 border-0 px-0 py-1 text-[1.0625rem]")
		.class(tone_class("bg", TRANSPARENT))
		.class(crate::theme::TEXT_INK)
		.on_change(move |text| act::type_text(&typing, text));
	let field = crate::components::calm_forms::submits(field, move || {
		if let Some(act) = enter.clone() {
			run(act);
		}
	});
	let on = jot.clone();
	let off = jot.clone();
	let field = field
		.on(NativeEventSlot::Focus, move |_| {
			on.set_focus("jot-input", true);
			EventOutcome::Unhandled
		})
		.on(NativeEventSlot::Blur, move |_| {
			off.set_focus("jot-input", false);
			EventOutcome::Unhandled
		});
	let closing = jot.clone();
	View()
		.test_id("jot-input-row")
		.class("relative shrink-0 flex-row items-center gap-2.5 px-3.5 pt-2 pb-2.5")
		.child(Icon::Pen.draw("size-5", BALLPOINT))
		.child(field)
		.child(draws_focus(
			"jot-close",
			ledger_layout::icon_button(En.jot_close(), Icon::Close)
				.test_id("jot-close")
				.class("relative")
				.on_press(move || closing.close()),
			InkShape::Ellipse,
			37,
		))
		.child(
			View()
				.aria_hidden(true)
				.class("absolute left-3.5 right-3.5 bottom-1 h-2.5")
				.child(layer(&underline)),
		)
}

fn hints(note: &Note) -> Element {
	let enter = if note.kind == Kind::Suggestions {
		En.jot_hint_choose()
	} else {
		En.jot_hint_do()
	};
	let hint = |key: &str, words: &str| {
		View()
			.class("flex-row items-center gap-1.5")
			.child(kbd(key))
			.child(
				Text(words.to_owned())
					.class("text-[0.8125rem]")
					.class(crate::theme::TEXT_INK_3),
			)
	};
	View()
		.test_id("jot-hints")
		.aria_hidden(true)
		.class(
			"relative shrink-0 flex-row flex-wrap items-center gap-x-3.5 gap-y-1 px-3.5 pt-2 pb-2.5",
		)
		.child(calm::rule(calm::Rule::Light).class("absolute left-0 top-0"))
		.child(hint("↵", enter))
		.child(hint("⌘↵", En.jot_hint_form()))
		.child(hint("esc", En.jot_hint_close()))
}

fn body(
	jot: &Jot,
	session: &Session,
	pad: &Pad,
	note: &Note,
	budget: &Budget<'_>,
	run: impl Fn(Act) + Clone + Send + Sync + 'static,
) -> Element {
	let mut body = View().id("jot-note").test_id("jot-note").class("gap-1");
	if let Some(error) = &pad.error {
		body = body.child(
			Alert(error.clone())
				.test_id("jot-error")
				.class("text-sm")
				.class(crate::theme::TEXT_OVERSPENT_PEN),
		);
	}
	if !note.rows.is_empty() {
		// A phone's keyboard has no Enter that picks a row.
		let highlight = (!budget.phone).then_some(pad.highlight);
		body = body.child(rows(note, highlight, run.clone()));
	}
	if note.kind == Kind::Suggestions && pad.text.trim().is_empty() {
		// A blank note shows what it can read, so a first-timer has
		// something to type.
		// Each example is a chip that writes itself into the line, so a
		// thumb can try one without typing.
		let mut examples = vec![
			("coffee 4.50", crate::theme::PINK),
			("go to March", crate::theme::GRAPE),
			("cover my overspending", crate::theme::MINT),
		];
		// A phone has the room, and no keyboard hints below: two more that
		// show it answers questions and keeps reminders.
		if budget.phone {
			examples.extend([
				("how much did I spend last month?", crate::theme::SUN),
				("remind me when my taxes are due", crate::theme::LIME),
			]);
		}
		body = body.child(
			View()
				.test_id("jot-try")
				.class("mt-2 gap-2 rounded-xl px-3 py-2.5")
				.class(tone_class("bg", crate::theme::SKY.wash))
				.child(
					View()
						.class("flex-row items-center gap-2")
						.child(Icon::Pen.draw("size-4 shrink-0", crate::theme::SKY.pen))
						.child(Text(if budget.phone { En.jot_try_these() } else { En.jot_try_these_desk() }).class("min-w-0 shrink text-sm font-semibold")),
				)
				.child(View().class("flex-row flex-wrap gap-2").children(examples.into_iter().map(|(text, hue)| {
					let jot = jot.clone();
					Pressable(En.jot_try_example(text))
						.test_id("jot-try-example")
						.class("min-h-11 max-w-full flex-row items-center rounded-lg border px-3 py-1 min-[600px]:min-h-9")
						.class(tone_class("bg", hue.wash))
						.class(tone_class("border", hue.pen))
						.child(
							Text(format!("“{text}”"))
								.class("min-w-0 shrink text-sm font-semibold")
								.class(tone_class("text", OPENBUDGET.on(hue.wash))),
						)
						.on_press(move || act::type_text(&jot, text))
				}))),
		);
		// A phone's sheet has room for where the month's money went: a
		// category chip writes its name, and the amount comes next.
		if budget.phone {
			let mut spent: Vec<_> = budget
				.month
				.map(|month| {
					month
						.envelopes
						.iter()
						.filter(|row| !row.envelope.is_hidden && row.activity_minor < 0)
						.map(|row| (row.activity_minor, row.envelope.name.clone()))
						.collect()
				})
				.unwrap_or_default();
			spent.sort();
			spent.truncate(4);
			if !spent.is_empty() {
				let currency = budget.currency.to_owned();
				body = body.child(
					View()
						.test_id("jot-spent-most")
						.class("mt-2 gap-2 rounded-xl border px-3 py-2.5")
						.class(crate::theme::BORDER_RULE)
						.child(
							View()
								.class("gap-0.5")
								.child(Text(En.jot_spent_most()).class("text-sm font-semibold"))
								.child(
									Text(En.jot_spent_most_then())
										.class("text-[0.8125rem]")
										.class(crate::theme::TEXT_INK_2),
								),
						)
						.child(View().class("flex-row flex-wrap gap-2").children(spent.into_iter().map(|(minor, name)| {
							let jot = jot.clone();
							let hue = crate::theme::hue_for(&name);
							let typed = format!("{} ", name.to_lowercase());
							let amount = openbudget_money::format_minor_for_code(-minor, &currency);
							Pressable(En.jot_spent_so_far(&name, &amount))
								.test_id("jot-spent-category")
								.class("min-h-11 max-w-full flex-row items-center gap-2 rounded-lg border px-3 py-1")
								.class(tone_class("bg", hue.wash))
								.class(tone_class("border", hue.pen))
								.child(
									Text(name)
										.class("min-w-0 shrink text-sm font-semibold")
										.class(tone_class("text", OPENBUDGET.on(hue.wash))),
								)
								.child(
									Text(En.jot_spent_chip(&amount))
										.class("shrink-0 text-[0.8125rem]")
										.class(tone_class("text", OPENBUDGET.on(hue.wash))),
								)
								.on_press(move || act::type_text(&jot, &typed))
						}))),
				);
			}
		}
	}
	if note.kind == Kind::Suggestions || note.kind == Kind::Rows {
		return body;
	}
	body.child(slip(session, pad, note, budget, run))
}

fn rows(
	note: &Note,
	highlight: Option<usize>,
	run: impl Fn(Act) + Clone + Send + Sync + 'static,
) -> Element {
	const IDS: [&str; 4] = ["jot-row-0", "jot-row-1", "jot-row-2", "jot-row-3"];
	View()
		.test_id(format!("jot-{}", note.kind.key()))
		.class("gap-0.5 pt-1")
		.children(
			note.rows
				.iter()
				.take(IDS.len())
				.enumerate()
				.map(|(index, row)| {
					let act = row.act.clone();
					let run = run.clone();
					let lit = highlight == Some(index);
					let item = Pressable(row.label.clone())
						.test_id(IDS[index])
						.class("relative min-h-11 flex-row items-center gap-3 rounded-lg px-2 min-[600px]:min-h-10")
						.class(crate::theme::HOVER_BG_MIST_2)
						.class(if lit {
							crate::theme::BG_MIST_2
						} else {
							""
						})
						.child(
							row.icon
								.draw("size-[18px]", if lit { BALLPOINT } else { INK_2 }),
						)
						.child(Text(row.label.clone()).class("min-w-0 flex-1 text-[0.9375rem]"))
						.children(row.key.map(kbd))
						.children(lit.then(|| kbd("↵")))
						.on_press(move || run(act.clone()));
					draws_focus(IDS[index], item, InkShape::Rectangle, 43 + index as i64)
				}),
		)
}

/// The note itself: a margin rule, a label, the sentence with its blanks,
/// what follows, and the actions.
fn slip(
	session: &Session,
	pad: &Pad,
	note: &Note,
	budget: &Budget<'_>,
	run: impl Fn(Act) + Clone + Send + Sync + 'static,
) -> Element {
	let mut slip = View()
		.test_id(format!("jot-{}", note.kind.key()))
		.role(Role::Group)
		.aria_label(if note.label.is_empty() {
			En.jot_name().to_owned()
		} else {
			note.label.clone()
		})
		.class("relative gap-2 pt-2 pb-1 pl-[18px] pr-1")
		.child(
			View()
				.aria_hidden(true)
				.class("absolute left-0.5 top-2.5 bottom-1.5 w-[2px] rounded-[1px]")
				.class(crate::theme::BG_BALLPOINT),
		);
	if !note.label.is_empty() {
		slip = slip.child(
			Text(note.label.clone())
				.test_id("jot-label")
				.class("text-[0.8125rem] font-bold tracking-wide")
				.class(crate::theme::TEXT_INK_3),
		);
	}
	if note.kind == Kind::Waiting {
		slip = slip.child(calm::status(note.spoken()).test_id("jot-sentence"));
	} else if note.kind == Kind::Working {
		// The ballpoint's stroke moves while the model reads.
		slip = slip.child(calm::status(note.sentence_text()).test_id("jot-sentence"));
	} else {
		slip = slip.child(sentence(session, pad, note));
	}
	if let Some(field) = pad.choosing {
		slip = slip.child(chooser(session, pad, note, budget, field));
	}
	if !note.affected.is_empty() {
		slip = slip.child(affected(note, run.clone()));
	}
	if let Some(consequence) = &note.consequence {
		slip = slip.child(
			View()
				.test_id("jot-consequence")
				.class("flex-row flex-wrap items-center gap-x-1.5")
				.child(
					Text(consequence.before.trim_end().to_owned())
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				)
				.child(calm::money_marker(
					consequence.state,
					&consequence.figure,
					"text-sm",
					"size-3.5",
					53,
				))
				.children((!consequence.after.trim().is_empty()).then(|| {
					Text(consequence.after.trim().to_owned())
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2)
				})),
		);
	}
	if !note.prices.is_empty() {
		slip = slip.child(prices(note));
	}
	if let Some(warning) = &note.warning {
		slip = slip.child(
			Text(warning.clone())
				.test_id("jot-warning")
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		);
	}
	for (index, line) in note.lines.iter().enumerate() {
		slip = slip.child(
			Text(line.clone())
				.test_id(format!("jot-line-{index}"))
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		);
	}
	if !note.answers.is_empty() {
		slip = slip.child(answers(note, run.clone()));
	}
	// A phone's move sheet pins them under the sheet instead.
	if budget.phone && note.kind == Kind::Move {
		return slip;
	}
	slip.children(actions(pad, note, run))
}

/// A fine or fee's prices by date, the one today marked.
fn prices(note: &Note) -> Element {
	View()
		.test_id("jot-prices")
		.role(Role::List)
		.aria_label(En.notice_prices_heading())
		.class("gap-0.5")
		.children(note.prices.iter().map(|price| {
			let words = if price.now {
				format!("{}: {} ({})", price.when, price.amount, En.notice_price_now())
			} else {
				format!("{}: {}", price.when, price.amount)
			};
			Text(words)
				.role(Role::ListItem)
				.class(if price.now { "text-sm font-bold" } else { "text-sm" })
		}))
}

/// The sentence, word by word so it wraps, with each fact a blank: bold,
/// on a drawn ballpoint underline, and a button named "{field}: {value}.
/// Change".
fn sentence(session: &Session, pad: &Pad, note: &Note) -> Element {
	let mut tokens: Vec<Element> = Vec::new();
	let mut glue: Option<Element> = None;
	let flush = |tokens: &mut Vec<Element>, glue: &mut Option<Element>| {
		if let Some(token) = glue.take() {
			tokens.push(token);
		}
	};
	for piece in &note.sentence {
		match piece {
			Piece::Words(words) => {
				let mut first = true;
				let attached = !words.starts_with(char::is_whitespace);
				for word in words.split_whitespace() {
					let text = Text(word.to_owned()).class("text-[1.125rem] leading-8");
					if first && attached && glue.is_some() {
						// Punctuation after a blank stays with it.
						glue = glue.map(|token| token.child(text));
					} else {
						flush(&mut tokens, &mut glue);
						glue = Some(View().class("flex-row items-center").child(text));
					}
					first = false;
				}
			}
			Piece::Blank(field, value) => {
				flush(&mut tokens, &mut glue);
				glue = Some(
					View()
						.class("flex-row items-center")
						.child(blank(session, pad, *field, value)),
				);
			}
		}
	}
	flush(&mut tokens, &mut glue);
	View()
		.test_id("jot-sentence")
		.class("flex-row flex-wrap items-center gap-x-1.5")
		.children(tokens)
}

fn blank(session: &Session, pad: &Pad, field: Field, value: &str) -> Element {
	let jot = session.jot();
	let open = pad.choosing == Some(field);
	let focus = FocusRequest::new();
	if pad.refocus == Some(field) {
		jot.pad.update_untracked(|pad| {
			if let Some(pad) = pad {
				pad.refocus = None;
			}
		});
		focus.request();
	}
	let underline = Ink::outline(
		InkShape::Underline,
		Canvas::new(80.0, 10.0),
		61 + field as i64,
		OPENBUDGET,
	)
	.outlined(BALLPOINT);
	let id = BLANK_IDS[field as usize];
	let outline = own_focus(id, &underline);
	let blank = Pressable(En.jot_blank_label(field.name(), value))
		.test_id(id)
		.focus_on(focus)
		.aria_expanded(open)
		.class("relative rounded-[3px] px-0.5")
		.class(crate::theme::HOVER_BG_SELECT)
		.class(if open {
			crate::theme::BG_SELECT
		} else {
			""
		})
		.child(
			Text(value.to_owned())
				.class("text-[1.125rem] leading-8 font-bold")
				.class(if field == Field::Amount { FIGURES } else { "" })
				.class(crate::theme::TEXT_INK),
		)
		.child(
			View()
				.aria_hidden(true)
				.class("absolute left-0 right-0 -bottom-0.5 h-2")
				.child(layer(&underline.drawing()))
				.child(outline.indicator()),
		)
		.on_press(move || {
			jot.change(|pad| {
				pad.choosing = if pad.choosing == Some(field) {
					None
				} else {
					Some(field)
				};
				pad.focus_chooser = matches!(field, Field::Amount | Field::Payee);
			});
		});
	outline.control(blank)
}

const BLANK_IDS: [&str; 6] = [
	"jot-blank-amount",
	"jot-blank-payee",
	"jot-blank-category",
	"jot-blank-account",
	"jot-blank-date",
	"jot-blank-source",
];

/// What a move changes, a category to a line: a tick box on each covered
/// category, its name, what it has, and in ballpoint what it will have.
fn affected(note: &Note, run: impl Fn(Act) + Clone + Send + Sync + 'static) -> Element {
	const TICKS: [&str; 8] = [
		"jot-tick-0",
		"jot-tick-1",
		"jot-tick-2",
		"jot-tick-3",
		"jot-tick-4",
		"jot-tick-5",
		"jot-tick-6",
		"jot-tick-7",
	];
	let ticks = note.affected.iter().any(|row| row.ticked.is_some());
	View()
		.test_id("jot-affected")
		.role(Role::List)
		.aria_label(En.jot_affected())
		.class("pt-1")
		.children(note.affected.iter().enumerate().map(|(index, row)| {
			let tick = row.ticked.zip(row.id.clone()).map(|(on, id)| {
				let run = run.clone();
				let id_key = TICKS[index.min(TICKS.len() - 1)];
				let mut ink = Ink::outline(
					InkShape::Rectangle,
					Canvas::new(18.0, 18.0),
					111 + index as i64,
					OPENBUDGET,
				)
				.outlined(if on { BALLPOINT } else { INK_2 });
				if on {
					ink = ink.filled(FillStyle::Solid, BALLPOINT);
				}
				let focus = own_focus(id_key, &ink);
				let control = Pressable(En.jot_cover_category(&row.name))
					.test_id(id_key)
					.role(Role::Checkbox)
					.aria_checked(on)
					.class("relative size-6 items-center justify-center")
					.child(
						View()
							.aria_hidden(true)
							.class("absolute inset-0.5")
							.child(layer(&ink.drawing()))
							.child(focus.indicator()),
					)
					.children(on.then(|| Icon::Check.draw("size-3.5", PAPER)))
					.on_press(move || run(Act::Tick(id.clone())));
				focus.control(control)
			});
			let figure = |text: &str, tone: Tone, bold: bool| {
				Text(text.to_owned())
					.aria_hidden(true)
					.class("text-[0.9375rem]")
					.class(FIGURES)
					.class(if bold { "font-bold" } else { "" })
					.class(tone_class("text", tone))
			};
			let before_tone = match row.before_state {
				MoneyState::Overspent => OVERSPENT_PEN,
				_ => INK,
			};
			View()
				.test_id(format!("jot-affected-{index}"))
				.role(Role::ListItem)
				.aria_label(En.jot_affected_row(&row.name, &row.before, &row.after))
				.class("relative min-h-10 flex-row items-center gap-2")
				.child(calm::rule(calm::Rule::Light).class("absolute left-0 top-0"))
				.children(tick.or_else(|| ticks.then(|| View().class("size-6"))))
				.child(
					Text(row.name.clone())
						.aria_hidden(true)
						.class("min-w-0 flex-1 text-[0.9375rem]"),
				)
				.child(figure(&row.before, before_tone, true))
				.child(
					View()
						.aria_hidden(true)
						.child(Icon::ArrowRight.draw("size-3.5", BALLPOINT)),
				)
				.child(figure(&row.after, BALLPOINT, true))
		}))
}

/// The small chooser a blank opens, under the sentence.
fn chooser(
	session: &Session,
	pad: &Pad,
	note: &Note,
	budget: &Budget<'_>,
	field: Field,
) -> Element {
	let jot = session.jot();
	let group = View()
		.test_id("jot-chooser")
		.role(Role::Group)
		.aria_label(field.name())
		.class("flex-row flex-wrap gap-1.5 pt-1");
	let entry = note.entry();
	let chip =
		|id: &'static str, label: String, chosen: bool, pick: Box<dyn Fn() + Send + Sync>| {
			let element = Pressable(label.clone())
				.test_id(id)
				.aria_pressed(chosen)
				.class("relative min-h-11 max-w-full justify-center rounded-[14px] border px-3 min-[600px]:min-h-9")
				.class(tone_class(
					"border",
					if chosen { BALLPOINT } else { CONTROL },
				))
				.class(if chosen {
					crate::theme::BG_SELECT
				} else {
					""
				})
				.child(Text(label).class("text-[0.8125rem] font-bold"))
				.on_press(pick);
			draws_focus(id, element, InkShape::Capsule, 83)
		};
	const CHIPS: [&str; 12] = [
		"jot-choice-0",
		"jot-choice-1",
		"jot-choice-2",
		"jot-choice-3",
		"jot-choice-4",
		"jot-choice-5",
		"jot-choice-6",
		"jot-choice-7",
		"jot-choice-8",
		"jot-choice-9",
		"jot-choice-10",
		"jot-choice-11",
	];
	match field {
		Field::Category => {
			let current = entry.and_then(|entry| entry.category.clone());
			let mut chips: Vec<Element> = budget
				.categories
				.iter()
				.take(CHIPS.len() - 1)
				.enumerate()
				.map(|(index, Name { id, name })| {
					let jot = jot.clone();
					let id = id.clone();
					chip(
						CHIPS[index],
						name.clone(),
						current.as_deref() == Some(id.as_str()),
						Box::new(move || {
							let id = id.clone();
							jot.change(move |pad| {
								pad.edits.category = Some(id);
								pad.edits.inflow = Some(false);
								pad.refocus = pad.choosing.take();
							});
						}),
					)
				})
				.collect();
			let money_in = jot.clone();
			chips.push(chip(
				CHIPS[CHIPS.len() - 1],
				En.jot_label_money_in().into(),
				false,
				Box::new(move || {
					money_in.change(|pad| {
						pad.edits.inflow = Some(true);
						pad.choosing = None;
					});
				}),
			));
			group.children(chips)
		}
		Field::Source => {
			let current = note.source.clone();
			let options = budget.month.map(note::sources).unwrap_or_default();
			group.children(options.into_iter().take(CHIPS.len()).enumerate().map(
				|(index, (source, name))| {
					let jot = jot.clone();
					let chosen = current.as_ref() == Some(&source);
					chip(
						CHIPS[index],
						name,
						chosen,
						Box::new(move || {
							let source = source.clone();
							jot.change(move |pad| {
								pad.edits.source = Some(source);
								pad.refocus = pad.choosing.take();
							});
						}),
					)
				},
			))
		}
		Field::Account => {
			let currency = entry.map_or(budget.currency, |entry| entry.currency.as_str());
			let current = entry.map(|entry| entry.account.clone());
			group.children(
				budget
					.accounts_in(currency)
					.take(CHIPS.len())
					.enumerate()
					.map(|(index, account)| {
						let jot = jot.clone();
						let id = account.id.clone().unwrap_or_default();
						chip(
							CHIPS[index],
							account.name.clone(),
							current.as_deref() == Some(id.as_str()),
							Box::new(move || {
								let id = id.clone();
								jot.change(move |pad| {
									pad.edits.account = Some(id);
									pad.refocus = pad.choosing.take();
								});
							}),
						)
					}),
			)
		}
		Field::Date => {
			let current = entry.map(|entry| entry.date);
			group.children((0..7).filter_map(|ago| {
				let day = budget.today.checked_sub_days(Days::new(ago))?;
				let jot = jot.clone();
				Some(chip(
					CHIPS[ago as usize],
					note::day_name(day, budget.today),
					current == Some(day),
					Box::new(move || {
						jot.change(move |pad| {
							pad.edits.date = Some(day);
							pad.refocus = pad.choosing.take();
						});
					}),
				))
			}))
		}
		Field::Amount | Field::Payee => {
			let (label, value) = match (field, entry) {
				(Field::Amount, Some(entry)) => {
					(
						En.jot_field_amount(),
						openbudget_money::format_minor_units(
							entry.minor,
							openbudget_money::currency_decimals_for_code(&entry.currency),
						),
					)
				}
				(_, Some(entry)) => (En.jot_field_payee(), entry.payee.clone()),
				_ => (field.name(), String::new()),
			};
			let currency = entry.map(|entry| entry.currency.clone());
			let typed = jot.clone();
			let done = jot.clone();
			let focus = FocusRequest::new();
			if pad.focus_chooser {
				jot.pad.update_untracked(|pad| {
					if let Some(pad) = pad {
						pad.focus_chooser = false;
					}
				});
				focus.request();
			}
			if field == Field::Amount {
				let code = currency.clone().unwrap_or_else(|| "GBP".to_owned());
				let decimals = openbudget_money::currency_decimals_for_code(&code);
				// What is typed is kept as it stands: the entry holds only
				// what it comes to.
				let text = crate::remember_keyed(&"jot-amount", || value.clone());
				let shown = text.get();
				let amount = NumberField::of(
					&"jot-amount-field",
					number_field::Kind::money(&code, Sign::Unsigned),
					&shown,
					move |next| {
						let minor = number_field::amount(&next, decimals, false)
							.filter(|minor| *minor > 0);
						text.set(next);
						typed.change(move |pad| pad.edits.amount = minor.or(pad.edits.amount));
					},
				);
				let cell = amount.cell(label, &shown, "", None, |input| {
					crate::components::calm_forms::submits(
						input
							.test_id("jot-chooser-input")
							.focus_on(focus)
							.class("text-base"),
						move || done.change(|pad| pad.refocus = pad.choosing.take()),
					)
				});
				let finish = jot.clone();
				return group
					.child(View().class("w-40 max-w-full").child(cell))
					.children(amount.open_pad(label, &shown, None))
					.child(draws_focus(
						"jot-chooser-done",
						calm::action(En.jot_done())
							.test_id("jot-chooser-done")
							.class("relative px-1")
							.on_press(move || finish.change(|pad| pad.refocus = pad.choosing.take())),
						InkShape::Rectangle,
						89,
					));
			}
			let input = TextInput()
				.test_id("jot-chooser-input")
				.aria_label(label)
				.value(value)
				.focus_on(focus)
				.class("min-h-11 w-40 max-w-full border-0 px-2 text-base min-[600px]:min-h-9")
				.class(tone_class("bg", TRANSPARENT))
				.class(crate::theme::TEXT_INK)
				.on_change(move |text| {
					let text = text.to_owned();
					typed.change(move |pad| pad.edits.payee = Some(text));
				});
			let input = crate::components::calm_forms::submits(input, move || {
				done.change(|pad| pad.refocus = pad.choosing.take());
			});
			let finish = jot.clone();
			group.child(chooser_field(input)).child(draws_focus(
				"jot-chooser-done",
				calm::action(En.jot_done())
					.test_id("jot-chooser-done")
					.class("relative px-1")
					.on_press(move || finish.change(|pad| pad.refocus = pad.choosing.take())),
				InkShape::Rectangle,
				89,
			))
		}
	}
}

fn answers(note: &Note, run: impl Fn(Act) + Clone + Send + Sync + 'static) -> Element {
	const IDS: [&str; 6] = [
		"jot-answer-0",
		"jot-answer-1",
		"jot-answer-2",
		"jot-answer-3",
		"jot-answer-4",
		"jot-answer-5",
	];
	View()
		.test_id("jot-answers")
		.class("flex-row flex-wrap gap-2 pt-1")
		.children(
			note.answers
				.iter()
				.take(IDS.len())
				.enumerate()
				.map(|(index, answer)| {
					let act = answer.act.clone();
					let run = run.clone();
					let element = Pressable(answer.label.clone())
						.test_id(IDS[index])
						.class("relative min-h-11 max-w-full justify-center rounded-[18px] border px-3.5 min-[600px]:min-h-10")
						.class(crate::theme::BORDER_CONTROL)
						.class(crate::theme::HOVER_BG_MIST_2)
						.child(Text(answer.label.clone()).class("text-sm font-bold"))
						.on_press(move || run(act.clone()));
					draws_focus(IDS[index], element, InkShape::Capsule, 91 + index as i64)
				}),
		)
}

/// One primary and at most two quiet actions, in a row.
fn actions(
	pad: &Pad,
	note: &Note,
	run: impl Fn(Act) + Clone + Send + Sync + 'static,
) -> Option<Element> {
	if note.primary.is_none() && note.quiet.is_empty() {
		return None;
	}
	let primary = note.primary.as_ref().map(|button| {
		let label = if pad.busy {
			En.jot_adding().to_owned()
		} else {
			button.label.clone()
		};
		let act = button.act.clone();
		let run = run.clone();
		let reason = if pad.busy {
			Some(En.jot_adding().to_owned())
		} else {
			button.reason.clone()
		};
		primary_button(label)
			.test_id("jot-primary")
			.unavailable(reason)
			.on_press(move || run(act.clone()))
	});
	const QUIET: [&str; 2] = ["jot-quiet-0", "jot-quiet-1"];
	let quiet = note.quiet.iter().take(QUIET.len()).enumerate().map(
		|(index, Button { label, act, .. })| {
			let act = act.clone();
			let run = run.clone();
			let element = calm::action(label.clone())
				.test_id(QUIET[index])
				.class("relative px-1")
				.class(crate::theme::TEXT_INK_2)
				.on_press(move || run(act.clone()));
			draws_focus(
				QUIET[index],
				element,
				InkShape::Rectangle,
				101 + index as i64,
			)
		},
	);
	let reason = note
		.primary
		.as_ref()
		.and_then(|button| button.reason.clone())
		.filter(|_| !pad.busy);
	Some(
		View()
			.test_id("jot-actions")
			.class("flex-row flex-wrap items-center gap-x-3.5 gap-y-1 pt-2")
			.children(primary)
			.children(quiet)
			.children(reason.map(|reason| {
				Text(reason)
					.class("text-[0.8125rem]")
					.class(crate::theme::TEXT_INK_3)
			})),
	)
}

/// What Jot last did, with Undo, for nine seconds.
pub(crate) fn toast(
	session: &Session,
	navigation: &Navigation,
	accounts: BudgetAccounts,
) -> Element {
	let jot = session.jot();
	let shown = jot.toast.get().filter(|toast| {
		toast.check.is_none()
			|| jot.read.with(|read| {
				read.as_ref().is_some_and(|read| {
					read.generation == session.generation()
						&& crate::navigation::entity_id(&navigation.current()).as_deref()
							== Some(&read.entity_id)
				})
			})
	});
	let message = shown
		.as_ref()
		.map(|toast| toast.message.clone())
		.unwrap_or_default();
	View()
		.test_id("jot-notice")
		.class("absolute left-3 right-3 bottom-3 max-w-[560px] min-[1200px]:left-6")
		.child(
			Text(message)
				.test_id("jot-toast-live")
				.aria_live(Live::Polite)
				.class("absolute size-px overflow-hidden"),
		)
		.children(shown.map(|toast| {
			let undo = toast.undo.clone().map(|undo| {
				let session = session.clone();
				let navigation = navigation.clone();
				draws_focus(
					"jot-undo",
					calm::action(En.jot_undo())
						.test_id("jot-undo")
						.class("relative px-1")
						.on_press(move || act::undo(&session, &navigation, accounts, undo.clone())),
					InkShape::Rectangle,
					131,
				)
			});
			let show = toast.show.clone().map(|route| {
				let navigation = navigation.clone();
				let jot = jot.clone();
				draws_focus(
					"jot-show",
					calm::action(En.jot_show())
						.test_id("jot-show")
						.class("relative px-1")
						.on_press(move || {
							jot.toast.set(None);
							navigation.navigate(route.clone());
						}),
					InkShape::Rectangle,
					132,
				)
			});
			let other = toast.other.clone().map(|(route, name)| {
				let navigation = navigation.clone();
				let jot = jot.clone();
				draws_focus(
					"jot-instead",
					calm::action(En.jot_instead(&name))
						.test_id("jot-instead")
						.class("relative px-1")
						.on_press(move || {
							jot.toast.set(None);
							navigation.navigate(route.clone());
						}),
					InkShape::Rectangle,
					133,
				)
			});
			let check = toast.check.map(|label| {
				let session = session.clone();
				let navigation = navigation.clone();
				calm::action(label)
					.test_id("jot-check")
					.on_press(move || super::check_read(&session, &navigation))
			});
			let dismiss = jot.clone();
			View()
				.test_id("jot-toast")
				.class("flex-row flex-wrap items-center gap-x-3 rounded-lg px-3")
				.class(crate::theme::BG_MIST_2)
				.child(
					Text(toast.message.clone())
						.aria_hidden(true)
						.class("min-w-0 flex-1 text-sm"),
				)
				.children(undo)
				.children(show)
				.children(other)
				.children(check)
				.child(draws_focus(
					"jot-dismiss",
					ledger_layout::icon_button(En.jot_dismiss(), Icon::Close)
						.class("relative")
						.on_press(move || dismiss.toast.set(None)),
					InkShape::Ellipse,
					134,
				))
		}))
}

/// The chooser's field in a drawn frame, which turns heavier and blue while
/// the field holds focus, pointer or keyboard.
fn chooser_field(input: Element) -> Element {
	let frame = Ink::outline(
		InkShape::Rectangle,
		Canvas::new(160.0, 36.0),
		87,
		OPENBUDGET,
	)
	.outlined(CONTROL)
	.filled(FillStyle::Solid, PAPER);
	let focus = FocusOutline::new(
		&frame,
		BALLPOINT,
		FocusIndicator::WhileFocused,
		("jot", "jot-chooser-input"),
	);
	View()
		.class("relative")
		.child(layer(&frame.drawing()))
		.child(focus.indicator())
		.child(focus.control(input))
}

/// The Plan route's month for a month key, as "2026-12".
fn plan_month(key: i32) -> Option<String> {
	crate::routes::budgets::entity_id::plan::month_date(key)
		.map(|month| month.format("%Y-%m").to_string())
}

/// The note's one primary button, as wide as its words, so the quiet
/// actions sit beside it rather than under it.
fn primary_button(label: String) -> Element {
	let ink = leptoskit_skribble::skribble_core::components::button(
		leptoskit_skribble::skribble_core::components::ButtonVariant::Primary,
		97,
		OPENBUDGET,
	);
	crate::components::sketch::drawn_control(
		Pressable(label.clone())
			.class("relative min-h-11 items-center justify-center self-start px-6 py-2")
			.class(BODY)
			.class(tone_class("text", ink.content_tone())),
		&ink,
		FocusIndicator::WhileFocusVisible,
		("jot", "jot-primary"),
	)
	.child(Text(label).class("text-[1.0625rem] font-semibold text-center"))
}
