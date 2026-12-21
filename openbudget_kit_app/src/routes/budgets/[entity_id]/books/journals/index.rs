//! Book entries: every journal of a business budget, as a register.
//!
//! A wide window reads it as a table, date, reference, description and
//! status, with a search and a status filter over the entries read so far;
//! choosing one opens its lines, receipts and actions beside the register.
//! A phone lists the entries and opens one on its own page.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::ledger::Journal;
use leptoskit::reactive::ArcRwSignal;

use crate::components::books_chrome;
use crate::components::books_chrome::Segment;
use crate::components::calm::Rule;
use crate::components::calm::{self};
use crate::components::calm_forms::display_date;
use crate::components::calm_ledger::display_kind;
use crate::components::ledger_layout::chip;
use crate::components::ledger_layout::{self};
use crate::components::sketch::HandButton;
use crate::navigation;
use crate::routes::JournalDetail;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::books::BooksState;
use crate::services::books::StatusFilter;
use crate::services::books::cursor;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Journals {
	pub entity_id: String,
}

impl Journals {
	/// Every book entry of `entity_id`.
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
		}
	}
}

#[component]
pub fn JournalStatus(message: String) -> Element {
	Text(message)
}

/// An entry's name: its note, or "No note".
pub(crate) fn title(journal: &Journal) -> String {
	journal
		.narration
		.as_deref()
		.map(str::trim)
		.filter(|note| !note.is_empty())
		.unwrap_or("No note")
		.to_owned()
}

/// An entry's size, the sum of its debits in the budget's currency, where
/// the server sent it and the currency is known.
pub(crate) fn size(journal: &Journal, currency: Option<&str>) -> Option<String> {
	Some(crate::components::balances::budget_amount(
		journal.base_total_minor?,
		currency?,
	))
}

/// The budget's own currency, which every entry's size is counted in.
pub(crate) fn books_currency(entity_id: &str) -> Option<String> {
	session::current()?
		.budget_entity(entity_id)
		.map(|entity| entity.base_currency_code)
}

/// A draft wears the sun pill of something still to do; a posted entry,
/// the usual state, gets a quiet tick.
pub(crate) fn status_tag(journal: &Journal) -> Element {
	let draft = journal.status == "draft";
	let label = if journal.reversal_of_journal_id.is_some() {
		format!("{} reversal", display_kind(&journal.status))
	} else {
		display_kind(&journal.status).to_owned()
	};
	if draft {
		return View()
			.class("self-start rounded-md border px-2 py-0.5")
			.class(crate::theme::BG_PAPER)
			.class(crate::theme::BORDER_SUN_PEN)
			.child(
				Text(label)
					.class("text-[0.8125rem] font-semibold")
					.class(crate::theme::TEXT_SUN_PEN),
			);
	}
	View()
		.class("self-start flex-row items-center gap-1 py-0.5")
		.child(crate::components::ledger_icons::Icon::Check.draw("size-3.5", FUNDED_PEN))
		.child(
			Text(label)
				.class("text-[0.8125rem]")
				.class(crate::theme::TEXT_INK_2),
		)
}

/// Where an entry's money went and came from, in the accounts its lines
/// use: "Professional fees ← Starling business". Empty when the server did
/// not say.
fn accounts_line(journal: &Journal) -> Option<(String, String)> {
	let debits = journal.debit_account_names.as_deref().unwrap_or_default();
	let credits = journal.credit_account_names.as_deref().unwrap_or_default();
	if debits.is_empty() && credits.is_empty() {
		return None;
	}
	let to = debits.join(", ");
	let from = credits.join(", ");
	Some(match (to.is_empty(), from.is_empty()) {
		(false, false) => (format!("{to} ← {from}"), format!("{to} from {from}")),
		(false, true) => (to.clone(), to),
		_ => (format!("← {from}"), format!("from {from}")),
	})
}

