//! Keeps the chosen original before offering to read its contents with AI.

use std::sync::Arc;

use leptoskit::native::FocusRequest;
use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_serverpod_client::Error;

use super::act;
use crate::components::budget_navigation::receipt_inbox_available;
use crate::components::calm;
use crate::components::intake;
use crate::components::ledger_icons::Icon;
use crate::receipt_entry::SelectedFile;
use crate::receipt_entry::Upload;
use crate::receipt_entry::upload;
use crate::routes::Navigation;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::intake::Incoming;
use crate::services::reader::Material;
use crate::services::reader::MediaType;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::BALLPOINT;

#[derive(Clone)]
pub(super) struct Capture {
	id: Arc<()>,
	step: Step,
}

#[derive(Clone)]
enum Step {
	Picking,
	PickFailed(&'static str),
	Saving,
	Retry(SelectedFile, Option<String>),
	Saved(String),
}

impl Capture {
	pub(super) fn in_progress(&self) -> bool {
		matches!(self.step, Step::Picking | Step::Saving)
	}

	pub(super) fn saved(&self) -> bool {
		matches!(self.step, Step::Saved(_))
	}

	pub(super) fn status(
		&self,
		run: impl Fn(super::note::Act) + Clone + Send + Sync + 'static,
	) -> Element {
		use super::note::Act;

		match &self.step {
			Step::Picking => calm::status(En.receipt_choosing()),
			Step::PickFailed(message) => {
				View().class("gap-2").child(Alert(*message)).child(
					calm::action(En.receipt_choose_save()).on_press(move || {
						run(Act::CaptureReceipt { camera: false });
					}),
				)
			}
			Step::Saving => calm::status(En.receipt_saving()),
			Step::Retry(_, stage) => {
				calm::error_retry(
					if stage.is_some() {
						En.receipt_keep_failed()
					} else {
						En.receipt_upload_failed()
					},
					move || run(Act::RetryReceipt),
				)
			}
			Step::Saved(name) => {
				View()
					.test_id("jot-receipt-saved")
					.class("min-w-0 flex-row items-center gap-2 py-1")
					.child(
						Icon::Paperclip
							.draw("size-4 shrink-0", BALLPOINT)
							.aria_hidden(true),
					)
					.child(Status(En.receipt_saved(name)).class("min-w-0 text-sm"))
			}
		}
	}
}

#[derive(Clone)]
struct Scope {
	session: Session,
	navigation: Navigation,
	entity_id: String,
	generation: u64,
	id: Arc<()>,
}

impl Scope {
	fn start(session: &Session, navigation: &Navigation, step: Step) -> Option<Self> {
		let entity_id = crate::navigation::entity_id(&navigation.current())?;
		let generation = session.generation();
		let id = Arc::new(());
		let scope = Self {
			session: session.clone(),
			navigation: navigation.clone(),
			entity_id,
			generation,
			id,
		};
		if !scope.in_budget()
			|| !session
				.budget_entity(&scope.entity_id)
				.as_ref()
				.is_some_and(receipt_inbox_available)
		{
			return None;
		}

		let started = session
			.jot
			.pad
			.try_update(|pad| {
				let pad = pad.as_mut().filter(|pad| {
					pad.entity_id == scope.entity_id
						&& pad.generation == generation
						&& pad
							.receipt
							.as_ref()
							.is_none_or(|capture| matches!(capture.step, Step::PickFailed(_)))
				})?;
				pad.receipt = Some(Capture {
					id: scope.id.clone(),
					step,
				});
				Some(())
			})
			.flatten();
		started.map(|()| scope)
	}

	fn in_budget(&self) -> bool {
		self.session.generation() == self.generation
			&& self.session.is_signed_in()
			&& crate::navigation::entity_id(&self.navigation.current()).as_deref()
				== Some(&self.entity_id)
	}

	fn show(&self, step: Option<Step>) -> bool {
		self.in_budget()
			&& self
				.session
				.jot
				.pad
				.try_update(|pad| {
					let Some(pad) = pad.as_mut().filter(|pad| {
						pad.receipt
							.as_ref()
							.is_some_and(|capture| Arc::ptr_eq(&capture.id, &self.id))
					}) else {
						return false;
					};
					pad.receipt = step.map(|step| {
						Capture {
							id: self.id.clone(),
							step,
						}
					});
					true
				})
				.unwrap_or(false)
	}

