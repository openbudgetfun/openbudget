//! Occasional tools and budget switching.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::Entity;

use crate::components::budget_navigation::books_available;
use crate::components::budget_navigation::destination;
use crate::components::budget_navigation::navigation_row;
use crate::components::budget_navigation::sign_out;
use crate::components::calm;
use crate::routes::Accounts;
use crate::routes::Assistant;
use crate::routes::Books;
use crate::routes::Budgets;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::Recurring;
use crate::routes::Reflect;
use crate::routes::Tax;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct More {
	pub entity_id: String,
}

#[component]
pub fn Page(route: &More, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};

	if !session.is_signed_in() {
		return destination(navigation, "Sign in", Login, true);
	}

	let state = remember_keyed(&(session.generation(), &route.entity_id), || None::<Entity>);
	let saved_session = session.clone();
	let nav = navigation.clone();
	let expected = route.clone();
	let id = || route.entity_id.clone();
	let _started = remember_keyed(&(session.generation(), &route.entity_id), move || {
		let generation = saved_session.generation();
		tasks::spawn(async move {
			let entity_id = expected.entity_id.clone();
			let result = saved_session
				.request(move |client, token| {
					let id = entity_id.clone();
					async move { client.entity(&token, &id).await }
				})
				.await;

			if nav.current() != expected.clone().into() || state.try_get_untracked().is_none() {
				return;
			}
			if !saved_session.is_signed_in() {
				nav.replace(expected);
				return;
			}
			if saved_session.generation() == generation {
				state.set(result.ok());
			}
		});
		true
	});
	let books = state.with(|entity| entity.as_ref().is_some_and(books_available));
	let parent = Plan { entity_id: id() };
	let mut content = View()
		.role(Role::Navigation)
		.aria_label("More options")
		.child(navigation_row(
			navigation,
			"Accounts",
			Accounts {
				entity_id: id(),
				initial_account_id: None,
			},
		))
		.child(navigation_row(
			navigation,
			"Spending reports",
			Reflect { entity_id: id() },
		))
		.child(navigation_row(
			navigation,
			"Recurring",
			Recurring { entity_id: id() },
		))
		.child(navigation_row(navigation, "Taxes", Tax { entity_id: id() }))
		.child(navigation_row(
			navigation,
			"Money Guide",
			Assistant { entity_id: id() },
		));

	if books {
		content = content.child(navigation_row(
			navigation,
			"Books",
			Books { entity_id: id() },
		));
	}

	calm::page(
		Some(calm::back(navigation, "Budget", parent)),
		None,
		"More",
		content.child(
			View()
				.class("mt-6 gap-1")
				.child(navigation_row(navigation, "Switch budget", Budgets))
				.child(sign_out(navigation, session)),
		),
	)
}
