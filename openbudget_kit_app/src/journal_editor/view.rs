//! The book entry editor, drawn as a sheet over the register.
//!
//! From the table width the sheet is a 720-point panel on the right, and
//! each line is a row: the account and its memo, then debit and credit
//! columns typed on the keyboard. Below it the sheet takes the screen's
//! height, each line is a card, and amounts are typed on the app keypad,
//! which opens in the sheet's footer. Either way the footer keeps the
//! balance statement and the actions in view while the lines scroll.

use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::Reveal;
use leptoskit::native::Role;
use leptoskit::native::ScrollAlign;
use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_total_for_code;
use openbudget_api::ledger::JournalLine;
use openbudget_api::ledger::LedgerAccount;

use super::Screen;
use super::Stage;
use super::model::Chart;
use super::model::Draft;
use super::model::Line;
use super::model::LineContent;
use super::model::usable;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field;
use openbudget_money::Sign;
use crate::components::amount_pad;
use crate::components::books_chrome;
use crate::components::books_chrome::Segment;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::calm_ledger;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::ledger_layout::Form;
use crate::components::ledger_layout::Parts;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::components::sketch::sketch_editor;
use crate::navigation;
use crate::routes::budgets::entity_id::books::journals::index as journals;
use crate::theme::*;

/// A full page with a back action above its title, for entry flows that
/// are not drawn as a sheet.
pub(crate) fn frame(
	title: &str,
	body: Element,
	back_enabled: bool,
	back: impl Fn() + Send + Sync + 'static,
) -> Element {
	let label = if title == "Edit entry" {
		"Entry"
	} else {
		"New entry"
	};
	frame_with_back(
		title,
		body,
		calm::back_action(label)
			.enabled(back_enabled)
			.on_press(back),
	)
}

fn frame_with_back(title: &str, body: Element, back: Element) -> Element {
	View()
		.class("h-screen w-full shrink-0")
		.child(
			View()
				.class("w-full max-w-md self-center shrink-0 gap-4 px-6 pt-8 pb-4")
				.child(back)
				.child(calm::title_in(title, crate::theme::TEAL)),
		)
		.child(
			ScrollView().class("min-h-0 w-full flex-1").child(
				View()
					.class("w-full max-w-md self-center shrink-0 px-6 pb-8")
					.child(body),
			),
		)
}

pub(super) fn render(screen: &Screen, title: &str) -> Element {
	let enabled = screen.exit_enabled();
	let label = if screen.journal_id.is_some() {
		"Entry"
	} else {
		"New entry"
	};
	let leave = screen.clone();
	let changes = crate::services::live::observe(
		&screen.entity_id,
		&screen.journal_id,
		crate::services::live::Area::Books,
		true,
	);
	let header = View()
		.children(changes.notice())
		.class("gap-1")
		.child(
			calm::back_action(label)
				.unavailable((!enabled).then_some("Wait until the entry is saved."))
				.on_press(move || leave.request_exit()),
		)
		.child(
			Heading(1, title)
				.class(DISPLAY)
				.class("text-3xl")
				.class(LARGE_LEADING)
				.focus_on(calm::on_arrival(title, FocusRequest::new())),
		);
	let (body, footer) = if screen.discard_open.get() {
		(discard_confirmation(screen), None)
	} else {
		content(screen)
	};
	let mut parts = Parts::new(ledger_layout::pane(body)).header(header);
	if let Some(footer) = footer {
		parts = parts.footer(footer);
	}
	let close = screen.clone();
	let sheet = ledger_layout::sheet(title, "journal-editor", Form::Wide, parts, move || {
		close.step_back();
	});
	backdrop(screen).child(sheet)
}

/// The register the entry belongs to, as it was last read, under the
/// sheet. Nothing is fetched for it: the sheet is what the reader is using.
fn backdrop(screen: &Screen) -> Element {
	let navigation = &screen.navigation;
	let entity_id = &screen.entity_id;
	let state = screen.session.books_memory().for_budget(entity_id).get();
	let body = if state.loaded {
		journals::register(
			&state,
			navigation,
			entity_id,
			screen.journal_id.as_deref(),
			None,
		)
	} else {
		View()
	};
	journals::page(
		navigation,
		entity_id,
		Segment::Entries,
		books_chrome::header_under_sheet(navigation, entity_id, Some(Segment::Entries), None),
		body,
		None,
	)
}

