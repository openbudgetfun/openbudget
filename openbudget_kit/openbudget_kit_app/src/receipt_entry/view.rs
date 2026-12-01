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
use crate::components::calendar::date_label;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::components::sketch::sketch_card;
use crate::theme;

pub(super) fn render(screen: &Screen) -> Element {
	screen.state.with(|state| {
		let attach = screen.route.journal_id.is_some();
		let title = if attach {
			"Attach a receipt"
		} else {
			"Add a receipt"
		};
		let exit = screen.clone();
		let header = View()
			.class("shrink-0 gap-3 px-6 pt-6 pb-3")
			.child(Heading(1, title).class("text-3xl").class(theme::DISPLAY))
			.child(
				SketchButton("Cancel")
					.enabled(state.busy != Busy::Saving)
					.on_press(move || exit.leave()),
			);
		let mut body = View().class("gap-4 px-6 pb-6");
		if let Some(message) = state.message {
			body = body.child(Text(message).role(Role::Status));
		}
		if let Some(file) = &state.selected {
			let mut file_card = View().class("gap-2").child(Text(&file.name));
			if let Some(source) = file.preview() {
				file_card = file_card.child(
					Image(source)
						.aria_label("Selected receipt")
						.class("h-48 w-full"),
				);
			}
			body = body.child(sketch_card(file_card));
		}
		let content = if let Some(message) = working(state.busy) {
			let status = Text(message).role(Role::Status);
			if matches!(state.busy, Busy::Reading | Busy::ReadingOnDevice) {
				let enter = screen.clone();
				View()
					.class("gap-3")
					.child(status)
					.child(SketchButton("Enter details").on_press(move || enter.review()))
			} else {
				status
			}
		} else if state.chart.is_none() {
			let retry = screen.clone();
			match state.message {
				Some(_) => SketchButton("Retry").on_press(move || retry.load()),
				None => Text("Loading books…").role(Role::Status),
			}
		} else {
			match state.step {
				Step::Choose => choices(screen, state, attach),
				Step::Review => review(screen, state),
				Step::Existing => existing(screen, state),
			}
		};
		View().class("flex-1 min-h-0").child(header).child(
			ScrollView()
				.test_id("receipt-scroll")
				.class("flex-1 min-h-0")
				.child(body.child(content)),
		)
	})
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
			body = body.child(local_reading(screen, state, file.mime));
			body = body
				.child(SketchPrimary("Enter details").on_press(move || enter.review()))
				.child(
					SketchButton("Read with OpenBudget server")
						.on_press(move || action.read_server()),
				)
				.child(Text("Server reading uploads the original to OpenBudget."))
				.child(
					SketchButton("Attach to a book entry instead")
						.on_press(move || existing.find_journals(false)),
				);
		}
	} else {
		body = body.child(Text("Choose a JPEG, PNG or PDF up to 4 MB."));
	}
	let choose = screen.clone();
	let file_label = if state.selected.is_some() {
		"Choose a different file"
	} else {
		"Choose a file"
	};
	body = body.child(SketchButton(file_label).on_press(move || choose.select(Source::File)));
	if files::can_take_photo() {
		let camera = screen.clone();
		body = body
			.child(SketchButton("Take a photo").on_press(move || camera.select(Source::Camera)));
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
				.child(SketchButton("Read on this device").on_press(move || screen.read_local()))
				.child(Text("The photo stays on this device while it’s read."))
		}
		Some(Availability::ModelAbsent) if state.show_model => {
			let install = screen.clone();
			let cancel = screen.clone();
			let model_gb = MODEL.size_bytes.div_ceil(100_000_000);
			sketch_card(
				View()
					.class("gap-2")
					.child(Heading(3, format!("Install {}", MODEL.name)))
					.child(Text(format!(
						"The model takes about {}.{} GB. Download {} from the model page, then select it here.",
						model_gb / 10,
						model_gb % 10,
						MODEL.file_name
					)))
					.child(SketchButton("Open model page").on_press(|| {
						crate::services::tasks::spawn(async {
							let _ = files::open_download(MODEL.source_url).await;
						});
					}))
					.child(
						SketchButton("Choose model file").on_press(move || install.install_model()),
					)
					.child(
						SketchButton("Hide model setup").on_press(move || {
							cancel.state.update(|state| state.show_model = false)
						}),
					),
			)
		}
		Some(Availability::ModelAbsent) => {
			let screen = screen.clone();
			SketchButton("Set up on-device reading")
				.on_press(move || screen.state.update(|state| state.show_model = true))
		}
		_ => View(),
	}
}

