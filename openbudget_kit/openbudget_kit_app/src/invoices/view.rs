//! What the invoice screens draw.

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_units;
use openbudget_serverpod_client::invoice::InvoiceDeliveryKind;
use openbudget_serverpod_client::invoice::InvoiceDetail;
use openbudget_serverpod_client::invoice::InvoiceLineTaxKind;
use openbudget_serverpod_client::invoice::InvoiceListItem;
use openbudget_serverpod_client::invoice::InvoiceState;

use super::Load;
use super::Panel;
use super::Screen;
use super::State;
use super::draft::DraftForm;
use super::draft::LineForm;
use super::draft::TERMS;
use super::draft::Vat;
use super::draft::accent_rgb;
use super::draft::civil;
use super::draft::quantity_text;
use super::draft::terms_label;
use crate::components::calendar::DatePicker;
use crate::components::calendar::date_label;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm_forms;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::navigation;
use crate::routes::Invoices;
use crate::routes::Login;
use crate::routes::More;
use crate::routes::Navigation;
use crate::services::session;
use crate::theme::BALLPOINT;
use crate::theme::CONTROL;
use crate::theme::FIGURES;
use crate::theme::FUNDED_MARKER;
use crate::theme::FUNDED_PEN;
use crate::theme::GUTTER;
use crate::theme::INK_2;
use crate::theme::INK_3;
use crate::theme::INVOICE_ACCENTS;
use crate::theme::NEEDS_MONEY_MARKER;
use crate::theme::NEEDS_MONEY_PEN;
use crate::theme::NOTHING_LEFT_MARKER;
use crate::theme::OPENBUDGET;
use crate::theme::OVERSPENT_MARKER;
use crate::theme::OVERSPENT_PEN;
use crate::theme::PAPER;
use crate::theme::SELECT;
use crate::theme::accent_tone;

/// The invoice screens.
pub(crate) fn page(route: &Invoices, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (&route.entity_id, &route.invoice, &route.view, generation);
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session,
		generation,
		state: remember_keyed(&key, State::default),
		calendar: DatePicker::new(&(&key, "issue")),
		paid_calendar: DatePicker::new(&(&key, "paid")),
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load());
	let state = screen.state.get();

	let back = back(&screen);
	let body = match state.load {
		Load::Pending => calm::status(En.invoices_loading()),
		Load::Failed => {
			let retry = screen.clone();
			calm::error_retry(En.invoices_load_failed(), move || retry.load())
		}
		Load::Missing => calm::empty(En.invoices_missing(), None),
		Load::Ready => match (&route.view, &route.invoice) {
			(Some(view), _) if view == "details" => details(&screen, &state),
			(_, Some(_)) => match (&state.draft, &state.detail) {
				(Some(form), _) => editor(&screen, &state, form),
				(None, Some(detail)) => issued(&screen, &state, detail),
				(None, None) => calm::empty(En.invoices_missing(), None),
			},
			_ => list(&screen, &state),
		},
	};
	let title = match (&route.view, &route.invoice, &state.detail) {
		(Some(view), _, _) if view == "details" => En.invoices_details_title().to_owned(),
		(_, Some(id), _) if id == "new" => En.invoices_new_title().to_owned(),
		(_, Some(_), Some(detail)) => detail
			.invoice
			.number
			.clone()
			.unwrap_or_else(|| En.invoices_draft_title().to_owned()),
		(_, Some(_), None) => En.invoices_title().to_owned(),
		_ => En.invoices_title().to_owned(),
	};
	let overlays = [
		screen.calendar.render_calm(
			En.invoices_issue_date(),
			state
				.draft
				.as_ref()
				.map_or(screen.today(), |form| form.issue_date),
			{
				let screen = screen.clone();
				move |date| {
					screen.change(|state| {
						if let Some(form) = &mut state.draft {
							form.issue_date = date;
						}
					})
				}
			},
		),
		match &state.panel {
			Panel::Payment { paid_on, .. } => {
				screen
					.paid_calendar
					.render_calm(En.invoices_paid_on(), *paid_on, {
						let screen = screen.clone();
						move |date| {
							screen.change(|state| {
								if let Panel::Payment { paid_on, .. } = &mut state.panel {
									*paid_on = date;
								}
							})
						}
					})
			}
			_ => None,
		},
	];
	View()
		.class("relative h-full w-full shrink-0")
		.child(
			ScrollView().class("h-full w-full shrink-0").child(
				calm::column("max-w-[44rem]")
					.class(GUTTER)
					.class("gap-4")
					.child(back.class("self-start"))
					.child(calm::title(&title))
					.children(state.notice.clone().map(calm::status))
					.child(body)
					.children(state.failure.clone().map(Alert)),
			),
		)
		.children(overlays.into_iter().flatten())
}

fn back(screen: &Screen) -> Element {
	let navigation = screen.navigation.clone();
	let entity_id = screen.route.entity_id.clone();
	let on_list = screen.route.invoice.is_none() && screen.route.view.is_none();
	let label = if on_list {
		En.invoices_back_to_more()
	} else {
		En.invoices_back_to_list()
	};
	calm::back_action(label).on_press(move || {
		if on_list {
			navigation::return_to(
				&navigation,
				More {
					entity_id: entity_id.clone(),
				},
			);
		} else {
			navigation::return_to(
				&navigation,
				Invoices {
					entity_id: entity_id.clone(),
					invoice: None,
					view: None,
				},
			);
		}
	})
}

