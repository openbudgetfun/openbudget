//! A fine or fee letter, read in Jot from its front and back, tracked, then
//! shown on Fines and fees with its dates, what missing them costs, and
//! what fines cost over the year. The reader and server are scripted here.

use std::sync::Arc;

use chrono::Duration;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;

use super::*;
use crate::services::reader::Material;
use crate::services::reader::MediaType;
use crate::services::reader::TEST_CONSENT;

const SUBMIT: &str = "/api/reader/v1/budgets/01a237d8-0000-7000-8000-00000000a001/jobs";
const FRONT: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF front";
const BACK: &[u8] = b"\x89PNG\r\n\x1a\nback";

fn pcn_example() -> Value {
	include_str!(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../crates/intake/fixtures/notices.jsonl"
	))
	.lines()
	.map(|line| serde_json::from_str::<Value>(line).unwrap())
	.find(|example| example["id"] == "gb-pcn-front-back")
	.unwrap()["expected"]
		.clone()
}

async fn submitted(tester: &mut WidgetTester, requests: &Requests, count: usize) -> Vec<Value> {
	tokio::time::timeout(std::time::Duration::from_secs(3), async {
		while requests_for(requests, SUBMIT).len() < count {
			tokio::time::sleep(std::time::Duration::from_millis(8)).await;
			tester.pump();
		}
	})
	.await
	.expect("the reader was not sent the letter");
	requests_for(requests, SUBMIT)
}

