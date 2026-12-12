//! Documents: scanning pages into one PDF, saving it, and attaching it to
//! the transaction the server suggests or one found by search.

use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;

use super::*;
use crate::components::calm_forms::press_enter_in;
use crate::documents::capture::Source;
use crate::documents::capture::TEST_PAGES;
use crate::documents::capture::TEST_SOURCES;
use crate::documents::tests::photo;

const UPLOAD: &str = "/serverpod_cloud_storage?method=upload&storage=private&key=upload-capability";

async fn documents(
	receipts: ReceiptMock,
) -> (session::Session, Requests, Navigation, WidgetTester) {
	TEST_SOURCES.with_borrow_mut(Vec::clear);
	TEST_PAGES.with_borrow_mut(std::collections::VecDeque::clear);
	let (session, requests) = serve_with_receipts(
		vec![("coffee", "Coffee", 1000)],
		Reader::default(),
		Vec::new(),
		receipts,
	)
	.await;
	session.remember_entities([household()]);
	let (navigation, mut tester) = mount(
		Route::InboxReceipts(crate::routes::InboxReceipts {
			entity_id: HOME.into(),
		}),
		session.clone(),
		390.0,
	);
	appeared(&mut tester, &button("Scan pages")).await;
	settle(&mut tester).await;
	(session, requests, navigation, tester)
}

/// The pages of a PDF the app wrote, by counting its page objects.
fn page_count(pdf: &[u8]) -> usize {
	pdf.windows(b"/Type /Page /Parent".len())
		.filter(|window| *window == b"/Type /Page /Parent")
		.count()
}

fn uploaded(requests: &Requests) -> Vec<u8> {
	let bodies = requests_for(requests, UPLOAD);
	assert_eq!(bodies.len(), 1, "one PDF is uploaded");
	serde_json::from_value(bodies[0].clone()).unwrap()
}

fn page_rows(tester: &WidgetTester) -> usize {
	tester.find_all(&Finder::test_id("documents-page")).len()
}