/// A coloured label for where an invoice stands.
pub(crate) fn state_label(state: InvoiceState) -> &'static str {
	match state {
		InvoiceState::Draft => En.invoices_state_draft(),
		InvoiceState::AwaitingPayment => En.invoices_state_awaiting(),
		InvoiceState::Sent => En.invoices_state_sent(),
		InvoiceState::PartiallyPaid => En.invoices_state_part_paid(),
		InvoiceState::Paid => En.invoices_state_paid(),
		InvoiceState::Overdue => En.invoices_state_overdue(),
		InvoiceState::Voided => En.invoices_state_void(),
	}
}

/// A chip's outline, fill and words for each state.
fn chip_tones(state: InvoiceState) -> (Tone, Tone, Tone) {
	match state {
		InvoiceState::Draft => (CONTROL, PAPER, INK_2),
		InvoiceState::AwaitingPayment | InvoiceState::Sent => (BALLPOINT, SELECT, BALLPOINT),
		// A marker is as bright as its pen in dark mode, so words on it use
		// the ink the theme picks for that marker.
		InvoiceState::PartiallyPaid => (
			NEEDS_MONEY_PEN,
			NEEDS_MONEY_MARKER,
			OPENBUDGET.on(NEEDS_MONEY_MARKER),
		),
		InvoiceState::Paid => (FUNDED_PEN, FUNDED_MARKER, OPENBUDGET.on(FUNDED_MARKER)),
		InvoiceState::Overdue => (
			OVERSPENT_PEN,
			OVERSPENT_MARKER,
			OPENBUDGET.on(OVERSPENT_MARKER),
		),
		InvoiceState::Voided => (INK_3, NOTHING_LEFT_MARKER, INK_3),
	}
}

fn chip(state: InvoiceState) -> Element {
	let (border, fill, ink) = chip_tones(state);
	View()
		.class("shrink-0 rounded-[0.875rem] border px-2 py-0.5")
		.class(tone_class("border", border))
		.class(tone_class("bg", fill))
		.child(
			Text(state_label(state))
				.class("text-sm font-semibold")
				.class(tone_class("text", ink)),
		)
}

fn money(minor: i64, code: &str) -> String {
	format_minor_for_code(minor, code)
}

fn date_text(timestamp: &str) -> String {
	civil(timestamp).map(date_label).unwrap_or_default()
}

fn list(screen: &Screen, state: &State) -> Element {
	let saved = state.profile.as_ref().is_some_and(|profile| profile.saved);
	let mut body = View().class("gap-4");
	if !saved {
		let open = screen.clone();
		return body.child(calm::empty(
			En.invoices_set_up_sentence(),
			Some(
				SketchPrimary(En.invoices_set_up())
					.on_press(move || open.go(None, Some("details"))),
			),
		));
	}
	let new = screen.clone();
	let details = screen.clone();
	body = body.child(
		View()
			.class("flex-row flex-wrap gap-3")
			.child(View().class("min-w-[12rem] flex-1").child(
				SketchPrimary(En.invoices_new()).on_press(move || new.go(Some("new".into()), None)),
			))
			.child(
				View().class("min-w-[12rem] flex-1").child(
					SketchButton(En.invoices_details_button())
						.on_press(move || details.go(None, Some("details"))),
				),
			),
	);
	let Some(list) = &state.list else {
		return body;
	};
	let owed = list
		.totals
		.iter()
		.filter(|total| total.outstanding_minor != 0 || total.overdue_minor != 0);
	let mut totals = View().class("gap-0");
	let mut any = false;
	for total in owed {
		any = true;
		totals = totals.child(calm::data_row(
			&En.invoices_owed_in(&total.currency_code),
			None,
			&money(total.outstanding_minor, &total.currency_code),
		));
		if total.overdue_minor > 0 {
			totals = totals.child(calm::money_row(
				En.invoices_overdue_total(),
				None,
				&money(total.overdue_minor, &total.currency_code),
				crate::theme::MoneyState::Overspent,
				7,
			));
		}
	}
	if any {
		body = body
			.child(calm::section_heading(En.invoices_owed_heading()))
			.child(totals);
	}
	if list.items.is_empty() {
		return body.child(calm::empty(En.invoices_empty(), None));
	}
	body.child(calm::section_heading(En.invoices_all_heading()))
		.child(
			View()
				.role(Role::List)
				.aria_label(En.invoices_title())
				.children(list.items.iter().map(|item| row(screen, item))),
		)
}

