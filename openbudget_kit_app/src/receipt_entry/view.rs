use leptoskit::native::FocusRequest;
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_plugin_gemma::Availability;
use leptoskit_plugin_gemma::MODEL;

use super::Busy;
use super::Screen;
use super::State;
use super::Step;
use super::files::Source;
use super::files::{self};
use super::review::Review;
use super::review::eligible;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::components::sketch::sketch_editor;
use crate::theme;
use crate::theme::*;

pub(super) fn render(screen: &Screen) -> Element {
	screen.accept_drops();
	let wide = crate::navigation::table_width();
	screen.state.with(|state| {
		let attach = screen.route.journal_id.is_some();
		let title = if attach {
			"Attach a receipt"
		} else {
			"Add a receipt"
		};
		let exit = screen.clone();
		let back_label = if state.step != Step::Choose {
			"Receipt"
		} else if attach {
			"Entry"
		} else {
			"New entry"
		};
		let back = calm::back_action(back_label)
			.unavailable((state.busy == Busy::Saving).then_some("Wait until the receipt is saved."))
			.on_press(move || {
				if exit
					.state
					.with_untracked(|state| state.step == Step::Choose)
				{
					exit.leave();
				} else {
					exit.state.update(|state| {
						state.step = Step::Choose;
						state.message = None;
					});
				}
			});
		let mut body = View().class("min-w-0 flex-1 gap-4");
		let load_failed =
			working(state.busy).is_none() && state.chart.is_none() && state.message.is_some();
		if let Some(message) = state.message.filter(|_| !load_failed) {
			body = body.child(Text(message).role(Role::Status));
		}
		let content = if let Some(message) = working(state.busy) {
			let status = Text(message).role(Role::Status);
			if matches!(state.busy, Busy::Reading | Busy::ReadingOnDevice) {
				let enter = screen.clone();
				View()
					.class("gap-3")
					.child(status)
					.child(calm::action("Enter details").on_press(move || enter.review()))
			} else {
				status
			}
		} else if state.chart.is_none() {
			let retry = screen.clone();
			match state.message {
				Some(message) => calm::error_retry(message, move || retry.load()),
				None => calm::status("Loading books…"),
			}
		} else {
			match state.step {
				Step::Choose => choices(screen, state, attach),
				Step::Review => review(screen, state),
				Step::Existing => existing(screen, state),
			}
		};
		let body = body.child(content);
		// The original stays in view beside what is read from it on a wide
		// window, and above it on a phone.
		let original = state.selected.as_ref().map(|file| original(file, wide));
		let layout = if wide {
			View()
				.class("w-full flex-row items-start gap-8")
				.children(
					original.map(|card| card.class("w-[22rem] shrink-0 min-[1440px]:w-[26rem]")),
				)
				.child(body)
		} else {
			View().class("w-full gap-4").children(original).child(body)
		};
		ScrollView()
			.class("h-screen w-full shrink-0")
			.test_id("receipt-scroll")
			.child(
				calm::column(if wide && state.selected.is_some() {
					"max-w-[64rem]"
				} else {
					"max-w-[36rem]"
				})
				.class("gap-4")
				.child(back)
				.child(calm::title_in(title, crate::theme::TEAL))
				.child(layout),
			)
	})
}

