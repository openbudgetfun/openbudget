use std::sync::Arc;

use super::*;
use crate::services::intake::IncomingFile;
use crate::services::intake::NotYet;
use crate::services::intake::Unusable;

const STATEMENT: &str = "Date,Description,Amount\n2026-03-03,Tea,-2\n2026-03-04,Cake,-3\n";
const PDF: &[u8] = b"%PDF-1.7\n1 0 obj";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF";

fn found(name: &str, bytes: &[u8]) -> Found {
	Found::Ready(recognise(&Incoming::File(IncomingFile {
		name: name.into(),
		mime: None,
		size: bytes.len() as u64,
		bytes: Some(Arc::new(bytes.to_vec())),
		receipt_qr_codes: Default::default(),
	})))
}

fn offer(name: &str, bytes: &[u8]) -> Offer {
	Offer::new(name, found(name, bytes))
}

fn account(id: &str, name: &str) -> Destination {
	Destination {
		id: id.into(),
		name: name.into(),
		currency: "GBP".into(),
	}
}

fn place(accounts: &[(&str, &str)], open: Option<&str>) -> Place {
	Place {
		books: false,
		personal: false,
		accounts: Some(
			accounts
				.iter()
				.map(|(id, name)| account(id, name))
				.collect(),
		),
		open_account: open.map(Into::into),
		camera: false,
		wallets: Vec::new(),
	}
}

fn step(label: &str, act: Act) -> Option<Step> {
	Some(Step::new(label, act))
}

#[test]
fn a_csv_goes_to_the_open_register_then_the_only_account_then_asks() {
	let csv = offer("Everyday.csv", STATEMENT.as_bytes());
	let two = [("bank", "Everyday"), ("usd", "Dollars")];
	let review = |id: &str| {
		Act::Csv {
			target: Target::Account(id.into()),
			review: true,
		}
	};

	let open = plan(&csv, &place(&two, Some("usd")));
	assert_eq!(
		open.sentence,
		"This looks like a bank statement with 2 rows, 3 to 4 March."
	);
	assert_eq!(
		open.primary,
		step("Review and add to Dollars", review("usd"))
	);
	assert_eq!(
		open.secondary,
		step("Choose another account", Act::ChooseAccount)
	);
	assert!(!open.accounts);

	let only = plan(&csv, &place(&[("bank", "Everyday")], None));
	assert_eq!(
		only.primary,
		step("Review and add to Everyday", review("bank"))
	);

	// Several accounts and none open: the person chooses, and the primary
	// waits for them.
	let asks = plan(&csv, &place(&two, None));
	assert_eq!(asks.primary, step("Review and add", Act::NeedsAccount));
	assert_eq!(asks.secondary, None);
	assert!(asks.accounts);
	let chosen = Offer {
		target: Some(Target::Account("bank".into())),
		..csv.clone()
	};
	assert_eq!(
		plan(&chosen, &place(&two, None)).primary,
		step("Review and add to Everyday", review("bank"))
	);

	// A register open on an account a CSV cannot go into does not count.
	assert_eq!(
		default_target(&place(&two, Some("closed"))),
		None,
		"falls back to asking"
	);
	// Accounts still loading: nothing is guessed.
	let loading = Place {
		accounts: None,
		..place(&two, Some("bank"))
	};
	assert_eq!(
		plan(&csv, &loading).primary,
		step("Review and add", Act::NeedsAccount)
	);
}

#[test]
fn a_budget_without_accounts_offers_a_new_one() {
	let csv = offer("Everyday.csv", STATEMENT.as_bytes());
	let none = plan(&csv, &place(&[], None));
	assert_eq!(
		none.primary,
		step(
			"Review and add to a new account",
			Act::Csv {
				target: Target::New,
				review: true
			}
		)
	);
	assert_eq!(none.secondary, None);
	let new = Offer {
		target: Some(Target::New),
		..csv
	};
	assert_eq!(
		plan(&new, &place(&[("bank", "Everyday")], Some("bank")))
			.primary
			.unwrap()
			.label,
		"Review and add to a new account"
	);
}

#[test]
fn columns_that_need_matching_open_the_import_before_its_review() {
	let csv = offer(
		"export.csv",
		b"When,What,How much\n2026-03-03,Tea,-2\n2026-03-04,Cake,-3",
	);
	let plan = plan(&csv, &place(&[("bank", "Everyday")], None));
	assert_eq!(
		plan.sentence,
		"This CSV has 2 rows, but its columns need matching first."
	);
	assert_eq!(
		plan.primary.unwrap().act,
		Act::Csv {
			target: Target::Account("bank".into()),
			review: false
		}
	);
}

