use super::*;
use crate::mail::InvoiceMail;
use crate::mail::Outbox;
use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;

pub(super) fn profile() -> Value {
	json!({"tradingName":"Acme Studio","legalName":"Acme Studio Ltd","address":"1 High Street\nLeeds LS1 1AA","email":"hello@acme.example","taxRegistered":true,"taxNumber":"GB123456789","companyNumber":"01234567","paymentDetails":"Sort code 00-00-00","footer":"Thank you","accentColor":"#7C3AED","paymentTermsDays":30,"defaultTaxRateBasisPoints":2000,"taxRounding":"perLine","numberPrefix":"INV-","numberWidth":4,"nextNumber":1,"remindersEnabled":true})
}
pub(super) fn customer() -> Value {
	json!({"name":"Customer Co","email":"accounts@customer.example","addressLines":"2 Low Road","city":"York","postalCode":"YO1 1AA","countryCode":"gb"})
}
fn draft(c: &Value) -> Value {
	json!({"contactId":c["id"],"issueDate":"2096-12-01","lines":[{"description":"Design work","quantityThousandths":1000,"unitPriceMinor":120000,"taxRateBasisPoints":2000}]})
}
async fn setup() -> (F, Arc<Outbox>, Value) {
	let mut f = F::new().await;
	let out = Arc::new(Outbox::default());
	f.state.mail =
		Some(InvoiceMail::new("synthetic-books-mail-secret-12345", out.clone()).unwrap());
	f.ok("saveProfile", json!({"input":profile()})).await;
	let c = f.ok("saveContact", json!({"input":customer()})).await;
	(f, out, c)
}
async fn save(f: &F, v: Value) -> Value {
	f.ok("saveDraft", json!({"input":v})).await
}
pub(super) async fn new_id(f: &F, c: &Value) -> Value {
	save(f, draft(c)).await["invoice"]["id"].clone()
}
async fn get(f: &F, url: &str) -> Response {
	crate::api::router::<()>(f.state.clone())
		.oneshot(Request::get(url).body(Body::empty()).unwrap())
		.await
		.unwrap()
}
#[tokio::test]
async fn default_profile_previews_number_saved_series_and_refuses_missing_vat() {
	let f = F::new().await;
	for m in ["profile", "clearLogo"] {
		let view = f.ok(m, json!({})).await;
		assert_eq!(view["saved"], false);
		assert_eq!(view["profile"]["tradingName"], "Test book");
		assert_eq!(view["nextNumberPreview"], "INV-0001");
	}
	let view = f
		.ok(
			"saveProfile",
			json!({"input":merge(profile(),json!({"numberPrefix":"ACME-","nextNumber":118}))}),
		)
		.await;
	assert_eq!(view["saved"], true);
	assert_eq!(view["nextNumberPreview"], "ACME-0118");
	assert_eq!(view["profile"]["accentColor"], "#7C3AED");
	serde_json::from_value::<openbudget_api::invoice::InvoiceProfileView>(view).unwrap();
	for bad in [
		json!({"taxNumber":null}),
		json!({"numberWidth":13}),
		json!({"email":"a@b"}),
		json!({"accentColor":"red"}),
		json!({"paymentTermsDays":366}),
	] {
		f.err("saveProfile", json!({"input":merge(profile(),bad)}), BAD)
			.await
	}
}
#[tokio::test]
async fn png_logo_is_served_and_cleared_other_formats_and_oversize_refused() {
	let f = F::new().await;
	let mut png = std::io::Cursor::new(vec![]);
	image::DynamicImage::new_rgb8(1, 1)
		.write_to(&mut png, image::ImageFormat::Png)
		.unwrap();
	let raw = png.into_inner();
	let result = f.ok("setLogo", json!({"bytes":BASE64.encode(&raw)})).await;
	let url = result["logoUrl"].as_str().unwrap();
	assert!(url.contains("/invoices/logo/"));
	let response = get(&f, url).await;
	assert_eq!(response.headers()["content-type"], "image/png");
	assert_eq!(
		axum::body::to_bytes(response.into_body(), usize::MAX)
			.await
			.unwrap(),
		raw
	);
	for bad in [
		b"<svg/>".to_vec(),
		vec![0; 1024 * 1024 + 1],
		raw[..10].to_vec(),
	] {
		f.err("setLogo", json!({"bytes":BASE64.encode(bad)}), BAD)
			.await
	}
	f.ok("clearLogo", json!({})).await;
	assert_eq!(get(&f, url).await.status(), StatusCode::NOT_FOUND);
}
#[tokio::test]
async fn draft_totals_edit_in_place_default_terms_delete_and_customer_archive() {
	let f = F::new().await;
	let c = f.ok("saveContact", json!({"input":customer()})).await;
	let first = save(&f, draft(&c)).await;
	let id = &first["invoice"]["id"];
	assert_eq!(first["invoice"]["totalMinor"], 144000);
	assert_eq!(first["invoice"]["taxMinor"], 24000);
	assert_eq!(first["state"], "draft");
	f.err("issue", json!({"invoiceId":id}), BAD).await;
	let edited=save(&f,merge(draft(&c),json!({"invoiceId":id,"lines":[{"description":"Work","quantityThousandths":2500,"unitPriceMinor":10000}]}))).await;
	assert_eq!(edited["invoice"]["id"], *id);
	assert_eq!(edited["invoice"]["subtotalMinor"], 25000);
	assert_eq!(edited["lines"].as_array().unwrap().len(), 1);
	assert_eq!(
		edited["invoice"]["customerAddress"],
		"2 Low Road\nYork\nYO1 1AA\nGB"
	);
	assert_eq!(edited["invoice"]["dueDate"], "2096-12-31T00:00:00+00:00");
	for patch in [
		json!({"issueDate":"invalid"}),
		json!({"dueDate":D}),
		json!({"lines":vec![json!({});201]}),
		json!({"lines":[{"description":"a".repeat(501)}]}),
	] {
		f.err("saveDraft", json!({"input":merge(draft(&c),patch)}), BAD)
			.await;
	}
	f.ok("deleteDraft", json!({"invoiceId":id})).await;
	f.err("get", json!({"invoiceId":id}), GONE).await;
	f.ok("archiveContact", json!({"contactId":c["id"]})).await;
	assert_eq!(f.ok("contacts", json!({})).await, json!([]));
}

