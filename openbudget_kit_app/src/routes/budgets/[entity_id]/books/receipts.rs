//! Receipts: every original kept with the book entries read so far, with
//! the entry each belongs to and a way to download it, and the way to add
//! a new one.
//!
//! The server lists receipts one entry at a time, so this view reads the
//! receipts of each entry in the register's first page (and of any further
//! pages read in Book entries), and says which entries it has checked. A
//! receipt carries no upload date, so the date shown is its entry's.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use openbudget_api::ledger::Journal;
use openbudget_api::receipt::ReceiptSummary;
use leptoskit::reactive::ArcRwSignal;

use crate::components::books_chrome;
use crate::components::books_chrome::Segment;
use crate::components::calm::Rule;
use crate::components::calm::{self};
use crate::components::calm_forms::display_date;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::{self};
use crate::navigation;
use crate::routes::JournalDetail;
use crate::routes::JournalReceipt;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::budgets::entity_id::books::journals::index as journals;
use crate::routes::budgets::entity_id::books::journals::journal_id::index::download;
use crate::services::books::BooksState;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Receipts {
	pub entity_id: String,
}

impl Receipts {
	/// Every receipt of `entity_id`'s book entries read so far.
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
		}
	}
}

/// The receipts still being read, or why they could not be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scan {
	Idle,
	Reading,
	Failed,
}

/// One receipt with the entry it is kept with.
struct Row {
	journal: Journal,
	receipt: ReceiptSummary,
}

fn rows(state: &BooksState) -> Vec<Row> {
	state
		.journals
		.iter()
		.filter_map(|journal| Some((journal, state.receipts.get(journal.id.as_deref()?)?)))
		.flat_map(|(journal, receipts)| {
			receipts.iter().map(|receipt| {
				Row {
					journal: journal.clone(),
					receipt: receipt.clone(),
				}
			})
		})
		.collect()
}

/// Whether a posted entry is one that keeps a receipt. Opening balances
/// carry no paperwork of their own; reversals point at the entry they undo;
/// money coming in has an invoice, and a move between bank accounts has
/// nothing to keep. New entry counts with the same rule, so both screens
/// give the same number.
pub(crate) fn asks_for_receipt(journal: &Journal) -> bool {
	journal.status == "posted"
		&& journal.reversal_of_journal_id.is_none()
		&& journal.source != "opening"
		&& journal.receipt_expected != Some(false)
}

/// Posted entries whose receipts were read and came back empty, newest
/// first: what an accountant would ask for next. Reversals copy an entry
/// that may hold one already, so they are left out.
fn waiting(state: &BooksState) -> Vec<Journal> {
	state
		.journals
		.iter()
		.filter(|journal| asks_for_receipt(journal))
		.filter(|journal| {
			journal
				.id
				.as_ref()
				.and_then(|id| state.receipts.get(id))
				.is_some_and(Vec::is_empty)
		})
		.cloned()
		.collect()
}

