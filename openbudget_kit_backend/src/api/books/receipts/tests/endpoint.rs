//! `receipt_endpoint_test.dart`: staging, reading, drafting, attaching and
//! keeping receipts, through the real routes.

use super::*;

#[test]
fn suggests_from_real_upload_retries_the_reviewed_draft_and_downloads_the_same_original() {
	run(|| async {
		let t = T::new().await;
		let bytes = text_pdf(&["RECEIPT", "Date: 2026-11-29", "Total: GBP 24.00"]);
		let stage = t.stage(t.book, false, &bytes, "application/pdf", "Receipt.pdf").await;
		let rid = &stage["receiptId"];
		let suggestion = t
			.ok(&t.me, "receipt/extract", json!({"entityId":t.book,"receiptId":rid}))
			.await;
		assert_eq!(suggestion["date"], "2026-11-29", "{suggestion}");
		assert_eq!(suggestion["details"]["totalMinor"], 2400);
		assert_eq!(suggestion["details"]["supplier"], Value::Null);
		assert!(
			suggestion["details"]["lines"]
				.as_array()
				.unwrap()
				.contains(&json!("Total: GBP 24.00"))
		);
		assert!(t.journals().await.is_empty());
		t.refused(Some(&t.me), "receipt/getDownload", json!({"entityId":t.book,"receiptId":rid}), GONE)
			.await;

		let review = json!({"currencyCode":"GBP","totalMinor":2900});
		let save = json!({"entityId":t.book,"receiptId":rid,"date":DATE,"lines":t.lines(2900),"review":review});
		let journal = t.ok(&t.me, "receipt/saveDraft", save.clone()).await;
		// A retry, as a second device or a lost answer sends it, returns the
		// same draft. The PostgreSQL rehearsal races the two.
		let retry = t.ok(&t.me, "receipt/saveDraft", save).await;
		assert_eq!(retry["id"], journal["id"]);
		assert_eq!(journal["status"], "draft");
		assert_eq!(journal["reference"], "");
		assert_eq!(journal["narration"], Value::Null);
		assert_eq!(&journal["date"].as_str().unwrap()[..10], DATE);
		assert_eq!(t.journals().await.len(), 1);
		let written = t
			.ok(&t.me, "ledger/listJournalLines", json!({"entityId":t.book,"journalId":journal["id"]}))
			.await;
		let column = |k: &str| written.as_array().unwrap().iter().map(|l| l[k].as_i64().unwrap()).collect::<Vec<_>>();
		assert_eq!(column("debitMinor"), [2900, 0]);
		assert_eq!(column("creditMinor"), [0, 2900]);

		let listed = t
			.ok(&t.me, "receipt/listForJournal", json!({"entityId":t.book,"journalId":journal["id"]}))
			.await;
		let [original] = listed.as_array().unwrap().as_slice() else {
			panic!("{listed}")
		};
		assert_eq!(original["fileName"], "Receipt.pdf");
		assert_eq!(original["review"]["totalMinor"], 2900);
		assert_eq!(original["review"]["supplier"], Value::Null);
		let url = t
			.ok(&t.me, "receipt/getDownload", json!({"entityId":t.book,"receiptId":original["id"]}))
			.await;
		let url = url.as_str().unwrap();
		let download = t.binary(url, None).await;
		assert_eq!(download.status, StatusCode::OK);
		assert_eq!(download.bytes, bytes);
		assert_eq!(download.content_type.as_deref(), Some("application/pdf"));
		assert!(download.content_disposition.unwrap().contains("attachment"));
		// The same path without its capability is not served. The earlier
		// server answered 404; a capability that does not verify answers 403.
		let public = format!(
			"https://example.org/api/storage/v1/blob?method=file&storage=private&path={}&exp=0&sig=x",
			url_path(url)
		);
		assert_eq!(t.binary(&public, None).await.status, StatusCode::FORBIDDEN);
	});
}

#[test]
fn attaches_to_a_posted_entry_without_another_journal_or_ledger_effect() {
	run(|| async {
		let t = T::new().await;
		let posted = t.post(2400).await;
		let lines = json!({"entityId":t.book,"journalId":posted["id"]});
		let before = t.ok(&t.me, "ledger/listJournalLines", lines.clone()).await;
		let file = jpeg(&receipt_image(), 75);
		let stage = t.stage(t.book, false, &file, "image/jpeg", "Receipt.jpg").await;
		let attach = json!({"entityId":t.book,"receiptId":stage["receiptId"],"journalId":posted["id"]});
		let attached = t.ok(&t.me, "receipt/attach", attach.clone()).await;
		let retry = t.ok(&t.me, "receipt/attach", attach).await;
		assert_eq!(retry["id"], attached["id"]);
		assert_eq!(attached["review"], Value::Null);
		assert_eq!(t.journals().await.len(), 1);
		assert_eq!(t.ok(&t.me, "ledger/listJournalLines", lines).await, before);
		t.refused(
			Some(&t.me),
			"receipt/saveDraft",
			json!({"entityId":t.book,"receiptId":stage["receiptId"],"date":DATE,"lines":t.lines(2400),"review":{"currencyCode":"GBP","totalMinor":2400}}),
			BAD,
		)
		.await;
		assert_eq!(t.journals().await.len(), 1);
	});
}