fn back_to_receipt(screen: &Screen) -> Element {
	let screen = screen.clone();
	SketchButton("Back to receipt").on_press(move || {
		screen.state.update(|state| {
			state.step = Step::Choose;
			state.message = None;
		});
	})
}

fn existing(screen: &Screen, state: &State) -> Element {
	let mut view = View().class("gap-3");
	if let Some(journal) = &state.existing {
		let attach = screen.clone();
		let other = screen.clone();
		return view
			.child(Heading(2, "Attach to this entry?").class(theme::DISPLAY))
			.child(Text(journal_label(journal)))
			.child(SketchPrimary("Attach receipt").on_press(move || attach.save()))
			.child(
				SketchButton("Choose another entry")
					.on_press(move || other.state.update(|state| state.existing = None)),
			)
			.child(back_to_receipt(screen));
	}
	view = view.child(Heading(2, "Choose an entry").class(theme::DISPLAY));
	if state.journals.is_empty() {
		view = view.child(Text("There are no entries to attach this to."));
	}
	for journal in &state.journals {
		let target = journal.clone();
		let select = screen.clone();
		view = view.child(SketchButton(journal_label(journal)).on_press(move || {
			select
				.state
				.update(|state| state.existing = Some(target.clone()))
		}));
	}
	if state.more {
		let more = screen.clone();
		view = view
			.child(SketchButton("Show older entries").on_press(move || more.find_journals(true)));
	}
	view.child(back_to_receipt(screen))
}

fn journal_label(journal: &openbudget_serverpod_client::ledger::Journal) -> String {
	let date = journal.date.get(..10).unwrap_or(&journal.date);
	let title = journal
		.narration
		.as_deref()
		.filter(|value| !value.is_empty())
		.or_else(|| (!journal.reference.is_empty()).then_some(journal.reference.as_str()));
	let status = if journal.status == "draft" {
		"Draft"
	} else {
		"Recorded"
	};
	match title {
		Some(title) => format!("{title} · {date} · {status}"),
		None => format!("{date} · {status}"),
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
		&& let Some(calendar) = screen
			.calendar
			.render("Choose purchase date", date, move |date| {
				choose_date.change_review(|review| review.date = Some(date));
			}) {
		return calendar;
	}

	let mut fields = View()
		.class("gap-4")
		.child(Heading(2, "Review receipt details").class(theme::DISPLAY))
		.child(field(screen, review, "Supplier", "Optional", |r| {
			&mut r.supplier
		}))
		.children(date.map(|date| {
			screen
				.calendar
				.button(format!("Date · {}", date_label(date)), date)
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
			SketchButton("Optional details")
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
				TextArea()
					.class("h-28")
					.value(&review.lines)
					.on_change(move |value| {
						update_notes.change_review(|r| r.lines = value.to_owned());
					}),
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
			"Enter the exchange rate",
			|r| &mut r.rate,
		));
	}
	fields
		.child(
			SketchPrimary("Save draft with receipt")
				.enabled(state.busy == Busy::Idle)
				.on_press(move || save.save()),
		)
		.children((state.busy == Busy::Idle).then(|| back_to_receipt(screen)))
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
	labeled_editor(
		label,
		TextInput()
			.value(value)
			.placeholder(hint)
			.on_change(move |value| {
				screen.change_review(|review| *access(review) = value.to_owned())
			}),
		3,
	)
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
			.placeholder("Unavailable")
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
	let mut fields = View()
		.class("gap-2")
		.child(Text(label).class("font-semibold"))
		.child(
			SketchButton(selected_label)
				.aria_label(label)
				.on_press(move || {
					toggle.state.update(|state| {
						state.picking_account =
							(state.picking_account != Some(payment)).then_some(payment)
					});
				}),
		);
	if state.picking_account == Some(payment) {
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
				SketchButton(format!("{} · {}", account.name, account.code)).on_press(move || {
					pick.state.update(|state| {
						if payment {
							state.review.payment = id.clone();
						} else {
							state.review.category = id.clone();
						}
						state.picking_account = None;
						state.message = None;
					});
				}),
			);
		}
		if !found {
			fields = fields.child(Text("There are no active choices in these books."));
		}
	}
	fields
}