/// The sheet's body and, where the stage has actions, its pinned footer.
fn content(screen: &Screen) -> (Element, Option<Element>) {
	let draft = screen.draft.get();
	let mut can_open = false;
	let mut footer = None;

	let body = match &screen.stage.get() {
		Stage::Loading => calm::status("Loading journal editor…"),
		Stage::LoadFailed => {
			let retry = screen.clone();
			calm::error_retry("Could not load the journal editor.", move || {
				if retry.active() && matches!(retry.stage.get_untracked(), Stage::LoadFailed) {
					retry.load();
				}
			})
		}
		Stage::ReadOnly(message) => {
			can_open = true;
			status(message)
		}
		Stage::Editing(chart) => {
			let Some(draft) = &draft else {
				return (calm::status("Loading journal editor…"), None);
			};
			if let Some(calendar) = calendar(screen, draft) {
				return (calendar.test_id("journal-date-picker-body"), None);
			}
			footer = Some(editing_footer(screen, chart, draft));
			let form = form(screen, chart, draft);
			if let Some(message) = screen.message.get() {
				can_open = true;
				View().class("gap-3").child(status(message)).child(form)
			} else {
				form
			}
		}
		Stage::Confirming(chart) => {
			let Some(draft) = &draft else {
				return (calm::status("Loading journal editor…"), None);
			};
			footer = Some(confirmation_footer(screen));
			confirmation(chart, draft)
		}
		Stage::Checking(_, intent) => {
			let cancel = screen.clone();
			let intent = intent.clone();
			footer = Some(SketchButton("Cancel").on_press(move || {
				if cancel.checking(&intent) {
					cancel.request_exit();
				}
			}));
			status("Checking whether this entry can be submitted…")
		}
		Stage::Saving(_) => calm::status("Saving draft…"),
		Stage::Posting(_) => calm::status("Posting book entry…"),
		Stage::Recovery(message) => {
			can_open = true;
			status(*message)
		}
	};

	if can_open
		&& let Some(id) = draft
			.and_then(|draft| draft.id)
			.or_else(|| screen.journal_id.clone())
	{
		let screen = screen.clone();
		let body =
			View()
				.class("gap-4")
				.child(body)
				.child(calm::navigation_row("View journal").on_press(move || {
					if screen.active() {
						screen.open_journal(id.clone());
					}
				}));
		return (body, footer);
	}

	(body, footer)
}

fn discard_confirmation(screen: &Screen) -> Element {
	let keep = screen.clone();
	let later = screen.clone();
	let discard = screen.clone();
	let new_entry = screen.journal_id.is_none();
	View()
		.class("gap-3")
		.child(calm::arrives(
			Heading(2, "Discard unsaved changes?")
				.class("text-2xl")
				.class(DISPLAY),
		))
		.children(new_entry.then(|| {
			Text("Keep the entry for later to finish it before you sign out, or discard it.")
		}))
		.child(SketchPrimary("Keep editing").on_press(move || keep.keep_editing()))
		.children(
			new_entry
				.then(|| SketchButton("Keep for later").on_press(move || later.keep_and_leave())),
		)
		.child(
			calm::action("Discard changes")
				.class("self-start")
				.on_press(move || discard.discard_and_leave()),
		)
}

fn status(message: impl Into<String>) -> Element {
	Text(message.into()).role(Role::Status)
}

fn field(
	label: &str,
	value: &str,
	input: Element,
	screen: &Screen,
	field: fn(&mut Draft) -> &mut String,
) -> Element {
	let screen = screen.clone();
	labeled_editor(
		label,
		input.value(value).on_change(move |value| {
			screen.change(|draft| {
				*field(draft) = value.to_owned();
				draft.saved = false;
			});
		}),
		3,
	)
}

/// The calendar, while the date is being chosen: it takes the sheet's body.
fn calendar(screen: &Screen, draft: &Draft) -> Option<Element> {
	let choose_date = screen.clone();
	screen
		.date_picker
		.render_calm("Choose entry date", draft.date, move |date| {
			choose_date.change(|draft| {
				draft.date = date;
				draft.saved = false;
			});
		})
}

