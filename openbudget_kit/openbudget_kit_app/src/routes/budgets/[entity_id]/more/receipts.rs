//! Documents: the private originals a budget keeps, receipts, letters and
//! multi-page scans, what each is attached to, and the scanner that adds
//! new ones.
//!
//! Scan pages turns the camera into a document scanner: page after page,
//! each can be turned, moved, retaken or removed, and the pages are saved
//! together as one PDF. After a save the server reads the document and
//! suggests the transaction it belongs to; nothing is attached until the
//! person chooses.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_serverpod_client::TransactionQuery;
use openbudget_serverpod_client::TransactionView;
use openbudget_serverpod_client::document::Attach;
use openbudget_serverpod_client::document::DocumentLink;
use openbudget_serverpod_client::document::DocumentReading;
use openbudget_serverpod_client::document::DocumentSuggestion;
use openbudget_serverpod_client::receipt::INBOX_PAGE_SIZE;
use openbudget_serverpod_client::receipt::InboxReceipt;

use super::index::More;
use crate::components::calendar::date_label;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::ledger_icons::Icon;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::documents::ScanSheet;
use crate::documents::Step;
use crate::documents::capture;
use crate::documents::capture::Source;
use crate::navigation;
use crate::receipt_entry::open_link;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::entity_date_at;
use crate::services::session;
use crate::services::tasks;
use crate::theme::GUTTER;
use crate::theme::INK;
use crate::theme::INK_2;
use crate::theme::MIST;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct InboxReceipts {
	pub entity_id: String,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Load {
	#[default]
	Idle,
	Pending,
	Failed,
}

/// A request's result as the screen shows it.
#[derive(Clone, Default)]
enum Fetch<T> {
	#[default]
	Idle,
	Pending,
	Ready(T),
	Failed,
}

/// The open document's attachments, suggestions, search and name.
#[derive(Clone, Default)]
struct Detail {
	id: String,
	links: Fetch<Vec<DocumentLink>>,
	reading: Fetch<DocumentReading>,
	search: String,
	results: Fetch<Vec<TransactionView>>,
	/// The name being typed, while renaming.
	name: Option<String>,
	confirm_delete: bool,
	busy: bool,
	failed: bool,
}

#[derive(Clone, Default)]
struct State {
	rows: Vec<InboxReceipt>,
	loaded: bool,
	before: Option<String>,
	load: Load,
	opening: Option<String>,
	/// The receipt whose last attempt failed, so its row can explain why.
	failed: Option<String>,
	/// A scan in progress, drawn in place of the list.
	scan: Option<ScanSheet>,
	/// The document whose attachments are open.
	detail: Option<Detail>,
	/// What the last save kept.
	saved: Option<String>,
}

#[derive(Clone)]
struct Screen {
	route: InboxReceipts,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.navigation.current() == AppRoute::InboxReceipts(self.route.clone())
			&& self.state.try_with_untracked(|_| ()).is_some()
	}

	fn entity_id(&self) -> String {
		self.route.entity_id.clone()
	}

	fn load(&self) {
		if !self.active() {
			return;
		}
		let Some(before) = self
			.state
			.try_update(|state| {
				if state.load == Load::Pending || (state.loaded && state.before.is_none()) {
					return None;
				}
				state.load = Load::Pending;
				Some(state.before.clone())
			})
			.flatten()
		else {
			return;
		};
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let (entity_id, before) = (screen.entity_id(), before.clone());
					async move {
						client
							.list_inbox_receipts(&token, &entity_id, before.as_deref())
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				let Ok(rows) = result else {
					state.load = Load::Failed;
					return;
				};
				state.before = rows
					.last()
					.filter(|last| {
						rows.len() == INBOX_PAGE_SIZE && before.as_deref() != Some(&last.id)
					})
					.map(|last| last.id.clone());
				state.rows.extend(rows);
				state.loaded = true;
				state.load = Load::Idle;
			});
		});
	}

	fn open(&self, receipt_id: String) {
		if !self.active() {
			return;
		}
		let started = self
			.state
			.try_update(|state| {
				if state.opening.is_some() {
					return false;
				}
				state.opening = Some(receipt_id.clone());
				state.failed = None;
				true
			})
			.unwrap_or(false);
		if !started {
			return;
		}
		let screen = self.clone();
		let failed_id = receipt_id.clone();
		tasks::spawn(async move {
			let url = screen
				.session
				.request(|client, token| {
					let (entity_id, receipt_id) = (screen.entity_id(), receipt_id.clone());
					async move {
						client
							.inbox_receipt_download_url(&token, &entity_id, &receipt_id)
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			let opened = match url {
				Ok(url) => open_link(&url).await.is_ok(),
				Err(_) => false,
			};
			if screen.active() {
				screen.state.update(|state| {
					state.opening = None;
					if !opened {
						state.failed = Some(failed_id);
					}
				});
			}
		});
	}

	// --- Scanning ---------------------------------------------------------

	/// Opens the scanner and asks `source` for pages; with `retake`, one new
	/// photo replaces that page.
	fn capture(&self, source: Source, retake: Option<usize>) {
		if !self.active() {
			return;
		}
		let started = self
			.state
			.try_update(|state| {
				let scan = state.scan.get_or_insert_with(ScanSheet::default);
				if scan.step != Step::Ready {
					return false;
				}
				scan.step = Step::Capturing { retake };
				scan.problem = None;
				state.detail = None;
				state.saved = None;
				true
			})
			.unwrap_or(false);
		if !started {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let pages = capture::pages(source).await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				let Some(scan) = state.scan.as_mut() else {
					return;
				};
				scan.step = Step::Ready;
				match pages {
					Ok(pages) => scan.add(pages, retake),
					Err(message) => scan.problem = Some(message),
				}
				// Cancelling the first capture leaves nothing to review.
				if scan.shots.is_empty() && scan.problem.is_none() {
					state.scan = None;
				}
			});
		});
	}

	fn edit_scan(&self, change: impl FnOnce(&mut ScanSheet)) {
		self.state.update(|state| {
			if let Some(scan) = state.scan.as_mut().filter(|scan| scan.step == Step::Ready) {
				change(scan);
			}
		});
	}

	fn discard_scan(&self) {
		self.state.update(|state| {
			if state
				.scan
				.as_ref()
				.is_some_and(|scan| scan.step != Step::Saving)
			{
				state.scan = None;
			}
		});
	}

	/// Writes the pages as one PDF, uploads it and keeps it with its name
	/// and page count, then opens it to suggest what it belongs to.
	fn save_scan(&self) {
		if !self.active() {
			return;
		}
		let zone = self
			.session
			.budget_entity(&self.route.entity_id)
			.map_or_else(|| "UTC".to_owned(), |entity| entity.time_zone);
		let date = crate::services::entity_today(&zone)
			.map(|day| day.to_string())
			.unwrap_or_default();
		let Some((bytes, name, title, pages)) = self
			.state
			.try_update(|state| {
				let scan = state.scan.as_mut()?;
				if scan.step != Step::Ready || scan.shots.is_empty() {
					return None;
				}
				let pdf = match scan.scan().pdf(scan.kept_title().as_deref()) {
					Ok(pdf) => pdf,
					Err(error) => {
						scan.problem = Some(crate::documents::message(error));
						return None;
					}
				};
				scan.step = Step::Saving;
				scan.problem = None;
				Some((
					std::sync::Arc::new(pdf),
					scan.file_name(&date),
					scan.kept_title(),
					scan.shots.len() as u32,
				))
			})
			.flatten()
		else {
			return;
		};
		let screen = self.clone();
		tasks::spawn(async move {
			let kept = screen
				.session
				.request(|client, token| {
					let entity_id = screen.entity_id();
					let (bytes, name, title) = (bytes.clone(), name.clone(), title.clone());
					async move {
						let stage = client
							.upload_inbox_receipt(
								&token,
								&entity_id,
								&name,
								"application/pdf",
								&bytes,
							)
							.await?;
						client
							.keep_document(
								&token,
								&entity_id,
								&stage,
								title.as_deref(),
								Some(pages),
							)
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			let Ok(kept) = kept else {
				screen.state.update(|state| {
					if let Some(scan) = state.scan.as_mut() {
						scan.step = Step::Ready;
						scan.problem = Some(En.documents_save_failed());
					}
				});
				return;
			};
			let id = kept.id.clone();
			screen.state.update(|state| {
				state.scan = None;
				state.saved = Some(kept.name().to_owned());
				state.rows.retain(|row| row.id != kept.id);
				state.rows.insert(0, kept);
			});
			screen.toggle(id);
		});
	}

	// --- Attaching --------------------------------------------------------

	/// Opens or closes a document's attachments. Opening reads what it is
	/// attached to and asks the server what it probably belongs to.
	fn toggle(&self, id: String) {
		if !self.active() {
			return;
		}
		let opened = self
			.state
			.try_update(|state| {
				if state.detail.as_ref().is_some_and(|detail| detail.id == id) {
					state.detail = None;
					return false;
				}
				state.detail = Some(Detail {
					id: id.clone(),
					links: Fetch::Pending,
					reading: Fetch::Pending,
					..Detail::default()
				});
				true
			})
			.unwrap_or(false);
		if opened {
			self.read_links(id.clone());
			self.suggest(id);
		}
	}

	/// Applies `change` to the open detail when it is still `id`'s.
	fn detail(&self, id: &str, change: impl FnOnce(&mut Detail, &mut Vec<InboxReceipt>)) {
		if !self.active() {
			return;
		}
		self.state.update(|state| {
			if let Some(detail) = state.detail.as_mut().filter(|detail| detail.id == id) {
				change(detail, &mut state.rows);
			}
		});
	}

	fn read_links(&self, id: String) {
		let screen = self.clone();
		tasks::spawn(async move {
			let links = screen
				.session
				.request(|client, token| {
					let (entity_id, id) = (screen.entity_id(), id.clone());
					async move { client.document_links(&token, &entity_id, &id).await }
				})
				.await;
			screen.detail(&id, |detail, rows| {
				detail.links = match links {
					Ok(links) => {
						if let Some(row) = rows.iter_mut().find(|row| row.id == detail.id) {
							row.link_count = Some(links.len() as u32);
						}
						Fetch::Ready(links)
					}
					Err(_) => Fetch::Failed,
				};
			});
		});
	}

	fn suggest(&self, id: String) {
		self.detail(&id, |detail, _| detail.reading = Fetch::Pending);
		let screen = self.clone();
		tasks::spawn(async move {
			let reading = screen
				.session
				.request(|client, token| {
					let (entity_id, id) = (screen.entity_id(), id.clone());
					async move { client.suggest_document_links(&token, &entity_id, &id).await }
				})
				.await;
			screen.detail(&id, |detail, _| {
				detail.reading = reading.map_or(Fetch::Failed, Fetch::Ready);
			});
		});
	}

	fn attach(&self, id: String, transaction_id: String, suggested: bool) {
		let mut started = false;
		self.detail(&id, |detail, _| {
			if !detail.busy {
				detail.busy = true;
				detail.failed = false;
				started = true;
			}
		});
		if !started {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let linked = screen
				.session
				.request(|client, token| {
					let (entity_id, id, transaction_id) =
						(screen.entity_id(), id.clone(), transaction_id.clone());
					async move {
						client
							.link_document(
								&token,
								&entity_id,
								&id,
								Attach::Transaction(&transaction_id),
								suggested,
							)
							.await
					}
				})
				.await;
			screen.detail(&id, |detail, _| {
				detail.busy = false;
				match linked {
					Ok(_) => {
						if let Fetch::Ready(reading) = &mut detail.reading {
							reading
								.suggestions
								.retain(|suggestion| suggestion.transaction_id != transaction_id);
						}
						detail.results = Fetch::Idle;
						detail.search.clear();
					}
					Err(_) => detail.failed = true,
				}
			});
			screen.read_links(id);
		});
	}

	fn unlink(&self, id: String, link_id: String) {
		let mut started = false;
		self.detail(&id, |detail, _| {
			if !detail.busy {
				detail.busy = true;
				detail.failed = false;
				started = true;
			}
		});
		if !started {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let removed = screen
				.session
				.request(|client, token| {
					let (entity_id, link_id) = (screen.entity_id(), link_id.clone());
					async move { client.unlink_document(&token, &entity_id, &link_id).await }
				})
				.await;
			screen.detail(&id, |detail, _| {
				detail.busy = false;
				detail.failed = removed.is_err();
			});
			screen.read_links(id);
		});
	}

	fn search(&self, id: String) {
		let mut query = None;
		self.detail(&id, |detail, _| {
			let text = detail.search.trim();
			if text.is_empty() {
				detail.results = Fetch::Idle;
				return;
			}
			query = Some(text.to_owned());
			detail.results = Fetch::Pending;
		});
		let Some(text) = query else {
			return;
		};
		let screen = self.clone();
		tasks::spawn(async move {
			let page = screen
				.session
				.request(|client, token| {
					let mut query = TransactionQuery::new(screen.entity_id());
					query.search = Some(text.clone());
					query.limit = 10;
					async move { client.list_transactions(&token, &query).await }
				})
				.await;
			screen.detail(&id, |detail, _| {
				// A newer search replaces this one's results.
				if detail.search.trim() != text {
					return;
				}
				detail.results = page.map_or(Fetch::Failed, |page| Fetch::Ready(page.items));
			});
		});
	}

	fn rename(&self, id: String) {
		let mut title = None;
		self.detail(&id, |detail, _| {
			if detail.busy {
				return;
			}
			title = detail.name.clone();
			if title.is_some() {
				detail.busy = true;
				detail.failed = false;
			}
		});
		let Some(title) = title else {
			return;
		};
		let screen = self.clone();
		tasks::spawn(async move {
			let renamed = screen
				.session
				.request(|client, token| {
					let (entity_id, id, title) = (screen.entity_id(), id.clone(), title.clone());
					async move {
						client
							.rename_document(&token, &entity_id, &id, &title)
							.await
					}
				})
				.await;
			screen.detail(&id, |detail, rows| {
				detail.busy = false;
				match renamed {
					Ok(renamed) => {
						detail.name = None;
						if let Some(row) = rows.iter_mut().find(|row| row.id == renamed.id) {
							row.title = renamed.title;
						}
					}
					Err(_) => detail.failed = true,
				}
			});
		});
	}

	fn delete(&self, id: String) {
		let mut started = false;
		self.detail(&id, |detail, _| {
			if !detail.busy && detail.confirm_delete {
				detail.busy = true;
				detail.failed = false;
				started = true;
			}
		});
		if !started {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let deleted = screen
				.session
				.request(|client, token| {
					let (entity_id, id) = (screen.entity_id(), id.clone());
					async move { client.delete_document(&token, &entity_id, &id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				let Some(detail) = state.detail.as_mut().filter(|detail| detail.id == id) else {
					return;
				};
				if deleted.is_err() {
					detail.busy = false;
					detail.failed = true;
					return;
				}
				state.detail = None;
				state.rows.retain(|row| row.id != id);
			});
		});
	}
}

#[component]
pub fn Page(route: &InboxReceipts, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (
		&route.entity_id,
		generation,
		session.jot.receipts_revision(),
	);
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session: session.clone(),
		generation,
		state: remember_keyed(&key, State::default),
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load());
	let state = screen.state.get();
	let entity = session.budget_entity(&route.entity_id);
	let writable = entity
		.as_ref()
		.is_some_and(|entity| entity.archived_at.is_none());
	let zone = entity
		.map(|entity| entity.time_zone)
		.unwrap_or_else(|| "UTC".into());

	if let Some(scan) = &state.scan {
		return ScrollView().class("h-full w-full shrink-0").child(
			calm::column("max-w-[44rem]")
				.class(GUTTER)
				.class("gap-4")
				.child(scanner(&screen, scan)),
		);
	}

	// The page above is More on every screen.
	let back_to = |label: &str, class: &str| {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::back_action(label)
			.class(class.to_owned())
			.on_press(move || {
				navigation::return_to(
					&navigation,
					More {
						entity_id: entity_id.clone(),
					},
				)
			})
	};
	let back = View().child(back_to(En.receipt_inbox_more_label(), ""));
	let list = View()
		.role(Role::List)
		.aria_label(En.receipt_inbox_title())
		.children(
			state
				.rows
				.iter()
				.map(|receipt| row(&screen, receipt, &zone, &state, writable)),
		);
	let paging = match state.load {
		Load::Pending => Some(calm::status(En.receipt_inbox_loading())),
		Load::Failed => {
			let screen = screen.clone();
			Some(calm::error_retry(
				En.receipt_inbox_load_failed(),
				move || screen.load(),
			))
		}
		Load::Idle if state.before.is_some() => {
			let screen = screen.clone();
			Some(calm::action(En.receipt_inbox_more()).on_press(move || screen.load()))
		}
		Load::Idle if state.loaded && state.rows.is_empty() => Some(calm::empty_hero(
			Icon::Camera,
			crate::theme::MINT,
			En.documents_empty_headline(),
			En.receipt_inbox_empty(),
			None,
			&[
				(
					Icon::Camera,
					En.documents_empty_scan(),
					En.documents_empty_scan_line(),
				),
				(
					Icon::Pen,
					En.documents_empty_read(),
					En.documents_empty_read_line(),
				),
				(
					Icon::Search,
					En.documents_empty_keep(),
					En.documents_empty_keep_line(),
				),
			],
		)),
		Load::Idle => None,
	};
	// The budget shell stretches the scroll view's direct child to full width.
	let content = calm::column("max-w-[40rem]")
		.class("gap-4")
		.child(calm::page_head(
			Some(back),
			calm::title_in(En.receipt_inbox_title(), crate::theme::GRAPE),
		))
		.children(writable.then(|| scan_actions(&screen)))
		.children(
			state
				.saved
				.as_ref()
				.map(|name| Status(En.documents_saved(name)).class("text-base")),
		)
		.children((!state.rows.is_empty()).then_some(list))
		.children(paging);
	ScrollView()
		.class("h-full w-full shrink-0")
		.child(View().class("w-full").child(content))
}