#[tokio::test]
async fn full_vat_requires_address_and_numbering_is_locked_with_frozen_pdf() {
	let (f, _, c) = setup().await;
	let blank = f
		.ok("saveContact", json!({"input":{"name":"No address"}}))
		.await;
	let bad = save(&f, draft(&blank)).await;
	assert_eq!(bad["missing"], json!(["customerAddress"]));
	let err = f
		.call("issue", json!({"invoiceId":bad["invoice"]["id"]}))
		.await
		.unwrap_err();
	assert_eq!(err.code, BAD);
	assert!(err.message.contains("customer’s address"));
	let a = new_id(&f, &c).await;
	let b = new_id(&f, &c).await;
	let first = f.ok("issue", json!({"invoiceId":a})).await;
	let second = f.ok("issue", json!({"invoiceId":b})).await;
	let mut numbers = [
		first["invoice"]["number"].as_str().unwrap(),
		second["invoice"]["number"].as_str().unwrap(),
	];
	numbers.sort();
	assert_eq!(numbers, ["INV-0001", "INV-0002"]);
	assert_eq!(first["state"], "awaitingPayment");
	assert_eq!(first["form"], "fullVat");
	assert_eq!(first["invoice"]["supplierTaxNumber"], "GB123456789");
	assert_eq!(first["invoice"]["pdfSha256"].as_str().unwrap().len(), 64);
	serde_json::from_value::<openbudget_api::invoice::InvoiceDetail>(first.clone()).unwrap();
	let url = first["pdfUrl"].as_str().unwrap();
	assert!(url.ends_with(".pdf"));
	let key = Invoice::query()
		.filter(|i| i.id.eq(id::<Invoice>(&first["invoice"], "id").unwrap()))
		.one(f.db())
		.await
		.unwrap()
		.public_token
		.unwrap();
	assert_eq!(
		get(&f, &format!("/invoices/{key}.pdf")).await.status(),
		StatusCode::NOT_FOUND
	);
	assert_eq!(
		get(&f, &format!("/invoices/{key}.{}.pdf", "x".repeat(43)))
			.await
			.status(),
		StatusCode::NOT_FOUND
	);
	let mut rotated = F::in_db(f.db().clone(), "GBP").await;
	rotated.state = BackendState::new(
		f.db().clone(),
		"https://example.org",
		b"rotated-synthetic-signing-key",
		None,
	)
	.unwrap();
	assert_eq!(get(&rotated, url).await.status(), StatusCode::NOT_FOUND);
	let next_url = Box::pin(invoice::dispatch(
		&rotated.state,
		f.user,
		"get",
		&json!({"invoiceId":a}),
	))
	.await
	.unwrap();
	assert_eq!(
		get(&rotated, next_url["pdfUrl"].as_str().unwrap())
			.await
			.status(),
		StatusCode::OK
	);

	let response = get(&f, url).await;
	assert_eq!(response.headers()["cache-control"], "private, no-store");
	assert_eq!(
		response.headers()["content-disposition"].to_str().unwrap(),
		format!(
			"inline; filename=\"{}.pdf\"",
			first["invoice"]["number"].as_str().unwrap()
		)
	);
	let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
		.await
		.unwrap();
	assert!(bytes.starts_with(b"%PDF-"));
	assert_eq!(
		BackendState::sha256_hex(&bytes),
		first["invoice"]["pdfSha256"]
	);
	let doc = lopdf::Document::load_mem(&bytes).unwrap();
	assert!(!doc.get_pages().is_empty());
	assert_eq!(
		get(&f, &format!("/invoices/{}.pdf", "x".repeat(43)))
			.await
			.status(),
		StatusCode::NOT_FOUND
	);
	f.ok(
		"saveProfile",
		json!({"input":merge(profile(),json!({"tradingName":"Changed","nextNumber":3}))}),
	)
	.await;
	assert_eq!(
		axum::body::to_bytes(get(&f, url).await.into_body(), usize::MAX)
			.await
			.unwrap(),
		bytes
	);
	f.err(
		"saveDraft",
		json!({"input":merge(draft(&c),json!({"invoiceId":a}))}),
		BAD,
	)
	.await;
	f.err("issue", json!({"invoiceId":a}), BAD).await;
	f.err("deleteDraft", json!({"invoiceId":a}), BAD).await;
}

