//! Choose the source for a book entry.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::routes::JournalBank;
use crate::routes::JournalManual;
use crate::routes::JournalReceipt;
use crate::routes::Journals;
use crate::routes::Navigation;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct JournalNew {
	pub entity_id: String,
}

#[component]
pub fn Page(route: &JournalNew, navigation: &Navigation) -> Element {
	let bank = JournalBank {
		entity_id: route.entity_id.clone(),
	};
	let manual = JournalManual {
		entity_id: route.entity_id.clone(),
	};
	let receipt = JournalReceipt {
		entity_id: route.entity_id.clone(),
		journal_id: None,
	};
	let journals = Journals {
		entity_id: route.entity_id.clone(),
	};
	let open_bank = navigation.clone();
	let open_manual = navigation.clone();
	let open_receipt = navigation.clone();
	let body = View()
		.class("gap-2")
		.child(calm::choice_card(
			Icon::Accounts,
			"Choose a bank transaction",
			"Start with a bank transaction.",
			None,
			true,
			move || open_bank.navigate(bank.clone()),
		))
		.child(calm::choice_card(
			Icon::Camera,
			"Add a receipt",
			"Start with a receipt.",
			None,
			true,
			move || open_receipt.navigate(receipt.clone()),
		))
		.child(calm::choice_card(
			Icon::Pen,
			"Enter manually",
			"Write the lines yourself.",
			None,
			true,
			move || open_manual.navigate(manual.clone()),
		));

	calm::page(
		Some(calm::back(navigation, "Book entries", journals)),
		None,
		"Add entry",
		body,
	)
}
