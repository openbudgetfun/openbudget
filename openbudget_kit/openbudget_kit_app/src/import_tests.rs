//! Bringing a budget over from another app, against a stub server: YNAB
//! through a token that is sent only to read the plan, exported files sent
//! in base64 parts, a preview before anything is written, and applying in
//! steps until the server says it is done.

use std::sync::Arc;

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::AppImport;
use crate::routes::More;
use crate::test_api::*;

const IMPORT_ID: &str = "0193a3c2-0000-7000-8000-000000000001";

impl Fixture {
	/// Asserts the screen sends nothing more, answering the reads a wide
	/// window's sidebar makes on its own.
	async fn settled(&mut self) {
		loop {
			match tokio::time::timeout(std::time::Duration::from_millis(80), self.requests.recv())
				.await
			{
				Ok(Some(request)) if request.path == "account/list" => request.reply(json!([])),
				Ok(Some(request)) => panic!("unexpected request to {}", request.path),
				_ => return,
			}
		}
	}

	/// The next request to `dataImport/{method}`, which must carry this
	/// body. Reads the screen's shell makes on its own are answered empty.
	async fn import(&mut self, method: &str, body: Value) -> Request {
		loop {
			let request = self.next().await;
			if request.path == "account/list" {
				request.reply(json!([]));
				continue;
			}
			assert_eq!(request.path, format!("dataImport/{method}"));
			assert_eq!(request.token.as_deref(), Some("Bearer test-token"));
			assert_eq!(request.body, body, "body of dataImport/{method}");
			return request;
		}
	}
}

fn import(source: &str, status: &str) -> Value {
	json!({
		"id": IMPORT_ID, "entityId": "home", "userId": "test-user",
		"source": source, "status": status, "fileNames": [],
		"createdAt": "2026-12-06T12:00:00.000Z", "updatedAt": "2026-12-06T12:00:00.000Z",
	})
}

fn with(mut value: Value, field: &str, content: Value) -> Value {
	value[field] = content;
	value
}

fn summary() -> Value {
	json!({
		"title": "Household",
		"planCurrencyCode": "GBP",
		"accounts": [{
			"name": "Current account", "kind": "checking", "currencyCode": "GBP",
			"onBudget": true, "closed": false, "transactionCount": 2,
			"alreadyImported": false,
		}, {
			"name": "Pension", "kind": "investment", "currencyCode": "GBP",
			"onBudget": false, "closed": false, "transactionCount": 1,
			"alreadyImported": false,
		}],
		"categoryCount": 2, "envelopeCount": 5, "transactionCount": 3,
		"transferCount": 1, "allocationCount": 4, "goalCount": 1,
		"contactCount": 0, "invoiceCount": 0,
		"firstDate": "2026-10-01T00:00:00.000Z", "lastDate": "2026-11-30T00:00:00.000Z",
		"alreadyImportedCount": 0,
		"notes": [{
			"code": "cardPayments",
			"message": "Credit card payment categories were left out.",
			"count": 1,
		}],
	})
}

fn progress(phase: &str, done: i64, total: i64) -> Value {
	json!({
		"phase": phase, "done": done, "total": total,
		"accountsCreated": 2, "envelopesCreated": 5, "transactionsCreated": 3,
		"transfersCreated": 1, "allocationsCreated": 4, "goalsCreated": 1,
		"skippedDuplicates": 0, "contactsCreated": 0, "invoicesCreated": 0, "errors": [], "errorCount": 0,
	})
}

/// Mounts the screen on a phone and answers its read of earlier imports.
async fn ready(api: &mut Fixture, history: Value) -> WidgetTester {
	let (mut tester, _) = mount(
		api.session.clone(),
		AppImport {
			entity_id: "home".into(),
		},
	);
	api.import("list", json!({"entityId": "home"}))
		.await
		.reply(history);
	resize(&mut tester, 390.0, 2400.0);
	wait_for_widget(&mut tester, &sources()).await;
	tester
}

fn sources() -> Finder {
	Finder::aria_role(Role::List, "Choose a source")
}

#[tokio::test]
async fn import_sources_keep_their_instructions_and_actions_together() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = ready(&mut api, json!([])).await;
			for title in ["Import from another app", "Choose a source"] {
				tester
					.find(&Finder::aria_role(Role::Heading, title))
					.unwrap();
			}
			for width in [390.0, 1440.0] {
				resize(&mut tester, width, 900.0);
				let list = tester.find(&sources()).unwrap().frame;
				let row = tester.find(&button("Monarch Money")).unwrap().frame;
				let hint = tester
					.find(&Finder::text(
						"Export your transactions as a CSV from Monarch Money, then choose it here.",
					))
					.unwrap()
					.frame;
				assert!((340.0..=600.0).contains(&list.width), "{list:?}");
				assert!(
					(row.width - list.width).abs() <= 1.0
						&& hint.x >= row.x
						&& hint.x + hint.width <= row.x + row.width
						&& hint.y >= row.y
						&& hint.y + hint.height <= row.y + row.height,
					"{hint:?} in {row:?} at {width}"
				);
			}
			api.settled().await;
		})
		.await;
}

