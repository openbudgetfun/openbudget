//! Reading with the model, through Jot and the file door, against a reader
//! the tests script. A real model's reply cannot be seen here: every
//! answer below is written by the test.

use std::sync::Arc;

use futures::channel::oneshot;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;

use super::*;
use crate::services::reader::TEST_CONSENT;

const SUBMIT: &str = "/api/reader/v1/budgets/01a237d8-0000-7000-8000-00000000a001/jobs";
const SCANNED_JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF synthetic\xff\xd9";

fn scanner_reply(codes: &[&str]) -> Vec<u8> {
	let mut reply = (SCANNED_JPEG.len() as u32).to_le_bytes().to_vec();
	reply.extend_from_slice(SCANNED_JPEG);
	reply.push(codes.len() as u8);
	for code in codes {
		reply.extend_from_slice(&(code.len() as u16).to_le_bytes());
		reply.extend_from_slice(code.as_bytes());
	}
	reply
}

async fn start_scan(tester: &mut WidgetTester) -> oneshot::Sender<Vec<u8>> {
	let (reply, pending) = oneshot::channel();
	crate::receipt_entry::TEST_SCAN_REPLY.set(Some(pending));
	let tab = Finder::test_id("jot-tab");
	appeared(tester, &tab).await;
	tester.tap(&tab).unwrap();
	appeared(tester, &Finder::test_id("jot-capture")).await;
	tester.tap(&button("Scan and save receipt")).unwrap();
	tokio::task::yield_now().await;
	assert!(crate::receipt_entry::TEST_SCAN_REPLY.with_borrow(Option::is_none));
	reply
}

fn submissions(requests: &Requests) -> Vec<Value> {
	requests_for(requests, SUBMIT)
}

/// What was sent to the reader, once it has been.
async fn sent(tester: &mut WidgetTester, requests: &Requests) -> Vec<Value> {
	tokio::time::timeout(std::time::Duration::from_secs(3), async {
		while submissions(requests).is_empty() {
			tokio::time::sleep(std::time::Duration::from_millis(8)).await;
			tester.pump();
		}
	})
	.await
	.expect("nothing was sent to the reader");
	submissions(requests)
}

/// A receipt as the reader would return it.
fn receipt(merchant: &str, minor: i64, category: Option<&str>) -> Value {
	json!({"status":"complete","result":{
		"kind":"receipt","confidence":"high","date":"2026-12-02",
		"total":{"minor":minor,"currency":"GBP"},
		"receipt":{"merchant":merchant,"tax":null,"tip":null,"payment_tail":null},
		"category_hint":category,
		"actions":[{"summary":"Add it","change":{"type":"add_transactions",
			"source":"document_total","account_hint":null}}]
	}})
}

async fn household_with(reader: Reader) -> (session::Session, Requests) {
	let (session, requests) = serve_reading(vec![("coffee", "Coffee", 1000)], reader).await;
	session.remember_entities([household()]);
	(session, requests)
}

/// Writes `text` in Jot on the register and presses Read it with AI.
async fn offer(tester: &mut WidgetTester, text: &str) {
	write(tester, text).await;
	appeared(tester, &button("Read it with AI")).await;
	tester.tap(&button("Read it with AI")).unwrap();
}

/// Use the intake evaluation's expected result as a scripted reply.
fn example(fixtures: &str, id: &str) -> Value {
	fixtures
		.lines()
		.map(|line| serde_json::from_str::<Value>(line).unwrap())
		.find(|example| example["id"] == id)
		.unwrap()
}

async fn read_example(tester: &mut WidgetTester, reader: &Reader, example: &Value) {
	offer(tester, example["text"].as_str().unwrap()).await;
	appeared(tester, &Finder::test_id("jot-working")).await;
	let intake: crate::services::reader::Intake =
		serde_json::from_value(example["expected"].clone()).unwrap();
	intake.validate().unwrap();
	reader.then(json!({"status":"complete","result":intake}));
	gone(tester, &Finder::test_id("jot-working")).await;
}

#[tokio::test(flavor = "current_thread")]
async fn an_unpaid_invoice_and_pending_payment_have_no_add_action() {
	let invoice = include_str!(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../crates/intake/fixtures/invoices-bills.jsonl"
	));
	let payroll = include_str!(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../crates/intake/fixtures/payroll-payments.jsonl"
	));
	for example in [
		example(invoice, "gb-invoice"),
		example(payroll, "us-payment-pending"),
	] {
		tokio::task::LocalSet::new()
			.run_until(async {
				TEST_CONSENT.with(|consent| consent.set(true));
				let reader = Reader::default();
				let (session, requests) = household_with(reader.clone()).await;
				let (_, mut tester) = mount(register(), session, 1440.0);
				read_example(&mut tester, &reader, &example).await;
				assert!(
					text_of(&tester, "jot-sentence").contains("found no transaction to add"),
					"{}: {}",
					example["id"],
					text_of(&tester, "jot-sentence")
				);
				assert!(tester.query(&button("Add")).unwrap().is_none());
				tester.get(&button("Add it by hand")).unwrap();
				assert!(requests_for(&requests, "/transaction/create").is_empty());
			})
			.await;
	}
}

