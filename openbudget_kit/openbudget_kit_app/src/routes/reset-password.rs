//! A forgotten password, reset in three steps: the email, the code sent to
//! it, and a new password. Then it signs in with the new password.
//!
//! The first step never says whether an account uses the email, so the
//! screen cannot be used to find out who has one.
use leptoskit::native::Keyboard;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::PasswordResetReason;
use openbudget_serverpod_client::ServerException;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::entry_form::Failure;
use crate::components::entry_form::Fields;
use crate::components::entry_form::Part;
use crate::components::entry_form::Problem;
use crate::components::entry_form::check_email;
use crate::components::entry_form::email_field;
use crate::components::entry_form::error_for;
use crate::components::entry_form::error_text;
use crate::components::entry_form::failure;
use crate::components::entry_form::field;
use crate::components::entry_form::password_field;
use crate::components::entry_form::primary;
use crate::components::sketch::SketchButton;
use crate::routes::Home;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::index::brand_mark;
use crate::routes::index::entry_page;
use crate::routes::index::entry_title;
use crate::routes::index::onward;
use crate::services::session;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::FIGURES;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct ResetPassword;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
	Email,
	Code,
	Password,
	/// The password changed, but signing in with it did not go through.
	Changed,
}

#[derive(Clone, Copy)]
struct Form {
	step: RwSignal<Step>,
	code: RwSignal<String>,
	password: RwSignal<String>,
	request_id: RwSignal<String>,
	finish_token: RwSignal<String>,
	busy: RwSignal<bool>,
	problem: RwSignal<Problem>,
	notice: RwSignal<Option<String>>,
	fields: Fields,
}

enum Outcome {
	CodeSent(String),
	Verified(String),
	Changed,
}

impl Form {
	fn new() -> Self {
		Self {
			step: remember(|| Step::Email),
			code: remember(String::new),
			password: remember(String::new),
			request_id: remember(String::new),
			finish_token: remember(String::new),
			busy: remember(|| false),
			problem: remember(|| None),
			notice: remember(|| None),
			fields: Fields::new(),
		}
	}

	fn problem(self, step: Step, email: &str) -> Problem {
		match step {
			Step::Email => check_email(email).map(|message| (Part::Email, message)),
			Step::Code if self.code.get_untracked().trim().is_empty() => {
				Some((Part::Code, "Enter the code from the email.".into()))
			}
			Step::Password if self.password.get_untracked().is_empty() => {
				Some((Part::Password, "Choose a new password.".into()))
			}
			_ => None,
		}
	}

	fn send(self, session: &Session, navigation: &Navigation, resend: bool) {
		if self.busy.get_untracked() {
			return;
		}
		let step = if resend {
			Step::Email
		} else {
			self.step.get_untracked()
		};
		if step == Step::Changed {
			return;
		}
		let email = session.entry_email.get_untracked().trim().to_owned();
		if let Some((part, message)) = self.problem(step, &email) {
			self.fields.report(self.problem, part, message);
			return;
		}
		self.busy.set(true);
		self.problem.set(None);
		self.notice.set(None);
		let session = session.clone();
		let navigation = navigation.clone();
		let code = self.code.get_untracked().trim().to_owned();
		let password = self.password.get_untracked();
		let request = self.request_id.get_untracked();
		let token = self.finish_token.get_untracked();
		let generation = session.generation();
		tasks::spawn(async move {
			let client = session.client();
			let result = match step {
				Step::Email => {
					client
						.start_password_reset(&email)
						.await
						.map(Outcome::CodeSent)
				}
				Step::Code => {
					client
						.verify_password_reset_code(&request, &code)
						.await
						.map(Outcome::Verified)
				}
				_ => {
					client
						.finish_password_reset(&token, &password)
						.await
						.map(|()| Outcome::Changed)
				}
			};
			let here = || {
				navigation.current() == crate::routes::Route::ResetPassword
					&& self.busy.try_get_untracked() == Some(true)
			};
			if !here() {
				return;
			}
			match result {
				Ok(Outcome::CodeSent(id)) => {
					self.busy.set(false);
					self.request_id.set(id);
					self.code.set(String::new());
					self.notice.set(
						resend.then(|| {
							format!("If an account uses {email}, a new code is on its way.")
						}),
					);
					self.step.set(Step::Code);
				}
				Ok(Outcome::Verified(token)) => {
					self.busy.set(false);
					self.finish_token.set(token);
					self.code.set(String::new());
					self.step.set(Step::Password);
				}
				Ok(Outcome::Changed) => {
					// Sign in with the new password, so the next screen is
					// the budget rather than another form.
					let signed_in = client.sign_in(&email, &password).await;
					if !here() {
						return;
					}
					self.busy.set(false);
					self.password.set(String::new());
					self.finish_token.set(String::new());
					match signed_in {
						Ok(credentials) => {
							if session
								.sign_in_persisted(credentials, generation)
								.await
								.is_err()
							{
								self.step.set(Step::Changed);
								return;
							}
							session.remember_email(&email);
							navigation.replace(Home);
						}
						Err(_) => self.step.set(Step::Changed),
					}
				}
				Err(error) => {
					self.busy.set(false);
					let (part, message) = match failure(&error) {
						Failure::Away(message) => (Part::Form, message.into()),
						Failure::Refused(exception) => refused(step, exception),
					};
					self.fields.report(self.problem, part, message);
				}
			}
		});
	}
}

