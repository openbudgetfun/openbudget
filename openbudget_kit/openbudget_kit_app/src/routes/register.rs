//! Email verification and account registration.
use leptoskit::native::Keyboard;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::HandButton;
use crate::components::sketch::labeled_editor;
use crate::routes::Home;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::index::brand_mark;
use crate::routes::index::entry_feedback;
use crate::routes::index::entry_page;
use crate::routes::index::entry_title;
use crate::routes::index::onward;
use crate::services::session;
use crate::services::tasks;
use crate::theme::FIGURES;
use crate::theme::LARGE_LEADING;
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
	let blocked = session.is_none();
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
					session.remember_email(&email.get_untracked());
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

	let step_hint = match stage {
		0 => En.register_step_email(),
		1 => En.register_step_code(),
		_ => En.register_step_password(),
	};
	let intro = View()
		.class("gap-2 md:gap-4")
		.child(calm::back(navigation, "Home", Home))
		.child(
			View()
				.class("flex-row items-center gap-3")
				.child(brand_mark("size-9 md:size-12 lg:size-14"))
				.child(
					entry_title("Create an account")
						.class("min-w-0 flex-1 text-3xl md:text-4xl lg:text-6xl")
						.class(LARGE_LEADING),
				),
		)
		.child(Text(format!("{step_hint}.")).class("text-base md:text-lg lg:text-xl"));
	let form = View()
		.class("gap-4")
		.child(labeled_editor(label, field, 2))
		.children(entry_feedback(pending, message, blocked, move || {
			continue_now()
		}))
		.child(submit)
		.child(
			onward("Already have an account? Sign in").on_press(move || to_login.navigate(Login)),
		);

	entry_page(intro, form, None)
}
