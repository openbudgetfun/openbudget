//! Shared create/edit screen and the two-step journal posting lifecycle.

mod model;
mod view;

use std::sync::Arc;

use leptoskit::prelude::*;
use crate::remember_keyed;
use openbudget_api::Client;
use openbudget_api::EntityKind;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::ledger::JournalDraftConfirmation;
use openbudget_api::ledger::SaveDraftJournal;

use self::model::Chart;
use self::model::Draft;
use crate::admission;
use crate::components::calendar::DatePicker;
use crate::components::sketch::SketchButton;
use crate::routes::JournalDetail;
use crate::routes::JournalEdit;
use crate::routes::JournalManual;
use crate::routes::JournalNew;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::books::find_journal;
use crate::services::books::stored_date;
use crate::services::books::wire_date;
use crate::services::entity_today;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::session::{self};
use crate::services::tasks;

const UNKNOWN_CREATE: &str = "The earlier draft creation may have succeeded. Check Entries before creating another entry. New drafts for this entity are paused for this session.";
const DRAFT_CHANGED: &str =
	"This draft changed before posting. Open the journal to review the latest version.";
const ACCESS_CHANGED: &str = "Budget access changed. Check Entries before making any more changes.";

// The same intent owns every stage of this submission, including a direct
// save on platforms without a mobile check.
struct Submission {
	owner: Option<String>,
}

impl Submission {
	fn access_unchanged(&self, session: &Session, entity_id: &str) -> bool {
		let budget = session.budget_entity(entity_id);
		budget.as_ref().map(|entity| &entity.owner_id) == self.owner.as_ref()
			&& !budget.is_some_and(|entity| entity.archived_at.is_some())
	}
}

#[derive(Clone)]
enum Stage {
	Loading,
	LoadFailed,
	ReadOnly(String),
	Editing(Arc<Chart>),
	Confirming(Arc<Chart>),
	Checking(Arc<Chart>, Arc<Submission>),
	Saving(Arc<Submission>),
	Posting(Arc<Submission>),
	Recovery(&'static str),
}

impl Stage {
	fn submission(&self) -> Option<&Arc<Submission>> {
		match self {
			Self::Checking(_, intent) | Self::Saving(intent) | Self::Posting(intent) => {
				Some(intent)
			}
			_ => None,
		}
	}
}

enum Loaded {
	Editable(Chart, Draft),
	ReadOnly(String),
}

#[derive(Clone)]
struct Screen {
	navigation: Navigation,
	route: Route,
	entity_id: String,
	journal_id: Option<String>,
	session: Session,
	generation: u64,
	stage: RwSignal<Stage>,
	draft: RwSignal<Option<Draft>>,
	date_picker: DatePicker,
	message: RwSignal<Option<&'static str>>,
	dirty: RwSignal<bool>,
	discard_open: RwSignal<bool>,
	/// The amount the phone keypad is typing into: the line's key, whether
	/// it is the debit, and whether the next key replaces what is there.
	keypad: RwSignal<Option<(usize, bool, bool)>>,
	/// What the open account choices are narrowed to.
	find: RwSignal<String>,
}

/// An unsaved new entry kept for the session, so closing the editor, by
/// "Keep for later" or by leaving for another page, does not lose it. It
/// comes back the next time a new entry is started in the same budget.
#[derive(Clone)]
pub(crate) struct KeptDraft {
	draft: Draft,
	#[cfg(any(test, feature = "ios", feature = "android"))]
	_marker: std::sync::Weak<()>,
}

// A draft may outlive the visible budget list. Tie the local readiness
// guard to the draft itself so saving, discarding or clearing it releases
// the guard without maintaining another list of budgets or entries.
#[cfg(any(test, feature = "ios", feature = "android"))]
#[derive(Clone, Default)]
struct Drafts(Arc<()>);

#[cfg(any(test, feature = "ios", feature = "android"))]
impl session::SessionSlot for Drafts {
	fn on_sign_out(&self) {}
}

#[cfg(any(test, feature = "ios", feature = "android"))]
pub(crate) fn has_kept_draft(session: &Session) -> bool {
	Arc::weak_count(&session.slot::<Drafts>().0) != 0
}

impl std::fmt::Debug for KeptDraft {
	fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		formatter.write_str("KeptDraft")
	}
}

