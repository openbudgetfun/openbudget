//! The register's flags, filters, sort, date range, bulk delete, CSV
//! export, duplicate warning, payee rules and typed exchange rates. These
//! port the earlier app's transaction list and entry tests for the same
//! behaviour; the names keep theirs where one existed.

use super::*;

/// Ticks the two listed rows on a wide register, then closes the details
/// pane so only the bulk bar's actions remain.
async fn check_both(tester: &mut WidgetTester) {
	for id in ["register-row-first", "register-row-second"] {
		tester.tap(&Finder::test_id(id)).unwrap();
		tester
			.press_key(&Finder::test_id(id), KeyPress::new("x"))
			.unwrap();
	}
	appeared(tester, &Finder::text("2 selected")).await;
	tester
		.press_key(
			&Finder::test_id("register-row-second"),
			KeyPress::new("Escape"),
		)
		.unwrap();
	tester.pump();
}

fn row_top(tester: &WidgetTester, id: &str) -> f32 {
	tester
		.find(&Finder::test_id(format!("register-row-{id}")))
		.unwrap()
		.frame
		.y
}

#[tokio::test(flavor = "current_thread")]
async fn flag_a_transaction_from_its_details_and_undo_it() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			let selection = Finder::test_id("register-row-first");
			appeared(&mut tester, &selection).await;
			tester.tap(&selection).unwrap();
			appeared(&mut tester, &Finder::test_id("register-inspector")).await;
			tap(&mut tester, "Red flag");
			notice(&mut tester, "Flagged 1 transaction.").await;
			assert_eq!(
				requests_for(&requests, "/transaction/setFlag"),
				[json!({"transactionIds":["first"],"flag":"red"})]
			);
			// The colour is said in words as well as drawn.
			let label = tester
				.find(&Finder::test_id("register-row-first"))
				.unwrap()
				.props
				.accessibility_label
				.clone()
				.unwrap_or_default();
			assert!(label.ends_with("red flag"), "{label}");
			tester.get(&Finder::test_id("register-flag")).unwrap();
			tap(&mut tester, "Undo");
			notice(&mut tester, "Undone: Flagged 1 transaction.").await;
			assert_eq!(
				requests_for(&requests, "/transaction/setFlag")[1],
				json!({"transactionIds":["first"],"flag":null})
			);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn bulk_flag_sets_one_colour_on_every_checked_row() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			check_both(&mut tester).await;
			tap(&mut tester, "Flag");
			tap(&mut tester, "Blue flag");
			notice(&mut tester, "Flagged 2 transactions.").await;
			let sent = requests_for(&requests, "/transaction/setFlag");
			assert_eq!(sent.len(), 1);
			assert_eq!(sent[0]["flag"], json!("blue"));
			let mut ids: Vec<_> = sent[0]["transactionIds"]
				.as_array()
				.unwrap()
				.iter()
				.map(|id| id.as_str().unwrap().to_owned())
				.collect();
			ids.sort();
			assert_eq!(ids, ["first", "second"]);
			// Both rows now wear the flag.
			assert_eq!(tester.find_all(&Finder::test_id("register-flag")).len(), 2);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn bulk_delete_asks_first_then_deletes_each_row_and_undo_adds_them_back() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			check_both(&mut tester).await;
			tap(&mut tester, "Delete");
			appeared(
				&mut tester,
				&Finder::text("Delete 2 transactions? Undo brings them back as new transactions."),
			)
			.await;
			// Keeping them sends nothing.
			tap(&mut tester, "Keep them");
			assert!(
				tester
					.query(&Finder::test_id("register-bulk-delete"))
					.unwrap()
					.is_none()
			);
			tap(&mut tester, "Delete");
			tap(&mut tester, "Delete transactions");
			notice(&mut tester, "Deleted 2 transactions.").await;
			let mut deleted: Vec<_> = requests_for(&requests, "/transaction/delete")
				.into_iter()
				.map(|body| body["transactionId"].as_str().unwrap().to_owned())
				.collect();
			deleted.sort();
			assert_eq!(deleted, ["first", "second"]);
			tap(&mut tester, "Undo");
			notice(&mut tester, "Restored as new transactions.").await;
			assert_eq!(requests_for(&requests, "/transaction/create").len(), 2);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn income_and_spending_filters_keep_their_own_rows() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (nav, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Income");
			appeared(
				&mut tester,
				&Finder::text("No transactions match this filter."),
			)
			.await;
			assert!(
				matches!(nav.current(), Route::Accounts(route) if route.f.as_deref() == Some("income"))
			);
			tap(&mut tester, "Outgoings");
			appeared(&mut tester, &Finder::test_id("register-row-second")).await;
			appeared(&mut tester, &Finder::text("2 results")).await;
			// The server keeps to the status; the request asks it to.
			tap(&mut tester, "Reconciled");
			tokio::time::timeout(Duration::from_secs(3), async {
				while requests_for(&requests, "/transaction/list")
					.last()
					.is_none_or(|body| body["query"]["status"] != json!("reconciled"))
				{
					tokio::time::sleep(Duration::from_millis(8)).await;
					tester.pump();
				}
			})
			.await
			.unwrap();
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn sort_and_date_range_change_the_list_and_its_read() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-second")).await;
			assert!(row_top(&tester, "first") < row_top(&tester, "second"));
			tap(&mut tester, "Sort and filter");
			tester
				.tap(&Finder::aria_role(Role::Radio, "Amount (highest first)"))
				.unwrap();
			tester.pump();
			assert!(row_top(&tester, "second") < row_top(&tester, "first"));
			tester
				.tap(&Finder::aria_role(Role::Radio, "Description (A to Z)"))
				.unwrap();
			tester.pump();
			assert!(row_top(&tester, "second") < row_top(&tester, "first"));

			// A range reads the account again with both ends; a backwards
			// one is pointed out and not applied.
			enter(&mut tester, "From", "2026-12-31");
			enter(&mut tester, "To", "2026-12-01");
			appeared(
				&mut tester,
				&Finder::text("Enter dates as YYYY-MM-DD, with From on or before To."),
			)
			.await;
			assert!(
				requests_for(&requests, "/transaction/list")
					.iter()
					.all(|body| body["query"].get("fromDate").is_none())
			);
			enter(&mut tester, "From", "2026-12-01");
			enter(&mut tester, "To", "2026-12-31");
			tokio::time::timeout(Duration::from_secs(3), async {
				while !requests_for(&requests, "/transaction/list")
					.iter()
					.any(|body| body["query"]["toDate"] == json!("2026-12-31T00:00:00.000Z"))
				{
					tokio::time::sleep(Duration::from_millis(8)).await;
					tester.pump();
				}
			})
			.await
			.unwrap();
			let read = requests_for(&requests, "/transaction/list")
				.into_iter()
				.rev()
				.find(|body| body["query"].get("toDate").is_some())
				.unwrap();
			assert_eq!(read["query"]["fromDate"], json!("2026-12-01T00:00:00.000Z"));
			assert_eq!(read["query"]["toDate"], json!("2026-12-31T00:00:00.000Z"));
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn export_writes_the_visible_rows_as_exact_decimals() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, _) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Sort and filter");
			tap(&mut tester, "Export CSV");
			// Away from a browser, the CSV is shown to select and copy.
			appeared(&mut tester, &Finder::test_id("register-export-text")).await;
			tester
				.get(&Finder::text("Select the text below to copy it."))
				.unwrap();
			let text = tester
				.find(&Finder::test_id("register-export-text"))
				.unwrap()
				.props
				.value
				.clone()
				.unwrap_or_default();
			assert_eq!(
				text,
				"Date,Description,Amount,Memo,Status\n\
				 2026-12-02,Corner Fresh,-4.00,,uncleared\n\
				 2026-12-02,Bookshop and stationers near the railway station,-5.00,\
				 This long memo must always end before the spent column begins.,uncleared\n"
			);
			tap(&mut tester, "Hide the CSV");
			assert!(
				tester
					.query(&Finder::test_id("register-export-text"))
					.unwrap()
					.is_none()
			);
			tap(&mut tester, "Close sort and filter");
			assert!(
				tester
					.query(&Finder::test_id("register-view-sheet"))
					.unwrap()
					.is_none()
			);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn entry_warns_of_a_possible_duplicate_and_fills_the_category_from_a_rule() {
	tokio::task::LocalSet::new()
		.run_until(async {
			// The rule names Groceries; the payee was last used with a
			// category this month does not have, which would leave the
			// field unset if it won.
			RULE.set(Some("food"));
			LAST_USED.set("transport");
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 390.0, 844.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Add transaction");
			appeared(&mut tester, &button("Corner Fresh")).await;
			for key in ["4", "Decimal point", "0", "0"] {
				tap(&mut tester, key);
			}
			// Nothing is asked while only the amount is in.
			assert!(requests_for(&requests, "/transaction/findDuplicates").is_empty());
			tap(&mut tester, "Corner Fresh");
			appeared(&mut tester, &Finder::test_id("register-duplicate")).await;
			tester
				.get(&Finder::text(
					"Possible duplicate: 1 transaction for this amount within 3 days.",
				))
				.unwrap();
			let day = super::super::table::wire_day(crate::services::entity_today("UTC").unwrap());
			assert_eq!(
				requests_for(&requests, "/transaction/findDuplicates")
					.last()
					.unwrap(),
				&json!({"accountId":"bank","date":day,"amountMinor":-400})
			);
			appeared(&mut tester, &Finder::text("Category filled in by a rule.")).await;
			tester.get(&button("Category: Groceries")).unwrap();
			assert_eq!(
				requests_for(&requests, "/transactionRule/findMatchingEnvelope"),
				[json!({"entityId":"budget","payeeId":"market"})]
			);
			RULE.set(None);
			LAST_USED.set("food");
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_rule_never_replaces_a_category_already_chosen() {
	tokio::task::LocalSet::new()
		.run_until(async {
			// A rule to a category this month lacks: had it replaced the
			// choice, the field would read "Choose category" again.
			RULE.set(Some("transport"));
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 390.0, 844.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Add transaction");
			appeared(&mut tester, &button("Corner Fresh")).await;
			for key in ["1", "2"] {
				tap(&mut tester, key);
			}
			tap(&mut tester, "Category: Choose category");
			let groceries = button("Groceries, £20.00 available");
			appeared(&mut tester, &groceries).await;
			tester.tap(&groceries).unwrap();
			appeared(&mut tester, &button("Category: Groceries")).await;
			tap(&mut tester, "Corner Fresh");
			tokio::time::timeout(Duration::from_secs(3), async {
				while requests_for(&requests, "/transactionRule/findMatchingEnvelope").is_empty() {
					tokio::time::sleep(Duration::from_millis(8)).await;
					tester.pump();
				}
			})
			.await
			.unwrap();
			for _ in 0..20 {
				tokio::time::sleep(Duration::from_millis(8)).await;
				tester.pump();
			}
			tester.get(&button("Category: Groceries")).unwrap();
			assert!(
				tester
					.query(&Finder::text("Category filled in by a rule."))
					.unwrap()
					.is_none()
			);
			RULE.set(None);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn import_review_files_a_payee_under_its_rule() {
	tokio::task::LocalSet::new()
		.run_until(async {
			RULE.set(Some("transport"));
			let (session, requests) = fixture(false).await;
			let (_, mut tester) = mount(path(), session, 1440.0, 900.0);
			appeared(&mut tester, &Finder::test_id("register-row-first")).await;
			tap(&mut tester, "Import");
			enter(
				&mut tester,
				"Paste CSV",
				"Date,Description,Amount\n2026-12-02,Corner Fresh,-6.00",
			);
			tap(&mut tester, "Review import");
			appeared(
				&mut tester,
				&button("Category for Corner Fresh, 2 Dec: Transport"),
			)
			.await;
			assert_eq!(
				requests_for(&requests, "/transactionRule/findMatchingEnvelope"),
				[json!({"entityId":"budget","payeeId":"market"})]
			);
			// With a rule, the last-used category is not asked for.
			assert!(requests_for(&requests, "/payee/lastUsedEnvelopeId").is_empty());
			RULE.set(None);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_foreign_entry_can_be_saved_at_a_typed_rate() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests) = fixture(false).await;
			let route = Accounts::for_account("budget", Some("usd".into()));
			let (_, mut tester) = mount(route, session, 390.0, 844.0);
			appeared(&mut tester, &button("Add transaction")).await;
			tap(&mut tester, "Add transaction");
			appeared(&mut tester, &button("Corner Fresh")).await;
			for key in ["1", "0"] {
				tap(&mut tester, key);
			}
			// The stored quote converts first.
			appeared(
				&mut tester,
				&Finder::text("About £12.50 · 1 USD = 1.25 GBP · market rate from 27 Nov 2026"),
			)
			.await;
			tap(&mut tester, "Set rate");
			// The field starts at the stored quote.
			appeared(&mut tester, &Finder::label("Exchange rate")).await;
			assert_eq!(
				crate::test_api::number_in(&tester, "Exchange rate").as_deref(),
				Some("1.25")
			);
			// Asking for it puts the amount's keypad away, so it is in view.
			assert!(tester.query(&Finder::test_id("register-keypad")).unwrap().is_none());
			enter(&mut tester, "Exchange rate", "0");
			// Said beside the rate, and as why Save waits, both now in view.
			let invalid = Finder::text("Enter a positive rate, for example 0.79");
			assert_eq!(tester.find_all(&invalid).len(), 2);
			enter(&mut tester, "Exchange rate", "0.79");
			appeared(
				&mut tester,
				&Finder::text("About £7.90 · 1 USD = 0.79 GBP · your rate"),
			)
			.await;
			let save = format!(
				"Save {}",
				crate::components::balances::budget_amount(1000, "USD")
			);
			appeared(&mut tester, &button(&save)).await;
			tap(&mut tester, &save);
			tokio::time::timeout(Duration::from_secs(3), async {
				while requests_for(&requests, "/transaction/create").is_empty() {
					tokio::time::sleep(Duration::from_millis(8)).await;
					tester.pump();
				}
			})
			.await
			.unwrap_or_else(|_| panic!("no create\n{}", tester.describe()));
			let create = &requests_for(&requests, "/transaction/create")[0];
			assert_eq!(create["input"]["accountId"], json!("usd"));
			assert_eq!(create["input"]["amountMinor"], json!(-1000));
			assert_eq!(create["input"]["fxRate"], json!("0.79"));
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn hidden_register_masks_rendered_and_spoken_amounts_and_blocks_csv() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, _) = fixture(false).await;
			let (_, mut t) = mount(path(), session, 1440., 1100.);
			appeared(&mut t, &Finder::test_id("register-row-first")).await;
			assert!(t.describe().contains("4.00"));
			tap(&mut t, "Hide amounts");
			t.pump();
			let surface = t.surface();
			let mut stack = vec![surface.root().unwrap()];
			let mut masks = 0;
			while let Some(id) = stack.pop() {
				let props = surface.props(id);
				for text in [
					props.text.as_deref(),
					props.accessibility_label.as_deref(),
					props.value.as_deref(),
					props.aria().description.as_deref(),
					props.aria().value_text.as_deref(),
				]
				.into_iter()
				.flatten()
				{
					assert!(!text.contains("4.00") && !text.contains("5.00"), "{text}");
					masks += usize::from(text.contains("••••"));
				}
				stack.extend_from_slice(surface.children(id));
			}
			assert!(masks >= 2);
			tap(&mut t, "Sort and filter");
			appeared(
				&mut t,
				&Finder::text("Show amounts to export or copy financial data."),
			)
			.await;
			assert!(t.find_all(&button("Export CSV")).is_empty());
			assert!(
				t.find_all(&Finder::test_id("register-export-text"))
					.is_empty()
			);
			let row = serde_json::from_value(row("first", "Corner Fresh", -400)).unwrap();
			assert!(crate::components::account_register::view::csv(&[row]).is_empty());
		})
		.await;
}
