//! What signing in, registering and resetting a password share: a field
//! whose error sits beside it and says what to do next, the words for a
//! server that cannot be reached, and the sign-in form itself, which the
//! sheet over an expired session reuses.
//!
//! Nothing typed is cleared by an error. The email lives in the session, so
//! moving between the three screens keeps it; a password is cleared only
//! once it has been accepted.

#[cfg(any(
	test,
	all(
		target_arch = "wasm32",
		not(feature = "extension"),
		any(feature = "native", feature = "web")
	)
))]
mod providers;

use std::sync::Arc;

use leptoskit::native::FocusRequest;
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use openbudget_api::AuthSuccess;
use openbudget_api::Error;
use openbudget_api::ServerException;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::HandButton;
use crate::components::sketch::SketchButton;
use crate::components::sketch::labeled_editor;
use crate::routes::Home;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::routes::index::brand_mark;
use crate::routes::index::entry_page;
use crate::routes::index::entry_title;
use crate::routes::index::onward;
use crate::routes::index::step_ribbon;
use crate::services::session;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::FIGURES;
use crate::theme::LEADING;
use crate::theme::OPENBUDGET;

/// When the request never reached OpenBudget.
pub(crate) const UNREACHABLE: &str =
	"Could not reach OpenBudget. Check your connection and try again; what you typed is kept.";

/// When OpenBudget was reached but could not answer.
pub(crate) const UNANSWERED: &str =
	"OpenBudget could not answer just now. Try again in a minute; what you typed is kept.";

/// Which part of a form an error belongs beside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
	Email,
	Code,
	Password,
	/// The form as a whole, said above its button.
	Form,
}

type Problem = Option<(Part, String)>;

/// Where focus goes when an error appears beside a field, so a keyboard or
/// screen-reader user lands on the field that needs fixing.
#[derive(Clone, Copy)]
struct Fields {
	email: FocusRequest,
	code: FocusRequest,
	password: FocusRequest,
}

impl Fields {
	fn new() -> Self {
		Self {
			email: FocusRequest::new(),
			code: FocusRequest::new(),
			password: FocusRequest::new(),
		}
	}

	/// Shows `message` beside `part` and moves focus to that field. An error
	/// about the whole form leaves focus on the button that was pressed; it
	/// is announced instead.
	fn report(self, problem: RwSignal<Problem>, part: Part, message: String) {
		problem.set(Some((part, message)));
		match part {
			Part::Email => self.email.request(),
			Part::Code => self.code.request(),
			Part::Password => self.password.request(),
			Part::Form => {}
		}
	}
}