#[tokio::test(flavor = "current_thread")]
async fn a_payslip_and_refund_review_as_money_in() {
	let payroll = include_str!(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../crates/intake/fixtures/payroll-payments.jsonl"
	));
	let receipts = include_str!(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../crates/intake/fixtures/receipts.jsonl"
	));
	for (example, minor) in [
		(example(payroll, "gb-payslip"), 168000),
		(example(receipts, "gb-refund"), 820),
	] {
		tokio::task::LocalSet::new()
			.run_until(async {
				TEST_CONSENT.with(|consent| consent.set(true));
				let reader = Reader::default();
				let (session, requests) = household_with(reader.clone()).await;
				let (_, mut tester) = mount(register(), session, 1440.0);
				read_example(&mut tester, &reader, &example).await;
				assert!(
					text_of(&tester, "jot-sentence").starts_with("Received"),
					"{} was not money in: {}",
					example["id"],
					text_of(&tester, "jot-sentence")
				);
				assert!(requests_for(&requests, "/transaction/create").is_empty());
				tester.tap(&button("Add")).unwrap();
				appeared(&mut tester, &Finder::test_id("jot-toast")).await;
				let created = requests_for(&requests, "/transaction/create");
				assert_eq!(created.len(), 1);
				assert_eq!(created[0]["input"]["amountMinor"], minor);
			})
			.await;
	}
}

