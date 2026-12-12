//! Every business screen, loaded against one stub company with entries,
//! a draft, a receipt, a tax year and a conversation, held to the layout
//! guard and to named controls at every width.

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

fn company() -> Value {
	json!({
		"id": "book", "name": "Studio", "ownerId": "test-user", "kind": "company",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "ledger", "fiscalYearEndMonth": 3, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "2026-01-01T00:00:00.000Z",
		"updatedAt": "2026-01-01T00:00:00.000Z"
	})
}

fn accounts() -> Value {
	json!([
		{"entityId": "book", "id": "cash", "code": "100", "name": "Cash", "type": "asset"},
		{"entityId": "book", "id": "sales", "code": "200", "name": "Sales", "type": "income"},
		{"entityId": "book", "id": "vat", "code": "300", "name": "VAT", "type": "liability",
			"systemRole": "vatControl"},
		{"entityId": "book", "id": "kit", "code": "400", "name": "Equipment", "type": "expense"},
	])
}

fn entry(id: &str, status: &str, date: &str, reference: &str, note: &str) -> Value {
	json!({
		"id": id, "entityId": "book", "date": format!("{date}T00:00:00.000Z"),
		"status": status, "source": "manual", "reference": reference, "narration": note,
	})
}

fn journals() -> Value {
	json!([
		entry("fee", "posted", "2026-11-30", "INV-7", "Client fee"),
		entry("laptop", "draft", "2026-11-15", "", "New laptop"),
		entry("rent", "posted", "2026-10-01", "RENT-10", "October rent"),
	])
}

fn line(journal: &str, account: &str, position: u32, debit: i64, credit: i64) -> Value {
	json!({
		"journalId": journal, "ledgerAccountId": account, "lineNumber": position,
		"debitMinor": debit, "creditMinor": credit, "currencyCode": "GBP",
		"baseDebitMinor": debit, "baseCreditMinor": credit, "fxRate": "1",
		"fxRateDate": "2026-11-30T00:00:00.000Z", "fxRateSource": "identity",
	})
}

fn lines(journal: &str) -> Value {
	match journal {
		"fee" => {
			json!([
				line("fee", "cash", 0, 120_000, 0),
				line("fee", "sales", 1, 0, 120_000)
			])
		}
		"laptop" => {
			json!([
				line("laptop", "kit", 0, 89_900, 0),
				line("laptop", "cash", 1, 0, 89_900)
			])
		}
		_ => {
			json!([
				line(journal, "kit", 0, 150_000, 0),
				line(journal, "cash", 1, 0, 150_000)
			])
		}
	}
}

fn receipts(journal: &str) -> Value {
	if journal != "fee" {
		return json!([]);
	}
	json!([{
		"id": "r1", "fileName": "invoice-7.pdf", "mimeType": "application/pdf",
		"sizeBytes": 20_480,
		"review": {"supplier": "Corner Studio", "currencyCode": "GBP", "netMinor": 100_000,
			"taxMinor": 20_000, "totalMinor": 120_000, "lines": ["Design work"]},
	}])
}

fn trial(as_of: &Value) -> Value {
	json!({
		"entityId": "book", "currencyCode": "GBP", "asOf": as_of,
		"totalDebitMinor": 270_000, "totalCreditMinor": 270_000, "rows": [
			{"ledgerAccountId": "cash", "accountCode": "100", "accountName": "Cash",
				"accountType": "asset", "debitMinor": 120_000, "creditMinor": 0, "netMinor": 120_000},
			{"ledgerAccountId": "kit", "accountCode": "400", "accountName": "Equipment",
				"accountType": "expense", "debitMinor": 150_000, "creditMinor": 0, "netMinor": 150_000},
			{"ledgerAccountId": "sales", "accountCode": "200", "accountName": "Sales",
				"accountType": "income", "debitMinor": 0, "creditMinor": 270_000, "netMinor": -270_000},
		]
	})
}