/// Scan pages, and add existing photos as pages.
fn scan_actions(screen: &Screen) -> Element {
	let scan = screen.clone();
	let photos = screen.clone();
	View()
		.class("flex-row flex-wrap items-center gap-3")
		.children(capture::has_camera().then(|| {
			SketchPrimary(En.documents_scan_pages())
				.class("max-w-[14rem]")
				.test_id("documents-scan")
				.on_press(move || scan.capture(Source::Camera, None))
		}))
		.child(
			SketchButton(En.documents_add_photos())
				.class("max-w-[14rem]")
				.test_id("documents-photos")
				.on_press(move || photos.capture(Source::Photos, None)),
		)
}

/// The scan in progress: every page with its controls, then a name and Save.
fn scanner(screen: &Screen, scan: &ScanSheet) -> Element {
	let ready = scan.step == Step::Ready;
	let count = scan.shots.len();
	let pages = View()
		.role(Role::List)
		.aria_label(En.documents_scan_title())
		.class("gap-3")
		.children(
			scan.shots
				.iter()
				.enumerate()
				.map(|(index, shot)| page_row(screen, shot, index, count, ready)),
		);
	let add = {
		let camera = screen.clone();
		let photos = screen.clone();
		View()
			.class("flex-row flex-wrap items-center gap-3")
			.children(capture::has_camera().then(|| {
				SketchButton(En.documents_add_page())
					.test_id("documents-add-page")
					.enabled(ready)
					.on_press(move || camera.capture(Source::Camera, None))
			}))
			.child(
				SketchButton(En.documents_add_photos())
					.test_id("documents-add-photos")
					.enabled(ready)
					.on_press(move || photos.capture(Source::Photos, None)),
			)
	};
	let name = {
		let screen = screen.clone();
		TextInput()
			.test_id("documents-name")
			.aria_label(En.documents_name_label())
			.placeholder(En.documents_name_label())
			.value(scan.title.clone())
			.enabled(scan.step != Step::Saving)
			.on_change(move |value| {
				let value = value.to_owned();
				screen.edit_scan(|scan| scan.title = value);
			})
	};
	// No "Save 0 pages": the button appears with the first page.
	let save = (count > 0).then(|| {
		let screen = screen.clone();
		SketchPrimary(En.documents_save(count as i64))
			.test_id("documents-save")
			.enabled(ready)
			.on_press(move || screen.save_scan())
	});
	let discard = {
		let screen = screen.clone();
		calm::action(En.documents_discard())
			.enabled(scan.step != Step::Saving)
			.on_press(move || screen.discard_scan())
	};
	let working = match scan.step {
		Step::Capturing { .. } => Some(calm::status(En.documents_capturing())),
		Step::Saving => Some(calm::status(En.documents_saving())),
		Step::Ready => None,
	};
	View()
		.test_id("documents-scanner")
		.class("gap-4")
		.child(calm::title(En.documents_scan_title()))
		.children((count == 0).then(|| Text(En.documents_scan_hint()).class("text-base")))
		.children((count > 0).then(|| {
			Text(En.documents_pages(count as i64))
				.class("text-sm")
				.class(tone_class("text", INK_2))
		}))
		.child(pages)
		.child(add)
		.child(
			View()
				.class("gap-1")
				.child(Text(En.documents_name_label()).class("text-base font-semibold"))
				.child(name.class("min-h-11 rounded-lg px-3 text-base")),
		)
		.children(working)
		.children(
			scan.problem
				.map(|problem| Alert(problem).class("text-base")),
		)
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-3")
				.children(save)
				.child(discard),
		)
}