	async fn save(&self, file: SelectedFile, stage: Option<String>) {
		if !self.in_budget() {
			return;
		}

		let receipt_id = match stage {
			Some(id) => id,
			None => {
				if !self.in_budget() {
					return;
				}
				let uploaded = upload(&self.session, &self.entity_id, &file, Upload::Inbox).await;
				let Ok(id) = uploaded else {
					self.show(Some(Step::Retry(file, None)));
					return;
				};
				if !self.in_budget() {
					let entity_id = self.entity_id.clone();
					let _ = self
						.session
						.request_once(self.generation, move |client, token| {
							async move { client.discard_inbox_upload(&token, &entity_id, &id).await }
						})
						.await;
					file.forget_staged().await;
					return;
				}
				id
			}
		};

		// A lost response can mean the original was kept. From here, retries
		// use its existing ID and the client never sends discard for that ID.
		let kept = self
			.session
			.request(|client, token| {
				let (scope, receipt_id) = (self.clone(), receipt_id.clone());
				async move {
					if !scope.in_budget() {
						return Err(Error::InvalidPayload);
					}
					client
						.keep_inbox_receipt(&token, &scope.entity_id, &receipt_id)
						.await
				}
			})
			.await;
		let Ok(kept) = kept else {
			self.show(Some(Step::Retry(file, Some(receipt_id))));
			return;
		};
		file.forget_staged().await;

		if !self.in_budget() {
			return;
		}
		self.session
			.jot
			.receipts_revision
			.update(|revision| *revision += 1);
		if self.show(Some(Step::Saved(kept.file_name.clone()))) {
			if let Some(bytes) = file.bytes {
				let mime = match file.mime {
					"image/jpeg" => MediaType::Jpeg,
					"image/png" => MediaType::Png,
					"application/pdf" => MediaType::Pdf,
					_ => return,
				};
				let material = Material::File {
					name: file.name,
					mime,
					bytes,
					receipt_qr_codes: file.receipt_qr_codes,
				};
				let accounts = BudgetAccounts::for_budget(&self.session, &self.entity_id);
				act::begin_read(&self.session, accounts, material);
			} else {
				self.read_kept(kept);
			}
		}
	}

	/// Reads the compact scan the server kept, not the original that was just
	/// streamed. This keeps a 5 to 8 MB photo from crossing the bridge a
	/// second time just to be read.
	fn read_kept(&self, kept: openbudget_serverpod_client::receipt::InboxReceipt) {
		let mime = match kept.mime_type.as_str() {
			"image/jpeg" => MediaType::Jpeg,
			"image/png" => MediaType::Png,
			_ => return,
		};
		let scope = self.clone();
		let receipt_id = kept.id;
		let name = kept.file_name;
		tasks::spawn(async move {
			let entity_id = scope.entity_id.clone();
			let id = receipt_id.clone();
			let bytes = scope
				.session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					let id = id.clone();
					async move {
						client
							.inbox_receipt_bytes(
								&token,
								&entity_id,
								&id,
								openbudget_reader_client::MAX_FILE_BYTES,
							)
							.await
					}
				})
				.await;
			let Ok(bytes) = bytes else {
				return;
			};
			if !scope.in_budget() || bytes.len() > openbudget_reader_client::MAX_FILE_BYTES {
				return;
			}
			let accounts = BudgetAccounts::for_budget(&scope.session, &scope.entity_id);
			act::begin_read(
				&scope.session,
				accounts,
				Material::File {
					name,
					mime,
					bytes: Arc::new(bytes),
					receipt_qr_codes: Default::default(),
				},
			);
		});
	}
}

/// Starts the standard picker while the press can still open the browser's file dialog.
pub(super) fn pick(session: &Session, navigation: &Navigation, camera: bool) {
	let Some(scope) = Scope::start(session, navigation, Step::Picking) else {
		return;
	};
	let picked = intake::pick_source(if camera {
		intake::Source::Camera
	} else {
		intake::Source::File
	});
	tasks::spawn(async move {
		let selected = picked.await.and_then(|incoming| {
			match incoming {
				None => Ok(None),
				Some(Incoming::File(file)) => {
					if let Some(bytes) = file.bytes {
						SelectedFile::from_scanned(file.name, bytes, file.receipt_qr_codes)
							.map(Some)
					} else if let Some(staged) = file.staged {
						SelectedFile::from_staged(staged).map(Some)
					} else {
						Err(En.receipt_file_type())
					}
				}
				_ => Err(En.receipt_file_type()),
			}
		});
		match selected {
			Ok(Some(file)) if scope.show(Some(Step::Saving)) => scope.save(file, None).await,
			Ok(None) => {
				scope.show(None);
			}
			Err(message) => {
				scope.show(Some(Step::PickFailed(message)));
			}
			Ok(Some(_)) => {}
		}
	});
}

/// Takes the file explicitly chosen for keeping at the file door.
pub(crate) fn save_file(
	session: &Session,
	navigation: &Navigation,
	file: SelectedFile,
	opener: Option<FocusRequest>,
) {
	super::start(session, navigation, "", opener, false);
	if let Some(scope) = Scope::start(session, navigation, Step::Saving) {
		tasks::spawn(async move { scope.save(file, None).await });
	}
}

pub(super) fn retry(session: &Session, navigation: &Navigation) {
	let Some((scope, file, stage)) = session.jot.pad.with_untracked(|pad| {
		let pad = pad.as_ref()?;
		let capture = pad.receipt.as_ref()?;
		let Step::Retry(file, stage) = &capture.step else {
			return None;
		};
		let scope = Scope {
			session: session.clone(),
			navigation: navigation.clone(),
			entity_id: pad.entity_id.clone(),
			generation: pad.generation,
			id: capture.id.clone(),
		};
		Some((scope, file.clone(), stage.clone()))
	}) else {
		return;
	};
	if scope.show(Some(Step::Saving)) {
		tasks::spawn(async move { scope.save(file, stage).await });
	}
}
