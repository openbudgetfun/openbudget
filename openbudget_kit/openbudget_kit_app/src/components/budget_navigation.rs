//! Shared destinations for budget screens.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::EntityKind;

use crate::components::calm;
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
	let nav = navigation.clone();

	calm::action("Sign out").on_press(move || {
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
	let navigation = navigation.clone();
	let route = route.into();
	calm::navigation_row(label).on_press(move || navigation.navigate(route.clone()))
}

pub(crate) fn budget_navigation(navigation: &Navigation, entity_id: &str) -> Element {
	let more = More {
		entity_id: entity_id.to_owned(),
	};

	View()
		.role(Role::Navigation)
		.aria_label("Budget navigation")
		.child(calm::back(navigation, "More", more))
}
