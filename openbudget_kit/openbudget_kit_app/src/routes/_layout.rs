//! The frame around each route.

use leptoskit::prelude::*;

/// Wraps the matched route in the app's frame.
#[component]
pub fn Layout(children: Children) -> Element {
	View()
		.class("min-h-screen flex-1 bg-[#FFF4DE]")
		.children(children)
}
