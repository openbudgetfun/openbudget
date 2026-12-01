//! Choose the source for a book entry.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::components::sketch::SketchButton;
use crate::journal_editor::frame;
use crate::navigation::return_to;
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
	let back = navigation.clone();

	let body = View()
		.class("gap-4")
		.child(
			SketchButton("Choose a bank transaction")
				.on_press(move || open_bank.navigate(bank.clone())),
		)
		.child(
			SketchButton("Add a receipt").on_press(move || open_receipt.navigate(receipt.clone())),
		)
		.child(
			SketchButton("Enter manually").on_press(move || open_manual.navigate(manual.clone())),
		);

	frame("Add entry", body, true, move || {
		return_to(&back, journals.clone())
	})
}