impl Screen {
	fn is_current(&self) -> bool {
		// The recovery page retains the stage, but unmounts the editor.
		self.navigation.current() == self.route && self.dirty.try_get_untracked().is_some()
	}

	fn active(&self) -> bool {
		self.is_current() && self.session.generation() == self.generation
	}

	fn load(&self) {
		self.stage.set(Stage::Loading);
		let screen = self.clone();

		tasks::spawn(async move {
			if !screen.active() {
				return;
			}

			let result = screen
				.session
				.request(|client, token| screen.read(client, token))
				.await;

			if !screen.active() {
				if screen.is_current() && !screen.session.is_signed_in() {
					crate::navigation::session_ended(&screen.navigation, &screen.session, Login);
				}
				return;
			}

			match result {
				Ok(Loaded::Editable(chart, draft)) => {
					let kept = screen.kept();
					screen.dirty.set(kept.is_some());
					screen.draft.set(Some(kept.unwrap_or(draft)));
					if screen.journal_id.is_none()
						&& screen
							.session
							.journal_create_blocked(screen.generation, &screen.entity_id)
					{
						screen.stage.set(Stage::Recovery(UNKNOWN_CREATE));
					} else {
						screen.stage.set(Stage::Editing(Arc::new(chart)));
					}
				}
				Ok(Loaded::ReadOnly(message)) => screen.stage.set(Stage::ReadOnly(message)),
				Err(_) => screen.stage.set(Stage::LoadFailed),
			}
		});
	}

	async fn read(&self, client: Client, token: String) -> Result<Loaded, Error> {
		let entity = client.entity(&token, &self.entity_id).await?;
		if entity.kind == EntityKind::Individual
			|| entity.accounting_mode != "ledger"
			|| entity.archived_at.is_some()
		{
			return Ok(Loaded::ReadOnly(
				"This entity does not have writable books.".into(),
			));
		}

		let currency = openbudget_money::currency_for_code(&entity.base_currency_code)
			.ok_or(Error::InvalidPayload)?;
		let lock = client
			.ledger_lock(&token, &self.entity_id)
			.await?
			.map(|lock| {
				if lock.entity_id != self.entity_id {
					return Err(Error::InvalidPayload);
				}
				stored_date(&lock.lock_date).ok_or(Error::InvalidPayload)
			})
			.transpose()?;

		let edit = if let Some(id) = &self.journal_id {
			let Some(journal) = find_journal(&client, &token, &self.entity_id, id).await? else {
				return Ok(Loaded::ReadOnly("Journal not found in this entity.".into()));
			};

			if journal.status != "draft" {
				return Ok(Loaded::ReadOnly(
					"Only drafts can be edited. Posted journals are immutable.".into(),
				));
			}

			let date = stored_date(&journal.date).ok_or(Error::InvalidPayload)?;
			if let Some(lock) = lock.filter(|&lock| date <= lock) {
				return Ok(Loaded::ReadOnly(format!(
					"This draft is in a period locked through {}.",
					lock.format("%-d %b %Y")
				)));
			}

			let Some(source) = model::source(&journal) else {
				return Ok(Loaded::ReadOnly(
					"This journal’s source is read-only in Kit.".into(),
				));
			};

			let lines = client.journal_lines(&token, id).await?;
			if lines.iter().any(|line| &line.journal_id != id) {
				return Err(Error::InvalidPayload);
			}

			Some(Draft::edit(journal, date, source, lines, currency))
		} else {
			None
		};

		let mut accounts = client
			.ledger_accounts_including_archived(&token, &self.entity_id)
			.await?;
		if accounts
			.iter()
			.any(|account| account.entity_id != self.entity_id || account.id.is_none())
		{
			return Err(Error::InvalidPayload);
		}
		accounts.sort_by(|left, right| left.code.cmp(&right.code));
		let draft = match edit {
			Some(draft) => draft,
			None => Draft::new(entity_today(&entity.time_zone).ok_or(Error::InvalidPayload)?),
		};

		Ok(Loaded::Editable(
			Chart {
				currency,
				accounts,
				lock,
			},
			draft,
		))
	}