/// One page of the scan: its photo on the web, its number, and the controls
/// that turn, move, retake and remove it.
fn page_row(
	screen: &Screen,
	shot: &crate::documents::Shot,
	index: usize,
	count: usize,
	ready: bool,
) -> Element {
	let number = index as i64 + 1;
	let control = |label: String, icon: Icon, enabled: bool, act: Box<dyn Fn() + Send + Sync>| {
		Pressable(label)
			.class("min-h-11 min-w-11 items-center justify-center")
			.enabled(ready && enabled)
			.child(icon.draw("size-5", INK))
			.on_press(move || act())
	};
	let edit = |change: fn(&mut ScanSheet, usize)| -> Box<dyn Fn() + Send + Sync> {
		let screen = screen.clone();
		Box::new(move || screen.edit_scan(|scan| change(scan, index)))
	};
	let retake = {
		let screen = screen.clone();
		Box::new(move || screen.capture(Source::Camera, Some(index))) as Box<dyn Fn() + Send + Sync>
	};
	let picture = match shot.preview() {
		Some(source) => Image(source.to_owned())
			.aria_label(En.documents_page_label(number))
			.class("h-28 w-20 shrink-0 rounded-md"),
		None => View()
			.aria_hidden(true)
			.class("h-28 w-20 shrink-0 items-center justify-center rounded-md")
			.class(tone_class("bg", MIST))
			.child(Text(number.to_string()).class("text-xl")),
	};
	let aspect = shot.page.aspect();
	View()
		.role(Role::ListItem)
		.test_id("documents-page")
		.class("relative flex-row items-center gap-3 py-1")
		.child(calm::row_rule(Rule::Light))
		.child(picture)
		.child(
			View()
				.class("min-w-0 flex-1 gap-1")
				.child(Text(En.documents_page_label(number)).class("text-base"))
				.child(
					Text(if aspect >= 1.0 {
						En.documents_landscape()
					} else {
						En.documents_portrait()
					})
					.aria_hidden(true)
					.class("text-sm")
					.class(tone_class("text", INK_2)),
				)
				.child(
					View()
						.class("flex-row flex-wrap items-center")
						.child(control(
							En.documents_turn(number),
							Icon::Refresh,
							true,
							edit(ScanSheet::turn),
						))
						.child(control(
							En.documents_earlier(number),
							Icon::Up,
							index > 0,
							edit(|scan, index| scan.move_page(index, index - 1)),
						))
						.child(control(
							En.documents_later(number),
							Icon::DownArrow,
							index + 1 < count,
							edit(|scan, index| scan.move_page(index, index + 1)),
						))
						.children(capture::has_camera().then(|| {
							control(En.documents_retake(number), Icon::Camera, true, retake)
						}))
						.child(control(
							En.documents_remove_page(number),
							Icon::Close,
							true,
							edit(ScanSheet::remove),
						)),
				),
		)
}