/// The chosen original: its name, type and size, and the picture where the
/// host can show one.
fn original(file: &files::SelectedFile, wide: bool) -> Element {
	let kind = match file.mime {
		"application/pdf" => "PDF",
		"image/png" => "PNG image",
		_ => "JPEG image",
	};
	let size = file.size();
	let size = if size >= 1024 * 1024 {
		format!("{:.1} MB", size as f64 / (1024.0 * 1024.0))
	} else {
		format!("{} KB", size.div_ceil(1024))
	};
	let mut card = View()
		.role(Role::Group)
		.aria_label("Original receipt")
		.test_id("receipt-original")
		.class("gap-3 rounded-xl p-3")
		.class(crate::theme::BG_MIST)
		.child(
			View()
				.class("flex-row items-center gap-3")
				.child(
					View()
						.aria_hidden(true)
						.class("size-11 shrink-0 items-center justify-center rounded-lg")
						.class(crate::theme::BG_SELECT)
						.child(Icon::Import.draw("size-5", BALLPOINT)),
				)
				.child(
					View()
						.class("min-w-0 flex-1 gap-0.5")
						.child(calm::one_line(file.name.clone(), calm::Line::Body, ""))
						.child(
							Text(format!("{kind} · {size} · not saved yet"))
								.class("text-sm")
								.class(crate::theme::TEXT_INK_2),
						),
				),
		);
	// The photo shows its figures outside the app's masking, so it waits
	// while amounts are hidden.
	if let Some(source) = file
		.preview()
		.filter(|_| crate::services::display::originals_withheld().is_none())
	{
		card = card.child(Image(source).aria_label("Selected receipt").class(if wide {
			"h-[28rem] w-full rounded-lg"
		} else {
			"h-48 w-full rounded-lg"
		}));
	}
	card
}

fn working(busy: Busy) -> Option<&'static str> {
	match busy {
		Busy::Idle | Busy::ReadingManually => None,
		Busy::Picking => Some("Waiting for your file or photo…"),
		Busy::Reading => Some("Reading the receipt…"),
		Busy::ReadingOnDevice => Some("Reading the receipt on this device…"),
		Busy::Saving => Some("Saving the receipt…"),
		Busy::Finding => Some("Loading entries…"),
		Busy::Installing => Some("Installing the model…"),
	}
}