#[test]
fn authorizes_uploads_and_both_sides_of_a_link_within_the_same_entity() {
	run(|| async {
		let t = T::new().await;
		let stranger = t.stranger("stranger").await;
		let theirs = t.budget(&stranger, "Stranger book", "company").await;
		let (expense, checking) = t.chart(&stranger, theirs).await;
		let (expense, checking) = (json!(expense), json!(checking));
		let line = |a: &Value, debit: i64, credit: i64| json!({"ledgerAccountId":a,"currencyCode":"GBP","debitMinor":debit,"creditMinor":credit,"baseDebitMinor":debit,"baseCreditMinor":credit,"fxRate":"1","fxRateSource":"identity"});
		let draft = t
			.ok(&stranger, "ledger/saveDraftJournal", json!({"entityId":theirs,"date":DATE,"source":"manual","lines":[line(&expense,2400,0),line(&checking,0,2400)]}))
			.await;
		let stranger_journal = t
			.ok(&stranger, "ledger/postJournal", json!({"entityId":theirs,"journalId":draft["id"]}))
			.await;
		let owner_journal = t.post(2400).await;
		let file = png(&receipt_image());
		let stage = t.stage(t.book, false, &file, "image/png", "Receipt.png").await;
		let rid = &stage["receiptId"];
		let begin = json!({"entityId":t.book,"fileName":"Receipt.png","mimeType":"image/png","sizeBytes":file.len()});
		t.refused(None, "receipt/beginUpload", begin.clone(), ANONYMOUS).await;
		t.refused(Some(&stranger), "receipt/beginUpload", begin, DENIED).await;
		t.refused(Some(&stranger), "receipt/extract", json!({"entityId":theirs,"receiptId":rid}), GONE)
			.await;
		t.refused(
			Some(&t.me),
			"receipt/attach",
			json!({"entityId":t.book,"receiptId":rid,"journalId":stranger_journal["id"]}),
			GONE,
		)
		.await;
		t.ok(&t.me, "receipt/attach", json!({"entityId":t.book,"receiptId":rid,"journalId":owner_journal["id"]}))
			.await;
		t.refused(Some(&stranger), "receipt/getDownload", json!({"entityId":t.book,"receiptId":rid}), DENIED)
			.await;
		t.refused(
			Some(&stranger),
			"receipt/listForJournal",
			json!({"entityId":t.book,"journalId":owner_journal["id"]}),
			DENIED,
		)
		.await;
		t.refused(
			Some(&stranger),
			"receipt/listForJournal",
			json!({"entityId":theirs,"journalId":owner_journal["id"]}),
			GONE,
		)
		.await;
	});
}

#[test]
fn cancelling_a_staged_receipt_and_rejecting_mismatched_media_cause_no_ledger_writes() {
	run(|| async {
		let t = T::new().await;
		let bytes = png(&receipt_image());
		let pending = t.stage(t.book, false, &bytes, "image/png", "Cancelled.png").await;
		t.ok(&t.me, "receipt/discard", json!({"entityId":t.book,"receiptId":pending["receiptId"]}))
			.await;
		let save = |rid: &Value| json!({"entityId":t.book,"receiptId":rid,"date":DATE,"lines":t.lines(2400),"review":{"currencyCode":"GBP","totalMinor":2400}});
		t.refused(Some(&t.me), "receipt/saveDraft", save(&pending["receiptId"]), BAD).await;
		let invalid = t.stage(t.book, false, &bytes, "application/pdf", "Wrong.pdf").await;
		t.refused(Some(&t.me), "receipt/saveDraft", save(&invalid["receiptId"]), BAD).await;
		assert!(t.journals().await.is_empty());
	});
}

#[test]
fn uploads_real_receipt_bytes_above_the_json_request_limit() {
	run(|| async {
		let t = T::new().await;
		let mut noise = Noise::new();
		let image = RgbImage::from_fn(520, 540, |_, _| {
			let state = noise.next();
			Rgb([(state >> 24) as u8, (state >> 16) as u8, (state >> 8) as u8])
		});
		let bytes = png(&image);
		assert!(bytes.len() > 524_288);
		let stage = t.stage(t.book, false, &bytes, "image/png", "Large.png").await;
		assert!(stage["receiptId"].is_string());
		assert!(t.journals().await.is_empty());
	});
}

