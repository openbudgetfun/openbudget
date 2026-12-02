//! Sign-in entry point and default personal budget.
use std::sync::LazyLock;

use leptoskit::native::vector::Drawing;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::budget_navigation::destination;
use crate::components::budget_navigation::navigation_row;
use crate::components::budget_picker;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Register;
use crate::services::session;
use crate::theme::DISPLAY;

#[cfg(test)]
#[path = "../../tests/entry/flows.rs"]
mod tests;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Home;

static MARK: LazyLock<Drawing> = LazyLock::new(|| {
	Drawing::parse_svg(include_str!("../../../../brand/mark.svg"))
		.expect("the OpenBudget mark is a supported SVG")
});

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};

	if session.is_signed_in() {
		return budget_picker::page(session, navigation, true);
	}

	ScrollView().class("h-screen w-full shrink-0").child(
		View()
			.class("w-full max-w-md self-center gap-5 py-12")
			.class(crate::theme::GUTTER)
			.child(
				View()
					.class("flex-row items-center gap-3")
					.child(
						Vector(MARK.view_box())
							.drawing(MARK.clone())
							.class("size-12")
							.aria_hidden(true)
							.test_id("brand-mark"),
					)
					.child(
						Heading(1, "OpenBudget")
							.class(DISPLAY)
							.class(crate::theme::TITLE),
					),
			)
			.child(destination(navigation, En.login_button(), Login, true))
			.child(navigation_row(
				navigation,
				En.login_create_account(),
				Register,
			)),
	)
}
