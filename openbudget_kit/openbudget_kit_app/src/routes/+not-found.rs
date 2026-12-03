//! Unmatched URLs.

use leptoskit::prelude::*;

use crate::components::calm;
use crate::routes::Budgets;
use crate::routes::Home;
use crate::routes::Navigation;

/// A route that does not exist, with a way back to the budgets and home.
#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let home = navigation.clone();
	calm::page(
		Some(calm::back(navigation, "Your budgets", Budgets::new())),
		None,
		"Page not found",
		calm::empty(
			"This page isn't available in OpenBudget.",
			Some(calm::action("Go to the start page").on_press(move || home.replace(Home))),
		),
	)
}