/// A photo, and a PDF whose page is only a picture, are read with the real
/// tools when they are installed, as the earlier server read them. Without
/// them extraction fails closed and the person enters the details. Either
/// way the original is kept exactly.
#[test]
fn reads_and_keeps_the_original() {
	let phone_photo = |receipt: &RgbImage| {
		let mut image = RgbImage::from_pixel(1800, 2400, Rgb([255, 255, 255]));
		let mut noise = Noise::new();
		for y in 2000..2400 {
			for x in 0..1800 {
				let state = noise.next();
				image.put_pixel(x, y, Rgb([(state >> 24) as u8, (state >> 16) as u8, (state >> 8) as u8]));
			}
		}
		let mut paper = RgbImage::from_pixel(1480, 1180, Rgb([255, 255, 255]));
		paste(&mut paper, receipt, 1400, 40, 40);
		image::imageops::replace(&mut image, &paper, 60, 120);
		let bytes = jpeg(&image, 75);
		assert!((524_289..=2 * 1024 * 1024).contains(&bytes.len()), "{}", bytes.len());
		bytes
	};
	for (file_name, mime) in [("Phone photo.jpg", "image/jpeg"), ("Scanned receipt.pdf", "application/pdf")] {
		run(|| async {
			let tools = ocr::installed("reads_and_keeps_the_original");
			let receipt = tools.as_ref().map_or_else(receipt_image, printed_receipt);
			let original = if mime == "image/jpeg" {
				phone_photo(&receipt)
			} else {
				scanned_pdf_of(&jpeg(&receipt, 75), 500, 400)
			};
			let t = T::new().await;
			let pending = t.stage(t.book, false, &original, mime, file_name).await;
			let suggestions = t
				.ok(&t.me, "receipt/extract", json!({"entityId":t.book,"receiptId":pending["receiptId"]}))
				.await;
			if tools.is_some() {
				assert_eq!(suggestions["details"]["totalMinor"], 2400, "{suggestions}");
				assert_eq!(suggestions["details"]["currencyCode"], "GBP");
			} else {
				assert_eq!(suggestions["details"]["totalMinor"], Value::Null);
				assert_eq!(
					suggestions["message"],
					"We could not read this receipt. You can enter the details yourself."
				);
			}
			let draft = t
				.ok(
					&t.me,
					"receipt/saveDraft",
					json!({"entityId":t.book,"receiptId":pending["receiptId"],"date":DATE,"lines":t.lines(2400),"review":{"currencyCode":"GBP","totalMinor":2400}}),
				)
				.await;
			let listed = t
				.ok(&t.me, "receipt/listForJournal", json!({"entityId":t.book,"journalId":draft["id"]}))
				.await;
			let [receipt] = listed.as_array().unwrap().as_slice() else {
				panic!("{listed}")
			};
			assert_eq!(receipt["sizeBytes"], original.len());
			assert_eq!(receipt["mimeType"], mime);
			assert_eq!(receipt["fileName"], file_name);
			let url = t
				.ok(&t.me, "receipt/getDownload", json!({"entityId":t.book,"receiptId":receipt["id"]}))
				.await;
			assert_eq!(t.binary(url.as_str().unwrap(), None).await.bytes, original);
		});
	}
}

#[test]
fn keeps_each_type_once_and_reopens_the_original_in_a_later_session() {
	for (name, mime, original) in [
		("Camera photo.jpg", "image/jpeg", jpeg(&receipt_image(), 75)),
		("Saved scan.png", "image/png", png(&receipt_image())),
		("Receipt scan.pdf", "application/pdf", scanned_pdf()),
	] {
		run(|| async {
			let t = T::new().await;
			let upload = t.stage(t.personal, true, &original, mime, &format!(" {name} ")).await;
			let rid = upload["receiptId"].clone();
			let at = json!({"entityId":t.personal,"receiptId":rid});
			assert_eq!(t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await, json!([]));
			t.refused(Some(&t.me), "receipt/getInboxDownload", at.clone(), GONE).await;

			let kept = t.ok(&t.me, "receipt/keepInInbox", at.clone()).await;
			let again = t.ok(&t.me, "receipt/keepInInbox", at.clone()).await;
			assert_eq!(again, kept);
			assert_eq!(kept["id"], rid);
			assert_eq!(kept["fileName"], name);
			assert_eq!(kept["mimeType"], mime);
			assert_eq!(kept["sizeBytes"], original.len());
			assert_eq!(kept["optimized"], false);
			assert_eq!(kept["originalSizeBytes"], Value::Null);

			let stored = t.row(&rid).await.unwrap();
			assert_eq!(stored.journal_id, None);
			assert_eq!(stored.expires_at, None);
			assert_eq!(stored.digest.as_deref(), Some(sha256(&original).as_str()));
			assert_eq!(Journal::query().filter(|j| j.entity_id.eq(t.personal)).count(t.db()).await.unwrap(), 0);
			assert_eq!(Transaction::query().filter(|j| j.entity_id.eq(t.personal)).count(t.db()).await.unwrap(), 0);

			let replay = t.binary(&upload_url(&upload), Some(&vec![0; original.len()])).await;
			assert_ne!(replay.status, StatusCode::OK);
			t.ok(&t.me, "receipt/discardInboxUpload", at.clone()).await;

			let list = t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await;
			assert_eq!(list, json!([kept]));
			let url = t.ok(&t.me, "receipt/getInboxDownload", at).await;
			let download = t.binary(url.as_str().unwrap(), None).await;
			assert_eq!(download.status, StatusCode::OK);
			assert_eq!(download.content_type.as_deref(), Some(mime));
			if mime == "application/pdf" {
				let disposition = download.content_disposition.unwrap();
				assert!(disposition.contains(&name.replace(' ', "%20")), "{disposition}");
			} else {
				// Viewers render an image whose response is not an attachment.
				assert_eq!(download.content_disposition, None);
			}
			assert_eq!(download.bytes, original);
		});
	}
}