fn row(
	screen: &Screen,
	receipt: &InboxReceipt,
	zone: &str,
	state: &State,
	writable: bool,
) -> Element {
	let opener = screen.clone();
	let id = receipt.id.clone();
	let opening = state.opening.as_deref() == Some(receipt.id.as_str());
	let failed = state.failed.as_deref() == Some(receipt.id.as_str());
	let busy = state.opening.is_some();
	let name = receipt.name().to_owned();
	let date = chrono::DateTime::parse_from_rfc3339(&receipt.kept_at)
		.ok()
		.and_then(|time| entity_date_at(time.timestamp_millis(), zone))
		.map(date_label);
	let facts: Vec<String> = [
		date,
		receipt
			.page_count
			.map(|pages| En.documents_pages(i64::from(pages))),
		receipt
			.link_count
			.map(|links| En.documents_attached_count(i64::from(links))),
	]
	.into_iter()
	.flatten()
	.collect();
	let detail = state
		.detail
		.as_ref()
		.filter(|detail| detail.id == receipt.id);
	let manage = {
		let screen = screen.clone();
		let id = receipt.id.clone();
		calm::action(if detail.is_some() {
			En.documents_done()
		} else {
			En.documents_manage()
		})
		.aria_label(if detail.is_some() {
			En.documents_done().to_owned()
		} else {
			En.documents_manage_named(&name)
		})
		.aria_expanded(detail.is_some())
		.on_press(move || screen.toggle(id.clone()))
	};
	View()
		.role(Role::ListItem)
		.class("relative flex-row flex-wrap items-center gap-x-3 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(
			Icon::Paperclip
				.draw("size-5 shrink-0", INK_2)
				.aria_hidden(true),
		)
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(Text(name).class("text-base font-semibold"))
				.children((!facts.is_empty()).then(|| {
					Text(facts.join(" · "))
						.class("text-sm")
						.class(tone_class("text", INK_2))
				})),
		)
		.child(
			View()
				.class("w-full min-[600px]:w-auto flex-row flex-wrap items-center gap-x-2")
				.class("max-[599px]:pl-6")
				.children(opening.then(|| calm::status(En.receipt_inbox_opening())))
				.child(
					calm::action(En.receipt_inbox_open())
						.aria_label(En.receipt_inbox_open_named(&receipt.file_name))
						.enabled(!busy)
						.on_press(move || opener.open(id.clone())),
				)
				.children(writable.then_some(manage)),
		)
		.children(failed.then(|| Alert(En.receipt_inbox_open_failed()).class("w-full")))
		.children(detail.map(|detail| details(screen, receipt, detail)))
}

