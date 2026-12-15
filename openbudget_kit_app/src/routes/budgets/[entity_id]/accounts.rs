//! The account overview and its addressable register.

use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::account_register;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Accounts {
	pub entity_id: String,
	pub initial_account_id: Option<String>,
	pub txn: Option<String>,
	pub sheet: Option<String>,
	pub q: Option<String>,
	pub f: Option<String>,
}

impl Accounts {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			initial_account_id: None,
			txn: None,
			sheet: None,
			q: None,
			f: None,
		}
	}

	pub fn for_account(entity_id: impl Into<String>, initial_account_id: Option<String>) -> Self {
		Self {
			initial_account_id,
			..Self::new(entity_id)
		}
	}

	pub(crate) fn with_sheet(mut self, sheet: &str) -> Self {
		self.sheet = Some(sheet.to_owned());
		self
	}
}

#[component]
pub fn Page(route: &Accounts, navigation: &Navigation) -> Element {
	account_register::page(route, navigation)
}