/// The entries with nothing attached, each with its size and a way to open
/// it and attach the original.
fn waiting_list(navigation: &Navigation, entity_id: &str, entries: &[Journal]) -> Element {
	let currency = journals::books_currency(entity_id);
	View()
		.class("w-full gap-2")
		.child(
			View()
				.class("flex-row flex-wrap items-end justify-between gap-x-4 gap-y-1")
				.child(calm::section_heading(&need_words(entries.len())))
				.child(
					Text("Posted, with nothing attached yet")
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				),
		)
		.child(
			View()
				.role(Role::List)
				.aria_label(need_words(entries.len()))
				.test_id("receipts-waiting")
				.class("w-full")
				.children(entries.iter().map(|journal| {
					let figure = journals::size(journal, currency.as_deref());
					let attach = journal.id.clone().map(|id| {
						let navigation = navigation.clone();
						let entity_id = entity_id.to_owned();
						Pressable(format!("Attach a receipt to {}", journals::title(journal)))
							.test_id("receipts-attach")
							.class("min-h-11 shrink-0 justify-center")
							.on_press(move || {
								navigation.navigate(crate::routes::JournalReceipt {
									entity_id: entity_id.clone(),
									journal_id: Some(id.clone()),
								})
							})
							.child(
								View()
									.class("flex-row items-center gap-1.5 rounded-md border px-2.5 py-1")
									.class(crate::theme::BG_SUN_WASH)
									.class(crate::theme::BORDER_SUN_PEN)
									.child(Icon::Paperclip.draw("size-3.5 shrink-0", SUN.pen).test_id("plan-button-icon"))
									.child(Text("Attach").class("text-sm font-semibold").class(crate::theme::TEXT_INK)),
							)
					});
					// On a phone the date goes under the entry and the amount
					// over Attach, so the entry's name keeps the width.
					View()
						.role(Role::ListItem)
						.class("relative min-h-12 flex-row items-center gap-3 px-2 py-1")
						.child(calm::row_rule(Rule::Light))
						.child(
							Text(display_date(&journal.date))
								.class("w-28 shrink-0 text-sm tabular-nums max-[599px]:hidden")
								.class(crate::theme::TEXT_INK_2),
						)
						.child(
							View()
								.class("min-w-0 flex-1")
								.child(entry_link(navigation, entity_id, journal))
								.child(
									Text(display_date(&journal.date))
										.class("text-[0.8125rem] min-[600px]:hidden")
										.class(crate::theme::TEXT_INK_2),
								),
						)
						.child(
							View()
								.class("shrink-0 items-end min-[600px]:flex-row min-[600px]:items-center min-[600px]:gap-3")
								.children(figure.map(|figure| Text(figure).class(FIGURES).class("text-sm")))
								.children(attach),
						)
				})),
		)
}

/// "3 entries need a receipt": the count is the heading.
fn need_words(count: usize) -> String {
	if count == 1 {
		"1 entry needs a receipt".to_owned()
	} else {
		format!("{count} entries need a receipt")
	}
}

/// The entries read so far whose receipts have not been read yet.
fn unchecked(state: &BooksState) -> Vec<String> {
	state
		.journals
		.iter()
		.filter_map(|journal| journal.id.clone())
		.filter(|id| !state.receipts.contains_key(id))
		.collect()
}

/// Reads the receipts of each entry in `ids`, one entry at a time, and
/// keeps them with the budget's books.
fn scan(
	session: session::Session,
	navigation: Navigation,
	entity_id: String,
	ids: Vec<String>,
	state: ArcRwSignal<BooksState>,
	status: RwSignal<Scan>,
) {
	if ids.is_empty() || status.get_untracked() == Scan::Reading {
		return;
	}
	status.set(Scan::Reading);
	let here = crate::routes::Route::Receipts(Receipts::new(&entity_id));
	let generation = session.generation();
	tasks::spawn(async move {
		for journal_id in ids {
			let (entity, journal) = (entity_id.clone(), journal_id.clone());
			let result = session
				.request(move |client, token| {
					let (entity, journal) = (entity.clone(), journal.clone());
					async move { client.journal_receipts(&token, &entity, &journal).await }
				})
				.await;
			if status.try_get_untracked().is_none()
				|| navigation.current() != here
				|| session.generation() != generation
			{
				return;
			}
			match result {
				Ok(list) => {
					state.update(|state| {
						state.receipts.insert(journal_id, list);
					})
				}
				Err(_) => {
					status.set(Scan::Failed);
					return;
				}
			}
		}
		status.set(Scan::Idle);
	});
}

/// The receipt's type and size, as "PDF · 120 KB", with the original size
/// when a new photo was normalised on the server.
fn kind(receipt: &ReceiptSummary) -> String {
	let kind = match receipt.mime_type.as_str() {
		"application/pdf" => "PDF",
		"image/png" => "PNG",
		"image/jpeg" => "JPEG",
		"image/webp" => "WebP",
		_ => "File",
	};
	format!(
		"{kind} · {}{}",
		size(receipt.size_bytes),
		if receipt.optimized {
			match receipt.original_size_bytes {
				Some(original) => format!(" · optimized from {}", size(original)),
				None => " · optimized scan".to_owned(),
			}
		} else {
			String::new()
		}
	)
}

fn size(bytes: usize) -> String {
	if bytes >= 1024 * 1024 {
		format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
	} else {
		format!("{} KB", bytes.div_ceil(1024))
	}
}

