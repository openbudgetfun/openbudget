//! The frame around each route.

use leptoskit::prelude::*;
use leptoskit_skribble::SkribblePage;

use crate::theme;

/// Wraps the matched route in the app's frame.
#[component]
pub fn Layout(children: Children) -> Element {
	SkribblePage::builder()
		.theme(theme::OPENBUDGET)
		.class(format!(
			"min-h-screen flex-1 text-sm {} {}",
			theme::BODY,
			theme::LEADING
		))
		.children(children)
		.build()
}