fn row(screen: &Screen, item: &InvoiceListItem) -> Element {
	let open = screen.clone();
	let id = item.id.clone();
	let number = item
		.number
		.clone()
		.unwrap_or_else(|| En.invoices_draft_title().to_owned());
	let customer = item
		.customer_name
		.clone()
		.unwrap_or_else(|| En.invoices_no_customer().to_owned());
	let total = money(item.total_minor, &item.currency_code);
	let due = date_text(&item.due_date);
	let label = En.invoices_row_label(&number, &customer, &total, state_label(item.state), &due);
	View().role(Role::ListItem).child(
		Pressable(label)
			.class("relative min-h-11 flex-row flex-wrap items-center gap-x-3 gap-y-1 py-2")
			.on_press(move || open.go(Some(id.clone()), None))
			.child(calm::row_rule(Rule::Light))
			.child(
				View()
					.aria_hidden(true)
					.class("min-w-0 flex-1 gap-0.5")
					.child(Text(customer).class("text-base font-semibold"))
					.child(
						Text(format!("{number} · {}", En.invoices_due_on(&due)))
							.class("text-sm")
							.class(tone_class("text", INK_2)),
					),
			)
			.child(
				View()
					.aria_hidden(true)
					.class("flex-row items-center gap-2")
					.child(chip(item.state))
					.child(Text(total).class(FIGURES).class("text-base")),
			)
			.child(calm::chevron()),
	)
}

fn text_field(
	screen: &Screen,
	label: &str,
	value: &str,
	keyboard: Keyboard,
	seed: i64,
	set: impl Fn(&mut State, String) + Send + Sync + 'static,
) -> Element {
	let screen = screen.clone();
	labeled_editor(
		label,
		TextInput()
			.keyboard(keyboard)
			.value(value.to_owned())
			.on_change(move |text| {
				let text = text.to_owned();
				screen.change(|state| set(state, text));
			}),
		seed,
	)
}

fn text_area(
	screen: &Screen,
	label: &str,
	value: &str,
	seed: i64,
	set: impl Fn(&mut State, String) + Send + Sync + 'static,
) -> Element {
	let screen = screen.clone();
	labeled_editor(
		label,
		TextArea()
			.class("h-24")
			.value(value.to_owned())
			.on_change(move |text| {
				let text = text.to_owned();
				screen.change(|state| set(state, text));
			}),
		seed,
	)
}

fn labelled_check(
	screen: &Screen,
	label: &str,
	checked: bool,
	set: impl Fn(&mut State, bool) + Send + Sync + 'static,
) -> Element {
	let screen = screen.clone();
	check_row(label, checked, move |value| {
		screen.change(|state| set(state, value));
	})
}

/// A checkbox with its words beside it.
fn check_row(label: &str, checked: bool, toggle: impl Fn(bool) + Send + Sync + 'static) -> Element {
	View()
		.class("flex-row items-center gap-2")
		.child(calm_forms::check(label, checked, toggle))
		.child(
			Text(label.to_owned())
				.aria_hidden(true)
				.class("min-w-0 flex-1"),
		)
}

/// `2000` as `20%`, `1250` as `12.5%`.
fn rate_text(basis_points: i64) -> String {
	let whole = basis_points / 100;
	let rest = basis_points % 100;
	match rest {
		0 => format!("{whole}%"),
		rest if rest % 10 == 0 => format!("{whole}.{}%", rest / 10),
		rest => format!("{whole}.{rest:02}%"),
	}
}

fn details_form<T>(state: &mut State, set: impl FnOnce(&mut super::draft::DetailsForm) -> T) {
	if let Some(form) = &mut state.details {
		form.problem = None;
		set(form);
	}
}