/// The way to add a receipt: it opens the receipt flow, which chooses the
/// file or takes the photo, reads it, and saves nothing until confirmed.
fn add_receipt(navigation: &Navigation, entity_id: &str) -> Element {
	let navigation = navigation.clone();
	let target = JournalReceipt {
		entity_id: entity_id.to_owned(),
		journal_id: None,
	};
	let photo = if crate::receipt_entry::can_take_photo() {
		"Choose a file or take a photo of a receipt, then check what was read before anything is saved."
	} else {
		"Choose a file of a receipt, then check what was read before anything is saved."
	};
	use leptoskit_skribble::FillStyle;
	use leptoskit_skribble::ink::layer;
	use leptoskit_skribble::skribble_core::Canvas;
	use leptoskit_skribble::skribble_core::Ink;
	use leptoskit_skribble::skribble_core::InkShape;
	let disc = Ink::outline(InkShape::Ellipse, Canvas::new(64.0, 64.0), 61, crate::theme::OPENBUDGET)
		.outlined(TEAL.pen)
		.filled(FillStyle::Hachure, TEAL.pen);
	let content = View()
		.class("w-full gap-3 px-5 py-5 min-[600px]:flex-row min-[600px]:items-center min-[600px]:gap-5")
		.child(
			View()
				.class("relative size-16 shrink-0 items-center justify-center")
				.aria_hidden(true)
				.child(layer(&disc.drawing()))
				.child(
					View()
						.class("relative size-11 items-center justify-center rounded-[22px]")
						.class(crate::theme::BG_PAPER)
						.child(Icon::Camera.draw("size-7", TEAL.pen)),
				),
		)
		.child(
			View()
				.class("min-w-0 gap-1 min-[600px]:flex-1")
				.child(Heading(2, "Add a receipt").class(DISPLAY).class("text-xl"))
				.child(Text(photo).class("text-sm").class(crate::theme::LARGE_LEADING))
				.children(navigation::table_width().then(|| {
					Text("Or drop a JPEG, PNG or PDF anywhere on this page.")
						.class("text-sm")
						.class(crate::theme::LARGE_LEADING)
				})),
		)
		.child(
			crate::components::sketch::SketchButton("Choose a file")
				.test_id("receipts-add")
				.class("min-[600px]:w-auto min-[600px]:shrink-0")
				.on_press(move || navigation.navigate(target.clone())),
		);
	View()
		.class("w-full")
		.child(crate::components::sketch::sticker(TEAL, 67, content))
}

fn entry_link(navigation: &Navigation, entity_id: &str, journal: &Journal) -> Element {
	let title = journals::title(journal);
	let Some(id) = journal.id.clone() else {
		return Text(title);
	};
	let navigation = navigation.clone();
	let target = JournalDetail {
		entity_id: entity_id.to_owned(),
		journal_id: id,
	};
	Pressable(format!("Open book entry {title}"))
		.role(Role::Link)
		.class("min-h-11 min-w-0 justify-center")
		.child(
			Text(title)
				.class("text-base font-semibold")
				.class(crate::theme::TEXT_BALLPOINT),
		)
		.on_press(move || navigation.navigate(target.clone()))
}

