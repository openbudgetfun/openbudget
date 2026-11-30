//! Email verification and account registration.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::routes::Home;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Register;

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let email = remember(String::new);
	let code = remember(String::new);
	let password = remember(String::new);
	let request_id = remember(String::new);
	let registration_token = remember(String::new);
	let step = remember(|| 0u8);
	let busy = remember(|| false);
	let error = remember(String::new);
	let session = session::current();
	let to_home = navigation.clone();
	let to_login = navigation.clone();
	let field = match step.get() {
		0 => {
			TextInput()
				.placeholder("Email")
				.aria_label("Email")
				.value(email.get())
				.on_change(move |v| email.set(v.to_owned()))
		}
		1 => {
			TextInput()
				.placeholder("Verification code")
				.aria_label("Verification code")
				.value(code.get())
				.on_change(move |v| code.set(v.to_owned()))
		}
		_ => {
			PasswordInput()
				.placeholder("Password")
				.aria_label("Password")
				.value(password.get())
				.on_change(move |v| password.set(v.to_owned()))
		}
	};
	View()
		.class("flex-1 gap-4 p-6")
		.child(Heading(1, "Create an account").class("text-3xl font-bold"))
		.child(field)
		.child(Text(error.get()))
		.child(
			Button(if busy.get() {
				"Please wait…"
			} else {
				"Continue"
			})
			.on_press(move || {
				if busy.get() {
					return;
				}
				let Some(session) = session.clone() else {
					error.set("The server URL is invalid.".into());
					return;
				};
				let stage = step.get();
				let email_value = email.get();
				let code_value = code.get();
				let password_value = password.get();
				let request = request_id.get();
				let token = registration_token.get();
				let navigation = to_home.clone();
				busy.set(true);
				error.set(String::new());
				tasks::spawn(async move {
					match stage {
						0 => {
							match session.client().start_registration(&email_value).await {
								Ok(id) => {
									request_id.set(id);
									step.set(1);
								}
								Err(_) => {
									error.set(
										"Could not send a verification code. Try again.".into(),
									)
								}
							}
						}
						1 => {
							match session
								.client()
								.verify_registration_code(&request, &code_value)
								.await
							{
								Ok(token) => {
									registration_token.set(token);
									code.set(String::new());
									step.set(2);
								}
								Err(_) => error.set("Could not verify the code. Try again.".into()),
							}
						}
						_ => {
							match session
								.client()
								.finish_registration(&token, &password_value)
								.await
							{
								Ok(credentials) => {
									password.set(String::new());
									registration_token.set(String::new());
									session.sign_in(credentials);
									navigation.replace(Home);
								}
								Err(_) => {
									error.set("Could not create the account. Try again.".into())
								}
							}
						}
					}
					busy.set(false);
				});
			}),
		)
		.child(
			Button("Already have an account? Sign in").on_press(move || to_login.navigate(Login)),
		)
}
