//! The `documents` group of `receipt_endpoint_test.dart`, plus the earlier
//! matching engine's rules.

use std::cell::Cell;
use std::rc::Rc;

use super::super::super::documents::Reading;
use super::super::super::documents::score_match;
use super::*;

struct D {
	t: T,
	card: Account,
	savings: Account,
}

impl D {
	async fn new() -> Self {
		let t = T::new().await;
		let card = t.account(t.personal, "Everyday card", "GBP").await;
		let savings = t.account(t.personal, "Euro savings", "EUR").await;
		Self { t, card, savings }
	}

	async fn keep(&self, bytes: &[u8], extra: Value) -> Result<Value, Refused> {
		self.keep_in(self.t.personal, bytes, "Scan.pdf", "application/pdf", extra).await
	}

	async fn keep_in(&self, entity: Id<Entity>, bytes: &[u8], name: &str, mime: &str, extra: Value) -> Result<Value, Refused> {
		let t = &self.t;
		let upload = t.stage(entity, true, bytes, mime, name).await;
		let mut args = json!({"entityId":entity,"receiptId":upload["receiptId"]});
		args.as_object_mut()
			.unwrap()
			.extend(extra.as_object().unwrap().clone());
		t.call(Some(&t.me), "receipt/keepInInbox", args).await
	}

	async fn doc(&self, method: &str, args: Value) -> Value {
		let mut args = args;
		args["entityId"] = json!(self.t.personal);
		self.t.ok(&self.t.me, &format!("document/{method}"), args).await
	}

	async fn doc_refused(&self, method: &str, args: Value, code: &str) -> Refused {
		let mut args = args;
		args["entityId"] = json!(self.t.personal);
		self.t
			.refused(Some(&self.t.me), &format!("document/{method}"), args, code)
			.await
	}
}

fn reading(supplier: Option<&str>, date: Option<&str>, currency: Option<&str>, total: Option<i64>) -> extract::Extraction {
	extract::Extraction {
		supplier: supplier.map(str::to_owned),
		date: date.map(str::to_owned),
		currency_code: currency.map(str::to_owned),
		total_minor: total,
		..extract::Extraction::default()
	}
}

fn ids(list: &Value, key: &str) -> Vec<String> {
	list.as_array().unwrap().iter().map(|v| str_id(&v[key])).collect()
}

#[test]
fn keeps_a_titled_multi_page_scan_in_a_personal_or_business_budget() {
	run(|| async {
		let d = D::new().await;
		let t = &d.t;
		let scan = d
			.keep(&scanned_pdf(), json!({"title":"  Car insurance renewal  ","pageCount":3}))
			.await
			.unwrap();
		assert_eq!(scan["title"], "Car insurance renewal");
		assert_eq!(scan["pageCount"], 3);
		assert_eq!(scan["linkCount"], 0);
		assert_eq!(t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await, json!([scan]));

		let business = d
			.keep_in(t.book, &scanned_pdf(), "Scan.pdf", "application/pdf", json!({}))
			.await
			.unwrap();
		assert_eq!(business["title"], Value::Null);
		let listed = t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.book})).await;
		assert_eq!(ids(&listed, "id"), [str_id(&business["id"])]);

		let renamed = d.doc("rename", json!({"documentId":scan["id"],"title":"Insurance 2027"})).await;
		assert_eq!(renamed["title"], "Insurance 2027");
		let cleared = d.doc("rename", json!({"documentId":scan["id"],"title":" "})).await;
		assert_eq!(cleared["title"], Value::Null);
	});
}

#[test]
fn refuses_pages_on_a_photo_too_many_pages_and_long_titles() {
	run(|| async {
		let d = D::new().await;
		for extra in [
			json!({"pageCount":0}),
			json!({"pageCount":MAX_SCAN_PAGES + 1}),
			json!({"title":"x".repeat(151)}),
		] {
			assert_eq!(d.keep(&scanned_pdf(), extra).await.unwrap_err().code, BAD);
		}
		let photo = d
			.keep_in(d.t.personal, &png(&receipt_image()), "Photo.png", "image/png", json!({"pageCount":1}))
			.await;
		assert_eq!(photo.unwrap_err().code, BAD);
	});
}