fn details(screen: &Screen, state: &State) -> Element {
	let (Some(form), Some(profile)) = (&state.details, &state.profile) else {
		return calm::status(En.invoices_loading());
	};
	let busy = state.busy.is_some();
	let mut body = View().class("gap-4");

	body = body
		.child(Text(En.invoices_details_lead()).class("text-base"))
		.child(calm::section_heading(En.invoices_business_heading()))
		.child(text_field(
			screen,
			En.invoices_trading_name(),
			&form.trading_name,
			Keyboard::Text,
			1,
			|state, text| details_form(state, |form| form.trading_name = text),
		))
		.child(text_field(
			screen,
			En.invoices_legal_name(),
			&form.legal_name,
			Keyboard::Text,
			2,
			|state, text| details_form(state, |form| form.legal_name = text),
		))
		.child(text_area(
			screen,
			En.invoices_address(),
			&form.address,
			3,
			|state, text| details_form(state, |form| form.address = text),
		))
		.child(text_field(
			screen,
			En.invoices_email(),
			&form.email,
			Keyboard::Email,
			4,
			|state, text| details_form(state, |form| form.email = text),
		))
		.child(text_field(
			screen,
			En.invoices_phone(),
			&form.phone,
			Keyboard::Text,
			5,
			|state, text| details_form(state, |form| form.phone = text),
		))
		.child(text_field(
			screen,
			En.invoices_website(),
			&form.website,
			Keyboard::Text,
			6,
			|state, text| details_form(state, |form| form.website = text),
		))
		.child(text_field(
			screen,
			En.invoices_company_number(),
			&form.company_number,
			Keyboard::Text,
			7,
			|state, text| details_form(state, |form| form.company_number = text),
		));

	// VAT.
	body = body
		.child(calm::section_heading(En.invoices_vat_heading()))
		.child(labelled_check(
			screen,
			En.invoices_vat_registered(),
			form.tax_registered,
			|state, value| details_form(state, |form| form.tax_registered = value),
		));
	if form.tax_registered {
		body = body
			.child(text_field(
				screen,
				En.invoices_vat_number(),
				&form.tax_number,
				Keyboard::Text,
				8,
				|state, text| details_form(state, |form| form.tax_number = text),
			))
			.child(vat_choice(
				screen,
				En.invoices_default_vat(),
				form.default_vat,
				|state, vat| details_form(state, |form| form.default_vat = vat),
			));
	}

	// Getting paid.
	body = body
		.child(calm::section_heading(En.invoices_payment_heading()))
		.child(terms_choice(screen, form.terms_days, |state, days| {
			details_form(state, |form| form.terms_days = days)
		}))
		.child(text_area(
			screen,
			En.invoices_payment_details(),
			&form.payment_details,
			9,
			|state, text| details_form(state, |form| form.payment_details = text),
		))
		.child(labelled_check(
			screen,
			En.invoices_reminders_default(),
			form.reminders,
			|state, value| details_form(state, |form| form.reminders = value),
		));

	// Brand.
	let logo = {
		let pick = screen.clone();
		let clear = screen.clone();
		View()
			.class("gap-2")
			.child(Text(En.invoices_logo()).class("text-base font-semibold"))
			.children(profile.logo_url.clone().map(|url| {
				Image(url)
					.aria_label(En.invoices_logo_preview())
					.class("h-16 w-48 self-start object-contain")
			}))
			.child(
				Text(En.invoices_logo_hint())
					.class("text-sm")
					.class(tone_class("text", INK_2)),
			)
			.child(
				View()
					.class("flex-row flex-wrap gap-2")
					.child(
						calm::action(if profile.logo_url.is_some() {
							En.invoices_logo_replace()
						} else {
							En.invoices_logo_choose()
						})
						.enabled(!busy)
						.on_press(move || pick.pick_logo()),
					)
					.children(profile.logo_url.is_some().then(|| {
						calm::action(En.invoices_logo_remove())
							.enabled(!busy)
							.on_press(move || clear.clear_logo())
					})),
			)
	};
	body = body
		.child(calm::section_heading(En.invoices_brand_heading()))
		.child(logo)
		.child(accent_choice(screen, &form.accent))
		.child(text_area(
			screen,
			En.invoices_footer(),
			&form.footer,
			10,
			|state, text| details_form(state, |form| form.footer = text),
		));

	// Numbering.
	let preview = format!(
		"{}{:0width$}",
		form.prefix.trim(),
		form.next_number.trim().parse::<i64>().unwrap_or(0),
		width = profile.profile.number_width.max(1) as usize
	);
	body = body
		.child(calm::section_heading(En.invoices_numbers_heading()))
		.child(text_field(
			screen,
			En.invoices_prefix(),
			&form.prefix,
			Keyboard::Text,
			11,
			|state, text| details_form(state, |form| form.prefix = text),
		))
		.child(text_field(
			screen,
			En.invoices_next_number(),
			&form.next_number,
			Keyboard::Number,
			12,
			|state, text| details_form(state, |form| form.next_number = text),
		))
		.child(
			Text(En.invoices_next_preview(&preview))
				.class("text-sm")
				.class(tone_class("text", INK_2)),
		);

	let save = screen.clone();
	body.children(form.problem.clone().map(Alert)).child(
		SketchPrimary(
			state
				.busy
				.clone()
				.unwrap_or_else(|| En.invoices_save_details().to_owned()),
		)
		.enabled(!busy)
		.on_press(move || save.save_details()),
	)
}

fn vat_choice(
	screen: &Screen,
	label: &str,
	chosen: Vat,
	set: impl Fn(&mut State, Vat) + Clone + Send + Sync + 'static,
) -> Element {
	calm_forms::choice_group(
		label,
		Vat::ALL
			.into_iter()
			.filter(|vat| *vat != Vat::None)
			.map(|vat| {
				let screen = screen.clone();
				let set = set.clone();
				calm_forms::choice(vat_label(vat), vat == chosen)
					.on_press(move || screen.change(|state| set(state, vat)))
			}),
	)
}

fn vat_label(vat: Vat) -> &'static str {
	match vat {
		Vat::Exempt => En.invoices_vat_exempt(),
		Vat::None => En.invoices_vat_none(),
		other => other.label(),
	}
}

fn terms_choice(
	screen: &Screen,
	chosen: i64,
	set: impl Fn(&mut State, i64) + Clone + Send + Sync + 'static,
) -> Element {
	let mut terms: Vec<i64> = TERMS.to_vec();
	if !terms.contains(&chosen) {
		terms.push(chosen);
		terms.sort_unstable();
	}
	calm_forms::choice_group(
		En.invoices_due(),
		terms.into_iter().map(|days| {
			let screen = screen.clone();
			let set = set.clone();
			let label = if days == 0 {
				En.invoices_on_receipt().to_owned()
			} else {
				terms_label(days)
			};
			calm_forms::choice(&label, days == chosen)
				.on_press(move || screen.change(|state| set(state, days)))
		}),
	)
}

