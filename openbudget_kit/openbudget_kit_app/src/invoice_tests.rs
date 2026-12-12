//! The invoice screens against a stub studio: the list, the business
//! details, a new invoice saved and issued, and an issued invoice emailed.

use std::time::Duration;

use leptoskit::native::Role;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::Route;
use crate::test_api::*;

fn studio() -> Value {
	json!({
		"id": "studio", "name": "Acme Studio", "ownerId": "test-user", "kind": "soleTrader",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "budget", "fiscalYearEndMonth": 4, "fiscalYearEndDay": 5,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01T00:00:00.000Z",
		"updatedAt": "2026-01-01T00:00:00.000Z"
	})
}

fn profile() -> Value {
	json!({
		"profile": {
			"id": "p1", "entityId": "studio", "tradingName": "Acme Studio",
			"address": "1 High Street\nLondon", "email": "hello@acme.example",
			"taxRegistered": true, "taxNumber": "GB123456789",
			"accentColor": crate::theme::INVOICE_ACCENTS[2].1,
			"paymentTermsDays": 30, "defaultTaxRateBasisPoints": 2000, "taxRounding": "perLine",
			"numberPrefix": "INV-", "numberWidth": 4, "nextNumber": 2, "remindersEnabled": true,
			"createdAt": "2026-12-01T00:00:00.000Z", "updatedAt": "2026-12-01T00:00:00.000Z"
		},
		"saved": true, "nextNumberPreview": "INV-0002", "lowestNextNumber": 2, "logoUrl": null
	})
}

fn list() -> Value {
	json!({
		"items": [
			{"id": "i1", "number": "INV-0001", "customerName": "Customer Co",
				"currencyCode": "GBP", "totalMinor": 144_000, "amountDueMinor": 144_000,
				"issueDate": "2026-10-01T00:00:00.000Z", "dueDate": "2026-10-31T00:00:00.000Z",
				"state": "overdue"},
			{"id": "d1", "number": null, "customerName": null, "currencyCode": "GBP",
				"totalMinor": 0, "amountDueMinor": 0, "issueDate": "2026-12-06T00:00:00.000Z",
				"dueDate": "2027-01-05T00:00:00.000Z", "state": "draft"}
		],
		"totals": [{"currencyCode": "GBP", "outstandingMinor": 144_000,
			"overdueMinor": 144_000, "draftMinor": 0}]
	})
}

fn detail(id: &str, status: &str, sent: bool) -> Value {
	let issued = status == "issued";
	json!({
		"invoice": {
			"id": id, "entityId": "studio", "contactId": "c1", "status": status,
			"number": if issued { json!("INV-0002") } else { Value::Null },
			"currencyCode": "GBP", "issueDate": "2026-12-06T00:00:00.000Z",
			"dueDate": "2027-01-05T00:00:00.000Z", "taxRegistered": true,
			"subtotalMinor": 120_000, "taxMinor": 24_000, "totalMinor": 144_000,
			"paidMinor": 0, "customerName": "Customer Co",
			"customerEmail": "accounts@customer.example", "remindersEnabled": true,
			"remindersSent": 0, "source": "created",
			"firstSentAt": if sent { json!("2026-12-06T10:00:00.000Z") } else { Value::Null },
			"createdAt": "2026-12-06T00:00:00.000Z", "updatedAt": "2026-12-06T00:00:00.000Z"
		},
		"lines": [{"id": "l1", "invoiceId": id, "position": 0, "description": "Design",
			"quantityThousandths": 1_500, "unitPriceMinor": 80_000, "discountBasisPoints": 0,
			"taxKind": "standard", "taxRateBasisPoints": 2000, "netMinor": 120_000,
			"taxMinor": 24_000, "grossMinor": 144_000}],
		"payments": [],
		"deliveries": if sent {
			json!([{"id": "s1", "invoiceId": id, "kind": "invoice",
				"toEmail": "accounts@customer.example", "succeeded": true,
				"createdAt": "2026-12-06T10:00:00.000Z"}])
		} else { json!([]) },
		"taxSummary": [{"taxKind": "standard", "rateBasisPoints": 2000,
			"netMinor": 120_000, "taxMinor": 24_000}],
		"state": if issued { if sent { "sent" } else { "awaitingPayment" } } else { "draft" },
		"amountDueMinor": if issued { 144_000 } else { 0 },
		"form": "full", "missing": [], "warnings": [], "notes": [],
		"pdfUrl": if issued { json!("https://api.example/invoices/token.pdf") } else { Value::Null }
	})
}