fn report() -> Value {
	json!({
		"jurisdiction": "GB", "startYear": 2025, "yearLabel": "2025/26",
		"yearStart": "2025-04-06T00:00:00.000Z", "yearEnd": "2026-04-06T00:00:00.000Z",
		"currencyCode": "GBP", "totalLiabilityMinor": 412_345, "alreadyPaidMinor": 100_000,
		"balanceDueMinor": 312_345, "maturity": "preview",
		"lines": [
			{"label": "Turnover", "amountMinor": 4_200_000, "reportReference": "CT600 box 145"},
			{"label": "Total profits before deductions and reliefs", "amountMinor": 1_650_000,
				"reportReference": "CT600 box 235"},
		],
		"liabilities": [{"label": "Corporation Tax", "amountMinor": 412_345}],
		"caveats": [
			{"text": "Associated companies were taken from your profile.", "announced": false},
			{"text": "The capital allowance change from April 2027.", "announced": true}
		],
		"uncategorizedCount": 1
	})
}

/// What the stub company answers to each read a business screen makes.
/// Anything else is a request this test did not expect.
fn answer(path: &str, body: &Value) -> Value {
	let journal = body["journalId"].as_str().unwrap_or_default();
	match path {
		"entity/get" => company(),
		"entity/list" => json!([company()]),
		"account/list" => {
			json!([{
				"entityId": "book", "id": "bank", "name": "Checking", "kind": "checking",
				"currencyCode": "GBP", "balanceSource": "transactions", "balanceMinor": 120_000,
				"onBudget": true, "ledgerAccountId": "cash"
			}])
		}
		"ledger/getLockDate" => json!({"entityId": "book", "lockDate": "2026-10-31T00:00:00.000Z"}),
		"ledger/listAccounts" => accounts(),
		"ledger/listJournals" if body["cursor"].is_null() => journals(),
		"ledger/listJournals" => json!([]),
		"ledger/listJournalLines" => lines(journal),
		// The one bank account opens straight on its transactions.
		"ledger/listBankTransactions" => json!({"items": []}),
		"ledger/trialBalance" => trial(&body["asOf"]),
		"receipt/listForJournal" => receipts(journal),
		"tax/getProfile" => json!({"entityId": "book", "profileJson": "{}"}),
		"tax/getReport" => report(),
		"agent/listConversations" => {
			json!([{"id": "c1", "entityId": "book", "title": "Holiday money"}])
		}
		"agent/listProposals" => json!([]),
		_ => panic!("unexpected request to {path}: {body}"),
	}
}