fn choices(screen: &Screen, state: &State, attach: bool) -> Element {
	let mut body = View().class("gap-3");
	if let Some(file) = &state.selected {
		let action = screen.clone();
		if attach {
			body = body
				.child(Text("Add the original to this journal."))
				.child(SketchPrimary("Attach receipt").on_press(move || action.save()));
		} else {
			let enter = screen.clone();
			let existing = screen.clone();
			if file.bytes.is_some() {
				body = body.child(local_reading(screen, state, file.mime));
			}
			body = body
				.child(
					SketchPrimary("Enter details")
						.focus_on(screen.next)
						.on_press(move || enter.review()),
				)
				.child(
					calm::action("Read with OpenBudget server")
						.on_press(move || action.read_server()),
				)
				.child(Text("Server reading uploads the original to OpenBudget."))
				.child(
					calm::forward_action("Attach to a book entry instead")
						.on_press(move || existing.find_journals(false)),
				);
		}
	} else {
		// With nothing chosen yet, the page is a place to put a receipt: the
		// way to choose one sits inside it.
		let hint = if cfg!(feature = "web") {
			"Choose a JPEG, PNG or PDF up to 12 MB, or drop one here."
		} else {
			"Choose a JPEG, PNG or PDF up to 12 MB."
		};
		let choose = screen.clone();
		let camera = files::can_take_photo().then(|| screen.clone());
		// On a phone the camera is the quick way in, so it leads; elsewhere a
		// file does, and the photo is the second way.
		let photo_first = camera.is_some() && !crate::navigation::table_width();
		let file_button = if photo_first {
			crate::components::sketch::SketchButton("Choose a file")
				.on_press(move || choose.select(Source::File))
		} else {
			SketchPrimary("Choose a file").on_press(move || choose.select(Source::File))
		};
		let photo_button = camera.map(|camera| {
			if photo_first {
				SketchPrimary("Take a photo").on_press(move || camera.select(Source::Camera))
			} else {
				crate::components::ledger_layout::quiet_action("Take a photo", Icon::Camera)
					.on_press(move || camera.select(Source::Camera))
			}
		});
		let (first, second) = if photo_first {
			(photo_button, Some(file_button))
		} else {
			(Some(file_button), photo_button)
		};
		let hue = theme::TEAL;
		let on = theme::OPENBUDGET.on(hue.wash);
		let zone = View()
			.test_id("receipt-drop")
			.class("items-center gap-3 px-4 py-8")
			.child(
				View()
					.class("size-16 items-center justify-center rounded-2xl")
					.class(leptoskit_skribble::ink::tone_class("bg", hue.fill))
					.child(Icon::Invoice.draw("size-9", hue.badge().1).aria_hidden(true)),
			)
			.child(
				Text("Put a receipt here")
					.role(Role::Heading)
					.class("text-xl font-bold")
					.class(leptoskit_skribble::ink::tone_class("text", on)),
			)
			.child(
				Text(hint)
					.role(Role::Status)
					.class("text-center")
					.class(leptoskit_skribble::ink::tone_class("text", on)),
			)
			.child(
				View()
					.class("w-full max-w-[20rem] items-stretch gap-2")
					.children(first)
					.children(second),
			);
		// What happens after, so the page says where a receipt goes.
		let steps = [
			(Icon::Camera, theme::TEAL, "Add the receipt", "A photo, a scan or a PDF."),
			(Icon::Pen, theme::SKY, "Check what was read", "The date, supplier and amount, ready to correct."),
			(Icon::Books, theme::GRAPE, "Save it as an entry", "A draft in your books, with the receipt kept beside it."),
		];
		let strip = View()
			.class("w-full gap-3 min-[900px]:flex-row")
			.children(steps.into_iter().enumerate().map(|(index, (icon, hue, title, body))| {
				let (fill, ink) = hue.badge();
				View()
					.class("min-w-0 flex-row items-start gap-3 min-[900px]:flex-1")
					.child(
						View()
							.class("size-9 shrink-0 items-center justify-center rounded-lg")
							.class(leptoskit_skribble::ink::tone_class("bg", fill))
							.child(icon.draw("size-5", ink).aria_hidden(true)),
					)
					.child(
						View()
							.class("min-w-0 flex-1 gap-0.5")
							.child(Text(format!("{}. {title}", index + 1)).class("text-base font-semibold"))
							.child(Text(body).class("text-sm").class(TEXT_INK_2)),
					)
			}));
		return body
			.child(crate::components::sketch::sticker(hue, 77, zone))
			.child(calm::section_heading("What happens next"))
			.child(strip);
	}
	let choose = screen.clone();
	body = body.child(
		calm::action("Choose a different file").on_press(move || choose.select(Source::File)),
	);
	if files::can_take_photo() {
		let camera = screen.clone();
		body = body
			.child(calm::action("Take a photo").on_press(move || camera.select(Source::Camera)));
	}
	body
}

fn local_reading(screen: &Screen, state: &State, mime: &str) -> Element {
	if !matches!(mime, "image/jpeg" | "image/png") {
		return View();
	}
	match state.local {
		Some(Availability::Ready) => {
			let screen = screen.clone();
			View()
				.class("gap-2")
				.child(calm::action("Read on this device").on_press(move || screen.read_local()))
				.child(Text("The photo stays on this device while it’s read."))
		}
		Some(Availability::ModelAbsent) if state.show_model => {
			let install = screen.clone();
			let cancel = screen.clone();
			let model_gb = MODEL.size_bytes.div_ceil(100_000_000);
			View()
				.class("gap-2")
				.child(Heading(3, format!("Install {}", MODEL.name)))
				.child(Text(format!(
					"The model takes about {}.{} GB. Download {} from the model page, then select it here.",
					model_gb / 10,
					model_gb % 10,
					MODEL.file_name
				)))
				.child(calm::forward_action("Open model page").on_press(|| {
					crate::services::tasks::spawn(async {
						let _ = files::open_link(MODEL.source_url).await;
					});
				}))
				.child(calm::action("Choose model file").on_press(move || install.install_model()))
				.child(
					calm::action("Hide model setup")
						.on_press(move || cancel.state.update(|state| state.show_model = false)),
				)
		}
		Some(Availability::ModelAbsent) => {
			let screen = screen.clone();
			calm::action("Set up on-device reading")
				.on_press(move || screen.state.update(|state| state.show_model = true))
		}
		_ => View(),
	}
}