/// How a request failed, as far as the next step goes.
enum Failure {
	/// The server answered and said no.
	Refused(Option<ServerException>),
	/// Nothing came back, or nothing usable: what was typed may be fine.
	Away(&'static str),
}

fn failure(error: &Error) -> Failure {
	match error {
		Error::Transport | Error::InvalidUrl => Failure::Away(UNREACHABLE),
		Error::Server { status, .. } if *status >= 500 => Failure::Away(UNANSWERED),
		Error::InvalidPayload => Failure::Away(UNANSWERED),
		Error::Server { exception, .. } => Failure::Refused(*exception),
	}
}

/// What is wrong with an email before it is sent, if anything.
fn check_email(email: &str) -> Option<String> {
	let email = email.trim();
	if email.is_empty() {
		return Some("Enter your email address.".into());
	}
	match email.find('@') {
		None => Some("Check the email address. It needs an @, as in sam@example.com.".into()),
		Some(at) if at == 0 || at + 1 == email.len() => {
			Some(
				"Check the email address. It needs a name on both sides of the @, as in \
				 sam@example.com."
					.into(),
			)
		}
		Some(_) => None,
	}
}

/// The error said beside `part`, if one belongs there.
fn error_for(problem: &Problem, part: Part) -> Option<String> {
	problem
		.as_ref()
		.filter(|(at, _)| *at == part)
		.map(|(_, message)| message.clone())
}

/// An error in the pen colour, announced when it appears.
pub(crate) fn error_text(message: String) -> Element {
	Alert(message)
		.class("text-sm")
		.class(crate::theme::TEXT_OVERSPENT_PEN)
}

/// A labelled field with its error beside it. The field says it is invalid
/// and carries the error as its description, so moving to it reads both.
pub(crate) fn field(label: &str, input: Element, error: Option<String>, seed: i64) -> Element {
	let input = match &error {
		Some(message) => input.aria_invalid(true).aria_description(message.clone()),
		None => input,
	};
	View()
		.class("gap-1")
		.child(labeled_editor(label, input, seed))
		.children(error.map(error_text))
}

/// The email field every entry screen starts with.
fn email_field(
	session: &Session,
	problem: RwSignal<Problem>,
	focus: FocusRequest,
	submit: Arc<dyn Fn() + Send + Sync>,
) -> Element {
	let email = session.entry_email.clone();
	let input = TextInput()
		.keyboard(Keyboard::Email)
		.autocomplete("email")
		.placeholder("you@example.com")
		.focus_on(focus)
		.value(email.get())
		.on_change(move |value| {
			email.set(value.to_owned());
			problem.update(|problem| {
				if problem
					.as_ref()
					.is_some_and(|(part, _)| *part == Part::Email)
				{
					*problem = None;
				}
			});
		});
	field(
		"Email",
		calm_forms::submits(input, move || submit()),
		error_for(&problem.get(), Part::Email),
		2,
	)
}

/// A password field. `new` asks a password manager to suggest one.
fn password_field(
	label: &str,
	value: RwSignal<String>,
	new: bool,
	problem: RwSignal<Problem>,
	focus: FocusRequest,
	submit: Arc<dyn Fn() + Send + Sync>,
) -> Element {
	let input = PasswordInput()
		.autocomplete(if new {
			"new-password"
		} else {
			"current-password"
		})
		.focus_on(focus)
		.value(value.get())
		.on_change(move |text| {
			value.set(text.to_owned());
			problem.update(|problem| {
				if problem
					.as_ref()
					.is_some_and(|(part, _)| *part == Part::Password)
				{
					*problem = None;
				}
			});
		});
	field(
		label,
		calm_forms::submits(input, move || submit()),
		error_for(&problem.get(), Part::Password),
		3,
	)
}

/// The primary button of an entry form, saying what it is doing while busy.
#[inline]
pub(crate) fn primary(
	label: &str,
	busy_label: &str,
	busy: bool,
	press: impl Fn() + Send + Sync + 'static,
) -> Element {
	primary_inner(label, busy_label, busy, Box::new(press))
}

#[inline(never)]
fn primary_inner(
	label: &str,
	busy_label: &str,
	busy: bool,
	press: Box<dyn Fn() + Send + Sync>,
) -> Element {
	crate::components::sketch::lifted(
		HandButton::builder()
			.label(if busy { busy_label } else { label })
			.theme(OPENBUDGET)
			.disabled(busy)
			.on_press(press)
			.build(),
		"w-full",
	)
}

/// Where signing in leads.
#[derive(Clone)]
pub(crate) enum After {
	/// Home, which opens the right budget.
	Home,
	/// The budget link that was opened while signed out, kept exactly.
	Route { route: Route, entity_id: String },
	/// Back to the screen the session expired on, read again.
	Resume,
	/// The same screen, read again signed in, whoever signs in: a link that
	/// needs an account, such as connecting an AI app.
	Stay,
}

/// What the sign-in form holds between renders.
#[derive(Clone, Copy)]
pub(crate) struct SignIn {
	password: RwSignal<String>,
	busy: RwSignal<bool>,
	problem: RwSignal<Problem>,
	fields: Fields,
}

impl SignIn {
	pub(crate) fn remembered(key: &str) -> Self {
		Self {
			password: remember_keyed(&(key.to_owned(), "password"), String::new),
			busy: remember_keyed(&(key.to_owned(), "busy"), || false),
			problem: remember_keyed(&(key.to_owned(), "problem"), || None),
			fields: Fields::new(),
		}
	}
}

/// The email and password fields, their errors, and the Sign in button.
/// The browser choice is shared by sign-in and account creation.
fn browser_persistence(session: &Session) -> Option<Element> {
	// The server draws the choice too, so the page it sends is the one the
	// browser hydrates.
	if !cfg!(any(
		all(target_arch = "wasm32", feature = "web", not(feature = "extension")),
		all(not(target_arch = "wasm32"), feature = "ssr")
	)) {
		return None;
	}
	let label = "Keep me signed in on this browser";
	let helper = "Turn this off on a shared computer to stay signed in only in this tab.";
	let keep = session.keep_signed_in.clone();
	let checked = keep.get();
	Some(
		View()
			.class("flex-row items-start gap-2")
			.child(
				calm_forms::check(label, checked, move |value| keep.set(value))
					.class("-mt-2.5")
					.aria_description(helper),
			)
			.child(
				// The words wrap beside the box rather than running past the form.
				View()
					.class("min-w-0 flex-1 gap-1")
					.child(Text(label).aria_hidden(true))
					.child(Text(helper).class("text-sm").aria_hidden(true)),
			),
	)
}

pub(crate) fn sign_in_form(
	navigation: &Navigation,
	session: &Session,
	state: SignIn,
	after: After,
) -> Element {
	let providers = matches!(after, After::Home)
		.then(|| provider_buttons(navigation, session, state.busy, state.problem))
		.flatten();
	let submit: Arc<dyn Fn() + Send + Sync> = {
		let navigation = navigation.clone();
		let session = session.clone();
		Arc::new(move || sign_in(&navigation, &session, state, after.clone()))
	};
	let busy = state.busy.get();
	let form_error = error_for(&state.problem.get(), Part::Form);
	View()
		.class("gap-4")
		.child(email_field(
			session,
			state.problem,
			state.fields.email,
			submit.clone(),
		))
		.child(password_field(
			"Password",
			state.password,
			false,
			state.problem,
			state.fields.password,
			submit.clone(),
		))
		.children(form_error.map(error_text))
		.children(browser_persistence(session))
		// Whether this browser can keep a sign-in is known once the restore
		// has read its storage. Until then the form draws as the server does,
		// which cannot tell.
		.children(
			(session.memory_only() && !session.restoring())
				.then(|| Text("This session lasts until you close OpenBudget.").class("text-sm")),
		)
		.child(primary("Sign in", "Signing in…", busy, move || submit()))
		.children(providers)
}

fn provider_buttons(
	_navigation: &Navigation,
	_session: &Session,
	_busy: RwSignal<bool>,
	_problem: RwSignal<Problem>,
) -> Option<Element> {
	#[cfg(all(
		target_arch = "wasm32",
		not(feature = "extension"),
		any(feature = "native", feature = "web")
	))]
	if !_session.restoring() {
		return providers::buttons(_navigation, _session, _busy, _problem);
	}
	None
}

