use std::time::Duration;

use leptoskit::native::Role;
use leptoskit::remember::ScreenState;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_serverpod_client::AuthSuccess;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Environment;
use reactive_graph::owner::Owner;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::net::TcpListener;
use tokio::task::LocalSet;
use tokio::time::sleep;
use tokio::time::timeout;

use super::*;

const DATE: &str = "2026-11-29T00:00:00.000Z";
const PATH: &str = "/budgets/book/books/journals/new/receipt";
const CHOOSER: &str = "/budgets/book/books/journals/new";
const DETAIL: &str = "/budgets/book/books/journals/recorded";
const UPLOAD: &str = "/serverpod_cloud_storage?method=upload&storage=private&path=receipts%2Fbook%2Foriginal&key=upload-only";
const WAIT: Duration = Duration::from_secs(3);

#[tokio::test(flavor = "current_thread")]
async fn corrects_a_suggestion_before_saving_a_draft_with_the_selected_original() {
	LocalSet::new().run_until(async {
		let (mut ui, nav, api) = mount().await;
		load_books(&api).await;
		shown(&mut ui, "Choose a file").await;

		let pdf = b"%PDF-1.4\n% Synthetic receipt\n%%EOF\n".to_vec();
		selected(SelectedFile::new("Receipt.pdf".into(), pdf.clone()).map(Some));
		press(&mut ui, "Choose a file");
		shown(&mut ui, "Receipt.pdf").await;
		assert!(timeout(Duration::from_millis(35), api.accept()).await.is_err());
		press(&mut ui, "Read with OpenBudget server");
		rpc(&api, "/receipt/beginUpload", json!({"entityId":"book", "fileName":"Receipt.pdf", "mimeType":"application/pdf", "sizeBytes":pdf.len()}), json!({"receiptId":"original", "uploadDescription":json!({"type":"binary", "url":format!("http://localhost{UPLOAD}")}).to_string()})).await;
		respond(&api, UPLOAD, &pdf, b"true", false).await;
		rpc(&api, "/receipt/extract", json!({"entityId":"book", "receiptId":"original"}), json!({
			"date":"2026-11-29", "details":{"currencyCode":"GBP", "totalMinor":2400,"lines":["Total: GBP 24.00"]}
		})).await;
		shown(&mut ui, "Review receipt details").await;
		assert!(ui.query_by_text("Receipt text").unwrap().is_none());
		assert!(ui.query_by_text("29 Nov 2026").unwrap().is_some());
		ui.resize(390.0, 844.0).unwrap();
		let scroll = ui.find(&Finder::test_id("receipt-scroll")).unwrap();
		assert!(scroll.frame.height > 0.0 && scroll.frame.height <= 844.0);
		ui.resize(390.0, 1700.0).unwrap();
		ui.enter_text(&Finder::label("Total paid"), "29.00").unwrap();
		press(&mut ui, "Paid from");
		press(&mut ui, "100 Cash");
		press(&mut ui, "Spending category");
		press(&mut ui, "200 Supplies");
		press(&mut ui, "Save draft with receipt");
		let line = |id, debit, credit| json!({
			"__className__":"JournalLineInput", "ledgerAccountId":id, "debitMinor":debit, "creditMinor":credit,
			"currencyCode":"GBP", "baseDebitMinor":debit, "baseCreditMinor":credit, "fxRate":"1", "fxRateSource":"identity",
		});
		rpc(&api, "/receipt/saveDraft", json!({"entityId":"book", "receiptId":"original", "date":DATE,
			"lines":[line("supplies",2900,0),line("cash",0,2900)],
			"review":{"currencyCode":"GBP","totalMinor":2900,"supplier":null,"netMinor":null,"taxMinor":null,"lines":["Total: GBP 24.00"]}
		}), json!({"id":"saved","entityId":"book","date":DATE,"reference":"","status":"draft","source":"manual"})).await;
		timeout(WAIT, async {
			while nav.current().href().as_str() != "/budgets/book/books/journals/saved" {
				sleep(Duration::from_millis(5)).await;
				ui.pump();
			}
		}).await.unwrap();
	}).await;
}