fn accent_choice(screen: &Screen, current: &str) -> Element {
	let current = super::draft::accent(current);
	let swatches = INVOICE_ACCENTS.iter().map(|(name, hex)| {
		let screen = screen.clone();
		let chosen = current.as_deref() == Some(*hex);
		let (red, green, blue) = accent_rgb(hex).unwrap_or((0, 0, 0));
		let hex = (*hex).to_owned();
		Pressable(En.invoices_colour_named(name))
			.aria_pressed(chosen)
			.class("size-11 items-center justify-center rounded-2xl")
			.on_press(move || {
				let hex = hex.clone();
				screen.change(|state| details_form(state, |form| form.accent = hex))
			})
			.child(
				View()
					.aria_hidden(true)
					.class("size-8 rounded-2xl border-2")
					.class(tone_class("border", if chosen { BALLPOINT } else { PAPER }))
					.class(tone_class("bg", accent_tone(red, green, blue))),
			)
	});
	let typed = text_field(
		screen,
		En.invoices_colour_code(),
		current.as_deref().unwrap_or_default(),
		Keyboard::Text,
		13,
		|state, text| details_form(state, |form| form.accent = text),
	);
	View()
		.class("gap-2")
		.child(Text(En.invoices_colour()).class("text-base font-semibold"))
		.child(
			View()
				.role(Role::Group)
				.aria_label(En.invoices_colour())
				.class("flex-row flex-wrap gap-1")
				.children(swatches),
		)
		.child(typed)
}

fn draft_form(state: &mut State, set: impl FnOnce(&mut DraftForm)) {
	if let Some(form) = &mut state.draft {
		form.problem = None;
		set(form);
	}
}

fn editor(screen: &Screen, state: &State, form: &DraftForm) -> Element {
	let busy = state.busy.is_some();
	let registered = state
		.profile
		.as_ref()
		.is_some_and(|profile| profile.profile.tax_registered);
	let rounding = state
		.profile
		.as_ref()
		.map(|profile| profile.profile.tax_rounding)
		.unwrap_or_default();
	let mut body = View().class("gap-4");

	// Who it is for.
	body = body.child(calm::section_heading(En.invoices_customer_heading()));
	let saved = state.contacts.iter().map(|contact| {
		let screen = screen.clone();
		let chosen = form.customer.contact_id.is_some() && form.customer.contact_id == contact.id;
		let contact = contact.clone();
		calm_forms::choice(&contact.name, chosen).on_press(move || {
			let contact = contact.clone();
			screen.change(|state| {
				draft_form(state, |form| {
					form.customer = super::draft::CustomerForm::from_contact(&contact)
				})
			})
		})
	});
	let someone_new = {
		let screen = screen.clone();
		calm_forms::choice(
			En.invoices_new_customer(),
			form.customer.contact_id.is_none(),
		)
		.on_press(move || {
			screen.change(|state| draft_form(state, |form| form.customer = Default::default()))
		})
	};
	if !state.contacts.is_empty() {
		body = body.child(calm_forms::radio_group(
			En.invoices_customer_heading(),
			"gap-0",
			saved.chain(std::iter::once(someone_new)),
		));
	}
	if form.customer.contact_id.is_none() {
		body = body
			.child(text_field(
				screen,
				En.invoices_customer_name(),
				&form.customer.name,
				Keyboard::Text,
				21,
				|state, text| draft_form(state, |form| form.customer.name = text),
			))
			.child(text_field(
				screen,
				En.invoices_customer_email(),
				&form.customer.email,
				Keyboard::Email,
				22,
				|state, text| draft_form(state, |form| form.customer.email = text),
			))
			.child(text_area(
				screen,
				En.invoices_customer_address(),
				&form.customer.address,
				23,
				|state, text| draft_form(state, |form| form.customer.address = text),
			));
	} else if !form.customer.email.is_empty() {
		body = body.child(
			Text(En.invoices_customer_email_is(&form.customer.email))
				.class("text-sm")
				.class(tone_class("text", INK_2)),
		);
	}

	// When.
	body = body
		.child(calm::section_heading(En.invoices_dates_heading()))
		.child(calm_forms::date_picker(
			screen.calendar,
			En.invoices_issue_date(),
			form.issue_date,
		))
		.child(terms_choice(screen, form.terms_days, |state, days| {
			draft_form(state, |form| form.terms_days = days)
		}))
		.child(
			Text(En.invoices_due_on(&date_label(form.due_date())))
				.class("text-sm")
				.class(tone_class("text", INK_2)),
		)
		.child(text_field(
			screen,
			En.invoices_reference(),
			&form.reference,
			Keyboard::Text,
			24,
			|state, text| draft_form(state, |form| form.reference = text),
		))
		.child(text_field(
			screen,
			En.invoices_currency(),
			&form.currency_code,
			Keyboard::Text,
			25,
			|state, text| draft_form(state, |form| form.currency_code = text.to_uppercase()),
		));

	// What for.
	body = body.child(calm::section_heading(En.invoices_lines_heading()));
	if registered {
		body = body.child(labelled_check(
			screen,
			En.invoices_prices_include_vat(),
			form.tax_inclusive,
			|state, value| draft_form(state, |form| form.tax_inclusive = value),
		));
	}
	for (index, line) in form.lines.iter().enumerate() {
		body = body.child(line_editor(screen, form, index, line, registered));
	}
	let add = screen.clone();
	let vat = form.lines.last().map_or(Vat::None, |line| line.vat);
	body = body.child(
		calm::action(En.invoices_add_line())
			.enabled(!busy)
			.on_press(move || {
				add.change(|state| draft_form(state, |form| form.lines.push(LineForm::blank(vat))))
			}),
	);

	// The running total.
	if let Some(totals) = form.totals(rounding) {
		let code = form.currency_code.clone();
		body =
			body.child(
				View()
					.class("gap-0")
					.child(calm::data_row(
						En.invoices_subtotal(),
						None,
						&money(totals.subtotal, &code),
					))
					.children(registered.then(|| {
						calm::data_row(En.invoices_vat(), None, &money(totals.tax, &code))
					}))
					.child(calm::data_row(
						En.invoices_total(),
						None,
						&money(totals.total, &code),
					)),
			);
	}

	body = body.child(text_area(
		screen,
		En.invoices_notes(),
		&form.notes,
		26,
		|state, text| draft_form(state, |form| form.notes = text),
	));

	// What the saved draft still needs.
	if let Some(detail) = &state.detail
		&& !detail.missing.is_empty()
	{
		body = body.child(
			View()
				.class("gap-1")
				.child(Text(En.invoices_missing_heading()).class("text-base font-semibold"))
				.children(
					detail
						.missing
						.iter()
						.map(|missing| Text(format!("• {missing}")).class("text-sm")),
				),
		);
	}

	let save = screen.clone();
	let issue = screen.clone();
	let delete = screen.clone();
	body.children(form.problem.clone().map(Alert))
		.child(
			View()
				.class("flex-row flex-wrap gap-3")
				.child(
					View().class("min-w-[12rem] flex-1").child(
						SketchPrimary(En.invoices_save_and_issue())
							.enabled(!busy)
							.on_press(move || issue.save_draft(true)),
					),
				)
				.child(
					View().class("min-w-[12rem] flex-1").child(
						SketchButton(En.invoices_save_draft())
							.enabled(!busy)
							.on_press(move || save.save_draft(false)),
					),
				),
		)
		.children(state.busy.clone().map(calm::status))
		.child(
			calm::action(En.invoices_delete_draft())
				.class("self-start")
				.enabled(!busy)
				.on_press(move || delete.delete_draft()),
		)
}