fn table(
	rows: &[Row],
	session: &session::Session,
	navigation: &Navigation,
	entity_id: &str,
	status: RwSignal<String>,
) -> Element {
	let here = crate::routes::Route::Receipts(Receipts::new(entity_id));
	let header = View()
		.role(Role::Row)
		.class("relative min-h-9 flex-row items-center gap-4 rounded-md px-2")
		.class(crate::theme::BG_MIST)
		.child(calm::row_rule(Rule::Light))
		.child(ledger_layout::column("File", "w-48 shrink-0", false))
		.child(ledger_layout::column("Type", "w-36 shrink-0", false))
		.child(ledger_layout::column("Entry date", "w-28 shrink-0", false))
		.child(ledger_layout::column(
			"Entry",
			"min-w-0 flex-[2]",
			false,
		))
		.child(ledger_layout::column("Status", "w-24 shrink-0", false))
		.child(ledger_layout::column("Original", "w-28 shrink-0", true));
	View()
		.role(Role::Table)
		.aria_label("Receipts")
		.test_id("receipts-table")
		.class("w-full")
		.child(header)
		.children(rows.iter().map(|row| {
			View()
				.role(Role::Row)
				.class("relative min-h-12 flex-row items-center gap-4 px-2")
				.class(crate::theme::HOVER_BG_MIST)
				.child(calm::row_rule(Rule::Light))
				.child(
					View()
						.role(Role::Cell)
						.class("w-48 shrink-0")
						.child(calm::one_line(
							row.receipt.file_name.clone(),
							calm::Line::Body,
							"font-semibold",
						)),
				)
				.child(
					View().role(Role::Cell).class("w-36 shrink-0").child(
						Text(kind(&row.receipt))
							.class("text-sm")
							.class(crate::theme::TEXT_INK_2),
					),
				)
				.child(
					View()
						.role(Role::Cell)
						.class("w-28 shrink-0")
						.child(
							Text(display_date(&row.journal.date))
								.class("text-sm tabular-nums")
								.class(crate::theme::TEXT_INK_2),
						),
				)
				.child(
					View()
						.role(Role::Cell)
						.class("min-w-0 flex-1")
						.child(entry_link(navigation, entity_id, &row.journal)),
				)
				.child(
					View()
						.role(Role::Cell)
						.class("w-24 shrink-0 items-start")
						.child(journals::status_tag(&row.journal)),
				)
				.child(
					View()
						.role(Role::Cell)
						.class("w-28 shrink-0 items-end")
						.child(download(
							session,
							navigation,
							entity_id,
							&row.receipt,
							status,
							here.clone(),
						)),
				)
		}))
}

fn list(
	rows: &[Row],
	session: &session::Session,
	navigation: &Navigation,
	entity_id: &str,
	status: RwSignal<String>,
) -> Element {
	let here = crate::routes::Route::Receipts(Receipts::new(entity_id));
	View()
		.role(Role::List)
		.aria_label("Receipts")
		.class("w-full")
		.children(rows.iter().map(|row| {
			View()
				.role(Role::ListItem)
				.class("relative gap-1 py-3")
				.child(calm::row_rule(Rule::Light))
				.child(
					View()
						.class("flex-row items-center justify-between gap-3")
						.child(
							View()
								.class("min-w-0 flex-1 gap-0.5")
								.child(calm::one_line(
									row.receipt.file_name.clone(),
									calm::Line::Body,
									"",
								))
								.child(
									Text(format!(
										"{} · {}",
										kind(&row.receipt),
										display_date(&row.journal.date)
									))
									.class("text-sm")
									.class(crate::theme::TEXT_INK_2),
								),
						)
						.child(download(
							session,
							navigation,
							entity_id,
							&row.receipt,
							status,
							here.clone(),
						)),
				)
				.child(entry_link(navigation, entity_id, &row.journal))
		}))
}