#[test]
fn rejects_foreign_owners_and_other_entities_and_keeps_business_documents() {
	run(|| async {
		let t = T::new().await;
		let other = t.budget(&t.me, "Other owned budget", "individual").await;
		let stranger = t.stranger("other").await;
		let bytes = scanned_pdf();
		let upload = t.stage(t.personal, true, &bytes, "application/pdf", "Scan.pdf").await;
		let rid = upload["receiptId"].clone();
		let begin = json!({"entityId":t.personal,"fileName":"Scan.pdf","mimeType":"application/pdf","sizeBytes":bytes.len()});
		t.refused(None, "receipt/beginInboxUpload", begin.clone(), ANONYMOUS).await;
		t.refused(Some(&stranger), "receipt/beginInboxUpload", begin, DENIED).await;
		t.refused(Some(&stranger), "receipt/keepInInbox", json!({"entityId":t.personal,"receiptId":rid}), DENIED)
			.await;
		t.refused(Some(&t.me), "receipt/keepInInbox", json!({"entityId":other,"receiptId":rid}), GONE)
			.await;
		// A business budget keeps documents too.
		let business = t
			.ok(&t.me, "receipt/beginInboxUpload", json!({"entityId":t.book,"fileName":"Scan.pdf","mimeType":"application/pdf","sizeBytes":bytes.len()}))
			.await;
		t.ok(&t.me, "receipt/discardInboxUpload", json!({"entityId":t.book,"receiptId":business["receiptId"]}))
			.await;
		t.refused(Some(&t.me), "receipt/listInbox", json!({"entityId":Uuid::nil()}), GONE).await;

		t.ok(&t.me, "receipt/keepInInbox", json!({"entityId":t.personal,"receiptId":rid})).await;
		t.refused(Some(&stranger), "receipt/getInboxDownload", json!({"entityId":t.personal,"receiptId":rid}), DENIED)
			.await;
		t.refused(Some(&t.me), "receipt/getInboxDownload", json!({"entityId":other,"receiptId":rid}), GONE)
			.await;
		assert_eq!(t.ok(&t.me, "receipt/listInbox", json!({"entityId":other})).await, json!([]));
		t.refused(Some(&t.me), "receipt/listInbox", json!({"entityId":other,"beforeReceiptId":rid}), GONE)
			.await;
	});
}

#[test]
fn archived_budgets_reopen_a_kept_compact_photo_exactly() {
	run(|| async {
		let t = T::new().await;
		let bytes = retriable_photo();
		let upload = t.stage(t.personal, true, &bytes, "image/jpeg", "Saved photo.jpg").await;
		let kept = t
			.ok(&t.me, "receipt/keepInInbox", json!({"entityId":t.personal,"receiptId":upload["receiptId"]}))
			.await;
		// The earlier server kept a WebP; this one keeps a compact JPEG.
		assert_eq!(kept["mimeType"], "image/jpeg");
		assert_eq!(kept["optimized"], true);
		let stored = t.row(&kept["id"]).await.unwrap();
		t.ok(&t.me, "entity/archive", json!({"entityId":t.personal})).await;

		let listed = t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await;
		assert_eq!(listed, json!([kept]));
		let url = t
			.ok(&t.me, "receipt/getInboxDownload", json!({"entityId":t.personal,"receiptId":kept["id"]}))
			.await;
		let download = t.binary(url.as_str().unwrap(), None).await;
		assert_eq!(download.status, StatusCode::OK);
		assert_eq!(download.bytes.len() as i64, kept["sizeBytes"].as_i64().unwrap());
		assert_eq!(Some(sha256(&download.bytes)), stored.digest);
		assert_eq!(download.content_type.as_deref(), Some("image/jpeg"));
		assert_eq!(download.content_disposition, None);
		assert!(image::load_from_memory_with_format(&download.bytes, image::ImageFormat::Jpeg).is_ok());
		assert!(t.exists(stored.storage_path.as_deref().unwrap()).await);
	});
}

