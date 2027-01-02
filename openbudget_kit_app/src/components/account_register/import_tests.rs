//! Two years of bank history through the import sheet: how many requests it
//! takes, and that every row keeps its own identity from review to undo.

use std::collections::HashSet;

use super::*;

const ROWS: usize = 2_500;

/// A 24-month statement with a few payments a day. Line 2 is the movement
/// the account already has, and one coffee appears twice, in the first batch
/// of rows and in the last.
fn two_years() -> String {
	let first = chrono::NaiveDate::from_ymd_opt(2024, 12, 2).unwrap();
	let mut csv = String::from("Date,Description,Amount\n");
	for row in 0..ROWS {
		let day = first + chrono::Days::new((row * 729 / (ROWS - 1)) as u64);
		let (day, payee, pence) = match row {
			0 | 1 => (day, "CORNER FRESH 0442".to_owned(), 400 + row * 100),
			10 | 2_400 => (first, "Coffee".to_owned(), 350),
			_ if row % 5 == 0 => (day, "CORNER FRESH 0442".to_owned(), 1_000 + row),
			_ => (day, format!("Shop {}", row % 60), 1_000 + row),
		};
		csv.push_str(&format!(
			"{day},{payee},-{}.{:02}\n",
			pence / 100,
			pence % 100
		));
	}
	csv
}

/// Like `appeared`, for work on thousands of rows in an unoptimised build.
async fn settled(tester: &mut WidgetTester, finder: &Finder) {
	tokio::time::timeout(Duration::from_secs(60), async {
		while tester.query(finder).unwrap().is_none() {
			tokio::time::sleep(Duration::from_millis(20)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{finder:?} missing\n{}", tester.describe()));
}

async fn reviewed() -> (WidgetTester, Requests) {
	let (session, requests) = fixture(false).await;
	// Tall enough to reach the button under every row drawn.
	let (_, mut tester) = mount(path(), session, 1440.0, 60_000.0);
	appeared(&mut tester, &Finder::test_id("register-row-first")).await;
	tap(&mut tester, "Import");
	enter(&mut tester, "Paste CSV", &two_years());
	// The text scrolls inside its box, so the button stays near it.
	let pasted = tester.get(&Finder::label("Paste CSV")).unwrap();
	assert!(pasted.frame.height <= 240.0, "{:?}", pasted.frame);
	tap(&mut tester, "Review import");
	settled(&mut tester, &button("Import 2498")).await;
	(tester, requests)
}

#[tokio::test(flavor = "current_thread")]
async fn two_years_are_reviewed_imported_and_removed_in_a_few_requests() {
	tokio::task::LocalSet::new()
		.run_until(async {
			RULE.set(Some("food"));
			let (mut tester, requests) = reviewed().await;
			let reviews = requests_for(&requests, "/transaction/reviewImport");
			let sizes: Vec<_> = reviews
				.iter()
				.map(|r| r["rows"].as_array().unwrap().len())
				.collect();
			assert_eq!(sizes, [1000, 1000, 500]);
			// The one known payee is asked for once, not in every batch.
			let asked: Vec<_> = reviews.iter().map(|r| r["payeeIds"].clone()).collect();
			assert_eq!(asked, [json!(["market"]), json!([]), json!([])]);
			for lookup in [
				"/transaction/findDuplicates",
				"/transactionRule/findMatchingEnvelope",
				"/payee/lastUsedEnvelopeId",
			] {
				assert!(requests_for(&requests, lookup).is_empty(), "{lookup}");
			}
			// The account's -£4.00 and the second coffee are set aside.
			tester
				.get(&Finder::text(
					"2498 to add · 2 already here · 2000 need a category (you can do it later)",
				))
				.unwrap();
			// The sheet draws a screenful of rows at a time.
			let included =
				|tester: &WidgetTester| tester.tree().matches("label=Some(\"Include ").count();
			let before = included(&tester);
			assert!(before < 300, "{before} rows drawn");
			tester
				.get(&Finder::text(
					"Showing the first 200 of 2500 rows. Import includes the rest.",
				))
				.unwrap();
			tap(&mut tester, "Show more rows");
			assert_eq!(included(&tester), before + 200);

			tap(&mut tester, "Import 2498");
			settled(&mut tester, &button("Remove these 2498 transactions")).await;
			let imports = requests_for(&requests, "/transaction/importRows");
			let sizes: Vec<_> = imports
				.iter()
				.map(|r| r["rows"].as_array().unwrap().len())
				.collect();
			assert_eq!(sizes, [500, 500, 500, 500, 498]);
			let rows: Vec<_> = imports
				.iter()
				.flat_map(|r| r["rows"].as_array().unwrap())
				.collect();
			for row in &rows {
				let category = (row["payeeName"] == "Corner Fresh").then_some("food");
				assert_eq!(
					row.get("envelopeId").and_then(Value::as_str),
					category,
					"{row}"
				);
				assert!(row.get("occurrence").is_none());
			}
			// In the sheet, and in the notice that is shown and spoken.
			let summary = Finder::text(
				"Imported 2498 into Everyday. 2 already here, skipped. 2000 need a category.",
			);
			assert_eq!(tester.find_all(&summary).len(), 3);
			assert!(requests_for(&requests, "/transaction/update").is_empty());

			tap(&mut tester, "Remove these 2498 transactions");
			settled(&mut tester, &button("Done")).await;
			let removals = requests_for(&requests, "/transaction/deleteMany");
			assert_eq!(removals.len(), 13);
			let removed: Vec<_> = removals
				.iter()
				.flat_map(|r| r["transactionIds"].as_array().unwrap())
				.map(|id| id.as_str().unwrap().to_owned())
				.collect();
			assert_eq!(
				removed,
				(1..=2498)
					.map(|n| format!("created-{n}"))
					.collect::<Vec<_>>()
			);
			assert!(requests_for(&requests, "/transaction/delete").is_empty());
			RULE.set(None);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_failure_part_way_says_which_rows_and_undoes_only_what_was_saved() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (mut tester, requests) = reviewed().await;
			IMPORTS_LEFT.set(Some(2));
			tap(&mut tester, "Import 2498");
			settled(&mut tester, &button("Remove these 1000 transactions")).await;
			// The third batch may have been saved. The fourth was never sent.
			assert_eq!(requests_for(&requests, "/transaction/importRows").len(), 3);
			tester
				.get(&Finder::text(
					"Could not confirm rows 1003–1502. Check the register before importing them again.",
				))
				.unwrap();
			tester
				.get(&Finder::text("Could not save rows 1503–2401, 2403–2501."))
				.unwrap();

			// One locked row keeps its batch, so that batch goes one by one.
			LOCKED.set(Some("created-250"));
			tap(&mut tester, "Remove these 1000 transactions");
			settled(&mut tester, &button("Remove these 1 transactions")).await;
			assert_eq!(requests_for(&requests, "/transaction/deleteMany").len(), 5);
			let single: HashSet<_> = requests_for(&requests, "/transaction/delete")
				.iter()
				.map(|r| r["transactionId"].as_str().unwrap().to_owned())
				.collect();
			assert_eq!(
				single,
				(201..=400).map(|n| format!("created-{n}")).collect()
			);
			tester
				.get(&Finder::text(
					"Could not confirm removal of 1 transactions.",
				))
				.unwrap();
			LOCKED.set(None);
			IMPORTS_LEFT.set(None);
		})
		.await;
}
