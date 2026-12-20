//! The invoice screens against a stub studio: the list, the business
//! details, a new invoice saved and issued, and an issued invoice emailed.

use std::time::Duration;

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
		"entity/listSummaries" => json!([{"entity":studio(),"role":"owner","month":202612}]),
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
	tokio::time::timeout(WAIT, async {
		loop {
			while let Ok(request) = api.requests.try_recv() {
				let body = answer(&request.path, &request.body);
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

#[tokio::test]
async fn invoice_pdf_mail_refusal_payment_and_void_are_distinct() {
	use openbudget_messages::En;
	use openbudget_messages::Messages;
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let route = Route::parse("/budgets/studio/more/invoices?invoice=i1").unwrap();
			let (mut tester, _) = mount(api.session.clone(), route);
			resize(&mut tester, 390., 3500.);
			settle(
				&mut tester,
				&mut api,
				&mut Vec::new(),
				&button("Email to customer"),
				"Invoice",
			)
			.await;
			tester.find(&button("Open PDF")).unwrap();
			press(&mut tester, &button("Email to customer")).await;
			press(&mut tester, &button("Send email")).await;
			let request = api.next().await;
			assert_eq!(request.path, "invoice/send");
			assert_eq!(request.body["invoiceId"], "i1");
			request.fail(400, json!({
				"code":"ValidationException",
				"message":"Invoice email is not set up yet. Download the PDF to send it yourself, then mark it as sent."
			}));
			wait_for(&mut tester, En.books_issue_email()).await;
			absent(&tester, &button("Email again"));
			press(&mut tester, &button("Cancel")).await;
			press(&mut tester, &button("Record a payment")).await;
			tester
				.enter_text(&Finder::label("Amount received (GBP)"), "50.00")
				.unwrap();
			press(&mut tester, &button("Save payment")).await;
			let payment = api.next().await;
			assert_eq!(payment.path, "invoice/recordPayment");
			assert_eq!(payment.body["amountMinor"], 5000);
			assert_eq!(payment.body["invoiceId"], "i1");
			assert!(payment.body["paidOn"].as_str().unwrap().ends_with('Z'));
			let mut paid = detail("i1", "issued", false);
			paid["invoice"]["paidMinor"] = json!(5000);
			paid["amountDueMinor"] = json!(139000);
			paid["state"] = json!("partiallyPaid");
			paid["payments"] = json!([{"id":"payment","amountMinor":5000,"paidOn":"2026-12-08T00:00:00Z"}]);
			payment.reply(paid);
			wait_for(&mut tester, "Payment recorded.").await;
			absent(&tester, &button("Void invoice"));
			press(
				&mut tester,
				&button("Remove payment of £50.00 on 8 Dec 2026"),
			)
			.await;
			api.expect("invoice/removePayment", Some("test-token"), json!({"paymentId":"payment"}))
				.await
				.reply(detail("i1", "issued", false));
			press(&mut tester, &button("Void invoice")).await;
			tester
				.enter_text(&Finder::label("Why (optional)"), "Duplicate")
				.unwrap();
			press(&mut tester, &button("Void invoice")).await;
			let mut void = detail("i1", "issued", false);
			void["invoice"]["status"] = json!("voided");
			void["invoice"]["voidReason"] = json!("Duplicate");
			void["state"] = json!("voided");
			void["amountDueMinor"] = json!(0);
			api.expect("invoice/voidInvoice", Some("test-token"), json!({"invoiceId":"i1","reason":"Duplicate"}))
				.await
				.reply(void);
			wait_for(&mut tester, En.invoices_voided_notice()).await;
			absent(&tester, &button("Email to customer"));
			absent(&tester, &button("Record a payment"));
		})
		.await;
}

#[tokio::test]
async fn contact_updates_preserve_unedited_address_fields_then_archive() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			api.session
				.remember_entities([serde_json::from_value(studio()).unwrap()]);
			let route = Route::parse("/budgets/studio/more/invoices?invoice=new").unwrap();
			let (mut t, _) = mount(api.session.clone(), route);
			resize(&mut t, 390., 3500.);
			let mut c = json!({
				"id":"c1",
				"name":"Customer Co",
				"email":"accounts@customer.example",
				"city":"London",
				"postalCode":"SW1A 1AA",
				"countryCode":"GB"
			});
			load_contact(&mut api, &mut t, &c).await;
			t.tap(&Finder::aria_role(
				leptoskit::native::Role::Radio,
				"Customer Co",
			))
			.unwrap();
			press(&mut t, &button("Edit customer")).await;
			t.enter_text(&Finder::label("Customer name"), "Customer Ltd")
				.unwrap();
			press(&mut t, &button("Save customer")).await;
			let req = api.next().await;
			assert_eq!(req.path, "invoice/saveContact");
			for (key, value) in [
				("contactId", "c1"),
				("name", "Customer Ltd"),
				("city", "London"),
				("postalCode", "SW1A 1AA"),
			] {
				assert_eq!(req.body["input"][key], value)
			}
			c["name"] = json!("Customer Ltd");
			req.reply(c);
			press(&mut t, &button("Archive customer")).await;
			press(&mut t, &button("Confirm customer archive")).await;
			api.expect(
				"invoice/archiveContact",
				Some("test-token"),
				json!({"contactId":"c1"}),
			)
			.await
			.reply(Value::Null);
			wait_for_widget(&mut t, &Finder::label("Customer name")).await;
			absent(&t, &Finder::text("Customer Ltd"));
		})
		.await
}