fn pick(name: &str, bytes: &[u8]) {
	crate::components::intake::TEST_PICKED.set(Some(Ok(Some(
		crate::services::intake::Incoming::File(crate::services::intake::IncomingFile {
			name: name.into(),
			mime: Some("text/csv".into()),
			size: bytes.len() as u64,
			bytes: Some(Arc::new(bytes.to_vec())),
			staged: None,
			receipt_qr_codes: Default::default(),
		}),
	))));
}

#[tokio::test]
async fn ynab_reads_a_plan_with_a_token_previews_it_and_applies_in_steps() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = ready(&mut api, json!([])).await;
			guard(&mut tester, "Import");
			resize(&mut tester, 390.0, 2400.0);

			press(&mut tester, &button("YNAB")).await;
			wait_for(&mut tester, "Connect your plan").await;
			wait_for(&mut tester, "Find my plans").await;
			// Nothing is asked of YNAB without a token.
			press(&mut tester, &button("Find my plans")).await;
			wait_for(&mut tester, "Paste your token first.").await;
			api.settled().await;

			tester
				.enter_text(&Finder::label("YNAB personal access token"), " ynab-token ")
				.unwrap();
			press(&mut tester, &button("Find my plans")).await;
			api.import("ynabPlans", json!({"token": "ynab-token"}))
				.await
				.reply(json!({"plans": [
					{"id": "plan-1", "name": "Household", "lastModifiedOn": "2026-12-01T09:00:00.000Z"},
				]}));
			wait_for(&mut tester, "Which plan?").await;

			press(&mut tester, &button("Household")).await;
			api.import("start", json!({"entityId": "home", "source": "ynabApi"}))
				.await
				.reply(import("ynabApi", "collecting"));
			api.import(
				"previewYnab",
				json!({"importId": IMPORT_ID, "token": "ynab-token", "planId": "plan-1"}),
			)
			.await
			.reply(with(import("ynabApi", "previewed"), "summary", summary()));
			wait_for(&mut tester, "What will come over").await;
			wait_for(&mut tester, "YNAB · Household").await;
			let accounts = tester.find(&button("Accounts (2)")).unwrap();
			assert_eq!(accounts.props.aria().expanded, Some(true));
			tester.find(&Finder::text("Current account")).unwrap();
			wait_for(&mut tester, "1 transaction · Off budget").await;
			wait_for(&mut tester, "Credit card payment categories were left out.").await;
			wait_for(&mut tester, "2026-10-01 to 2026-11-30").await;
			// YNAB's own dates need no choosing.
			absent(&tester, &button("Read them the other way"));
			guard(&mut tester, "Import preview");
			resize(&mut tester, 390.0, 2400.0);
			api.settled().await;

			press(&mut tester, &button("Bring it over")).await;
			api.import("applyStep", json!({"importId": IMPORT_ID}))
				.await
				.reply(with(
					import("ynabApi", "applying"),
					"progress",
					progress("transactions", 3, 8),
				));
			api.import("applyStep", json!({"importId": IMPORT_ID}))
				.await
				.reply(with(
					import("ynabApi", "applied"),
					"progress",
					progress("done", 8, 8),
				));
			wait_for(&mut tester, "Brought over.").await;
			wait_for(&mut tester, "Transactions added").await;
			// The shared account list is read again for the new accounts.
			let accounts = api.next().await;
			assert_eq!(accounts.path, "account/list");
			assert_eq!(accounts.body, json!({"entityId": "home"}));
			accounts.reply(json!([]));
			api.import("list", json!({"entityId": "home"}))
				.await
				.reply(json!([with(
					import("ynabApi", "applied"),
					"summary",
					summary()
				)]));
			tester.find(&button("Open accounts")).unwrap();
			api.settled().await;
		})
		.await;
}