	fn editing(&self) -> bool {
		self.active()
			&& !self.discard_open.get_untracked()
			&& matches!(self.stage.get_untracked(), Stage::Editing(_))
	}

	fn change(&self, mutate: impl FnOnce(&mut Draft)) {
		if self.editing() {
			self.draft.update(|value| {
				if let Some(draft) = value {
					mutate(draft);
					self.dirty.set(true);
				}
			});
			self.keep();
		}
	}

	/// The unsaved new entry kept from earlier in the session, if any.
	fn kept(&self) -> Option<Draft> {
		if self.journal_id.is_some() {
			return None;
		}
		self.session
			.books_memory()
			.for_budget(&self.entity_id)
			.with_untracked(|state| state.kept.clone())
			.map(|KeptDraft { mut draft, .. }| {
				draft.picking = None;
				draft
			})
	}

	/// Keep the new entry as it stands, until it is saved or discarded.
	fn keep(&self) {
		if self.journal_id.is_some() {
			return;
		}
		if let Some(draft) = self
			.draft
			.get_untracked()
			.filter(|draft| draft.id.is_none())
		{
			let kept = KeptDraft {
				draft,
				#[cfg(any(test, feature = "ios", feature = "android"))]
				_marker: Arc::downgrade(&self.session.slot::<Drafts>().0),
			};
			self.session
				.books_memory()
				.for_budget(&self.entity_id)
				.update(|state| state.kept = Some(kept));
		}
	}

	fn forget_kept(&self) {
		if self.journal_id.is_none() {
			self.session
				.books_memory()
				.for_budget(&self.entity_id)
				.update(|state| state.kept = None);
		}
	}

	/// Close what is open inside the editor, one thing at a time, and leave
	/// when nothing is: the sheet's close, Escape and system Back all go
	/// through here.
	fn step_back(&self) -> bool {
		if !self.is_current() {
			return false;
		}
		if self.dismiss_date_picker() {
			return true;
		}
		if self.discard_open.get_untracked() {
			self.discard_open.set(false);
		} else if self.keypad.get_untracked().is_some() {
			self.keypad.set(None);
		} else if self.active() && matches!(self.stage.get_untracked(), Stage::Confirming(_)) {
			self.cancel_confirmation();
		} else if self.active()
			&& matches!(self.stage.get_untracked(), Stage::Editing(_))
			&& self
				.draft
				.with_untracked(|draft| draft.as_ref().is_some_and(|draft| draft.picking.is_some()))
		{
			self.pick_account(None);
		} else {
			self.request_exit();
		}
		true
	}

	fn pick_account(&self, key: Option<usize>) {
		if self.editing() {
			self.draft.update(|draft| {
				if let Some(draft) = draft {
					draft.picking = key;
				}
			});
		}
	}

	fn dismiss_date_picker(&self) -> bool {
		self.editing() && self.date_picker.dismiss()
	}

	fn exit_enabled(&self) -> bool {
		!matches!(self.stage.get(), Stage::Saving(_) | Stage::Posting(_)) || !self.active()
	}

	fn request_exit(&self) {
		if !self.is_current()
			|| (self.active()
				&& matches!(
					self.stage.get_untracked(),
					Stage::Saving(_) | Stage::Posting(_)
				)) {
			return;
		}
		if self.dismiss_date_picker() {
			return;
		}
		if self.active()
			&& let Stage::Checking(chart, _) = self.stage.get_untracked()
		{
			self.stage.set(Stage::Editing(chart));
			return;
		}

		if self.discard_open.get_untracked() {
			self.discard_open.set(false);
		} else if self.dirty.get_untracked()
			&& matches!(
				self.stage.get_untracked(),
				Stage::Editing(_) | Stage::Confirming(_)
			) {
			self.discard_open.set(true);
		} else {
			leave_editor(
				&self.navigation,
				&self.entity_id,
				self.journal_id.as_deref(),
			);
		}
	}

