//! Shared destinations for budget screens.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::WiredButton;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::EntityKind;

use crate::routes::Login;
use crate::routes::More;
use crate::routes::Navigation;
use crate::routes::Plan;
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

	WiredButton::builder()
		.label(label.into())
		.theme(OPENBUDGET)
		.variant(if primary {
			ButtonVariant::Primary
		} else {
			ButtonVariant::Secondary
		})
		.class("min-h-11")
		.on_press(move || nav.navigate(route.clone()))
		.build()
}

pub(crate) fn sign_out(navigation: &Navigation, session: session::Session) -> Element {
	let nav = navigation.clone();

	WiredButton::builder()
		.label("Sign out")
		.theme(OPENBUDGET)
		.variant(ButtonVariant::Secondary)
		.class("min-h-11")
		.on_press(move || {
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
		.build()
}

pub(crate) fn budget_navigation(navigation: &Navigation, entity_id: &str) -> Element {
	let plan = Plan {
		entity_id: entity_id.to_owned(),
	};
	let more = More {
		entity_id: entity_id.to_owned(),
	};
	let links = [("Budget", Route::from(plan)), ("More", Route::from(more))];
	let current = navigation.current();

	View()
		.role(Role::Navigation)
		.aria_label("Budget navigation")
		.class("flex-row flex-wrap gap-2")
		.children(
			links
				.into_iter()
				.filter(|(_, route)| *route != current)
				.map(|(label, route)| destination(navigation, label, route, false)),
		)
}