/// What the stub studio answers. Anything else is a request the test did
/// not expect.
fn answer(path: &str, body: &Value) -> Value {
	match path {
		"entity/get" => studio(),
		"entity/list" => json!([studio()]),
		"entity/listSummaries" => json!([]),
		"account/list" => json!([]),
		"invoice/profile" => profile(),
		"invoice/saveProfile" => profile(),
		"invoice/list" => list(),
		"invoice/contacts" => json!([]),
		"invoice/saveContact" => json!({
			"id": "c1", "entityId": "studio", "name": body["input"]["name"],
			"email": body["input"]["email"], "isCustomer": true, "isSupplier": false,
			"createdAt": "2026-12-06T00:00:00.000Z", "updatedAt": "2026-12-06T00:00:00.000Z"
		}),
		"invoice/saveDraft" => detail("n1", "draft", false),
		"invoice/issue" => detail("n1", "issued", false),
		"invoice/get" if body["invoiceId"] == "i1" => detail("i1", "issued", false),
		"invoice/get" => detail("n1", "issued", false),
		"invoice/send" => detail("i1", "issued", true),
		_ => panic!("unexpected request to {path}: {body}"),
	}
}

/// Answers every request, keeping each in `log`, until `ready` is shown.
async fn settle(
	tester: &mut WidgetTester,
	api: &mut Fixture,
	log: &mut Vec<(String, Value)>,
	ready: &Finder,
	screen: &str,
) {
	settle_with(tester, api, log, ready, screen, answer).await;
}

async fn settle_with(
	tester: &mut WidgetTester,
	api: &mut Fixture,
	log: &mut Vec<(String, Value)>,
	ready: &Finder,
	screen: &str,
	respond: impl Fn(&str, &Value) -> Value,
) {
	tokio::time::timeout(WAIT, async {
		loop {
			while let Ok(request) = api.requests.try_recv() {
				let body = respond(&request.path, &request.body);
				log.push((request.path.clone(), request.body.clone()));
				request.reply(body);
			}
			tester.pump();
			if tester.query(ready).unwrap().is_some() {
				return;
			}
			tokio::time::sleep(Duration::from_millis(5)).await;
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{screen} did not show {ready:?}\n{}", tester.describe()));
}

async fn answer_for(tester: &mut WidgetTester, api: &mut Fixture, time: Duration) {
	let until = tokio::time::Instant::now() + time;
	while tokio::time::Instant::now() < until {
		while let Ok(request) = api.requests.try_recv() {
			let body = answer(&request.path, &request.body);
			request.reply(body);
		}
		tester.pump();
		tokio::time::sleep(Duration::from_millis(5)).await;
	}
}

#[tokio::test]
async fn invoice_summary_keeps_four_totals_together_per_currency() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let route = Route::parse("/budgets/studio/more/invoices").unwrap();
			let (mut tester, _) = mount(api.session.clone(), route);
			// Leave room below the fold for both groups and the invoice rows.
			resize(&mut tester, 320.0, 2400.0);
			let group = |code: &str| Finder::aria_role(Role::Group, code);
			let codes = ["GBP", "USD"];
			let amounts = [123_456_789_012_345_i64, 98_765_432_109, 345_678, 90_123];
			settle_with(
				&mut tester,
				&mut api,
				&mut Vec::new(),
				&group("USD"),
				"Invoices",
				|path, body| {
					if path != "invoice/list" {
						return answer(path, body);
					}
					let totals = codes.map(|code| {
						json!({
							"currencyCode": code, "outstandingMinor": amounts[0],
							"overdueMinor": amounts[1], "draftMinor": amounts[2]
						})
					});
					let items = codes.map(|code| {
						json!({
							"id": code, "currencyCode": code, "state": "paid", "totalMinor": amounts[3]
						})
					});
					json!({"items": items, "totals": totals})
				},
			)
			.await;

			for width in [320.0, 390.0, 900.0, 1440.0] {
				resize(&mut tester, width, 2400.0);
				let mut bottom = 0.0;
				for code in codes {
					let region = tester.get(&group(code)).unwrap().frame;
					assert!(region.y >= bottom && region.x + region.width <= width + 0.5);
					bottom = region.y + region.height;
					let inside = |text: &str| {
						tester
							.find_all(&Finder::text(text))
							.into_iter()
							.map(|widget| widget.frame)
							.find(|frame| {
								frame.y >= region.y
									&& frame.y + frame.height <= bottom + 0.5
									&& frame.x >= region.x
									&& frame.x + frame.width <= region.x + region.width + 0.5
							})
							.unwrap_or_else(|| panic!("{text} outside {code} at {width}"))
					};
					inside(code);
					inside(&format!("OWED TO YOU ({code})"));
					for label in ["OVERDUE", "DRAFT", "PAID"] {
						inside(label);
					}
					let figures = amounts
						.map(|minor| inside(&openbudget_money::format_minor_for_code(minor, code)));
					let longest = figures[0];
					assert!(
						longest.width >= 160.0 && longest.height <= 26.0,
						"{width} {code}: {longest:?}"
					);
					for pair in figures.windows(2) {
						let (a, b) = (pair[0], pair[1]);
						if width < 400.0 {
							assert!(a.y + a.height <= b.y);
						} else {
							assert!(a.x + a.width <= b.x || a.y + a.height <= b.y);
						}
					}
					if width == 1440.0 {
						assert!(
							figures[0].x < figures[3].x
								&& figures[3].y < figures[0].y + figures[0].height
						);
					}
				}
			}
		})
		.await;
}