	/// Leave with the unsaved new entry kept for later in the session.
	fn keep_and_leave(&self) {
		if self.is_current() && self.discard_open.get_untracked() {
			self.keep();
			leave_editor(
				&self.navigation,
				&self.entity_id,
				self.journal_id.as_deref(),
			);
		}
	}

	fn keep_editing(&self) {
		if self.is_current() {
			self.discard_open.set(false);
		}
	}

	fn discard_and_leave(&self) {
		if self.is_current() && self.discard_open.get_untracked() {
			self.forget_kept();
			leave_editor(
				&self.navigation,
				&self.entity_id,
				self.journal_id.as_deref(),
			);
		}
	}

	fn confirm(&self) {
		if !self.active() || self.discard_open.get_untracked() {
			return;
		}

		if let Stage::Editing(chart) = self.stage.get_untracked()
			&& let Some(draft) = self.draft.get_untracked()
			&& draft.prepare(&chart).is_ok()
		{
			self.stage.set(Stage::Confirming(chart));
		}
	}

	fn cancel_confirmation(&self) {
		if self.active()
			&& let Stage::Confirming(chart) = self.stage.get_untracked()
		{
			self.stage.set(Stage::Editing(chart));
		}
	}

	fn checking(&self, intent: &Arc<Submission>) -> bool {
		self.active()
			&& matches!(self.stage.get_untracked(), Stage::Checking(_, current) if Arc::ptr_eq(&current, intent))
			&& !self.discard_open.get_untracked()
	}

	fn owns_submission(&self, intent: &Arc<Submission>) -> bool {
		if !self.active()
			|| !self.session.is_signed_in()
			|| !self
				.stage
				.get_untracked()
				.submission()
				.is_some_and(|current| Arc::ptr_eq(current, intent))
			|| self.discard_open.get_untracked()
		{
			return false;
		}
		if !intent.access_unchanged(&self.session, &self.entity_id) {
			self.stage.set(Stage::Recovery(ACCESS_CHANGED));
			return false;
		}
		true
	}