#[tokio::test(flavor = "current_thread")]
async fn pages_scanned_one_by_one_are_saved_as_one_pdf_and_attached_as_suggested() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let receipts = ReceiptMock::default();
			*receipts.reading.lock().unwrap() = Some(json!({
				"supplier": "Tesco",
				"date": "2026-11-29T00:00:00.000Z",
				"totalMinor": 2450,
				"currencyCode": "GBP",
				"suggestions": [{
					"transactionId": "tesco",
					"label": "Tesco",
					"date": "2026-11-28T00:00:00.000Z",
					"amountMinor": -2450,
					"currencyCode": "GBP",
					"amountMatches": true,
					"daysApart": 1,
					"nameMatches": true
				}]
			}));
			let (_session, requests, _navigation, mut tester) = documents(receipts.clone()).await;

			// The first page, then a cancelled camera, then two photos at once.
			TEST_PAGES.with_borrow_mut(|pages| {
				pages.push_back(Ok(vec![photo(300, 400)]));
				pages.push_back(Ok(Vec::new()));
				pages.push_back(Ok(vec![photo(400, 300), photo(200, 200)]));
			});
			tester.tap(&button("Scan pages")).unwrap();
			appeared(&mut tester, &Finder::text("Page 1")).await;
			tester.get(&Finder::text("1 page")).unwrap();
			tester.tap(&button("Add a page")).unwrap();
			settle(&mut tester).await;
			assert_eq!(page_rows(&tester), 1);
			tester.tap(&button("Add photos")).unwrap();
			appeared(&mut tester, &Finder::text("Page 3")).await;
			tester.get(&Finder::text("3 pages")).unwrap();
			assert_eq!(
				TEST_SOURCES.take(),
				[Source::Camera, Source::Camera, Source::Photos]
			);

			// Move the square page first, retake the old first page, and drop
			// the landscape one.
			assert_eq!(
				tester
					.get(&button("Move page 1 earlier"))
					.unwrap()
					.props
					.enabled,
				Some(false)
			);
			tester.tap(&button("Move page 3 earlier")).unwrap();
			tester.tap(&button("Move page 2 earlier")).unwrap();
			settle(&mut tester).await;
			TEST_PAGES.with_borrow_mut(|pages| pages.push_back(Ok(vec![photo(600, 800)])));
			tester.tap(&button("Retake page 2")).unwrap();
			settle(&mut tester).await;
			tester.tap(&button("Remove page 3")).unwrap();
			tester.tap(&button("Turn page 1")).unwrap();
			appeared(&mut tester, &Finder::text("2 pages")).await;
			// A file that is not a photo says so and changes nothing.
			TEST_PAGES.with_borrow_mut(|pages| pages.push_back(Ok(vec![b"%PDF-1.4".to_vec()])));
			tester.tap(&button("Add photos")).unwrap();
			appeared(
				&mut tester,
				&Finder::text(
					"That file is not a photo that can be a page. Use the camera or choose a JPEG or PNG.",
				),
			)
			.await;
			tester.get(&Finder::text("2 pages")).unwrap();

			tester
				.enter_text(&Finder::test_id("documents-name"), "Weekly shop")
				.unwrap();
			tester.tap(&button("Save 2 pages as one PDF")).unwrap();
			appeared(&mut tester, &Finder::text("Saved Weekly shop")).await;

			let pdf = uploaded(&requests);
			assert!(pdf.starts_with(b"%PDF-1.4"));
			assert_eq!(page_count(&pdf), 2);
			let begun = requests_for(&requests, "/receipt/beginInboxUpload");
			assert_eq!(begun[0]["fileName"], "Weekly shop.pdf");
			assert_eq!(begun[0]["mimeType"], "application/pdf");
			assert_eq!(begun[0]["sizeBytes"], pdf.len());
			assert_eq!(
				requests_for(&requests, "/receipt/keepInInbox"),
				[json!({
					"entityId": HOME,
					"receiptId": INBOX_ID,
					"title": "Weekly shop",
					"pageCount": 2
				})]
			);
			tester.get(&Finder::text("Weekly shop")).unwrap();

			// The saved scan opens with the server's suggestion and why.
			appeared(&mut tester, &Finder::text("Tesco · -£24.50 · 28 Nov 2026")).await;
			tester
				.get(&Finder::text("same amount, same name, 1 day apart"))
				.unwrap();
			tester.get(&Finder::text("Attach to Tesco")).unwrap();
			tester.tap(&button("Attach to Tesco")).unwrap();
			appeared(&mut tester, &Finder::text("Attached to")).await;
			appeared(
				&mut tester,
				&Finder::text("Transaction tesco · -£24.50 · 28 Nov 2026"),
			)
			.await;
			assert_eq!(
				requests_for(&requests, "/document/link"),
				[json!({
					"entityId": HOME,
					"documentId": INBOX_ID,
					"transactionId": "tesco",
					"suggested": true
				})]
			);
			// The suggestion it accepted is gone, and nothing else is offered.
			assert!(tester.query(&button("Attach to Tesco")).unwrap().is_none());
			assert_eq!(requests_for(&requests, "/document/suggest").len(), 1);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_document_is_found_by_search_attached_renamed_and_deleted() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let receipts = ReceiptMock::default();
			*receipts.kept.lock().unwrap() = Some(json!({
				"id": INBOX_ID,
				"fileName": "Letter.pdf",
				"mimeType": "application/pdf",
				"sizeBytes": 2048,
				"keptAt": "2026-12-04T09:00:00.000Z",
				"pageCount": 2,
				"linkCount": 0
			}));
			*receipts.found.lock().unwrap() = vec![json!({
				"transaction": {
					"id": "insurer", "accountId": "everyday", "date": "2026-11-02T00:00:00.000Z",
					"amountMinor": -31_200, "revision": 0
				},
				"accountCurrencyCode": "GBP",
				"accountName": "Everyday",
				"payeeName": "Car insurer",
				"lines": []
			})];
			let (_session, requests, _navigation, mut tester) = documents(receipts.clone()).await;
			appeared(&mut tester, &Finder::text("Letter.pdf")).await;
			tester
				.get(&Finder::text("4 Dec 2026 · 2 pages · Not attached yet"))
				.unwrap();

			// Reading fails once; a retry finds nothing to suggest.
			tester.tap(&button("Attach or rename Letter.pdf")).unwrap();
			let failed = Finder::text("Could not look for matching transactions. Try again.");
			appeared(&mut tester, &failed).await;
			*receipts.reading.lock().unwrap() = Some(json!({"suggestions": []}));
			tester.tap(&button("Retry")).unwrap();
			appeared(
				&mut tester,
				&Finder::text("No matching transaction found. Search for it below."),
			)
			.await;

			tester
				.enter_text(&Finder::test_id("documents-search"), "insur")
				.unwrap();
			press_enter_in(&mut tester, "Find a transaction");
			appeared(
				&mut tester,
				&Finder::text("Car insurer · -£312.00 · 2 Nov 2026"),
			)
			.await;
			let query = &requests_for(&requests, "/transaction/list")
				.into_iter()
				.find(|body| body["query"]["search"].is_string())
				.unwrap()["query"];
			assert_eq!(query["search"], "insur");
			assert_eq!(query["limit"], 10);
			tester.get(&Finder::text("Attach to Car insurer")).unwrap();
			tester.tap(&button("Attach to Car insurer")).unwrap();
			appeared(&mut tester, &button("Remove from Transaction insurer")).await;
			assert_eq!(
				requests_for(&requests, "/document/link")[0]["suggested"],
				false
			);
			tester
				.get(&Finder::text("4 Dec 2026 · 2 pages · Attached to 1 item"))
				.unwrap();
			tester
				.tap(&button("Remove from Transaction insurer"))
				.unwrap();
			gone(&mut tester, &button("Remove from Transaction insurer")).await;
			assert_eq!(
				requests_for(&requests, "/document/unlink"),
				[json!({
					"entityId": HOME,
					"linkId": "link-1"
				})]
			);

			tester.tap(&button("Rename")).unwrap();
			tester
				.enter_text(&Finder::test_id("documents-rename"), "Insurance renewal")
				.unwrap();
			tester.tap(&button("Save name")).unwrap();
			appeared(&mut tester, &Finder::text("Insurance renewal")).await;
			assert_eq!(
				requests_for(&requests, "/document/rename"),
				[json!({
					"entityId": HOME,
					"documentId": INBOX_ID,
					"title": "Insurance renewal"
				})]
			);

			tester.tap(&button("Delete")).unwrap();
			tester.tap(&button("Keep it")).unwrap();
			tester.tap(&button("Delete")).unwrap();
			tester.tap(&button("Delete for good")).unwrap();
			gone(&mut tester, &Finder::text("Insurance renewal")).await;
			assert_eq!(
				requests_for(&requests, "/document/delete"),
				[json!({
					"entityId": HOME,
					"documentId": INBOX_ID
				})]
			);
			crate::components::calm::assert_disabled_controls_say_why(&tester);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_save_keeps_every_page_and_a_discard_returns_to_the_list() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let receipts = ReceiptMock::default();
			receipts
				.lose_keep_reply
				.store(true, std::sync::atomic::Ordering::SeqCst);
			let (_session, requests, _navigation, mut tester) = documents(receipts).await;
			TEST_PAGES.with_borrow_mut(|pages| {
				pages.push_back(Ok(vec![photo(100, 140), photo(100, 140)]));
			});
			tester.tap(&button("Add photos")).unwrap();
			appeared(&mut tester, &Finder::text("2 pages")).await;
			tester.tap(&button("Save 2 pages as one PDF")).unwrap();
			appeared(
				&mut tester,
				&Finder::text("Could not save the scan. Your pages are still here: try again."),
			)
			.await;
			assert_eq!(page_rows(&tester), 2);
			tester.tap(&button("Save 2 pages as one PDF")).unwrap();
			let today = crate::services::entity_today("Europe/London").unwrap();
			appeared(
				&mut tester,
				&Finder::text(format!("Saved Scan {today}.pdf")),
			)
			.await;
			assert_eq!(requests_for(&requests, "/receipt/keepInInbox").len(), 2);

			TEST_PAGES.with_borrow_mut(|pages| pages.push_back(Ok(vec![photo(10, 10)])));
			tester.tap(&button("Scan pages")).unwrap();
			appeared(&mut tester, &Finder::text("Page 1")).await;
			// With every page removed there is nothing to save.
			tester.tap(&button("Remove page 1")).unwrap();
			gone(&mut tester, &Finder::text("Page 1")).await;
			assert!(
				tester
					.query(&Finder::test_id("documents-save"))
					.unwrap()
					.is_none()
			);
			tester.tap(&button("Discard scan")).unwrap();
			appeared(&mut tester, &button("Scan pages")).await;
			assert!(tester.query(&Finder::text("Page 1")).unwrap().is_none());
		})
		.await;
}

#[allow(dead_code)]
fn _value(_: Value) {}
