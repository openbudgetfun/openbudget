//! OpenBudget Plus: the plan held, or the plans and the ways to pay. Card
//! checkout comes back here with `checkout=success` or `checkout=cancelled`.

use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::plans;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Plans {
	pub entity_id: String,
	/// `success` or `cancelled` when card checkout sent the person back.
	pub checkout: Option<String>,
}

impl Plans {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			checkout: None,
		}
	}
}

#[component]
pub fn Page(route: &Plans, navigation: &Navigation) -> Element {
	plans::page(route, navigation)
}