struct Refuse(Db);
impl crate::mail::Sender for Refuse {
	fn send(&self, _: crate::mail::Mail) -> crate::mail::SendFuture<'_> {
		Box::pin(async {
			// The only SQLite connection must be available to the sender.
			let issued = tokio::time::timeout(
				std::time::Duration::from_secs(5),
				Invoice::query().one(&self.0),
			)
			.await
			.expect("send held the issue transaction")
			.unwrap();
			assert_eq!(issued.status, "issued");
			assert_eq!(issued.number.as_deref(), Some("INV-0001"));
			assert!(issued.first_sent_at.is_none());
			Err(crate::mail::SendError::new("secret provider detail 503"))
		})
	}
}
#[tokio::test]
async fn absent_mail_changes_nothing_and_refusal_is_kept_without_provider_reply() {
	let (mut f, _, c) = setup().await;
	let key = json!({"invoiceId":new_id(&f,&c).await});
	f.state.mail = None;
	let before = f.ok("get", key.clone()).await;
	f.err("send", key.clone(), BAD).await;
	assert_eq!(before, f.ok("get", key.clone()).await);
	assert_eq!(
		f.ok("profile", json!({})).await["nextNumberPreview"],
		"INV-0001"
	);
	f.state.mail = Some(
		InvoiceMail::new(
			"synthetic-books-mail-secret-12345",
			Arc::new(Refuse(f.db().clone())),
		)
		.unwrap(),
	);
	f.err("send", key.clone(), BAD).await;
	let after = f.ok("get", key).await;
	assert_eq!(after["deliveries"].as_array().unwrap().len(), 1);
	assert_eq!(after["invoice"]["status"], "issued");
	assert_eq!(after["invoice"]["number"], "INV-0001");
	assert_eq!(
		f.ok("issue", json!({"invoiceId":new_id(&f,&c).await}))
			.await["invoice"]["number"],
		"INV-0002"
	);
	assert_eq!(after["deliveries"][0]["succeeded"], false);
	assert_eq!(after["deliveries"][0]["failure"], "Mail delivery failed.");
	assert!(after["invoice"]["firstSentAt"].is_null());
	assert_eq!(after["state"], "awaitingPayment");
}