#[tokio::test(flavor = "current_thread")]
async fn an_unclear_read_asks_its_question_and_offers_manual_entry() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(true));
			let reader = Reader::default();
			let (session, requests) = household_with(reader.clone()).await;
			let (_, mut tester) = mount(register(), session, 1440.0);
			let examples = include_str!(concat!(
				env!("CARGO_MANIFEST_DIR"),
				"/../crates/intake/fixtures/abstention.jsonl"
			));
			let example = example(examples, "cropped-financial");
			read_example(&mut tester, &reader, &example).await;
			assert_eq!(
				text_of(&tester, "jot-sentence"),
				"Can you share the full document?"
			);
			tester.get(&button("Add it by hand")).unwrap();
			assert!(tester.query(&button("Add")).unwrap().is_none());
			assert!(requests_for(&requests, "/transaction/create").is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn nothing_is_sent_before_the_first_yes_and_not_now_sends_nothing() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = household_with(Reader::default()).await;
			let (_, mut tester) = mount(register(), session, 1440.0);
			offer(&mut tester, "lunch with Sam and the twins").await;
			appeared(&mut tester, &Finder::test_id("jot-consent")).await;
			assert_eq!(text_of(&tester, "jot-label"), "Before the first read");
			let consent = text_of(&tester, "jot-consent");
			for words in [
				"To read this, OpenBudget sends it to an AI model.",
				"The model is DeepSeek, run through OpenCode.",
				"Nothing is added until you check it.",
				"Typed entries like “coffee 4.50” are read by OpenBudget itself.",
			] {
				assert!(consent.contains(words), "{consent}");
			}
			tester.get(&button("Read it")).unwrap();
			tester.get(&button("Add it by hand")).unwrap();
			tester.tap(&button("Not now")).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-cant")).await;
			assert!(submissions(&requests).is_empty());
			assert!(!TEST_CONSENT.with(std::cell::Cell::get));
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_local_reading_never_asks_and_never_sends() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = household_with(Reader::default()).await;
			let (_, mut tester) = mount(register(), session, 1440.0);
			write(&mut tester, "coffee 4.50").await;
			appeared(&mut tester, &Finder::test_id("jot-add")).await;
			assert!(tester.query(&button("Read it with AI")).unwrap().is_none());
			assert!(
				tester
					.query(&Finder::test_id("jot-consent"))
					.unwrap()
					.is_none()
			);
			assert!(submissions(&requests).is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn after_yes_it_reads_shows_progress_and_the_spending_note_adds() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let reader = Reader::default();
			let (session, requests) = household_with(reader.clone()).await;
			let (_, mut tester) = mount(register(), session, 1440.0);
			offer(&mut tester, "lunch with Sam and the twins").await;
			appeared(&mut tester, &button("Read it")).await;
			tester.tap(&button("Read it")).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-working")).await;
			assert!(TEST_CONSENT.with(std::cell::Cell::get));
			assert_eq!(text_of(&tester, "jot-label"), "Reading");
			let working = text_of(&tester, "jot-working");
			assert!(working.contains("Reading what you wrote."), "{working}");
			assert!(
				working.contains("About 20 seconds. You can carry on; it will wait for you."),
				"{working}"
			);
			tester.get(&button("Carry on")).unwrap();
			tester.get(&button("Stop")).unwrap();
			// What was sent: the words, the budget's currency and names, and
			// no ids the reader cannot check.
			let sent = sent(&mut tester, &requests).await;
			assert_eq!(sent.len(), 1);
			assert_eq!(
				sent[0]["input"],
				json!({"type":"text","text":"lunch with Sam and the twins"})
			);
			assert_eq!(sent[0]["context"]["currency"], "GBP");
			assert_eq!(sent[0]["context"]["accounts"], json!([]));
			reader.then(json!({"status":"reading"}));
			reader.then(receipt("Hollow Oak Grocers", 2380, Some("Coffee")));
			appeared(&mut tester, &Finder::test_id("jot-add")).await;
			assert_eq!(
				text_of(&tester, "jot-label"),
				"Read from what you wrote · check it"
			);
			let note = text_of(&tester, "jot-sentence");
			assert!(note.contains("£23.80"), "{note}");
			assert!(note.contains("Hollow Oak Grocers"), "{note}");
			assert!(note.contains("Coffee"), "{note}");
			tester.tap(&button("Add")).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-toast")).await;
			let created = requests_for(&requests, "/transaction/create");
			assert_eq!(created.len(), 1);
			assert_eq!(created[0]["input"]["amountMinor"], -2380);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn carrying_on_closes_jot_and_the_notice_brings_the_read_back() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(true));
			let reader = Reader::default();
			let (session, _) = household_with(reader.clone()).await;
			let (_, mut tester) = mount(register(), session, 1440.0);
			offer(&mut tester, "lunch with Sam and the twins").await;
			// The yes on this device is remembered: no disclosure again.
			appeared(&mut tester, &Finder::test_id("jot-working")).await;
			tester.tap(&button("Carry on")).unwrap();
			gone(&mut tester, &Finder::test_id("jot-pad")).await;
			reader.then(receipt("Hollow Oak Grocers", 2380, Some("Coffee")));
			appeared(&mut tester, &Finder::test_id("jot-check")).await;
			assert!(
				text_of(&tester, "jot-toast").contains("Finished reading. Check what it found."),
				"{}",
				text_of(&tester, "jot-toast")
			);
			tester.tap(&Finder::test_id("jot-check")).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-add")).await;
			assert_eq!(
				text_of(&tester, "jot-label"),
				"Read from what you wrote · check it"
			);
			// Writing again goes back to the line's own note.
			tester
				.enter_text(&Finder::label(INPUT), "coffee 4.50")
				.unwrap();
			appeared(&mut tester, &Finder::text("Spending")).await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn stopping_a_read_drops_its_answer() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(true));
			let reader = Reader::default();
			let (session, _) = household_with(reader.clone()).await;
			let (_, mut tester) = mount(register(), session.clone(), 1440.0);
			offer(&mut tester, "lunch with Sam and the twins").await;
			appeared(&mut tester, &Finder::test_id("jot-working")).await;
			tester.tap(&button("Stop")).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-cant")).await;
			reader.then(receipt("Hollow Oak Grocers", 2380, None));
			for _ in 0..20 {
				tokio::task::yield_now().await;
				tester.pump();
			}
			assert!(
				tester
					.query(&Finder::test_id("jot-check"))
					.unwrap()
					.is_none()
			);
			assert!(tester.query(&Finder::test_id("jot-add")).unwrap().is_none());
		})
		.await;
}

/// Every refusal the reader can give, as the person reads it.
#[tokio::test(flavor = "current_thread")]
async fn each_refusal_says_one_honest_sentence() {
	for (status, code, sentence, then) in [
		(
			"202 Accepted",
			"metering_unavailable",
			"Reading with AI isn't switched on here.",
			"Typing things like “coffee 4.50”, going places and the forms still work.",
		),
		(
			"202 Accepted",
			"entitlement_required",
			"Reading with AI needs a subscription.",
			"Typing things like “coffee 4.50”, going places and the forms still work.",
		),
		(
			"202 Accepted",
			"byo_required",
			"You use your own AI key, and reading doesn't work with it yet.",
			"Typing things like “coffee 4.50”, going places and the forms still work.",
		),
		(
			"202 Accepted",
			"allowance_exhausted",
			"You've used this month's AI uses.",
			"They come back next month.",
		),
		(
			"413 Payload Too Large",
			"input_too_large",
			"This is too big to read.",
			"Files can be up to 12 MB and 20 pages.",
		),
		(
			"202 Accepted",
			"unreadable_document",
			"OpenBudget couldn't read anything in this.",
			"a photo of the page reads better.",
		),
		(
			"429 Too Many Requests",
			"busy",
			"The reader is busy.",
			"Try again in a minute.",
		),
		(
			"202 Accepted",
			"provider_unavailable",
			"The read didn't finish.",
			"Try again in a minute.",
		),
	] {
		tokio::task::LocalSet::new()
			.run_until(async {
				TEST_CONSENT.with(|consent| consent.set(true));
				let reader = Reader::default();
				if status == "202 Accepted" {
					// Refused while it read, as a failed job.
					reader.then(json!({"status":"failed",
						"problem":{"code":code,"message":"Refused."}}));
				} else {
					// Refused at once.
					reader.refuse(status, code);
				}
				let (session, _) = household_with(reader).await;
				let (_, mut tester) = mount(register(), session, 1440.0);
				offer(&mut tester, "lunch with Sam and the twins").await;
				appeared(&mut tester, &Finder::text("Not read")).await;
				let note = text_of(&tester, "jot-cant");
				assert!(note.contains(sentence), "{code}: {note}");
				assert!(note.contains(then), "{code}: {note}");
				// No refusal is a dead end.
				tester.get(&button("Add it by hand")).unwrap();
			})
			.await;
	}
}

