//! The address of the steps for connecting banks with a setup token.
//!
//! It shows them for the budget the person has or the one they choose, so a
//! guide can link to it. The token itself is only ever pasted into the form:
//! nothing here reads one from the address.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::budget_picker;
use crate::routes::Navigation;
use crate::services::session;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct ConnectToken;

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	if !session.is_signed_in() {
		return crate::routes::login::in_place(navigation);
	}
	budget_picker::page(session, navigation, true)
}
