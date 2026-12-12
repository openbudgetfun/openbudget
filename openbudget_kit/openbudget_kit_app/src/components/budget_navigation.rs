//! Shared destinations for budget screens.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::EntityKind;

use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::components::sketch::HandButton;
use crate::routes::More;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::session;
use crate::services::tasks;
use crate::theme::OPENBUDGET;

pub(crate) fn books_available(entity: &Entity) -> bool {
	entity.kind != EntityKind::Individual
		&& entity.accounting_mode == "ledger"
		&& entity.archived_at.is_none()
}

pub(crate) fn receipt_inbox_available(entity: &Entity) -> bool {
	entity.kind == EntityKind::Individual && entity.archived_at.is_none()
}

pub(crate) fn destination(
	navigation: &Navigation,
	label: impl Into<String>,
	route: impl Into<Route>,
	primary: bool,
) -> Element {
	let nav = navigation.clone();
	let route = route.into();

	let control = HandButton::builder()
		.label(label.into())
		.theme(OPENBUDGET)
		.variant(if primary {
			ButtonVariant::Primary
		} else {
			ButtonVariant::Secondary
		})
		.class(format!("{} min-h-11", crate::theme::BODY))
		.on_press(move || nav.navigate(route.clone()))
		.build();
	if primary {
		control.test_id("primary-action")
	} else {
		control
	}
}

pub(crate) fn sign_out(navigation: &Navigation, session: session::Session) -> Element {
	on_sign_out(calm::action("Sign out"), navigation, session)
}

pub(crate) fn on_sign_out(
	control: Element,
	navigation: &Navigation,
	session: session::Session,
) -> Element {
	let nav = navigation.clone();

	control.on_press(move || {
		let nav = nav.clone();
		let session = session.clone();
		tasks::spawn(async move {
			session.logout_to_login(nav).await;
		});
	})
}

/// More's shortcuts keep their captions across layouts. The extra phone
/// links and the import action stay compact, even in a wide window.
pub(crate) fn navigation_row(
	navigation: &Navigation,
	label: impl Into<String>,
	route: impl Into<Route>,
	description: Option<&str>,
) -> Element {
	let card = description.is_some() && crate::navigation::table_width();
	let label = label.into();
	let route = route.into();
	// A screen that has a section colour shows it here too, on a small
	// tile with its icon, so a place looks the same wherever it is offered.
	let mark = match &route {
		Route::Recurring(_) => Some((Icon::Recurring, crate::theme::SUN)),
		Route::Assistant(_) => Some((Icon::Guide, crate::theme::SKY)),
		Route::Tax(_) => Some((Icon::Taxes, crate::theme::ORANGE)),
		Route::Books(_) => Some((Icon::Books, crate::theme::TEAL)),
		Route::Budgets(_) => Some((Icon::Plan, crate::theme::PINK)),
		Route::InboxReceipts(_) => Some((Icon::Paperclip, crate::theme::MINT)),
		Route::Goals(_) => Some((Icon::Check, crate::theme::LIME)),
		Route::WhatIf(_) => Some((Icon::Help, crate::theme::ORANGE)),
		Route::Imagine(_) => Some((Icon::ArrowRight, crate::theme::GRAPE)),
		Route::Invoices(_) => Some((Icon::Invoice, crate::theme::INDIGO)),
		Route::FinesAndFees(_) => Some((Icon::Alert, crate::theme::CORAL)),
		Route::AppImport(_) => Some((Icon::Import, crate::theme::SKY)),
		_ => None,
	};
	let link = navigation
		.link(route, label.clone())
		.role(Role::Link)
		.test_id("budget-nav-link")
		.class("relative flex-row items-center gap-3")
		.class(tone_class("hover:bg", crate::theme::MIST));
	let link = if card {
		link.class("min-h-[4.5rem] rounded-lg border-2 px-4 py-3")
			.class(tone_class("border", crate::theme::CONTROL))
			.class(tone_class("bg", crate::theme::PAPER))
	} else {
		link.class("min-h-11 py-1")
			.child(calm::row_rule(calm::Rule::Light))
	};
	link.children(mark.map(|(icon, hue)| {
		View()
			.aria_hidden(true)
			.class(if card { "size-10" } else { "size-9" })
			.class("shrink-0 items-center justify-center rounded-lg border-2")
			.class(tone_class("bg", hue.wash))
			.class(tone_class("border", hue.pen))
			.child(icon.draw("size-5", hue.pen))
	}))
	.child(
		View()
			.class("min-w-0 flex-1 min-[900px]:gap-0.5")
			.child(Text(label).class("text-base font-bold max-[899px]:leading-5"))
			.children(description.map(|text| {
				Text(text.to_owned())
					.class("text-[0.8125rem] max-[899px]:leading-4")
					.class(tone_class("text", crate::theme::INK_2))
			})),
	)
	.child(Icon::Right.draw("size-4 shrink-0", crate::theme::INK_3))
}

pub(crate) fn back_to_more(navigation: &Navigation, entity_id: &str) -> Element {
	let more = More {
		entity_id: entity_id.to_owned(),
	};

	calm::back(navigation, "More", more).class("min-[600px]:hidden")
}
