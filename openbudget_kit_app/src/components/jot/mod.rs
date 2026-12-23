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
mod receipt;
mod view;

#[cfg(test)]
mod tests;

use leptoskit::native::FocusRequest;
use leptoskit::prelude::*;
use openbudget_intake::sentence::Name;
use openbudget_api::BudgetMonth;
use leptoskit::reactive::ArcRwSignal;

use self::note::Edits;
pub(crate) use self::note::Field;
pub(crate) use self::receipt::save_file;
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

/// Jot's state for the session: the open pad, what the budget's names are,
/// and what Jot last did.
#[derive(Clone)]
pub(crate) struct Jot {
	pad: ArcRwSignal<Option<Pad>>,
	/// Move the open draft aside while its owner checks the register.
	kept: ArcRwSignal<std::collections::HashMap<String, Pad>>,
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
	receipts_revision: ArcRwSignal<u64>,
	/// Counts the notices Jot tracked or stopped tracking, so the fines and
	/// fees screen reads them again.
	notices_revision: ArcRwSignal<u64>,
	/// Keeps stopped reads from reusing a serial while their tasks can still finish.
	read_serial: ArcRwSignal<u64>,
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
	/// Whether a fine or fee letter it found is tracked.
	tracked: Tracked,
}

/// Where tracking a fine or fee letter found by a read stands. A letter
/// whose date and amount were read is tracked without a press; the note
/// says so and offers Stop tracking.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tracked {
	/// Nothing to track, or not yet read.
	No,
	Tracking,
	Done(Box<openbudget_api::Notice>),
	Failed,
	/// The person stopped tracking it.
	Stopped,
}

/// Where a read by the model stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ReadState {
	/// Finding out whether the person said yes on this device.
	Checking,
	/// Asking before the first read on this device or a photo with decoded codes.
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
			kept: ArcRwSignal::default(),
			facts: ArcRwSignal::new(None),
			toast: ArcRwSignal::new(None),
			focus: ArcRwSignal::new(None),
			revision: ArcRwSignal::new(0),
			request: ArcRwSignal::new(None),
			marks: ArcRwSignal::new(None),
			read: ArcRwSignal::new(None),
			receipts_revision: ArcRwSignal::new(0),
			notices_revision: ArcRwSignal::new(0),
			read_serial: ArcRwSignal::new(0),
		}
	}
}

impl crate::services::session::SessionSlot for Jot {
	fn on_sign_out(&self) {
		self.clear();
	}

	fn on_accept(&self, switched: bool, _reauthenticated: bool) {
		if switched {
			self.clear();
		} else {
			self.park();
			self.clear_active();
		}
	}
}

impl Session {
	/// Jot: what is written on its line, and what it last did.
	pub(crate) fn jot(&self) -> Jot {
		self.slot()
	}
}

/// The open pad: the line, the corrections made on its note, and where
/// focus goes back to when it closes.
#[derive(Clone)]
struct Pad {
	id: std::sync::Arc<()>,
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
	unconfirmed: bool,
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
	receipt: Option<receipt::Capture>,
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
	#[cfg(any(test, phone_rollout))]
	pub(crate) fn has_unfinished_work(&self) -> bool {
		self.pad.with_untracked(Option::is_some)
			|| self.kept.with_untracked(|kept| !kept.is_empty())
			|| self.request.with_untracked(Option::is_some)
			|| self.read.with_untracked(Option::is_some)
	}

	/// Forgets everything, as when someone else signs in.
	pub(crate) fn clear(&self) {
		self.kept.update(|drafts| drafts.clear());
		self.clear_active();
	}