fn line_editor(
	screen: &Screen,
	form: &DraftForm,
	index: usize,
	line: &LineForm,
	registered: bool,
) -> Element {
	let number = (index + 1).to_string();
	let code = form.currency_code.clone();
	let set = move |state: &mut State, change: &dyn Fn(&mut LineForm)| {
		draft_form(state, |form| {
			if let Some(line) = form.lines.get_mut(index) {
				change(line);
			}
		})
	};
	let description = text_field(
		screen,
		&En.invoices_line_description(&number),
		&line.description,
		Keyboard::Text,
		30 + index as i64,
		move |state, text| set(state, &|line| line.description = text.clone()),
	);
	let quantity = text_field(
		screen,
		&En.invoices_line_quantity(&number),
		&line.quantity,
		Keyboard::Decimal,
		50 + index as i64,
		move |state, text| set(state, &|line| line.quantity = text.clone()),
	);
	let price = text_field(
		screen,
		&En.invoices_line_price(&number, &code),
		&line.price,
		calm_forms::amount_keyboard(&code),
		70 + index as i64,
		move |state, text| set(state, &|line| line.price = text.clone()),
	);
	let remove = screen.clone();
	let mut card = View()
		.role(Role::Group)
		.aria_label(En.invoices_line_group(&number))
		.class("relative gap-2 pb-3")
		.child(calm::row_rule(Rule::Light))
		.child(description)
		.child(
			View()
				.class("flex-row flex-wrap gap-3")
				.child(View().class("min-w-[7rem] flex-1").child(quantity))
				.child(View().class("min-w-[9rem] flex-1").child(price)),
		);
	if registered {
		card = card.child(vat_choice(
			screen,
			&En.invoices_line_vat(&number),
			line.vat,
			move |state, vat| set(state, &|line| line.vat = vat),
		));
	}
	card.children((form.lines.len() > 1).then(|| {
		calm::action(En.invoices_line_remove(&number))
			.class("self-start")
			.on_press(move || {
				remove.change(|state| {
					draft_form(state, |form| {
						if index < form.lines.len() {
							form.lines.remove(index);
						}
					})
				})
			})
	}))
}

