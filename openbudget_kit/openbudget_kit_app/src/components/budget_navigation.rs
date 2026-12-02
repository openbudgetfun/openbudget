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
use crate::routes::Login;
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
		.class(format!("{} min-h-11", crate::theme::HAND))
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
			let expected = nav.current();
			let _ = session.logout().await;
			if nav.current() == expected && !session.is_signed_in() {
				nav.replace(Login);
			}
		});
	})
}

pub(crate) fn navigation_row(
	navigation: &Navigation,
	label: impl Into<String>,
	route: impl Into<Route>,
) -> Element {
	let label = label.into();
	navigation
		.link(route, label.clone())
		.role(Role::Link)
		.test_id("budget-nav-link")
		.class("min-h-11 flex-row items-center justify-between gap-2 border-b py-2")
		.class(tone_class("border", crate::theme::RULE))
		.child(Text(label).class("min-w-0 flex-1 text-base"))
		.child(Icon::Right.draw("size-4", crate::theme::INK_2))
}

pub(crate) fn back_to_more(navigation: &Navigation, entity_id: &str) -> Element {
	let more = More {
		entity_id: entity_id.to_owned(),
	};

	calm::back(navigation, "More", more).class("min-[600px]:hidden")
}
