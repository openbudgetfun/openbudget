//! Edit an existing draft.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct JournalEdit {
	pub entity_id: String,
	pub journal_id: String,
}

#[component]
pub fn Page(route: &JournalEdit, navigation: &Navigation) -> Element {
	crate::journal_editor::page(&route.entity_id, Some(&route.journal_id), navigation)
}