#[tokio::test]
async fn branded_send_missing_email_and_marked_sent() {
	let (f, out, c) = setup().await;
	let id = new_id(&f, &c).await;
	let sent = f
		.ok(
			"send",
			json!({"invoiceId":id,"message":"Thanks for a great project."}),
		)
		.await;
	let i = Invoice::query().one(f.db()).await.unwrap();
	let p = InvoiceProfile::query().one(f.db()).await.unwrap();
	let data = delivery::message(
		&f.state,
		&i,
		&p,
		date(&json!({"d":D}), "d").unwrap(),
		Some("Thanks for a great project.".into()),
	)
	.unwrap();
	assert_eq!(data.to, "accounts@customer.example");
	assert_eq!(data.reply_to.as_deref(), Some("hello@acme.example"));
	assert_eq!(data.subject, "Invoice INV-0001 from Acme Studio");
	assert_eq!(data.preview, "£1,440.00 due on 31 Dec 2096.");
	assert_eq!(data.invoice.total, "£1,440.00");
	assert_eq!(data.invoice.amount_due, "£1,440.00");
	assert_eq!(data.invoice.view_url, sent["pdfUrl"]);
	assert_eq!(data.invoice.due_date, "31 Dec 2096");
	assert_eq!(data.brand.accent, "#7C3AED");
	assert_eq!(data.message.as_deref(), Some("Thanks for a great project."));
	let mut part = i;
	part.paid_minor = 4000;
	let reminder = delivery::message(&f.state, &part, &p, part.issue_date, None).unwrap();
	assert_eq!(reminder.invoice.total, "£1,440.00");
	assert_eq!(reminder.invoice.amount_due, "£1,400.00");
	assert_eq!(reminder.preview, "£1,400.00 due on 31 Dec 2096.");
	let mails = out.messages();
	assert_eq!(mails.len(), 1);
	let mail = &mails[0];
	assert_eq!(mail.to, "accounts@customer.example");
	assert_eq!(mail.reply_to.as_deref(), Some("hello@acme.example"));
	assert_eq!(mail.subject, "Invoice INV-0001 from Acme Studio");
	for part in [
		"£1,440.00",
		"31 Dec 2096",
		"Thanks for a great project.",
		"Sort code 00-00-00",
		sent["pdfUrl"].as_str().unwrap(),
	] {
		assert!(
			mail.text.contains(part) || mail.html.contains(part),
			"{part}"
		)
	}
	assert!(mail.html.to_ascii_lowercase().contains("#7c3aed"));
	assert!(sent["invoice"]["firstSentAt"].is_string());
	assert_eq!(sent["deliveries"][0]["succeeded"], true);
	assert_eq!(
		sent["deliveries"][0]["pdfSha256"],
		sent["invoice"]["pdfSha256"]
	);
	let c = f
		.ok(
			"saveContact",
			json!({"input":merge(customer(),json!({"email":null}))}),
		)
		.await;
	let v = json!({"invoiceId":new_id(&f,&c).await});
	f.err("send", v.clone(), BAD).await;
	let marked = f.ok("markSent", v).await;
	assert_eq!(marked["state"], "sent");
	assert_eq!(marked["deliveries"][0]["kind"], "markedSent");
}

#[tokio::test]
async fn partial_paid_removed_and_void_keep_number_and_change_pdf() {
	let (f, _, c) = setup().await;
	let id = new_id(&f, &c).await;
	let v = json!({"invoiceId":id});
	let first = f.ok("send", v.clone()).await;
	let pay = |n, day| json!({"invoiceId":id,"amountMinor":n,"paidOn":day});
	let part = f.ok("recordPayment", pay(50000, "2096-12-10")).await;
	assert_eq!(part["state"], "partiallyPaid");
	assert_eq!(part["amountDueMinor"], 94000);
	f.err("recordPayment", pay(94001, "2096-12-11"), BAD).await;
	let paid = f.ok("recordPayment", pay(94000, "2096-12-11")).await;
	assert_eq!(paid["state"], "paid");
	assert_eq!(paid["amountDueMinor"], 0);
	let remove = |n: usize| json!({"paymentId":paid["payments"][n]["id"]});
	assert_eq!(
		f.ok("removePayment", remove(1)).await["amountDueMinor"],
		94000
	);
	f.err("voidInvoice", v.clone(), BAD).await;
	f.ok("removePayment", remove(0)).await;
	let voided = f
		.ok(
			"voidInvoice",
			merge(v.clone(), json!({"reason":"Wrong customer"})),
		)
		.await;
	assert_eq!(voided["state"], "voided");
	assert_eq!(voided["pdfUrl"], first["pdfUrl"]);
	let pdf = get(&f, first["pdfUrl"].as_str().unwrap()).await;
	let bytes = axum::body::to_bytes(pdf.into_body(), usize::MAX)
		.await
		.unwrap();
	assert_eq!(
		BackendState::sha256_hex(&bytes),
		voided["invoice"]["pdfSha256"]
	);
	assert_eq!(voided["invoice"]["number"], "INV-0001");
	assert_ne!(
		voided["invoice"]["pdfSha256"],
		first["invoice"]["pdfSha256"]
	);
	f.err("send", v, BAD).await;
	let next = f
		.ok("issue", json!({"invoiceId":new_id(&f,&c).await}))
		.await;
	assert_eq!(next["invoice"]["number"], "INV-0002");
	f.err("saveProfile", json!({"input":profile()}), BAD).await;
}