#[test]
fn archived_budgets_let_their_owner_reopen_kept_receipts() {
	run(|| async {
		let t = T::new().await;
		let bytes = scanned_pdf();
		let saved = t.stage(t.personal, true, &bytes, "application/pdf", "Saved.pdf").await["receiptId"].clone();
		let pending = t.stage(t.personal, true, &bytes, "application/pdf", "Staged.pdf").await["receiptId"].clone();
		t.ok(&t.me, "receipt/keepInInbox", json!({"entityId":t.personal,"receiptId":saved})).await;
		t.ok(&t.me, "entity/archive", json!({"entityId":t.personal})).await;

		let receipts = t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await;
		assert_eq!(receipts.as_array().unwrap().len(), 1);
		assert_eq!(receipts[0]["id"], saved);
		let url = t
			.ok(&t.me, "receipt/getInboxDownload", json!({"entityId":t.personal,"receiptId":saved}))
			.await;
		let original = t.binary(url.as_str().unwrap(), None).await;
		assert_eq!(original.status, StatusCode::OK);
		assert_eq!(original.bytes, bytes);

		t.refused(
			Some(&t.me),
			"receipt/beginInboxUpload",
			json!({"entityId":t.personal,"fileName":"New.pdf","mimeType":"application/pdf","sizeBytes":bytes.len()}),
			BAD,
		)
		.await;
		let at = json!({"entityId":t.personal,"receiptId":pending});
		t.refused(Some(&t.me), "receipt/keepInInbox", at.clone(), BAD).await;
		t.refused(Some(&t.me), "receipt/discardInboxUpload", at.clone(), BAD).await;
		t.refused(Some(&t.me), "receipt/getInboxDownload", at, GONE).await;
	});
}

#[test]
fn cancels_a_temporary_upload_and_rejects_invalid_media_and_byte_counts() {
	run(|| async {
		let t = T::new().await;
		let bytes = scanned_pdf();
		let kept = t.stage(t.personal, true, &bytes, "application/pdf", "Kept.pdf").await;
		t.ok(&t.me, "receipt/keepInInbox", json!({"entityId":t.personal,"receiptId":kept["receiptId"]}))
			.await;
		let cancelled = t.stage(t.personal, true, &bytes, "application/pdf", "Cancelled.pdf").await;
		let invalid = t.stage(t.personal, true, &bytes, "image/jpeg", "Mismatch.jpg").await;
		let wrong_size = t
			.ok(&t.me, "receipt/beginInboxUpload", json!({"entityId":t.personal,"fileName":"Wrong size.pdf","mimeType":"application/pdf","sizeBytes":bytes.len() + 1}))
			.await;
		let rejected = t.binary(&upload_url(&wrong_size), Some(&bytes)).await;
		assert_eq!(rejected.status, StatusCode::BAD_REQUEST);
		let keep = |u: &Value| json!({"entityId":t.personal,"receiptId":u["receiptId"]});
		t.refused(Some(&t.me), "receipt/keepInInbox", keep(&wrong_size), BAD).await;
		// The keep boundary also checks the stored length independently of
		// the upload route.
		let tx = t.db().begin().await.unwrap();
		storage::put(&tx, &url_path(&upload_url(&wrong_size)), "application/pdf", &bytes)
			.await
			.unwrap();
		tx.commit().await.unwrap();

		t.ok(&t.me, "receipt/discardInboxUpload", keep(&cancelled)).await;
		for upload in [&cancelled, &invalid, &wrong_size] {
			t.refused(Some(&t.me), "receipt/keepInInbox", keep(upload), BAD).await;
		}

		for (name, size) in [
			("../Scan.pdf", bytes.len()),
			("Scan.pdf", 0),
			("Scan.pdf", 12 * 1024 * 1024 + 1),
		] {
			t.refused(
				Some(&t.me),
				"receipt/beginInboxUpload",
				json!({"entityId":t.personal,"fileName":name,"mimeType":"application/pdf","sizeBytes":size}),
				BAD,
			)
			.await;
		}

		let early = Utc::now() - Duration::hours(3);
		for upload in [&cancelled, &invalid] {
			// Saving a row keeps its creation time, so this moves it back by
			// hand, as the earlier test did.
			t.db()
				.execute(openbudget_db::Statement {
					sql: "UPDATE receipt_attachment SET created_at = $1, expires_at = $1 WHERE id = $2".into(),
					args: vec![
						openbudget_db::Value::Timestamp(early),
						openbudget_db::Value::Uuid(upload["receiptId"].as_str().unwrap().parse().unwrap()),
					],
				})
				.await
				.unwrap();
		}
		t.ok(&t.me, "receipt/beginInboxUpload", json!({"entityId":t.personal,"fileName":"Next.pdf","mimeType":"application/pdf","sizeBytes":bytes.len()}))
			.await;
		for upload in [&cancelled, &invalid] {
			assert!(t.row(&upload["receiptId"]).await.is_none());
			assert!(!t.exists(&url_path(&upload_url(upload))).await);
		}
		let inbox = t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await;
		let ids: Vec<_> = inbox.as_array().unwrap().iter().map(|r| r["id"].clone()).collect();
		assert_eq!(ids, [kept["receiptId"].clone()]);
		let url = t.ok(&t.me, "receipt/getInboxDownload", keep(&kept)).await;
		assert_eq!(t.binary(url.as_str().unwrap(), None).await.bytes, bytes);
	});
}

