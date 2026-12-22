//! Unmatched URLs.

use leptoskit::prelude::*;

use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::components::nest;
use crate::components::sketch::SketchPrimary;
use crate::routes::Budgets;
use crate::routes::Home;
use crate::routes::Navigation;
use crate::theme::SKY;

/// A route that does not exist, with a way back to the budgets and home.
#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let home = navigation.clone();
	ScrollView().class("h-screen w-full shrink-0").child(
		View()
			.class("w-full max-w-2xl self-center gap-4 py-8")
			.class(crate::theme::GUTTER)
			.child(nest::lockup())
			.child(calm::back(navigation, "Your budgets", Budgets::new()))
			.child(calm::title_in("Page not found", SKY))
			.child(calm::empty_hero(
				Icon::Search,
				SKY,
				"This page wandered off",
				"This page isn't available in OpenBudget. Your budgets are safe and right where you left them.",
				Some(
					SketchPrimary("Go to the start page")
						.class("max-w-xs")
						.on_press(move || home.replace(Home)),
				),
				&[],
			)),
	)
}
