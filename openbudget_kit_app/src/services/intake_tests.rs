use super::*;
use crate::services::wallet_address::Chain;
use crate::services::wallet_address::Problem;
use crate::services::wallet_address::Secret;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF";
const PDF: &[u8] = b"%PDF-1.7\n1 0 obj";
const HEIC: &[u8] = b"\0\0\0\x18ftypheic\0\0\0\0";
const ZIP: &[u8] = b"PK\x03\x04\x14\0\x06\0";
const STATEMENT: &str = concat!(
	"Date,Description,Amount\n",
	"2026-03-28,Salary,1200.00\n",
	"2026-03-03,CORNER FRESH 0442,-46.18\n",
	"2026-03-14,Tram card,-20.00\n",
);

fn file(name: &str, bytes: &[u8]) -> Incoming {
	Incoming::File(IncomingFile {
		name: name.into(),
		mime: None,
		size: bytes.len() as u64,
		bytes: Some(Arc::new(bytes.to_vec())),
		staged: None,
		receipt_qr_codes: Default::default(),
	})
}

fn unread(name: &str, size: u64) -> Incoming {
	Incoming::File(IncomingFile {
		name: name.into(),
		mime: None,
		size,
		bytes: None,
		staged: None,
		receipt_qr_codes: Default::default(),
	})
}