fn form(screen: &Screen, chart: &Chart, draft: &Draft) -> Element {
	let wide = navigation::table_width();
	let add = screen.clone();
	let details =
		View()
			.class("gap-4")
			.child(
				View()
					.class("gap-4 min-[600px]:flex-row")
					.child(View().class("min-w-0 min-[600px]:flex-1").child(
						calm_forms::date_field(screen.date_picker, "Date", draft.date),
					))
					.child(View().class("min-w-0 min-[600px]:flex-1").child(field(
						"Reference",
						&draft.reference,
						TextInput().placeholder("Such as INV-104"),
						screen,
						|draft| &mut draft.reference,
					))),
			)
			.child(field(
				"Note",
				&draft.narration,
				TextArea().placeholder("What this entry is for"),
				screen,
				|draft| &mut draft.narration,
			));

	let mut lines = View().class("gap-0");
	if wide {
		lines = lines.child(columns(chart));
	}
	let find = FocusRequest::new();
	// Brings the figure being typed above the keypad that opens under it.
	let reveal = Reveal::new();
	let count = draft.lines.len();
	for (index, line) in draft.lines.iter().enumerate() {
		let place = Place {
			number: index + 1,
			count,
		};
		lines = lines.child(if wide {
			line_row(screen, chart, draft, line, place, find)
		} else {
			line_card(screen, chart, draft, line, place, find, reveal)
		});
		// A line says what is wrong with its amount once something is typed
		// there: a fresh form is not a list of mistakes.
		if let LineContent::Functional { amount, .. } = &line.content
			&& !amount.trim().is_empty()
			&& super::model::amount_minor(amount, chart.currency).is_none()
		{
			lines = lines.child(
				Text(En.books_issue_amount(&(index + 1).to_string()))
					.role(Role::Alert)
					.class("text-sm font-semibold min-[900px]:pl-9")
					.class(crate::theme::TEXT_OVERSPENT_PEN),
			);
		}
	}

	// What a book entry is matters when starting one, not when editing it.
	let mut view = View()
		.class("gap-5")
		.children(draft.id.is_none().then(|| {
			Text(
				"Use a book entry (journal) to record changes such as transfers between accounts.",
			)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2)
		}))
		.child(details)
		.child(calm::section_heading("Accounts"));
	if !chart.accounts.iter().any(usable) {
		view = view.child(status(
			"There are no active accounts that accept manual entries.",
		));
	}
	let totals = draft.totals(chart);
	view.child(lines)
		// The footer already says when the two sides agree, so the
		// difference is spelled out only while they do not.
		.children((totals.debit != totals.credit).then(|| {
			View().class("gap-2").child(Text(En.books_mismatch())).child(total(
				En.books_difference(),
				(totals.debit - totals.credit).abs(),
				chart,
			))
		}))
		.child(
			ledger_layout::quiet_action("Add line", Icon::Add)
				.class("self-start")
				.on_press(move || {
					add.change(|draft| {
						draft.add_line(true);
						draft.saved = false;
					});
				}),
		)
}

/// Where a line sits in the entry.
#[derive(Clone, Copy)]
struct Place {
	number: usize,
	count: usize,
}

/// The column labels over the lines on a wide sheet. Each field carries its
/// own name, so the labels are for the eye only.
fn columns(chart: &Chart) -> Element {
	let label = |text: &str, class: &str| {
		Text(text.to_owned())
			.class(class)
			.class("text-sm font-semibold")
			.class(crate::theme::TEXT_INK_3)
	};
	View()
		.aria_hidden(true)
		.class("relative flex-row items-end gap-3 pb-2")
		.child(calm::row_rule(Rule::Light))
		.child(label("", "w-6 shrink-0"))
		.child(label("Account and memo", "min-w-0 flex-1"))
		.child(label(
			&format!("Debit ({})", chart.currency.code),
			"w-32 shrink-0 text-end",
		))
		.child(label(
			&format!("Credit ({})", chart.currency.code),
			"w-32 shrink-0 text-end",
		))
		.child(label("", "w-[8.25rem] shrink-0"))
}

/// One line on a wide sheet: a row with debit and credit columns.
fn line_row(
	screen: &Screen,
	chart: &Chart,
	draft: &Draft,
	line: &Line,
	place: Place,
	find: FocusRequest,
) -> Element {
	let number = place.number;
	let row = View()
		.role(Role::Group)
		.aria_label(format!("Line {number}"))
		.class("relative flex-row items-start gap-3 py-3")
		.child(calm::row_rule(Rule::Light))
		.child(
			Text(number.to_string())
				.aria_hidden(true)
				.class("w-6 shrink-0 pt-3 text-end")
				.class(FIGURES)
				.class(crate::theme::TEXT_INK_3),
		);
	let details = match &line.content {
		LineContent::Functional { details, .. } => details,
		LineContent::Preserved(stored) => {
			return row
				.child(
					View()
						.class("min-w-0 flex-1")
						.child(preserved_line(stored, chart)),
				)
				.child(line_actions(screen, line.key, place, false));
		}
	};
	let key = line.key;
	row.child(
		View()
			.class("min-w-0 flex-1 gap-2")
			.child(account_field(
				screen, chart, draft, line, number, find, true,
			))
			.child(memo(screen, key, number, details.description.as_deref()))
			.children(tax_code(details.tax_code.as_deref())),
	)
	.child(amount_input(screen, chart, line, number, true))
	.child(amount_input(screen, chart, line, number, false))
	.child(line_actions(screen, key, place, true))
}