#[test]
fn a_receipt_goes_to_books_or_is_honest_about_a_personal_budget() {
	let receipt = offer("lunch.jpg", JPEG);
	let business = Place {
		books: true,
		..place(&[], None)
	};
	let books = plan(&receipt, &business);
	assert_eq!(books.sentence, "This looks like a photo of a receipt.");
	assert_eq!(books.primary, step("Review and add to Books", Act::Receipt));
	assert_eq!(books.secondary, None);

	let personal = plan(&receipt, &place(&[], None));
	assert_eq!(personal.sentence, BY_HAND_RECEIPT);
	assert_eq!(
		personal.primary,
		step("Add the spending by hand", Act::ByHand)
	);

	// A personal budget is told it keeps no receipts yet, and what to do.
	let household = plan(
		&receipt,
		&Place {
			personal: true,
			..place(&[], None)
		},
	);
	assert_eq!(
		household.sentence,
		"OpenBudget can't keep receipts for personal budgets yet. Add the spending and keep \
		 the photo yourself."
	);
	assert_eq!(
		household.primary,
		step("Add the spending by hand", Act::ByHand)
	);
}

#[test]
fn two_readings_are_both_named_until_the_person_picks_one() {
	let scan = offer("scan-0003.pdf", PDF);
	let business = Place {
		books: true,
		..place(&[], None)
	};
	let unsure = plan(&scan, &business);
	assert_eq!(
		unsure.sentence,
		"This PDF could be a receipt or a bank statement."
	);
	assert_eq!(
		unsure.primary,
		step("Review and add to Books", Act::Receipt)
	);
	assert_eq!(unsure.secondary, step("It's a bank statement", Act::Switch));

	let statement = plan(
		&Offer {
			other: true,
			..scan.clone()
		},
		&business,
	);
	assert_eq!(
		statement.sentence,
		"OpenBudget can't read bank statements in PDF yet. Export a CSV from your bank instead."
	);
	assert_eq!(
		statement.primary,
		step("Choose another file", Act::PickFile)
	);
	assert_eq!(statement.secondary, step("It's a receipt", Act::Switch));

	let screenshot = plan(
		&offer("Screenshot 2026-03-14 at 09.12.44.jpg", JPEG),
		&place(&[], None),
	);
	assert_eq!(
		screenshot.sentence,
		"This screenshot could be a receipt or a list of transactions."
	);
	assert_eq!(
		screenshot.secondary,
		step("It's a list of transactions", Act::Switch)
	);
}

#[test]
fn what_cannot_be_read_says_so_and_offers_another_file() {
	let pick = step("Choose another file", Act::PickFile);
	for (offer, sentence) in [
		(
			offer("Budget.xlsx", b"PK\x03\x04"),
			"OpenBudget can't read spreadsheets yet. Save it as a CSV and add that.",
		),
		(
			offer("song.mp3", b"ID3\x04\0"),
			"OpenBudget can't use this kind of file. Try a bank CSV, a receipt photo or a PDF.",
		),
		(
			Offer::new(
				"Big scan.jpg",
				Found::Ready(Recognition::TooLarge {
					kind: crate::services::intake::Kind::Receipt,
					size: 6_500_000,
					limit: crate::services::intake::RECEIPT_LIMIT,
				}),
			),
			"This file is 6.2 MB. Receipts can be up to 4 MB.",
		),
		(
			Offer::new(
				"Pasted text",
				Found::Ready(Recognition::Unusable(Unusable::Text)),
			),
			"That text isn't a bank CSV or a wallet address, so there's nothing to add.",
		),
		(
			Offer::new(
				"Add from a file or photo",
				Found::Failed("Access was blocked. Check permissions or choose a file."),
			),
			"Access was blocked. Check permissions or choose a file.",
		),
	] {
		let plan = plan(&offer, &place(&[("bank", "Everyday")], Some("bank")));
		assert_eq!(plan.sentence, sentence);
		assert_eq!(plan.primary, pick);
		assert_eq!(plan.secondary, None);
		assert!(!plan.accounts);
	}
	assert!(matches!(
		offer("Budget.xlsx", b"PK\x03\x04").found,
		Found::Ready(Recognition::One(Reading::NotYet(NotYet::Spreadsheet)))
	));
}

#[test]
fn the_add_control_on_a_phone_offers_the_camera_then_a_file() {
	let choosing = Offer::new("Add from a file or photo", Found::Choosing);
	let camera = plan(
		&choosing,
		&Place {
			camera: true,
			..Place::default()
		},
	);
	assert_eq!(camera.primary, step("Take a photo", Act::TakePhoto));
	assert_eq!(camera.secondary, step("Choose a file", Act::PickFile));
	// A wallet is added by its address, not a file: a quiet way to it stays.
	assert_eq!(camera.also, step("Watch a wallet", Act::WatchWallet));
	let without = plan(&choosing, &Place::default());
	assert_eq!(without.primary, step("Choose a file", Act::PickFile));
	assert_eq!(without.secondary, None);
}
