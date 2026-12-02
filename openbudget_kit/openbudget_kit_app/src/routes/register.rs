//! Email verification and account registration.
use leptoskit::native::Keyboard;
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::HandButton;
use crate::components::sketch::labeled_editor;
use crate::routes::Home;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;
use crate::theme::FIGURES;
use crate::theme::OPENBUDGET;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Register;

enum RegistrationResult {
	CodeSent(String),
	Verified(String),
	Finished(openbudget_serverpod_client::AuthSuccess),
}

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
	let unavailable = session::unavailable_message();
	let to_home = navigation.clone();
	let to_login = navigation.clone();
	let stage = step.get();
	let (label, field, value) = match stage {
		0 => ("Email", TextInput(), email),
		1 => {
			(
				"Verification code",
				TextInput().class(FIGURES).keyboard(Keyboard::Number),
				code,
			)
		}
		_ => ("Password", PasswordInput(), password),
	};
	let continue_now = std::sync::Arc::new(move || {
		if busy.get() {
			return;
		}
		let Some(session) = session.clone() else {
			error.set(unavailable.into());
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
			let result = match stage {
				0 => {
					session
						.client()
						.start_registration(&email_value)
						.await
						.map(RegistrationResult::CodeSent)
				}
				1 => {
					session
						.client()
						.verify_registration_code(&request, &code_value)
						.await
						.map(RegistrationResult::Verified)
				}
				_ => {
					session
						.client()
						.finish_registration(&token, &password_value)
						.await
						.map(RegistrationResult::Finished)
				}
			};
			if navigation.current() != crate::routes::Route::Register {
				return;
			}
			busy.set(false);
			match result {
				Ok(RegistrationResult::CodeSent(id)) => {
					request_id.set(id);
					step.set(1);
				}
				Ok(RegistrationResult::Verified(token)) => {
					registration_token.set(token);
					code.set(String::new());
					step.set(2);
				}
				Ok(RegistrationResult::Finished(credentials)) => {
					password.set(String::new());
					registration_token.set(String::new());
					session.sign_in(credentials);
					navigation.replace(Home);
				}
				Err(_) => error.set("Could not complete this step. Try again.".into()),
			}
		});
	});
	let field = calm_forms::submits(
		field
			.value(value.get())
			.on_change(move |v| value.set(v.to_owned())),
		{
			let continue_now = continue_now.clone();
			move || continue_now()
		},
	);
	let pending = busy.get();
	let message = error.get();
	let submit = HandButton::builder()
		.label(if pending {
			"Please wait…"
		} else {
			"Continue"
		})
		.theme(OPENBUDGET)
		.disabled(pending)
		.class("w-full")
		.on_press({
			let continue_now = continue_now.clone();
			move || continue_now()
		})
		.build();

	ScrollView().class("h-screen w-full shrink-0").child(
		View()
			.class("w-full max-w-md self-center gap-5 py-8")
			.class(crate::theme::GUTTER)
			.child(calm::back(navigation, "Home", Home))
			.child(calm::title("Create an account"))
			.child(labeled_editor(label, field, 2))
			.children((!message.is_empty()).then(|| Alert(message)))
			.child(submit)
			.child(
				calm::navigation_row("Already have an account? Sign in")
					.on_press(move || to_login.navigate(Login)),
			),
	)
}
