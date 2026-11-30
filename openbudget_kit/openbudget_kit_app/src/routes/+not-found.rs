//! Unmatched URLs.

use leptoskit::prelude::*;

/// A route that does not exist.
#[component]
pub fn Page() -> Element {
	View()
		.class("flex-1 justify-center gap-3 bg-[#FFF4DE] p-6")
		.child(Heading(1, "Page not found").class("text-2xl font-semibold text-[#1A1233]"))
		.child(Text("This page isn't available in OpenBudget.").class("text-base text-[#5B4F7A]"))
}
