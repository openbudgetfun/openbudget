//! Sales invoices: what customers owe, the business details and brand,
//! drafts, and issued invoices.

use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::routes::Navigation;

#[derive(Route, Clone, Debug, Default, PartialEq)]
pub struct Invoices {
	pub entity_id: String,
	/// An invoice's id, or `new` for a new draft; the list when absent.
	pub invoice: Option<String>,
	/// `details` for the business details and brand.
	pub view: Option<String>,
}

#[component]
pub fn Page(route: &Invoices, navigation: &Navigation) -> Element {
	crate::invoices::page(route, navigation)
}
