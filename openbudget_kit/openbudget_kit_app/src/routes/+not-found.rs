//! Unmatched URLs.

use leptoskit::prelude::*;

use crate::theme::DISPLAY;

/// A route that does not exist.
#[component]
pub fn Page() -> Element {
	View()
		.class("flex-1 w-full max-w-md self-center justify-center gap-3 p-6")
		.child(Heading(1, "Page not found").class(format!("text-4xl {DISPLAY}")))
		.child(Text("This page isn't available in OpenBudget.").class("text-lg"))
}