/// The entries as a phone lists them: the note, then the date and status,
/// each row opening the entry.
#[component]
pub fn JournalList(items: Vec<Journal>, navigation: Navigation, entity_id: String) -> Element {
	let mut view = View().role(Role::List).aria_label("Entries");
	if items.is_empty() {
		return calm::empty("No book entries yet.", None);
	}
	let currency = books_currency(&entity_id);
	for journal in items {
		let Some(id) = journal.id.clone() else {
			continue;
		};
		let nav = navigation.clone();
		let entity = entity_id.clone();
		let date = display_date(&journal.date);
		let title = title(&journal);
		let reference = journal.reference.trim().to_owned();
		let status = display_kind(&journal.status);
		let draft = journal.status == "draft";
		let figure = size(&journal, currency.as_deref());
		let accounts = accounts_line(&journal);
		let phrase = [
			title.clone(),
			figure.clone().unwrap_or_default(),
			accounts.as_ref().map(|(_, spoken)| spoken.clone()).unwrap_or_default(),
			date.clone(),
			status.to_owned(),
			reference.clone(),
		]
		.into_iter()
		.filter(|part| !part.is_empty())
		.collect::<Vec<_>>()
		.join(", ");
		view = view.child(
			View().role(Role::ListItem).child(
				Pressable(phrase)
					.class("relative min-h-11 flex-row items-center gap-3 rounded-lg px-1 py-2")
					.class(crate::theme::HOVER_BG_MIST)
					.child(calm::row_rule(Rule::Light))
					.child(
						View()
							.class("min-w-0 flex-1 gap-1")
							.child(Text(title).class("text-base"))
							.children(accounts.map(|(shown, _)| {
								calm::one_line(shown, calm::Line::Small, "")
									.class(crate::theme::TEXT_INK_2)
							}))
							.child(
								Text(
									[date, if draft { String::new() } else { status.to_owned() }, reference]
										.into_iter()
										.filter(|part| !part.is_empty())
										.collect::<Vec<_>>()
										.join(" · "),
								)
								.class("text-sm")
								.class(crate::theme::TEXT_INK_2),
							),
					)
					// The amount where a phone's eye lands, on the right.
					.child(
						View()
							.class("shrink-0 items-end gap-1")
							.children(figure.map(|figure| {
								Text(figure)
									.class(FIGURES)
									.class("text-base font-semibold")
							}))
							.children(draft.then(|| status_tag(&journal))),
					)
					.child(crate::components::calm::chevron())
					.on_press(move || {
						nav.navigate(JournalDetail {
							entity_id: entity.clone(),
							journal_id: id.clone(),
						})
					}),
			),
		);
	}
	view
}

fn cell(class: &str, child: Element) -> Element {
	View().role(Role::Cell).class(class).child(child)
}

/// The entries as a table. `open` is the entry whose details are beside it.
/// Choosing from the details' own page replaces it, so Back leaves Book
/// entries rather than stepping through every entry looked at.
pub(crate) fn register_table(
	items: &[Journal],
	navigation: &Navigation,
	entity_id: &str,
	open: Option<&str>,
) -> Element {
	let head = View()
		.role(Role::Row)
		.class("relative min-h-9 flex-row items-center gap-3 px-2")
		.class(crate::theme::BG_MIST)
		.child(ledger_layout::column("Date", "w-24", false))
		.child(ledger_layout::column("Reference", "w-20", false))
		.child(ledger_layout::column(
			"Description",
			"min-w-0 flex-1",
			false,
		))
		// With an entry open beside it the table is narrow, and the entry
		// shows its own accounts.
		.children(open.is_none().then(|| ledger_layout::column("Accounts", "min-w-0 flex-[1.35]", false)))
		.child(ledger_layout::column("Amount", "w-28", true))
		.child(ledger_layout::column("Status", "w-24", false))
		.child(View().class("w-5 shrink-0"));
	let currency = books_currency(entity_id);
	let rows = items.iter().filter_map(|journal| {
		let id = journal.id.clone()?;
		let selected = open == Some(id.as_str());
		let target = JournalDetail {
			entity_id: entity_id.to_owned(),
			journal_id: id,
		};
		let name = format!(
			"{}, {}{}",
			title(journal),
			display_date(&journal.date),
			if selected { ", open" } else { "" }
		);
		let link = if open.is_some() {
			navigation.link_replace(target, name)
		} else {
			navigation.link(target, name)
		};
		let reference = journal.reference.trim();
		let reference_cell = if reference.is_empty() {
			Text("—")
				.aria_hidden(true)
				.class("text-sm")
				.class(crate::theme::TEXT_INK_3)
		} else {
			calm::one_line(
				reference,
				calm::Line::Small,
				&format!("tabular-nums {}", crate::theme::TEXT_INK_2),
			)
		};
		let draft = journal.status == "draft";
		let row = View()
			.role(Role::Row)
			.class("relative min-h-11 flex-row items-center gap-3 px-2")
			.class(crate::theme::HOVER_BG_MIST)
			.child(calm::row_rule(Rule::Light))
			.child(cell(
				"w-24",
				Text(display_date(&journal.date))
					.class("text-sm tabular-nums")
					.class(crate::theme::TEXT_INK_2),
			))
			.child(cell("w-20", reference_cell))
			.child(cell(
				"min-w-0 flex-1",
				link.role(Role::Link)
					.class("min-h-9 justify-center")
					.child(calm::one_line(title(journal), calm::Line::Body, "font-semibold")),
			))
			.children(open.is_none().then(|| cell(
				"min-w-0 flex-[1.35]",
				accounts_line(journal).map_or_else(
					|| View(),
					|(shown, _)| {
						calm::one_line(shown, calm::Line::Small, "")
							.class(crate::theme::TEXT_INK_2)
					},
				),
			)))
			.child(cell(
				"w-28 items-end pr-1",
				Text(size(journal, currency.as_deref()).unwrap_or_default())
					.class(FIGURES)
					.class("text-sm"),
			))
			.child(cell("w-24", status_tag(journal)))
			.child(
				View()
					.aria_hidden(true)
					.class("w-5 shrink-0 items-center justify-center")
					.child(crate::components::ledger_icons::Icon::Right.draw(
						"size-4",
						if draft { SUN.pen } else { INK_3 },
					)),
			);
		Some(if selected {
			row.class(crate::theme::BG_SELECT)
		} else if draft {
			// The one row still to act on, lightly in the draft's sun.
			row.class(crate::theme::BG_SUN_WASH)
		} else {
			row
		})
	});
	View()
		.role(Role::Table)
		.aria_label("Entries")
		.test_id("journal-register")
		.class("w-full")
		.child(head)
		.children(rows)
}

