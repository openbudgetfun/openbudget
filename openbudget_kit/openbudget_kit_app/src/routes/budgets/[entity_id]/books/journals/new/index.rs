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
	// Three sources, three hues, side by side where there is room.
	let card = |choice: Element| View().class("min-w-0 min-[900px]:flex-1").child(choice);
	let body = View()
		.class("w-full gap-2 min-[900px]:flex-row min-[900px]:items-stretch min-[900px]:gap-4")
		.child(card(calm::choice_card_in(
			crate::theme::SKY,
			Icon::Accounts,
			"Choose a bank transaction",
			"Book a line from the bank.",
			None,
			true,
			move || open_bank.navigate(bank.clone()),
		)))
		.child(card(calm::choice_card_in(
			crate::theme::MINT,
			Icon::Camera,
			"Add a receipt",
			"A photo or PDF, read for you.",
			None,
			true,
			move || open_receipt.navigate(receipt.clone()),
		)))
		.child(card(calm::choice_card_in(
			crate::theme::GRAPE,
			Icon::Pen,
			"Enter manually",
			"Write each line yourself.",
			None,
			true,
			move || open_manual.navigate(manual.clone()),
		)));

	calm::page(
		Some(calm::back(navigation, "Book entries", journals)),
		None,
		"Add entry",
		body,
	)
}
