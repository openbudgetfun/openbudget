//! Create a manual journal.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct JournalManual {
	pub entity_id: String,
}

#[component]
pub fn Page(route: &JournalManual, navigation: &Navigation) -> Element {
	crate::journal_editor::page(&route.entity_id, None, navigation)
}
