//! Unframed page structure and rows for the paper interface.
use leptoskit::native::Role;
use leptoskit::prelude::*;

use crate::navigation::return_to;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::theme::DISPLAY;
use crate::theme::FIGURES;
use crate::theme::HAND;

/// A quiet action with a 44-point touch target.
pub(crate) fn action(label: impl Into<String>) -> Element {
	let label = label.into();
	Pressable(label.clone())
		.class(HAND)
		.class("min-h-11 justify-center")
		.child(Text(label).class("text-base"))
}

/// A ruled navigation row with an accessible name independent of its chevron.
pub(crate) fn navigation_row(label: impl Into<String>) -> Element {
	let label = label.into();
	Pressable(label.clone())
		.class(HAND)
		.class("min-h-11 flex-row items-center justify-between border-b border-[#72668138] py-2")
		.child(Text(label).class("min-w-0 flex-1 text-base"))
		.child(Text("›").aria_hidden(true).class("shrink-0 text-xl"))
}

/// Return to a typed parent, preserving the router's return policy.
pub(crate) fn back(navigation: &Navigation, label: &str, parent: impl Into<Route>) -> Element {
	let navigation = navigation.clone();
	let parent = parent.into();
	action(format!("‹ {label}")).on_press(move || return_to(&navigation, parent.clone()))
}

/// A scrollable page with the standard width, spacing and title.
pub(crate) fn page(
	back: Option<Element>,
	eyebrow: Option<&str>,
	title: &str,
	content: Element,
) -> Element {
	ScrollView().class("h-screen w-full shrink-0").child(
		View()
			.class("w-full max-w-md self-center gap-4 px-6 py-8")
			.children(back)
			.children(eyebrow.map(|label| Text(label.to_owned()).class("text-base")))
			.child(Heading(1, title).class(DISPLAY).class("text-4xl"))
			.child(content),
	)
}

/// A section title one step below the page title.
pub(crate) fn section_heading(label: &str) -> Element {
	Heading(2, label).class(DISPLAY).class("text-xl")
}

/// A read-only ruled row with its value aligned to the right.
pub(crate) fn data_row(label: &str, secondary: Option<Element>, value: &str) -> Element {
	View()
		.role(Role::ListItem)
		.class("gap-1.5 border-b border-[#72668138] py-2.5")
		.child(
			View()
				.class("flex-row flex-wrap items-center justify-between gap-x-3 gap-y-1")
				.child(Text(label.to_owned()).class("min-w-[104px] grow text-base font-semibold"))
				.child(
					Text(value.to_owned())
						.class(FIGURES)
						.class("text-lg font-bold"),
				),
		)
		.children(secondary)
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;
	use std::sync::atomic::AtomicBool;
	use std::sync::atomic::Ordering;

	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;

	use super::*;
	use crate::routes::Budgets;
	use crate::routes::Home;

	#[test]
	fn quiet_controls_keep_names_callbacks_and_parent() {
		let pressed = Arc::new(AtomicBool::new(false));
		let callback = pressed.clone();
		let navigation = Navigation::new(Home);
		navigation.navigate(Budgets);
		let screen_navigation = navigation.clone();
		let mut tester = WidgetTester::new(
			move || {
				View()
					.child(action("Sign out").on_press({
						let callback = callback.clone();
						move || callback.store(true, Ordering::SeqCst)
					}))
					.child(back(&screen_navigation, "Home", Home))
			},
			390.0,
			844.0,
		)
		.unwrap();
		let action = Finder::aria_role(Role::Button, "Sign out");
		assert!(tester.find(&action).unwrap().frame.height >= 44.0);
		tester.tap(&action).unwrap();
		assert!(pressed.load(Ordering::SeqCst));
		tester
			.tap(&Finder::aria_role(Role::Button, "‹ Home"))
			.unwrap();
		assert_eq!(navigation.current(), Home.into());
	}

	#[test]
	fn long_navigation_labels_fit_the_available_width() {
		let label = "A long conversation title that should wrap inside the navigation row";
		let tester = WidgetTester::new(move || navigation_row(label), 320.0, 844.0).unwrap();
		let text = tester.find(&Finder::text(label)).unwrap();
		assert!(text.frame.width <= 320.0, "{:?}", text.frame);
	}
}