/// The search and the status filter. They narrow the entries already read.
pub(crate) fn tools(state: &ArcRwSignal<BooksState>, wide: bool) -> Element {
	let current = state.get();
	let query = state.clone();
	// The frame carries the border and the inset: Android's text field
	// places its text by its own padding, not the field's, so a padded
	// field alone left the text against its border.
	let search = View()
		.test_id("books-search")
		.class(
			"min-h-11 justify-center rounded-lg border px-3 min-[900px]:w-64 min-[900px]:min-h-9",
		)
		.class(crate::theme::BORDER_CONTROL)
		.class(paper_ground())
		.child(
			TextInput()
				.aria_label("Search book entries")
				.placeholder("Search note, reference or date")
				.value(current.query.clone())
				.class("min-h-11 w-full border-0 min-[900px]:min-h-9")
				.class(tone_class("bg", TRANSPARENT))
				.class(crate::theme::TEXT_INK)
				.on_change(move |text| {
					let text = text.to_owned();
					query.update(|state| state.query = text);
				}),
		);
	let filters = View()
		.role(Role::Group)
		.aria_label("Show")
		.class("flex-row items-center gap-2")
		.children(StatusFilter::ALL.map(|filter| {
			let state = state.clone();
			let count = match filter {
				StatusFilter::All => current.journals.len(),
				StatusFilter::Drafts => current.journals.iter().filter(|j| j.status == "draft").count(),
				StatusFilter::Posted => current.journals.iter().filter(|j| j.status == "posted").count(),
			};
			let badge_tone = match filter {
				StatusFilter::Drafts if count > 0 => MoneyState::NeedsMoney.marker(),
				_ => MIST_2,
			};
			chip(
				filter.label(),
				format!("Show {}", filter.label().to_lowercase()),
				current.filter == filter,
				Some(
					View()
						.class("min-w-5 items-center rounded-[0.4375rem] px-1.5")
						.class(tone_class("bg", badge_tone))
						.child(
							Text(count.to_string())
								.class("text-[0.8125rem] font-bold")
								.class(tone_class("text", OPENBUDGET.on(badge_tone))),
						),
				),
			)
			.on_press(move || state.update(|state| state.filter = filter))
		}));
	View()
		.class(if wide {
			"flex-row flex-wrap items-center gap-x-3 gap-y-2"
		} else {
			"w-full gap-2"
		})
		.child(search)
		.child(filters)
}