#[tokio::test]
async fn every_invoice_screen_passes_the_guard_and_names_its_controls() {
	let screens = [
		(
			"Invoices",
			"/budgets/studio/more/invoices",
			Finder::label("INV-0001, Customer Co, £1,440.00, Overdue, due 31 Oct 2026"),
		),
		(
			"Business details",
			"/budgets/studio/more/invoices?view=details",
			Finder::label("Trading name"),
		),
		(
			"New invoice",
			"/budgets/studio/more/invoices?invoice=new",
			Finder::label("Customer name"),
		),
		(
			"An issued invoice",
			"/budgets/studio/more/invoices?invoice=i1",
			button("Email to customer"),
		),
	];
	LocalSet::new()
		.run_until(async {
			for (screen, path, ready) in screens {
				let mut api = Fixture::new().await;
				let route = Route::parse(path).unwrap();
				assert_eq!(route.href().as_str(), path);
				let (mut tester, _) = mount(api.session.clone(), route);
				resize(&mut tester, 390.0, 844.0);
				settle(&mut tester, &mut api, &mut Vec::new(), &ready, screen).await;
				assert_accessible(&tester, screen);
				resize(&mut tester, 1920.0, 1100.0);
				answer_for(&mut tester, &mut api, Duration::from_millis(60)).await;
				guard(&mut tester, screen);
				assert_accessible(&tester, screen);
			}
		})
		.await;
}

#[tokio::test]
async fn a_new_invoice_saves_its_customer_then_its_draft_then_issues() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let route = Route::parse("/budgets/studio/more/invoices?invoice=new").unwrap();
			let (mut tester, _) = mount(api.session.clone(), route);
			resize(&mut tester, 390.0, 3200.0);
			let mut log = Vec::new();
			settle(
				&mut tester,
				&mut api,
				&mut log,
				&Finder::label("Customer name"),
				"New invoice",
			)
			.await;

			let mut type_in = |label: &str, text: &str| {
				tester.enter_text(&Finder::label(label), text).unwrap();
				tester.pump();
			};
			type_in("Customer name", "Customer Co");
			type_in("Customer email", "accounts@customer.example");
			type_in("Description, item 1", "Design");
			type_in("Quantity, item 1", "1.5");
			type_in("Price, item 1 (GBP)", "800");
			// The running total rounds the way the server will.
			wait_for(&mut tester, "£1,440.00").await;

			tester.tap(&button("Save and issue")).unwrap();
			settle(
				&mut tester,
				&mut api,
				&mut log,
				&button("Email to customer"),
				"Issued invoice",
			)
			.await;

			let writes: Vec<_> = log
				.iter()
				.filter(|(path, _)| {
					["invoice/saveContact", "invoice/saveDraft", "invoice/issue"]
						.contains(&path.as_str())
				})
				.collect();
			assert_eq!(
				writes
					.iter()
					.map(|(path, _)| path.as_str())
					.collect::<Vec<_>>(),
				["invoice/saveContact", "invoice/saveDraft", "invoice/issue"]
			);
			assert_eq!(writes[0].1["input"]["name"], "Customer Co");
			let draft = &writes[1].1["input"];
			assert_eq!(draft["contactId"], "c1");
			assert_eq!(draft["currencyCode"], "GBP");
			assert_eq!(draft["lines"][0]["description"], "Design");
			assert_eq!(draft["lines"][0]["quantityThousandths"], 1_500);
			assert_eq!(draft["lines"][0]["unitPriceMinor"], 80_000);
			assert_eq!(draft["lines"][0]["taxKind"], "standard");
			assert_eq!(draft["lines"][0]["taxRateBasisPoints"], 2000);
			assert_eq!(writes[2].1["invoiceId"], "n1");
		})
		.await;
}

#[tokio::test]
async fn an_issued_invoice_is_emailed_to_the_customer() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let route = Route::parse("/budgets/studio/more/invoices?invoice=i1").unwrap();
			let (mut tester, _) = mount(api.session.clone(), route);
			resize(&mut tester, 390.0, 3200.0);
			let mut log = Vec::new();
			settle(
				&mut tester,
				&mut api,
				&mut log,
				&button("Email to customer"),
				"Issued invoice",
			)
			.await;

			tester.tap(&button("Email to customer")).unwrap();
			tester.pump();
			tester
				.enter_text(&Finder::label("Message (optional)"), "Thanks for the work.")
				.unwrap();
			tester.pump();
			tester.tap(&button("Send email")).unwrap();
			settle(
				&mut tester,
				&mut api,
				&mut log,
				&button("Email again"),
				"Sent invoice",
			)
			.await;

			let (_, sent) = log
				.iter()
				.find(|(path, _)| path == "invoice/send")
				.expect("the invoice was sent");
			assert_eq!(sent["invoiceId"], "i1");
			assert_eq!(sent["toEmail"], "accounts@customer.example");
			assert_eq!(sent["message"], "Thanks for the work.");
			wait_for(&mut tester, "Emailed to the customer.").await;
			wait_for(
				&mut tester,
				"Emailed to accounts@customer.example on 6 Dec 2026",
			)
			.await;
		})
		.await;
}
