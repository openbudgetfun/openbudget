//! Sign in to an existing account.
//!
//! An error sits beside the field it is about and says what to do next;
//! nothing typed is cleared by one. "Forgot your password?" keeps the email
//! typed here.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Routable;
use leptoskit_router::Route;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm;
use crate::components::entry_form::After;
use crate::components::entry_form::SignIn;
use crate::components::entry_form::sign_in_form;
use crate::components::ledger_layout;
use crate::routes::Home;
use crate::routes::Navigation;
use crate::routes::Register;
use crate::routes::ResetPassword;
use crate::routes::Route as AppRoute;
use crate::routes::index::branded_title;
use crate::routes::index::entry_page;
use crate::routes::index::onward;
use crate::services::session;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::DISPLAY;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Login;

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	sign_in(navigation, AppRoute::Login, After::Home)
}

/// Prompts for sign-in in place, keeping the matched route through reloads.
pub(crate) fn for_entity_route(
	navigation: &Navigation,
	route: AppRoute,
	entity_id: String,
) -> Element {
	sign_in(navigation, route.clone(), After::Route { route, entity_id })
}

/// Prompts for sign-in in place on a screen that needs an account but no
/// budget, then shows that screen again.
pub(crate) fn in_place(navigation: &Navigation) -> Element {
	sign_in(navigation, navigation.current(), After::Stay)
}

fn sign_in(navigation: &Navigation, route: AppRoute, after: After) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	let state = SignIn::remembered(route.href().as_str());
	let to_register = navigation.clone();
	let to_reset = navigation.clone();

	let intro = View()
		.class("gap-2 md:gap-4")
		.child(branded_title(
			Some(calm::back(navigation, "Home", Home)),
			"Sign in",
			"lg:text-6xl",
		))
		.child(
			Text("Welcome back. Your envelopes are where you left them.")
				.class("hidden md:flex md:text-lg lg:text-xl"),
		)
		.child(crate::routes::index::entry_doodle());
	let form = View()
		.class("gap-4")
		.children(
			session
				.logout_notice()
				.map(|text| Text(text).role(Role::Status)),
		)
		.children(session.unreachable().then(|| saved_sign_in(navigation, &session)))
		.child(sign_in_form(navigation, &session, state, after))
		.child(
			// Stacked for a thumb on a phone; side by side on a wider card,
			// where a second row only makes the card taller.
			View()
				.class("gap-1 md:flex-row md:flex-wrap md:justify-between")
				.child(
					onward("Forgot your password?")
						.role(Role::Link)
						.on_press(move || to_reset.navigate(ResetPassword)),
				)
				.child(
					onward("Create an account")
						.role(Role::Link)
						.on_press(move || to_register.navigate(Register)),
				),
		);

	entry_page(intro, form, None)
}

/// Says that a sign-in is still saved here although the server did not
/// answer, and tries it again.
fn saved_sign_in(navigation: &Navigation, session: &Session) -> Element {
	let session = session.clone();
	let navigation = navigation.clone();
	View()
		.class("gap-1")
		.child(Text(En.sign_in_unreachable()).role(Role::Status))
		.child(
			onward(En.sign_in_restore_again())
				.role(Role::Button)
				.on_press(move || session.restore_again(navigation.clone())),
		)
}

/// The sheet over a screen whose session ended without anyone signing out.
/// Signing in as the same person reads the screen again exactly where it
/// was; "Use another account" signs out and starts over.
pub(crate) fn expired_sheet(navigation: &Navigation, session: &Session, state: SignIn) -> Element {
	let header = Heading(2, "Sign in again").class(DISPLAY).class("text-xl");
	let switch = {
		let navigation = navigation.clone();
		let session = session.clone();
		move || {
			let navigation = navigation.clone();
			let session = session.clone();
			tasks::spawn(async move {
				session.logout_to_login(navigation).await;
			});
		}
	};
	let body = View()
		.class("gap-4 p-4")
		.child(
			Text(
				"Your session ended, so nothing more reaches OpenBudget until you sign in. Sign \
				 in to carry on from this screen.",
			)
			.class("text-base"),
		)
		.child(
			Text(
				"A change that was on its way is not sent again by itself. Sending needs the \
				 server, so check it once you are back.",
			)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
		.child(sign_in_form(navigation, session, state, After::Resume))
		.child(onward("Use another account").on_press(switch));
	ledger_layout::sheet(
		"Sign in again",
		"expired-session",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		|| {},
	)
}
