//! Notifications outside a budget, for someone who has none to open yet.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::notifications;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq, Default)]
pub struct Inbox {
	/// `choices` for what the person wants to be told.
	pub view: Option<String>,
}

#[component]
pub fn Page(route: &Inbox, navigation: &Navigation) -> Element {
	notifications::page(navigation, None, route.view.as_deref())
}
