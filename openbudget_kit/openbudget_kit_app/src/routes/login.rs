//! Sign in to an existing account.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::routes::Home;
use crate::routes::Navigation;
use crate::routes::Register;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Login;

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let email = remember(String::new);
	let password = remember(String::new);
	let busy = remember(|| false);
	let error = remember(String::new);
	let session = session::current();
	let unavailable = session::unavailable_message();
	let to_home = navigation.clone();
	let to_register = navigation.clone();
	View()
		.class("flex-1 gap-4 p-6")
		.child(Heading(1, "Sign in").class("text-3xl font-bold"))
		.child(
			TextInput()
				.placeholder("Email")
				.aria_label("Email")
				.value(email.get())
				.on_change(move |value| email.set(value.to_owned())),
		)
		.child(
			PasswordInput()
				.placeholder("Password")
				.aria_label("Password")
				.value(password.get())
				.on_change(move |value| password.set(value.to_owned())),
		)
		.child(Text(error.get()).class("text-sm"))
		.child(
			Button(if busy.get() {
				"Signing in…"
			} else {
				"Sign in"
			})
			.on_press(move || {
				if busy.get() {
					return;
				}
				let Some(session) = session.clone() else {
					error.set(unavailable.into());
					return;
				};
				let email = email.get();
				let secret = password.get();
				let navigation = to_home.clone();
				busy.set(true);
				error.set(String::new());
				tasks::spawn(async move {
					let result = session.client().sign_in(&email, &secret).await;
					if navigation.current() != crate::routes::Route::Login {
						return;
					}
					busy.set(false);
					match result {
						Ok(credentials) => {
							password.set(String::new());
							session.sign_in(credentials);
							navigation.replace(Home);
						}
						Err(_) => {
							error.set("Could not sign in. Check your details and try again.".into())
						}
					}
				});
			}),
		)
		.child(Button("Create an account").on_press(move || to_register.navigate(Register)))
}