fn existing(screen: &Screen, state: &State) -> Element {
	let mut view = View().class("gap-3");
	if let Some(journal) = &state.existing {
		let attach = screen.clone();
		let other = screen.clone();
		return view
			.child(Heading(2, "Attach to this entry?").class(theme::DISPLAY))
			.child(Text(journal_label(journal)))
			.child(Text(crate::components::calm_forms::display_date(
				&journal.date,
			)))
			.child(Text(journal_status(journal)))
			.child(SketchPrimary("Attach receipt").on_press(move || attach.save()))
			.child(
				calm::action("Choose another entry")
					.on_press(move || other.state.update(|state| state.existing = None)),
			);
	}
	view = view.child(Heading(2, "Choose an entry").class(theme::DISPLAY));
	if state.journals.is_empty() {
		view = view.child(Text("There are no entries to attach this to."));
	}
	for journal in &state.journals {
		let target = journal.clone();
		let select = screen.clone();
		let label = journal_label(journal);
		view = view.child(
			Pressable(label.clone())
				.class("min-h-11 flex-row items-center justify-between py-2")
				.child(crate::components::calm::row_rule(
					crate::components::calm::Rule::Light,
				))
				.child(
					View()
						.class("gap-1")
						.child(Text(label))
						.child(Text(crate::components::calm_forms::display_date(
							&journal.date,
						)))
						.child(Text(journal_status(journal))),
				)
				.child(crate::components::calm::chevron())
				.on_press(move || {
					select
						.state
						.update(|state| state.existing = Some(target.clone()))
				}),
		);
	}
	if state.more {
		let more = screen.clone();
		view = view
			.child(calm::action("Show older entries").on_press(move || more.find_journals(true)));
	}
	view
}

fn journal_label(journal: &openbudget_api::ledger::Journal) -> String {
	journal
		.narration
		.as_deref()
		.filter(|value| !value.is_empty())
		.or_else(|| (!journal.reference.is_empty()).then_some(journal.reference.as_str()))
		.unwrap_or("No note")
		.to_owned()
}

fn journal_status(journal: &openbudget_api::ledger::Journal) -> &'static str {
	match journal.status.as_str() {
		"draft" => "Draft",
		"posted" => "Posted",
		_ => "Recorded",
	}
}

fn review(screen: &Screen, state: &State) -> Element {
	let save = screen.clone();
	let choose_date = screen.clone();
	let details = screen.clone();
	let review = &state.review;
	let date = review
		.date
		.or(state.chart.as_ref().and_then(|chart| chart.today));
	if let Some(date) = date
		&& let Some(calendar) =
			screen
				.calendar
				.render_calm("Choose purchase date", date, move |date| {
					choose_date.change_review(|review| review.date = Some(date));
				}) {
		return calendar;
	}

	let mut fields =
		View()
			.class("gap-4")
			.child(
				Heading(2, "Review receipt details")
					.class(theme::DISPLAY)
					.focus_on(screen.next),
			)
			.child(field(screen, review, "Supplier", "", |r| &mut r.supplier))
			.children(date.map(|date| {
				crate::components::calm_forms::date_picker(screen.calendar, "Date", date)
			}))
			.child(amount(screen, review, "Total paid", |r| &mut r.total))
			.child(account(screen, state, true, "Paid from", &review.payment))
			.child(account(
				screen,
				state,
				false,
				"Spending category",
				&review.category,
			))
			.child(
				calm::action("Optional details")
					.aria_expanded(state.show_details)
					.on_press(move || {
						details
							.state
							.update(|state| state.show_details = !state.show_details);
					}),
			);
	if state.show_details {
		let update_notes = screen.clone();
		let currency = state
			.chart
			.as_ref()
			.map_or("", |chart| chart.currency.as_str());
		fields = fields
			.child(field(screen, review, "Currency", currency, |r| {
				&mut r.currency
			}))
			.child(amount(screen, review, "Subtotal", |r| &mut r.net))
			.child(amount(screen, review, "Tax", |r| &mut r.tax))
			.child(labeled_editor(
				"Receipt text",
				// Read text can carry figures with no currency mark, so it is
				// masked whole while amounts are hidden, as an amount field is.
				match crate::services::display::originals_withheld() {
					Some(reason) => {
						TextArea()
							.class("h-28")
							.value("••••")
							.enabled(false)
							.aria_description(reason)
					}
					None => {
						TextArea()
							.class("h-28")
							.value(&review.lines)
							.on_change(move |value| {
								update_notes.change_review(|r| r.lines = value.to_owned());
							})
					}
				},
				3,
			));
	}
	if let Some(chart) = &state.chart
		&& !review
			.currency_code(chart)
			.eq_ignore_ascii_case(&chart.currency)
	{
		fields = fields.child(field(
			screen,
			review,
			&format!(
				"{} per {}",
				chart.currency,
				review.currency_code(chart).to_uppercase()
			),
			"",
			|r| &mut r.rate,
		));
	}
	fields.child(
		SketchPrimary("Save draft with receipt")
			.enabled(state.busy == Busy::Idle)
			.on_press(move || save.save()),
	)
}

