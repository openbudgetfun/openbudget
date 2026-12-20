//! Two owners: every receipt and document method, called by owner A with
//! owner B's budget or with B's ids inside A's own budget, is refused, says
//! nothing about B's rows, and leaves them exactly as they were.

use super::*;

/// Owner B's rows, as the ids a client would see.
struct Theirs {
	who: Who,
	book: Id<Entity>,
	personal: Id<Entity>,
	journal: String,
	attached: String,
	pending_book: String,
	pending_inbox: String,
	pending_inbox_upload: Value,
	kept: String,
	link: String,
	transaction: String,
	account: String,
}

/// What A must never learn or change: B's ids, names and rows.
async fn snapshot(t: &T, b: &Theirs) -> String {
	let mut out = String::new();
	for eid in [b.book, b.personal] {
		let rows = ReceiptAttachment::query()
			.filter(|r| r.entity_id.eq(eid))
			.order_by(|r| r.id.asc())
			.all(t.db())
			.await
			.unwrap();
		for r in rows {
			out += &format!(
				"{} {} {:?} {:?} {:?} {:?} {:?} {} {} {:?} {:?}\n",
				r.id,
				r.file_name,
				r.title,
				r.journal_id,
				r.expires_at,
				r.inbox_kept_at,
				r.storage_path,
				r.size_bytes,
				r.read,
				r.digest,
				r.review.as_ref().map(|j| j.0.to_string()),
			);
			for path in storage::every_path(&r) {
				if let Some(blob) = storage::blob(t.db(), &path).await.unwrap() {
					out += &format!("  {path} {}\n", blob.sha256);
				}
			}
		}
		let links = DocumentLink::query()
			.filter(|l| l.entity_id.eq(eid))
			.order_by(|l| l.id.asc())
			.all(t.db())
			.await
			.unwrap();
		for l in links {
			out += &format!("{} {} {:?} {:?} {}\n", l.id, l.document_id, l.transaction_id, l.account_id, l.suggested);
		}
		let journals = Journal::query().filter(|j| j.entity_id.eq(eid)).count(t.db()).await.unwrap();
		out += &format!("journals {journals}\n");
	}
	out
}

async fn theirs(t: &T) -> Theirs {
	let who = t.stranger("bob").await;
	let book = t.budget(&who, "Bob's book", "company").await;
	let personal = t.budget(&who, "Bob's personal budget", "individual").await;
	let (expense, checking) = t.chart(&who, book).await;
	let (expense, checking) = (json!(expense), json!(checking));
	let line = |a: &Value, debit: i64, credit: i64| json!({"ledgerAccountId":a,"currencyCode":"GBP","debitMinor":debit,"creditMinor":credit,"baseDebitMinor":debit,"baseCreditMinor":credit,"fxRate":"1","fxRateSource":"identity"});
	let lines = json!([line(&expense, 1800, 0), line(&checking, 0, 1800)]);
	let journal = t
		.ok(&who, "ledger/saveDraftJournal", json!({"entityId":book,"date":DATE,"source":"manual","lines":lines}))
		.await;

	let upload = |entity: Id<Entity>, inbox: bool, name: &'static str| {
		let who = who.clone();
		async move {
			let bytes = scanned_pdf();
			let method = if inbox { "beginInboxUpload" } else { "beginUpload" };
			let begun = t
				.ok(&who, &format!("receipt/{method}"), json!({"entityId":entity,"fileName":name,"mimeType":"application/pdf","sizeBytes":bytes.len()}))
				.await;
			assert_eq!(t.binary(&upload_url(&begun), Some(&bytes)).await.status, StatusCode::OK);
			begun
		}
	};
	let attached = upload(book, false, "Bob attached.pdf").await;
	t.ok(&who, "receipt/attach", json!({"entityId":book,"receiptId":attached["receiptId"],"journalId":journal["id"]}))
		.await;
	let pending_book = upload(book, false, "Bob pending.pdf").await;
	let pending_inbox_upload = upload(personal, true, "Bob staged.pdf").await;
	let kept = upload(personal, true, "Bob kept.pdf").await;
	t.ok(&who, "receipt/keepInInbox", json!({"entityId":personal,"receiptId":kept["receiptId"],"title":"Bob's private bill"}))
		.await;
	let account = t.account(personal, "Bob's card", "GBP").await;
	let transaction = t.spend(&account, 1800, day(2026, 11, 28), "Bob's shop", Some("Bob's payee")).await;
	let link = t
		.ok(&who, "document/link", json!({"entityId":personal,"documentId":kept["receiptId"],"transactionId":transaction.id}))
		.await;
	t.ok(&who, "document/link", json!({"entityId":personal,"documentId":kept["receiptId"],"accountId":account.id}))
		.await;
	Theirs {
		who,
		book,
		personal,
		journal: str_id(&journal["id"]),
		attached: str_id(&attached["receiptId"]),
		pending_book: str_id(&pending_book["receiptId"]),
		pending_inbox: str_id(&pending_inbox_upload["receiptId"]),
		pending_inbox_upload,
		kept: str_id(&kept["receiptId"]),
		link: str_id(&link["id"]),
		transaction: transaction.id.to_string(),
		account: account.id.to_string(),
	}
}

