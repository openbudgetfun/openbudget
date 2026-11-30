//! The entry screen shared by every platform.

use std::sync::LazyLock;

use leptoskit::native::vector::Drawing;
use leptoskit::prelude::*;
use leptoskit_router::Route;

static MARK: LazyLock<Drawing> = LazyLock::new(|| {
	Drawing::parse_svg(include_str!("../../../../brand/mark.svg"))
		.expect("the OpenBudget mark is a supported SVG")
});

/// The entry route.
#[derive(Route, Clone, Debug, PartialEq)]
pub struct Home;

/// Introduces OpenBudget while the rest of the client is being built.
#[component]
pub fn Page() -> Element {
	View()
        .class("flex-1 justify-center gap-6 bg-[#FFF4DE] p-6")
        .child(Vector(MARK.view_box()).drawing(MARK.clone()).class("size-16").aria_hidden(true))
        .child(Text("OPENBUDGET").class("text-sm font-semibold text-[#B8005A]"))
        .child(Heading(1, "Give your money a job.").class("text-4xl font-bold text-[#1A1233]"))
        .child(Text("A calmer way to plan, spend, and see where your money goes.").class("text-base text-[#5B4F7A]"))
        .child(
            View()
                .class("gap-3 rounded-2xl bg-white p-6")
                .child(Heading(2, "Your budget belongs to you.").class("text-xl font-semibold text-[#1A1233]"))
                .child(Text("The new OpenBudget client is taking shape. Budgeting and sign-in are not available here yet.").class("text-base text-[#5B4F7A]")),
        )
}