/// One line below the table width: a card, its amounts typed on the keypad.
fn line_card(
	screen: &Screen,
	chart: &Chart,
	draft: &Draft,
	line: &Line,
	place: Place,
	find: FocusRequest,
	reveal: Reveal,
) -> Element {
	let number = place.number;
	let key = line.key;
	let functional = matches!(line.content, LineContent::Functional { .. });
	let card = View()
		.class("relative gap-3 py-4")
		.child(calm::row_rule(Rule::Light))
		.child(
			View()
				.class("flex-row items-center gap-2")
				.child(
					Heading(3, format!("Line {number}"))
						.class(DISPLAY)
						.class("min-w-0 flex-1 text-xl"),
				)
				.child(line_actions(screen, key, place, functional)),
		);
	let details = match &line.content {
		LineContent::Functional { details, .. } => details,
		LineContent::Preserved(stored) => return card.child(preserved_line(stored, chart)),
	};
	let keypad = screen.keypad.get();
	card.child(account_field(
		screen, chart, draft, line, number, find, false,
	))
	.child(
		View()
			.class("flex-row gap-3")
			.child(amount_figure(
				screen, chart, line, number, true, keypad, reveal,
			))
			.child(amount_figure(
				screen, chart, line, number, false, keypad, reveal,
			)),
	)
	.child(memo(screen, key, number, details.description.as_deref()))
	.children(tax_code(details.tax_code.as_deref()))
}

/// Move up, move down and remove, the same three on every line so they
/// stay in the same columns. One with nothing to do is shown dimmed and
/// says why.
fn line_actions(screen: &Screen, key: usize, place: Place, removable: bool) -> Element {
	let number = place.number;
	let unavailable = |label: String, icon: Icon, reason: &str| {
		Pressable(label)
			.enabled(false)
			.aria_description(reason)
			// Faded well below the working arrows beside it, so a first line's
			// ↑ does not look as if it would move.
			.class("size-11 shrink-0 items-center justify-center rounded-lg opacity-40")
			.child(icon.draw("size-5", INK_3).test_id("plan-button-icon"))
	};
	let up = (number > 1).then(|| {
		let screen = screen.clone();
		ledger_layout::icon_button(&format!("Move line {number} up"), Icon::Up).on_press(
			move || {
				screen.change(|draft| {
					if draft.move_line(key, true) {
						draft.saved = false;
					}
				});
			},
		)
	});
	let down = (number < place.count).then(|| {
		let screen = screen.clone();
		ledger_layout::icon_button(&format!("Move line {number} down"), Icon::DownArrow).on_press(
			move || {
				screen.change(|draft| {
					if draft.move_line(key, false) {
						draft.saved = false;
					}
				});
			},
		)
	});
	let up = up.unwrap_or_else(|| {
		unavailable(format!("Move line {number} up"), Icon::Up, "It is the first line.")
	});
	let down = down.unwrap_or_else(|| {
		unavailable(
			format!("Move line {number} down"),
			Icon::DownArrow,
			"It is the last line.",
		)
	});
	let remove = (removable && place.count > 2).then(|| {
		let screen = screen.clone();
		ledger_layout::icon_button(&format!("Remove line {number}"), Icon::Close).on_press(
			move || {
				screen.change(|draft| {
					if draft.remove_line(key) {
						draft.saved = false;
					}
				});
				if screen
					.keypad
					.get_untracked()
					.is_some_and(|(line, ..)| line == key)
				{
					screen.keypad.set(None);
				}
			},
		)
	});
	let remove = remove.unwrap_or_else(|| {
		unavailable(
			format!("Remove line {number}"),
			Icon::Close,
			if removable {
				"An entry needs at least two lines."
			} else {
				"This line is kept as it was saved."
			},
		)
	});
	View()
		.class("shrink-0 flex-row")
		.child(up)
		.child(down)
		.child(remove)
}