#[tokio::test(flavor = "current_thread")]
async fn chooser_opens_the_receipt_child_and_cancels_back_to_the_same_budget() {
	LocalSet::new()
		.run_until(async {
			let (mut ui, nav, _) = mount_at(CHOOSER).await;
			shown(&mut ui, "Choose a bank transaction").await;
			shown(&mut ui, "Enter manually").await;
			press(&mut ui, "Add a receipt");
			button_shown(&mut ui, "Back to Add entry").await;
			assert_eq!(nav.current().href().as_str(), PATH);
			press(&mut ui, "Back to Add entry");
			assert_eq!(nav.current().href().as_str(), CHOOSER);
			assert!(!nav.back());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn manual_details_take_precedence_over_an_inflight_server_suggestion() {
	LocalSet::new()
		.run_until(async {
			let (mut ui, _, api) = mount().await;
			load_books(&api).await;
			shown(&mut ui, "Choose a file").await;
			let pdf = b"%PDF-1.4\n% Synthetic receipt\n%%EOF\n".to_vec();
			selected(SelectedFile::new("Receipt.pdf".into(), pdf.clone()).map(Some));
			press(&mut ui, "Choose a file");
			shown(&mut ui, "Receipt.pdf").await;
			press(&mut ui, "Read with OpenBudget server");
			complete_upload(&api, &pdf).await;
			shown(&mut ui, "Reading the receipt…").await;
			respond_before_reply(
			&api,
			"/receipt/extract",
			br#"{"entityId":"book","receiptId":"original"}"#,
			br#"{"details":{"supplier":"Late supplier","currencyCode":"GBP","totalMinor":2400}}"#,
			true,
			|| {
				press(&mut ui, "Enter details");
				ui.enter_text(&Finder::label("Supplier"), "Reviewed supplier").unwrap();
			},
		).await;
			let save = Finder::aria_role(Role::Button, "Save draft with receipt");
			timeout(WAIT, async {
				while ui.find(&save).unwrap().props.enabled == Some(false) {
					sleep(Duration::from_millis(5)).await;
					ui.pump();
				}
			})
			.await
			.unwrap();
			assert_eq!(
				ui.find(&Finder::label("Supplier"))
					.unwrap()
					.props
					.value
					.as_deref(),
				Some("Reviewed supplier")
			);
			let today = entity_today("Europe/London").unwrap();
			shown(&mut ui, &format!("{}", today.format("%-d %b %Y"))).await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn attaching_reopens_the_same_recorded_entry_with_the_original() {
	LocalSet::new().run_until(async {
		let (mut ui, nav, api) = mount_at(DETAIL).await;
		load_recorded_entry(&api, json!([])).await;
		shown(&mut ui, "Attach a receipt").await;
		press(&mut ui, "Attach a receipt");
		button_shown(&mut ui, "Back to Book entry").await;
		assert_eq!(nav.current().href().as_str(), format!("{PATH}?journal_id=recorded"));
		rpc(&api, "/entity/get", json!({"entityId":"book"}), book()).await;
		rpc(&api, "/receipt/listForJournal", json!({"entityId":"book", "journalId":"recorded"}), json!([])).await;
		shown(&mut ui, "Choose a file").await;
		let pdf = b"%PDF-1.4\n% Synthetic receipt\n%%EOF\n".to_vec();
		selected(SelectedFile::new("Receipt.pdf".into(), pdf.clone()).map(Some));
		press(&mut ui, "Choose a file");
		shown(&mut ui, "Receipt.pdf").await;
		assert!(ui.query_by_text("Read with OpenBudget server").unwrap().is_none());
		press(&mut ui, "Attach receipt");
		complete_upload(&api, &pdf).await;
		let receipt = json!({"id":"original", "fileName":"Receipt.pdf", "mimeType":"application/pdf", "sizeBytes":pdf.len()});
		rpc(&api, "/receipt/attach", json!({"entityId":"book", "journalId":"recorded", "receiptId":"original"}), receipt.clone()).await;
		// The receipt page's back button also reads "Book entry", so wait for
		// the entry's own heading.
		role_shown(&mut ui, Role::Heading, "Book entry").await;
		assert_eq!(nav.current().href().as_str(), DETAIL);
		load_recorded_entry(&api, json!([receipt])).await;
		shown(&mut ui, "Receipt.pdf").await;
		ui.find(&Finder::aria_role(Role::Button, "Download Receipt.pdf")).unwrap();
		assert!(!nav.back());
	}).await;
}

async fn complete_upload(api: &TcpListener, pdf: &[u8]) {
	rpc(api, "/receipt/beginUpload", json!({"entityId":"book", "fileName":"Receipt.pdf", "mimeType":"application/pdf", "sizeBytes":pdf.len()}), json!({"receiptId":"original", "uploadDescription":json!({"type":"binary", "url":format!("http://localhost{UPLOAD}")}).to_string()})).await;
	respond(api, UPLOAD, pdf, b"true", false).await;
}

#[tokio::test(flavor = "current_thread")]
async fn cancelling_the_picker_or_leaving_after_selection_does_not_upload() {
	LocalSet::new()
		.run_until(async {
			let (mut ui, nav, api) = mount().await;
			load_books(&api).await;
			shown(&mut ui, "Choose a file").await;
			selected(Ok(None));
			press(&mut ui, "Choose a file");
			shown(&mut ui, "Choose a file").await;
			assert!(
				timeout(Duration::from_millis(35), api.accept())
					.await
					.is_err()
			);

			let bytes = b"%PDF-1.4\n% Synthetic receipt\n%%EOF\n".to_vec();
			selected(SelectedFile::new("Receipt.pdf".into(), bytes).map(Some));
			press(&mut ui, "Choose a file");
			shown(&mut ui, "Receipt.pdf").await;
			let mut oversized =
				vec![0; openbudget_serverpod_client::receipt::MAX_RECEIPT_BYTES + 1];
			oversized[..3].copy_from_slice(b"\xff\xd8\xff");
			selected(SelectedFile::new("Large photo.jpg".into(), oversized).map(Some));
			press(&mut ui, "Choose a different file");
			shown(&mut ui, "Choose a receipt up to 12 MB.").await;
			assert!(ui.query_by_text("Receipt.pdf").unwrap().is_some());
			assert!(ui.query_by_text("Enter details").unwrap().is_some());
			press(&mut ui, "Back to Add entry");
			assert_eq!(
				nav.current().href().as_str(),
				"/budgets/book/books/journals/new"
			);
			assert!(
				timeout(Duration::from_millis(35), api.accept())
					.await
					.is_err()
			);
		})
		.await;
}

fn selected(file: Result<Option<SelectedFile>, &'static str>) {
	files::TEST_PICKED.with(|picked| picked.replace(Some(file)));
}

#[tokio::test(flavor = "current_thread")]
async fn a_late_local_result_cannot_overwrite_manual_entry_or_reopen_a_cancelled_flow() {
	LocalSet::new()
		.run_until(async {
			for exit in [false, true] {
				let (mut ui, nav, api, result) = pending_local_read().await;
				if exit {
					press(&mut ui, "Back to Add entry");
				} else {
					press(&mut ui, "Enter details");
					ui.enter_text(&Finder::label("Supplier"), "Reviewed supplier")
						.unwrap();
				}
				let _ = result.send(gemma::ReceiptSuggestion {
					merchant: Some("Late supplier".into()),
					currency_code: Some("GBP".into()),
					total_minor: Some(2400),
					inference_ms: 105_000,
				});
				tokio::task::yield_now().await;
				ui.pump();
				if exit {
					assert_eq!(
						nav.current().href().as_str(),
						"/budgets/book/books/journals/new"
					);
					assert!(
						ui.query_by_text("Review receipt details")
							.unwrap()
							.is_none()
					);
					assert!(
						timeout(Duration::from_millis(35), api.accept())
							.await
							.is_err()
					);
				} else {
					assert_eq!(nav.current().href().as_str(), PATH);
					let supplier = ui.find(&Finder::label("Supplier")).unwrap();
					assert_eq!(supplier.props.value.as_deref(), Some("Reviewed supplier"));
					assert!(
						timeout(Duration::from_millis(35), api.accept())
							.await
							.is_err()
					);
				}
			}
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn empty_local_suggestions_open_editable_manual_details() {
	LocalSet::new()
		.run_until(async {
			let (mut ui, _, api, result) = pending_local_read().await;
			result
				.send(gemma::ReceiptSuggestion {
					merchant: None,
					total_minor: None,
					currency_code: None,
					inference_ms: 105_000,
				})
				.unwrap();
			shown(
				&mut ui,
				"No suggestions are available. Enter the details you can read.",
			)
			.await;
			ui.enter_text(&Finder::label("Total paid"), "12.40")
				.unwrap();
			assert!(
				ui.query_by_text("Save draft with receipt")
					.unwrap()
					.is_some()
			);
			assert!(
				timeout(Duration::from_millis(35), api.accept())
					.await
					.is_err()
			);
		})
		.await;
}

async fn pending_local_read() -> (
	WidgetTester,
	Navigation,
	TcpListener,
	futures::channel::oneshot::Sender<gemma::ReceiptSuggestion>,
) {
	let (send, receive) = futures::channel::oneshot::channel();
	TEST_LOCAL_READ.with(|read| read.replace(Some(receive)));
	let (mut ui, nav, api) = mount().await;
	load_books(&api).await;
	shown(&mut ui, "Choose a file").await;
	selected(SelectedFile::new("Receipt photo.jpg".into(), b"\xff\xd8\xff\xd9".to_vec()).map(Some));
	press(&mut ui, "Choose a file");
	shown(&mut ui, "Read on this device").await;
	press(&mut ui, "Read on this device");
	shown(&mut ui, "Reading the receipt on this device…").await;
	tokio::task::yield_now().await;
	assert!(
		timeout(Duration::from_millis(35), api.accept())
			.await
			.is_err()
	);
	(ui, nav, api, send)
}

async fn mount() -> (WidgetTester, Navigation, TcpListener) {
	mount_at(PATH).await
}

async fn mount_at(path: &str) -> (WidgetTester, Navigation, TcpListener) {
	let (ui, nav, api, _) = mount_signed_in(path).await;
	(ui, nav, api)
}

async fn mount_signed_in(path: &str) -> (WidgetTester, Navigation, TcpListener, session::Session) {
	let api = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let origin = format!("http://{}", api.local_addr().unwrap());
	let session = session::Session::new(Client::new(Environment::Dev, Some(&origin)).unwrap());
	session.sign_in(AuthSuccess {
		auth_strategy: "jwt".into(),
		token: "test-token".into(),
		token_expires_at: None,
		refresh_token: None,
		auth_user_id: "owner".into(),
		scope_names: Vec::new(),
	});
	let nav = Navigation::new(Route::parse(path).unwrap());
	let render = nav.clone();
	let owner = Owner::new();
	let state = owner.with(ScreenState::new);
	let installed = session.clone();
	let ui = WidgetTester::new(
		move || {
			owner.with(|| {
				state.provide();
				session::install(Ok(installed.clone()));
				state.build(|| render.render())
			})
		},
		390.0,
		1700.0,
	)
	.unwrap();
	(ui, nav, api, session)
}

async fn load_books(api: &TcpListener) {
	rpc(api, "/entity/get", json!({"entityId":"book"}), book()).await;
	rpc(
		api,
		"/ledger/listAccounts",
		json!({"entityId":"book", "includeArchived":false}),
		json!([
			{"id":"cash","entityId":"book","code":"100","name":"Cash","type":"asset"},
			{"id":"supplies","entityId":"book","code":"200","name":"Supplies","type":"expense"},
		]),
	)
	.await;
}

fn book() -> Value {
	json!({
		"id":"book", "ownerId":"owner", "name":"Studio", "kind":"company", "countryCode":"GB", "baseCurrencyCode":"GBP", "timeZone":"Europe/London",
		"accountingMode":"ledger", "fiscalYearEndMonth":12, "fiscalYearEndDay":31, "includeInNetWorth":true, "sortOrder":0, "createdAt":DATE, "updatedAt":DATE,
	})
}

async fn load_recorded_entry(api: &TcpListener, receipts: Value) {
	rpc(api, "/ledger/listJournals", json!({"entityId":"book","limit":100,"cursor":null}), json!([{
		"id":"recorded", "entityId":"book", "date":DATE, "reference":"", "status":"posted", "source":"manual"
	}])).await;
	rpc(
		api,
		"/ledger/listAccounts",
		json!({"entityId":"book", "includeArchived":true}),
		json!([]),
	)
	.await;
	rpc(
		api,
		"/ledger/getLockDate",
		json!({"entityId":"book"}),
		Value::Null,
	)
	.await;
	rpc(
		api,
		"/entity/list",
		json!({"includeArchived":true}),
		json!([book()]),
	)
	.await;
	rpc(
		api,
		"/ledger/listJournalLines",
		json!({"journalId":"recorded"}),
		json!([]),
	)
	.await;
	rpc(
		api,
		"/receipt/listForJournal",
		json!({"entityId":"book", "journalId":"recorded"}),
		receipts,
	)
	.await;
}

fn press(ui: &mut WidgetTester, label: &str) {
	ui.tap(&Finder::aria_role(Role::Button, label)).unwrap();
}

async fn shown(ui: &mut WidgetTester, label: &str) {
	timeout(WAIT, async {
		while ui.query_by_text(label).unwrap().is_none() {
			sleep(Duration::from_millis(5)).await;
			ui.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{label} not rendered\n{}", ui.describe()));
}

/// Waits for the button named `name`, whose visible label may differ.
async fn button_shown(ui: &mut WidgetTester, name: &str) {
	role_shown(ui, Role::Button, name).await;
}

/// Waits for an element with `role` named `name`.
async fn role_shown(ui: &mut WidgetTester, role: Role, name: &str) {
	timeout(WAIT, async {
		while ui.query(&Finder::aria_role(role, name)).unwrap().is_none() {
			sleep(Duration::from_millis(5)).await;
			ui.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{name} not rendered\n{}", ui.describe()));
}

async fn rpc(api: &TcpListener, path: &str, expected: Value, response: Value) {
	respond(
		api,
		path,
		&serde_json::to_vec(&expected).unwrap(),
		&serde_json::to_vec(&response).unwrap(),
		true,
	)
	.await;
}

async fn respond(api: &TcpListener, path: &str, expected: &[u8], response: &[u8], rpc: bool) {
	respond_before_reply(api, path, expected, response, rpc, || {}).await;
}

async fn respond_before_reply(
	api: &TcpListener,
	path: &str,
	expected: &[u8],
	response: &[u8],
	rpc: bool,
	before_reply: impl FnOnce(),
) {
	timeout(WAIT, async {
		let (socket, _) = api.accept().await.unwrap();
		let mut reader = BufReader::new(socket);
		let mut line = String::new();
		reader.read_line(&mut line).await.unwrap();
		assert_eq!(line.trim_end(), format!("POST {path} HTTP/1.1"));
		let mut length = 0;
		let mut authorization = None;
		loop {
			line.clear();
			assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
			if line == "\r\n" {
				break;
			}
			let (key, value) = line.split_once(':').unwrap();
			if key.eq_ignore_ascii_case("content-length") {
				length = value.trim().parse().unwrap();
			}
			if key.eq_ignore_ascii_case("authorization") {
				authorization = Some(value.trim().to_owned());
			}
		}
		let mut body = vec![0; length];
		reader.read_exact(&mut body).await.unwrap();
		if rpc {
			assert_eq!(authorization.as_deref(), Some("Bearer test-token"));
			assert_eq!(
				serde_json::from_slice::<Value>(&body).unwrap(),
				serde_json::from_slice::<Value>(expected).unwrap()
			);
		} else {
			assert!(authorization.is_none());
			assert_eq!(body, expected);
		}
		before_reply();
		let mut socket = reader.into_inner();
		socket
			.write_all(
				format!(
					"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
					response.len()
				)
				.as_bytes(),
			)
			.await
			.unwrap();
		socket.write_all(response).await.unwrap();
	})
	.await
	.unwrap_or_else(|_| panic!("request to {path} did not arrive"));
}

#[tokio::test(flavor = "current_thread")]
async fn a_receipt_from_the_file_door_opens_already_chosen_and_uploads_nothing() {
	LocalSet::new()
		.run_until(async {
			let (mut ui, nav, api, session) = mount_signed_in(CHOOSER).await;
			let generation = session.generation();
			let receipt = |name: &str| {
				let bytes = b"%PDF-1.4\n% Synthetic taxi receipt\n%%EOF\n".to_vec();
				crate::services::intake::Receipt {
					name: name.into(),
					mime: "application/pdf",
					size: bytes.len() as u64,
					bytes: Some(std::sync::Arc::new(bytes)),
					staged: None,
					receipt_qr_codes: Default::default(),
				}
			};
			// A hand-over from another session is not taken.
			hand_over(&nav, "book", generation + 1, receipt("Stale.pdf"));
			ui.pump();
			assert_eq!(nav.current().href().as_str(), PATH);
			load_books(&api).await;
			shown(&mut ui, "Choose a file").await;
			assert!(ui.query_by_text("Stale.pdf").unwrap().is_none());

			press(&mut ui, "Back to Add entry");
			hand_over(&nav, "book", generation, receipt("Taxi receipt.pdf"));
			ui.pump();
			assert_eq!(nav.current().href().as_str(), PATH);
			load_books(&api).await;
			shown(&mut ui, "Taxi receipt.pdf").await;
			// The person still chooses how to read it, and nothing is sent.
			shown(&mut ui, "Enter details").await;
			assert!(
				timeout(Duration::from_millis(35), api.accept())
					.await
					.is_err()
			);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn an_eight_megabyte_photo_is_streamed_into_the_editable_review() {
	LocalSet::new()
		.run_until(async {
			let (mut ui, _, api) = mount().await;
			load_books(&api).await;
			shown(&mut ui, "Choose a file").await;

			let photo = vec![0xff; 8 * 1024 * 1024];
			files::TEST_PICKED.set(Some(Ok(Some(
				crate::receipt_entry::test_staged("Camera.JPG", "image/jpeg", photo.clone()),
			))));
			press(&mut ui, "Choose a file");
			shown(&mut ui, "JPEG image · 8.0 MB · not saved yet").await;

			press(&mut ui, "Read with OpenBudget server");
			rpc(
				&api,
				"/receipt/beginUpload",
				json!({"entityId":"book", "fileName":"Camera.JPG", "mimeType":"image/jpeg", "sizeBytes":photo.len()}),
				json!({"receiptId":"original", "uploadDescription":json!({"type":"binary", "url":format!("http://localhost{UPLOAD}")}).to_string()}),
			)
			.await;
			respond(&api, UPLOAD, &photo, b"true", false).await;
			rpc(
				&api,
				"/receipt/extract",
				json!({"entityId":"book", "receiptId":"original"}),
				json!({
					"date":"2026-11-29",
					"details":{"currencyCode":"GBP", "totalMinor":2400,
						"lines":["Total: GBP 24.00"]}
				}),
			)
			.await;
			shown(&mut ui, "Review receipt details").await;
			ui.enter_text(&Finder::label("Total paid"), "29.00").unwrap();
			press(&mut ui, "Paid from");
			press(&mut ui, "100 Cash");
			press(&mut ui, "Spending category");
			press(&mut ui, "200 Supplies");
			assert!(ui.query_by_text("Receipt text").unwrap().is_none());
		})
		.await;
}