/// What a document is attached to, what it probably belongs to, a search
/// for anything else, and its name.
fn details(screen: &Screen, receipt: &InboxReceipt, detail: &Detail) -> Element {
	let id = receipt.id.clone();
	let attached = match &detail.links {
		Fetch::Ready(links) if !links.is_empty() => Some(
			View()
				.class("gap-1")
				.child(calm::section_heading(En.documents_attached_to()))
				.children(links.iter().map(|link| {
					let screen = screen.clone();
					let (id, link_id) = (id.clone(), link.id.clone());
					View()
						.class("flex-row flex-wrap items-center gap-x-3")
						.child(Text(link_text(link)).class("min-w-0 flex-1 text-base"))
						.child(
							calm::action(En.documents_remove_link())
								.aria_label(En.documents_remove_link_named(&link.label))
								.enabled(!detail.busy)
								.on_press(move || screen.unlink(id.clone(), link_id.clone())),
						)
				})),
		),
		Fetch::Failed => {
			let screen = screen.clone();
			let id = id.clone();
			Some(calm::error_retry(En.documents_action_failed(), move || {
				screen.read_links(id.clone())
			}))
		}
		_ => None,
	};
	let suggested = match &detail.reading {
		Fetch::Pending => Some(calm::status(En.documents_suggesting())),
		Fetch::Failed => {
			let screen = screen.clone();
			let id = id.clone();
			Some(calm::error_retry(
				En.documents_suggest_failed(),
				move || screen.suggest(id.clone()),
			))
		}
		Fetch::Ready(reading) if reading.suggestions.is_empty() => Some(
			Text(En.documents_no_suggestion())
				.class("text-base")
				.class(tone_class("text", INK_2)),
		),
		Fetch::Ready(reading) => Some(
			View()
				.test_id("documents-suggestions")
				.class("gap-1")
				.child(calm::section_heading(En.documents_suggested()))
				.children(
					reading
						.suggestions
						.iter()
						.map(|suggestion| suggestion_row(screen, &id, suggestion, detail.busy)),
				),
		),
		Fetch::Idle => None,
	};
	let search = {
		let typing = screen.clone();
		let submit = screen.clone();
		let (typing_id, submit_id) = (id.clone(), id.clone());
		crate::components::calm_forms::submits(
			TextInput()
				.test_id("documents-search")
				.aria_label(En.documents_search_label())
				.placeholder(En.documents_search_label())
				.value(detail.search.clone())
				.on_change(move |value| {
					let value = value.to_owned();
					typing.detail(&typing_id, |detail, _| detail.search = value);
				})
				.class("min-h-11 rounded-lg px-3 text-base"),
			move || submit.search(submit_id.clone()),
		)
	};
	let results = match &detail.results {
		Fetch::Pending => Some(calm::status(En.documents_searching())),
		Fetch::Failed => Some(Alert(En.documents_action_failed()).class("text-base")),
		Fetch::Ready(items) if items.is_empty() => {
			Some(Text(En.documents_search_empty()).class("text-base"))
		}
		Fetch::Ready(items) => Some(View().class("gap-1").children(items.iter().filter_map(
			|item| {
				let transaction_id = item.transaction.id.clone()?;
				let label = item
					.payee_name
					.clone()
					.or_else(|| item.transaction.description.clone())
					.filter(|label| !label.trim().is_empty())
					.unwrap_or_else(|| item.account_name.clone());
				let text = format!(
					"{label} · {} · {}",
					openbudget_money::format_minor_for_code(
						item.transaction.amount_minor,
						&item.account_currency_code
					),
					short_date(&item.transaction.date)
				);
				let screen = screen.clone();
				let id = id.clone();
				Some(
					View()
						.class("flex-row flex-wrap items-center gap-x-3")
						.child(Text(text).class("min-w-0 flex-1 text-base"))
						.child(
							calm::action(En.documents_attach_named(&label))
								.class("max-w-[50%]")
								.enabled(!detail.busy)
								.on_press(move || {
									screen.attach(id.clone(), transaction_id.clone(), false)
								}),
						),
				)
			},
		))),
		Fetch::Idle => None,
	};
	let naming = match &detail.name {
		Some(name) => {
			let typing = screen.clone();
			let save = screen.clone();
			let (typing_id, save_id) = (id.clone(), id.clone());
			View()
				.class("gap-2")
				.child(
					TextInput()
						.test_id("documents-rename")
						.aria_label(En.documents_rename())
						.value(name.clone())
						.on_change(move |value| {
							let value = value.to_owned();
							typing.detail(&typing_id, |detail, _| detail.name = Some(value));
						})
						.class("min-h-11 rounded-lg px-3 text-base"),
				)
				.child(
					SketchButton(En.documents_save_name())
						.enabled(!detail.busy)
						.on_press(move || save.rename(save_id.clone())),
				)
		}
		None => {
			let screen = screen.clone();
			let id = id.clone();
			let current = receipt.title.clone().unwrap_or_default();
			calm::action(En.documents_rename())
				.class("self-start")
				.on_press(move || {
					let current = current.clone();
					screen.detail(&id, |detail, _| detail.name = Some(current));
				})
		}
	};
	let deleting = if detail.confirm_delete {
		let yes = screen.clone();
		let no = screen.clone();
		let (yes_id, no_id) = (id.clone(), id.clone());
		View()
			.class("gap-2")
			.child(Text(En.documents_delete_confirm()).class("text-base"))
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-3")
					.child(
						SketchButton(En.documents_delete_yes())
							.enabled(!detail.busy)
							.on_press(move || yes.delete(yes_id.clone())),
					)
					.child(calm::action(En.documents_keep()).on_press(move || {
						no.detail(&no_id, |detail, _| detail.confirm_delete = false)
					})),
			)
	} else {
		let screen = screen.clone();
		let id = id.clone();
		calm::action(En.documents_delete())
			.class("self-start")
			.on_press(move || screen.detail(&id, |detail, _| detail.confirm_delete = true))
	};
	View()
		.test_id("documents-detail")
		.class("w-full gap-3 rounded-lg px-3 py-3")
		.class(tone_class("bg", MIST))
		.children(attached)
		.children(suggested)
		.child(search)
		.children(results)
		.children(
			detail
				.failed
				.then(|| Alert(En.documents_action_failed()).class("text-base")),
		)
		.child(naming)
		.child(deleting)
}