/// What the search and filter left, and why the register may be empty.
pub(crate) fn narrowed(state: &BooksState, shown: usize) -> Option<Element> {
	let narrowing = !state.query.trim().is_empty() || state.filter != StatusFilter::All;
	if !narrowing {
		return None;
	}
	let read = state.journals.len();
	let sentence = match (shown, state.more) {
		(0, _) => "No entries match. Clear the search or show all.".to_owned(),
		(_, true) => format!("{shown} of the {read} entries read so far match."),
		(_, false) => format!("{shown} of {read} entries match."),
	};
	Some(
		Text(sentence)
			.role(Role::Status)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
	)
}

/// The register's request to the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request {
	Idle,
	Refreshing,
	Busy,
	Failed(&'static str),
}

/// Read the first page of entries, or the next after those read, for the
/// page `here`: a page that is left before the entries arrive drops them.
pub(crate) fn load(
	session: session::Session,
	navigation: Navigation,
	entity_id: String,
	append: bool,
	state: ArcRwSignal<BooksState>,
	request: RwSignal<Request>,
	here: crate::routes::Route,
) {
	if matches!(request.get_untracked(), Request::Busy | Request::Refreshing) {
		return;
	}
	let next = if append {
		state.with_untracked(|state| state.journals.last().and_then(cursor))
	} else {
		None
	};
	if append && next.is_none() {
		request.set(Request::Failed("Could not load more book entries."));
		return;
	}
	let quiet = !append && state.with_untracked(|s| s.loaded);
	request.set(if quiet {
		Request::Refreshing
	} else {
		Request::Busy
	});
	let generation = session.generation();
	tasks::spawn(async move {
		let expected = entity_id.clone();
		let result = session
			.request(move |client, token| {
				let entity_id = entity_id.clone();
				let next = next.clone();
				async move { client.journals(&token, &entity_id, next.as_deref()).await }
			})
			.await;
		if request.try_get_untracked().is_none() || navigation.current() != here {
			return;
		}
		if session.generation() != generation {
			if !session.is_signed_in() {
				crate::navigation::session_ended(&navigation, &session, Login);
			}
			return;
		}
		match result {
			Ok(page)
				if page
					.iter()
					.all(|journal| journal.entity_id == expected && journal.id.is_some()) =>
			{
				state.update(|state| state.receive(page, append));
				request.set(Request::Idle);
			}
			// A re-read of entries already on screen keeps them.
			_ if quiet => request.set(Request::Idle),
			_ => {
				request.set(Request::Failed(if append {
					"Could not load more book entries."
				} else {
					"Could not load book entries."
				}))
			}
		}
	});
}

/// The register itself: what the search left, the table or list, and the
/// way to read more.
pub(crate) fn register(
	state: &BooksState,
	navigation: &Navigation,
	entity_id: &str,
	open: Option<&str>,
	more: Option<Element>,
) -> Element {
	let shown = state.shown();
	let list = if state.journals.is_empty() {
		calm::empty("No book entries yet.", None)
	} else if navigation::table_width() {
		register_table(&shown, navigation, entity_id, open)
	} else {
		JournalList(shown.clone(), navigation.clone(), entity_id.to_owned())
	};
	View()
		.class("w-full gap-3")
		.children(narrowed(state, shown.len()))
		.child(list)
		.children(more)
}

pub(crate) fn pencil() -> Element {
	ledger_layout::sketch(
		"journals",
		"Loading book entries",
		"Still loading book entries…",
		ledger_layout::sketch_rows(6),
	)
}

/// A Books page's ground: the header and body scrolling together, the
/// views bar under them on a phone, and anything docked beside.
pub(crate) fn page(
	navigation: &Navigation,
	entity_id: &str,
	segment: Segment,
	header: Element,
	body: Element,
	beside: Option<Element>,
) -> Element {
	let main = ScrollView().class("min-h-0 min-w-0 flex-1").child(
		View()
			.class("w-full gap-6 px-4 py-4 min-[600px]:px-5 min-[900px]:px-6 min-[900px]:py-6")
			.child(header)
			.child(body),
	);
	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(crate::theme::BG_PAPER)
		.child(
			View()
				.class("min-h-0 min-w-0 flex-1 flex-row")
				.child(main)
				.children(beside),
		)
		.children(books_chrome::foot(navigation, entity_id, Some(segment)))
}

