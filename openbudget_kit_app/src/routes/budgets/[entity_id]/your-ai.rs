//! Your AI: the outside AI apps this person let into their budget, each as a
//! letter, and with `to=claude` and the like how to write the next one.

use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::your_ai;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct YourAi {
	pub entity_id: String,
	/// The app being written to; `None` for the letters.
	pub to: Option<String>,
}

impl YourAi {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			to: None,
		}
	}
}

#[component]
pub fn Page(route: &YourAi, navigation: &Navigation) -> Element {
	your_ai::page(route, navigation)
}