/// The line's account, and while it is open, a search by code or name over
/// the accounts that accept manual lines. `focus_search` moves focus to the
/// search as it opens; a narrow sheet leaves it on the control, so a phone's
/// keyboard does not rise over the accounts before one can be tapped.
fn account_field(
	screen: &Screen,
	chart: &Chart,
	draft: &Draft,
	line: &Line,
	number: usize,
	find: FocusRequest,
	focus_search: bool,
) -> Element {
	let key = line.key;
	let account = match &line.content {
		LineContent::Functional { account, .. } => account.as_str(),
		LineContent::Preserved(_) => return View(),
	};
	let picking = draft.picking == Some(key);
	let chosen = (!account.is_empty()).then(|| account_label(chart, account));
	let picker = screen.clone();
	// Focus returns to the account control when Escape closes its choices.
	let opener = FocusRequest::new();
	// Choosing closes the list under the control; the control comes back
	// into view, so a scroll view the list made longer is not left past
	// its end.
	let shown = Reveal::new();
	let mut button = Pressable(format!("Account for line {number}"))
		.aria_expanded(picking)
		.focus_on(opener)
		.reveal_on(shown, ScrollAlign::Center)
		// Drawn as the same box as the fields beside it.
		.class("min-h-11 flex-row items-center gap-2 rounded-lg border-2 px-3 py-2")
		.class(crate::theme::BORDER_CONTROL)
		.class(crate::theme::BG_PAPER)
		.class(crate::theme::HOVER_BG_MIST)
		.child(
			Text(chosen.clone().unwrap_or_else(|| "Choose account".into()))
				.class("min-w-0 flex-1 text-base")
				.class(tone_class(
					"text",
					if chosen.is_some() { INK } else { INK_3 },
				)),
		)
		.child(
			if picking { Icon::Close } else { Icon::Down }
				.draw("size-4 shrink-0", INK_2)
				.aria_hidden(true)
				.test_id("plan-button-icon"),
		)
		.on_press(move || {
			if picking {
				picker.pick_account(None);
			} else {
				picker.find.set(String::new());
				picker.pick_account(Some(key));
				if focus_search {
					find.request();
				}
			}
		});
	if let Some(chosen) = &chosen {
		button = button.aria_description(chosen.clone());
	}
	let mut choosing = View().class("gap-2").child(button);
	if picking {
		choosing = choosing.child(account_search(
			screen, chart, account, key, find, opener, shown,
		));
	}
	let close = screen.clone();
	calm::closes_on_escape(choosing, Some(opener), move || {
		if !picking {
			return false;
		}
		close.pick_account(None);
		true
	})
}

fn account_search(
	screen: &Screen,
	chart: &Chart,
	selected: &str,
	key: usize,
	find: FocusRequest,
	opener: FocusRequest,
	shown: Reveal,
) -> Element {
	let query = screen.find.get();
	let mut matches: Vec<&LedgerAccount> = chart
		.accounts
		.iter()
		.filter(|account| usable(account) && matches_search(account, &query))
		.collect();
	matches.sort_by(|left, right| left.code.cmp(&right.code));
	let first = matches.first().and_then(|account| account.id.clone());
	let typing = screen.clone();
	let submit = screen.clone();
	let field = calm_forms::submits(
		TextInput()
			.aria_label("Find an account")
			.placeholder("Code or name")
			.focus_on(find)
			.value(&query)
			.on_change(move |value| typing.find.set(value.to_owned())),
		move || {
			if let Some(first) = &first {
				choose_account(&submit, key, first);
				// Back to the account control, so typing goes on from there.
				opener.request();
				shown.request();
			}
		},
	);
	let choices = matches.into_iter().filter_map(|option| {
		let option_id = option.id.clone()?;
		let select = screen.clone();
		Some(
			calm_forms::choice(
				&format!("{} {}", option.code, option.name),
				selected == option_id,
			)
			.on_press(move || {
				choose_account(&select, key, &option_id);
				opener.request();
				shown.request();
			}),
		)
	});
	let choices: Vec<_> = choices.collect();
	let found = if choices.is_empty() {
		Text(format!("No account matches “{}”.", query.trim())).class(crate::theme::TEXT_INK_2)
	} else {
		calm_forms::radio_group("Ledger accounts", "gap-1", choices)
	};
	View()
		.class("gap-2 rounded-lg p-2")
		.class(crate::theme::BG_MIST)
		.child(sketch_editor(field, 4))
		.child(found)
}

/// Whether `account` matches what was typed: the start of its code, or any
/// part of its name or of "code name".
fn matches_search(account: &LedgerAccount, query: &str) -> bool {
	let query = query.trim().to_lowercase();
	query.is_empty()
		|| account.code.to_lowercase().starts_with(&query)
		|| format!("{} {}", account.code, account.name)
			.to_lowercase()
			.contains(&query)
}

fn choose_account(screen: &Screen, key: usize, id: &str) {
	change_content(screen, key, |content| {
		if let LineContent::Functional { account, .. } = content {
			id.clone_into(account);
		}
	});
	screen.pick_account(None);
}