#[test]
fn attaches_to_transactions_and_accounts_once_each_and_detaches() {
	run(|| async {
		let d = D::new().await;
		let t = &d.t;
		let scan = d.keep(&scanned_pdf(), json!({"title":"Laptop invoice"})).await.unwrap();
		let bought = t.spend(&d.card, 89900, day(2026, 11, 20), "", Some("Laptop Shop")).await;

		let link = d
			.doc("link", json!({"documentId":scan["id"],"transactionId":bought.id}))
			.await;
		assert_eq!(link["label"], "Laptop Shop");
		assert_eq!(link["amountMinor"], -89900);
		assert_eq!(link["currencyCode"], "GBP");
		assert_eq!(&link["date"].as_str().unwrap()[..10], "2026-11-20");
		assert_eq!(link["suggested"], false);
		let again = d
			.doc("link", json!({"documentId":scan["id"],"transactionId":bought.id,"suggested":true}))
			.await;
		assert_eq!(again["id"], link["id"]);

		let on_account = d.doc("link", json!({"documentId":scan["id"],"accountId":d.card.id})).await;
		assert_eq!(on_account["label"], "Everyday card");
		let links = d.doc("listLinks", json!({"documentId":scan["id"]})).await;
		assert_eq!(ids(&links, "id"), [str_id(&link["id"]), str_id(&on_account["id"])]);
		let attached = d.doc("listForTransaction", json!({"transactionId":bought.id})).await;
		assert_eq!(attached.as_array().unwrap().len(), 1);
		assert_eq!(attached[0]["linkCount"], 2);
		let on_card = d.doc("listForAccount", json!({"accountId":d.card.id})).await;
		assert_eq!(ids(&on_card, "id"), [str_id(&scan["id"])]);

		d.doc_refused("link", json!({"documentId":scan["id"]}), BAD).await;
		d.doc_refused(
			"link",
			json!({"documentId":scan["id"],"transactionId":bought.id,"accountId":d.card.id}),
			BAD,
		)
		.await;

		d.doc("unlink", json!({"linkId":link["id"]})).await;
		assert_eq!(d.doc("listForTransaction", json!({"transactionId":bought.id})).await, json!([]));
		d.doc_refused("unlink", json!({"linkId":link["id"]}), GONE).await;

		// Deleting the transaction and its account leaves the remaining link
		// pointing at nothing; it is not shown or counted, and the document
		// stays.
		bought.destroy(t.db()).await.unwrap();
		d.card.clone().destroy(t.db()).await.unwrap();
		assert_eq!(d.doc("listLinks", json!({"documentId":scan["id"]})).await, json!([]));
		let inbox = t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await;
		assert_eq!(inbox[0]["linkCount"], 0);
	});
}

#[test]
fn keeps_documents_and_links_within_their_own_budget_and_owner() {
	run(|| async {
		let d = D::new().await;
		let t = &d.t;
		let scan = d.keep(&scanned_pdf(), json!({})).await.unwrap();
		let elsewhere = t.account(t.book, "Business current", "GBP").await;
		d.doc_refused("link", json!({"documentId":scan["id"],"accountId":elsewhere.id}), GONE)
			.await;
		t.refused(Some(&t.me), "document/listLinks", json!({"entityId":t.book,"documentId":scan["id"]}), GONE)
			.await;
		let stranger = t.stranger("stranger").await;
		for method in ["listLinks", "suggest", "delete"] {
			t.refused(
				Some(&stranger),
				&format!("document/{method}"),
				json!({"entityId":t.personal,"documentId":scan["id"]}),
				DENIED,
			)
			.await;
		}
	});
}

