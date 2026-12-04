//! Jot: one line to add, go or ask from anywhere in a budget.
//!
//! The line sits where each layout puts it (the sidebar under the budget
//! switcher, the rail's first item, the phone's centre tab), and `⌘K` or `/`
//! opens it. What is written is read on the device on every keystroke by
//! [`openbudget_intake::sentence`], and the reading is shown as one note
//! ([`note::Note`]): a sentence whose facts are blanks to correct, and one
//! primary action. Nothing changes money until that action is pressed, and
//! every change it makes has an Undo.
//!
//! A file goes through the file door ([`crate::components::intake`]), as a
//! drop or a paste does.

mod act;
mod note;
mod view;

#[cfg(test)]
mod tests;

use leptoskit::native::FocusRequest;
use leptoskit::prelude::*;
use openbudget_intake::sentence::Name;
use openbudget_serverpod_client::BudgetMonth;
use reactive_graph::signal::ArcRwSignal;

use self::note::Edits;
pub(crate) use self::note::Field;
pub(crate) use self::view::Line;
pub(crate) use self::view::Shown;
pub(crate) use self::view::draws_focus;
pub(crate) use self::view::line;
pub(crate) use self::view::pad;
pub(crate) use self::view::toast;
use crate::components::plan_money::Change;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::reader::Intake;
use crate::services::reader::Material;
use crate::services::reader::Refusal;
use crate::services::session::Session;
use crate::services::tasks;
use crate::services::voice;
use crate::services::voice::Heard;
use crate::services::voice::Trouble;

/// Jot's state for the session: the open pad, what the budget's names are,
/// and what Jot last did.
#[derive(Clone)]
pub(crate) struct Jot {
	pad: ArcRwSignal<Option<Pad>>,
	facts: ArcRwSignal<Option<Facts>>,
	toast: ArcRwSignal<Option<Toast>>,
	/// Which of Jot's controls has focus, which draws its own outline.
	focus: ArcRwSignal<Option<&'static str>>,
	/// Counts the changes Jot made to the budget's money, so the screens
	/// that show it read it again.
	revision: ArcRwSignal<u64>,
	/// A move pressed on a note, which the Plan makes with its own calls,
	/// notice and Undo.
	request: ArcRwSignal<Option<Request>>,
	/// What the open note's move draws on the Plan. The pad sets it as it
	/// builds, only when it changes, so the Plan is drawn again only then.
	marks: ArcRwSignal<Option<Marks>>,
	/// The read by the model under way or finished, one at a time. It goes
	/// on when Jot closes, and says so when it is done.
	read: ArcRwSignal<Option<ModelRead>>,
}

/// A read by the model: what was sent, and where it stands.
#[derive(Clone)]
pub(crate) struct ModelRead {
	generation: u64,
	entity_id: String,
	/// Counts reads, so a stopped or replaced read's answer is dropped.
	serial: u64,
	material: Material,
	state: ReadState,
}

/// Where a read by the model stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ReadState {
	/// Finding out whether the person said yes on this device.
	Checking,
	/// Asking the person, the first time, before anything is sent.
	Asking,
	Reading,
	Read(Box<Intake>),
	Refused(Refusal),
}

#[derive(Clone, PartialEq, Eq)]
struct Marks {
	generation: u64,
	entity_id: String,
	month: i32,
	rows: Vec<(String, String)>,
}

/// A move for the Plan to make.
#[derive(Clone)]
struct Request {
	generation: u64,
	entity_id: String,
	month: i32,
	change: Change,
}

impl Default for Jot {
	fn default() -> Self {
		Self {
			pad: ArcRwSignal::new(None),
			facts: ArcRwSignal::new(None),
			toast: ArcRwSignal::new(None),
			focus: ArcRwSignal::new(None),
			revision: ArcRwSignal::new(0),
			request: ArcRwSignal::new(None),
			marks: ArcRwSignal::new(None),
			read: ArcRwSignal::new(None),
		}
	}
}