fn issued(screen: &Screen, state: &State, detail: &InvoiceDetail) -> Element {
	let invoice = &detail.invoice;
	let code = invoice.currency_code.clone();
	let busy = state.busy.is_some();
	let void = detail.state == InvoiceState::Voided;
	let mut body = View().class("gap-4");

	body = body.child(
		View()
			.class("flex-row flex-wrap items-center gap-3")
			.child(chip(detail.state))
			.child(
				Text(invoice.customer_name.clone().unwrap_or_default())
					.class("text-base font-semibold"),
			),
	);
	body = body.child(
		View()
			.class("gap-0")
			.child(calm::data_row(
				En.invoices_total(),
				None,
				&money(invoice.total_minor, &code),
			))
			.child(calm::data_row(
				En.invoices_amount_due(),
				None,
				&money(detail.amount_due_minor, &code),
			))
			.child(calm::data_row(
				En.invoices_issue_date(),
				None,
				&date_text(&invoice.issue_date),
			))
			.child(calm::data_row(
				En.invoices_due(),
				None,
				&date_text(&invoice.due_date),
			))
			.children(
				invoice
					.reference
					.clone()
					.map(|reference| calm::data_row(En.invoices_reference(), None, &reference)),
			),
	);

	// The lines as printed.
	let decimals = currency_decimals_for_code(&code);
	body = body
		.child(calm::section_heading(En.invoices_lines_heading()))
		.child(
			View()
				.role(Role::List)
				.aria_label(En.invoices_lines_heading())
				.children(detail.lines.iter().map(|line| {
					let detail_text = format!(
						"{} × {}{}",
						quantity_text(line.quantity_thousandths),
						format_minor_units(line.unit_price_minor, decimals),
						match line.tax_kind {
							InvoiceLineTaxKind::Standard if invoice.tax_registered => {
								format!(
									" · {}",
									En.invoices_vat_at(&rate_text(line.tax_rate_basis_points))
								)
							}
							_ => String::new(),
						}
					);
					View().role(Role::ListItem).child(calm::data_row(
						&line.description,
						Some(
							Text(detail_text)
								.class("text-sm")
								.class(tone_class("text", INK_2)),
						),
						&money(line.net_minor, &code),
					))
				})),
		);
	if invoice.tax_registered {
		for row in &detail.tax_summary {
			if row.tax_minor != 0 {
				body = body.child(calm::data_row(
					&En.invoices_vat_at(&rate_text(row.rate_basis_points)),
					None,
					&money(row.tax_minor, &code),
				));
			}
		}
	}
	for note in detail.warnings.iter().chain(&detail.notes) {
		body = body.child(
			Text(note.clone())
				.class("text-sm")
				.class(tone_class("text", INK_2)),
		);
	}

	// What can be done with it.
	let pdf = screen.clone();
	let mut actions = View().class("flex-row flex-wrap gap-3");
	if detail.pdf_url.is_some() {
		actions = actions.child(
			View()
				.class("min-w-[12rem] flex-1")
				.child(SketchButton(En.invoices_open_pdf()).on_press(move || pdf.open_pdf())),
		);
	}
	if !void {
		let send = screen.clone();
		let to = invoice.customer_email.clone().unwrap_or_default();
		actions = actions.child(
			View().class("min-w-[12rem] flex-1").child(
				SketchPrimary(if invoice.first_sent_at.is_some() {
					En.invoices_send_again()
				} else {
					En.invoices_send()
				})
				.enabled(!busy)
				.on_press(move || {
					send.open_panel(Panel::Send {
						to: to.clone(),
						message: String::new(),
					})
				}),
			),
		);
	}
	body = body.child(actions);
	body = body.child(panel(screen, state, detail));

	if !void && detail.amount_due_minor > 0 {
		let mark = screen.clone();
		let pay = screen.clone();
		let due = format_minor_units(detail.amount_due_minor, decimals);
		let today = screen.today();
		body = body.child(
			View()
				.class("flex-row flex-wrap gap-2")
				.children(invoice.first_sent_at.is_none().then(|| {
					calm::action(En.invoices_mark_sent())
						.enabled(!busy)
						.on_press(move || mark.mark_sent())
				}))
				.child(
					calm::action(En.invoices_record_payment())
						.enabled(!busy)
						.on_press(move || {
							pay.open_panel(Panel::Payment {
								amount: due.clone(),
								paid_on: today,
								note: String::new(),
							})
						}),
				),
		);
		let remind = screen.clone();
		body = body.child(check_row(
			En.invoices_reminders(),
			invoice.reminders_enabled,
			move |value| remind.set_reminders(value),
		));
	}

	// Payments.
	if !detail.payments.is_empty() {
		body = body.child(calm::section_heading(En.invoices_payments_heading()));
		for payment in &detail.payments {
			let remove = screen.clone();
			let id = payment.id.clone().unwrap_or_default();
			let paid = money(payment.amount_minor, &code);
			let on = date_text(&payment.paid_on);
			body = body.child(
				View()
					.class("flex-row flex-wrap items-center gap-2")
					.child(View().class("min-w-0 flex-1").child(calm::data_row(
						&on,
						payment.note.clone().map(|note| Text(note).class("text-sm")),
						&paid,
					)))
					.children((!void).then(|| {
						calm::action(En.invoices_remove_payment(&paid, &on))
							.enabled(!busy)
							.on_press(move || remove.remove_payment(id.clone()))
					})),
			);
		}
	}

	// History.
	if !detail.deliveries.is_empty() {
		body = body
			.child(calm::section_heading(En.invoices_history_heading()))
			.children(detail.deliveries.iter().map(|delivery| {
				let on = date_text(&delivery.created_at);
				let to = delivery.to_email.clone().unwrap_or_default();
				let text = match (delivery.kind, delivery.succeeded) {
					(InvoiceDeliveryKind::MarkedSent, _) => En.invoices_history_marked(&on),
					(InvoiceDeliveryKind::Reminder, true) => En.invoices_history_reminder(&to, &on),
					(InvoiceDeliveryKind::Invoice, true) => En.invoices_history_emailed(&to, &on),
					(_, false) => En.invoices_history_failed(&to, &on),
				};
				Text(text).class("text-sm")
			}));
	}

	if void {
		body = body.child(
			Text(match &invoice.void_reason {
				Some(reason) => En.invoices_voided_because(reason),
				None => En.invoices_voided().to_owned(),
			})
			.class("text-sm"),
		);
	} else if detail.payments.is_empty() {
		let open = screen.clone();
		body = body.child(
			calm::action(En.invoices_void())
				.class("self-start")
				.enabled(!busy)
				.on_press(move || {
					open.open_panel(Panel::Void {
						reason: String::new(),
					})
				}),
		);
	}
	body.children(state.busy.clone().map(calm::status))
}