fn memo(screen: &Screen, key: usize, number: usize, description: Option<&str>) -> Element {
	let screen = screen.clone();
	sketch_editor(
		TextInput()
			.aria_label(format!("Memo for line {number}"))
			.placeholder("Memo (optional)")
			.value(description.unwrap_or_default())
			.on_change(move |value| {
				change_content(&screen, key, |content| {
					if let LineContent::Functional { details, .. } = content {
						details.description = (!value.is_empty()).then(|| value.to_owned());
					}
				});
			}),
		5,
	)
}

fn tax_code(tax_code: Option<&str>) -> Option<Element> {
	tax_code.map(|code| {
		Text(format!("Tax code · {code}"))
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2)
	})
}

/// Zero as the currency writes it, such as "0.00", for an empty amount.
fn zero(chart: &Chart) -> String {
	match chart.currency.decimals {
		0 => "0".into(),
		decimals => format!("0.{}", "0".repeat(usize::from(decimals))),
	}
}

fn side_label(debit: bool, number: usize, code: &str) -> String {
	let side = if debit { "Debit" } else { "Credit" };
	format!("{side} for line {number} ({code})")
}

/// A debit or credit field typed on the keyboard, on a wide sheet.
fn amount_input(
	screen: &Screen,
	chart: &Chart,
	line: &Line,
	number: usize,
	debit: bool,
) -> Element {
	let key = line.key;
	let code = chart.currency.code;
	let edit = screen.clone();
	let text = line.content.side_text(debit);
	let field = NumberField::of(
		&("journal", key, debit),
		Kind::money(code, Sign::Unsigned),
		text,
		move |text| {
			change_content(&edit, key, |content| content.set_side(debit, &text));
		},
	)
	.cell(
		&side_label(debit, number, code),
		text,
		&zero(chart),
		None,
		|input| {
			input
				.id(format!(
					"journal-{}-{key}",
					if debit { "debit" } else { "credit" }
				))
				.class("text-base text-end")
		},
	);
	View().class("w-32 shrink-0").child(field)
}