#[tokio::test]
async fn expected_income_and_list_totals_separate_currency_and_due_state() {
	let (f, _, c) = setup().await;
	let id = new_id(&f, &c).await;
	f.ok("issue", json!({"invoiceId":id})).await;
	new_id(&f, &c).await;
	let expected = f.ok("expectedIncome", json!({})).await;
	assert_eq!(expected.as_array().unwrap().len(), 1);
	assert_eq!(expected[0]["invoiceId"], id);
	assert_eq!(expected[0]["amountMinor"], 144000);
	assert_eq!(f.ok("expectedIncome", json!({"until":D})).await, json!([]));
	let list = f.ok("list", json!({})).await;
	assert_eq!(list["items"].as_array().unwrap().len(), 2);
	assert_eq!(list["totals"][0]["outstandingMinor"], 144000);
	assert_eq!(list["totals"][0]["draftMinor"], 144000);
	save(&f, merge(draft(&c), json!({"currencyCode":"USD"}))).await;
	let list = f.ok("list", json!({})).await;
	assert_eq!(list["totals"][1]["currencyCode"], "USD");
	assert_eq!(list["totals"][1]["draftMinor"], 144000);
	serde_json::from_value::<openbudget_api::invoice::InvoiceList>(list).unwrap();
}
#[tokio::test]
async fn reminder_selection_once_per_step_and_disabled_invoices_never_send() {
	let (f, _, c) = setup().await;
	let key = new_id(&f, &c).await;
	f.ok("send", json!({"invoiceId":key})).await;
	let mut i = Invoice::query().one(f.db()).await.unwrap();
	let due = i.due_date.date_naive();
	assert!(invoice::reminder(&i, false, due - Duration::days(4)).is_none());
	let first = invoice::reminder(&i, false, due - Duration::days(3)).unwrap();
	assert_eq!(first.sent_count_after, 1);
	assert!(first.send);
	i.reminders_sent = 1;
	assert!(invoice::reminder(&i, false, due - Duration::days(3)).is_none());
	let late = invoice::reminder(&i, false, due + Duration::days(7)).unwrap();
	assert_eq!(late.sent_count_after, 3);
	assert_eq!(late.offset_days, 7);
	assert!(invoice::reminder(&i, true, due).is_none());
	f.ok("setReminders", json!({"invoiceId":key,"enabled":false}))
		.await;
	let disabled = Invoice::query().one(f.db()).await.unwrap();
	assert!(invoice::reminder(&disabled, false, due + Duration::days(7)).is_none());
}

fn imported(n: i32) -> Value {
	json!({"sourceId":format!("x-{n}"),"number":format!("INV-{n:04}"),"contactSourceId":"c-1","status":if n==40{"paid"}else{"awaitingPayment"},"currencyCode":"GBP","issueDate":"2020-10-01","dueDate":"2020-10-31","lines":[{"description":"Retainer","quantity":"1.25","unitAmount":"80.00","lineAmountMinor":10000,"taxAmountMinor":2000,"taxRateBasisPoints":2000}],"totalMinor":12000,"paidMinor":0})
}

