//! What signing in, registering and resetting a password share: a field
//! whose error sits beside it and says what to do next, the words for a
//! server that cannot be reached, and the sign-in form itself, which the
//! sheet over an expired session reuses.
//!
//! Nothing typed is cleared by an error. The email lives in the session, so
//! moving between the three screens keeps it; a password is cleared only
//! once it has been accepted.

use std::sync::Arc;

use leptoskit::native::FocusRequest;
use leptoskit::native::Keyboard;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::Error;

use crate::components::calm_forms;
use crate::components::sketch::HandButton;
use crate::components::sketch::labeled_editor;
use crate::routes::Home;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::OPENBUDGET;
use crate::theme::OVERSPENT_PEN;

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

pub(crate) type Problem = Option<(Part, String)>;

/// Where focus goes when an error appears beside a field, so a keyboard or
/// screen-reader user lands on the field that needs fixing.
#[derive(Clone, Copy)]
pub(crate) struct Fields {
	pub(crate) email: FocusRequest,
	pub(crate) code: FocusRequest,
	pub(crate) password: FocusRequest,
}

impl Fields {
	pub(crate) fn new() -> Self {
		Self {
			email: FocusRequest::new(),
			code: FocusRequest::new(),
			password: FocusRequest::new(),
		}
	}

	/// Shows `message` beside `part` and moves focus to that field. An error
	/// about the whole form leaves focus on the button that was pressed; it
	/// is announced instead.
	pub(crate) fn report(self, problem: RwSignal<Problem>, part: Part, message: String) {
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
pub(crate) enum Failure {
	/// The server answered and said no.
	Refused(Option<openbudget_serverpod_client::ServerException>),
	/// Nothing came back, or nothing usable: what was typed may be fine.
	Away(&'static str),
}

pub(crate) fn failure(error: &Error) -> Failure {
	match error {
		Error::Transport | Error::InvalidUrl => Failure::Away(UNREACHABLE),
		Error::Server { status, .. } if *status >= 500 => Failure::Away(UNANSWERED),
		Error::InvalidPayload => Failure::Away(UNANSWERED),
		Error::Server { exception, .. } => Failure::Refused(*exception),
	}
}

/// What is wrong with an email before it is sent, if anything.
pub(crate) fn check_email(email: &str) -> Option<String> {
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
pub(crate) fn error_for(problem: &Problem, part: Part) -> Option<String> {
	problem
		.as_ref()
		.filter(|(at, _)| *at == part)
		.map(|(_, message)| message.clone())
}

/// An error in the pen colour, announced when it appears.
pub(crate) fn error_text(message: String) -> Element {
	Alert(message)
		.class("text-sm")
		.class(tone_class("text", OVERSPENT_PEN))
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
pub(crate) fn email_field(
	session: &Session,
	problem: RwSignal<Problem>,
	focus: FocusRequest,
	submit: impl Fn() + Send + Sync + 'static,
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
		calm_forms::submits(input, submit),
		error_for(&problem.get(), Part::Email),
		2,
	)
}

/// A password field. `new` asks a password manager to suggest one.
pub(crate) fn password_field(
	label: &str,
	value: RwSignal<String>,
	new: bool,
	problem: RwSignal<Problem>,
	focus: FocusRequest,
	submit: impl Fn() + Send + Sync + 'static,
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
		calm_forms::submits(input, submit),
		error_for(&problem.get(), Part::Password),
		3,
	)
}

/// The primary button of an entry form, saying what it is doing while busy.
pub(crate) fn primary(
	label: &str,
	busy_label: &str,
	busy: bool,
	press: impl Fn() + Send + Sync + 'static,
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
pub(crate) fn browser_persistence(session: &Session) -> Option<Element> {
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
	let submit: Arc<dyn Fn() + Send + Sync> = {
		let navigation = navigation.clone();
		let session = session.clone();
		Arc::new(move || sign_in(&navigation, &session, state, after.clone()))
	};
	let busy = state.busy.get();
	let form_error = error_for(&state.problem.get(), Part::Form);
	View()
		.class("gap-4")
		.child(email_field(session, state.problem, state.fields.email, {
			let submit = submit.clone();
			move || submit()
		}))
		.child(password_field(
			"Password",
			state.password,
			false,
			state.problem,
			state.fields.password,
			{
				let submit = submit.clone();
				move || submit()
			},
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