#[test]
fn suggests_the_matching_transaction_once_and_reuses_the_reading() {
	run(|| async {
		let d = D::new().await;
		let t = &d.t;
		let scan = d.keep(&scanned_pdf(), json!({"title":"Tesco shop"})).await.unwrap();
		let matched = t.spend(&d.card, 2450, day(2026, 11, 28), "", Some("TESCO STORES 2041")).await;
		// The same amount a week away ranks next: an exact amount says more
		// than a name.
		let same_amount = t.spend(&d.card, 2450, day(2026, 11, 22), "Corner shop", None).await;
		// The name the same day with another amount still counts, last.
		let same_name = t.spend(&d.card, 310, day(2026, 11, 29), "Tesco Express", None).await;
		// Not suggested: another currency, too far away, or a date alone.
		t.spend(&d.savings, 2450, day(2026, 11, 29), "", None).await;
		t.spend(&d.card, 2450, day(2026, 10, 2), "", Some("Tesco")).await;
		t.spend(&d.card, 999, day(2026, 11, 29), "", None).await;

		let reads = Rc::new(Cell::new(0));
		let counted = reads.clone();
		read_as(move |_, mime, base| {
			counted.set(counted.get() + 1);
			assert_eq!(mime, "application/pdf");
			assert_eq!(base, "GBP");
			Ok(reading(Some("Tesco Stores Ltd"), Some("2026-11-29"), Some("GBP"), Some(2450)))
		});

		let first = d.doc("suggest", json!({"documentId":scan["id"]})).await;
		assert_eq!(first["supplier"], "Tesco Stores Ltd");
		assert_eq!(&first["date"].as_str().unwrap()[..19], "2026-11-29T00:00:00");
		assert_eq!(first["totalMinor"], 2450);
		assert_eq!(first["currencyCode"], "GBP");
		assert_eq!(
			ids(&first["suggestions"], "transactionId"),
			[matched.id.to_string(), same_amount.id.to_string(), same_name.id.to_string()]
		);
		let best = &first["suggestions"][0];
		assert_eq!(best["amountMatches"], true);
		assert_eq!(best["nameMatches"], true);
		assert_eq!(best["daysApart"], 1);
		assert_eq!(best["label"], "TESCO STORES 2041");
		assert_eq!(best["amountMinor"], -2450);
		assert_eq!(best["currencyCode"], "GBP");

		d.doc("link", json!({"documentId":scan["id"],"transactionId":matched.id,"suggested":true}))
			.await;
		let second = d.doc("suggest", json!({"documentId":scan["id"]})).await;
		assert_eq!(reads.get(), 1);
		assert_eq!(
			ids(&second["suggestions"], "transactionId"),
			[same_amount.id.to_string(), same_name.id.to_string()]
		);
		let links = d.doc("listLinks", json!({"documentId":scan["id"]})).await;
		assert_eq!(links.as_array().unwrap().len(), 1);
		assert_eq!(links[0]["suggested"], true);
	});
}

#[test]
fn a_document_that_cannot_be_read_suggests_nothing_and_is_not_read_again() {
	run(|| async {
		let d = D::new().await;
		let scan = d.keep(&scanned_pdf(), json!({})).await.unwrap();
		d.t.spend(&d.card, 2450, Utc::now(), "", None).await;
		let reads = Rc::new(Cell::new(0));
		let counted = reads.clone();
		read_as(move |_, _, _| {
			counted.set(counted.get() + 1);
			Err(extract::ExtractionError("unreadable".into()))
		});
		let first = d.doc("suggest", json!({"documentId":scan["id"]})).await;
		assert_eq!(first["suggestions"], json!([]));
		assert_eq!(first["totalMinor"], Value::Null);
		d.doc("suggest", json!({"documentId":scan["id"]})).await;
		assert_eq!(reads.get(), 1);
	});
}