#[test]
fn pages_saved_originals_and_excludes_journal_orphans() {
	run(|| async {
		let t = T::new().await;
		let kept_at = day(2026, 12, 4);
		let row = |inbox: bool, name: &str| NewReceiptAttachment {
			entity_id: t.personal,
			journal_id: None,
			file_name: name.into(),
			mime_type: "application/pdf".into(),
			size_bytes: 100,
			expires_at: None,
			inbox_upload: inbox,
			inbox_kept_at: inbox.then_some(kept_at),
			digest: Some("synthetic".into()),
			storage_path: None,
			optimized: false,
			original_size_bytes: None,
			review: None,
			title: None,
			page_count: None,
			read_date: None,
			read: false,
		};
		let mut rows = Vec::new();
		for _ in 0..51 {
			rows.push(row(true, "Kept.pdf").insert(t.db()).await.unwrap().id.to_string());
		}
		let orphan = row(false, "Orphan.pdf").insert(t.db()).await.unwrap().id;
		let at = json!({"entityId":t.personal,"receiptId":orphan});
		t.refused(Some(&t.me), "receipt/keepInInbox", at.clone(), GONE).await;
		t.refused(Some(&t.me), "receipt/getInboxDownload", at, GONE).await;
		let page = t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await;
		let page = page.as_array().unwrap();
		assert_eq!(page.len(), 50);
		let next = t
			.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal,"beforeReceiptId":page.last().unwrap()["id"]}))
			.await;
		assert_eq!(next.as_array().unwrap().len(), 1);
		let mut seen: Vec<String> = page
			.iter()
			.chain(next.as_array().unwrap())
			.map(|r| str_id(&r["id"]))
			.collect();
		seen.sort();
		rows.sort();
		assert_eq!(seen, rows);
	});
}

#[test]
fn keeps_a_5_to_8_mb_phone_photo_as_one_compact_photo() {
	run(|| async {
		let tools = ocr::installed("keeps_a_5_to_8_mb_phone_photo_as_one_compact_photo");
		let t = T::new().await;
		let bytes = match &tools {
			Some(tools) => large_phone_photo_of(&printed_receipt(tools)),
			None => large_phone_photo(),
		};
		assert!((5 * 1024 * 1024..=8 * 1024 * 1024).contains(&bytes.len()), "{}", bytes.len());
		let upload = t.stage(t.personal, true, &bytes, "image/jpeg", "Camera photo.jpg").await;
		let source = url_path(&upload_url(&upload));
		let at = json!({"entityId":t.personal,"receiptId":upload["receiptId"]});
		let kept = t.ok(&t.me, "receipt/keepInInbox", at.clone()).await;
		assert_eq!(kept["optimized"], true);
		assert_eq!(kept["originalSizeBytes"], bytes.len());
		assert!(kept["sizeBytes"].as_u64().unwrap() < bytes.len() as u64 / 2);
		// The earlier server renamed it `.webp`; the compact copy is a JPEG.
		assert_eq!(kept["fileName"], "Camera photo.jpg");
		assert_eq!(kept["mimeType"], "image/jpeg");

		let url = t.ok(&t.me, "receipt/getInboxDownload", at.clone()).await;
		let url = url.as_str().unwrap();
		assert_ne!(url_path(url), source);
		let download = t.binary(url, None).await;
		assert_eq!(download.status, StatusCode::OK);
		assert_eq!(download.bytes.len() as u64, kept["sizeBytes"].as_u64().unwrap());
		// The response carries the compact photo's own type and is not an
		// attachment, so a viewer renders it.
		assert_eq!(download.content_type.as_deref(), Some("image/jpeg"));
		assert_eq!(download.content_disposition, None);
		let decoded = image::load_from_memory_with_format(&download.bytes, image::ImageFormat::Jpeg).unwrap();
		assert!(decoded.width() <= media::DURABLE_SIDE);
		assert!(decoded.height() <= media::DURABLE_SIDE);
		assert!(u64::from(decoded.width()) * u64::from(decoded.height()) <= media::DURABLE_PIXELS);
		// The earlier server read 2400 GBP back from this copy.
		if tools.is_some() {
			let read = extract::extract_receipt(download.bytes.clone(), "image/jpeg", "GBP").await.unwrap();
			assert_eq!(read.total_minor, Some(2400), "{}", read.raw_text);
		}

		let stored = t.row(&kept["id"]).await.unwrap();
		assert!(stored.optimized);
		assert_eq!(stored.original_size_bytes, Some(bytes.len() as i64));
		let path = stored.storage_path.clone().unwrap();
		assert_ne!(path, source);
		assert_eq!(stored.digest, Some(sha256(&download.bytes)));
		assert!(!t.exists(&source).await);
		assert!(t.exists(&path).await);

		// A repeated keep returns the same row and recreates neither the
		// superseded upload nor a second durable copy.
		let replay = t.ok(&t.me, "receipt/keepInInbox", at).await;
		assert_eq!(replay, kept);
		assert!(!t.exists(&source).await);
		assert_eq!(t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await, json!([kept]));
	});
}