	fn submit(&self, post: bool) {
		if !self.active() || self.discard_open.get_untracked() {
			return;
		}

		let chart = match (self.stage.get_untracked(), post) {
			(Stage::Editing(chart), false) | (Stage::Confirming(chart), true) => chart,
			_ => return,
		};
		let Some(draft) = self.draft.get_untracked() else {
			return;
		};
		let Ok(prepared) = draft.prepare(&chart) else {
			return;
		};

		// An explicit Save replaces even an unchanged draft. Posting an
		// already reviewed draft still avoids a second write.
		let save_first = !post || !draft.saved;
		if !save_first && draft.id.is_none() {
			return;
		}
		if draft.id.is_none()
			&& self
				.session
				.journal_create_blocked(self.generation, &self.entity_id)
		{
			self.stage.set(Stage::Recovery(UNKNOWN_CREATE));
			return;
		}
		// A cancelled check can finish after a second confirmation on this same screen.
		let intent = Arc::new(Submission {
			owner: self
				.session
				.budget_entity(&self.entity_id)
				.map(|e| e.owner_id),
		});
		let check = admission::check();
		self.stage.set(match &check {
			Some(_) => Stage::Checking(chart.clone(), intent.clone()),
			None if save_first => Stage::Saving(intent.clone()),
			None => Stage::Posting(intent.clone()),
		});
		self.message.set(None);
		let screen = self.clone();

		tasks::spawn(async move {
			if !screen.owns_submission(&intent) {
				return;
			}
			let permit = if let Some(check) = check {
				let admission = check.await;
				if !screen.owns_submission(&intent) {
					if let Ok(unused) = admission {
						unused.settle().await;
					}
					return;
				}
				match admission {
					Ok(permit) => permit,
					Err(message) => {
						screen.message.set(Some(message));
						screen.stage.set(Stage::Editing(chart));
						return;
					}
				}
			} else {
				admission::Permit::disabled()
			};

			let date = wire_date(prepared.date);
			let confirmation = JournalDraftConfirmation {
				date: &date,
				reference: &prepared.reference,
				narration: prepared.narration.as_deref(),
				source: prepared.source,
				lines: &prepared.lines,
			};
			let mut id = draft.id;
			// request_once can reject a stale session before calling its closure.
			// After the first dispatch, interruptions must leave the token open.
			let mut dispatched = false;
			if save_first {
				let creating = id.is_none();
				if creating
					&& !screen
						.session
						.begin_journal_create(screen.generation, &screen.entity_id)
				{
					if screen.owns_submission(&intent) {
						screen.stage.set(Stage::Recovery(UNKNOWN_CREATE));
					}
					permit.settle().await;
					return;
				}

				screen.stage.set(Stage::Saving(intent.clone()));
				let result = screen
					.session
					.request_once(screen.generation, |client, token| {
						dispatched = true;
						let expected_id = id.as_deref();
						let screen = &screen;
						let confirmation = &confirmation;
						async move {
							let journal = client
								.save_journal(
									&token,
									&SaveDraftJournal {
										entity_id: &screen.entity_id,
										date: confirmation.date,
										lines: confirmation.lines,
										journal_id: expected_id,
										reference: confirmation.reference,
										narration: confirmation.narration,
										source: confirmation.source,
									},
								)
								.await?;
							if journal.entity_id != screen.entity_id
								|| journal.status != "draft"
								|| stored_date(&journal.date) != Some(prepared.date)
								|| journal.source != confirmation.source.as_str()
							{
								return Err(Error::InvalidPayload);
							}

							journal
								.id
								.filter(|actual| {
									!actual.is_empty() && expected_id.is_none_or(|id| id == actual)
								})
								.ok_or(Error::InvalidPayload)
						}
					})
					.await;

				if !dispatched {
					if creating {
						screen
							.session
							.finish_journal_create(screen.generation, &screen.entity_id);
					}
					permit.settle().await;
					return;
				}

				// A detached editor cannot replace its kept new entry with the
				// returned ID. Do not let reopening that entry create a duplicate.
				let current = screen.owns_submission(&intent);
				let definitive_refusal = result.as_ref().is_err_and(refused);
				if creating && ((current && result.is_ok()) || definitive_refusal) {
					screen
						.session
						.finish_journal_create(screen.generation, &screen.entity_id);
				}

				if !current {
					return;
				}

				match result {
					Ok(saved) => {
						screen.forget_kept();
						screen.draft.update(|value| {
							if let Some(draft) = value {
								draft.record_save(saved.clone(), prepared.date);
							}
						});
						screen.dirty.set(false);
						id = Some(saved);
					}
					Err(error) => {
						screen.mutation_error(error, chart, false, creating);
						if definitive_refusal {
							permit.settle().await;
						}
						return;
					}
				}
			}

			let Some(id) = id else { return };
			if !post {
				screen.open_journal(id);
				permit.settle().await;
				return;
			}

			if !screen.owns_submission(&intent) {
				if !dispatched {
					permit.settle().await;
				}
				return;
			}
			screen.stage.set(Stage::Posting(intent.clone()));
			let result = screen
				.session
				.request_once(screen.generation, |client, token| {
					dispatched = true;
					let screen = &screen;
					let id = &id;
					let confirmation = &confirmation;
					async move {
						let journal = client
							.post_reviewed_journal(&token, id, confirmation)
							.await?;
						if journal.entity_id == screen.entity_id
							&& journal.id.as_ref() == Some(id)
							&& journal.status == "posted"
						{
							Ok(())
						} else {
							Err(Error::InvalidPayload)
						}
					}
				})
				.await;

			if !dispatched {
				permit.settle().await;
				return;
			}
			if !screen.owns_submission(&intent) {
				return;
			}
			match result {
				Ok(()) => screen.open_journal(id),
				Err(SessionError::Request(Error::Server {
					status: 400 | 409,
					exception: Some(ServerException::JournalDraftChanged),
				})) => screen.stage.set(Stage::Recovery(DRAFT_CHANGED)),
				Err(error) => {
					let definitive = refused(&error);
					screen.mutation_error(error, chart, true, false);
					if !definitive {
						return;
					}
				}
			}
			permit.settle().await;
		});
	}