/// A reading that ran out of time, or a page this server cannot recognise
/// yet, leaves the document unread: the next call reads it again and a
/// successful reading is then kept.
#[test]
fn a_failed_reading_leaves_the_document_unread_until_one_succeeds() {
	for failure in [
		"Receipt recognition timed out. Try a smaller or clearer document.",
		"Receipt recognition is unavailable for photos and scanned pages on this server. Enter the details yourself.",
	] {
		run(move || async move {
			let d = D::new().await;
			let scan = d.keep(&scanned_pdf(), json!({})).await.unwrap();
			let spent = d.t.spend(&d.card, 2450, Utc::now(), "", None).await;
			let reads = Rc::new(Cell::new(0));
			let counted = reads.clone();
			read_as(move |_, _, _| {
				counted.set(counted.get() + 1);
				if counted.get() < 3 {
					Err(extract::ExtractionError(failure.into()))
				} else {
					Ok(reading(Some("Corner Cafe"), None, Some("GBP"), Some(2450)))
				}
			});
			for _ in 0..2 {
				let failed = d.doc("suggest", json!({"documentId":scan["id"]})).await;
				assert_eq!(failed["suggestions"], json!([]));
				assert_eq!(failed["totalMinor"], Value::Null);
			}
			let stored = d.t.row(&scan["id"]).await.unwrap();
			assert!(!stored.read && stored.review.is_none(), "{failure}");
			let found = d.doc("suggest", json!({"documentId":scan["id"]})).await;
			assert_eq!(found["totalMinor"], 2450);
			assert_eq!(ids(&found["suggestions"], "transactionId"), [spent.id.to_string()]);
			// Read once it succeeded: the reading is reused from now on.
			d.doc("suggest", json!({"documentId":scan["id"]})).await;
			assert_eq!(reads.get(), 3, "{failure}");
		});
	}
}

#[test]
fn an_undated_total_looks_back_over_recent_spending() {
	run(|| async {
		let d = D::new().await;
		let scan = d.keep(&scanned_pdf(), json!({})).await.unwrap();
		let today = Utc::now().date_naive().and_time(chrono::NaiveTime::MIN).and_utc();
		let recent = d.t.spend(&d.card, 1299, today - Duration::days(20), "", None).await;
		read_as(|_, _, _| Ok(reading(None, None, None, Some(1299))));
		let found = d.doc("suggest", json!({"documentId":scan["id"]})).await;
		assert_eq!(ids(&found["suggestions"], "transactionId"), [recent.id.to_string()]);
		assert_eq!(found["suggestions"][0]["daysApart"], Value::Null);
	});
}

#[test]
fn deleting_a_document_removes_its_file_and_its_links() {
	run(|| async {
		let d = D::new().await;
		let t = &d.t;
		let scan = d.keep(&scanned_pdf(), json!({})).await.unwrap();
		d.doc("link", json!({"documentId":scan["id"],"accountId":d.card.id})).await;
		let stored = t.row(&scan["id"]).await.unwrap();
		d.doc("delete", json!({"documentId":scan["id"]})).await;
		assert_eq!(t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await, json!([]));
		assert_eq!(
			DocumentLink::query()
				.filter(|l| l.document_id.eq(stored.id))
				.count(t.db())
				.await
				.unwrap(),
			0
		);
		assert!(!t.exists(&format!("receipts/{}/{}", t.personal, stored.id)).await);
		t.refused(
			Some(&t.me),
			"receipt/getInboxDownload",
			json!({"entityId":t.personal,"receiptId":scan["id"]}),
			GONE,
		)
		.await;
	});
}

/// Not in the earlier suite: the cap of 25 links per document.
#[test]
fn a_document_attaches_to_at_most_twenty_five_things() {
	run(|| async {
		let d = D::new().await;
		let t = &d.t;
		let scan = d.keep(&scanned_pdf(), json!({})).await.unwrap();
		let mut first = None;
		for n in 0..25 {
			let account = t.account(t.personal, &format!("Account {n}"), "GBP").await;
			let link = d.doc("link", json!({"documentId":scan["id"],"accountId":account.id})).await;
			first.get_or_insert((account.id, link["id"].clone()));
		}
		let (first_account, first_link) = first.unwrap();
		let one_more = t.account(t.personal, "One more", "GBP").await;
		let refused = d
			.doc_refused("link", json!({"documentId":scan["id"],"accountId":one_more.id}), BAD)
			.await;
		assert_eq!(refused.message, "This document is attached to 25 things already.");
		// An existing link is still returned at the cap.
		let again = d.doc("link", json!({"documentId":scan["id"],"accountId":first_account})).await;
		assert_eq!(again["id"], first_link);
	});
}