/// Asserts a refusal carries nothing of B's.
fn says_nothing(refused: &Refused, b: &Theirs, call: &str) {
	let secrets = [
		b.book.to_string(),
		b.personal.to_string(),
		b.journal.clone(),
		b.attached.clone(),
		b.pending_book.clone(),
		b.pending_inbox.clone(),
		b.kept.clone(),
		b.link.clone(),
		b.transaction.clone(),
		b.account.clone(),
		"Bob".into(),
	];
	for secret in secrets {
		assert!(!refused.message.contains(&secret), "{call} told A {secret}: {}", refused.message);
	}
}

#[test]
fn owner_a_cannot_use_owner_bs_budget_or_ids_with_any_method() {
	run(|| async {
		let t = T::new().await;
		let b = theirs(&t).await;
		let before = snapshot(&t, &b).await;

		// A's own rows, to aim at B's.
		let posted = t.post(2400).await;
		let mine_book = t.stage(t.book, false, &scanned_pdf(), "application/pdf", "Mine.pdf").await;
		let mine_kept = t.stage(t.personal, true, &scanned_pdf(), "application/pdf", "Kept.pdf").await;
		t.ok(&t.me, "receipt/keepInInbox", json!({"entityId":t.personal,"receiptId":mine_kept["receiptId"]}))
			.await;
		let my_card = t.account(t.personal, "My card", "GBP").await;
		let mine_doc = mine_kept["receiptId"].clone();

		let pdf_len = scanned_pdf().len();
		let save = |eid: Value, rid: &str| json!({"entityId":eid,"receiptId":rid,"date":DATE,"lines":t.lines(2400),"review":{"currencyCode":"GBP","totalMinor":2400}});
		// Every method against B's budget: refused before anything is read.
		let foreign: Vec<(&str, Value)> = vec![
			("receipt/beginUpload", json!({"entityId":b.book,"fileName":"x.pdf","mimeType":"application/pdf","sizeBytes":pdf_len})),
			("receipt/beginInboxUpload", json!({"entityId":b.personal,"fileName":"x.pdf","mimeType":"application/pdf","sizeBytes":pdf_len})),
			("receipt/keepInInbox", json!({"entityId":b.personal,"receiptId":b.pending_inbox})),
			("receipt/listInbox", json!({"entityId":b.personal})),
			("receipt/getInboxDownload", json!({"entityId":b.personal,"receiptId":b.kept})),
			("receipt/discardInboxUpload", json!({"entityId":b.personal,"receiptId":b.pending_inbox})),
			("receipt/discard", json!({"entityId":b.book,"receiptId":b.pending_book})),
			("receipt/extract", json!({"entityId":b.book,"receiptId":b.pending_book})),
			("receipt/saveDraft", save(json!(b.book), &b.pending_book)),
			("receipt/attach", json!({"entityId":b.book,"receiptId":b.pending_book,"journalId":b.journal})),
			("receipt/listForJournal", json!({"entityId":b.book,"journalId":b.journal})),
			("receipt/getDownload", json!({"entityId":b.book,"receiptId":b.attached})),
			("document/rename", json!({"entityId":b.personal,"documentId":b.kept,"title":"Mine now"})),
			("document/delete", json!({"entityId":b.personal,"documentId":b.kept})),
			("document/link", json!({"entityId":b.personal,"documentId":b.kept,"accountId":b.account})),
			("document/unlink", json!({"entityId":b.personal,"linkId":b.link})),
			("document/listLinks", json!({"entityId":b.personal,"documentId":b.kept})),
			("document/listForTransaction", json!({"entityId":b.personal,"transactionId":b.transaction})),
			("document/listForAccount", json!({"entityId":b.personal,"accountId":b.account})),
			("document/suggest", json!({"entityId":b.personal,"documentId":b.kept})),
		];
		for (call, args) in foreign {
			let refused = t.refused(Some(&t.me), call, args, DENIED).await;
			says_nothing(&refused, &b, call);
		}

		// B's ids inside A's own budget: missing, exactly like a missing row.
		let inside: Vec<(&str, Value)> = vec![
			("receipt/keepInInbox", json!({"entityId":t.personal,"receiptId":b.pending_inbox})),
			("receipt/listInbox", json!({"entityId":t.personal,"beforeReceiptId":b.kept})),
			("receipt/getInboxDownload", json!({"entityId":t.personal,"receiptId":b.kept})),
			("receipt/discardInboxUpload", json!({"entityId":t.personal,"receiptId":b.pending_inbox})),
			("receipt/discard", json!({"entityId":t.book,"receiptId":b.pending_book})),
			("receipt/extract", json!({"entityId":t.book,"receiptId":b.pending_book})),
			("receipt/saveDraft", save(json!(t.book), &b.pending_book)),
			("receipt/attach", json!({"entityId":t.book,"receiptId":b.pending_book,"journalId":posted["id"]})),
			("receipt/attach", json!({"entityId":t.book,"receiptId":mine_book["receiptId"],"journalId":b.journal})),
			("receipt/listForJournal", json!({"entityId":t.book,"journalId":b.journal})),
			("receipt/getDownload", json!({"entityId":t.book,"receiptId":b.attached})),
			("document/rename", json!({"entityId":t.personal,"documentId":b.kept,"title":"Mine now"})),
			("document/delete", json!({"entityId":t.personal,"documentId":b.kept})),
			("document/link", json!({"entityId":t.personal,"documentId":b.kept,"accountId":my_card.id})),
			("document/link", json!({"entityId":t.personal,"documentId":mine_doc,"transactionId":b.transaction})),
			("document/link", json!({"entityId":t.personal,"documentId":mine_doc,"accountId":b.account})),
			("document/unlink", json!({"entityId":t.personal,"linkId":b.link})),
			("document/listLinks", json!({"entityId":t.personal,"documentId":b.kept})),
			("document/listForTransaction", json!({"entityId":t.personal,"transactionId":b.transaction})),
			("document/listForAccount", json!({"entityId":t.personal,"accountId":b.account})),
			("document/suggest", json!({"entityId":t.personal,"documentId":b.kept})),
		];
		for (call, args) in inside {
			let refused = t.refused(Some(&t.me), call, args, GONE).await;
			says_nothing(&refused, &b, call);
		}

		// A's own upload capability, pointed at B's stage, writes nothing.
		let my_stage = t
			.ok(&t.me, "receipt/beginInboxUpload", json!({"entityId":t.personal,"fileName":"x.pdf","mimeType":"application/pdf","sizeBytes":pdf_len}))
			.await;
		let mine = upload_url(&my_stage);
		let aimed = mine.replace(
			&url_path(&mine).replace('/', "%2F"),
			&url_path(&upload_url(&b.pending_inbox_upload)).replace('/', "%2F"),
		);
		assert_eq!(t.binary(&aimed, Some(&scanned_pdf())).await.status, StatusCode::FORBIDDEN);
		// The lists A sees hold only A's rows.
		let inbox = t.ok(&t.me, "receipt/listInbox", json!({"entityId":t.personal})).await;
		assert!(!inbox.to_string().contains("Bob"));

		assert_eq!(snapshot(&t, &b).await, before);
		// B still sees and reaches all of it.
		let theirs = t.ok(&b.who, "receipt/listInbox", json!({"entityId":b.personal})).await;
		assert_eq!(theirs[0]["linkCount"], 2);
		assert_eq!(theirs[0]["title"], "Bob's private bill");
	});
}

