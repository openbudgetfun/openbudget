//! Start a receipt draft or attach a file to an existing journal.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct JournalReceipt {
	pub entity_id: String,
	pub journal_id: Option<String>,
}

#[component]
pub fn Page(route: &JournalReceipt, navigation: &Navigation) -> Element {
	if let Err(reason) = crate::services::books::access(&route.entity_id) {
		return Text(reason).class("p-4");
	}
	crate::receipt_entry::page(route, navigation)
}
