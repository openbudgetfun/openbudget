//! Sign in to an existing account.
use leptoskit::prelude::*;
use leptoskit_router::Routable;
use leptoskit_router::Route;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::HandButton;
use crate::components::sketch::labeled_editor;
use crate::routes::Home;
use crate::routes::Navigation;
use crate::routes::Register;
use crate::routes::Route as AppRoute;
use crate::services::session;
use crate::services::tasks;
use crate::theme::OPENBUDGET;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Login;

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	sign_in(navigation, AppRoute::Login, None)
}

/// Prompts for sign-in in place, keeping the matched route through reloads.
pub(crate) fn for_entity_route(
	navigation: &Navigation,
	route: AppRoute,
	entity_id: String,
) -> Element {
	sign_in(navigation, route, Some(entity_id))
}

fn sign_in(navigation: &Navigation, route: AppRoute, entity_id: Option<String>) -> Element {
	let key = route.href();
	let email = remember_keyed(&key, String::new);
	let password = remember_keyed(&key, String::new);
	let busy = remember_keyed(&key, || false);
	let error = remember_keyed(&key, String::new);
	let session = session::current();
	let unavailable = session::unavailable_message();
	let to_destination = navigation.clone();
	let to_register = navigation.clone();
	let pending = busy.get();
	let message = error.get();
	let sign_in_now = std::sync::Arc::new(move || {
		if busy.get() {
			return;
		}
		let Some(session) = session.clone() else {
			error.set(unavailable.into());
			return;
		};
		let email = email.get();
		let secret = password.get();
		let navigation = to_destination.clone();
		let route = route.clone();
		let entity_id = entity_id.clone();
		let generation = session.generation();
		busy.set(true);
		error.set(String::new());
		tasks::spawn(async move {
			let result = session.client().sign_in(&email, &secret).await;
			let is_current = || {
				navigation.current() == route
					&& session.generation() == generation
					&& busy.try_get_untracked() == Some(true)
			};
			if !is_current() {
				return;
			}
			let Ok(credentials) = result else {
				busy.set(false);
				error.set("Could not sign in. Check your details and try again.".into());
				return;
			};
			let destination = match entity_id {
				Some(entity_id)
					if session
						.client()
						.entity(&credentials.token, &entity_id)
						.await
						.is_ok() =>
				{
					route.clone()
				}
				_ => Home.into(),
			};
			if !is_current() {
				return;
			}
			password.set(String::new());
			session.sign_in(credentials);
			navigation.replace(destination);
		});
	});
	let submit = HandButton::builder()
		.label(if pending { "Signing in…" } else { "Sign in" })
		.theme(OPENBUDGET)
		.disabled(pending)
		.class("w-full")
		.on_press({
			let sign_in_now = sign_in_now.clone();
			move || sign_in_now()
		})
		.build();

	ScrollView().class("h-screen w-full shrink-0").child(
		View()
			.class("w-full max-w-md self-center gap-5 py-8")
			.class(crate::theme::GUTTER)
			.child(calm::back(navigation, "Home", Home))
			.child(calm::title("Sign in"))
			.child(labeled_editor(
				"Email",
				calm_forms::submits(
					TextInput()
						.value(email.get())
						.on_change(move |value| email.set(value.to_owned())),
					{
						let sign_in_now = sign_in_now.clone();
						move || sign_in_now()
					},
				),
				2,
			))
			.child(labeled_editor(
				"Password",
				calm_forms::submits(
					PasswordInput()
						.value(password.get())
						.on_change(move |value| password.set(value.to_owned())),
					{
						let sign_in_now = sign_in_now.clone();
						move || sign_in_now()
					},
				),
				3,
			))
			.children((!message.is_empty()).then(|| Alert(message)))
			.child(submit)
			.child(
				calm::navigation_row("Create an account")
					.on_press(move || to_register.navigate(Register)),
			),
	)
}