fn suggestion_row(
	screen: &Screen,
	id: &str,
	suggestion: &DocumentSuggestion,
	busy: bool,
) -> Element {
	let mut reasons = Vec::new();
	if suggestion.amount_matches {
		reasons.push(En.documents_same_amount().to_owned());
	}
	if suggestion.name_matches {
		reasons.push(En.documents_same_name().to_owned());
	}
	if let Some(days) = suggestion.days_apart {
		reasons.push(En.documents_days_apart(days));
	}
	let text = format!(
		"{} · {} · {}",
		suggestion.label,
		openbudget_money::format_minor_for_code(suggestion.amount_minor, &suggestion.currency_code),
		short_date(&suggestion.date)
	);
	let screen = screen.clone();
	let (id, transaction_id) = (id.to_owned(), suggestion.transaction_id.clone());
	View()
		.class("flex-row flex-wrap items-center gap-x-3")
		.child(
			View()
				.class("min-w-0 flex-1")
				.child(Text(text).class("text-base"))
				.children((!reasons.is_empty()).then(|| {
					Text(reasons.join(", "))
						.class("text-sm")
						.class(tone_class("text", INK_2))
				})),
		)
		.child(
			calm::action(En.documents_attach_named(&suggestion.label))
				.class("max-w-[50%]")
				.enabled(!busy)
				.on_press(move || screen.attach(id.clone(), transaction_id.clone(), true)),
		)
}

