//! Occasional tools and budget switching.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::Entity;

use crate::components::budget_navigation::books_available;
use crate::components::budget_navigation::destination;
use crate::components::budget_navigation::sign_out;
use crate::components::sketch::SketchButton;
use crate::navigation::return_to;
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
use crate::theme::DISPLAY;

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
	let back = navigation.clone();
	let parent = Plan { entity_id: id() };
	let mut content = View()
		.class("w-full max-w-md self-center gap-3 px-6 py-8")
		.child(SketchButton("Back to budget").on_press(move || return_to(&back, parent.clone())))
		.child(Heading(1, "More").class(DISPLAY).class("text-4xl"))
		.child(destination(navigation, "Switch budget", Budgets, false))
		.child(destination(
			navigation,
			"Accounts",
			Accounts {
				entity_id: id(),
				initial_account_id: None,
			},
			false,
		))
		.child(destination(
			navigation,
			"Spending reports",
			Reflect { entity_id: id() },
			false,
		))
		.child(destination(
			navigation,
			"Recurring",
			Recurring { entity_id: id() },
			false,
		))
		.child(destination(
			navigation,
			"Taxes",
			Tax { entity_id: id() },
			false,
		))
		.child(destination(
			navigation,
			"Money Guide",
			Assistant { entity_id: id() },
			false,
		));

	if books {
		content = content.child(destination(
			navigation,
			"Books",
			Books { entity_id: id() },
			false,
		));
	}

	ScrollView()
		.class("h-screen w-full shrink-0")
		.child(content.child(sign_out(navigation, session)))
}