/// A member's role decides what they may do: a viewer lists and opens kept
/// documents but changes nothing; the books role is needed for the books.
#[test]
fn a_viewer_reads_documents_and_an_editor_cannot_touch_the_books() {
	run(|| async {
		let t = T::new().await;
		let viewer = t.stranger("viewer").await;
		let editor = t.stranger("editor").await;
		for (who, role) in [(&viewer, "viewer"), (&editor, "editor")] {
			for entity in [t.personal, t.book] {
				openbudget_db::NewEntityMember {
					entity_id: entity,
					user_id: who.user,
					role: role.into(),
					invited_by_id: None,
				}
				.insert(t.db())
				.await
				.unwrap();
			}
		}
		let kept = t.stage(t.personal, true, &scanned_pdf(), "application/pdf", "Kept.pdf").await;
		let at = json!({"entityId":t.personal,"receiptId":kept["receiptId"]});
		t.ok(&t.me, "receipt/keepInInbox", at.clone()).await;

		t.ok(&viewer, "receipt/listInbox", json!({"entityId":t.personal})).await;
		t.ok(&viewer, "receipt/getInboxDownload", at.clone()).await;
		let begin = json!({"entityId":t.personal,"fileName":"x.pdf","mimeType":"application/pdf","sizeBytes":100});
		t.refused(Some(&viewer), "receipt/beginInboxUpload", begin.clone(), DENIED).await;
		for method in ["rename", "delete", "listLinks", "suggest"] {
			t.refused(
				Some(&viewer),
				&format!("document/{method}"),
				json!({"entityId":t.personal,"documentId":kept["receiptId"],"title":"x"}),
				DENIED,
			)
			.await;
		}

		t.ok(&editor, "receipt/beginInboxUpload", begin).await;
		t.refused(
			Some(&editor),
			"receipt/beginUpload",
			json!({"entityId":t.book,"fileName":"x.pdf","mimeType":"application/pdf","sizeBytes":100}),
			DENIED,
		)
		.await;
	});
}