/// Answers every read until `ready` is on screen.
async fn settle(
	tester: &mut WidgetTester,
	api: &mut Fixture,
	ready: &Finder,
	screen: &str,
	respond: impl Fn(&str, &Value) -> Value,
) {
	tokio::time::timeout(WAIT, async {
		loop {
			while let Ok(request) = api.requests.try_recv() {
				let body = respond(&request.path, &request.body);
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
	.unwrap_or_else(|_| panic!("{screen} did not load\n{}", tester.describe()));
}

/// Lets the reads a resize starts land before the guard looks.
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
async fn every_business_screen_passes_the_guard_and_names_its_controls_at_every_width() {
	let heading = |name: &str| Finder::aria_role(Role::Heading, name);
	let screens: [(&str, &str, Finder); 14] = [
		(
			"Books: trial balance",
			"/budgets/book/books",
			Finder::test_id("books-summary"),
		),
		(
			"Books: chart of accounts",
			"/budgets/book/books?view=chart",
			Finder::label("100 Cash, £1,200.00"),
		),
		(
			"Entries",
			"/budgets/book/books/journals",
			Finder::text("Client fee"),
		),
		(
			"A posted entry",
			"/budgets/book/books/journals/fee",
			button("Reverse entry"),
		),
		(
			"A draft entry",
			"/budgets/book/books/journals/laptop",
			button("Post entry"),
		),
		(
			"New entry",
			"/budgets/book/books/journals/new",
			button("Enter manually"),
		),
		(
			"New entry",
			"/budgets/book/books/journals/new/manual",
			heading("Accounts"),
		),
		(
			"Editing a draft",
			"/budgets/book/books/journals/laptop/edit",
			heading("Accounts"),
		),
		(
			"Bank entry",
			"/budgets/book/books/journals/new/bank",
			// The register is empty and the books hold what the bank does.
			Finder::text("The books match the bank"),
		),
		(
			"Receipt entry",
			"/budgets/book/books/journals/new/receipt",
			button("Choose a file"),
		),
		(
			"Receipts",
			"/budgets/book/books/receipts",
			Finder::text("invoice-7.pdf"),
		),
		(
			"Taxes",
			"/budgets/book/tax",
			Finder::text("6 April 2025 to 5 April 2026"),
		),
		(
			"Tax profile",
			"/budgets/book/tax/profile",
			Finder::label("Tax resident: Yes"),
		),
		(
			"Money Guide",
			"/budgets/book/assistant",
			Finder::text("What’s overspent?"),
		),
	];
	LocalSet::new()
		.run_until(async {
			for (screen, path, ready) in screens {
				let mut api = Fixture::new().await;
				let route = Route::parse(path).unwrap();
				assert_eq!(route.href().as_str(), path);
				let (mut tester, _) = mount(api.session.clone(), route);
				// The width the layout reads is shared: start each screen narrow.
				resize(&mut tester, 390.0, 844.0);
				settle(&mut tester, &mut api, &ready, screen, answer).await;
				assert_accessible(&tester, screen);
				// The widest window docks the shell's sidebar, which reads
				// its own accounts; answer them before the guard looks.
				resize(&mut tester, 1920.0, 1100.0);
				answer_for(&mut tester, &mut api, Duration::from_millis(60)).await;
				guard(&mut tester, screen);
				assert_accessible(&tester, screen);
			}
		})
		.await;
}

#[tokio::test]
async fn bank_line_keeps_description_amount_and_duplicate_reference_inside_the_button() {
	const NAME: &str = "Hale Paper and Stationery wholesale order";
	const REFERENCE: &str = "HALE-2026-DECEMBER-WHOLESALE-00491";
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let route = Route::parse("/budgets/book/books/journals/new/bank").unwrap();
			let (mut tester, _) = mount(api.session.clone(), route);
			resize(&mut tester, 320.0, 1000.0);
			let row = button(NAME);
			settle(&mut tester, &mut api, &row, "Bank lines", |path, body| {
				if path != "ledger/listBankTransactions" {
					return answer(path, body);
				}
				json!({"items": [{
					"transaction": {"id": "paper", "accountId": "bank", "revision": 1,
						"date": "2026-11-25T00:00:00.000Z", "amountMinor": -123_456_789_012_345_i64,
						"description": NAME},
					"accountName": "Checking", "accountCurrencyCode": "GBP", "lines": [],
					"suggestedJournalId": "hand", "suggestedJournalReference": REFERENCE
				}]})
			})
			.await;

			for width in [320.0, 390.0, 1440.0] {
				resize(&mut tester, width, 1000.0);
				let line = tester.get(&row).unwrap().frame;
				let name = tester.get_by_text(NAME).unwrap().frame;
				let money = tester.get_by_text("−£1,234,567,890,123.45").unwrap().frame;
				let date = tester.get_by_text("25 Nov 2026").unwrap().frame;
				let tag = tester.get_by_text(&format!("≈ {REFERENCE}")).unwrap().frame;
				assert!(line.x >= 0.0 && line.x + line.width <= width + 0.5);
				for text in [name, money, date, tag] {
					assert!(text.x >= line.x && text.x + text.width <= line.x + line.width + 0.5);
					assert!(text.y >= line.y && text.y + text.height <= line.y + line.height + 0.5);
				}
				assert!(
					name.width >= 140.0 && money.width >= 150.0,
					"{width}: {name:?} {money:?}"
				);
				assert!(money.height <= 26.0, "wrapped amount at {width}: {money:?}");
				assert!(money.y + money.height <= tag.y + 0.5);
				for (left, right) in [(name, money), (date, tag)] {
					assert!(
						left.x + left.width <= right.x + 0.5
							|| left.y + left.height <= right.y + 0.5,
						"{width}: {left:?} overlaps {right:?}"
					);
				}
			}
		})
		.await;
}