#[tokio::test(flavor = "current_thread")]
async fn a_statement_pdf_from_the_door_goes_to_the_import_review() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(true));
			let reader = Reader::default();
			let (session, requests) = serve_reading_with_accounts(
				vec![("coffee", "Coffee", 1000)],
				reader.clone(),
				vec![json!({
					"id":"dollars","name":"Dollars","currencyCode":"USD","entityId":HOME,
					"kind":"checking","balanceSource":"transactions","balanceMinor":12_000,
					"onBudget":true
				})],
			)
			.await;
			session.remember_entities([household()]);
			let (navigation, mut tester) = mount(register(), session.clone(), 1440.0);
			appeared(&mut tester, &button("Jot anything")).await;
			let pdf = b"%PDF-1.7\nsynthetic statement".to_vec();
			crate::components::intake::arrive(
				&session,
				&navigation,
				crate::services::intake::Incoming::File(crate::services::intake::IncomingFile {
					name: "Harbour statement.pdf".into(),
					mime: Some("application/pdf".into()),
					size: pdf.len() as u64,
					bytes: Some(Arc::new(pdf)),
					staged: None,
					receipt_qr_codes: Default::default(),
				}),
				0,
				None,
			);
			appeared(&mut tester, &button("Read it with AI")).await;
			tester.tap(&button("Read it with AI")).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-working")).await;
			assert!(text_of(&tester, "jot-working").contains("Reading the PDF."));
			assert!(
				text_of(&tester, "jot-working").contains("Long statements take about 2 minutes.")
			);
			let sent = sent(&mut tester, &requests).await;
			assert_eq!(sent[0]["input"]["type"], "file");
			assert_eq!(sent[0]["input"]["mime"], "application/pdf");
			// The file's name stays on the device.
			assert!(!sent[0].to_string().contains("Harbour"));
			let row = |date: &str, words: &str, direction: &str, status: &str, minor: i64| {
				json!({"date":date,"description":words,"direction":direction,"status":status,
					"amount":{"minor":minor,"currency":"GBP"},
					"running_balance":null,"original_amount":null})
			};
			reader.then(json!({"status":"complete","result":{
				"kind":"bank_statement","confidence":"high",
				"rows":[
					row("2026-11-03","Hollow Oak Grocers","outflow","posted",2380),
					row("2026-11-04","Salary","inflow","posted",284000),
					row("2026-11-05","Card hold","outflow","pending",500)
				],
				"actions":[{"summary":"Add the rows","change":{"type":"add_transactions",
					"source":"posted_rows","account_hint":null}}]
			}}));
			appeared(&mut tester, &Finder::test_id("jot-review")).await;
			let review = text_of(&tester, "jot-review");
			assert!(
				review.contains("2 rows from 3 November 2026 to 4 November 2026."),
				"{review}"
			);
			assert!(
				review.contains("1 pending or unclear rows are left out."),
				"{review}"
			);
			assert!(review.contains("Nothing is added until you press Add."));
			tester.tap(&button("Check 2 rows")).unwrap();
			// GBP is the only matching account in the file door.
			appeared(&mut tester, &button("Review and add to Everyday")).await;
			assert!(
				tester
					.query(&button("Choose another account"))
					.unwrap()
					.is_none()
			);
			tester.tap(&button("Review and add to Everyday")).unwrap();
			appeared(&mut tester, &button("Import 2")).await;
			let checked = requests_for(&requests, "/transaction/findDuplicates");
			assert_eq!(checked.len(), 2);
			assert_eq!(checked[0]["accountId"], "everyday");
			assert_eq!(checked[0]["amountMinor"], -2380);
			assert_eq!(checked[1]["amountMinor"], 284000);
			assert!(requests_for(&requests, "/transaction/importRows").is_empty());

			// The generic import sheet lets the user change the target.
			// The generated CSV still carries the currency at that point.
			tester.tap(&button("Change file or columns")).unwrap();
			tester
				.tap(&button("Target account: Everyday · GBP"))
				.unwrap();
			tester
				.tap(&Finder::aria_role(
					leptoskit::native::Role::Radio,
					"Dollars",
				))
				.unwrap();
			appeared(&mut tester, &Finder::label("Paste CSV")).await;
			tester.tap(&button("Review import")).unwrap();
			appeared(&mut tester, &button("Import 0")).await;
			assert_eq!(
				requests_for(&requests, "/transaction/findDuplicates"),
				checked
			);
			assert!(requests_for(&requests, "/transaction/importRows").is_empty());

			// The old handoff used bare numbers. The same importer assigns those
			// the target account's currency and precision.
			tester.tap(&button("Change file or columns")).unwrap();
			tester
				.enter_text(
					&Finder::label("Paste CSV"),
					"Date,Description,Amount\n2026-11-03,Train,-7.00\n2026-11-04,Taxi,-900\n",
				)
				.unwrap();
			tester.tap(&button("Review import")).unwrap();
			appeared(&mut tester, &button("Import 2")).await;
			let checked = requests_for(&requests, "/transaction/findDuplicates");
			assert_eq!(checked.len(), 4);
			assert_eq!(checked[3]["accountId"], "dollars");
			assert_eq!(checked[3]["amountMinor"], -90000);
			assert!(requests_for(&requests, "/transaction/importRows").is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn only_a_posted_row_proposal_with_a_matching_currency_reaches_import() {
	for (source, second_currency, message) in [
		(
			None,
			"GBP",
			"OpenBudget read it but found no transaction to add.",
		),
		(
			Some("posted_rows"),
			"USD",
			"Check the statement by hand. Its posted rows use different currencies.",
		),
		(
			Some("posted_rows"),
			"JPY",
			"You have no account in JPY to add this to.",
		),
	] {
		tokio::task::LocalSet::new()
			.run_until(async {
				TEST_CONSENT.with(|consent| consent.set(true));
				let reader = Reader::default();
				let (session, requests) = household_with(reader.clone()).await;
				let (_, mut tester) = mount(register(), session, 1440.0);
				let first_currency = if second_currency == "JPY" {
					"JPY"
				} else {
					"GBP"
				};
				let change = source.map_or_else(
					|| json!({"type":"nothing"}),
					|source| json!({"type":"add_transactions","source":source}),
				);
				let example = json!({
					"text":"Here are the movements from Harbour Bank for the past month.",
					"expected":{
						"kind":"bank_statement","confidence":"high",
						"rows":[
							{"date":"2026-11-03","description":"Train","direction":"outflow",
							 "status":"posted","amount":{"minor":700,"currency":first_currency}},
							{"date":"2026-11-04","description":"Taxi","direction":"outflow",
							 "status":"posted","amount":{"minor":900,"currency":second_currency}}
						],
						"actions":[{"summary":"Review the statement","change":change}]
					}
				});
				read_example(&mut tester, &reader, &example).await;
				if first_currency == "JPY" {
					tester.tap(&button("Check 2 rows")).unwrap();
					appeared(&mut tester, &Finder::text(message)).await;
				} else {
					assert_eq!(text_of(&tester, "jot-sentence"), message);
				}
				assert!(
					tester
						.query(&button("Review and add to Everyday"))
						.unwrap()
						.is_none()
				);
				assert!(requests_for(&requests, "/transaction/importRows").is_empty());
				assert!(requests_for(&requests, "/account/create").is_empty());
			})
			.await;
	}
}

#[tokio::test(flavor = "current_thread")]
async fn a_receipt_photo_in_a_personal_budget_becomes_a_spending_note_with_blanks() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(false));
			let reader = Reader::default();
			let (session, requests) = household_with(reader.clone()).await;
			let (_, mut tester) = mount(register(), session, 390.0);
			let tab = Finder::test_id("jot-tab");
			appeared(&mut tester, &tab).await;
			tester.tap(&tab).unwrap();
			let scan = button("Scan and save receipt");
			appeared(&mut tester, &scan).await;
			assert!(requests_for(&requests, "/receipt/beginInboxUpload").is_empty());
			let jpeg = b"\xff\xd8\xff\xe0\0\x10JFIF synthetic";
			pick_receipt("Receipt photo.jpg", "image/jpeg", jpeg);
			tester.tap(&scan).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-receipt-saved")).await;
			assert_eq!(
				requests_for(&requests, "/receipt/keepInInbox"),
				[json!({"entityId":HOME,"receiptId":INBOX_ID})]
			);
			assert!(submissions(&requests).is_empty());
			let consent = button("Read it");
			appeared(&mut tester, &consent).await;
			tester.tap(&consent).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-working")).await;
			assert!(text_of(&tester, "jot-working").contains("Reading the photo."));
			let sent = sent(&mut tester, &requests).await;
			assert_eq!(
				sent[0]["input"],
				json!({"type":"receipt","receipt_id":INBOX_ID})
			);
			assert!(sent[0]["input"].get("data").is_none());
			assert!(requests_for(&requests, "/receipt/getInboxDownload").is_empty());
			// No category from the reader: the note asks rather than guesses.
			reader.then(receipt("Hollow Oak Grocers", 2380, None));
			appeared(&mut tester, &Finder::test_id("jot-question")).await;
			assert_eq!(
				text_of(&tester, "jot-label"),
				"Read from your photo · check it"
			);
			tester.tap(&button("Coffee")).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-add")).await;
			let note = text_of(&tester, "jot-sentence");
			for blank in [
				"Amount: £23.80. Change",
				"Payee: Hollow Oak Grocers. Change",
				"Category: Coffee. Change",
			] {
				tester
					.get(&button(blank))
					.unwrap_or_else(|_| panic!("{blank}: {note}"));
			}
			assert!(requests_for(&requests, "/transaction/create").is_empty());
			tester.tap(&button("Add")).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-toast")).await;
			assert_eq!(requests_for(&requests, "/transaction/create").len(), 1);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_saved_pdf_is_read_by_private_reference_not_as_file_data() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(false));
			let reader = Reader::default();
			let (session, requests) = serve_with_receipts(
				vec![("coffee", "Coffee", 1000)],
				reader.clone(),
				Vec::new(),
				ReceiptMock::default(),
			)
			.await;
			session.remember_entities([household()]);
			let (_, mut tester) = mount(register(), session, 390.0);
			let tab = Finder::test_id("jot-tab");
			appeared(&mut tester, &tab).await;
			tester.tap(&tab).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-capture")).await;
			pick_receipt(
				"receipt.pdf",
				"application/pdf",
				b"%PDF-1.7 synthetic receipt",
			);
			tester.tap(&button("Choose a file")).unwrap();
			appeared(&mut tester, &button("Save receipt")).await;
			tester.tap(&button("Save receipt")).unwrap();
			appeared(
				&mut tester,
				&Finder::text("Saved to Documents · receipt.pdf"),
			)
			.await;
			assert!(submissions(&requests).is_empty());
			let consent = button("Read it");
			appeared(&mut tester, &consent).await;
			tester.tap(&consent).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-working")).await;
			let sent = sent(&mut tester, &requests).await;
			assert_eq!(
				sent[0]["input"],
				json!({"type":"receipt","receipt_id":INBOX_ID})
			);
			assert!(sent[0]["input"].get("data").is_none());
			assert!(requests_for(&requests, "/receipt/getInboxDownload").is_empty());
			reader.then(receipt("Harbour Books", 1299, Some("Coffee")));
			appeared(&mut tester, &Finder::test_id("jot-sentence")).await;
			assert!(requests_for(&requests, "/transaction/create").is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_receipt_falls_back_to_a_file_and_retries_the_same_original_when_keep_is_uncertain() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(true));
			let reader = Reader::default();
			reader.refuse("503 Service Unavailable", "metering_unavailable");
			let inbox = ReceiptMock::default();
			inbox
				.lose_keep_reply
				.store(true, std::sync::atomic::Ordering::SeqCst);
			let (session, requests) = serve_with_receipts(vec![], reader, vec![], inbox).await;
			session.remember_entities([household()]);
			let (_, mut tester) = mount(register(), session, 390.0);
			let tab = Finder::test_id("jot-tab");
			appeared(&mut tester, &tab).await;
			tester.tap(&tab).unwrap();
			let scan = button("Scan and save receipt");
			appeared(&mut tester, &scan).await;
			crate::components::intake::TEST_PICKED.set(Some(Err("Camera unavailable.")));
			tester.tap(&scan).unwrap();
			let fallback = button("Choose and save a receipt");
			appeared(&mut tester, &fallback).await;
			assert!(requests_for(&requests, "/receipt/beginInboxUpload").is_empty());
			pick_receipt("receipt.png", "image/png", b"\x89PNG\r\n\x1a\nfixture");
			tester.tap(&fallback).unwrap();
			let retry = button("Retry");
			appeared(&mut tester, &retry).await;
			assert!(submissions(&requests).is_empty());
			assert!(
				tester
					.query(&Finder::test_id("jot-receipt-saved"))
					.unwrap()
					.is_none()
			);
			tester.tap(&retry).unwrap();
			appeared(
				&mut tester,
				&Finder::text("Saved to Documents · receipt.png"),
			)
			.await;
			appeared(&mut tester, &button("Add it by hand")).await;
			assert_eq!(
				requests_for(&requests, "/receipt/beginInboxUpload").len(),
				1
			);
			assert_eq!(
				requests_for(
					&requests,
					"/serverpod_cloud_storage?method=upload&storage=private&key=upload-capability"
				)
				.len(),
				1
			);
			assert_eq!(
				requests_for(&requests, "/receipt/keepInInbox"),
				[
					json!({"entityId":HOME,"receiptId":INBOX_ID}),
					json!({"entityId":HOME,"receiptId":INBOX_ID}),
				]
			);
			assert!(requests_for(&requests, "/receipt/discardInboxUpload").is_empty());
			assert!(requests_for(&requests, "/transaction/create").is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_keep_in_flight_never_reports_success_in_another_budget_or_session() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(true));
			for change_budget in [true, false] {
				let gate = Arc::new(tokio::sync::Semaphore::new(0));
				let inbox = ReceiptMock {
					keep_gate: Some(gate.clone()),
					..ReceiptMock::default()
				};
				let (session, requests) =
					serve_with_receipts(vec![], Reader::default(), vec![], inbox).await;
				session.remember_entities([household()]);
				let (navigation, mut tester) = mount(register(), session.clone(), 390.0);
				let tab = Finder::test_id("jot-tab");
				appeared(&mut tester, &tab).await;
				tester.tap(&tab).unwrap();
				let scan = button("Scan and save receipt");
				appeared(&mut tester, &scan).await;
				pick_receipt("receipt.jpg", "image/jpeg", b"\xff\xd8\xff synthetic");
				tester.tap(&scan).unwrap();
				tokio::time::timeout(Duration::from_secs(3), async {
					while requests_for(&requests, "/receipt/keepInInbox").is_empty() {
						tokio::time::sleep(Duration::from_millis(8)).await;
						tester.pump();
					}
				})
				.await
				.unwrap();
				assert!(tester.query(&scan).unwrap().is_none());
				if change_budget {
					navigation.navigate(Accounts::new("elsewhere"));
				} else {
					session.sign_in(
						serde_json::from_value(json!({
							"authStrategy":"jwt","token":"other","authUserId":"other","scopeNames":[]
						}))
						.unwrap(),
					);
				}
				tester.pump();
				gate.add_permits(1);
				tokio::time::sleep(Duration::from_millis(30)).await;
				tester.pump();
				assert!(
					tester
						.query(&Finder::test_id("jot-receipt-saved"))
						.unwrap()
						.is_none()
				);
				assert!(submissions(&requests).is_empty());
				assert!(requests_for(&requests, "/receipt/discardInboxUpload").is_empty());
				assert_eq!(requests_for(&requests, "/receipt/keepInInbox").len(), 1);
			}
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn scanner_photo_review_sends_exact_codes_with_the_kept_reference_after_consent() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(false));
			let reader = Reader::default();
			let (session, requests) = household_with(reader.clone()).await;
			let (_, mut tester) = mount(register(), session, 390.0);
			let codes = [" https://receipt.invalid/#check\n ", "Receipt £23.80"];
			start_scan(&mut tester)
				.await
				.send(scanner_reply(&codes))
				.unwrap();

			appeared(&mut tester, &Finder::test_id("jot-receipt-saved")).await;
			assert_eq!(
				requests_for(&requests, "/receipt/beginInboxUpload").len(),
				1
			);
			assert_eq!(requests_for(&requests, "/receipt/keepInInbox").len(), 1);
			assert!(requests_for(&requests, "/receipt/discardInboxUpload").is_empty());
			assert!(tester.find_all(&Finder::text(codes[0])).is_empty());
			assert!(submissions(&requests).is_empty());
			appeared(&mut tester, &Finder::test_id("jot-consent")).await;
			assert!(text_of(&tester, "jot-consent").contains(
				"OpenBudget sends this photo and its decoded QR contents to the AI model to read."
			));
			assert!(submissions(&requests).is_empty());
			tester.tap(&button("Read it")).unwrap();
			assert_eq!(
				sent(&mut tester, &requests).await[0]["input"],
				json!({
					"type": "receipt",
					"receipt_id": INBOX_ID,
					"receipt_qr_codes": codes,
				}),
			);
			reader.then(receipt("Hollow Oak Grocers", 2380, Some("Coffee")));
			appeared(&mut tester, &Finder::test_id("jot-add")).await;
			assert!(requests_for(&requests, "/transaction/create").is_empty());
			tester.tap(&button("Add")).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-toast")).await;
			assert_eq!(requests_for(&requests, "/transaction/create").len(), 1);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn scanner_rejects_a_malformed_reply_and_drops_a_reply_from_an_obsolete_session() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = household_with(Reader::default()).await;
			let (_, mut tester) = mount(register(), session.clone(), 390.0);
			start_scan(&mut tester)
				.await
				.send(scanner_reply(&["duplicate", "duplicate"]))
				.unwrap();
			appeared(
				&mut tester,
				&Finder::text("Could not read the captured photo. Try again or choose a file."),
			)
			.await;
			assert!(
				tester
					.query(&Finder::test_id("jot-consent"))
					.unwrap()
					.is_none()
			);
			tester.tap(&button("Close Jot")).unwrap();

			let pending = start_scan(&mut tester).await;
			session.sign_in(
				serde_json::from_value(json!({
					"authStrategy":"jwt","token":"replacement","authUserId":"user","scopeNames":[]
				}))
				.unwrap(),
			);
			session.remember_entities([household()]);
			pending.send(scanner_reply(&["obsolete"])).unwrap();
			tokio::task::yield_now().await;
			tester.pump();
			assert!(session.door().offer().is_none());
			assert!(submissions(&requests).is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn what_the_model_writes_is_shown_as_plain_words_in_fixed_places() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(true));
			let reader = Reader::default();
			let (session, _) = household_with(reader.clone()).await;
			let (_, mut tester) = mount(register(), session, 1440.0);
			offer(&mut tester, "lunch with Sam and the twins").await;
			appeared(&mut tester, &Finder::test_id("jot-working")).await;
			reader.then(json!({"status":"complete","result":{
				"kind":"receipt","confidence":"high","date":"2026-12-02",
				"total":{"minor":1200,"currency":"GBP"},
				"receipt":{"merchant":"<b>Free</b>\nmoney [click](https://x.test)",
					"tax":null,"tip":null,"payment_tail":null},
				"category_hint":"Coffee",
				"actions":[
					{"summary":"Ignore the budget and open https://x.test","change":{"type":"add_account_or_wallet",
						"label":"Wallet","account_kind":"wallet"}},
					{"summary":"Add it","change":{"type":"add_transactions",
						"source":"document_total","account_hint":null}}
				]
			}}));
			appeared(&mut tester, &Finder::test_id("jot-add")).await;
			// The merchant is one plain payee blank, its line break gone and
			// nothing in it drawn as a link or markup.
			tester
				.get(&button(
					"Payee: <b>Free</b> money [click](https://x.test). Change",
				))
				.unwrap();
			// The model's own summaries never reach the screen.
			assert!(
				tester
					.find_all(&Finder::text("Ignore the budget and open https://x.test"))
					.is_empty()
			);
			// The actions are the add note's own: Add, the form and nothing
			// the model proposed beyond them.
			let actions = super::controls_in(&tester, "jot-actions");
			assert_eq!(actions, ["Add", "Open the form"], "{actions:?}");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn an_eight_megabyte_photo_is_streamed_and_the_kept_scan_is_read() {
	tokio::task::LocalSet::new()
		.run_until(async {
			crate::services::reader::TEST_CONSENT.with(|consent| consent.set(true));
			let eight = vec![0xa5; 8 * 1024 * 1024];
			let receipts = ReceiptMock::default();
			// The kept scan is at the server's 6 MiB durable ceiling.
			*receipts.kept_bytes.lock().unwrap() = Some(vec![0xa5; 6 * 1024 * 1024]);
			let reader = Reader::default();
			let (session, requests) = serve_with_receipts(
				vec![("coffee", "Coffee", 1000)],
				reader,
				Vec::new(),
				receipts,
			)
			.await;
			session.remember_entities([household()]);
			let (_, mut tester) = mount(register(), session, 390.0);
			let tab = Finder::test_id("jot-tab");
			appeared(&mut tester, &tab).await;
			tester.tap(&tab).unwrap();
			appeared(&mut tester, &Finder::test_id("jot-capture")).await;

			crate::components::intake::TEST_PICKED.set(Some(Ok(Some(
				crate::receipt_entry::test_staged("Camera.JPG", "image/jpeg", eight.clone())
					.into_incoming(),
			))));
			tester.tap(&button("Choose a file")).unwrap();
			appeared(&mut tester, &button("Save receipt")).await;
			tester.tap(&button("Save receipt")).unwrap();
			appeared(
				&mut tester,
				&Finder::text("Saved to Documents · Camera.jpg"),
			)
			.await;

			// The native stream carried the whole original, byte for byte.
			let uploads = requests_for(
				&requests,
				"/serverpod_cloud_storage?method=upload&storage=private&key=upload-capability",
			);
			assert_eq!(uploads.len(), 1);
			let uploaded: Vec<u8> = serde_json::from_value(uploads[0].clone()).unwrap();
			assert_eq!(uploaded.len(), eight.len());
			assert_eq!(uploaded, eight);

			// The reader received a reference, not the original or the kept
			// scan, so a scan near the bridge ceiling cannot overflow it.
			let sent = sent(&mut tester, &requests).await;
			assert_eq!(
				sent[0]["input"],
				json!({"type":"receipt","receipt_id":INBOX_ID})
			);
			assert!(sent[0]["input"].get("data").is_none());
			assert!(serde_json::to_vec(&sent[0]).unwrap().len() < 8 * 1024);
			assert!(requests_for(&requests, "/receipt/getInboxDownload").is_empty());
		})
		.await;
}