/// Waits until `text` is drawn, on screen or below the fold.
async fn drawn(tester: &mut WidgetTester, text: &str) {
	let quoted = format!("text=Some({text:?})");
	tokio::time::timeout(std::time::Duration::from_secs(3), async {
		while !tester.describe().contains(&quoted) {
			tokio::time::sleep(std::time::Duration::from_millis(8)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{text} missing\n{}", tester.describe()));
}

/// Waits until a drawn text contains `part`.
async fn drawn_part(tester: &mut WidgetTester, part: &str) {
	let quoted = format!("text=Some(\"{part}");
	tokio::time::timeout(std::time::Duration::from_secs(3), async {
		while !tester.describe().contains(&quoted) {
			tokio::time::sleep(std::time::Duration::from_millis(8)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{part} missing\n{}", tester.describe()));
}

fn today() -> chrono::NaiveDate {
	crate::services::entity_today("Europe/London").unwrap()
}

fn wire(day: chrono::NaiveDate) -> String {
	crate::services::notices::wire_date(day)
}

#[tokio::test(flavor = "current_thread")]
async fn a_letter_read_front_then_back_is_tracked_with_what_it_prints() {
	tokio::task::LocalSet::new()
		.run_until(async {
			TEST_CONSENT.with(|consent| consent.set(true));
			let reader = Reader::default();
			let receipts = ReceiptMock::default();
			let (session, requests) = serve_with_receipts(
				vec![("coffee", "Coffee", 1000)],
				reader.clone(),
				Vec::new(),
				receipts.clone(),
			)
			.await;
			session.remember_entities([household()]);
			let (navigation, mut tester) = mount(register(), session.clone(), 390.0);
			appeared(&mut tester, &Finder::test_id("jot-tab")).await;

			crate::components::jot::read(
				&session,
				&navigation,
				Material::File {
					name: "Letter.jpg".into(),
					mime: MediaType::Jpeg,
					bytes: Arc::new(FRONT.to_vec()),
					receipt_qr_codes: Default::default(),
					back: None,
				},
				None,
			);
			let sent = submitted(&mut tester, &requests, 1).await;
			assert_eq!(sent[0]["input"]["mime"], "image/jpeg");
			assert!(sent[0]["input"].get("back").is_none());
			reader.then(json!({"status":"complete","result":pcn_example()}));
			// The letter is tracked as soon as it is read, without a press.
			// The fake's dates are fixed, so the price today depends on the day
			// the test runs; the last price is always shown.
			drawn_part(&mut tester, "After that: £165.00").await;
			let created = requests_for(&requests, "/notice/create");
			assert_eq!(created.len(), 1);
			let draft = &created[0]["draft"];
			assert_eq!(created[0]["entityId"], HOME);
			assert_eq!(draft["kind"], "councilPcn");
			assert_eq!(draft["issuer"], "London Borough of Fernhale");
			assert_eq!(draft["issuedOn"], "2026-12-01T00:00:00.000Z");
			assert_eq!(draft["fullAmountMinor"], 11000);
			assert_eq!(draft["reducedAmountMinor"], 5500);
			assert_eq!(draft["steps"].as_array().map(Vec::len), Some(2));
			assert_eq!(draft["remindByEmail"], true);
			let note = text_of(&tester, "jot-penalty");
			assert!(note.contains("Tracked"), "{note}");
			assert!(
				note.contains("From London Borough of Fernhale, reference FH40021877."),
				"{note}"
			);
			tester.get(&Finder::test_id("jot-warning")).unwrap();
			// Nothing was paid or sent anywhere else.
			assert!(requests_for(&requests, "/transaction/create").is_empty());

			// The back goes with the front, as one letter, and updates the
			// same tracked notice.
			crate::components::intake::TEST_PICKED.set(Some(Ok(Some(
				crate::services::intake::Incoming::File(crate::services::intake::IncomingFile {
					name: "Back.png".into(),
					mime: Some("image/png".into()),
					size: BACK.len() as u64,
					bytes: Some(Arc::new(BACK.to_vec())),
					staged: None,
					receipt_qr_codes: Default::default(),
				}),
			))));
			tester.tap(&button("Add the back")).unwrap();
			let sent = submitted(&mut tester, &requests, 2).await;
			assert_eq!(sent[1]["input"]["mime"], "image/jpeg");
			assert_eq!(sent[1]["input"]["back"]["mime"], "image/png");
			reader.then(json!({"status":"complete","result":pcn_example()}));
			let stop = button("Stop tracking");
			appeared(&mut tester, &stop).await;
			assert!(tester.query(&button("Add the back")).unwrap().is_none());
			assert_eq!(requests_for(&requests, "/notice/create").len(), 2);

			tester.tap(&stop).unwrap();
			appeared(&mut tester, &button("Track and remind me")).await;
			assert_eq!(requests_for(&requests, "/notice/delete").len(), 1);
			assert!(receipts.notices.lock().unwrap().is_empty());

			tester.tap(&button("Track and remind me")).unwrap();
			let steps = button("See the steps");
			appeared(&mut tester, &steps).await;
			tester.tap(&steps).unwrap();
			appeared(&mut tester, &Finder::text("London Borough of Fernhale")).await;
			assert!(matches!(navigation.current(), Route::FinesAndFees(_)));
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn fines_and_fees_show_the_price_today_what_missing_it_costs_and_the_year() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let receipts = ReceiptMock::default();
			let today = today();
			let until = today + Duration::days(8);
			receipts.notices.lock().unwrap().push(json!({
				"id":"notice-1","entityId":HOME,"kind":"councilPcn","status":"open",
				"issuer":"Hackney Council","reference":"HK12345678","currencyCode":"GBP",
				"fullAmountMinor":8000,"issuedOn":wire(today - Duration::days(5)),
				"stages":[
					{"amountMinor":4000,"until":wire(until),"upTo":false},
					{"amountMinor":8000,"until":wire(today + Duration::days(22)),"upTo":false},
					{"amountMinor":12000,"until":null,"upTo":false}
				],
				"deadlines":[
					{"action":"payReduced","dueOn":wire(until),"fromLetter":true},
					{"action":"challenge","dueOn":wire(today + Duration::days(22)),"fromLetter":false}
				],
				"steps":["Pay online with the PCN number."],
				"remindByEmail":true
			}));
			let (session, requests) = serve_with_receipts(
				vec![("coffee", "Coffee", 1000)],
				Reader::default(),
				Vec::new(),
				receipts.clone(),
			)
			.await;
			session.remember_entities([household()]);
			let (_navigation, mut tester) = mount(
				Route::FinesAndFees(crate::routes::FinesAndFees {
					entity_id: HOME.into(),
				}),
				session,
				1440.0,
			);
			appeared(
				&mut tester,
				&Finder::text("Parking penalty from a council · Reference HK12345678"),
			)
			.await;
			let said = crate::services::notices::due_name(until, today);
			tester
				.get(&Finder::text(format!("£40.00 until {said}.")))
				.unwrap();
			tester
				.get(&Finder::text(format!("Missing {said} costs £40.00 more.")))
				.unwrap();
			// One timeline: today's price, the day it rises and each deadline.
			let rises = (until + Duration::days(1)).format("%a %-d %b").to_string();
			tester
				.get(&Finder::aria_role(Role::ListItem, format!("{rises}: Rises to £80.00")))
				.unwrap();
			let by = until.format("%a %-d %b").to_string();
			tester
				.get(&Finder::aria_role(Role::ListItem, format!(
					"{by}: {}",
					crate::services::notices::action_label(openbudget_api::NoticeAction::PayReduced)
				)))
				.unwrap();
			tester.get(&Finder::test_id("notices-upcoming")).unwrap();
			tester
				.get(&Finder::aria_role(Role::ListItem, "Today, £40.00"))
				.unwrap();
			// The timeline keeps its height: one row of stops.
			let line = tester.get(&Finder::text("What happens when")).unwrap();
			let stops = tester
				.get(&Finder::aria_role(Role::List, "What happens when"))
				.unwrap();
			assert!(stops.frame.height < 160.0, "{:?} {:?}", line.frame, stops.frame);
			assert!(
				!tester.find_all(&Finder::text("8 days left")).is_empty(),
				"deadline countdown badge shown"
			);
			tester.get(&Finder::text("1. Pay online with the PCN number.")).unwrap();
			// The year's figures can sit below the fold.
			drawn(&mut tester, "£245.00 on fines and fees in the last 12 months.").await;
			drawn(
				&mut tester,
				"Acting by the first date could have kept up to £70.00, about £5.83 a month.",
			)
			.await;
			drawn(&mut tester, "Letters tracked here have kept £40.00.").await;
			assert_eq!(requests_for(&requests, "/notice/review"), [
				json!({"entityId":HOME,"months":12})
			]);

			tester.tap(&button("Email reminders: on")).unwrap();
			appeared(&mut tester, &button("Email reminders: off")).await;
			tester.tap(&button("I've paid £40.00")).unwrap();
			drawn(
				&mut tester,
				"No letters tracked yet. Scan a parking, speeding or fee letter, front then back, to get its dates.",
			)
			.await;
			let updates = requests_for(&requests, "/notice/update");
			assert_eq!(updates[0]["remindByEmail"], false);
			assert_eq!(updates[1]["status"], "paid");
			assert_eq!(updates[1]["paidMinor"], 4000);
			assert_eq!(updates[1]["paidOn"], wire(today));
		})
		.await;
}