	fn mutation_error(&self, error: SessionError, chart: Arc<Chart>, post: bool, create: bool) {
		if refused(&error)
			&& let Some(message) = crate::services::books::refusal(&error)
		{
			self.message.set(Some(message));
			self.stage.set(Stage::Editing(chart));
		} else if refused(&error) {
			let message = match (post, error) {
				(true, SessionError::Request(Error::Server { status: 401, .. })) => {
					"The draft is saved. Open the journal to refresh your session before posting again."
				}
				(false, SessionError::Request(Error::Server { status: 401, .. })) => {
					"Your session expired. Open Journals again to refresh your session."
				}
				(true, _) => {
					"The draft is saved. The server refused to post it. Review the journal or try posting again."
				}
				(false, _) => {
					"The server refused to save the draft. Review the date, period lock and journal lines."
				}
			};
			self.message.set(Some(message));
			self.stage.set(Stage::Editing(chart));
		} else {
			let message = match (post, create) {
				(true, _) => {
					"Posting could not be confirmed. Open the journal to check its status."
				}
				(false, true) => UNKNOWN_CREATE,
				(false, false) => {
					"The save could not be confirmed. Open the journal to check the saved draft."
				}
			};
			self.stage.set(Stage::Recovery(message));
		}
	}

	fn open_journal(&self, id: String) {
		crate::navigation::return_to(
			&self.navigation,
			JournalDetail {
				entity_id: self.entity_id.clone(),
				journal_id: id,
			},
		);
	}
}

fn leave_editor(navigation: &Navigation, entity_id: &str, journal_id: Option<&str>) {
	let parent = match journal_id {
		Some(journal_id) => {
			Route::JournalDetail(JournalDetail {
				entity_id: entity_id.into(),
				journal_id: journal_id.into(),
			})
		}
		None => {
			Route::JournalNew(JournalNew {
				entity_id: entity_id.into(),
			})
		}
	};
	crate::navigation::return_to(navigation, parent);
}

// the API returns 400 for a serialized validation failure and 401/403
// before endpoint dispatch. A transport failure, 5xx or malformed success
// can happen after the write and must never reopen the submit controls.
pub(crate) fn refused(error: &SessionError) -> bool {
	matches!(
		error,
		SessionError::Request(
			Error::Server {
				status: 401 | 403,
				..
			} | Error::Server {
				status: 400,
				exception: Some(
					ServerException::Validation
						| ServerException::Books(_)
						| ServerException::NotFound
						| ServerException::Forbidden
						| ServerException::AuthenticationRequired
				),
			}
		)
	)
}

