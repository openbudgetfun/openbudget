//! Compatibility address for the transaction entry formerly on its own page.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::routes::Accounts;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Spending {
	pub entity_id: String,
}

#[component]
pub fn Page(route: &Spending, navigation: &Navigation) -> Element {
	navigation.replace(Accounts::new(&route.entity_id).with_sheet("add"));
	View()
}
