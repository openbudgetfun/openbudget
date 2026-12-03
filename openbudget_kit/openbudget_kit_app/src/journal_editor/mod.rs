//! Shared create/edit screen and the two-step journal posting lifecycle.

mod calendar;
mod model;
mod view;

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
use std::cell::RefCell;
use std::sync::Arc;

use leptoskit::native::FocusRequest;
use leptoskit::prelude::*;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::EntityKind;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::ServerException;
use openbudget_serverpod_client::ledger::JournalDraftConfirmation;
use openbudget_serverpod_client::ledger::SaveDraftJournal;

use self::calendar::DatePicker;
use self::model::Chart;
use self::model::Draft;
use self::model::stored_date;
use self::model::wire_date;
use crate::components::sketch::SketchButton;
use crate::routes::JournalDetail;
use crate::routes::JournalEdit;
use crate::routes::JournalManual;
use crate::routes::JournalNew;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::books::find_journal;
use crate::services::entity_today;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::session::{self};
use crate::services::tasks;

const UNKNOWN_CREATE: &str = "The earlier draft creation may have succeeded. Check Book entries before creating another entry. New drafts for this entity are paused for this session.";
const DRAFT_CHANGED: &str =
	"This draft changed before posting. Open the journal to review the latest version.";

#[derive(Clone)]
enum Stage {
	Loading,
	LoadFailed,
	ReadOnly(String),
	Editing(Arc<Chart>),
	Confirming(Arc<Chart>),
	Saving,
	Posting,
	Recovery(&'static str),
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
	date_picker: RwSignal<Option<DatePicker>>,
	date_focus: FocusRequest,
	show_details: RwSignal<bool>,
	message: RwSignal<Option<&'static str>>,
	dirty: RwSignal<bool>,
	discard_open: RwSignal<bool>,
}

impl Screen {
	fn is_current(&self) -> bool {
		self.navigation.current() == self.route && self.stage.try_get_untracked().is_some()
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
					screen.navigation.replace(Login);
				}
				return;
			}

			match result {
				Ok(Loaded::Editable(chart, draft)) => {
					screen.show_details.set(
						!draft.reference.trim().is_empty() || !draft.narration.trim().is_empty(),
					);
					screen.draft.set(Some(draft));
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
					"This draft is in a period locked through {lock}."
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
		}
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
		if !self.editing() || self.date_picker.get_untracked().is_none() {
			return false;
		}
		self.date_picker.set(None);
		self.date_focus.request();
		true
	}

	fn exit_enabled(&self) -> bool {
		!matches!(self.stage.get(), Stage::Saving | Stage::Posting) || !self.active()
	}

	fn request_exit(&self) {
		if !self.is_current()
			|| (self.active()
				&& matches!(self.stage.get_untracked(), Stage::Saving | Stage::Posting))
		{
			return;
		}
		if self.dismiss_date_picker() {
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

	fn keep_editing(&self) {
		if self.is_current() {
			self.discard_open.set(false);
		}
	}

	fn discard_and_leave(&self) {
		if self.is_current() && self.discard_open.get_untracked() {
			leave_editor(
				&self.navigation,
				&self.entity_id,
				self.journal_id.as_deref(),
			);
		}
	}

	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	fn handle_system_back(&self) -> bool {
		if !self.is_current() {
			return false;
		}
		if self.dismiss_date_picker() {
			return true;
		}

		if self.discard_open.get_untracked() {
			self.discard_open.set(false);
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

		if !post
			&& draft.saved
			&& let Some(id) = draft.id
		{
			self.open_journal(id);
			return;
		}

		self.stage.set(if draft.saved {
			Stage::Posting
		} else {
			Stage::Saving
		});
		self.message.set(None);
		let screen = self.clone();

		tasks::spawn(async move {
			if !screen.active() {
				return;
			}

			let date = wire_date(prepared.date);
			let confirmation = JournalDraftConfirmation {
				date: &date,
				reference: &prepared.reference,
				narration: prepared.narration.as_deref(),
				source: prepared.source,
				lines: &prepared.lines,
			};
			let mut id = draft.id;
			if !draft.saved {
				let creating = id.is_none();
				if creating
					&& !screen
						.session
						.begin_journal_create(screen.generation, &screen.entity_id)
				{
					screen.stage.set(Stage::Recovery(UNKNOWN_CREATE));
					return;
				}

				let result = screen
					.session
					.request_once(screen.generation, |client, token| {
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

				if creating && (result.is_ok() || result.as_ref().is_err_and(refused)) {
					screen
						.session
						.finish_journal_create(screen.generation, &screen.entity_id);
				}

				if !screen.active() {
					return;
				}

				match result {
					Ok(saved) => {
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
						return;
					}
				}
			}

			let Some(id) = id else { return };
			if !post {
				screen.open_journal(id);
				return;
			}

			screen.stage.set(Stage::Posting);
			let result = screen
				.session
				.request_once(screen.generation, |client, token| {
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

			if screen.active() {
				match result {
					Ok(()) => screen.open_journal(id),
					Err(SessionError::Request(Error::Server {
						status: 400,
						exception: Some(ServerException::JournalDraftChanged),
					})) => screen.stage.set(Stage::Recovery(DRAFT_CHANGED)),
					Err(error) => screen.mutation_error(error, chart, true, false),
				}
			}
		});
	}

	fn mutation_error(&self, error: SessionError, chart: Arc<Chart>, post: bool, create: bool) {
		if refused(&error) {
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

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
thread_local! {
	static SYSTEM_BACK_EDITOR: RefCell<Option<Screen>> = const { RefCell::new(None) };
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(super) fn clear_system_back() {
	SYSTEM_BACK_EDITOR.set(None);
}

#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
pub(super) fn handle_system_back() -> bool {
	let editor = SYSTEM_BACK_EDITOR.with_borrow(Clone::clone);
	editor.is_some_and(|screen| screen.handle_system_back())
}

// Serverpod returns 400 for a serialized validation failure and 401/403
// before endpoint dispatch. A transport failure, 5xx or malformed success
// can happen after the write and must never reopen the submit controls.
fn refused(error: &SessionError) -> bool {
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
		"Edit book entry"
	} else {
		"New book entry"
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
	if !session.is_signed_in() {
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
	let screen = Screen {
		navigation: navigation.clone(),
		route,
		entity_id: entity_id.into(),
		journal_id: journal_id.map(str::to_owned),
		session,
		generation,
		stage: remember_keyed(&key, || Stage::Loading),
		draft: remember_keyed(&key, || None),
		date_picker: remember_keyed(&key, || None),
		date_focus: FocusRequest::new(),
		show_details: remember_keyed(&key, || false),
		message: remember_keyed(&key, || None),
		dirty: remember_keyed(&key, || false),
		discard_open: remember_keyed(&key, || false),
	};
	let init = screen.clone();
	let _started = remember_keyed(&key, move || {
		init.load();
		true
	});

	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	SYSTEM_BACK_EDITOR.set(Some(screen.clone()));

	view::render(&screen, title)
}

pub(crate) use view::frame;

#[cfg(test)]
mod tests;