#[test]
fn turns_a_large_png_photo_into_the_same_compact_photo() {
	run(|| async {
		let t = T::new().await;
		let bytes = large_png_photo();
		assert!(bytes.len() > 4 * 1024 * 1024, "{}", bytes.len());
		let upload = t.stage(t.personal, true, &bytes, "image/png", "Photo.png").await;
		let at = json!({"entityId":t.personal,"receiptId":upload["receiptId"]});
		let kept = t.ok(&t.me, "receipt/keepInInbox", at.clone()).await;
		assert_eq!(kept["optimized"], true);
		assert_eq!(kept["originalSizeBytes"], bytes.len());
		assert_eq!(kept["mimeType"], "image/jpeg");
		assert_eq!(kept["fileName"], "Photo.jpg");
		assert!(kept["sizeBytes"].as_u64().unwrap() < bytes.len() as u64 / 2);
		let url = t.ok(&t.me, "receipt/getInboxDownload", at).await;
		let download = t.binary(url.as_str().unwrap(), None).await;
		assert!(image::load_from_memory_with_format(&download.bytes, image::ImageFormat::Jpeg).is_ok());
	});
}

/// The earlier server wrote the compact object, then committed the row, then
/// removed the upload, and could leave the compact object behind on a
/// rollback. Here all three are one transaction, so an interruption after
/// the durable write leaves nothing behind at all.
#[test]
fn a_rollback_after_the_durable_write_leaves_the_upload_retriable() {
	run(|| async {
		let t = T::new().await;
		let bytes = retriable_photo();
		assert!(bytes.len() > 2 * 1024 * 1024);
		let upload = t.stage(t.personal, true, &bytes, "image/jpeg", "Retry.jpg").await;
		let source = url_path(&upload_url(&upload));
		let compact = format!("{source}.jpg");
		let staged = t.row(&upload["receiptId"]).await.unwrap();
		let at = json!({"entityId":t.personal,"receiptId":upload["receiptId"]});

		faults::arm("afterDurableWrite");
		let failed = t.call(Some(&t.me), "receipt/keepInInbox", at.clone()).await.unwrap_err();
		assert_eq!(failed.status, StatusCode::INTERNAL_SERVER_ERROR);
		assert_eq!(faults::hits(), ["afterDurableWrite"]);
		assert!(t.exists(&source).await);
		assert!(!t.exists(&compact).await);
		let unchanged = t.row(&upload["receiptId"]).await.unwrap();
		assert_eq!(unchanged.expires_at, staged.expires_at);
		assert_eq!(unchanged.storage_path, None);
		assert!(!unchanged.optimized);
		assert_eq!(unchanged.size_bytes, bytes.len() as i64);
		assert_eq!(unchanged.mime_type, "image/jpeg");

		let kept = t.ok(&t.me, "receipt/keepInInbox", at.clone()).await;
		assert_eq!(kept["mimeType"], "image/jpeg");
		assert_eq!(kept["optimized"], true);
		let stored = t.row(&kept["id"]).await.unwrap();
		assert_eq!(stored.storage_path.as_deref(), Some(compact.as_str()));
		assert!(!t.exists(&source).await);
		assert!(t.exists(&compact).await);
		assert!(!t.exists(&format!("{source}.webp")).await);

		let url = t.ok(&t.me, "receipt/getInboxDownload", at).await;
		let download = t.binary(url.as_str().unwrap(), None).await;
		assert_eq!(download.bytes.len() as u64, kept["sizeBytes"].as_u64().unwrap());
		assert!(image::load_from_memory_with_format(&download.bytes, image::ImageFormat::Jpeg).is_ok());
		assert_eq!(stored.digest, Some(sha256(&download.bytes)));
	});
}

/// The earlier server could stop after committing the row and before
/// removing the upload, and finished the cleanup on the next keep. Here the
/// removal is inside the same transaction: a stop at that point commits
/// nothing, and the next keep does all of it.
#[test]
fn a_stop_before_the_source_delete_commits_nothing_and_the_next_keep_finishes() {
	run(|| async {
		let t = T::new().await;
		let bytes = retriable_photo();
		let upload = t.stage(t.personal, true, &bytes, "image/jpeg", "Stopped.jpg").await;
		let source = url_path(&upload_url(&upload));
		let compact = format!("{source}.jpg");
		let at = json!({"entityId":t.personal,"receiptId":upload["receiptId"]});

		faults::arm("beforeSourceDelete");
		let failed = t.call(Some(&t.me), "receipt/keepInInbox", at.clone()).await.unwrap_err();
		assert_eq!(failed.status, StatusCode::INTERNAL_SERVER_ERROR);
		assert_eq!(faults::hits(), ["beforeSourceDelete"]);
		let uncommitted = t.row(&upload["receiptId"]).await.unwrap();
		assert_eq!(uncommitted.inbox_kept_at, None);
		assert!(!uncommitted.optimized);
		assert_eq!(uncommitted.storage_path, None);
		assert!(t.exists(&source).await);
		assert!(!t.exists(&compact).await);

		let kept = t.ok(&t.me, "receipt/keepInInbox", at.clone()).await;
		assert_eq!(kept["id"], upload["receiptId"]);
		assert_eq!(kept["mimeType"], "image/jpeg");
		assert!(!t.exists(&source).await);
		assert!(t.exists(&compact).await);
		let replay = t.ok(&t.me, "receipt/keepInInbox", at.clone()).await;
		assert_eq!(replay, kept);

		let url = t.ok(&t.me, "receipt/getInboxDownload", at).await;
		let download = t.binary(url.as_str().unwrap(), None).await;
		assert_eq!(download.status, StatusCode::OK);
		assert_eq!(download.content_type.as_deref(), Some("image/jpeg"));
		assert_eq!(download.content_disposition, None);
		assert_eq!(download.bytes.len() as u64, kept["sizeBytes"].as_u64().unwrap());
		assert!(image::load_from_memory_with_format(&download.bytes, image::ImageFormat::Jpeg).is_ok());
	});
}

