//! Shared destinations for budget screens.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use openbudget_api::Entity;
use openbudget_api::EntityKind;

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

#[inline]
pub(crate) fn destination(
	navigation: &Navigation,
	label: impl Into<String>,
	route: impl Into<Route>,
	primary: bool,
) -> Element {
	destination_inner(navigation, label.into(), route.into(), primary)
}

#[inline(never)]
fn destination_inner(
	navigation: &Navigation,
	label: String,
	route: Route,
	primary: bool,
) -> Element {
	let nav = navigation.clone();

	let control = HandButton::builder()
		.label(label)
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

#[inline]
pub(crate) fn navigation_row(
	navigation: &Navigation,
	label: impl Into<String>,
	route: impl Into<Route>,
) -> Element {
	navigation_row_inner(navigation, label.into(), route.into())
		.child(calm::row_rule(calm::Rule::Light))
}

/// The last [`navigation_row`] in a frame, which already ends in a line.
pub(crate) fn last_navigation_row(
	navigation: &Navigation,
	label: impl Into<String>,
	route: impl Into<Route>,
) -> Element {
	navigation_row_inner(navigation, label.into(), route.into())
}

#[inline(never)]
fn navigation_row_inner(navigation: &Navigation, label: String, route: Route) -> Element {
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
		Route::Invoices(_) => Some((Icon::Books, crate::theme::INDIGO)),
		Route::CutSpending(_) => Some((Icon::Reflect, crate::theme::MINT)),
		Route::Dashboards(_) => Some((Icon::Dashboard, crate::theme::MAGENTA)),
		Route::FinesAndFees(_) => Some((Icon::Alert, crate::theme::SLATE)),
		Route::Payees(_) => Some((Icon::Accounts, crate::theme::TEAL)),
		Route::Rules(_) => Some((Icon::Check, crate::theme::INDIGO)),
		Route::Notifications(_) => Some((Icon::Bell, crate::theme::GRAPE)),
		Route::Post(_) => Some((Icon::Plan, crate::theme::PINK)),
		_ => None,
	};
	navigation
		.link(route, label.clone())
		.role(Role::Link)
		.test_id("budget-nav-link")
		.class("min-h-11 flex-row items-center justify-between gap-[12px] py-2")
		.children(mark.map(|(icon, hue)| {
			View()
				.aria_hidden(true)
				.class("size-[32px] shrink-0 items-center justify-center rounded-[8px] border-2")
				.class(leptoskit_skribble::ink::tone_class("bg", hue.wash))
				.class(leptoskit_skribble::ink::tone_class("border", hue.pen))
				.child(icon.draw("size-[20px]", hue.pen))
		}))
		.child(Text(label).class("min-w-0 flex-1 text-base"))
		.child(Icon::Right.draw("size-[16px] shrink-0", crate::theme::INK_2))
}

pub(crate) fn back_to_more(navigation: &Navigation, entity_id: &str) -> Element {
	let more = More {
		entity_id: entity_id.to_owned(),
	};

	calm::back(navigation, "More", more).class("min-[600px]:hidden")
}