fn sign_in(navigation: &Navigation, session: &Session, state: SignIn, after: After) {
	if state.busy.get_untracked() {
		return;
	}
	let email = session.entry_email.get_untracked().trim().to_owned();
	let password = state.password.get_untracked();
	if let Some(message) = check_email(&email) {
		state.fields.report(state.problem, Part::Email, message);
		return;
	}
	if password.is_empty() {
		state
			.fields
			.report(state.problem, Part::Password, "Enter your password.".into());
		return;
	}
	state.busy.set(true);
	state.problem.set(None);
	let navigation = navigation.clone();
	let session = session.clone();
	let route = navigation.current();
	let generation = session.generation();
	tasks::spawn(async move {
		let result = session.client().sign_in(&email, &password).await;
		let current = || {
			navigation.current() == route
				&& session.generation() == generation
				&& state.busy.try_get_untracked() == Some(true)
		};
		if !current() {
			return;
		}
		let credentials = match result {
			Ok(credentials) => credentials,
			Err(error) => {
				state.busy.set(false);
				let (part, message) = match failure(&error) {
					Failure::Away(message) => (Part::Form, message.into()),
					Failure::Refused(_) => {
						(
							Part::Password,
							"That email and password do not match. Check both, or reset your \
							 password."
								.into(),
						)
					}
				};
				state.fields.report(state.problem, part, message);
				return;
			}
		};
		let destination = match &after {
			After::Route { route, entity_id } => {
				let entity = session
					.client()
					.entity(&credentials.token, entity_id)
					.await
					.ok();
				if !current() {
					return;
				}
				entity.map(|entity| (route.clone(), entity))
			}
			_ => None,
		};
		let same_account = session.is_account(&credentials.auth_user_id);
		state.password.set(String::new());
		if session
			.sign_in_persisted(credentials, generation)
			.await
			.is_err()
		{
			if current() {
				state.busy.set(false);
				state.fields.report(
					state.problem,
					Part::Form,
					"OpenBudget could not save your session. Try again.".into(),
				);
			}
			return;
		}
		if navigation.current() != route || state.busy.try_get_untracked() != Some(true) {
			return;
		}
		state.busy.set(false);
		session.remember_email(&email);
		match (after, destination) {
			(After::Route { .. }, Some((route, entity))) => {
				session.remember_entities([entity]);
				navigation.replace(route);
			}
			// The same person carries on exactly where they were; someone
			// else starts from their own budgets.
			(After::Resume, _) if same_account => navigation.replace(navigation.current()),
			(After::Stay, _) => navigation.replace(navigation.current()),
			_ => navigation.replace(Home),
		}
	});
}