	fn clear_active(&self) {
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

	/// Says money changed outside Jot, such as an import, so the screens
	/// that read [`Self::revision`] read it again.
	pub(crate) fn money_changed(&self) {
		self.revision.update(|revision| *revision += 1);
	}

	/// Invalidates an open inbox after Jot keeps a receipt.
	pub(crate) fn receipts_revision(&self) -> u64 {
		self.receipts_revision.get()
	}

	pub(crate) fn notices_revision(&self) -> u64 {
		self.notices_revision.get()
	}

	/// Whether the pad is open.
	pub(crate) fn is_open(&self) -> bool {
		self.pad.with(Option::is_some)
	}

	fn park(&self) {
		self.pad.update(|pad| {
			if let Some(draft) = pad.take_if(|p| p.busy || p.unconfirmed) {
				self.kept.update(|drafts| {
					drafts.insert(draft.entity_id.clone(), draft);
				});
			}
		});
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
		self.park();
		// Before the pad: the Plan draws once, without the note's marks.
		self.mark(None);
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
	session.jot().change(|pad| pad.from_tab = capture);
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
	let jot = session.jot();
	jot.park();
	if jot
		.kept
		.with_untracked(|drafts| drafts.contains_key(&entity_id))
	{
		// Closing while the response is in flight cannot turn a successful
		// save into a second editable copy of the same entry.
		let creates = session.register_memory().creates(&entity_id);
		if creates.busy() {
			jot.toast.set(Some(Toast {
				message: "Save pending. Check the register before recording this entry again."
					.into(),
				undo: None,
				show: None,
				other: None,
				check: None,
			}));
			return;
		}
		jot.toast.set(None);
		let Some(mut kept) = jot
			.kept
			.try_update(|drafts| drafts.remove(&entity_id))
			.flatten()
		else {
			return;
		};
		kept.id = std::sync::Arc::new(());
		kept.generation = session.generation();
		kept.busy = false;
		kept.unconfirmed = creates.review().is_some();
		kept.error = None;
		kept.opener = opener;
		kept.focus_input = true;
		jot.pad.set(Some(kept));
		return;
	}
	// The month may have changed since it was read, on the Plan above all,
	// and a move is worked out from it.
	let read = session.jot().facts.with_untracked(|facts| {
		facts.as_ref().is_some_and(|facts| {
			facts.generation == session.generation() && facts.entity_id == entity_id
		})
	});
	if read {
		act::reload_facts(session, &entity_id);
	}
	session.jot().toast.set(None);
	session.jot().pad.set(Some(Pad {
		id: std::sync::Arc::new(()),
		generation: session.generation(),
		entity_id,
		text: text.to_owned(),
		edits: Edits::default(),
		choosing: None,
		highlight: 0,
		opener,
		busy: false,
		unconfirmed: false,
		error: None,
		typed: 0,
		settled: 0,
		focus_input: true,
		focus_chooser: false,
		refocus: None,
		capture,
		from_tab: false,
		reading: false,
		receipt: None,
	}));
}

/// Opens Jot on the read by the model, from the notice that it finished.
pub(crate) fn check_read(session: &Session, navigation: &Navigation) {
	let entity_id = crate::navigation::entity_id(&navigation.current());
	let text = session.jot().read.with_untracked(|read| {
		read.as_ref()
			.filter(|read| {
				read.generation == session.generation()
					&& entity_id.as_deref() == Some(&read.entity_id)
			})
			.map(|read| {
				match &read.material {
					Material::Text(text) => text.clone(),
					Material::File { .. } | Material::Receipt { .. } => String::new(),
				}
			})
	});
	let Some(text) = text else {
		return;
	};
	session.jot().toast.set(None);
	start(session, navigation, &text, None, false);
	session.jot().change(|pad| pad.reading = true);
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
		.jot()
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
	if session.jot().pad.with_untracked(Option::is_some) {
		session.jot().close();
	} else {
		open(session, navigation, "", None);
	}
}

/// The words a move on Jot's note draws beside each category it changes on
/// `month`'s Plan, until the move is made or put away. Empty when the note
/// does not move money in that month.
pub(crate) fn marks(session: &Session, month: &BudgetMonth) -> Vec<(String, String)> {
	session.jot().marks.with(|marks| {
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
