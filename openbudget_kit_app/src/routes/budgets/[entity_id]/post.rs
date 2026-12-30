//! The day's post: payments with no envelope, one letter for each payee.

use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::post;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Post {
	pub entity_id: String,
}

impl Post {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
		}
	}
}

#[component]
pub fn Page(route: &Post, navigation: &Navigation) -> Element {
	post::page(route, navigation)
}
