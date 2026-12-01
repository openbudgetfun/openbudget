//! Portable Skribble controls for journal entry.

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::WiredRadio;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_total_for_code;
use openbudget_serverpod_client::ledger::JournalLine;

use super::Screen;
use super::Stage;
use super::model::Chart;
use super::model::Draft;
use super::model::Line;
use super::model::LineContent;
use super::model::usable;
use crate::components::calendar::date_label;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::components::sketch::sketch_card;
use crate::theme;

pub(crate) fn frame(
	title: &str,
	body: Element,
	back_enabled: bool,
	back: impl Fn() + Send + Sync + 'static,
) -> Element {
	frame_with_back_label(title, body, "Back", back_enabled, back)
}

pub(crate) fn frame_with_back_label(
	title: &str,
	body: Element,
	back_label: &str,
	back_enabled: bool,
	back: impl Fn() + Send + Sync + 'static,
) -> Element {
	View()
		.class("h-screen w-full shrink-0")
		.child(
			View()
				.class("shrink-0 flex-row items-center gap-3 px-4 py-2")
				.child(
					View().class("w-24 shrink-0").child(
						SketchButton("Back")
							.aria_label(back_label)
							.enabled(back_enabled)
							.on_press(back),
					),
				)
				.child(
					Heading(1, title)
						.class("min-w-0 flex-1 text-xl")
						.class(theme::DISPLAY),
				),
		)
		.child(
			ScrollView()
				.class("min-h-0 w-full flex-1")
				.child(View().class("w-full shrink-0 p-6").child(body)),
		)
}

pub(super) fn render(screen: &Screen, title: &str) -> Element {
	let body = if screen.discard_open.get() {
		discard_confirmation(screen)
	} else {
		content(screen)
	};
	let enabled = screen.exit_enabled();
	let screen = screen.clone();
	frame(title, body, enabled, move || screen.request_exit())
}

fn content(screen: &Screen) -> Element {
	let draft = screen.draft.get();
	let mut can_open = false;

	let body = match &screen.stage.get() {
		Stage::Loading => status("Loading journal editor…"),
		Stage::LoadFailed => {
			let retry = screen.clone();
			View()
				.class("gap-3")
				.child(status("Could not load the journal editor."))
				.child(SketchButton("Retry").on_press(move || {
					if retry.active() && matches!(retry.stage.get_untracked(), Stage::LoadFailed) {
						retry.load();
					}
				}))
		}
		Stage::ReadOnly(message) => {
			can_open = true;
			status(message)
		}
		Stage::Editing(chart) => {
			let Some(draft) = &draft else {
				return status("Loading journal editor…");
			};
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
				return status("Loading journal editor…");
			};
			confirmation(screen, chart, draft)
		}
		Stage::Saving => status("Saving draft…"),
		Stage::Posting => status("Posting journal…"),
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
		return View()
			.class("gap-4")
			.child(body)
			.child(SketchButton("View journal").on_press(move || {
				if screen.active() {
					screen.open_journal(id.clone());
				}
			}));
	}

	body
}