/// What a refusal means at each step, and what to do next.
fn refused(step: Step, exception: Option<ServerException>) -> (Part, String) {
	let reason = match exception {
		Some(ServerException::PasswordReset(reason)) => Some(reason),
		_ => None,
	};
	match (step, reason) {
		(Step::Email, _) => {
			(
				Part::Email,
				"Could not start a reset for that email. Check it, or create an account.".into(),
			)
		}
		(_, Some(PasswordResetReason::Expired)) => {
			(
				Part::Code,
				"That code has expired. Send a new code and use the newest email.".into(),
			)
		}
		(_, Some(PasswordResetReason::TooManyAttempts)) => {
			(
				Part::Code,
				"Too many tries with that code. Send a new code, then enter it.".into(),
			)
		}
		(Step::Password, Some(PasswordResetReason::PolicyViolation)) => {
			(
				Part::Password,
				"That password was not accepted. Choose a longer one you do not use anywhere \
				 else."
					.into(),
			)
		}
		(Step::Password, _) => {
			(
				Part::Password,
				"That password was not accepted. Try a longer one, or send a new code if it \
				 keeps failing."
					.into(),
			)
		}
		_ => {
			(
				Part::Code,
				"That code did not work. Check the newest email, or send a new code.".into(),
			)
		}
	}
}

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	let form = Form::new();
	let step = form.step.get();
	let busy = form.busy.get();
	let problem = form.problem.get();
	let email = session.entry_email.get();
	let submit = {
		let session = session.clone();
		let navigation = navigation.clone();
		move || form.send(&session, &navigation, false)
	};

	let (number, hint) = match step {
		Step::Email => {
			(
				1,
				"Enter the email you sign in with, and we will send a code to it",
			)
		}
		Step::Code => (2, "Enter the code from the email"),
		Step::Password => (3, "Choose a new password"),
		Step::Changed => (3, "Your password is changed"),
	};
	let intro = View()
		.class("gap-2 md:gap-4")
		.child(calm::back(navigation, "Sign in", Login))
		.child(
			View()
				.class("flex-row items-center gap-3")
				.child(brand_mark("size-9 md:size-12 lg:size-14"))
				.child(
					entry_title("Reset your password")
						.class("min-w-0 flex-1 text-3xl md:text-4xl lg:text-5xl")
						.class(crate::theme::LEADING),
				),
		)
		.child(crate::routes::index::step_ribbon(number, ["Your email", "The code", "A new password"]))
		.child(Text(format!("{hint}.")).class("text-base md:text-lg lg:text-xl"));

	if step == Step::Changed {
		let to_login = navigation.clone();
		let done = View()
			.class("gap-4")
			.child(
				calm::status("Your password is changed. Sign in with it to open your budgets.")
					.class("text-base"),
			)
			.child(SketchButton("Sign in").on_press(move || to_login.replace(Login)));
		return entry_page(intro, done, None);
	}

	let main = match step {
		Step::Email => {
			email_field(&session, form.problem, form.fields.email, {
				let submit = submit.clone();
				move || submit()
			})
		}
		Step::Code => {
			let input = TextInput()
				.class(FIGURES)
				.keyboard(Keyboard::Number)
				.autocomplete("one-time-code")
				.aria_description("Type the code from the email.")
				.focus_on(form.fields.code)
				.value(form.code.get())
				.on_change(move |value| {
					form.code.set(value.to_owned());
					form.problem.set(None);
				});
			View()
				.class("gap-3")
				.child(
					Text(format!(
						"If an account uses {email}, a code is on its way. It can take a minute to \
						 arrive."
					))
					.class("text-base"),
				)
				.child(field(
					"Verification code",
					calm_forms::submits(input, {
						let submit = submit.clone();
						move || submit()
					}),
					error_for(&problem, Part::Code),
					2,
				))
		}
		_ => {
			password_field(
				"New password",
				form.password,
				true,
				form.problem,
				form.fields.password,
				{
					let submit = submit.clone();
					move || submit()
				},
			)
		}
	};
	let (label, busy_label) = match step {
		Step::Email => ("Send a code", "Sending…"),
		Step::Code => ("Continue", "Checking…"),
		_ => ("Change password", "Changing your password…"),
	};
	let again = (step != Step::Email).then(|| {
		let resend = {
			let session = session.clone();
			let navigation = navigation.clone();
			move || form.send(&session, &navigation, true)
		};
		View()
			.class("gap-1 md:flex-row md:flex-wrap md:gap-x-6")
			.child(onward("Send a new code").on_press(resend))
			.child(onward("Use a different email").on_press(move || {
				form.problem.set(None);
				form.notice.set(None);
				form.step.set(Step::Email);
			}))
	});
	let body = View()
		.class("gap-4")
		.child(main)
		.children(form.notice.get().map(calm::status))
		.children(error_for(&problem, Part::Form).map(error_text))
		.child(primary(label, busy_label, busy, submit))
		.children(again)
		.child({
			let to_login = navigation.clone();
			onward("Remembered it? Sign in")
				.role(leptoskit::native::Role::Link)
				.on_press(move || to_login.navigate(Login))
		});

	entry_page(intro, body, None)
}