fn panel(screen: &Screen, state: &State, detail: &InvoiceDetail) -> Element {
	let busy = state.busy.is_some();
	let cancel = {
		let screen = screen.clone();
		move || {
			calm::action(En.invoices_cancel()).on_press({
				let screen = screen.clone();
				move || screen.open_panel(Panel::None)
			})
		}
	};
	match &state.panel {
		Panel::None => View(),
		Panel::Send { to, message } => {
			let send = screen.clone();
			View()
				.role(Role::Group)
				.aria_label(En.invoices_send())
				.class("gap-3")
				.child(text_field(
					screen,
					En.invoices_send_to(),
					to,
					Keyboard::Email,
					81,
					|state, text| {
						if let Panel::Send { to, .. } = &mut state.panel {
							*to = text;
						}
					},
				))
				.child(text_area(
					screen,
					En.invoices_send_message(),
					message,
					82,
					|state, text| {
						if let Panel::Send { message, .. } = &mut state.panel {
							*message = text;
						}
					},
				))
				.child(
					Text(En.invoices_send_explained(
						&detail.invoice.number.clone().unwrap_or_default(),
					))
					.class("text-sm")
					.class(tone_class("text", INK_2)),
				)
				.child(
					View()
						.class("flex-row flex-wrap gap-3")
						.child(
							View().class("min-w-[12rem] flex-1").child(
								SketchPrimary(En.invoices_send_now())
									.enabled(!busy)
									.on_press(move || send.send()),
							),
						)
						.child(cancel()),
				)
		}
		Panel::Payment {
			amount,
			paid_on,
			note,
		} => {
			let save = screen.clone();
			let code = detail.invoice.currency_code.clone();
			View()
				.role(Role::Group)
				.aria_label(En.invoices_record_payment())
				.class("gap-3")
				.child(text_field(
					screen,
					&En.invoices_payment_amount_label(&code),
					amount,
					calm_forms::amount_keyboard(&code),
					83,
					|state, text| {
						if let Panel::Payment { amount, .. } = &mut state.panel {
							*amount = text;
						}
					},
				))
				.child(calm_forms::date_picker(
					screen.paid_calendar,
					En.invoices_paid_on(),
					*paid_on,
				))
				.child(text_field(
					screen,
					En.invoices_payment_note(),
					note,
					Keyboard::Text,
					84,
					|state, text| {
						if let Panel::Payment { note, .. } = &mut state.panel {
							*note = text;
						}
					},
				))
				.child(
					View()
						.class("flex-row flex-wrap gap-3")
						.child(
							View().class("min-w-[12rem] flex-1").child(
								SketchPrimary(En.invoices_save_payment())
									.enabled(!busy)
									.on_press(move || save.record_payment()),
							),
						)
						.child(cancel()),
				)
		}
		Panel::Void { reason } => {
			let void = screen.clone();
			View()
				.role(Role::Group)
				.aria_label(En.invoices_void())
				.class("gap-3")
				.child(Text(En.invoices_void_explained()).class("text-sm"))
				.child(text_field(
					screen,
					En.invoices_void_reason(),
					reason,
					Keyboard::Text,
					85,
					|state, text| {
						if let Panel::Void { reason } = &mut state.panel {
							*reason = text;
						}
					},
				))
				.child(
					View()
						.class("flex-row flex-wrap gap-3")
						.child(
							View().class("min-w-[12rem] flex-1").child(
								SketchPrimary(En.invoices_void_now())
									.enabled(!busy)
									.on_press(move || void.void()),
							),
						)
						.child(cancel()),
				)
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_status_chip_reads_in_light_and_dark() {
		for state in [
			InvoiceState::Draft,
			InvoiceState::AwaitingPayment,
			InvoiceState::Sent,
			InvoiceState::PartiallyPaid,
			InvoiceState::Paid,
			InvoiceState::Overdue,
			InvoiceState::Voided,
		] {
			let (_, fill, ink) = chip_tones(state);
			for (mode, words, ground) in [
				("light", ink.light, fill.light),
				("dark", ink.dark, fill.dark),
			] {
				let contrast = words.contrast(ground);
				assert!(
					contrast >= 4.5,
					"{state:?} chip in {mode} is {contrast:.2}:1"
				);
			}
		}
	}
}