fn discard_confirmation(screen: &Screen) -> Element {
	let keep = screen.clone();
	let discard = screen.clone();
	sketch_card(
		View()
			.class("gap-3")
			.child(
				Heading(2, "Discard unsaved changes?")
					.class("text-2xl")
					.class(theme::DISPLAY),
			)
			.child(SketchPrimary("Keep editing").on_press(move || keep.keep_editing()))
			.child(SketchButton("Discard changes").on_press(move || discard.discard_and_leave())),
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

fn form(screen: &Screen, chart: &Chart, draft: &Draft) -> Element {
	let date = draft.date;
	let choose_date = screen.clone();
	if let Some(calendar) = screen
		.date_picker
		.render("Choose entry date", date, move |date| {
			choose_date.change(|draft| {
				draft.date = date;
				draft.saved = false;
			});
		}) {
		return calendar;
	}

	let totals = draft.totals(chart);
	let checked = draft.prepare(chart);
	let enabled = checked.is_ok();
	let toggle_details = screen.clone();
	let add = screen.clone();
	let save = screen.clone();
	let post = screen.clone();
	let show_details = screen.show_details.get();
	let mut view = View()
		.class("gap-4")
		.child(Text(
			"Use a book entry (journal) to record changes such as transfers between accounts.",
		))
		.child(
			screen
				.date_picker
				.button(format!("Date · {}", date_label(date)), date),
		)
		.child(
			SketchButton("Optional details")
				.aria_expanded(show_details)
				.on_press(move || {
					if toggle_details.editing() {
						toggle_details.show_details.update(|open| *open = !*open);
					}
				}),
		);
	if show_details {
		view = view
			.child(field(
				"Reference",
				&draft.reference,
				TextInput(),
				screen,
				|draft| &mut draft.reference,
			))
			.child(field(
				"Note",
				&draft.narration,
				TextArea(),
				screen,
				|draft| &mut draft.narration,
			));
	}
	view = view.child(
		Heading(2, "Accounts")
			.class("text-2xl")
			.class(theme::DISPLAY),
	);
	if !chart.accounts.iter().any(usable) {
		view = view.child(status(
			"There are no active accounts that accept manual entries.",
		));
	}

	for (index, line) in draft.lines.iter().enumerate() {
		view = view.child(line_card(screen, chart, draft, line, index + 1));
	}

	view.child(SketchButton("Add line").on_press(move || {
		add.change(|draft| {
			draft.add_line(true);
			draft.saved = false;
		});
	}))
	.child(sketch_card(
		View()
			.class("gap-2")
			.child(Heading(2, format!("Balance · {}", chart.currency.code)).class(theme::DISPLAY))
			.child(total("Debits", totals.debit, chart))
			.child(total("Credits", totals.credit, chart))
			.child(total(
				"Difference",
				(totals.debit - totals.credit).abs(),
				chart,
			))
			.child(status(checked.err().unwrap_or_else(|| "Balanced".into()))),
	))
	.child(
		View()
			.class("flex-row flex-wrap gap-3")
			.child(
				View().class("flex-1 min-w-36").child(
					SketchButton("Save draft")
						.enabled(enabled)
						.on_press(move || save.submit(false)),
				),
			)
			.child(
				View().class("flex-1 min-w-36").child(
					SketchPrimary("Post entry")
						.enabled(enabled)
						.on_press(move || post.confirm()),
				),
			),
	)
}

fn total(label: &str, amount: i128, chart: &Chart) -> Element {
	View()
		.class("flex-row flex-wrap justify-between gap-x-4")
		.child(Text(label))
		.child(Text(format_minor_total_for_code(amount, chart.currency.code)).class(theme::FIGURES))
}

fn confirmation(screen: &Screen, chart: &Chart, draft: &Draft) -> Element {
	let post = screen.clone();
	let cancel = screen.clone();
	let totals = draft.totals(chart);
	sketch_card(
		View()
			.class("gap-3")
			.role(Role::Group)
			.aria_label("Confirm journal posting")
			.child(
				Heading(2, "Post this journal?")
					.class("text-2xl")
					.class(theme::DISPLAY),
			)
			.child(Text(
				"Posting adds this entry to the ledger. A posted journal is immutable.",
			))
			.child(Text(format!(
				"{} · {} lines",
				date_label(draft.date),
				draft.lines.len()
			)))
			.child(total("Debits", totals.debit, chart))
			.child(total("Credits", totals.credit, chart))
			.child(SketchPrimary("Confirm post").on_press(move || post.submit(true)))
			.child(SketchButton("Cancel").on_press(move || cancel.cancel_confirmation())),
	)
}

fn line_card(screen: &Screen, chart: &Chart, draft: &Draft, line: &Line, index: usize) -> Element {
	let heading = Heading(3, format!("Line {index}")).class(theme::DISPLAY);
	let key = line.key;
	let (account, amount, debit, details) = match &line.content {
		LineContent::Functional {
			account,
			amount,
			debit,
			details,
		} => (account, amount, debit, details),
		LineContent::Preserved(stored) => {
			return sketch_card(
				View()
					.class("gap-2")
					.child(heading)
					.child(preserved_line(stored, chart)),
			);
		}
	};

	let picking = draft.picking == Some(key);
	let label = if picking {
		"Close account choices".into()
	} else if account.is_empty() {
		"Choose account".into()
	} else {
		account_label(chart, account)
	};
	let picker = screen.clone();
	let mut fields = View().class("gap-3").child(heading).child(
		SketchButton(label)
			.aria_label(format!("Account for line {index}"))
			.on_press(move || picker.pick_account((!picking).then_some(key))),
	);

	if picking {
		let choices = chart
			.accounts
			.iter()
			.filter(|account| usable(account))
			.filter_map(|option| {
				let option_id = option.id.clone()?;
				let select = screen.clone();
				Some(WiredRadio(
					format!("{} · {}", option.code, option.name),
					account == &option_id,
					move || {
						change_line(&select, key, |account, _, _| *account = option_id.clone());
						select.pick_account(None);
					},
					false,
					2,
					theme::OPENBUDGET,
					None,
				))
			});
		fields = fields.child(
			View()
				.class("gap-2")
				.role(Role::RadioGroup)
				.aria_label("Ledger accounts")
				.children(choices),
		);
	}

	let edit = screen.clone();
	fields = fields
		.child(
			View()
				.class("flex-row flex-wrap gap-2")
				.role(Role::RadioGroup)
				.aria_label(format!("Side for line {index}"))
				.child(side("Debit", *debit, true, key, screen))
				.child(side("Credit", !debit, false, key, screen)),
		)
		.child(labeled_editor(
			&format!("Amount for line {index} ({})", chart.currency.code),
			TextInput()
				.id(format!("journal-amount-{key}"))
				.keyboard(Keyboard::Decimal)
				.value(amount)
				.on_change(move |value| {
					change_line(&edit, key, |_, _, amount| *amount = value.to_owned());
				}),
			3,
		))
		.child(line_details(
			details.description.as_deref(),
			details.tax_code.as_deref(),
		));

	if draft.lines.len() > 2 {
		let remove = screen.clone();
		fields = fields.child(
			SketchButton(format!("Remove line {index}")).on_press(move || {
				remove.change(|draft| {
					if draft.lines.len() > 2 {
						draft.lines.retain(|line| line.key != key);
						draft.saved = false;
						if draft.picking == Some(key) {
							draft.picking = None;
						}
					}
				});
			}),
		);
	}
	sketch_card(fields)
}

fn side(label: &str, selected: bool, debit: bool, key: usize, screen: &Screen) -> Element {
	let screen = screen.clone();
	WiredRadio(
		label.to_owned(),
		selected,
		move || change_line(&screen, key, |_, side, _| *side = debit),
		false,
		2,
		theme::OPENBUDGET,
		None,
	)
}

fn change_line(
	screen: &Screen,
	key: usize,
	change: impl FnOnce(&mut String, &mut bool, &mut String),
) {
	screen.change(|draft| {
		if let Some(line) = draft.lines.iter_mut().find(|line| line.key == key)
			&& let LineContent::Functional {
				account,
				debit,
				amount,
				..
			} = &mut line.content
		{
			change(account, debit, amount);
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
			|account| format!("{} · {}", account.code, account.name),
		)
}

fn line_details(description: Option<&str>, tax_code: Option<&str>) -> Element {
	let mut details = View().class("gap-1");
	if let Some(description) = description {
		details = details.child(Text(description));
	}
	if let Some(tax_code) = tax_code {
		details = details.child(Text(format!("Tax code · {tax_code}")));
	}
	details
}

fn preserved_line(line: &JournalLine, chart: &Chart) -> Element {
	let base = chart.currency.code;
	let currency = &line.currency_code;
	let rate_date = line
		.fx_rate_date
		.split_once('T')
		.map_or(line.fx_rate_date.as_str(), |(date, _)| date);
	View()
		.class("gap-2")
		.child(Text(format!(
			"{} · Read-only line",
			account_label(chart, &line.ledger_account_id)
		)))
		.child(
			Text(format!(
				"{currency} · Debit {} · Credit {}",
				format_minor_for_code(line.debit_minor, currency),
				format_minor_for_code(line.credit_minor, currency),
			))
			.class(theme::FIGURES),
		)
		.child(
			Text(format!(
				"{base} · Debit {} · Credit {}",
				format_minor_for_code(line.base_debit_minor, base),
				format_minor_for_code(line.base_credit_minor, base),
			))
			.class(theme::FIGURES),
		)
		.child(Text(format!(
			"Rate {} · {} · {rate_date}",
			line.fx_rate, line.fx_rate_source
		)))
		.child(line_details(
			line.description.as_deref(),
			line.tax_code.as_deref(),
		))
}