/// Which backend email-code flow an [`EmailCodeConfig`] drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EmailCodeKind {
	Register,
	ResetPassword,
}

impl EmailCodeKind {
	fn key(self) -> &'static str {
		match self {
			Self::Register => "register",
			Self::ResetPassword => "reset-password",
		}
	}

	fn route(self) -> Route {
		match self {
			Self::Register => Route::Register,
			Self::ResetPassword => Route::ResetPassword,
		}
	}

	fn back(self) -> (&'static str, Route) {
		match self {
			Self::Register => ("Home", Route::Home),
			Self::ResetPassword => ("Sign in", Route::Login),
		}
	}
}

/// Which step of the three-step `Email -> Code -> Password` flow is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EmailCodeStep {
	Email,
	Code,
	Password,
	/// The password changed, but signing in with it did not go through.
	Changed,
}

/// Copy, step labels, and refusal wording for a three-step email-code flow
/// (registration or password reset).
#[derive(Clone, Copy)]
pub(crate) struct EmailCodeConfig {
	pub(crate) kind: EmailCodeKind,
	pub(crate) title: &'static str,
	pub(crate) step_names: [&'static str; 3],
	pub(crate) step_hints: [&'static str; 4],
	pub(crate) missing_password: &'static str,
	pub(crate) password_label: &'static str,
	pub(crate) finish_label: &'static str,
	pub(crate) finish_busy_label: &'static str,
	pub(crate) footer_login_label: &'static str,
	pub(crate) show_browser_persistence: bool,
	pub(crate) code_sent_text: fn(&str) -> String,
	pub(crate) resend_notice: fn(&str) -> String,
	pub(crate) refused: fn(EmailCodeStep, Option<ServerException>) -> (Part, String),
}

enum EmailCodeOutcome {
	CodeSent(String),
	Verified(String),
	Registered(AuthSuccess),
	PasswordChanged,
}

/// Shared three-step `Email -> Code -> Password` flow used by account
/// registration and password reset.
#[derive(Clone, Copy)]
pub(crate) struct EmailCodeFlow {
	step: RwSignal<EmailCodeStep>,
	code: RwSignal<String>,
	password: RwSignal<String>,
	request_id: RwSignal<String>,
	token: RwSignal<String>,
	busy: RwSignal<bool>,
	problem: RwSignal<Problem>,
	/// Said quietly after a new code is sent.
	notice: RwSignal<Option<String>>,
	fields: Fields,
}

impl EmailCodeFlow {
	fn remembered(key: &'static str) -> Self {
		Self {
			step: remember_keyed(&(key, "step"), || EmailCodeStep::Email),
			code: remember_keyed(&(key, "code"), String::new),
			password: remember_keyed(&(key, "password"), String::new),
			request_id: remember_keyed(&(key, "request_id"), String::new),
			token: remember_keyed(&(key, "token"), String::new),
			busy: remember_keyed(&(key, "busy"), || false),
			problem: remember_keyed(&(key, "problem"), || None),
			notice: remember_keyed(&(key, "notice"), || None),
			fields: Fields::new(),
		}
	}

	/// Checks what this step needs before anything is sent.
	fn problem(self, step: EmailCodeStep, email: &str, missing_password: &'static str) -> Problem {
		match step {
			EmailCodeStep::Email => check_email(email).map(|message| (Part::Email, message)),
			EmailCodeStep::Code if self.code.get_untracked().trim().is_empty() => {
				Some((Part::Code, "Enter the code from the email.".into()))
			}
			EmailCodeStep::Password if self.password.get_untracked().is_empty() => {
				Some((Part::Password, missing_password.into()))
			}
			_ => None,
		}
	}

	/// Sends this step, or a new code when `resend` is set.
	fn send(self, session: &Session, navigation: &Navigation, config: EmailCodeConfig, resend: bool) {
		if self.busy.get_untracked() {
			return;
		}
		let step = if resend {
			EmailCodeStep::Email
		} else {
			self.step.get_untracked()
		};
		if step == EmailCodeStep::Changed {
			return;
		}
		let email = session.entry_email.get_untracked().trim().to_owned();
		if let Some((part, message)) = self.problem(step, &email, config.missing_password) {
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
		let token = self.token.get_untracked();
		let generation = session.generation();
		let expected_route = config.kind.route();
		tasks::spawn(async move {
			let client = session.client();
			let result = match (config.kind, step) {
				(EmailCodeKind::Register, EmailCodeStep::Email) => {
					client
						.start_registration(&email)
						.await
						.map(EmailCodeOutcome::CodeSent)
				}
				(EmailCodeKind::Register, EmailCodeStep::Code) => {
					client
						.verify_registration_code(&request, &code)
						.await
						.map(EmailCodeOutcome::Verified)
				}
				(EmailCodeKind::Register, _) => {
					client
						.finish_registration(&token, &password)
						.await
						.map(EmailCodeOutcome::Registered)
				}
				(EmailCodeKind::ResetPassword, EmailCodeStep::Email) => {
					client
						.start_password_reset(&email)
						.await
						.map(EmailCodeOutcome::CodeSent)
				}
				(EmailCodeKind::ResetPassword, EmailCodeStep::Code) => {
					client
						.verify_password_reset_code(&request, &code)
						.await
						.map(EmailCodeOutcome::Verified)
				}
				(EmailCodeKind::ResetPassword, _) => {
					client
						.finish_password_reset(&token, &password)
						.await
						.map(|()| EmailCodeOutcome::PasswordChanged)
				}
			};
			let here = || {
				navigation.current() == expected_route
					&& self.busy.try_get_untracked() == Some(true)
			};
			if !here() {
				return;
			}
			match result {
				Ok(EmailCodeOutcome::CodeSent(id)) => {
					self.busy.set(false);
					self.request_id.set(id);
					self.code.set(String::new());
					if resend {
						self.notice.set(Some((config.resend_notice)(&email)));
					}
					self.step.set(EmailCodeStep::Code);
				}
				Ok(EmailCodeOutcome::Verified(token)) => {
					self.busy.set(false);
					self.token.set(token);
					self.code.set(String::new());
					self.step.set(EmailCodeStep::Password);
				}
				Ok(EmailCodeOutcome::Registered(credentials)) => {
					self.busy.set(false);
					self.password.set(String::new());
					self.token.set(String::new());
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
				Ok(EmailCodeOutcome::PasswordChanged) => {
					// Sign in with the new password, so the next screen is
					// the budget rather than another form.
					let signed_in = client.sign_in(&email, &password).await;
					if !here() {
						return;
					}
					self.busy.set(false);
					self.password.set(String::new());
					self.token.set(String::new());
					match signed_in {
						Ok(credentials) => {
							if session
								.sign_in_persisted(credentials, generation)
								.await
								.is_err()
							{
								self.step.set(EmailCodeStep::Changed);
								return;
							}
							session.remember_email(&email);
							navigation.replace(Home);
						}
						Err(_) => self.step.set(EmailCodeStep::Changed),
					}
				}
				Err(error) => {
					self.busy.set(false);
					let (part, message) = match failure(&error) {
						Failure::Away(message) => (Part::Form, message.into()),
						Failure::Refused(exception) => (config.refused)(step, exception),
					};
					self.fields.report(self.problem, part, message);
				}
			}
		});
	}

	/// Draws the full entry page for `config`.
	#[track_caller]
	pub(crate) fn render(navigation: &Navigation, config: EmailCodeConfig) -> Element {
		let Some(session) = session::current() else {
			return Alert(session::unavailable_message()).class("p-6");
		};
		let form = Self::remembered(config.kind.key());
		let step = form.step.get();
		let busy = form.busy.get();
		let problem = form.problem.get();
		let email = session.entry_email.get();
		let submit: Arc<dyn Fn() + Send + Sync> = {
			let session = session.clone();
			let navigation = navigation.clone();
			Arc::new(move || form.send(&session, &navigation, config, false))
		};

		let (number, hint) = match step {
			EmailCodeStep::Email => (1, config.step_hints[0]),
			EmailCodeStep::Code => (2, config.step_hints[1]),
			EmailCodeStep::Password => (3, config.step_hints[2]),
			EmailCodeStep::Changed => (3, config.step_hints[3]),
		};
		let (back_label, back_route) = config.kind.back();
		let intro = View()
			.class("gap-2 md:gap-4")
			.child(calm::back(navigation, back_label, back_route))
			.child(
				View()
					.class("flex-row items-center gap-3")
					.child(brand_mark("size-9 md:size-12 lg:size-14"))
					.child(
						entry_title(config.title)
							.class("min-w-0 flex-1 text-3xl md:text-4xl lg:text-5xl")
							.class(LEADING),
					),
			)
			.child(step_ribbon(number, config.step_names))
			.child(Text(format!("{hint}.")).class("text-base md:text-lg lg:text-xl"));

		if step == EmailCodeStep::Changed {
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
			EmailCodeStep::Email => {
				email_field(&session, form.problem, form.fields.email, submit.clone())
			}
			EmailCodeStep::Code => {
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
					.child(Text((config.code_sent_text)(&email)).class("text-base"))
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
					config.password_label,
					form.password,
					true,
					form.problem,
					form.fields.password,
					submit.clone(),
				)
			}
		};
		let (label, busy_label) = match step {
			EmailCodeStep::Email => ("Send a code", "Sending…"),
			EmailCodeStep::Code => ("Continue", "Checking…"),
			_ => (config.finish_label, config.finish_busy_label),
		};
		let again = (step != EmailCodeStep::Email).then(|| {
			let resend = {
				let session = session.clone();
				let navigation = navigation.clone();
				move || form.send(&session, &navigation, config, true)
			};
			View()
				.class("gap-1 md:flex-row md:flex-wrap md:gap-x-6")
				.child(onward("Send a new code").on_press(resend))
				.child(onward("Use a different email").on_press(move || {
					form.problem.set(None);
					form.notice.set(None);
					form.step.set(EmailCodeStep::Email);
				}))
		});
		let to_login = navigation.clone();
		let providers = (config.kind == EmailCodeKind::Register && step == EmailCodeStep::Email)
			.then(|| provider_buttons(navigation, &session, form.busy, form.problem))
			.flatten();
		let show_persistence = config.show_browser_persistence
			&& (step == EmailCodeStep::Password || providers.is_some());
		let body = View()
			.class("gap-4")
			.child(main)
			.children(show_persistence.then(|| browser_persistence(&session)).flatten())
			.children(form.notice.get().map(calm::status))
			.children(error_for(&problem, Part::Form).map(error_text))
			.child(primary(label, busy_label, busy, move || submit()))
			.children(providers)
			.children(again)
			.child(
				onward(config.footer_login_label)
					.role(Role::Link)
					.on_press(move || to_login.navigate(Login)),
			);

		entry_page(intro, body, None)
	}
}
