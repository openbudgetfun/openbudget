//! Receipt review and explicit actions that send an original to the server.
mod files;
mod review;
mod view;

#[cfg(test)]
mod tests;

pub(crate) use files::SelectedFile;
#[cfg(test)]
pub(crate) use files::TEST_OPENED;
#[cfg(test)]
pub(crate) use files::TEST_SCAN_REPLY;
pub(crate) use files::Upload;
pub(crate) use files::can_take_photo;
pub(crate) use files::open_link;
#[allow(unused_imports)]
#[cfg(any(
	test,
	all(
		target_arch = "wasm32",
		any(feature = "ios", feature = "android"),
		not(feature = "web")
	)
))]
pub(crate) use files::pick_file_for_intake;
#[cfg(test)]
pub(crate) use files::test_staged;
pub(crate) use files::upload;
use futures::future::AbortHandle;
use futures::future::AbortRegistration;
use futures::future::Abortable;
use leptoskit::native::FocusRequest;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_plugin_gemma as gemma;
use leptoskit_plugin_gemma::Availability;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::ledger::Journal;
use openbudget_api::receipt::ReceiptSuggestions;

use self::files::Source;
use self::review::Chart;
use self::review::INVALID_AMOUNTS;
use self::review::Review;
use self::review::UNBALANCED_AMOUNTS;
use crate::components::calendar::DatePicker;
use crate::components::sketch::SketchButton;
use crate::navigation::return_to;
use crate::routes::JournalDetail;
use crate::routes::JournalNew;
use crate::routes::JournalReceipt;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::books;
use openbudget_messages::En;
use openbudget_messages::Messages;
use crate::services::entity_today;
use crate::services::session;
use crate::services::tasks;

#[derive(Clone, Copy, Default, PartialEq)]
enum Step {
	#[default]
	Choose,
	Review,
	Existing,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Busy {
	#[default]
	Idle,
	Picking,
	Reading,
	ReadingManually,
	ReadingOnDevice,
	Saving,
	Finding,
	Installing,
}

/// Why reading or saving stopped: the upload's own refusal, or the
/// request after it.
enum Failure {
	Upload(&'static str),
	Request(session::SessionError),
}

/// What failed when a receipt could not be saved, and what to do next.
fn save_failure(failure: &Failure) -> &'static str {
	let request = match failure {
		Failure::Upload(message) => return message,
		Failure::Request(request) => request,
	};
	if let Some(refusal) = books::refusal(request) {
		return refusal;
	}
	let session::SessionError::Request(error) = request else {
		return En.receipt_upload_signed_out();
	};
	match error {
		// The save was sent once and its answer was lost: it may have
		// been kept, so say so rather than invite a duplicate.
		Error::Transport => En.receipt_save_unconfirmed(),
		Error::InvalidPayload => En.receipt_save_unreadable(),
		Error::Server {
			exception: Some(ServerException::Validation),
			..
		} => En.receipt_save_invalid(),
		Error::Server {
			exception: Some(ServerException::Forbidden),
			..
		} => En.receipt_save_role(),
		Error::Server {
			exception: Some(ServerException::NotFound),
			..
		} => En.receipt_save_gone(),
		_ => En.receipt_save_refused(),
	}
}

#[derive(Default)]
struct State {
	step: Step,
	busy: Busy,
	selected: Option<SelectedFile>,
	staged: Option<String>,
	review: Review,
	chart: Option<Chart>,
	message: Option<&'static str>,
	picking_account: Option<bool>,
	journals: Vec<Journal>,
	more: bool,
	existing: Option<Journal>,
	local: Option<Availability>,
	show_model: bool,
	show_details: bool,
	abort_local: Option<AbortHandle>,
}

#[derive(Clone)]
struct Screen {
	route: JournalReceipt,
	nav: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
	calendar: DatePicker,
	/// Focus for the step the page moves to: Enter details once a file is
	/// chosen, the review once it opens. Requested by the change itself, so
	/// keyboard and screen-reader users follow it.
	next: FocusRequest,
}

thread_local! {
	/// A receipt on its way from the file door to a new book entry: the
	/// budget, the session generation and the file.
	static HANDED: std::cell::RefCell<Option<(String, u64, crate::services::intake::Receipt)>> =
		const { std::cell::RefCell::new(None) };
}

/// Opens the receipt review for a new book entry in `entity_id` with
/// `receipt` already chosen. Nothing is uploaded until the person chooses
/// how to read it.
pub(crate) fn hand_over(
	nav: &Navigation,
	entity_id: &str,
	generation: u64,
	receipt: crate::services::intake::Receipt,
) {
	HANDED.set(Some((entity_id.to_owned(), generation, receipt)));
	nav.navigate(JournalReceipt {
		entity_id: entity_id.to_owned(),
		journal_id: None,
	});
}

/// Takes a photo with the camera, for the file door.
pub(crate) fn take_photo() -> impl Future<Output = Result<Option<SelectedFile>, &'static str>> {
	files::pick(Source::Camera)
}