fn link_text(link: &DocumentLink) -> String {
	let mut parts = vec![link.label.clone()];
	if let (Some(minor), Some(code)) = (link.amount_minor, link.currency_code.as_deref()) {
		parts.push(openbudget_money::format_minor_for_code(minor, code));
	}
	if let Some(date) = &link.date {
		parts.push(short_date(date));
	}
	parts.join(" · ")
}

/// "28 Nov 2026" from a server date at UTC midnight.
fn short_date(date: &str) -> String {
	date.get(..10)
		.and_then(|day| chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
		.map_or_else(|| date.to_owned(), date_label)
}

#[cfg(test)]
#[tokio::test]
async fn long_receipt_names_keep_their_space_while_opening() {
	use leptoskit_testing::Finder;
	use serde_json::json;

	use crate::test_api::*;

	tokio::task::LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			api.session
				.remember_entities([serde_json::from_value(json!({
					"id":"home", "ownerId":"test-user", "name":"Household", "kind":"individual",
					"countryCode":"GB", "baseCurrencyCode":"GBP", "timeZone":"UTC",
					"accountingMode":"envelope", "fiscalYearEndMonth":12, "fiscalYearEndDay":31,
					"includeInNetWorth":true, "sortOrder":0, "createdAt":"now", "updatedAt":"now"
				}))
				.unwrap()]);
			let name = "Home-insurance-renewal-invoice-and-proof-of-payment-2026-11-01.pdf";
			let route = InboxReceipts {
				entity_id: "home".into(),
			};
			let (mut tester, _) = mount(api.session.clone(), route);
			api.expect(
				"receipt/listInbox",
				Some("test-token"),
				json!({"entityId":"home"}),
			)
			.await
			.reply(json!([{
				"id":"r", "fileName":name, "mimeType":"application/pdf", "sizeBytes":123,
				"keptAt":"2026-11-01T12:00:00Z"
			}]));
			let open = button(&En.receipt_inbox_open_named(name));
			let manage = button(&En.documents_manage_named(name));
			wait_for_widget(&mut tester, &open).await;
			assert_eq!(
				tester.find(&manage).unwrap().props.aria().expanded,
				Some(false)
			);
			for opening in [false, true] {
				if opening {
					tester.tap(&open).unwrap();
					wait_for(&mut tester, En.receipt_inbox_opening()).await;
				}
				for width in [320.0, 390.0, 834.0, 1440.0] {
					resize(&mut tester, width, 900.0);
					let title = tester.find(&Finder::text(name)).unwrap().frame;
					let list = tester
						.find(&Finder::aria_role(Role::List, En.receipt_inbox_title()))
						.unwrap()
						.frame;
					assert!(list.width <= 600.0, "{list:?}");
					assert!(
						title.width >= 200.0 && title.x + title.width <= width,
						"{title:?}"
					);
					for action in [&open, &manage] {
						let frame = tester.find(action).unwrap().frame;
						assert!(frame.x + frame.width <= width && frame.height >= 44.0);
						assert!(frame.x + frame.width <= list.x + list.width + 1.0);
						if width < 600.0 {
							assert!(frame.y >= title.y + title.height - 1.0);
						} else {
							assert!(frame.x >= title.x + title.width - 1.0);
						}
					}
					if width < 600.0 && !opening {
						let label = tester
							.find(&Finder::text(En.receipt_inbox_open()))
							.unwrap()
							.frame;
						assert!((label.x - title.x).abs() <= 1.0, "{label:?} {title:?}");
					}
				}
			}
		})
		.await;
}
