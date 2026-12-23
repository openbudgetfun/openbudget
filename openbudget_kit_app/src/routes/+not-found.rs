//! Unmatched URLs.

use leptoskit::prelude::*;

use crate::components::calm;
use crate::components::nest;
use crate::components::sketch::SketchPrimary;
use crate::routes::Budgets;
use crate::routes::Navigation;
use crate::theme::SKY;

/// A route that does not exist, with one way back: to the budgets. The
/// title stays at the top with the logo; the mascot and the way back hold
/// the middle of what is left.
#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let home = navigation.clone();
	ScrollView().class("h-screen w-full shrink-0").child(
		View()
			.class("min-h-screen w-full max-w-2xl self-center gap-4 py-8")
			.class(crate::theme::GUTTER)
			// Logo and title centred over the mascot, so the page has one axis.
			.child(View().class("self-center").child(nest::lockup()))
			.child(calm::title_in("Page not found", SKY).class("self-center items-center"))
			.child(
				View()
					.class("w-full flex-1 items-center justify-center gap-4 pb-16")
					.test_id("not-found-middle")
					.child(nest::brand_mark("size-28"))
					.child(
						Text("This page wandered off")
							.class(crate::theme::DISPLAY)
							.class("text-center text-xl"),
					)
					.child(
						Text(
							"This page isn't available in OpenBudget. Your budgets are safe and right where you left them.",
						)
						.class("max-w-md text-center text-base")
						.class(crate::theme::LARGE_LEADING)
						.class(crate::theme::TEXT_INK_2),
					)
					.child(
						SketchPrimary("Back to your budgets")
							.class("w-full max-w-xs")
							.on_press(move || home.replace(Budgets::new())),
					),
			),
	)
}