/// The earlier engine's `scoreMatch` rules, case by case.
#[test]
fn score_match_weighs_amount_then_name_then_date() {
	let at = day(2026, 11, 29);
	let read = |supplier, total| Reading {
		date: Some(at),
		total_minor: total,
		currency_code: Some("GBP"),
		supplier,
	};
	// Amount, name and the same day.
	let best = score_match(read(Some("Tesco"), Some(2450)), -2450, "GBP", at, &["TESCO STORES 2041"]).unwrap();
	assert_eq!((best.score, best.amount_matches, best.name_matches, best.days_apart), (12, true, true, Some(0)));
	// Another currency is not an amount match.
	assert_eq!(score_match(read(None, Some(2450)), -2450, "EUR", at, &[]), None);
	// A name alone needs a date within three days.
	assert!(score_match(read(Some("Tesco"), None), -1, "GBP", at - Duration::days(3), &["Tesco"]).is_some());
	assert_eq!(score_match(read(Some("Tesco"), None), -1, "GBP", at - Duration::days(4), &["Tesco"]), None);
	// A date alone is never enough.
	assert_eq!(score_match(read(None, None), -1, "GBP", at, &[]), None);
	// Zero and negative totals never match an amount.
	assert_eq!(score_match(read(None, Some(0)), 0, "GBP", at, &[]), None);
	// Two-letter words and ignored words never match a name.
	assert_eq!(score_match(read(Some("The Co Ltd"), None), -1, "GBP", at, &["The Co Ltd"]), None);
	// Date weight: 0 days 3, up to 3 days 2, up to 7 days 1, beyond 0.
	for (days, weight) in [(0, 3), (3, 2), (7, 1), (8, 0)] {
		let m = score_match(read(None, Some(5)), 5, "GBP", at + Duration::days(days), &[]).unwrap();
		assert_eq!(m.score, 6 + weight, "{days}");
	}
	// An undated reading has no distance and no date weight.
	let undated = Reading {
		date: None,
		..read(None, Some(5))
	};
	let m = score_match(undated, -5, "GBP", at, &[]).unwrap();
	assert_eq!((m.score, m.days_apart), (6, None));
}

/// The earlier server's cascade: deleting a transaction in the register
/// removes its document links, and the document and its other links stay.
#[test]
fn deleting_a_linked_transaction_removes_its_links_and_keeps_the_document() {
	run(|| async {
		let d = D::new().await;
		let t = &d.t;
		let scan = d.keep(&scanned_pdf(), json!({"title":"Laptop invoice"})).await.unwrap();
		let bought = t.spend(&d.card, 89900, day(2026, 11, 20), "", Some("Laptop Shop")).await;
		let other = t.spend(&d.card, 1200, day(2026, 11, 21), "", None).await;
		d.doc("link", json!({"documentId":scan["id"],"transactionId":bought.id})).await;
		let kept = d.doc("link", json!({"documentId":scan["id"],"transactionId":other.id})).await;
		let on_account = d.doc("link", json!({"documentId":scan["id"],"accountId":d.card.id})).await;

		t.ok(&t.me, "transaction/delete", json!({"transactionId":bought.id})).await;

		// The row itself is gone, not only hidden.
		let rows = DocumentLink::query()
			.filter(|l| l.entity_id.eq(t.personal))
			.all(t.db())
			.await
			.unwrap();
		assert_eq!(rows.len(), 2);
		assert!(rows.iter().all(|l| l.transaction_id != Some(bought.id)));
		let links = d.doc("listLinks", json!({"documentId":scan["id"]})).await;
		let mut listed = ids(&links, "id");
		listed.sort();
		let mut expected = vec![str_id(&kept["id"]), str_id(&on_account["id"])];
		expected.sort();
		assert_eq!(listed, expected);
		let inbox = t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await;
		assert_eq!(ids(&inbox, "id"), [str_id(&scan["id"])]);
		assert_eq!(inbox[0]["linkCount"], 2);
		assert_eq!(d.doc("listForTransaction", json!({"transactionId":other.id})).await[0]["id"], scan["id"]);
	});
}
