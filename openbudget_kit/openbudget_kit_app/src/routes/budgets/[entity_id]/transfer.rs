//! Compatibility address for the transfer sheet.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::routes::Accounts;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Transfer {
	pub entity_id: String,
}

#[component]
pub fn Page(route: &Transfer, navigation: &Navigation) -> Element {
	navigation.replace(Accounts::new(&route.entity_id).with_sheet("transfer"));
	View()
}