#[component]
pub fn Page(route: &Journals, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if session.signed_out() {
		let navigation = navigation.clone();
		return View()
			.class("gap-3 p-4")
			.child(calm::title_in("Entries", crate::theme::TEAL))
			.child(Text("Sign in to see book entries."))
			.child(
				HandButton::builder()
					.label("Sign in")
					.theme(OPENBUDGET)
					.variant(leptoskit_skribble::ButtonVariant::Primary)
					.class(format!("{BODY} min-h-11 px-3 py-2"))
					.on_press(move || navigation.replace(Login))
					.build(),
			);
	}
	let key = (&route.entity_id, session.generation());
	let state = session.books_memory().for_budget(&route.entity_id);
	let request = remember_keyed(&key, || Request::Idle);
	let reload = {
		let (session, navigation, entity, state) = (
			session.clone(),
			navigation.clone(),
			route.entity_id.clone(),
			state.clone(),
		);
		move |append: bool| {
			load(
				session.clone(),
				navigation.clone(),
				entity.clone(),
				append,
				state.clone(),
				request,
				crate::routes::Route::Journals(Journals::new(&entity)),
			)
		}
	};
	{
		let reload = reload.clone();
		let _started = remember_keyed(&key, move || {
			reload(false);
			true
		});
	}
	if live::observe(
		&route.entity_id,
		&key,
		Area::Books,
		matches!(request.get(), Request::Busy | Request::Refreshing),
	) == LiveUpdate::Refresh
	{
		reload(false);
	}
	let wide = navigation::table_width();
	let current = state.get();
	let header = books_chrome::header(
		navigation,
		&route.entity_id,
		Some(Segment::Entries),
		(current.loaded && !current.journals.is_empty()).then(|| tools(&state, wide)),
	);
	let body = match (request.get(), current.loaded) {
		(Request::Failed(message), false) => {
			let reload = reload.clone();
			calm::error_retry(message, move || reload(false))
		}
		(_, false) => pencil(),
		(request, true) => {
			let more = match request {
				Request::Busy => Some(calm::status("Loading book entries…")),
				Request::Failed(message) => {
					let reload = reload.clone();
					Some(calm::error_retry(message, move || reload(true)))
				}
				Request::Idle | Request::Refreshing => {
					current.more.then(|| {
						let reload = reload.clone();
						ledger_layout::quiet_action(
							"Load more",
							crate::components::ledger_icons::Icon::Down,
						)
						.on_press(move || reload(true))
					})
				}
			};
			register(&current, navigation, &route.entity_id, None, more)
		}
	};
	page(
		navigation,
		&route.entity_id,
		Segment::Entries,
		header,
		body,
		None,
	)
}

#[cfg(test)]
mod tests {
	use leptoskit::native::Role;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use leptoskit::reactive::ArcRwSignal;

	use super::tools;
	use crate::services::books::BooksState;

	/// The search's text starts inside its border on every host: Android's
	/// text field ignores a field's own padding, so the frame around it
	/// carries the inset.
	#[test]
	fn the_entry_search_keeps_its_text_inside_the_border() {
		let state = ArcRwSignal::new(BooksState::default());
		let tester = WidgetTester::new(move || tools(&state, false), 390.0, 200.0).unwrap();
		let field = tester
			.get(&Finder::aria_role(Role::TextBox, "Search book entries"))
			.unwrap()
			.frame;
		let frame = tester
			.find_all(&Finder::test_id("books-search"))
			.first()
			.map(|node| node.frame)
			.expect("the search frame");
		assert!(field.x >= frame.x + 12.0, "{field:?} in {frame:?}");
		assert!(
			field.x + field.width <= frame.x + frame.width - 12.0,
			"{field:?} in {frame:?}"
		);
	}
}

#[cfg(test)]
mod accounts_tests {
	use super::*;

	fn journal(debits: &[&str], credits: &[&str]) -> Journal {
		serde_json::from_value(serde_json::json!({
			"id": "j", "entityId": "e", "date": "2026-12-01T00:00:00.000Z", "reference": "",
			"status": "posted", "source": "manual",
			"debitAccountNames": debits, "creditAccountNames": credits,
		}))
		.unwrap()
	}

	#[test]
	fn an_entry_says_where_its_money_went_and_came_from() {
		assert_eq!(
			accounts_line(&journal(&["Professional fees"], &["Starling business"])),
			Some((
				"Professional fees ← Starling business".to_owned(),
				"Professional fees from Starling business".to_owned()
			))
		);
		assert_eq!(
			accounts_line(&journal(&["Rent", "VAT"], &["Bank"])).map(|(shown, _)| shown),
			Some("Rent, VAT ← Bank".to_owned())
		);
		assert_eq!(accounts_line(&journal(&[], &[])), None);
	}
}
