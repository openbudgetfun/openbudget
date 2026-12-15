//! Compatibility address for the register's CSV import sheet.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::routes::Accounts;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Import {
	pub entity_id: String,
}

#[component]
pub fn Page(route: &Import, navigation: &Navigation) -> Element {
	navigation.replace(Accounts::new(&route.entity_id).with_sheet("import"));
	View()
}