/// The open pad: the line, the corrections made on its note, and where
/// focus goes back to when it closes.
#[derive(Clone)]
struct Pad {
	generation: u64,
	entity_id: String,
	text: String,
	edits: Edits,
	/// The blank whose chooser is open.
	choosing: Option<Field>,
	/// The row Enter does, in a list of rows.
	highlight: usize,
	opener: Option<FocusRequest>,
	/// Whether the note's action is under way.
	busy: bool,
	error: Option<String>,
	/// Counts the keystrokes, so only the last one's pause is announced.
	typed: u64,
	/// The keystroke whose pause was last announced.
	settled: u64,
	/// Whether the line takes focus in the next build.
	focus_input: bool,
	/// Whether the chooser's field takes focus in the next build.
	focus_chooser: bool,
	/// The blank focus goes back to in the next build, its chooser closed.
	refocus: Option<Field>,
	/// Whether the phone's tab opened it: until something is written, the
	/// sheet offers the camera and a file under the line.
	capture: bool,
	/// Whether the phone's tab opened it. Focus goes back to the tab the
	/// way it does from the Add sheet, through the shell, which asks for it
	/// in the build after Jot closes.
	from_tab: bool,
	/// Whether the note shows the read by the model rather than what the
	/// line says. Typing on the line goes back to the line's note.
	reading: bool,
	/// While a note is recorded and written down, what the line said before
	/// it began: what is heard is written after it.
	listening: Option<String>,
	/// Whether the recording has stopped and is being written down.
	writing: bool,
	/// Whether the note asks for a yes before the first recording is sent.
	asking_speech: bool,
}

/// What the budget holds that Jot reads names and figures from.
#[derive(Clone)]
struct Facts {
	generation: u64,
	entity_id: String,
	load: Load,
	month: Option<BudgetMonth>,
	payees: Vec<Name>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Load {
	Loading,
	Ready,
	Failed,
}

/// What Jot says it did, for nine seconds, with a way back.
#[derive(Clone)]
struct Toast {
	message: String,
	undo: Option<Undo>,
	/// Where the change landed, when that is somewhere else.
	show: Option<Route>,
	/// The other reading of a place gone to.
	other: Option<(Route, String)>,
	/// The words of the action that opens a finished read by the model.
	check: Option<&'static str>,
}

#[derive(Clone)]
enum Undo {
	/// Removes a transaction Jot added.
	Added {
		entity_id: String,
		transaction: String,
		amount: String,
	},
}

impl Jot {
	/// Forgets everything, as when someone else signs in.
	pub(crate) fn clear(&self) {
		self.pad.set(None);
		self.facts.set(None);
		self.toast.set(None);
		self.read.set(None);
		self.focus.set(None);
		self.request.set(None);
		self.marks.set(None);
	}

	/// Keeps what the Plan draws in step with the note.
	fn mark(&self, marks: Option<Marks>) {
		let same = self.marks.with_untracked(|now| *now == marks);
		if !same {
			self.marks.try_set(marks);
		}
	}

	/// Takes the move pressed on a note for `month` in this budget, when
	/// there is one. The Plan makes it.
	pub(crate) fn take_request(
		&self,
		generation: u64,
		entity_id: &str,
		month: i32,
	) -> Option<Change> {
		let matches = self.request.with(|request| {
			request.as_ref().is_some_and(|request| {
				request.generation == generation
					&& request.entity_id == entity_id
					&& request.month == month
			})
		});
		if !matches {
			return None;
		}
		self.request
			.try_update(Option::take)
			.flatten()
			.map(|request| request.change)
	}

	/// Counts the changes Jot made to money, read by screens that show it.
	pub(crate) fn revision(&self) -> u64 {
		self.revision.get()
	}

	/// Whether the pad is open.
	pub(crate) fn is_open(&self) -> bool {
		self.pad.with(Option::is_some)
	}