pub(super) fn page(entity_id: &str, journal_id: Option<&str>, navigation: &Navigation) -> Element {
	let title = if journal_id.is_some() {
		"Edit entry"
	} else {
		"New entry"
	};
	let fallback = |body| {
		let navigation = navigation.clone();
		let entity_id = entity_id.to_owned();
		let journal_id = journal_id.map(str::to_owned);
		view::frame(title, body, true, move || {
			leave_editor(&navigation, &entity_id, journal_id.as_deref())
		})
	};
	let Some(session) = session::current() else {
		return fallback(Text(session::unavailable_message()));
	};
	if session.signed_out() {
		let navigation = navigation.clone();
		return fallback(
			View()
				.child(Text("Sign in to work with journals."))
				.child(SketchButton("Sign in").on_press(move || navigation.replace(Login))),
		);
	}

	let route = match journal_id {
		Some(id) => {
			Route::JournalEdit(JournalEdit {
				entity_id: entity_id.into(),
				journal_id: id.into(),
			})
		}
		None => {
			Route::JournalManual(JournalManual {
				entity_id: entity_id.into(),
			})
		}
	};
	let generation = session.generation();
	let key = (entity_id, journal_id, generation);
	let stage = remember_keyed(&key, || Stage::Loading);
	// Access can change while admission is pending, before its task resumes.
	// Show only the exit and recovery notice, without loading membership or
	// rendering any of the old budget's data.
	if let Some(intent) = stage.get().submission()
		&& session.is_signed_in()
		&& !intent.access_unchanged(&session, entity_id)
	{
		stage.set(Stage::Recovery(ACCESS_CHANGED));
	}
	if matches!(stage.get_untracked(), Stage::Recovery(ACCESS_CHANGED)) {
		return fallback(Status(ACCESS_CHANGED));
	}
	if let Err(reason) = crate::services::books::access(entity_id) {
		return Text(reason).class("p-4");
	}
	let screen = Screen {
		navigation: navigation.clone(),
		route,
		entity_id: entity_id.into(),
		journal_id: journal_id.map(str::to_owned),
		session,
		generation,
		stage,
		draft: remember_keyed(&key, || None),
		date_picker: DatePicker::new(&key),
		keypad: remember_keyed(&key, || None),
		find: remember_keyed(&key, String::new),
		message: remember_keyed(&key, || None),
		dirty: remember_keyed(&key, || false),
		discard_open: remember_keyed(&key, || false),
	};
	let init = screen.clone();
	let _started = remember_keyed(&key, move || {
		init.load();
		true
	});

	view::render(&screen, title)
}

pub(crate) use view::frame;

/// A draft checked by the editor's own rules and ready to post from its
/// details without opening the editor: the server receives exactly the
/// confirmation the editor would send for the same draft.
pub(crate) struct Reviewed {
	date: String,
	reference: String,
	narration: Option<String>,
	source: openbudget_api::ledger::DraftJournalSource,
	lines: Vec<openbudget_api::ledger::JournalLineInput>,
}

impl Reviewed {
	pub(crate) fn confirmation(&self) -> JournalDraftConfirmation<'_> {
		JournalDraftConfirmation {
			date: &self.date,
			reference: &self.reference,
			narration: self.narration.as_deref(),
			source: self.source,
			lines: &self.lines,
		}
	}
}

/// Check `journal`, a stored draft with its `lines`, as the editor would
/// before posting it. The error says why it cannot be posted as it stands.
pub(crate) fn review_draft(
	journal: &openbudget_api::ledger::Journal,
	lines: &[openbudget_api::ledger::JournalLine],
	accounts: &[openbudget_api::ledger::LedgerAccount],
	lock: Option<chrono::NaiveDate>,
	base_currency: &str,
) -> Result<Reviewed, String> {
	if journal.status != "draft" {
		return Err("Only drafts can be posted.".into());
	}
	let date = stored_date(&journal.date).ok_or("This draft’s date could not be read.")?;
	let source = model::source(journal).ok_or("This journal’s source is read-only in Kit.")?;
	let currency = openbudget_money::currency_for_code(base_currency)
		.ok_or("This budget’s currency could not be read.")?;
	let mut accounts = accounts.to_vec();
	accounts.sort_by(|left, right| left.code.cmp(&right.code));
	let chart = Chart {
		currency,
		accounts,
		lock,
	};
	let prepared =
		Draft::edit(journal.clone(), date, source, lines.to_vec(), currency).prepare(&chart)?;
	Ok(Reviewed {
		date: wire_date(prepared.date),
		reference: prepared.reference,
		narration: prepared.narration,
		source: prepared.source,
		lines: prepared.lines,
	})
}

#[cfg(test)]
mod tests;