async fn load_contact(api: &mut Fixture, t: &mut WidgetTester, c: &Value) {
	tokio::time::timeout(WAIT, async {
		loop {
			while let Ok(req) = api.requests.try_recv() {
				if req.path == "invoice/contacts" {
					req.reply(json!([c]))
				} else {
					let response = answer(&req.path, &req.body);
					req.reply(response)
				}
			}
			t.pump();
			if !t.find_all(&Finder::text("Customer Co")).is_empty() {
				break;
			}
			tokio::time::sleep(Duration::from_millis(5)).await;
		}
	})
	.await
	.unwrap()
}

#[tokio::test]
async fn business_details_save_and_logo_upload_clear() {
	use crate::services::intake::Incoming;
	use crate::services::intake::IncomingFile;
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let route = Route::parse("/budgets/studio/more/invoices?view=details").unwrap();
			let (mut t, _) = mount(api.session.clone(), route);
			resize(&mut t, 390., 4800.);
			settle(
				&mut t,
				&mut api,
				&mut Vec::new(),
				&button("Choose a logo"),
				"Brand",
			)
			.await;
			t.enter_text(&Finder::label("Trading name"), "Studio Budget")
				.unwrap();
			let file = IncomingFile {
				name: "logo.png".into(),
				mime: Some("image/png".into()),
				size: 3,
				bytes: Some(std::sync::Arc::new(vec![1, 2, 3])),
				staged: None,
				receipt_qr_codes: Default::default(),
			};
			crate::components::intake::TEST_PICKED
				.with(|value| value.replace(Some(Ok(Some(Incoming::File(file))))));
			press(&mut t, &button("Choose a logo")).await;
			let mut branded = profile();
			branded["logoUrl"] = json!("https://api.example/logo/token");
			api.expect(
				"invoice/setLogo",
				Some("test-token"),
				json!({"entityId":"studio","bytes":"AQID"}),
			)
			.await
			.reply(branded);
			wait_for_widget(&mut t, &button("Replace logo")).await;
			press(&mut t, &button("Remove logo")).await;
			api.expect(
				"invoice/clearLogo",
				Some("test-token"),
				json!({"entityId":"studio"}),
			)
			.await
			.reply(profile());
			wait_for_widget(&mut t, &button("Choose a logo")).await;
			press(&mut t, &button("Save details")).await;
			let req = api.next().await;
			assert_eq!(req.path, "invoice/saveProfile");
			assert_eq!(req.body["entityId"], "studio");
			assert_eq!(req.body["input"]["tradingName"], "Studio Budget");
			assert_eq!(req.body["input"]["nextNumber"], 2);
			req.reply(profile());
		})
		.await
}

#[tokio::test]
async fn shared_invoice_list_remains_readable_without_a_profile_or_write_access() {
	use openbudget_messages::En;
	use openbudget_messages::Messages;

	LocalSet::new()
		.run_until(async {
			for missing_profile in [false, true] {
				let mut api = Fixture::new().await;
				let mut business = studio();
				business["ownerId"] = json!("another-user");
				api.session
					.remember_entities([serde_json::from_value(business.clone()).unwrap()]);
				let route = Route::parse("/budgets/studio/more/invoices").unwrap();
				let (mut tester, _) = mount(api.session.clone(), route);
				resize(&mut tester, 390., 844.);
				let mut checked = false;
				tokio::time::timeout(WAIT, async {
					loop {
						while let Ok(req) = api.requests.try_recv() {
							match req.path.as_str() {
								"entity/listSummaries" => {
									checked = true;
									req.reply(
										json!([{"entity":business,"role":"viewer","month":202612}]),
									);
								}
								"entity/get" => req.reply(business.clone()),
								"entity/list" => req.reply(json!([business])),
								"invoice/profile" if missing_profile => req.fail(500, json!({})),
								_ => {
									let response = answer(&req.path, &req.body);
									req.reply(response);
								}
							}
						}
						tester.pump();
						if checked
							&& tester
								.find(&Finder::label(
									"INV-0001, Customer Co, £1,440.00, Overdue, due 31 Oct 2026",
								))
								.is_ok()
						{
							break;
						}
						tokio::time::sleep(Duration::from_millis(5)).await;
					}
				})
				.await
				.unwrap();
				absent(&tester, &button(En.invoices_new()));
				absent(&tester, &button(En.invoices_details_button()));
				if missing_profile {
					tester.get_by_text(En.books_profile_failed()).unwrap();
				}
			}
		})
		.await;
}