pub(crate) fn page(route: &JournalReceipt, nav: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if session.signed_out() {
		let nav = nav.clone();
		return View()
			.child(Text("Sign in to add a receipt."))
			.child(SketchButton("Sign in").on_press(move || nav.replace(Login)));
	}
	let generation = session.generation();
	let key = (&route.entity_id, &route.journal_id, generation);
	let screen = Screen {
		route: route.clone(),
		nav: nav.clone(),
		session,
		generation,
		state: remember_keyed(&key, State::default),
		calendar: DatePicker::new(&key),
		next: FocusRequest::new(),
	};
	let initial = screen.clone();
	let _loaded = remember_keyed(&key, move || {
		initial.load();
		initial.check_local();
		true
	});
	// A receipt the file door handed over opens here as if just chosen.
	if let Some(receipt) = HANDED.with_borrow_mut(|handed| {
		handed
			.take_if(|(entity_id, generation, _)| {
				*entity_id == route.entity_id
					&& *generation == screen.generation
					&& route.journal_id.is_none()
			})
			.map(|(.., receipt)| receipt)
	}) {
		let taking = screen.clone();
		tasks::spawn(async move { taking.take(receipt) });
	}
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	{
		let back = screen.clone();
		crate::navigation::on_system_back(move || {
			if !back.active() {
				return false;
			}
			if !back.calendar.dismiss() {
				back.leave();
			}
			true
		});
	}
	view::render(&screen)
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.state.try_with_untracked(|_| ()).is_some()
			&& self.nav.current() == Route::JournalReceipt(self.route.clone())
	}

	fn load(&self) {
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let journal_id = screen.route.journal_id.clone();
			let result = screen
				.session
				.request(move |client, token| {
					let (entity_id, journal_id) = (entity_id.clone(), journal_id.clone());
					async move {
						let entity = client.entity(&token, &entity_id).await?;
						if entity.id.as_ref() != Some(&entity_id)
							|| entity.accounting_mode != "ledger"
							|| entity.archived_at.is_some()
						{
							return Err(Error::InvalidPayload);
						}
						let accounts = if let Some(journal_id) = journal_id {
							client
								.journal_receipts(&token, &entity_id, &journal_id)
								.await?;
							Vec::new()
						} else {
							client.ledger_accounts(&token, &entity_id).await?
						};
						if accounts
							.iter()
							.any(|account| account.entity_id != entity_id)
						{
							return Err(Error::InvalidPayload);
						}
						Ok(Chart {
							currency: entity.base_currency_code,
							today: entity_today(&entity.time_zone),
							accounts,
						})
					}
				})
				.await;
			if screen.active() {
				screen.state.update(|state| {
					match result {
						Ok(chart) => {
							state.chart = Some(chart);
							state.message = None;
						}
						Err(_) => {
							state.message =
								Some("Could not open receipts for these books. Try again.")
						}
					}
				});
			}
		});
	}

	fn select(&self, source: Source) {
		if !self.start(Busy::Picking) {
			return;
		}
		let selection = files::pick(source);
		let screen = self.clone();
		tasks::spawn(async move {
			let result = selection.await;
			screen.receive(result);
		});
	}

	/// Takes the file the picker, the camera or a drop gave, as the
	/// original to review. Nothing is uploaded yet.
	fn receive(&self, result: Result<Option<SelectedFile>, &'static str>) {
		if !self.active() {
			return;
		}
		match result {
			Ok(Some(selected)) => {
				self.discard_current();
				self.state.update(|state| {
					state.busy = Busy::Idle;
					state.selected = Some(selected);
					state.review = Review::default();
					state.step = Step::Choose;
					state.message = None;
					state.existing = None;
					state.show_model = false;
					state.show_details = false;
				});
				self.next.request();
			}
			Ok(None) => self.finish(None),
			Err(message) => self.finish(Some(message)),
		}
	}

	/// While the page is choosing a file, a receipt dropped or pasted on
	/// the window comes straight here instead of through the file door.
	fn accept_drops(&self) {
		let here = self.clone();
		let deliver = self.clone();
		crate::components::intake::wait_for_receipt(
			"Drop to use this receipt".into(),
			move || {
				here.active()
					&& here.state.with_untracked(|state| {
						state.step == Step::Choose && state.busy == Busy::Idle
					})
			},
			move |receipt| deliver.take(receipt),
		);
	}

	/// Takes a receipt the file door recognised, as the picker would.
	fn take(&self, receipt: crate::services::intake::Receipt) {
		if self.start(Busy::Picking) {
			self.receive(SelectedFile::from_receipt(&receipt).map(Some));
		}
	}

	fn start(&self, busy: Busy) -> bool {
		if !self.active() {
			return false;
		}
		self.state
			.try_update(|state| {
				if state.busy != Busy::Idle {
					return false;
				}
				state.busy = busy;
				state.message = None;
				true
			})
			.unwrap_or(false)
	}

	fn finish(&self, message: Option<&'static str>) {
		self.state.update(|state| {
			state.busy = Busy::Idle;
			state.abort_local = None;
			state.message = message;
		});
	}

	fn change_review(&self, operation: impl FnOnce(&mut Review)) {
		if self.active() {
			self.state.update(|state| {
				if matches!(state.busy, Busy::Idle | Busy::ReadingManually) {
					operation(&mut state.review);
					state.message = None;
				}
			});
		}
	}

	fn review(&self) {
		if !self.active() {
			return;
		}
		let abort = self.state.try_update(|state| {
			state.busy = match state.busy {
				Busy::Idle | Busy::ReadingOnDevice => Busy::Idle,
				Busy::Reading => Busy::ReadingManually,
				_ => return None,
			};
			state.step = Step::Review;
			state.message = None;
			state.abort_local.take()
		});
		if let Some(abort) = abort.flatten() {
			abort.abort();
		}
		self.next.request();
	}

	fn discard_current(&self) {
		if let Some(id) = self.state.try_update(|state| state.staged.take()).flatten() {
			let screen = self.clone();
			tasks::spawn(async move {
				screen.discard(id).await;
			});
		}
	}

	async fn discard(&self, receipt_id: String) {
		let entity_id = self.route.entity_id.clone();
		let _ = self
			.session
			.request_once(self.generation, move |client, token| {
				async move {
					client
						.discard_receipt(&token, &entity_id, &receipt_id)
						.await
				}
			})
			.await;
	}

	async fn ensure_upload(&self) -> Result<String, Failure> {
		let (staged, selected) = self
			.state
			.try_with_untracked(|state| (state.staged.clone(), state.selected.clone()))
			.ok_or(Failure::Request(session::SessionError::Changed))?;
		if let Some(id) = staged {
			return Ok(id);
		}
		let selected = selected.ok_or(Failure::Upload(En.receipt_upload_failed()))?;
		let id = upload(
			&self.session,
			&self.route.entity_id,
			&selected,
			Upload::Books,
		)
		.await
		.map_err(Failure::Upload)?;
		if !self.active() {
			self.discard(id).await;
			return Err(Failure::Request(session::SessionError::Changed));
		}
		self.state.update(|state| state.staged = Some(id.clone()));
		Ok(id)
	}

	fn read_server(&self) {
		if !self.start(Busy::Reading) {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let upload = screen.ensure_upload().await;
			let result = async {
				let receipt_id = match &upload {
					Ok(id) => id.clone(),
					Err(Failure::Upload(message)) => return Err(Failure::Upload(message)),
					Err(Failure::Request(_)) => {
						return Err(Failure::Request(session::SessionError::Changed));
					}
				};
				if !screen.active()
					|| screen.state.with_untracked(|state| state.busy) != Busy::Reading
				{
					return Err(Failure::Request(session::SessionError::Changed));
				}
				let entity_id = screen.route.entity_id.clone();
				screen
					.session
					.request(move |client, token| {
						let (entity_id, receipt_id) = (entity_id.clone(), receipt_id.clone());
						async move {
							client
								.extract_receipt(&token, &entity_id, &receipt_id)
								.await
						}
					})
					.await
					.map_err(Failure::Request)
			}
			.await;
			if !screen.active() {
				if let Ok(id) = upload {
					screen.discard(id).await;
				}
				return;
			}
			if screen.state.with_untracked(|state| state.busy) == Busy::ReadingManually {
				screen.finish(None);
				return;
			}
			match result {
				Ok(suggestions) => screen.show_suggestions(suggestions),
				Err(Failure::Upload(message)) => screen.finish(Some(message)),
				Err(Failure::Request(session::SessionError::Request(Error::Transport))) => {
					screen.finish(Some(En.receipt_read_offline()))
				}
				Err(Failure::Request(_)) => screen.finish(Some(En.receipt_read_failed())),
			}
		});
	}

	fn check_local(&self) {
		if self.route.journal_id.is_some() {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let local = local_availability().await;
			if screen.active() {
				screen.state.update(|state| state.local = local);
			}
		});
	}

	fn local_cancellation(&self) -> AbortRegistration {
		let (abort, registration) = AbortHandle::new_pair();
		self.state.update(|state| state.abort_local = Some(abort));
		registration
	}

	fn read_local(&self) {
		let Some(file) = self.state.with_untracked(|state| state.selected.clone()) else {
			return;
		};
		if !self.start(Busy::ReadingOnDevice) {
			return;
		}
		let Some(bytes) = file.bytes.clone() else {
			self.finish(Some(
				"Read this large photo with OpenBudget server, or enter the details yourself.",
			));
			return;
		};
		let registration = self.local_cancellation();
		let screen = self.clone();
		tasks::spawn(async move {
			let Ok(response) = Abortable::new(local_suggestion(&bytes), registration).await else {
				return;
			};
			if !screen.active()
				|| !screen
					.state
					.with_untracked(|state| state.busy == Busy::ReadingOnDevice)
			{
				return;
			}
			match response {
				Ok(result) => screen.show_suggestions(ReceiptSuggestions {
					details: openbudget_api::receipt::ReceiptReview {
						supplier: result.merchant,
						currency_code: result.currency_code,
						total_minor: result.total_minor,
						..Default::default()
					},
					date: None,
					raw_text: None,
					message: None,
				}),
				Err(gemma::Error::ImageTooLarge) => screen.finish(Some("This image is too large to read on this device. You can still enter details or attach the original.")),
				Err(gemma::Error::Cancelled) => screen.finish(None),
				Err(_) => screen.finish(Some("Could not read this image on this device. Try again or enter details.")),
			}
		});
	}

	fn install_model(&self) {
		if !self.start(Busy::Installing) {
			return;
		}
		let registration = self.local_cancellation();
		let screen = self.clone();
		tasks::spawn(async move {
			let Ok(result) = Abortable::new(gemma::install_model(), registration).await else {
				return;
			};
			if !screen.active() {
				return;
			}
			let message = match result {
				Ok(()) => {
					screen.state.update(|state| {
						state.local = Some(Availability::Ready);
						state.show_model = false;
					});
					Some("On-device receipt reading is ready.")
				}
				Err(gemma::Error::Cancelled) => None,
				Err(gemma::Error::InsufficientStorage) => {
					Some("There isn’t enough storage to install the model.")
				}
				Err(gemma::Error::IncompatibleModel) => {
					Some("This model file doesn’t match the supported version.")
				}
				Err(_) => Some("Could not install the model. Try again or enter details."),
			};
			screen.finish(message);
		});
	}

	fn show_suggestions(&self, suggestions: ReceiptSuggestions) {
		if suggestions.reader_busy() {
			// Stay on the choice, with the file kept, so reading again is
			// one press away.
			self.finish(Some(En.receipt_reader_busy()));
			return;
		}
		let details = &suggestions.details;
		let empty = suggestions.date.is_none()
			&& details.supplier.is_none()
			&& details.currency_code.is_none()
			&& details.total_minor.is_none()
			&& details.net_minor.is_none()
			&& details.tax_minor.is_none()
			&& details.lines.as_ref().is_none_or(Vec::is_empty);
		let message = (empty || suggestions.message.is_some())
			.then_some(En.receipt_no_suggestions());
		self.state.update(|state| {
			state.busy = Busy::Idle;
			state.abort_local = None;
			state.message = message;
			state.step = Step::Review;
			state.review = Review::suggested(suggestions);
		});
		self.next.request();
	}

	fn find_journals(&self, more: bool) {
		if !self.start(Busy::Finding) {
			return;
		}
		let after = self.state.with_untracked(|state| {
			if more {
				state.journals.last().and_then(books::cursor)
			} else {
				None
			}
		});
		let screen = self.clone();
		self.state.update(|state| state.step = Step::Existing);
		tasks::spawn(async move {
			const LIMIT: usize = 12;
			let entity_id = screen.route.entity_id.clone();
			let result = screen
				.session
				.request(move |client, token| {
					let (entity_id, after) = (entity_id.clone(), after.clone());
					async move {
						let page = client
							.journal_page(&token, &entity_id, LIMIT, after.as_deref())
							.await?;
						if page
							.iter()
							.any(|j| j.entity_id != entity_id || j.id.is_none())
						{
							return Err(Error::InvalidPayload);
						}
						Ok(page)
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			match result {
				Ok(page) => {
					screen.state.update(|state| {
						state.busy = Busy::Idle;
						state.more = page.len() == LIMIT;
						if !more {
							state.journals.clear();
						}
						state.journals.extend(page);
					})
				}
				Err(_) => screen.finish(Some("Could not load journals. Try again.")),
			}
		});
	}

	fn save(&self) {
		if !self.start(Busy::Saving) {
			return;
		}
		let target = self.route.journal_id.clone().or_else(|| {
			self.state.with_untracked(|state| {
				state
					.existing
					.as_ref()
					.and_then(|journal| journal.id.clone())
			})
		});
		let draft = if target.is_none() {
			match self.state.with_untracked(|state| {
				state
					.chart
					.as_ref()
					.ok_or("Could not load the spending accounts.")
					.and_then(|chart| state.review.prepare(chart))
			}) {
				Ok(input) => Some(input),
				Err(message) => {
					if matches!(message, INVALID_AMOUNTS | UNBALANCED_AMOUNTS) {
						self.state.update(|state| state.show_details = true);
					}
					self.finish(Some(message));
					return;
				}
			}
		} else {
			None
		};
		let screen = self.clone();
		tasks::spawn(async move {
			let result = async {
				let receipt_id = screen.ensure_upload().await?;
				if !screen.active() {
					return Err(Failure::Request(session::SessionError::Changed));
				}
				let entity_id = screen.route.entity_id.clone();
				screen
					.session
					.request_once(screen.generation, move |client, token| {
						async move {
							if let Some(journal_id) = target {
								client
									.attach_receipt(&token, &entity_id, &receipt_id, &journal_id)
									.await?;
								return Ok(journal_id);
							}
							let draft = draft.ok_or(Error::InvalidPayload)?;
							let journal = client
								.save_receipt_draft(
									&token,
									&entity_id,
									&receipt_id,
									&draft.date,
									&draft.lines,
									&draft.details,
								)
								.await?;
							if journal.entity_id != entity_id {
								return Err(Error::InvalidPayload);
							}
							journal.id.ok_or(Error::InvalidPayload)
						}
					})
					.await
					.map_err(Failure::Request)
			}
			.await;
			if !screen.active() {
				return;
			}
			match result {
				Ok(journal_id) => {
					return_to(
						&screen.nav,
						JournalDetail {
							entity_id: screen.route.entity_id.clone(),
							journal_id,
						},
					)
				}
				Err(failure) => screen.finish(Some(save_failure(&failure))),
			}
		});
	}

	fn leave(&self) {
		if !self.active()
			|| self
				.state
				.with_untracked(|state| state.busy == Busy::Saving)
		{
			return;
		}
		if let Some(abort) = self
			.state
			.try_update(|state| state.abort_local.take())
			.flatten()
		{
			abort.abort();
		}
		self.discard_current();
		let entity_id = self.route.entity_id.clone();
		if let Some(journal_id) = self.route.journal_id.clone() {
			return_to(
				&self.nav,
				JournalDetail {
					entity_id,
					journal_id,
				},
			);
		} else {
			return_to(&self.nav, JournalNew { entity_id });
		}
	}
}

#[cfg(test)]
thread_local! {
	static TEST_LOCAL_READ: std::cell::RefCell<Option<futures::channel::oneshot::Receiver<gemma::ReceiptSuggestion>>> = const { std::cell::RefCell::new(None) };
}

async fn local_availability() -> Option<Availability> {
	#[cfg(test)]
	if TEST_LOCAL_READ.with(|suggestion| suggestion.borrow().is_some()) {
		return Some(Availability::Ready);
	}
	gemma::availability().await.ok()
}

async fn local_suggestion(bytes: &[u8]) -> Result<gemma::ReceiptSuggestion, gemma::Error> {
	#[cfg(test)]
	if let Some(result) = TEST_LOCAL_READ.with(|suggestion| suggestion.borrow_mut().take()) {
		return result.await.map_err(|_| gemma::Error::Cancelled);
	}
	gemma::suggest_receipt(bytes).await
}