#[component]
pub fn Page(route: &Receipts, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if session.signed_out() {
		let navigation = navigation.clone();
		return View()
			.class("gap-3 p-4")
			.child(calm::title_in("Receipts", crate::theme::TEAL))
			.child(Text("Sign in to see receipts."))
			.child(
				crate::components::sketch::SketchPrimary("Sign in")
					.on_press(move || navigation.replace(Login)),
			);
	}
	let entity_id = route.entity_id.clone();
	let key = (&entity_id, session.generation());
	let state = session.books_memory().for_budget(&entity_id);
	let request = remember_keyed(&key, || journals::Request::Idle);
	let scanning = remember_keyed(&key, || Scan::Idle);
	let opening = remember_keyed(&key, String::new);
	let here = crate::routes::Route::Receipts(route.clone());
	let read_entries = {
		let (session, navigation, entity, state, here) = (
			session.clone(),
			navigation.clone(),
			entity_id.clone(),
			state.clone(),
			here.clone(),
		);
		move || {
			journals::load(
				session.clone(),
				navigation.clone(),
				entity.clone(),
				false,
				state.clone(),
				request,
				here.clone(),
			)
		}
	};
	let read_receipts = {
		let (session, navigation, entity, state) = (
			session.clone(),
			navigation.clone(),
			entity_id.clone(),
			state.clone(),
		);
		move || {
			let ids = state.with_untracked(unchecked);
			scan(
				session.clone(),
				navigation.clone(),
				entity.clone(),
				ids,
				state.clone(),
				scanning,
			);
		}
	};
	{
		let read_entries = read_entries.clone();
		let loaded = state_loaded(&session, &entity_id);
		let _started = remember_keyed(&key, move || {
			if !loaded {
				read_entries();
			}
			true
		});
	}
	let current = state.get();
	// Entries read since the last look have receipts to read. The reading
	// starts after this build, as a reaction to the entries arriving.
	if current.loaded && scanning.get_untracked() == Scan::Idle && !unchecked(&current).is_empty() {
		let read_receipts = read_receipts.clone();
		tasks::spawn(async move { read_receipts() });
	}
	let rows = rows(&current);
	let wide = navigation::table_width();
	let header = books_chrome::header(navigation, &entity_id, Some(Segment::Receipts), None);
	let mut body = View().class("w-full gap-5").children(
		crate::services::books::access(&entity_id)
			.is_ok()
			.then(|| add_receipt(navigation, &entity_id)),
	);
	let progress = match (request.get(), current.loaded, scanning.get()) {
		(journals::Request::Failed(message), false, _) => {
			Some(calm::error_retry(message, read_entries.clone()))
		}
		(_, false, _) => Some(journals::pencil()),
		(_, true, Scan::Failed) => {
			let read_receipts = read_receipts.clone();
			Some(calm::error_retry("Could not load receipts.", move || {
				scanning.set(Scan::Idle);
				read_receipts();
			}))
		}
		(_, true, Scan::Reading) => {
			Some(calm::status(format!(
				"Reading receipts · {} of {} book entries checked",
				current.receipts.len().min(current.journals.len()),
				current.journals.len()
			)))
		}
		(_, true, Scan::Idle) => None,
	};
	if current.loaded {
		let opening_text = opening.get();
		let waiting = waiting(&current);
		// With nothing kept yet, the list of what is missing says it all.
		let only_missing = rows.is_empty() && scanning.get() == Scan::Idle && !waiting.is_empty();
		if !waiting.is_empty() {
			if crate::services::books::access(&entity_id).is_ok() {
				body = body.child(waiting_list(navigation, &entity_id, &waiting));
			}
		}
		body = body
			.children((!only_missing).then(|| {
				View()
					.class("flex-row flex-wrap items-end justify-between gap-x-4 gap-y-1 pt-1")
					.child(calm::section_heading("Kept with book entries"))
					.child(
						Text(match rows.len() {
							1 => "1 receipt".to_owned(),
							count => format!("{count} receipts"),
						})
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
					)
			}))
			.children((!opening_text.is_empty()).then(|| calm::status(opening_text)));
		if only_missing {
		} else if rows.is_empty() && scanning.get() == Scan::Idle {
			body = body.child(calm::empty(
				"No receipts are kept with the book entries read so far.",
				None,
			));
			body = body.child(calm::previews(
				TEAL,
				&[
					(Icon::Books, "Kept with entries", "Each receipt stays with the book entry it backs up."),
					(Icon::Search, "Read for you", "Supplier, date and total are read, and nothing is saved until you check."),
					(Icon::Taxes, "Ready for returns", "Open the original whenever a return or an accountant asks."),
				],
			));
		} else if wide {
			body = body.child(table(&rows, &session, navigation, &entity_id, opening));
		} else {
			body = body.child(list(&rows, &session, navigation, &entity_id, opening));
		}
	}
	body = body.children(progress);
	journals::page(
		navigation,
		&entity_id,
		Segment::Receipts,
		header,
		body,
		None,
	)
}