fn day(month: u32, day: u32) -> NaiveDate {
	NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

#[test]
fn a_bank_csv_is_a_statement_with_its_rows_and_days() {
	let found = recognise(&file("Everyday.csv", STATEMENT.as_bytes()));
	let Recognition::One(Reading::Statement(statement)) = &found else {
		panic!("{found:?}");
	};
	assert_eq!(statement.shape.rows, 3);
	assert_eq!(statement.shape.span, Some((day(3, 3), day(3, 28))));
	assert_eq!(&*statement.csv, STATEMENT);
	assert_eq!(
		sentence(&found),
		"This looks like a bank statement with 3 rows, 3 to 28 March."
	);
}

#[test]
fn a_csv_is_recognised_by_its_contents_whatever_its_name() {
	for name in ["export.txt", "download", "Statement (1).CSV"] {
		assert!(
			matches!(
				recognise(&file(name, STATEMENT.as_bytes())),
				Recognition::One(Reading::Statement(_))
			),
			"{name}"
		);
	}
	let mut declared = IncomingFile {
		name: "blob".into(),
		mime: Some("text/csv".into()),
		size: STATEMENT.len() as u64,
		bytes: Some(Arc::new(STATEMENT.as_bytes().to_vec())),
		staged: None,
		receipt_qr_codes: Default::default(),
	};
	assert!(matches!(
		recognise(&Incoming::File(declared.clone())),
		Recognition::One(Reading::Statement(_))
	));
	declared.bytes = Some(Arc::new(b"Date,Description,Amount\n".to_vec()));
	assert_eq!(
		recognise(&Incoming::File(declared)),
		Recognition::Unusable(Unusable::NoRows)
	);
}

#[test]
fn pasted_csv_text_is_a_statement_and_other_text_is_not() {
	let found = recognise(&Incoming::Text(STATEMENT.into()));
	assert!(matches!(found, Recognition::One(Reading::Statement(_))));
	assert_eq!(
		recognise(&Incoming::Text("Lunch with Sam, about £12".into())),
		Recognition::Unusable(Unusable::Text)
	);
	assert_eq!(
		recognise(&Incoming::Text("  \n ".into())),
		Recognition::Unusable(Unusable::Empty)
	);
	assert_eq!(
		sentence(&Recognition::Unusable(Unusable::Text)),
		"That text isn't a bank CSV or a wallet address, so there's nothing to add."
	);
}

#[test]
fn a_csv_whose_columns_are_not_named_still_goes_to_review_after_matching() {
	let found = recognise(&file(
		"export.csv",
		b"When,What,How much\n2026-03-03,Tea,-2\n2026-03-04,Cake,-3",
	));
	let Recognition::One(Reading::Statement(statement)) = &found else {
		panic!("{found:?}");
	};
	assert!(!statement.shape.named);
	assert_eq!(
		sentence(&found),
		"This CSV has 2 rows, but its columns need matching first."
	);
}

#[test]
fn photos_are_receipts_and_keep_their_bytes() {
	for (name, bytes, mime) in [
		("lunch.jpg", JPEG, "image/jpeg"),
		("IMG_2041.PNG", PNG, "image/png"),
		// The first bytes win over a misleading name.
		("receipt.pdf", PNG, "image/png"),
	] {
		let found = recognise(&file(name, bytes));
		let Recognition::One(Reading::Receipt(receipt)) = &found else {
			panic!("{name}: {found:?}");
		};
		assert_eq!(receipt.mime, mime);
		assert_eq!(receipt.bytes.as_deref().map(Vec::as_slice), Some(bytes));
		assert_eq!(receipt.name, name);
	}
	assert_eq!(
		sentence(&recognise(&file("lunch.jpg", JPEG))),
		"This looks like a photo of a receipt."
	);
}

#[test]
fn a_pdf_is_a_receipt_a_statement_or_honestly_either() {
	let receipt = recognise(&file("Taxi receipt 14 Mar.pdf", PDF));
	assert!(
		matches!(&receipt, Recognition::One(Reading::Receipt(r)) if r.mime == "application/pdf")
	);
	assert_eq!(sentence(&receipt), "This looks like a receipt.");
	assert!(matches!(
		recognise(&file("Invoice-0042.pdf", PDF)),
		Recognition::One(Reading::Receipt(_))
	));

	let statement = recognise(&file("eStatement March 2026.pdf", PDF));
	assert_eq!(
		statement,
		Recognition::One(Reading::NotYet(NotYet::StatementPdf))
	);
	assert_eq!(
		sentence(&statement),
		"OpenBudget can't read bank statements in PDF yet. Export a CSV from your bank instead."
	);

	let unsure = recognise(&file("scan-0003.pdf", PDF));
	let Recognition::Either(Reading::Receipt(_), Reading::NotYet(NotYet::StatementPdf)) = &unsure
	else {
		panic!("{unsure:?}");
	};
	assert_eq!(
		sentence(&unsure),
		"This PDF could be a receipt or a bank statement."
	);
	assert!(matches!(unsure.likely(), Some(Reading::Receipt(_))));
}

#[test]
fn a_screenshot_could_be_a_receipt_or_a_list_of_transactions() {
	let found = recognise(&file("Screenshot 2026-03-14 at 09.12.44.png", PNG));
	assert!(matches!(
		found,
		Recognition::Either(Reading::Receipt(_), Reading::NotYet(NotYet::Screenshot))
	));
	assert_eq!(
		sentence(&found),
		"This screenshot could be a receipt or a list of transactions."
	);
}

#[test]
fn financial_files_the_app_cannot_read_yet_say_so() {
	for (name, bytes, expected) in [
		("Budget.xlsx", ZIP, NotYet::Spreadsheet),
		("Budget.numbers", ZIP, NotYet::Spreadsheet),
		(
			"old.xls",
			b"\xd0\xcf\x11\xe0\xa1\xb1" as &[u8],
			NotYet::Spreadsheet,
		),
		("download.ofx", b"OFXHEADER:100", NotYet::BankFile("OFX")),
		("download.QFX", b"OFXHEADER:100", NotYet::BankFile("QFX")),
		("money.qif", b"!Type:Bank", NotYet::BankFile("QIF")),
		("swift.mt940", b":20:STARTUMS", NotYet::BankFile("MT940")),
		("IMG_0001.HEIC", HEIC, NotYet::Heic),
		("photo", HEIC, NotYet::Heic),
		("Your order.eml", b"From: shop@example.test", NotYet::Email),
	] {
		let found = recognise(&file(name, bytes));
		assert_eq!(found, Recognition::One(Reading::NotYet(expected)), "{name}");
		assert!(
			sentence(&found).starts_with("OpenBudget can't read"),
			"{name}"
		);
	}
}

#[test]
fn files_over_the_limit_name_the_limit() {
	let receipt = recognise(&unread("Big scan.jpg", 12_582_913));
	assert_eq!(
		receipt,
		Recognition::TooLarge {
			kind: Kind::Receipt,
			size: 12_582_913,
			limit: RECEIPT_LIMIT
		}
	);
	assert_eq!(
		sentence(&receipt),
		"This file is 12.1 MB. Receipts can be up to 12 MB."
	);
	let csv = recognise(&unread("Decade.csv", 9_650_000));
	assert_eq!(
		sentence(&csv),
		"This file is 9.3 MB. Bank CSV files can be up to 4 MB."
	);
	// A CSV over the limit that was still read (it is under the read limit) is
	// judged by its contents first, then refused for its size.
	let mut big = STATEMENT.to_owned();
	while big.len() as u64 <= CSV_LIMIT {
		big.push_str("2026-03-14,Tram card,-20.00\n");
	}
	assert!(matches!(
		recognise(&file("all.txt", big.as_bytes())),
		Recognition::TooLarge {
			kind: Kind::Csv,
			..
		}
	));
	let pdf = recognise(&unread("statement.pdf", RECEIPT_LIMIT + 1));
	assert!(matches!(
		pdf,
		Recognition::TooLarge {
			kind: Kind::Receipt,
			..
		}
	));
}

#[test]
fn nothing_usable_is_said_plainly() {
	assert_eq!(
		recognise(&file("empty.csv", b"")),
		Recognition::Unusable(Unusable::Empty)
	);
	assert_eq!(
		recognise(&file(
			"Latin-1.csv",
			b"Date,Description,Amount\n2026-03-03,Caf\xe9,-2"
		)),
		Recognition::Unusable(Unusable::Encoding)
	);
	for (name, bytes) in [
		("archive.zip", ZIP),
		("song.mp3", b"ID3\x04\0\0\0\0\0\x23" as &[u8]),
		("notes.txt", b"Remember to call the bank" as &[u8]),
	] {
		assert_eq!(
			recognise(&file(name, bytes)),
			Recognition::Unusable(Unusable::Unknown),
			"{name}"
		);
	}
	assert_eq!(
		recognise(&unread("movie.mov", 900_000_000)),
		Recognition::Unusable(Unusable::Unknown)
	);
	assert_eq!(
		sentence(&Recognition::Unusable(Unusable::Unknown)),
		"OpenBudget can't use this kind of file. Try a bank CSV, a receipt photo or a PDF."
	);
}

#[test]
fn a_receipt_without_a_name_gets_one_and_paths_are_stripped() {
	let Recognition::One(Reading::Receipt(receipt)) = recognise(&file("", JPEG)) else {
		panic!();
	};
	assert_eq!(receipt.name, "Receipt.jpg");
	let Recognition::One(Reading::Receipt(receipt)) = recognise(&file("../tmp/a\u{7}b.png", PNG))
	else {
		panic!();
	};
	assert_eq!(receipt.name, "..tmpab.png");
}

#[test]
fn days_and_sizes_read_naturally() {
	assert_eq!(span_label(day(3, 3), day(3, 3)), "on 3 March");
	assert_eq!(span_label(day(3, 3), day(3, 28)), "3 to 28 March");
	assert_eq!(span_label(day(2, 28), day(3, 3)), "28 February to 3 March");
	assert_eq!(
		span_label(NaiveDate::from_ymd_opt(2025, 12, 28).unwrap(), day(1, 3)),
		"28 December 2025 to 3 January 2026"
	);
	assert_eq!(size_label(1), "1 KB");
	assert_eq!(size_label(820 * 1024), "820 KB");
	assert_eq!(size_label(4 * 1024 * 1024), "4 MB");
	assert_eq!(size_label(1_048_577), "1.1 MB");
	let one = Sniff {
		header: vec!["Date".into(), "Amount".into()],
		rows: 1,
		span: Some((day(3, 3), day(3, 3))),
		named: true,
		sample: Vec::new(),
	};
	assert_eq!(
		statement_sentence(&one),
		"This looks like a bank statement with 1 row, on 3 March."
	);
}

#[test]
fn a_pasted_wallet_address_is_recognised_before_anything_is_sent() {
	let pasted = |text: &str| recognise(&Incoming::Text(text.into()));
	let Recognition::One(Reading::Wallet(address)) =
		pasted("  1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa\n")
	else {
		panic!("a Bitcoin address");
	};
	assert_eq!(address.chain, Chain::Bitcoin);
	assert_eq!(
		sentence(&pasted("1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa")),
		"This is a Bitcoin address."
	);
	// One EVM address is one outcome that names every network it works on.
	assert_eq!(
		sentence(&pasted("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed")),
		EVM_ADDRESS
	);
	assert_eq!(
		sentence(&pasted("1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNb")),
		"This looks like a Bitcoin address, but a character is wrong. Check it and try again."
	);
	assert_eq!(
		pasted("tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx"),
		Recognition::Unusable(Unusable::Address(Problem::Testnet(Chain::Bitcoin)))
	);
	// A single word is just text.
	assert_eq!(pasted("groceries"), Recognition::Unusable(Unusable::Text));
}

#[test]
fn a_pasted_secret_is_named_and_not_kept() {
	let phrase = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
	let found = recognise(&Incoming::Text(phrase.into()));
	assert_eq!(found, Recognition::Secret(Secret::RecoveryPhrase));
	// What is kept says only what kind of secret it was.
	assert!(!format!("{found:?}").contains("abandon"));
	assert_eq!(found.likely(), None, "nothing to act on");
	assert!(sentence(&found).contains("wasn't kept or sent"));
	let key = recognise(&Incoming::Text(
		"5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ".into(),
	));
	assert_eq!(key, Recognition::Secret(Secret::PrivateKey));
	assert!(!format!("{key:?}").contains("5HueCGU8"));
}

fn staged(name: &str, mime: &str, size: u64) -> Incoming {
	Incoming::File(IncomingFile {
		name: name.into(),
		mime: Some(mime.into()),
		size,
		bytes: None,
		staged: Some(StagedFile {
			name: name.into(),
			mime: mime.into(),
			size,
			token: "staged-token".into(),
		}),
		receipt_qr_codes: Default::default(),
	})
}

#[test]
fn a_photo_too_large_for_one_bridge_reply_is_still_a_receipt() {
	let eight = 8 * 1024 * 1024;
	let found = recognise(&staged("Camera.JPG", "image/jpeg", eight));
	let Recognition::One(Reading::Receipt(receipt)) = &found else {
		panic!("{found:?}");
	};
	assert_eq!(receipt.mime, "image/jpeg");
	assert_eq!(receipt.size(), eight);
	assert_eq!(receipt.bytes, None);
	assert_eq!(
		receipt.staged.as_ref().map(|staged| staged.token.as_str()),
		Some("staged-token")
	);
	assert_eq!(sentence(&found), "This looks like a photo of a receipt.");

	let found = recognise(&staged("Scan.PNG", "image/png", 5 * 1024 * 1024));
	let Recognition::One(Reading::Receipt(receipt)) = &found else {
		panic!("{found:?}");
	};
	assert_eq!(receipt.mime, "image/png");
}

#[test]
fn a_staged_file_over_the_limit_names_its_exact_size() {
	let found = recognise(&staged("Huge.jpg", "image/jpeg", 12_582_913));
	assert_eq!(
		found,
		Recognition::TooLarge {
			kind: Kind::Receipt,
			size: 12_582_913,
			limit: RECEIPT_LIMIT,
		}
	);
	assert_eq!(
		sentence(&found),
		"This file is 12.1 MB. Receipts can be up to 12 MB."
	);
}
