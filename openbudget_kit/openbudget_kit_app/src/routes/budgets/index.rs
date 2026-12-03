//! A deliberate stop at the budget picker for switching or creating budgets.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::budget_navigation::destination;
use crate::components::budget_picker;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;

/// The budget list. Opened from inside a budget it carries that budget
/// (`from`) and the screen it was on (`to`), so the one open now is marked
/// and choosing another keeps the screen.
#[derive(Route, Clone, Debug, PartialEq, Default)]
pub struct Budgets {
	pub from: Option<String>,
	pub to: Option<String>,
}

impl Budgets {
	pub fn new() -> Self {
		Self::default()
	}
}

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	match session::current() {
		Some(session) if session.is_signed_in() => budget_picker::page(session, navigation, false),
		Some(_) => destination(navigation, "Sign in", Login, true),
		None => Alert(session::unavailable_message()),
	}
}
