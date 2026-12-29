//! What the invoice screens draw.

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use crate::remember_keyed;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_units;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::sketch::NumberLook;
use openbudget_money::Sign;
use crate::components::calm::Unavailable;
use openbudget_api::invoice::InvoiceDeliveryKind;
use openbudget_api::invoice::InvoiceDetail;
use openbudget_api::invoice::InvoiceLineTaxKind;
use openbudget_api::invoice::InvoiceListItem;
use openbudget_api::invoice::InvoiceState;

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
use crate::theme::GUTTER;
use crate::theme::INK_2;
use crate::theme::INVOICE_ACCENTS;
use crate::theme::PAPER;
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

	let newer = live::observe(
		&route.entity_id,
		&key,
		Area::Books,
		route.view.is_some()
			|| route.invoice.is_some()
			|| state.busy.is_some()
			|| matches!(state.load, Load::Pending),
	);
	if newer == LiveUpdate::Refresh {
		screen.refresh();
	}
	let back = back(&screen);
	let access = crate::services::books::access(&route.entity_id);
	let body = match state.load {
		Load::Pending => calm::status(En.invoices_loading()),
		Load::Failed if access.is_err() && route.invoice.is_some() => {
			calm::status(access.unwrap_err())
		}
		Load::Failed => {
			let retry = screen.clone();
			calm::error_retry(En.invoices_load_failed(), move || retry.load())
		}
		Load::Missing => calm::empty(En.invoices_missing(), None),
		Load::Ready
			if access.is_err()
				&& (route.view.is_some() || route.invoice.as_deref() == Some("new")) =>
		{
			calm::status(access.unwrap_err())
		}
		Load::Ready => match (&route.view, &route.invoice) {
			(Some(view), _) if view == "details" => details(&screen, &state),
			(_, Some(_)) => match (&state.draft, &state.detail) {
				(Some(form), _) if access.is_ok() && state.profile.is_some() => {
					editor(&screen, &state, form)
				}
				(Some(_), Some(detail)) => issued(&screen, &state, detail, false),
				(Some(_), None) => calm::status(En.books_profile_failed()),
				(None, Some(detail)) => issued(&screen, &state, detail, access.is_ok()),
				(None, None) => calm::empty(En.invoices_missing(), None),
			},
			_ => list(&screen, &state, access.is_ok()),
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
	let on_list = route.invoice.is_none() && route.view.is_none();
	let saved = state.profile.as_ref().is_some_and(|profile| profile.saved);
	let wide = navigation::table_width();
	let show_actions = access.is_ok() && on_list && state.load == Load::Ready && saved;
	let new_button = || {
		let new = screen.clone();
		SketchPrimary(En.invoices_new())
			.class("w-auto! shrink-0 px-4")
			.on_press(move || new.go(Some("new".into()), None))
	};
	let details_button = || {
		let details = screen.clone();
		crate::components::ledger_layout::quiet_action(
			En.invoices_details_button(),
			crate::components::ledger_icons::Icon::Settings,
		)
		.on_press(move || details.go(None, Some("details")))
	};
	let title_block = if wide {
		View()
			.class("w-full flex-row flex-wrap items-start justify-between gap-x-6 gap-y-3")
			.child(calm::title_in(&title, crate::theme::INDIGO))
			.children(show_actions.then(|| {
				View()
					.class("flex-row flex-wrap items-center justify-end gap-3 pr-1")
					.child(details_button())
					.child(new_button())
			}))
	} else {
		View()
			.class("w-full gap-1.5")
			.child(
				View()
					.class("w-full flex-row items-center justify-between gap-2 pr-1")
					.child(calm::title_in(&title, crate::theme::INDIGO))
					.children(show_actions.then(new_button)),
			)
			.children(show_actions.then(|| details_button().class("self-start")))
	};
	let max_width = if on_list {
		"max-w-[70rem]"
	} else {
		"max-w-[46rem]"
	};
	View()
		.class("relative h-full w-full shrink-0")
		.child(
			ScrollView().class("h-full w-full shrink-0").child(
				calm::column(max_width)
					.class(GUTTER)
					.class("gap-4 min-[600px]:gap-5 pb-10")
					.child(
						View()
							.class("w-full gap-2")
							.child(if on_list {
								back.class("self-start min-[900px]:hidden")
							} else {
								back.class("self-start")
							})
							.child(title_block),
					)
					.children(state.notice.clone().map(calm::status))
					.children(newer.notice())
					.child(body)
					.children(state.failure.clone()
						.filter(|_| matches!(state.panel, Panel::None) && !state.editing_contact && !state.archiving_contact)
						.map(Alert)),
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

/// A chip's outline, fill, icon pen, label ink and non-colour icon for each state.
/// All states share one cohesive tinted wash + semantic border family across light and dark.
fn chip_tones(
	state: InvoiceState,
) -> (
	Tone,
	Tone,
	Tone,
	Tone,
	Option<crate::components::ledger_icons::Icon>,
) {
	use crate::components::ledger_icons::Icon;
	match state {
		InvoiceState::Draft => (
			crate::theme::SUN.pen,
			crate::theme::SUN.wash,
			crate::theme::SUN.pen,
			crate::theme::INK,
			Some(Icon::Pen),
		),
		InvoiceState::AwaitingPayment | InvoiceState::Sent => (
			crate::theme::INDIGO.pen,
			crate::theme::INDIGO.wash,
			crate::theme::INDIGO.pen,
			crate::theme::INK,
			Some(Icon::Circle),
		),
		InvoiceState::PartiallyPaid => (
			crate::theme::ORANGE.pen,
			crate::theme::ORANGE.wash,
			crate::theme::ORANGE.pen,
			crate::theme::INK,
			Some(Icon::Up),
		),
		InvoiceState::Paid => (
			crate::theme::MINT.pen,
			crate::theme::MINT.wash,
			crate::theme::MINT.pen,
			crate::theme::INK,
			Some(Icon::Check),
		),
		InvoiceState::Overdue => (
			crate::theme::CORAL.pen,
			crate::theme::CORAL.wash,
			crate::theme::CORAL.pen,
			crate::theme::INK,
			Some(Icon::Alert),
		),
		InvoiceState::Voided => (CONTROL, crate::theme::MIST_2, INK_2, INK_2, Some(Icon::Close)),
	}
}

fn chip(state: InvoiceState) -> Element {
	let (border, fill, icon_pen, ink, icon) = chip_tones(state);
	View()
		.class("shrink-0 flex-row items-center gap-1.5 rounded-md border px-2 py-0.5")
		.class(tone_class("border", border))
		.class(tone_class("bg", fill))
		.children(icon.map(|icon| icon.draw("size-3.5 shrink-0", icon_pen)))
		.child(
			Text(state_label(state))
				.class("text-[0.8125rem] font-semibold")
				.class(tone_class("text", ink)),
		)
}

/// A made-up invoice in this budget's name and currency, drawn as paper, so
/// the empty screen shows what setting up leads to.
fn sample_invoice(
	screen: &Screen,
	profile: Option<&openbudget_api::invoice::InvoiceProfile>,
) -> Element {
	let entity = screen.session.budget_entity(&screen.route.entity_id);
	let code = entity
		.as_ref()
		.map(|entity| entity.base_currency_code.clone())
		.filter(|code| !code.is_empty())
		.unwrap_or_else(|| "GBP".to_owned());
	let name = profile
		.map(|profile| profile.trading_name.clone())
		.filter(|name| !name.trim().is_empty())
		.or_else(|| entity.map(|entity| entity.name))
		.unwrap_or_default();
	let scale = 10_i64.pow(u32::from(currency_decimals_for_code(&code)));
	let lines = [("Design work", 3, 150 * scale), ("Printing", 1, 85 * scale)];
	let total: i64 = lines.iter().map(|(_, count, each)| count * each).sum();
	let line = |words: String, figure: String, strong: bool| {
		View()
			.class("relative w-full flex-row items-center justify-between gap-3 py-2")
			.child(calm::row_rule(Rule::Light))
			.child(
				Text(words)
					.class("min-w-0 flex-1 text-sm")
					.class(if strong { "font-bold" } else { "" }),
			)
			.child(
				Text(figure)
					.class(crate::theme::FIGURES)
					.class(if strong { "text-lg font-bold" } else { "text-sm" }),
			)
	};
	View()
		.aria_hidden(true)
		.test_id("invoice-sample")
		.class("w-full gap-2")
		.child(
			Text(En.invoices_sample_caption())
				.class("text-sm font-semibold")
				.class(crate::theme::TEXT_INK_2),
		)
		// The card's own wash, not a paper fill over it, so its drawn edge
		// shows on every side.
		.child(crate::components::sketch::sticker(
			crate::theme::INDIGO,
			57,
			View()
				.class("w-full gap-1 p-5")
				.child(
					View()
						.class("w-full flex-row items-start justify-between gap-3 pb-3")
						.child(
							View()
								.class("min-w-0 flex-1 gap-0.5")
								.child(Text(name).class(crate::theme::DISPLAY).class("text-xl"))
								.child(
									Text(En.invoices_sample_to())
										.class("text-sm")
										.class(crate::theme::TEXT_INK_2),
								),
						)
						.child(
							Text("INV-0001")
								.class("rounded-md px-2 py-0.5 text-[0.8125rem] font-bold")
								.class(tone_class("bg", crate::theme::INDIGO.wash))
								.class(tone_class("text", crate::theme::INDIGO.pen)),
						),
				)
				.children(lines.iter().map(|(words, count, each)| {
					line(
						format!("{words} · {count} × {}", money(*each, &code)),
						money(count * each, &code),
						false,
					)
				}))
				.child(line(En.invoices_sample_total().to_owned(), money(total, &code), true)),
		))
}

fn money(minor: i64, code: &str) -> String {
	format_minor_for_code(minor, code)
}

fn date_text(timestamp: &str) -> String {
	civil(timestamp).map(date_label).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ListFilter {
	#[default]
	All,
	Overdue,
	Awaiting,
	Draft,
	Paid,
}

impl ListFilter {
	const ALL: [Self; 5] = [Self::All, Self::Overdue, Self::Awaiting, Self::Draft, Self::Paid];

	fn label(self) -> &'static str {
		match self {
			Self::All => "All",
			Self::Overdue => "Overdue",
			Self::Awaiting => "Sent",
			Self::Draft => "Draft",
			Self::Paid => "Paid",
		}
	}

	fn matches(self, state: InvoiceState) -> bool {
		match self {
			Self::All => true,
			Self::Overdue => state == InvoiceState::Overdue,
			Self::Awaiting => matches!(
				state,
				InvoiceState::AwaitingPayment | InvoiceState::Sent | InvoiceState::PartiallyPaid
			),
			Self::Draft => state == InvoiceState::Draft,
			Self::Paid => state == InvoiceState::Paid,
		}
	}
}

fn kpi_card(
	hue: crate::theme::Hue,
	seed: i64,
	label: String,
	figure: String,
	note: String,
	alert: bool,
) -> Element {
	let face = View()
		.class("gap-1 px-3 py-2.5 min-[600px]:px-4 min-[600px]:py-3.5")
		.child(
			View()
				.class("flex-row items-center gap-1.5")
				.children(alert.then(|| {
					crate::components::ledger_icons::Icon::Alert.draw("size-4 shrink-0", hue.pen)
				}))
				.child(
					Text(label.to_uppercase())
						.class("text-[0.8125rem] font-bold tracking-wider")
						.class(tone_class("text", hue.pen)),
				),
		)
		.child(
			Text(figure)
				.class(FIGURES)
				.class("text-xl min-[600px]:text-2xl")
				.class(crate::theme::LARGE_LEADING),
		)
		.child(
			Text(note)
				.class("text-[0.8125rem]")
				.class(crate::theme::TEXT_INK_2),
		);
	crate::components::sketch::tall_sticker(hue, seed, face)
}

fn list(screen: &Screen, state: &State, write: bool) -> Element {
	let saved = state.profile.as_ref().is_some_and(|profile| profile.saved);
	let mut body = View().class("w-full gap-4 min-[600px]:gap-5");
	if !saved && write && state.profile.is_some() {
		let open = screen.clone();
		use crate::components::ledger_icons::Icon;
		let steps: [crate::components::calm::Preview; 3] = [
			(Icon::Books, "1. Your business", "Name, address, logo and how customers pay"),
			(Icon::Pen, "2. A customer", "Who the invoice is for, saved for next time"),
			(Icon::Invoice, "3. Send it", "A PDF by email, with a reminder when it is due"),
		];
		let wide = navigation::table_width();
		let hero = calm::empty_hero(
			Icon::Invoice,
			crate::theme::INDIGO,
			En.invoices_first_headline(),
			En.invoices_set_up_sentence(),
			Some(
				SketchPrimary(En.invoices_set_up())
					.class("w-full min-[600px]:w-auto")
					.on_press(move || open.go(None, Some("details"))),
			),
			if wide { &[] } else { &steps },
		);
		if !wide {
			return body.child(hero);
		}
		// A wide screen shows what an invoice will look like beside the
		// first step, and the three steps across the whole width under both.
		let profile = state.profile.as_ref().map(|view| &view.profile);
		return body
			.child(
				View()
					.class("w-full flex-row items-start gap-8")
					.child(View().class("min-w-0 flex-[3]").child(hero))
					.child(View().class("min-w-0 flex-[2]").child(sample_invoice(screen, profile))),
			)
			.child(calm::previews(crate::theme::INDIGO, &steps));
	}
	let Some(list) = &state.list else {
		return body;
	};
	let filter = remember_keyed(&(&screen.route.entity_id, "invoice-filter"), ListFilter::default);
	let active_filter = filter.get();
	let wide = navigation::table_width();

	let owed_totals: Vec<_> = list
		.totals
		.iter()
		.filter(|total| {
			total.outstanding_minor != 0 || total.overdue_minor != 0 || total.draft_minor != 0
		})
		.collect();
	if !owed_totals.is_empty() {
		let mut cards = Vec::new();
		for (idx, total) in owed_totals.iter().enumerate() {
			let code = total.currency_code.as_str();
			let seed = 113 + idx as i64 * 17;
			let owed_note = if total.overdue_minor > 0 {
				format!("Includes {} overdue", money(total.overdue_minor, code))
			} else {
				"Awaiting payment".to_owned()
			};
			cards.push(kpi_card(
				crate::theme::INDIGO,
				seed,
				En.invoices_owed_in(code),
				money(total.outstanding_minor, code),
				owed_note,
				false,
			));
			if total.overdue_minor > 0 {
				cards.push(kpi_card(
					crate::theme::CORAL,
					seed + 3,
					En.invoices_overdue_total().to_owned(),
					money(total.overdue_minor, code),
					"Past due date".to_owned(),
					true,
				));
			}
			if total.draft_minor > 0 {
				cards.push(kpi_card(
					crate::theme::SUN,
					seed + 5,
					En.invoices_state_draft().to_owned(),
					money(total.draft_minor, code),
					"Ready to send".to_owned(),
					false,
				));
			}
			let paid_minor: i64 = list
				.items
				.iter()
				.filter(|item| item.state == InvoiceState::Paid && item.currency_code == code)
				.map(|item| item.total_minor)
				.sum();
			if paid_minor > 0 {
				cards.push(kpi_card(
					crate::theme::MINT,
					seed + 7,
					En.invoices_state_paid().to_owned(),
					money(paid_minor, code),
					"Settled invoices".to_owned(),
					false,
				));
			}
		}
		let grid = if wide {
			View()
				.class("w-full flex-row items-stretch gap-3.5")
				.children(
					cards
						.into_iter()
						.map(|card| View().class("relative min-w-0 flex-1").child(card)),
				)
		} else {
			let mut rows = View().class("w-full gap-3");
			let mut iter = cards.into_iter();
			while let Some(first) = iter.next() {
				let mut pair = View()
					.class("w-full flex-row items-stretch gap-3")
					.child(View().class("relative min-w-0 flex-1").child(first));
				if let Some(second) = iter.next() {
					pair = pair.child(View().class("relative min-w-0 flex-1").child(second));
				}
				rows = rows.child(pair);
			}
			rows
		};
		body = body.child(grid);
	}
	if list.items.is_empty() {
		return body.child(calm::empty_card(
			crate::components::ledger_icons::Icon::Invoice,
			crate::theme::INDIGO,
			En.invoices_empty(),
			None,
		));
	}
	let filter_bar = View()
		.role(Role::Group)
		.aria_label("Filter invoices")
		.class("w-full min-[600px]:w-auto min-w-0 flex-row flex-wrap items-center gap-2")
		.children(ListFilter::ALL.into_iter().filter_map(|choice| {
			let count = list
				.items
				.iter()
				.filter(|item| choice.matches(item.state))
				.count();
			if choice != ListFilter::All && count == 0 {
				return None;
			}
			let label = format!("{} · {count}", choice.label());
			Some(
				crate::components::ledger_layout::chip(
					&label,
					format!("{}, {count}", choice.label()),
					choice == active_filter,
					None,
				)
				.on_press(move || filter.set(choice)),
			)
		}));
	let visible: Vec<_> = list
		.items
		.iter()
		.filter(|item| active_filter.matches(item.state))
		.collect();
	let header = wide.then(|| {
		View()
			.role(Role::Row)
			.aria_hidden(true)
			.class("relative min-h-9 flex-row items-center gap-4 rounded-md px-3")
			.class(crate::theme::BG_MIST)
			.child(crate::components::ledger_layout::column(
				"Customer",
				"min-w-0 flex-1",
				false,
			))
			.child(crate::components::ledger_layout::column(
				"Invoice",
				"w-28 shrink-0",
				false,
			))
			.child(crate::components::ledger_layout::column(
				"Due",
				"w-32 shrink-0",
				false,
			))
			.child(crate::components::ledger_layout::column(
				"Status",
				"w-32 shrink-0",
				false,
			))
			.child(crate::components::ledger_layout::column(
				"Amount",
				"w-28 shrink-0",
				true,
			))
			.child(View().class("w-5 shrink-0"))
	});
	body.child(
		View()
			.class("w-full gap-3")
			.child(
				View()
					.class("flex-row flex-wrap items-center justify-between gap-3")
					.child(calm::section_heading(En.invoices_all_heading()))
					.child(filter_bar),
			)
			.child(
				View()
					.class("w-full")
					.children(header)
					.child(
						View()
							.role(Role::List)
							.aria_label(En.invoices_title())
							.children(visible.into_iter().map(|item| row(screen, item, wide))),
					),
			),
	)
}

fn row(screen: &Screen, item: &InvoiceListItem, wide: bool) -> Element {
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
	if wide {
		return View().role(Role::ListItem).child(
			Pressable(label)
				.class("relative min-h-13 flex-row items-center gap-4 px-3 py-2.5")
				.class(crate::theme::HOVER_BG_MIST)
				.on_press(move || open.go(Some(id.clone()), None))
				.child(calm::row_rule(Rule::Light))
				.child(
					Text(customer)
						.aria_hidden(true)
						.class("min-w-0 flex-1 truncate text-base font-semibold"),
				)
				.child(
					Text(number)
						.aria_hidden(true)
						.class(FIGURES)
						.class("w-28 shrink-0 text-sm")
						.class(crate::theme::TEXT_INK_2),
				)
				.child(
					Text(due)
						.aria_hidden(true)
						.class("w-32 shrink-0 text-sm")
						.class(if item.state == InvoiceState::Overdue {
							"font-semibold"
						} else {
							""
						})
						.class(if item.state == InvoiceState::Overdue {
							crate::theme::TEXT_OVERSPENT_PEN
						} else {
							crate::theme::TEXT_INK_2
						}),
				)
				.child(
					View()
						.aria_hidden(true)
						.class("w-32 shrink-0 items-start")
						.child(chip(item.state)),
				)
				.child(
					Text(total)
						.aria_hidden(true)
						.class(FIGURES)
						.class("w-28 shrink-0 pr-1 text-end text-base"),
				)
				.child(calm::chevron()),
		);
	}
	// Phone: clean two-line stacked row so customer names and due dates never crush.
	View().role(Role::ListItem).child(
		Pressable(label)
			.class("relative min-h-16 gap-1.5 py-3")
			.class(crate::theme::HOVER_BG_MIST)
			.on_press(move || open.go(Some(id.clone()), None))
			.child(calm::row_rule(Rule::Light))
			.child(
				View()
					.aria_hidden(true)
					.class("flex-row items-center gap-2")
					.child(
						Text(customer)
							.class("min-w-0 flex-1 truncate text-base font-semibold"),
					)
					.child(Text(total).class(FIGURES).class("shrink-0 text-base"))
					.child(calm::chevron()),
			)
			.child(
				View()
					.aria_hidden(true)
					.class("flex-row flex-wrap items-center justify-between gap-2 pr-6")
					.child(
						Text(format!("{number} · {}", En.invoices_due_on(&due)))
							.class("text-[0.8125rem]")
							.class(if item.state == InvoiceState::Overdue {
								"font-semibold"
							} else {
								""
							})
							.class(if item.state == InvoiceState::Overdue {
								crate::theme::TEXT_OVERSPENT_PEN
							} else {
								crate::theme::TEXT_INK_2
							}),
					)
					.child(chip(item.state)),
			),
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

/// A field for a number of `kind`.
fn number_input(
	screen: &Screen,
	label: &str,
	value: &str,
	kind: Kind,
	seed: i64,
	set: impl Fn(&mut State, String) + Send + Sync + 'static,
) -> Element {
	number_field(screen, value, kind, seed, set)
		.field(label, NumberLook::plain(seed), value, "", None, None)
}

fn number_field(
	screen: &Screen,
	value: &str,
	kind: Kind,
	seed: i64,
	set: impl Fn(&mut State, String) + Send + Sync + 'static,
) -> NumberField {
	let screen = screen.clone();
	NumberField::of(&("invoice", seed), kind, value, move |text| {
		screen.change(|state| set(state, text));
	})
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
					.class("h-16 w-48 self-start")
			}))
			.child(
				Text(En.invoices_logo_hint())
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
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
		.children(state.logo_failure.clone().map(Alert))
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
				.class(crate::theme::TEXT_INK_2),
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
	if !state.contacts.is_empty() && !state.editing_contact && !state.archiving_contact {
		body = body.child(calm_forms::radio_group(
			En.invoices_customer_heading(),
			"gap-0",
			saved.chain(std::iter::once(someone_new)),
		));
	}
	if form.customer.contact_id.is_none() || state.editing_contact {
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
				.class(crate::theme::TEXT_INK_2),
		);
	}

	if let Some(contact) = state
		.contacts
		.iter()
		.find(|c| c.id.is_some() && c.id == form.customer.contact_id)
	{
		let edit = screen.clone();
		let archive = screen.clone();
		if state.editing_contact || state.archiving_contact {
			let cancel = screen.clone();
			let previous = contact.clone();
			let removing = state.archiving_contact;
			return body
				.children(removing.then(|| Text(En.books_contact_remove())))
				.children(state.failure.clone().map(Alert))
				.child(
					SketchPrimary(if removing {
						En.books_contact_confirm()
					} else {
						En.books_contact_update()
					})
					.enabled(!busy)
					.on_press(move || edit.change_contact(removing)),
				)
				.child(
					SketchButton(En.invoices_cancel())
						.enabled(!busy)
						.on_press(move || {
							cancel.change(|s| {
								s.archiving_contact = false;
								s.editing_contact = false;
								s.failure = None;
								draft_form(s, |d| {
									d.customer = super::draft::CustomerForm::from_contact(&previous)
								});
							})
						}),
				);
		}
		body = body.child(
			View()
				.class("flex-row flex-wrap gap-2")
				.child(
					calm::action(En.books_contact_edit())
						.enabled(!busy)
						.on_press(move || edit.change(|s| s.editing_contact = true)),
				)
				.child(
					calm::action(En.books_contact_archive())
						.enabled(!busy)
						.on_press(move || archive.change(|s| s.archiving_contact = true)),
				),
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
				.class(crate::theme::TEXT_INK_2),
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
	let seed = 50 + index as i64;
	let (quantity, quantity_pad) = number_field(
		screen,
		&line.quantity,
		Kind::number(3, Sign::Unsigned, ""),
		seed,
		move |state, text| set(state, &|line| line.quantity = text.clone()),
	)
	.paired(
		&En.invoices_line_quantity(&number),
		NumberLook::plain(seed),
		&line.quantity,
		"",
	);
	let seed = 70 + index as i64;
	let (price, price_pad) = number_field(
		screen,
		&line.price,
		Kind::money(&code, Sign::Unsigned),
		seed,
		move |state, text| set(state, &|line| line.price = text.clone()),
	)
	.paired(
		&En.invoices_line_price(&number, &code),
		NumberLook::plain(seed),
		&line.price,
		"",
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
		)
		.children(quantity_pad)
		.children(price_pad);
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

fn issued(screen: &Screen, state: &State, detail: &InvoiceDetail, write: bool) -> Element {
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
						// Through the shared formatter, so the price is masked
						// with every other figure while amounts are hidden.
						openbudget_money::format_minor_for_code(line.unit_price_minor, &code),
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
								.class(crate::theme::TEXT_INK_2),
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
				.class(crate::theme::TEXT_INK_2),
		);
	}

	// What can be done with it.
	let pdf = screen.clone();
	let mut actions = View().class("flex-row flex-wrap gap-3");
	if detail.pdf_url.is_some() {
		actions = actions.child(
			View()
				.class("min-w-[12rem] flex-1")
				.child(
					SketchButton(En.invoices_open_pdf())
						.unavailable(crate::services::display::originals_withheld())
						.on_press(move || pdf.open_pdf()),
				),
		);
	}
	if write && !void {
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
	if write {
		body = body.child(panel(screen, state, detail))
			.children(state.failure.clone().filter(|_| !matches!(state.panel, Panel::None)).map(Alert));
	}

	if write && !void && detail.amount_due_minor > 0 {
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
					.children((write && !void).then(|| {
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
	} else if write && detail.payments.is_empty() && !matches!(state.panel, Panel::Void { .. }) {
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
					.class(crate::theme::TEXT_INK_2),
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
				.child(number_input(
					screen,
					&En.invoices_payment_amount_label(&code),
					amount,
					Kind::money(&code, Sign::Unsigned),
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
			let (_, fill, icon_pen, ink, _) = chip_tones(state);
			for (mode, words, icon, ground) in [
				("light", ink.light, icon_pen.light, fill.light),
				("dark", ink.dark, icon_pen.dark, fill.dark),
			] {
				let contrast = words.contrast(ground);
				assert!(
					contrast >= 4.5,
					"{state:?} chip text in {mode} is {contrast:.2}:1"
				);
				let icon_contrast = icon.contrast(ground);
				assert!(
					icon_contrast >= 3.0,
					"{state:?} chip icon in {mode} is {icon_contrast:.2}:1"
				);
			}
		}
	}
}