/// A debit or credit figure below the table width. Pressing it opens the
/// app keypad in the sheet's footer; the first key replaces the figure.
fn amount_figure(
	screen: &Screen,
	chart: &Chart,
	line: &Line,
	number: usize,
	debit: bool,
	keypad: Option<(usize, bool, bool)>,
	reveal: Reveal,
) -> Element {
	let key = line.key;
	let code = chart.currency.code;
	let text = line.content.side_text(debit);
	let symbol = openbudget_money::currency_symbol_for_code(code);
	let empty = text.is_empty();
	let shown = if empty {
		format!("{symbol}0")
	} else {
		amount_pad::written(&symbol, text)
	};
	let active = keypad.is_some_and(|(line, side, _)| line == key && side == debit);
	let open = screen.clone();
	let typing = screen.clone();
	let decimals = chart.currency.decimals;
	let figure = Pressable(side_label(debit, number, code))
		.role(Role::TextBox)
		.id(format!(
			"journal-{}-{key}",
			if debit { "debit" } else { "credit" }
		))
		.aria_description(if empty {
			"Empty".to_owned()
		} else {
			shown.clone()
		})
		.class("relative min-h-14 min-w-0 flex-1 justify-center gap-0.5 rounded-lg px-3 py-1")
		.class(tone_class("bg", if active { SELECT } else { MIST }))
		.child(
			Text(if debit { "Debit" } else { "Credit" })
				.aria_hidden(true)
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(
			Text(shown)
				.aria_hidden(true)
				.class(FIGURES)
				.class("text-xl leading-7")
				.class(tone_class("text", if empty { INK_3 } else { INK })),
		)
		.child(
			View()
				.aria_hidden(true)
				.class("absolute bottom-0 left-3 right-3 h-0.5")
				.class(tone_class("bg", if active { BALLPOINT } else { RULE })),
		)
		.on_press(move || {
			if open.editing() {
				open.keypad.set(Some((key, debit, true)));
				reveal.request();
			}
		})
		.on_key(move |press| {
			if press.meta || press.ctrl || press.alt {
				return EventOutcome::Unhandled;
			}
			if press.key == "Enter" {
				typing.keypad.set(None);
				return EventOutcome::Handled;
			}
			match amount_pad::typed(&press.key, true) {
				Some(pressed) => {
					if typing
						.keypad
						.get_untracked()
						.is_none_or(|(line, side, _)| line != key || side != debit)
					{
						typing.keypad.set(Some((key, debit, true)));
					}
					type_key(&typing, decimals, pressed);
					EventOutcome::Handled
				}
				None => EventOutcome::Unhandled,
			}
		});
	if active {
		figure.reveal_on(reveal, ScrollAlign::Center)
	} else {
		figure
	}
}

/// Applies a keypad key to the figure the keypad is typing into.
fn type_key(screen: &Screen, decimals: u8, key: &str) {
	let Some((line, debit, fresh)) = screen.keypad.get_untracked() else {
		return;
	};
	change_content(screen, line, |content| {
		// A sign carries on from the figure there; a digit replaces it.
		let sign = matches!(key, "+" | "−" | "×" | "÷");
		let current = if fresh && key != "Backspace" && !sign {
			String::new()
		} else {
			content.side_text(debit).to_owned()
		};
		content.set_side(debit, &amount_pad::press(&current, key, decimals));
	});
	screen.keypad.set(Some((line, debit, false)));
}

/// The pinned footer while editing: the balance statement, then the
/// keypad while a figure is being typed, or else the actions.
fn editing_footer(screen: &Screen, chart: &Chart, draft: &Draft) -> Element {
	let totals = draft.totals(chart);
	let code = chart.currency.code;
	let reason = draft.prepare(chart).err();
	let difference = totals.debit - totals.credit;
	let untouched = totals.debit == 0 && totals.credit == 0;
	// An empty entry has nothing to judge yet: plain words, with no mark
	// (an empty circle read as a radio button).
	let (sentence, icon, tone) = if untouched {
		("No amounts yet".to_owned(), None, crate::theme::INK_2)
	} else if difference == 0 {
		("Balanced".to_owned(), Some(Icon::Check), FUNDED_PEN)
	} else if difference > 0 {
		(
			format!(
				"Debits are {} more than credits",
				format_minor_total_for_code(difference, code)
			),
			Some(Icon::Alert),
			NEEDS_MONEY_PEN,
		)
	} else {
		(
			format!(
				"Credits are {} more than debits",
				format_minor_total_for_code(-difference, code)
			),
			Some(Icon::Alert),
			NEEDS_MONEY_PEN,
		)
	};
	let statement = View()
		.class("flex-row flex-wrap items-center justify-between gap-x-4 gap-y-1")
		.child(
			View()
				.role(Role::Status)
				.test_id("journal-balance")
				.class("min-w-0 flex-row items-center gap-2")
				.children(icon.map(|icon| icon.draw("size-5 shrink-0", tone).aria_hidden(true)))
				.child(
					Text(sentence)
						.class("min-w-0 shrink text-base font-semibold")
						.class(tone_class("text", tone)),
				),
		)
		// Two zeros say nothing the sentence has not said, and the footer
		// is pinned over the form on a phone, so they are left out.
		.children((totals.debit != 0 || totals.credit != 0).then(|| {
			Text(format!(
				"Debits {} · Credits {}",
				format_minor_total_for_code(totals.debit, code),
				format_minor_total_for_code(totals.credit, code)
			))
			.class("text-sm")
			.class(FIGURES)
			.class(crate::theme::TEXT_INK_2)
		}));

	if let Some((key, debit, _)) = screen.keypad.get().filter(|_| !navigation::table_width())
		&& let Some((index, line)) = draft
			.lines
			.iter()
			.enumerate()
			.find(|(_, line)| line.key == key)
	{
		let typing = screen.clone();
		let done = screen.clone();
		let decimals = chart.currency.decimals;
		let text = line.content.side_text(debit);
		let symbol = openbudget_money::currency_symbol_for_code(code);
		let kind = Kind::money(code, Sign::Unsigned);
		// The keypad can cover the figure it types into, so the figure is
		// repeated above it. The figure itself is what assistive technology
		// reads; this copy is for the eye.
		let echo = View()
			.aria_hidden(true)
			.class("flex-row items-end justify-between gap-3")
			.child(
				Text(format!(
					"Line {} · {}",
					index + 1,
					if debit { "Debit" } else { "Credit" }
				))
				.class("min-w-0 shrink text-sm")
				.class(crate::theme::TEXT_INK_2),
			)
			.child(
				Text(if text.is_empty() {
					format!("{symbol}0")
				} else {
					amount_pad::written(&symbol, text)
				})
				.class(FIGURES)
				.class("text-2xl leading-8")
				.class(tone_class(
					"text",
					if text.is_empty() { INK_3 } else { INK },
				)),
			);
		return View()
			.class("gap-2")
			.child(echo)
			.children(number_field::comes_to(text, &kind).map(|result| {
				View()
					.aria_hidden(true)
					.class("items-end")
					.child(number_field::result(result))
			}))
			.child(statement)
			.child(amount_pad::keypad(
				"journal-keypad",
				text,
				decimals,
				move |key| type_key(&typing, decimals, key),
				Some(Box::new(move || {
					change_content(&done, key, |content| {
						let typed = content.side_text(debit).to_owned();
						content.set_side(debit, &number_field::worked_out(&typed, &kind));
					});
					done.keypad.set(None);
				})),
			));
	}

	let save = screen.clone();
	let post = screen.clone();
	// Why the entry cannot be posted yet sits with the status above the
	// buttons, where it is read before them.
	View()
		.class("gap-2")
		.child(statement)
		// On an entry nobody has started, what stops a post is only said to
		// assistive technology (on the buttons); in words it waits for the
		// first figure, so a fresh form shows no faults.
		.children(
			reason
				.clone()
				.filter(|_| !untouched)
				.map(|reason| calm::disabled_reason(reason).class("min-[900px]:self-end")),
		)
		.child(
			View()
				.class("flex-row flex-wrap gap-3 min-[900px]:justify-end")
				.child(
					View().class("min-w-36 flex-1 min-[900px]:flex-none").child(
						SketchButton("Save draft")
							.unavailable(reason.clone())
							.on_press(move || save.submit(false)),
					),
				)
				.child(
					// A post that cannot be made yet takes the pale disabled face
					// (readable at 4.5:1), not a fade that drops it below 3:1.
					View()
						.class("min-w-36 flex-1 min-[900px]:flex-none")
						.child(
						SketchPrimary("Post entry")
							.unavailable(reason.clone())
							.on_press(move || post.confirm()),
					),
				),
		)
}

fn total(label: &str, amount: i128, chart: &Chart) -> Element {
	View()
		.class("relative flex-row flex-wrap justify-between gap-x-4 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(Text(label))
		.child(Text(format_minor_total_for_code(amount, chart.currency.code)).class(FIGURES))
}

fn confirmation(chart: &Chart, draft: &Draft) -> Element {
	let totals = draft.totals(chart);
	View()
		.class("gap-3")
		.role(Role::Group)
		.aria_label("Confirm journal posting")
		.child(calm::arrives(
			Heading(2, "Post this journal?")
				.class("text-2xl")
				.class(DISPLAY),
		))
		.child(Text(En.books_journal_permanent()))
		.child(Text(draft.date.format("%-d %b %Y").to_string()))
		.child(Text(format!("{} lines", draft.lines.len())))
		.child(total("Debits", totals.debit, chart))
		.child(total("Credits", totals.credit, chart))
}

fn confirmation_footer(screen: &Screen) -> Element {
	let post = screen.clone();
	let cancel = screen.clone();
	View()
		.class("flex-row flex-wrap gap-3 min-[900px]:justify-end")
		.child(
			View()
				.class("min-w-36 flex-1 min-[900px]:flex-none")
				.child(SketchButton("Cancel").on_press(move || cancel.cancel_confirmation())),
		)
		.child(
			View()
				.class("min-w-36 flex-1 min-[900px]:flex-none")
				.child(SketchPrimary("Confirm post").on_press(move || post.submit(true))),
		)
}

fn change_content(screen: &Screen, key: usize, change: impl FnOnce(&mut LineContent)) {
	screen.change(|draft| {
		if let Some(line) = draft.lines.iter_mut().find(|line| line.key == key) {
			change(&mut line.content);
			draft.saved = false;
		}
	});
}

fn account_label(chart: &Chart, id: &str) -> String {
	chart
		.accounts
		.iter()
		.find(|account| account.id.as_deref() == Some(id))
		.map_or_else(
			|| "Unavailable account".into(),
			|account| format!("{} {}", account.code, account.name),
		)
}

fn preserved_line(line: &JournalLine, chart: &Chart) -> Element {
	let base = chart.currency.code;
	let currency = &line.currency_code;
	let amount = |value, code| {
		if value == 0 {
			String::new()
		} else {
			format_minor_for_code(value, code)
		}
	};
	View()
		.class("gap-2")
		.child(Text(account_label(chart, &line.ledger_account_id)))
		.child(Text("Read-only line"))
		.child(calm_ledger::table_header())
		.child(calm_ledger::table_row(
			currency.to_owned(),
			amount(line.debit_minor, currency),
			amount(line.credit_minor, currency),
			false,
		))
		.child(calm_ledger::table_row(
			base.to_owned(),
			amount(line.base_debit_minor, base),
			amount(line.base_credit_minor, base),
			false,
		))
		.child(calm::data_row("Exchange rate", None, &line.fx_rate))
		.child(calm::data_row("Rate source", None, &line.fx_rate_source))
		.child(calm::data_row(
			"Rate date",
			None,
			&calm_forms::display_date(&line.fx_rate_date),
		))
		.children(line.description.as_deref().map(Text))
		.children(tax_code(line.tax_code.as_deref()))
}