#[tokio::test]
async fn a_token_ynab_refuses_says_why_in_ynabs_terms() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = ready(&mut api, json!([])).await;
			press(&mut tester, &button("YNAB")).await;
			tester
				.enter_text(&Finder::label("YNAB personal access token"), "old")
				.unwrap();
			press(&mut tester, &button("Find my plans")).await;
			api.import("ynabPlans", json!({"token": "old"}))
				.await
				.reply(json!({
					"plans": [],
					"error": "YNAB didn’t accept that token. Make a new personal access token in YNAB’s Developer Settings and paste it here.",
				}));
			wait_for(&mut tester, "YNAB didn’t accept that token. Make a new personal access token in YNAB’s Developer Settings and paste it here.").await;
			absent(&tester, &Finder::text("Which plan?"));
			api.settled().await;
		})
		.await;
}

#[tokio::test]
async fn files_go_up_in_parts_and_a_file_that_cannot_be_read_says_why() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut tester = ready(&mut api, json!([])).await;
			press(&mut tester, &button("Monarch Money")).await;
			wait_for(&mut tester, "Your exported files").await;
			wait_for(
				&mut tester,
				"Export your transactions as a CSV from Monarch Money, then choose it here.",
			)
			.await;

			pick("monarch.csv", b"Date,Merchant\n2026-11-01,Bus\n");
			press(&mut tester, &button("Choose a file")).await;
			api.import("start", json!({"entityId": "home", "source": "monarch"}))
				.await
				.reply(import("monarch", "collecting"));
			api.import(
				"addFilePart",
				json!({
					"importId": IMPORT_ID, "fileName": "monarch.csv", "partIndex": 0,
					"base64Part": "RGF0ZSxNZXJjaGFudAoyMDI2LTExLTAxLEJ1cwo=",
				}),
			)
			.await
			.reply(with(
				import("monarch", "collecting"),
				"fileNames",
				json!(["monarch.csv"]),
			));
			wait_for(&mut tester, "monarch.csv").await;
			tester.find(&button("Add another file")).unwrap();

			press(&mut tester, &button("Check what's in them")).await;
			api.import("preview", json!({"importId": IMPORT_ID}))
				.await
				.reply(with(
					import("monarch", "collecting"),
					"error",
					json!("This doesn’t look like a Monarch export. It has: Date, Merchant"),
				));
			wait_for(
				&mut tester,
				"This doesn’t look like a Monarch export. It has: Date, Merchant",
			)
			.await;
			absent(&tester, &button("Bring it over"));

			// Starting again throws the unwritten import away.
			press(&mut tester, &button("Choose another app")).await;
			api.import("discard", json!({"importId": IMPORT_ID}))
				.await
				.reply(import("monarch", "discarded"));
			api.import("list", json!({"entityId": "home"}))
				.await
				.reply(json!([]));
			wait_for_widget(&mut tester, &sources()).await;
			api.settled().await;
		})
		.await;
}

#[tokio::test]
async fn dates_can_be_read_the_other_way_and_a_stopped_import_continues() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let stopped = with(
				with(import("copilot", "failed"), "summary", summary()),
				"progress",
				progress("transactions", 2, 8),
			);
			let mut tester = ready(&mut api, json!([stopped])).await;
			wait_for(&mut tester, "Earlier imports").await;
			wait_for(&mut tester, "Copilot Money · Stopped part way · 2026-12-06").await;

			press(&mut tester, &button("Continue Household")).await;
			api.import("applyStep", json!({"importId": IMPORT_ID}))
				.await
				.fail(500, json!({}));
			wait_for(
				&mut tester,
				"The import stopped part way. What came over is kept, and trying again continues from there.",
			)
			.await;
			press(&mut tester, &button("Retry")).await;
			api.import("applyStep", json!({"importId": IMPORT_ID}))
				.await
				.reply(with(
					import("copilot", "applied"),
					"progress",
					progress("done", 8, 8),
				));
			wait_for(&mut tester, "Brought over.").await;
			api.import("list", json!({"entityId": "home"}))
				.await
				.reply(json!([]));

			// A file import's preview offers to read dates the other way.
			press(&mut tester, &button("Bring over something else")).await;
			api.import("list", json!({"entityId": "home"}))
				.await
				.reply(json!([]));
			press(&mut tester, &button("Rocket Money")).await;
			pick("rocket.csv", b"x");
			press(&mut tester, &button("Choose a file")).await;
			api.import(
				"start",
				json!({"entityId": "home", "source": "rocketMoney"}),
			)
			.await
			.reply(import("rocketMoney", "collecting"));
			api.import(
				"addFilePart",
				json!({"importId": IMPORT_ID, "fileName": "rocket.csv", "partIndex": 0, "base64Part": "eA=="}),
			)
			.await
			.reply(import("rocketMoney", "collecting"));
			press(&mut tester, &button("Check what's in them")).await;
			api.import("preview", json!({"importId": IMPORT_ID}))
				.await
				.reply(with(
					import("rocketMoney", "previewed"),
					"summary",
					summary(),
				));
			wait_for(&mut tester, "Dates were read day first, as in 31/01/2026.").await;
			press(&mut tester, &button("Read them the other way")).await;
			api.import("preview", json!({"importId": IMPORT_ID, "dayFirst": false}))
				.await
				.reply(with(
					import("rocketMoney", "previewed"),
					"summary",
					summary(),
				));
			wait_for(
				&mut tester,
				"Dates were read month first, as in 01/31/2026.",
			)
			.await;
			api.settled().await;
		})
		.await;
}