	fn close(&self) {
		let opener = self
			.pad
			.with_untracked(|pad| pad.as_ref().and_then(|pad| pad.opener));
		let from_tab = self
			.pad
			.with_untracked(|pad| pad.as_ref().is_some_and(|pad| pad.from_tab));
		if from_tab {
			crate::components::budget_shell::focus_add_tab();
		}
		// A note closed while recording sends nothing.
		if self.listening() {
			voice::cancel();
		}
		self.pad.set(None);
		self.focus.set(None);
		if let (Some(opener), false) = (opener, from_tab) {
			opener.request();
		}
	}

	fn change(&self, change: impl FnOnce(&mut Pad)) {
		self.pad.update(|pad| {
			if let Some(pad) = pad {
				change(pad);
			}
		});
	}

	/// Whether the device is listening for a note.
	fn listening(&self) -> bool {
		self.pad
			.with_untracked(|pad| pad.as_ref().is_some_and(|pad| pad.listening.is_some()))
	}

	fn focused(&self, id: &'static str) -> bool {
		self.focus.with(|focus| *focus == Some(id))
	}

	fn set_focus(&self, id: &'static str, focused: bool) {
		let now = self.focus.try_get_untracked().flatten();
		if focused && now != Some(id) {
			self.focus.set(Some(id));
		} else if !focused && now == Some(id) {
			self.focus.set(None);
		}
	}
}

/// Records a spoken note, or stops recording and has it written down.
/// Before the first recording is sent, the note asks for a yes.
fn speak(session: &Session) {
	let jot = session.jot.clone();
	let Some((listening, writing)) = jot.pad.with_untracked(|pad| {
		pad.as_ref()
			.map(|pad| (pad.listening.is_some(), pad.writing))
	}) else {
		return;
	};
	if writing {
		return;
	}
	if listening {
		voice::stop();
		return;
	}
	let session = session.clone();
	tasks::spawn(async move {
		if voice::agreed().await {
			record(&session);
		} else {
			session.jot.change(|pad| {
				pad.asking_speech = true;
				pad.error = None;
			});
		}
	});
}

/// Says yes to sending recordings on this device, then records.
fn agree_to_speech(session: &Session) {
	session.jot.change(|pad| pad.asking_speech = false);
	let session = session.clone();
	tasks::spawn(async move {
		voice::agree().await;
		record(&session);
	});
}

/// Records a note in the pad's budget. What is heard is written on the
/// line, after what was there, as if typed, so the note reads it the same
/// way and nothing changes money until its action is pressed.
fn record(session: &Session) {
	let jot = session.jot.clone();
	let Some(key) = jot.pad.with_untracked(|pad| {
		pad.as_ref()
			.map(|pad| (pad.generation, pad.entity_id.clone()))
	}) else {
		return;
	};
	jot.change(|pad| {
		pad.listening = Some(pad.text.clone());
		pad.writing = false;
		pad.error = None;
	});
	let hearing = jot.clone();
	let same = key.clone();
	let started = voice::listen(session, &key.1, move |heard| {
		// A note closed, or opened again elsewhere, hears nothing more.
		let here = hearing.pad.with_untracked(|pad| {
			pad.as_ref()
				.is_some_and(|pad| (pad.generation, &pad.entity_id) == (same.0, &same.1))
		});
		if !here {
			return;
		}
		match heard {
			Heard::Writing => hearing.change(|pad| pad.writing = true),
			Heard::Words(words) => {
				let before = hearing
					.pad
					.with_untracked(|pad| pad.as_ref().and_then(|pad| pad.listening.clone()));
				if let Some(before) = before {
					act::type_text(&hearing, &voice::after(&before, &words));
				}
			}
			Heard::Ended => {
				hearing.change(|pad| {
					pad.listening = None;
					pad.writing = false;
					pad.focus_input = true;
				});
			}
			Heard::Trouble(trouble) => {
				hearing.change(|pad| pad.error = Some(trouble.message()));
			}
		}
	});
	if !started {
		jot.change(|pad| {
			pad.listening = None;
			pad.error = Some(Trouble::Failed.message());
		});
	}
}

/// Opens Jot in the budget on screen, with `text` already written, and
/// gives focus back to `opener` when it closes.
pub(crate) fn open(
	session: &Session,
	navigation: &Navigation,
	text: &str,
	opener: Option<FocusRequest>,
) {
	start(session, navigation, text, opener, false);
}

/// Opens Jot from the phone's tab: a short sheet with the line focused, and
/// the camera and a file under it.
pub(crate) fn capture(session: &Session, navigation: &Navigation, opener: FocusRequest) {
	let capture = crate::navigation::phone_width();
	start(session, navigation, "", Some(opener), capture);
	session.jot.change(|pad| pad.from_tab = capture);
}

fn start(
	session: &Session,
	navigation: &Navigation,
	text: &str,
	opener: Option<FocusRequest>,
	capture: bool,
) {
	let Some(entity_id) = crate::navigation::entity_id(&navigation.current()) else {
		return;
	};
	// The month may have changed since it was read, on the Plan above all,
	// and a move is worked out from it.
	let read = session.jot.facts.with_untracked(|facts| {
		facts.as_ref().is_some_and(|facts| {
			facts.generation == session.generation() && facts.entity_id == entity_id
		})
	});
	if read {
		act::reload_facts(session, &entity_id);
	}
	session.jot.toast.set(None);
	session.jot.pad.set(Some(Pad {
		generation: session.generation(),
		entity_id,
		text: text.to_owned(),
		edits: Edits::default(),
		choosing: None,
		highlight: 0,
		opener,
		busy: false,
		error: None,
		typed: 0,
		settled: 0,
		focus_input: true,
		focus_chooser: false,
		refocus: None,
		capture,
		from_tab: false,
		reading: false,
		listening: None,
		writing: false,
		asking_speech: false,
	}));
}

/// Opens Jot on the read by the model, from the notice that it finished.
pub(crate) fn check_read(session: &Session, navigation: &Navigation) {
	let text = session.jot.read.with_untracked(|read| {
		read.as_ref().map(|read| {
			match &read.material {
				Material::Text(text) => text.clone(),
				Material::File { .. } => String::new(),
			}
		})
	});
	let Some(text) = text else {
		return;
	};
	session.jot.toast.set(None);
	start(session, navigation, &text, None, false);
	session.jot.change(|pad| pad.reading = true);
}

/// Opens Jot and reads `material` with the model: a file the door cannot
/// read on the device.
pub(crate) fn read(
	session: &Session,
	navigation: &Navigation,
	material: Material,
	opener: Option<FocusRequest>,
) {
	start(session, navigation, "", opener, false);
	let Some(entity_id) = session
		.jot
		.pad
		.with_untracked(|pad| pad.as_ref().map(|pad| pad.entity_id.clone()))
	else {
		return;
	};
	let accounts =
		crate::services::budget_accounts::BudgetAccounts::for_budget(session, &entity_id);
	act::begin_read(session, accounts, material);
}

/// Opens Jot, or closes it when it is open: `⌘K`.
pub(crate) fn toggle(session: &Session, navigation: &Navigation) {
	if session.jot.pad.with_untracked(Option::is_some) {
		session.jot.close();
	} else {
		open(session, navigation, "", None);
	}
}

/// The words a move on Jot's note draws beside each category it changes on
/// `month`'s Plan, until the move is made or put away. Empty when the note
/// does not move money in that month.
pub(crate) fn marks(session: &Session, month: &BudgetMonth) -> Vec<(String, String)> {
	session.jot.marks.with(|marks| {
		marks
			.as_ref()
			.filter(|marks| {
				marks.generation == session.generation()
					&& marks.entity_id == month.entity_id
					&& marks.month == month.month
			})
			.map(|marks| marks.rows.clone())
			.unwrap_or_default()
	})
}