fn state_loaded(session: &session::Session, entity_id: &str) -> bool {
	session
		.books_memory()
		.for_budget(entity_id)
		.with_untracked(|state| state.loaded)
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	fn journal(id: &str, date: &str) -> Journal {
		serde_json::from_value(json!({
			"id":id, "entityId":"book", "date":date, "reference":"", "status":"posted", "source":"manual",
		}))
		.unwrap()
	}

	fn receipt(id: &str, mime: &str, size: usize) -> ReceiptSummary {
		serde_json::from_value(json!({
			"id":id, "fileName":format!("{id}.pdf"), "mimeType":mime, "sizeBytes":size,
		}))
		.unwrap()
	}

	#[test]
	fn posted_entries_with_nothing_attached_wait_for_a_receipt() {
		let mut draft = journal("d", "2026-12-06");
		draft.status = "draft".into();
		let mut reversal = journal("r", "2026-12-05");
		reversal.reversal_of_journal_id = Some("a".into());
		let mut state = BooksState {
			journals: vec![
				journal("a", "2026-12-04"),
				journal("b", "2026-12-03"),
				journal("c", "2026-12-02"),
				draft,
				reversal,
			],
			..BooksState::default()
		};
		state.receipts.insert("a".into(), vec![]);
		state.receipts.insert("b".into(), vec![receipt("b1", "image/jpeg", 10)]);
		state.receipts.insert("d".into(), vec![]);
		state.receipts.insert("r".into(), vec![]);
		let mut opening = journal("o", "2026-09-01");
		opening.source = "opening".into();
		state.journals.push(opening);
		state.receipts.insert("o".into(), vec![]);
		let mut sale = journal("s", "2026-12-01");
		sale.receipt_expected = Some(false);
		state.journals.push(sale);
		state.receipts.insert("s".into(), vec![]);
		// "c" is not read yet, so it is not claimed to have nothing; an
		// opening balance and money that came in need no receipt.
		let ids: Vec<_> = waiting(&state).into_iter().filter_map(|journal| journal.id).collect();
		assert_eq!(ids, ["a"]);
		assert_eq!(need_words(1), "1 entry needs a receipt");
		assert_eq!(need_words(8), "8 entries need a receipt");
	}

	#[test]
	fn receipts_follow_their_entries_and_unread_entries_are_listed_to_read() {
		let mut state = BooksState {
			journals: vec![
				journal("new", "2026-12-02T00:00:00.000Z"),
				journal("old", "2026-11-01T00:00:00.000Z"),
				journal("unread", "2026-10-01T00:00:00.000Z"),
			],
			loaded: true,
			..BooksState::default()
		};
		state
			.receipts
			.insert("old".into(), vec![receipt("b", "application/pdf", 38_000)]);
		state.receipts.insert(
			"new".into(),
			vec![receipt("a", "image/png", 2 * 1024 * 1024)],
		);
		let rows = rows(&state);
		let files: Vec<_> = rows
			.iter()
			.map(|row| (row.receipt.id.as_str(), row.journal.id.as_deref()))
			.collect();
		assert_eq!(files, [("a", Some("new")), ("b", Some("old"))]);
		assert_eq!(unchecked(&state), ["unread"]);
		assert_eq!(kind(&rows[0].receipt), "PNG · 2.0 MB");
		assert_eq!(kind(&rows[1].receipt), "PDF · 38 KB");
	}

	#[test]
	fn an_optimized_scan_names_the_original_size() {
		let receipt: ReceiptSummary = serde_json::from_value(json!({
			"id":"a", "fileName":"Camera.webp", "mimeType":"image/webp",
			"sizeBytes":491_520, "optimized":true, "originalSizeBytes":6_291_456,
		}))
		.unwrap();
		assert_eq!(kind(&receipt), "WebP · 480 KB · optimized from 6.0 MB");
	}

	#[test]
	fn a_legacy_receipt_keeps_its_own_type_label() {
		let photo: ReceiptSummary = serde_json::from_value(json!({
			"id":"a", "fileName":"Receipt photo.png", "mimeType":"image/png",
			"sizeBytes":768_000, "optimized":false, "originalSizeBytes":null,
		}))
		.unwrap();
		assert_eq!(kind(&photo), "PNG · 750 KB");

		let pdf: ReceiptSummary = serde_json::from_value(json!({
			"id":"b", "fileName":"Saved.pdf", "mimeType":"application/pdf",
			"sizeBytes":38_000, "optimized":false, "originalSizeBytes":null,
		}))
		.unwrap();
		assert_eq!(kind(&pdf), "PDF · 38 KB");
	}
}