#[tokio::test]
async fn a_large_import_keeps_the_review_and_confirmation_in_reach() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			// A transaction export with two previously imported rows per account.
			let mut review = summary();
			let accounts: Vec<_> = (1..=24)
				.map(|i| {
					let mut account = review["accounts"][0].clone();
					account["name"] = json!(format!("Savings {i}"));
					account["alreadyImported"] = json!(true);
					account
				})
				.collect();
			review["accounts"] = Value::Array(accounts);
			review["transactionCount"] = json!(48);
			review["alreadyImportedCount"] = json!(48);
			for field in [
				"categoryCount",
				"envelopeCount",
				"transferCount",
				"allocationCount",
				"goalCount",
			] {
				review[field] = json!(0);
			}
			let previous = with(import("monarch", "previewed"), "summary", review);
			let mut tester = ready(&mut api, json!([previous])).await;
			press(&mut tester, &button("Continue Household")).await;
			wait_for(&mut tester, "Monarch Money · Household").await;
			tester.find(&Finder::text("Already brought over")).unwrap();
			assert_eq!(tester.find_all(&Finder::text("48")).len(), 2);
			let disclosure = button("Accounts (24)");
			let last_account = Finder::text("Savings 24");
			let confirm = button("Bring it over");
			guard(&mut tester, "Large import preview");
			for (width, height) in [(1440.0, 900.0), (320.0, 844.0)] {
				resize(&mut tester, width, height);
				assert_eq!(
					tester.find(&disclosure).unwrap().props.aria().expanded,
					Some(false)
				);
				absent(&tester, &last_account);
				let main = tester.find(&Finder::test_id("budget-main")).unwrap().frame;
				for finder in [
					&button("Read them the other way"),
					&Finder::text("Credit card payment categories were left out."),
					&Finder::text("Everything here is already in OpenBudget."),
					&disclosure,
					&confirm,
				] {
					let frame = tester.find(finder).unwrap().frame;
					assert!(
						frame.width > 0.0
							&& frame.height > 0.0
							&& frame.x >= main.x
							&& frame.x + frame.width <= main.x + main.width
							&& frame.y >= main.y
							&& frame.y + frame.height <= main.y + main.height,
						"{finder:?} outside the review at {width}: {frame:?} in {main:?}"
					);
				}
			}
			press(&mut tester, &disclosure).await;
			wait_for_widget(&mut tester, &Finder::text("Savings 1")).await;
			assert_eq!(
				tester.find(&disclosure).unwrap().props.aria().expanded,
				Some(true)
			);
			resize(&mut tester, 320.0, 3000.0);
			wait_for_widget(&mut tester, &last_account).await;
			wait_for(&mut tester, "2 transactions · Already here").await;
			press(&mut tester, &disclosure).await;
			wait_gone(&mut tester, &last_account).await;
			resize(&mut tester, 320.0, 844.0);
			assert_eq!(
				tester.find(&disclosure).unwrap().props.aria().expanded,
				Some(false)
			);
			api.settled().await;

			press(&mut tester, &confirm).await;
			api.import("applyStep", json!({"importId": IMPORT_ID}))
				.await
				.fail(500, json!({}));
			wait_for_widget(&mut tester, &button("Retry")).await;
		})
		.await;
}

#[tokio::test]
async fn settings_leads_to_the_import() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, navigation) = mount(
				api.session.clone(),
				More {
					entity_id: "home".into(),
				},
			);
			resize(&mut tester, 390.0, 2400.0);
			let request = api.next().await;
			assert_eq!(request.path, "entity/get");
			request.reply(json!({
				"id": "home", "name": "Household", "ownerId": "test-user", "kind": "individual",
				"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
				"accountingMode": "envelope", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
				"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01",
				"updatedAt": "2026-01-01"
			}));
			wait_for(&mut tester, "This budget").await;
			press(&mut tester, &link("Import from another app")).await;
			assert_eq!(
				navigation.current(),
				AppImport {
					entity_id: "home".into()
				}
				.into()
			);
			api.import("list", json!({"entityId": "home"}))
				.await
				.reply(json!([]));
			wait_for_widget(&mut tester, &sources()).await;
		})
		.await;
}
