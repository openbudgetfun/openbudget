//! Notifications inside a budget's frame. They are the person's, whichever
//! budget is open.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::notifications;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Notifications {
	pub entity_id: String,
	/// `choices` for what the person wants to be told.
	pub view: Option<String>,
}

impl Notifications {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			view: None,
		}
	}
}

#[component]
pub fn Page(route: &Notifications, navigation: &Navigation) -> Element {
	notifications::page(
		navigation,
		Some(route.entity_id.clone()),
		route.view.as_deref(),
	)
}