#[test]
fn keeps_a_large_pdf_source_byte_for_byte() {
	run(|| async {
		let t = T::new().await;
		let bytes = scanned_pdf_of(&large_phone_photo(), 3024, 4032);
		assert!(bytes.len() > 4 * 1024 * 1024);
		let upload = t.stage(t.personal, true, &bytes, "application/pdf", "Lease.pdf").await;
		let at = json!({"entityId":t.personal,"receiptId":upload["receiptId"]});
		let kept = t.ok(&t.me, "receipt/keepInInbox", at.clone()).await;
		assert_eq!(kept["optimized"], false);
		assert_eq!(kept["originalSizeBytes"], Value::Null);
		assert_eq!(kept["sizeBytes"], bytes.len());
		assert_eq!(kept["mimeType"], "application/pdf");
		let url = t.ok(&t.me, "receipt/getInboxDownload", at).await;
		assert_eq!(t.binary(url.as_str().unwrap(), None).await.bytes, bytes);
	});
}

/// Not in the earlier suite: a stage is uploaded once, and a capability
/// for one stage cannot write another's object.
#[test]
fn an_upload_is_accepted_once_and_only_for_its_own_stage() {
	run(|| async {
		let t = T::new().await;
		let bytes = scanned_pdf();
		let first = t.stage(t.personal, true, &bytes, "application/pdf", "One.pdf").await;
		let again = t.binary(&upload_url(&first), Some(&bytes)).await;
		assert_eq!(again.status, StatusCode::CONFLICT);
		let second = t
			.ok(&t.me, "receipt/beginInboxUpload", json!({"entityId":t.personal,"fileName":"Two.pdf","mimeType":"application/pdf","sizeBytes":bytes.len()}))
			.await;
		let url = upload_url(&first).replace(
			&url_path(&upload_url(&first)).replace('/', "%2F"),
			&url_path(&upload_url(&second)).replace('/', "%2F"),
		);
		assert_eq!(t.binary(&url, Some(&bytes)).await.status, StatusCode::FORBIDDEN);
		assert!(!t.exists(&url_path(&upload_url(&second))).await);
	});
}

/// Not in the earlier suite: the pending quota and the per-journal cap.
#[test]
fn eight_pending_stages_and_twenty_five_receipts_per_journal_are_the_limits() {
	run(|| async {
		let t = T::new().await;
		let bytes = scanned_pdf();
		let begin = json!({"entityId":t.personal,"fileName":"Scan.pdf","mimeType":"application/pdf","sizeBytes":bytes.len()});
		for _ in 0..8 {
			t.ok(&t.me, "receipt/beginInboxUpload", begin.clone()).await;
		}
		let full = t.refused(Some(&t.me), "receipt/beginInboxUpload", begin, BAD).await;
		assert_eq!(full.message, "Finish or discard a pending receipt before choosing another.");

		let posted = t.post(2400).await;
		let journal: Id<Journal> = id(&posted, "id").unwrap();
		for n in 0..25 {
			NewReceiptAttachment {
				entity_id: t.book,
				journal_id: Some(journal),
				file_name: format!("{n}.pdf"),
				mime_type: "application/pdf".into(),
				size_bytes: 100,
				expires_at: None,
				inbox_upload: false,
				inbox_kept_at: None,
				digest: Some("synthetic".into()),
				storage_path: None,
				optimized: false,
				original_size_bytes: None,
				review: None,
				title: None,
				page_count: None,
				read_date: None,
				read: false,
			}
			.insert(t.db())
			.await
			.unwrap();
		}
		let stage = t.stage(t.book, false, &bytes, "application/pdf", "One more.pdf").await;
		let refused = t
			.refused(
				Some(&t.me),
				"receipt/attach",
				json!({"entityId":t.book,"receiptId":stage["receiptId"],"journalId":posted["id"]}),
				BAD,
			)
			.await;
		assert_eq!(refused.message, "This journal has reached its receipt limit.");
		let listed = t
			.ok(&t.me, "receipt/listForJournal", json!({"entityId":t.book,"journalId":posted["id"]}))
			.await;
		assert_eq!(listed.as_array().unwrap().len(), 25);
	});
}