fn field(
	screen: &Screen,
	review: &Review,
	label: &str,
	hint: &str,
	access: fn(&mut Review) -> &mut String,
) -> Element {
	let screen = screen.clone();
	let value = access(&mut review.clone()).clone();
	View()
		.class("gap-1")
		.child(
			Text(if label == "Supplier" {
				"Supplier (optional)"
			} else {
				label
			})
			.class("text-base font-semibold"),
		)
		.child(sketch_editor(
			TextInput()
				.aria_label(label)
				.value(value)
				.placeholder(hint)
				.on_change(move |value| {
					screen.change_review(|review| *access(review) = value.to_owned())
				}),
			3,
		))
}

fn amount(
	screen: &Screen,
	review: &Review,
	label: &str,
	access: fn(&mut Review) -> &mut String,
) -> Element {
	let screen = screen.clone();
	let value = access(&mut review.clone()).clone();
	labeled_editor(
		label,
		TextInput()
			.value(value)
			.keyboard(Keyboard::Decimal)
			.on_change(move |value| {
				screen.change_review(|review| *access(review) = value.to_owned())
			}),
		3,
	)
}

fn account(screen: &Screen, state: &State, payment: bool, label: &str, selected: &str) -> Element {
	let Some(chart) = &state.chart else {
		return View();
	};
	let selected_label = chart
		.accounts
		.iter()
		.find(|account| account.id.as_deref() == Some(selected))
		.map(|a| a.name.as_str())
		.unwrap_or("Choose an account");
	let toggle = screen.clone();
	// Focus comes back here once a choice is made, as the list it was in
	// goes away.
	let opener = FocusRequest::new();
	let open = state.picking_account == Some(payment);
	let mut fields = View()
		.class("gap-2")
		.child(Text(label).class("font-semibold"))
		.child(
			calm::navigation_row(selected_label)
				.aria_label(label)
				.aria_expanded(open)
				.focus_on(opener)
				.on_press(move || {
					toggle.state.update(|state| {
						state.picking_account =
							(state.picking_account != Some(payment)).then_some(payment)
					});
				}),
		);
	if open {
		let mut found = false;
		for account in chart
			.accounts
			.iter()
			.filter(|account| eligible(account, payment))
		{
			let Some(id) = account.id.clone() else {
				continue;
			};
			found = true;
			let pick = screen.clone();
			fields = fields.child(
				calm::navigation_row(format!("{} {}", account.code, account.name)).on_press(
					move || {
						pick.state.update(|state| {
							if payment {
								state.review.payment = id.clone();
							} else {
								state.review.category = id.clone();
							}
							state.picking_account = None;
							state.message = None;
						});
						opener.request();
					},
				),
			);
		}
		if !found {
			fields = fields.child(Text("There are no active choices in these books."));
		}
	}
	fields
}
