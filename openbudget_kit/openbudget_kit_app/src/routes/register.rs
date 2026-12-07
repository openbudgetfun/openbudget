//! Email verification and account registration, in three steps: the email,
//! the code sent to it, and a password.
//!
//! Each error sits beside its field and says what to do next. Nothing typed
//! is cleared by an error, and going back to change the email keeps it.
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_serverpod_client::AuthSuccess;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::entry_form::Failure;
use crate::components::entry_form::Fields;
use crate::components::entry_form::Part;
use crate::components::entry_form::Problem;
use crate::components::entry_form::browser_persistence;
use crate::components::entry_form::check_email;
use crate::components::entry_form::email_field;
use crate::components::entry_form::error_for;
use crate::components::entry_form::error_text;
use crate::components::entry_form::failure;
use crate::components::entry_form::field;
use crate::components::entry_form::password_field;
use crate::components::entry_form::primary;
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
use crate::theme::INK_2;
use crate::theme::LARGE_LEADING;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Register;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
	Email,
	Code,
	Password,
}

#[derive(Clone, Copy)]
struct Form {
	step: RwSignal<Step>,
	code: RwSignal<String>,
	password: RwSignal<String>,
	request_id: RwSignal<String>,
	registration_token: RwSignal<String>,
	busy: RwSignal<bool>,
	problem: RwSignal<Problem>,
	/// Said quietly after a new code is sent.
	notice: RwSignal<Option<String>>,
	fields: Fields,
}

enum Outcome {
	CodeSent(String),
	Verified(String),
	Finished(AuthSuccess),
}

impl Form {
	fn new() -> Self {
		Self {
			step: remember(|| Step::Email),
			code: remember(String::new),
			password: remember(String::new),
			request_id: remember(String::new),
			registration_token: remember(String::new),
			busy: remember(|| false),
			problem: remember(|| None),
			notice: remember(|| None),
			fields: Fields::new(),
		}
	}

	/// Checks what this step needs before anything is sent.
	fn problem(self, step: Step, email: &str) -> Problem {
		match step {
			Step::Email => check_email(email).map(|message| (Part::Email, message)),
			Step::Code if self.code.get_untracked().trim().is_empty() => {
				Some((Part::Code, "Enter the code from the email.".into()))
			}
			Step::Password if self.password.get_untracked().is_empty() => {
				Some((Part::Password, "Choose a password.".into()))
			}
			_ => None,
		}
	}

	/// Sends this step, or a new code when `resend` is set.
	fn send(self, session: &Session, navigation: &Navigation, resend: bool) {
		if self.busy.get_untracked() {
			return;
		}
		let step = if resend {
			Step::Email
		} else {
			self.step.get_untracked()
		};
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
		let token = self.registration_token.get_untracked();
		let generation = session.generation();
		tasks::spawn(async move {
			let client = session.client();
			let result = match step {
				Step::Email => {
					client
						.start_registration(&email)
						.await
						.map(Outcome::CodeSent)
				}
				Step::Code => {
					client
						.verify_registration_code(&request, &code)
						.await
						.map(Outcome::Verified)
				}
				Step::Password => {
					client
						.finish_registration(&token, &password)
						.await
						.map(Outcome::Finished)
				}
			};
			if navigation.current() != crate::routes::Route::Register
				|| self.busy.try_get_untracked() != Some(true)
			{
				return;
			}
			self.busy.set(false);
			match result {
				Ok(Outcome::CodeSent(id)) => {
					self.request_id.set(id);
					self.code.set(String::new());
					if resend {
						self.notice
							.set(Some(format!("A new code is on its way to {email}.")));
					}
					self.step.set(Step::Code);
				}
				Ok(Outcome::Verified(token)) => {
					self.registration_token.set(token);
					self.code.set(String::new());
					self.step.set(Step::Password);
				}
				Ok(Outcome::Finished(credentials)) => {
					self.password.set(String::new());
					self.registration_token.set(String::new());
					if session
						.sign_in_persisted(credentials, generation)
						.await
						.is_err()
					{
						self.fields.report(
							self.problem,
							Part::Form,
							"OpenBudget could not save your session. Sign in to continue.".into(),
						);
						return;
					}
					session.remember_email(&email);
					navigation.replace(Home);
				}
				Err(error) => {
					let (part, message) = match failure(&error) {
						Failure::Away(message) => (Part::Form, message.into()),
						Failure::Refused(_) => refused(step),
					};
					self.fields.report(self.problem, part, message);
				}
			}
		});
	}
}

/// What a refusal at each step means, and what to do about it.
fn refused(step: Step) -> (Part, String) {
	match step {
		Step::Email => {
			(
				Part::Email,
				"Could not start with that email. If it already has an account, sign in instead."
					.into(),
			)
		}
		Step::Code => {
			(
				Part::Code,
				"That code did not work. Check the newest email, or send a new code.".into(),
			)
		}
		Step::Password => {
			(
				Part::Password,
				"That password was not accepted. Try a longer one, or send a new code if it \
				 keeps failing."
					.into(),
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
		Step::Email => (1, En.register_step_email()),
		Step::Code => (2, En.register_step_code()),
		Step::Password => (3, En.register_step_password()),
	};
	let intro = View()
		.class("gap-2 md:gap-4")
		.child(calm::back(navigation, "Home", Home))
		.child(
			View()
				.class("flex-row items-center gap-3 md:flex-col md:items-start md:gap-3")
				.child(brand_mark("size-9 md:size-12 lg:size-14"))
				.child(
					entry_title("Create an account")
						.class("min-w-0 flex-1 text-3xl md:w-full md:text-4xl lg:text-5xl")
						.class(LARGE_LEADING),
				),
		)
		.child(
			Text(format!("Step {number} of 3"))
				.class("text-sm font-semibold")
				.class(tone_class("text", INK_2)),
		)
		.child(Text(format!("{hint}.")).class("text-base md:text-lg lg:text-xl"));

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
						"We sent a code to {email}. It can take a minute to arrive."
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
		Step::Password => {
			password_field(
				"Password",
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
		Step::Password => ("Create account", "Creating your account…"),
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
	let to_login = navigation.clone();
	let body = View()
		.class("gap-4")
		.child(main)
		.children(
			(step == Step::Password)
				.then(|| browser_persistence(&session))
				.flatten(),
		)
		.children(form.notice.get().map(calm::status))
		.children(error_for(&problem, Part::Form).map(error_text))
		.child(primary(label, busy_label, busy, submit))
		.children(again)
		.child(
			onward("Already have an account? Sign in")
				.role(Role::Link)
				.on_press(move || to_login.navigate(Login)),
		);

	entry_page(intro, body, None)
}