#[tokio::test]
async fn repeat_import_keeps_numbers_customers_printed_amounts_and_suppresses_reminders() {
	let f = F::new().await;
	let contacts = [
		json!({"sourceId":"c-1","name":"Old Customer","email":"old@customer.example","addressLines":["3 Side Street"],"countryCode":"gb"}),
	];
	let rows = [imported(40), imported(41)];
	for pass in 0..2 {
		let (tx, result) = invoice::import::batch(&f.state, f.user, f.k, &contacts, &rows)
			.await
			.unwrap();
		assert_eq!(
			result,
			json!({"contactsCreated":1-pass,"contactsUpdated":pass,"invoicesCreated":2-2*pass,"invoicesSkipped":2*pass,"nextNumber":42})
		);
		tx.commit().await.unwrap();
	}
	let list = f.ok("list", json!({})).await;
	for s in ["paid", "overdue"] {
		assert!(
			list["items"]
				.as_array()
				.unwrap()
				.iter()
				.any(|i| i["state"] == s)
		);
	}
	assert_eq!(list["totals"][0]["outstandingMinor"], 12000);
	assert_eq!(
		f.ok("profile", json!({})).await["nextNumberPreview"],
		"INV-0042"
	);
	for i in Invoice::query().all(f.db()).await.unwrap() {
		assert!(
			invoice::reminder(&i, false, i.due_date.date_naive() + Duration::days(7)).is_none()
		);
		let view = f.ok("get", json!({"invoiceId":i.id})).await;
		assert_eq!(view["deliveries"], json!([]));
		assert_eq!(view["invoice"]["customerName"], "Old Customer");
		assert_eq!(view["lines"][0]["unitPriceMinor"], 8000);
		assert_eq!(view["lines"][0]["quantityThousandths"], 1250);
	}
}

#[tokio::test]
async fn imported_number_reserved_and_outer_rollback_undoes_whole_batch() {
	let (f, _, c) = setup().await;
	for commit in [false, true] {
		let (tx, _) = invoice::import::batch(
			&f.state,
			f.user,
			f.k,
			&[json!({"sourceId":"c-1","name":"Rollback customer"})],
			&[imported(1)],
		)
		.await
		.unwrap();
		if commit {
			tx.commit().await.unwrap();
		} else {
			tx.rollback().await.unwrap();
			assert_eq!(Contact::query().all(f.db()).await.unwrap().len(), 1);
			assert_eq!(f.ok("contacts", json!({})).await[0]["id"], c["id"]);
			assert_eq!(
				f.ok("profile", json!({})).await["nextNumberPreview"],
				"INV-0001"
			);
			assert!(Invoice::query().all(f.db()).await.unwrap().is_empty());
		}
	}
	let k = new_id(&f, &c).await;
	assert_eq!(
		f.ok("issue", json!({"invoiceId":k})).await["invoice"]["number"],
		"INV-0002"
	);
}

#[tokio::test]
async fn import_rejects_reused_number_under_a_different_source() {
	let f = F::new().await;
	let (tx, _) = invoice::import::batch(&f.state, f.user, f.k, &[], &[imported(1)])
		.await
		.unwrap();
	tx.commit().await.unwrap();
	let repeat = merge(imported(1), json!({"sourceId":"another"}));
	let Err(err) = invoice::import::batch(&f.state, f.user, f.k, &[], &[repeat]).await else {
		panic!("reused number")
	};
	assert_eq!(err.code, BAD);
	assert_eq!(Invoice::query().all(f.db()).await.unwrap().len(), 1);
}
#[tokio::test]
async fn supplier_edit_preserves_flags_and_archived_book_refuses_invoice_changes() {
	let (f, _, c) = setup().await;
	let mut row = Contact::query().one(f.db()).await.unwrap();
	row.is_customer = false;
	row.is_supplier = true;
	row.save(f.db()).await.unwrap();
	f.ok(
		"saveContact",
		json!({"input":{"contactId":c["id"],"name":"Updated supplier"}}),
	)
	.await;
	let row = Contact::query().one(f.db()).await.unwrap();
	assert!(!row.is_customer && row.is_supplier);
	assert_eq!(row.name, "Updated supplier");
	assert_eq!(f.ok("contacts", json!({})).await, json!([]));
	let mut e = Entity::query().one(f.db()).await.unwrap();
	e.archived_at = Some(stamp());
	e.save(f.db()).await.unwrap();
	let err = f
		.call("saveProfile", json!({"input":profile()}))
		.await
		.unwrap_err();
	assert_eq!(err.code, BAD);
	assert_eq!(
		err.message,
		"An archived budget cannot change its invoices."
	);
}
