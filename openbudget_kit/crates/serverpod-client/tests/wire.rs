use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::ConnectWallet;
use openbudget_serverpod_client::CreateEntity;
use openbudget_serverpod_client::CreateRecurring;
use openbudget_serverpod_client::EntityKind;
use openbudget_serverpod_client::Environment;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::HoldingPosition;
use openbudget_serverpod_client::ImportRow;
use openbudget_serverpod_client::PriceQuality;
use openbudget_serverpod_client::RecurrenceFrequency;
use openbudget_serverpod_client::RecurringField;
use openbudget_serverpod_client::ServerException;
use openbudget_serverpod_client::SpamVerdict;
use openbudget_serverpod_client::SyncStatus;
use openbudget_serverpod_client::UpdateRecurring;
use openbudget_serverpod_client::WalletNetwork;
use openbudget_serverpod_client::document::Attach;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

const INBOX_RECEIPT: &str = r#"{"__className__":"InboxReceipt","id":"receipt","fileName":"lunch.png","mimeType":"image/png","sizeBytes":42,"keptAt":"2026-12-04T08:00:00.000Z"}"#;

#[tokio::test]
async fn receipt_inbox_calls_are_scoped_and_use_the_receipt_id_as_cursor() {
	let (url, capture) = server(200, INBOX_RECEIPT).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let kept = client
		.keep_inbox_receipt("test-token", "home", "receipt")
		.await
		.unwrap();
	assert_eq!(kept.id, "receipt");
	assert_eq!(kept.file_name, "lunch.png");
	assert_eq!(kept.mime_type, "image/png");
	assert_eq!(kept.size_bytes, 42);
	assert_eq!(kept.kept_at, "2026-12-04T08:00:00.000Z");
	assert_receipt_request(
		capture,
		"keepInInbox",
		json!({"entityId":"home","receiptId":"receipt"}),
	)
	.await;

	for before in [None, Some("newer")] {
		let (url, capture) = server(200, &format!("[{INBOX_RECEIPT}]")).await;
		let client = Client::new(Environment::Dev, Some(&url)).unwrap();
		let items = client
			.list_inbox_receipts("test-token", "home", before)
			.await
			.unwrap();
		assert_eq!(items.len(), 1);
		assert_eq!(items[0].id, "receipt");
		let mut expected = json!({"entityId":"home"});
		if let Some(before) = before {
			expected["beforeReceiptId"] = json!(before);
		}
		assert_receipt_request(capture, "listInbox", expected).await;
	}

	let (url, capture) = server(200, "null").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	client
		.discard_inbox_upload("test-token", "home", "stage")
		.await
		.unwrap();
	assert_receipt_request(
		capture,
		"discardInboxUpload",
		json!({"entityId":"home","receiptId":"stage"}),
	)
	.await;
}

#[tokio::test]
async fn receipt_inbox_download_requires_a_private_storage_capability() {
	for (query, valid) in [
		("method=temporaryFile&storage=private&key=opaque", true),
		("method=temporaryFile&storage=public&key=opaque", false),
		("method=upload&storage=private&key=opaque", false),
	] {
		let capability = json!(format!(
			"https://upstream.invalid/serverpod_cloud_storage?{query}"
		));
		let (url, capture) = server(200, &capability.to_string()).await;
		let client = Client::new(Environment::Dev, Some(&url)).unwrap();
		let result = client
			.inbox_receipt_download_url("test-token", "home", "receipt")
			.await;
		if valid {
			assert_eq!(
				result.unwrap(),
				format!(
					"{}/serverpod_cloud_storage?{query}",
					url.trim_end_matches("/api")
				)
			);
		} else {
			assert!(matches!(result, Err(Error::InvalidPayload)));
		}
		assert_receipt_request(
			capture,
			"getInboxDownload",
			json!({"entityId":"home","receiptId":"receipt"}),
		)
		.await;
	}
}

#[tokio::test]
async fn documents_keep_titles_and_pages_and_attach_through_the_document_endpoint() {
	const SCAN: &str = r#"{"__className__":"InboxReceipt","id":"scan","fileName":"Scan.pdf","mimeType":"application/pdf","sizeBytes":4096,"keptAt":"2026-12-06T09:00:00.000Z","title":"Car insurance","pageCount":3,"linkCount":0}"#;
	let (url, capture) = server(200, SCAN).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let kept = client
		.keep_document("test-token", "home", "scan", Some("Car insurance"), Some(3))
		.await
		.unwrap();
	assert_eq!(kept.name(), "Car insurance");
	assert_eq!(kept.page_count, Some(3));
	assert_eq!(kept.link_count, Some(0));
	assert_receipt_request(
		capture,
		"keepInInbox",
		json!({"entityId":"home","receiptId":"scan","title":"Car insurance","pageCount":3}),
	)
	.await;

	// An older server's reply without the new fields still reads.
	let (url, _) = server(200, INBOX_RECEIPT).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let plain = client
		.keep_document("test-token", "home", "receipt", None, None)
		.await
		.unwrap();
	assert_eq!(plain.name(), "lunch.png");
	assert_eq!(plain.page_count, None);

	const LINK: &str = r#"{"__className__":"DocumentLinkView","id":"link","documentId":"scan","transactionId":"tx","label":"Tesco","date":"2026-11-28T00:00:00.000Z","amountMinor":-2450,"currencyCode":"GBP","suggested":true}"#;
	let (url, capture) = server(200, LINK).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let link = client
		.link_document(
			"test-token",
			"home",
			"scan",
			Attach::Transaction("tx"),
			true,
		)
		.await
		.unwrap();
	assert_eq!(link.transaction_id.as_deref(), Some("tx"));
	assert_eq!(link.amount_minor, Some(-2450));
	assert!(link.suggested);
	assert_document_request(
		capture,
		"link",
		json!({"entityId":"home","documentId":"scan","transactionId":"tx","suggested":true}),
	)
	.await;

	let (url, capture) = server(200, LINK).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	client
		.link_document("test-token", "home", "scan", Attach::Account("card"), false)
		.await
		.unwrap();
	assert_document_request(
		capture,
		"link",
		json!({"entityId":"home","documentId":"scan","accountId":"card","suggested":false}),
	)
	.await;

	let (url, capture) = server(200, &format!("[{LINK}]")).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert_eq!(
		client
			.document_links("test-token", "home", "scan")
			.await
			.unwrap(),
		[link]
	);
	assert_document_request(
		capture,
		"listLinks",
		json!({"entityId":"home","documentId":"scan"}),
	)
	.await;

	let (url, capture) = server(200, &format!("[{SCAN}]")).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let attached = client
		.transaction_documents("test-token", "home", "tx")
		.await
		.unwrap();
	assert_eq!(attached[0].id, "scan");
	assert_document_request(
		capture,
		"listForTransaction",
		json!({"entityId":"home","transactionId":"tx"}),
	)
	.await;

	let (url, capture) = server(200, &format!("[{SCAN}]")).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	client
		.account_documents("test-token", "home", "card")
		.await
		.unwrap();
	assert_document_request(
		capture,
		"listForAccount",
		json!({"entityId":"home","accountId":"card"}),
	)
	.await;

	const READING: &str = r#"{"__className__":"DocumentReading","supplier":"Tesco","date":"2026-11-29T00:00:00.000Z","totalMinor":2450,"currencyCode":"GBP","suggestions":[{"__className__":"DocumentSuggestion","transactionId":"tx","label":"Tesco","date":"2026-11-28T00:00:00.000Z","amountMinor":-2450,"currencyCode":"GBP","amountMatches":true,"daysApart":1,"nameMatches":true}]}"#;
	let (url, capture) = server(200, READING).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let reading = client
		.suggest_document_links("test-token", "home", "scan")
		.await
		.unwrap();
	assert_eq!(reading.total_minor, Some(2450));
	assert_eq!(reading.suggestions[0].days_apart, Some(1));
	assert!(reading.suggestions[0].amount_matches);
	assert_document_request(
		capture,
		"suggest",
		json!({"entityId":"home","documentId":"scan"}),
	)
	.await;

	let (url, capture) = server(200, SCAN).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	client
		.rename_document("test-token", "home", "scan", "Car insurance")
		.await
		.unwrap();
	assert_document_request(
		capture,
		"rename",
		json!({"entityId":"home","documentId":"scan","title":"Car insurance"}),
	)
	.await;

	for (method, expected) in [
		("unlink", json!({"entityId":"home","linkId":"link"})),
		("delete", json!({"entityId":"home","documentId":"scan"})),
	] {
		let (url, capture) = server(200, "null").await;
		let client = Client::new(Environment::Dev, Some(&url)).unwrap();
		if method == "unlink" {
			client
				.unlink_document("test-token", "home", "link")
				.await
				.unwrap();
		} else {
			client
				.delete_document("test-token", "home", "scan")
				.await
				.unwrap();
		}
		assert_document_request(capture, method, expected).await;
	}
}

async fn assert_document_request(
	capture: tokio::task::JoinHandle<(String, Value)>,
	method: &str,
	expected: Value,
) {
	let (headers, body) = capture.await.unwrap();
	assert!(
		headers.starts_with(&format!("POST /api/document/{method} ")),
		"{headers}"
	);
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer test-token")
	);
	assert_eq!(body, expected);
}

async fn assert_receipt_request(
	capture: tokio::task::JoinHandle<(String, Value)>,
	method: &str,
	expected: Value,
) {
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with(&format!("POST /api/receipt/{method} ")));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer test-token")
	);
	assert_eq!(body, expected);
}

#[tokio::test]
async fn recurring_requests_use_serverpod_method_names_and_identifiers() {
	let schedule = json!({
		"__className__": "RecurringTransaction", "id": "schedule", "entityId": "entity",
		"accountId": "account", "description": "Rent", "amountMinor": -12345,
		"frequency": "monthly", "nextDate": "2027-01-31T00:00:00.000Z", "isActive": true
	});
	let (url, capture) = server(200, &json!([schedule]).to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let items = client.list_recurring("test-token", "entity").await.unwrap();
	assert_eq!(items[0].amount_minor, -12345);
	assert_eq!(items[0].frequency, RecurrenceFrequency::Monthly);
	assert_eq!(items[0].next_date, "2027-01-31T00:00:00.000Z");
	assert_recurring_request(capture, "list", json!({"entityId": "entity"})).await;

	let (url, capture) = server(200, "2").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert_eq!(
		client
			.count_recurring_due("test-token", "entity")
			.await
			.unwrap(),
		2
	);
	assert_recurring_request(capture, "countDue", json!({"entityId": "entity"})).await;

	let (url, capture) = server(200, "4").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert_eq!(
		client
			.post_recurring_due("test-token", "entity")
			.await
			.unwrap(),
		4
	);
	assert_recurring_request(capture, "postDue", json!({"entityId": "entity"})).await;

	let (url, capture) = server(200, &schedule.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let updated = client
		.skip_recurring_occurrence("test-token", "schedule", &items[0].next_date)
		.await
		.unwrap();
	assert_eq!(updated.id.as_deref(), Some("schedule"));
	assert_recurring_request(
		capture,
		"skipOccurrence",
		json!({
			"recurringTransactionId": "schedule",
			"expectedOccurrenceDate": "2027-01-31T00:00:00.000Z",
		}),
	)
	.await;
}

#[tokio::test]
async fn recurring_create_and_update_encode_calendar_dates_and_optional_changes() {
	let schedule = json!({
		"id": "schedule", "entityId": "entity", "accountId": "account",
		"description": "Rent", "amountMinor": -123456, "frequency": "monthly",
		"nextDate": "2028-01-31T00:00:00.000Z", "isActive": true,
		"payeeId": "landlord", "envelopeId": "rent", "memo": "Old memo",
		"endDate": "2028-03-31T00:00:00.000Z"
	});
	let (url, capture) = server(200, &schedule.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let created = client
		.create_recurring(
			"test-token",
			&CreateRecurring {
				account_id: "account".into(),
				description: "Rent".into(),
				amount_minor: -123456,
				frequency: RecurrenceFrequency::Monthly,
				next_date: "2028-01-31T00:00:00.000Z".into(),
				payee_id: Some("landlord".into()),
				envelope_id: Some("rent".into()),
				memo: Some("Old memo".into()),
				end_date: Some("2028-03-31T00:00:00.000Z".into()),
			},
		)
		.await
		.unwrap();
	assert_eq!(created.payee_id.as_deref(), Some("landlord"));
	assert_eq!(created.envelope_id.as_deref(), Some("rent"));
	assert_eq!(created.memo.as_deref(), Some("Old memo"));
	assert_eq!(
		created.end_date.as_deref(),
		Some("2028-03-31T00:00:00.000Z")
	);
	assert_recurring_request(
		capture,
		"create",
		json!({
			"accountId": "account", "description": "Rent", "amountMinor": -123456,
			"frequency": "monthly", "nextDate": "2028-01-31T00:00:00.000Z",
			"payeeId": "landlord", "envelopeId": "rent", "memo": "Old memo",
			"endDate": "2028-03-31T00:00:00.000Z"
		}),
	)
	.await;

	let mut updated = schedule;
	updated["nextDate"] = json!("2028-02-29T00:00:00.000Z");
	updated["payeeId"] = Value::Null;
	updated["envelopeId"] = json!("housing");
	updated["memo"] = Value::Null;
	let (url, capture) = server(200, &updated.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let updated = client
		.update_recurring(
			"test-token",
			"schedule",
			&UpdateRecurring {
				next_date: Some("2028-02-29T00:00:00.000Z".into()),
				payee: RecurringField::Clear,
				envelope: RecurringField::Set("housing".into()),
				memo: Some(String::new()),
				..Default::default()
			},
		)
		.await
		.unwrap();
	assert_eq!(updated.next_date, "2028-02-29T00:00:00.000Z");
	assert_eq!(updated.payee_id, None);
	assert_eq!(updated.envelope_id.as_deref(), Some("housing"));
	assert_eq!(updated.memo, None);
	assert_eq!(updated.end_date, created.end_date);
	assert_recurring_request(
		capture,
		"update",
		json!({
			"recurringTransactionId": "schedule", "description": null, "amountMinor": null,
			"frequency": null, "nextDate": "2028-02-29T00:00:00.000Z", "payeeId": null,
			"clearPayee": true, "envelopeId": "housing", "clearEnvelope": null,
			"memo": "", "endDate": null, "clearEndDate": null
		}),
	)
	.await;
}

#[tokio::test]
async fn recurring_mutations_propagate_server_and_payload_failures() {
	let (url, captured) = server(500, "failure").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let result = client.post_recurring_due("test-token", "entity").await;
	assert!(matches!(result, Err(Error::Server { status: 500, .. })));
	assert_recurring_request(captured, "postDue", json!({"entityId": "entity"})).await;

	let (url, captured) = server(200, "null").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let result = client
		.skip_recurring_occurrence("test-token", "schedule", "2027-01-31T00:00:00.000Z")
		.await;
	assert!(matches!(result, Err(Error::InvalidPayload)));
	assert_recurring_request(
		captured,
		"skipOccurrence",
		json!({
			"recurringTransactionId": "schedule",
			"expectedOccurrenceDate": "2027-01-31T00:00:00.000Z",
		}),
	)
	.await;
}

async fn assert_recurring_request(
	capture: tokio::task::JoinHandle<(String, Value)>,
	method: &str,
	expected: Value,
) {
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with(&format!("POST /api/recurringTransaction/{method} ")));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer test-token")
	);
	assert_eq!(body, expected);
}

async fn server(status: u16, response: &str) -> (String, tokio::task::JoinHandle<(String, Value)>) {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let url = format!("http://{}/api", listener.local_addr().unwrap());
	let response = response.to_owned();
	let task = tokio::spawn(async move {
		let (mut stream, _) = listener.accept().await.unwrap();
		let mut data = Vec::new();
		let header_end;
		loop {
			let mut buf = [0; 4096];
			let count = stream.read(&mut buf).await.unwrap();
			assert!(count > 0);
			data.extend_from_slice(&buf[..count]);
			if let Some(pos) = data.windows(4).position(|s| s == b"\r\n\r\n") {
				header_end = pos + 4;
				break;
			}
		}
		let headers = String::from_utf8(data[..header_end].to_vec()).unwrap();
		let length: usize = headers
			.lines()
			.find_map(|line| {
				let (key, value) = line.split_once(':')?;
				key.eq_ignore_ascii_case("content-length")
					.then(|| value.trim().parse().unwrap())
			})
			.unwrap();
		while data.len() - header_end < length {
			let mut buf = [0; 4096];
			let count = stream.read(&mut buf).await.unwrap();
			assert!(count > 0);
			data.extend_from_slice(&buf[..count]);
		}
		let body = serde_json::from_slice(&data[header_end..header_end + length]).unwrap();
		let reply = format!(
			"HTTP/1.1 {status} response\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
			response.len()
		);
		stream.write_all(reply.as_bytes()).await.unwrap();
		(headers, body)
	});
	(url, task)
}

const AUTH: &str = r#"{"authStrategy":"jwt","token":"access-secret","refreshToken":"refresh-secret","authUserId":"user-id","scopeNames":[]}"#;
const ENTITY: &str = r#"{"id":"id","ownerId":"owner","name":"Home","kind":"individual","countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope","fiscalYearEndMonth":12,"fiscalYearEndDay":31,"includeInNetWorth":true,"sortOrder":0,"createdAt":"2026-01-01T00:00:00.000Z","updatedAt":"2026-01-01T00:00:00.000Z"}"#;

#[tokio::test]
async fn fx_quote_uses_the_selected_day_and_keeps_the_stored_rate_exact() {
	let (url, capture) = server(200, r#"{"__className__":"FxQuoteView","fromCurrencyCode":"JPY","toCurrencyCode":"KWD","rate":"0.0204999999999999","rateDate":"2026-11-27T00:00:00.000Z","source":"market","isStale":true}"#).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let day = "2026-11-30T00:00:00.000Z";
	let quote = client.fx_quote("token", "JPY", "KWD", day).await.unwrap();
	assert_eq!(quote.from_currency_code, "JPY");
	assert_eq!(quote.to_currency_code, "KWD");
	assert_eq!(quote.rate, "0.0204999999999999");
	assert_eq!(quote.rate_date, "2026-11-27T00:00:00.000Z");
	assert_eq!(quote.source, "market");
	assert!(quote.is_stale);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/fxRate/quote "));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer token")
	);
	assert_eq!(
		body,
		json!({"fromCurrencyCode":"JPY", "toCurrencyCode":"KWD", "date":day})
	);
}

#[tokio::test]
async fn transaction_import_leaves_missing_ids_for_server_deduplication() {
	let date = "2026-01-15T00:00:00.000Z";
	let derived = ImportRow::new(date.into(), 420, "Repeatable".into(), None);
	let explicit = ImportRow::new(
		date.into(),
		-120_005,
		"Bank fee".into(),
		Some("source-1".into()),
	);
	let rows = [derived.clone(), explicit, derived];
	let (url, capture) = server(
		200,
		r#"{"__className__":"ImportResult","insertedCount":1,"skippedDuplicateCount":1,"errors":["2: Period locked"]}"#,
	).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let result = client.import_rows("token", "bank", &rows).await.unwrap();
	assert_eq!(result.inserted_count, 1);
	assert_eq!(result.skipped_duplicate_count, 1);
	assert_eq!(result.errors, ["2: Period locked"]);

	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/transaction/importRows "));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer token")
	);
	let derived = json!({"__className__":"ImportRow","date":date,"amountMinor":420,"description":"Repeatable"});
	assert_eq!(
		body,
		json!({"accountId":"bank","rows":[
			derived,
			{"__className__":"ImportRow","date":date,"amountMinor":-120005,"description":"Bank fee","externalId":"source-1"},
			derived,
		]})
	);
}

#[test]
fn an_import_row_carries_the_reviewed_payee_and_bank_text() {
	let mut row = ImportRow::new(
		"2026-03-03T00:00:00.000Z".into(),
		-4_618,
		"Corner Fresh".into(),
		Some("ref-1".into()),
	);
	row.payee_name = Some("Corner Fresh".into());
	row.memo = Some("Bank description: CORNER FRESH 0442".into());
	assert_eq!(
		serde_json::to_value(&row).unwrap(),
		json!({
			"__className__":"ImportRow","date":"2026-03-03T00:00:00.000Z","amountMinor":-4618,
			"description":"Corner Fresh","payeeName":"Corner Fresh",
			"memo":"Bank description: CORNER FRESH 0442","externalId":"ref-1"
		})
	);
}

#[tokio::test]
async fn ledger_reads_send_entity_scope_and_decode_line_ownership() {
	let (url, capture) = server(200, "[]").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	client
		.ledger_accounts_including_archived("token", "entity")
		.await
		.unwrap();
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/ledger/listAccounts "));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer token")
	);
	assert_eq!(body, json!({"entityId":"entity", "includeArchived":true}));

	let response = r#"[{"journalId":"journal","ledgerAccountId":"account","lineNumber":0,"debitMinor":123,"creditMinor":0,"currencyCode":"JPY","baseDebitMinor":80,"baseCreditMinor":0,"fxRate":"0.65","fxRateDate":"2026-11-30T00:00:00.000Z","fxRateSource":"manual"}]"#;
	let (url, capture) = server(200, response).await;
	let lines = Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.journal_lines("token", "journal")
		.await
		.unwrap();
	assert_eq!(lines[0].journal_id, "journal");
	assert_eq!(lines[0].currency_code, "JPY");
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/ledger/listJournalLines "));
	assert_eq!(body, json!({"journalId":"journal"}));
}

#[tokio::test]
async fn entity_summary_supplies_the_entity_local_month() {
	let (url, capture) = server(200, &format!(r#"[{{"entity":{ENTITY},"month":202612}}]"#)).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let summaries = client.list_entity_summaries("token").await.unwrap();
	assert_eq!(summaries[0].month, 202612);
	assert_eq!(summaries[0].entity.id.as_deref(), Some("id"));
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/entity/listSummaries "));
	assert_eq!(body, json!({}));
}

#[tokio::test]
async fn move_money_sends_generated_arguments_and_propagates_rejection() {
	let (url, capture) = server(400, "{}").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let result = client
		.move_money("token", "entity", 202611, None, Some("food"), 1234)
		.await;
	assert!(matches!(result, Err(Error::Server { status: 400, .. })));
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/budget/moveMoney HTTP/1.1"));
	assert_eq!(
		body,
		json!({"entityId":"entity", "month":202611,
		"fromEnvelopeId":null, "toEnvelopeId":"food", "amountMinor":1234})
	);
}

#[tokio::test]
async fn successful_move_returns_server_snapshot() {
	let response = r#"{"entityId":"entity","month":202611,"currencyCode":"JPY","summary":{"month":202611,"incomeMinor":100,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":50,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":50,"availableMinor":50},"categories":[],"envelopes":[]}"#;
	let (url, capture) = server(200, response).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let plan = client
		.move_money("token", "entity", 202611, Some("a"), Some("b"), 50)
		.await
		.unwrap();
	assert_eq!(plan.currency_code, "JPY");
	assert_eq!(plan.summary.ready_to_assign_minor, 50);
	let (_, body) = capture.await.unwrap();
	assert_eq!(body["amountMinor"], 50);
	assert_eq!(body["fromEnvelopeId"], "a");
	assert_eq!(body["toEnvelopeId"], "b");
}

#[tokio::test]
async fn login_and_refresh_use_uncredentialed_json_posts() {
	let (url, capture) = server(200, AUTH).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let auth = client
		.sign_in("person@example.test", "password-secret")
		.await
		.unwrap();
	assert!(!format!("{auth:?}").contains("secret"));
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/emailIdp/login HTTP/1.1"));
	assert!(
		headers
			.to_lowercase()
			.contains("content-type: application/json")
	);
	assert!(!headers.to_lowercase().contains("authorization:"));
	assert_eq!(
		body,
		json!({"email":"person@example.test", "password":"password-secret"})
	);

	let (url, capture) = server(200, AUTH).await;
	let client = Client::new(Environment::Prod, Some(&url)).unwrap();
	client.refresh("refresh-secret").await.unwrap();
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/jwtRefresh/refreshAccessToken HTTP/1.1"));
	assert!(!headers.to_lowercase().contains("authorization:"));
	assert_eq!(body, json!({"refreshToken":"refresh-secret"}));
}

#[tokio::test]
async fn registration_flow_uses_generated_method_names_and_arguments() {
	let (url, capture) = server(200, r#""request-id""#).await;
	assert_eq!(
		Client::new(Environment::Dev, Some(&url))
			.unwrap()
			.start_registration("a@b.test")
			.await
			.unwrap(),
		"request-id"
	);
	let (h, b) = capture.await.unwrap();
	assert!(h.starts_with("POST /api/emailIdp/startRegistration "));
	assert_eq!(b, json!({"email":"a@b.test"}));
	let (url, capture) = server(200, r#""registration-secret""#).await;
	Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.verify_registration_code("request-id", "123456")
		.await
		.unwrap();
	let (h, b) = capture.await.unwrap();
	assert!(h.starts_with("POST /api/emailIdp/verifyRegistrationCode "));
	assert_eq!(
		b,
		json!({"accountRequestId":"request-id", "verificationCode":"123456"})
	);
	let (url, capture) = server(200, AUTH).await;
	Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.finish_registration("registration-secret", "password-secret")
		.await
		.unwrap();
	let (h, b) = capture.await.unwrap();
	assert!(h.starts_with("POST /api/emailIdp/finishRegistration "));
	assert_eq!(
		b,
		json!({"registrationToken":"registration-secret", "password":"password-secret"})
	);
}

#[tokio::test]
async fn authenticated_entity_and_budget_calls_use_only_supplied_token() {
	let (url, capture) = server(200, &format!("[{ENTITY}]")).await;
	let entities = Client::new(Environment::Prod, Some(&url))
		.unwrap()
		.list_entities("user-one-token", None)
		.await
		.unwrap();
	assert_eq!(entities[0].name, "Home");
	let (h, b) = capture.await.unwrap();
	assert!(h.starts_with("POST /api/entity/list "));
	assert!(
		h.to_lowercase()
			.contains("authorization: bearer user-one-token")
	);
	assert_eq!(b, json!({"includeArchived":null}));
	let (url, capture) = server(200, ENTITY).await;
	let entity = CreateEntity {
		name: "Home",
		kind: EntityKind::Individual,
		country_code: "GB",
		base_currency_code: "GBP",
		time_zone: "Europe/London",
		fiscal_year_end_month: None,
		fiscal_year_end_day: None,
		linked_personal_entity_id: None,
	};
	Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.create_entity("user-two-token", &entity)
		.await
		.unwrap();
	let (h, b) = capture.await.unwrap();
	assert!(h.starts_with("POST /api/entity/create "));
	assert!(
		h.to_lowercase()
			.contains("authorization: bearer user-two-token")
	);
	assert!(!h.contains("user-one-token"));
	assert_eq!(b["kind"], "individual");
	assert_eq!(b["fiscalYearEndMonth"], Value::Null);
	let (url, capture) = server(200, r#"{"entityId":"id","month":202611,"currencyCode":"GBP","summary":{"month":202611,"incomeMinor":100,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":20,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":80,"availableMinor":20},"categories":[{"id":"cat","entityId":"id","name":"Living","sortOrder":0,"isHidden":false,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}],"envelopes":[{"envelope":{"id":"env","entityId":"id","categoryId":"cat","name":"Food","sortOrder":0,"isHidden":false,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"},"carryoverMinor":0,"allocatedMinor":20,"activityMinor":0,"availableMinor":20,"goalUnderfundedMinor":0}]}"#).await;
	let month = Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.budget_month("user-two-token", "id", 202611)
		.await
		.unwrap();
	assert_eq!(month.summary.ready_to_assign_minor, 80);
	assert_eq!(month.envelopes[0].envelope.name, "Food");
	let (h, b) = capture.await.unwrap();
	assert!(h.starts_with("POST /api/budget/getMonth "));
	assert_eq!(b, json!({"entityId":"id", "month":202611}));
}

#[tokio::test]
async fn logout_and_failures_do_not_expose_sensitive_payloads() {
	let (url, capture) = server(200, "").await;
	Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.logout("secret-token")
		.await
		.unwrap();
	let (h, b) = capture.await.unwrap();
	assert!(h.starts_with("POST /api/serverpod_auth_core.status/signOutDevice "));
	assert!(
		h.to_lowercase()
			.contains("authorization: bearer secret-token")
	);
	assert_eq!(b, json!({}));
	let (url, _) = server(401, r#"{"__className__":"serverpod_auth_core.RefreshTokenExpiredException","message":"secret-token"}"#).await;
	let error = Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.refresh("secret-token")
		.await
		.unwrap_err();
	assert!(matches!(
		error,
		Error::Server {
			status: 401,
			exception: Some(ServerException::RefreshTokenExpired)
		}
	));
	assert!(!format!("{error:?} {error}").contains("secret-token"));
	let (url, _) = server(200, r#"{"token":"secret-token"}"#).await;
	let error = Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.sign_in("a", "secret-token")
		.await
		.unwrap_err();
	assert!(matches!(error, Error::InvalidPayload));
	assert!(!format!("{error:?} {error}").contains("secret-token"));
}

#[tokio::test]
async fn expired_access_token_returns_unauthorized_without_refreshing_or_leaking_body() {
	let (url, capture) = server(401, "expired secret-access").await;
	let client = Client::new(Environment::Prod, Some(&url)).unwrap();
	let error = client
		.list_entities("secret-access", Some(false))
		.await
		.unwrap_err();
	assert!(matches!(
		error,
		Error::Server {
			status: 401,
			exception: None
		}
	));
	assert!(!format!("{error:?} {error}").contains("secret-access"));
	let (headers, body) = capture.await.unwrap();
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer secret-access")
	);
	assert_eq!(body, json!({"includeArchived":false}));
}

#[tokio::test]
async fn redirect_does_not_forward_credentials() {
	let destination = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let source = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let destination_addr = destination.local_addr().unwrap();
	let url = format!("http://{}", source.local_addr().unwrap());
	let responder = tokio::spawn(async move {
		let (mut stream, _) = source.accept().await.unwrap();
		let mut method = [0; 5];
		stream.read_exact(&mut method).await.unwrap();
		assert_eq!(&method, b"POST ");
		let reply = format!(
			"HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{destination_addr}/capture\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
		);
		stream.write_all(reply.as_bytes()).await.unwrap();
	});
	let error = Client::new(Environment::Prod, Some(&url))
		.unwrap()
		.sign_in("a", "secret-password")
		.await
		.unwrap_err();
	assert!(matches!(error, Error::Server { status: 307, .. }));
	responder.await.unwrap();
	assert!(
		tokio::time::timeout(std::time::Duration::from_millis(200), destination.accept())
			.await
			.is_err()
	);
}

#[tokio::test]
async fn assistant_uses_authenticated_existing_agent_endpoints() {
	let (url, capture) = server(200, r#""conversation-1""#).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert_eq!(
		client
			.agent_chat("access-secret", "entity-1", None, "Hello")
			.await
			.unwrap(),
		"conversation-1"
	);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/agent/chatComplete HTTP/1.1"));
	assert!(
		headers
			.to_ascii_lowercase()
			.contains("authorization: bearer access-secret")
	);
	assert_eq!(
		body,
		json!({"entityId":"entity-1", "conversationId":null, "message":"Hello"})
	);

	let (url, capture) = server(200, r#"[{"id":"message-1","conversationId":"conversation-1","role":"assistant","content":"Hello","touchesTaxOrInvestment":true}]"#).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let messages = client
		.agent_messages("access-secret", "conversation-1")
		.await
		.unwrap();
	assert_eq!(messages[0].content, "Hello");
	assert!(messages[0].touches_tax_or_investment);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/agent/getMessages HTTP/1.1"));
	assert_eq!(body, json!({"conversationId":"conversation-1"}));
}

#[tokio::test]
async fn register_uses_generated_serverpod_shapes() {
	use openbudget_serverpod_client::TransactionInput;
	use openbudget_serverpod_client::TransactionLineInput;
	let account = json!({"id":"a", "entityId":"e", "name":"Bank", "kind":"checking", "currencyCode":"JPY", "balanceSource":"transactions", "balanceMinor":500, "onBudget":true});
	let (url, handle) = server(200, &json!([account]).to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let accounts = client.list_accounts("token", "e").await.unwrap();
	assert_eq!(accounts[0].currency_code, "JPY");
	let (headers, body) = handle.await.unwrap();
	assert!(headers.starts_with("POST /api/account/list "));
	assert_eq!(body, json!({"entityId":"e"}));

	let response = json!({"items":[{"transaction":{"id":"t", "accountId":"a", "date":"2026-01-01T00:00:00.000Z", "amountMinor":-123, "description":"Lunch"}, "accountCurrencyCode":"JPY", "accountName":"Bank"}], "nextCursor":"next"});
	let (url, handle) = server(200, &response.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let page = client
		.transaction_page("token", "e", "a", None)
		.await
		.unwrap();
	assert_eq!(page.items[0].transaction.amount_minor, -123);
	assert_eq!(page.items[0].account_currency_code, "JPY");
	assert_eq!(page.next_cursor.as_deref(), Some("next"));
	let (_, body) = handle.await.unwrap();
	assert_eq!(
		body,
		json!({"query":{"__className__":"TransactionQuery", "entityId":"e", "accountId":"a", "uncategorizedOnly":false, "limit":50}})
	);

	let input = TransactionInput::new(
		"a".into(),
		"2026-01-01T00:00:00.000Z".into(),
		-123,
		"Lunch".into(),
		vec![TransactionLineInput::new(-123, Some("envelope".into()))],
	);
	let (url, handle) = server(200, &response["items"][0].to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	client.create_transaction("token", &input).await.unwrap();
	let (headers, body) = handle.await.unwrap();
	assert!(headers.starts_with("POST /api/transaction/create "));
	assert_eq!(
		body,
		json!({"input":{"__className__":"TransactionInput", "accountId":"a", "date":"2026-01-01T00:00:00.000Z", "amountMinor":-123, "description":"Lunch", "status":"uncleared", "lines":[{"__className__":"TransactionLineInput", "amountMinor":-123, "envelopeId":"envelope"}]}})
	);
}

#[tokio::test]
async fn tax_report_uses_serverpod_year_and_preserves_minor_units() {
	let report = json!({"jurisdiction":"GB","startYear":2026,"yearLabel":"2026/27","yearStart":"2026-04-06T00:00:00.000Z","yearEnd":"2027-04-06T00:00:00.000Z","currencyCode":"GBP","totalLiabilityMinor":9007199254740993_i64,"alreadyPaidMinor":0,"balanceDueMinor":9007199254740993_i64,"maturity":"preview","lines":[{"label":"Profit","amountMinor":12345,"reportReference":"CT600 155"}],"liabilities":[{"label":"Corporation Tax","amountMinor":12345}],"caveats":[{"text":"Check this","announced":false}],"uncategorizedCount":1});
	let (url, capture) = server(200, &report.to_string()).await;
	let result = Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.tax_report("token", "entity-id", Some(2026))
		.await
		.unwrap();
	assert_eq!(result.total_liability_minor, 9_007_199_254_740_993);
	assert_eq!(
		result.lines[0].report_reference.as_deref(),
		Some("CT600 155")
	);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/tax/getReport "));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer token")
	);
	assert_eq!(body, json!({"entityId":"entity-id","startYear":2026}));
}

#[tokio::test]
async fn missing_tax_profile_is_a_null_response() {
	let (url, capture) = server(200, "null").await;
	assert!(
		Client::new(Environment::Dev, Some(&url))
			.unwrap()
			.tax_profile("token", "entity-id")
			.await
			.unwrap()
			.is_none()
	);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/tax/getProfile "));
	assert_eq!(body, json!({"entityId":"entity-id"}));
}

#[tokio::test]
async fn save_tax_profile_uses_entity_scoped_generated_arguments() {
	let response = json!({"entityId":"entity-id","profileJson":"{\"jurisdiction\":\"GB\",\"entityKind\":\"company\",\"associatedCompanies\":2}","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"});
	let (url, capture) = server(200, &response.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let profile = r#"{"jurisdiction":"GB","entityKind":"company","associatedCompanies":2}"#;
	client
		.save_tax_profile("token", "entity-id", "GB", "company", profile)
		.await
		.unwrap();
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/tax/saveProfile "));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer token")
	);
	assert_eq!(
		body,
		json!({"entityId":"entity-id","jurisdiction":"GB","entityKind":"company","profileJson":profile})
	);
}

#[tokio::test]
async fn personal_tax_profile_save_keeps_nullable_and_loan_answers() {
	let profile = r#"{"jurisdiction":"GB","entityKind":"individual","taxResident":false,"studentLoanPlan":"plan2","postgraduateLoan":true}"#;
	let response = json!({"entityId":"personal-id","profileJson":profile});
	let (url, capture) = server(200, &response.to_string()).await;
	Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.save_tax_profile("token", "personal-id", "GB", "individual", profile)
		.await
		.unwrap();
	let (_, body) = capture.await.unwrap();
	assert_eq!(
		body,
		json!({"entityId":"personal-id","jurisdiction":"GB","entityKind":"individual","profileJson":profile})
	);
}

#[tokio::test]
async fn tax_profile_rejects_response_for_another_entity() {
	let response = json!({"entityId":"other", "profileJson":"{}"});
	let (url, capture) = server(200, &response.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert!(matches!(
		client.tax_profile("token", "entity-id").await,
		Err(openbudget_serverpod_client::Error::InvalidPayload)
	));
	capture.await.unwrap();
}

#[tokio::test]
async fn transfer_accounts_use_the_authenticated_list_all_endpoint() {
	let response = json!([{
		"id": "bank", "entityId": "owned", "name": "Bank", "kind": "checking",
		"currencyCode": "JPY", "balanceSource": "transactions", "balanceMinor": 500,
		"onBudget": true, "closedAt": null
	}]);
	let (url, handle) = server(200, &response.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let accounts = client.list_all_accounts("synthetic").await.unwrap();
	assert_eq!(accounts[0].entity_id, "owned");
	assert_eq!(accounts[0].currency_code, "JPY");
	let (headers, body) = handle.await.unwrap();
	assert!(headers.starts_with("POST /api/account/listAll "));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer synthetic")
	);
	assert_eq!(body, json!({}));
}

#[tokio::test]
async fn transfer_posts_each_receipt_mode_and_decodes_both_linked_legs() {
	use openbudget_serverpod_client::TransferInput;
	use openbudget_serverpod_client::TransferReceipt;

	let date = "2026-11-30T00:00:00.000Z";
	for (receipt, currency, received, market) in [
		(TransferReceipt::SameCurrency, "JPY", 123, false),
		(TransferReceipt::Explicit(2_500), "KWD", 2_500, false),
		(TransferReceipt::MarketRate, "KWD", 2_750, true),
	] {
		let payload = json!([
			{"transaction":{"id":"from-leg","accountId":"source","date":date,"amountMinor":-123},
			 "accountCurrencyCode":"JPY","accountName":"Source","transferPeer":{"accountName":"Destination"}},
			{"transaction":{"id":"to-leg","accountId":"destination","date":date,"amountMinor":received,"description":null},
			 "accountCurrencyCode":currency,"accountName":"Destination","transferPeer":{"accountName":"Source"}}
		]);
		let mut input = TransferInput::new(
			"source".into(),
			"destination".into(),
			date.into(),
			123,
			receipt,
		);
		input.memo = Some("test memo".into());
		let (url, handle) = server(200, &payload.to_string()).await;
		let client = Client::new(Environment::Dev, Some(&url)).unwrap();
		let [outflow, inflow] = client.create_transfer("synthetic", &input).await.unwrap();
		assert_eq!(outflow.transaction.amount_minor, -123);
		assert_eq!(outflow.transfer_peer.unwrap().account_name, "Destination");
		assert_eq!(inflow.transaction.amount_minor, received);
		assert_eq!(inflow.account_currency_code, currency);
		assert_eq!(inflow.transaction.description, None);

		let (headers, body) = handle.await.unwrap();
		assert!(headers.starts_with("POST /api/transaction/createTransfer "));
		assert!(
			headers
				.to_lowercase()
				.contains("authorization: bearer synthetic")
		);
		let mut expected = json!({"input": {
			"__className__": "TransferInput", "fromAccountId": "source",
			"toAccountId": "destination", "date": date, "fromAmountMinor": 123,
			"useMarketRate": market, "memo": "test memo", "status": "uncleared"
		}});
		if let TransferReceipt::Explicit(amount) = receipt {
			expected["input"]["toAmountMinor"] = json!(amount);
		}
		assert_eq!(body, expected);
	}
}

#[tokio::test]
async fn transfer_keeps_missing_rate_actionable_and_rejects_partial_success() {
	use openbudget_serverpod_client::TransferInput;
	use openbudget_serverpod_client::TransferReceipt;

	let mut input = TransferInput::new(
		"source".into(),
		"destination".into(),
		"2026-11-30T00:00:00.000Z".into(),
		123,
		TransferReceipt::MarketRate,
	);
	input.envelope_id = Some("source-envelope".into());
	let (url, handle) = server(
		400,
		r#"{"className":"FxRateUnavailableException","data":{"__className__":"FxRateUnavailableException"}}"#,
	)
	.await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert!(matches!(
		client.create_transfer("synthetic", &input).await,
		Err(Error::Server {
			status: 400,
			exception: Some(ServerException::FxRateUnavailable)
		})
	));
	assert_eq!(
		handle.await.unwrap().1["input"]["envelopeId"],
		"source-envelope"
	);

	let (url, _) = server(200, "[]").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert!(matches!(
		client.create_transfer("synthetic", &input).await,
		Err(Error::InvalidPayload)
	));
}

#[tokio::test]
async fn spending_sends_grouping_by_name_and_reads_nullable_wire_fields() {
	use openbudget_serverpod_client::ReportGrouping;

	let response = r#"[
		{"__className__":"SpendingRow","groupId":"a5a3c27b-3353-4584-8f95-69531050d5b8","month":202611,"name":"Food","outflowMinor":-9007199254740991,"inflowMinor":99,"transactionCount":2},
		{"__className__":"SpendingRow","name":"No category","outflowMinor":-1,"inflowMinor":0,"transactionCount":1}
	]"#;
	let (url, capture) = server(200, response).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let rows = client
		.report_spending(
			"test-token",
			"entity",
			202610,
			202611,
			ReportGrouping::Category,
			true,
		)
		.await
		.unwrap();

	assert_eq!(
		rows[0].group_id.as_deref(),
		Some("a5a3c27b-3353-4584-8f95-69531050d5b8")
	);
	assert_eq!(rows[0].month, Some(202611));
	assert_eq!(rows[0].outflow_minor, -9_007_199_254_740_991);
	assert_eq!(rows[0].inflow_minor, 99);
	assert_eq!(rows[0].transaction_count, 2);
	assert_eq!(rows[1].group_id, None);
	assert_eq!(rows[1].month, None);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/report/spending HTTP/1.1"));
	assert!(
		headers
			.to_ascii_lowercase()
			.contains("authorization: bearer test-token\r\n")
	);
	assert_eq!(
		body,
		json!({
			"entityId":"entity", "fromMonth":202610, "toMonth":202611, "grouping":"category", "byMonth":true
		})
	);
}

#[tokio::test]
async fn month_summaries_read_the_budget_summary_wire_shape_and_signed_units() {
	let response = r#"[{"__className__":"BudgetMonthSummary","month":202611,"incomeMinor":9007199254740991,
		"uncategorizedMinor":-123,"fxDifferenceMinor":-4,"allocatedMinor":200,"activityMinor":-100,
		"overspentLastMonthMinor":5,"assignedInFutureMinor":6,"readyToAssignMinor":-10,"availableMinor":100}]"#;
	let (url, capture) = server(200, response).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let months = client
		.report_month_summaries("test-token", "entity", 202611, 202611)
		.await
		.unwrap();
	let month = &months[0];

	assert_eq!(month.month, 202611);
	assert_eq!(month.income_minor, 9_007_199_254_740_991);
	assert_eq!(month.uncategorized_minor, -123);
	assert_eq!(month.fx_difference_minor, -4);
	assert_eq!(month.allocated_minor, 200);
	assert_eq!(month.activity_minor, -100);
	assert_eq!(month.overspent_last_month_minor, 5);
	assert_eq!(month.assigned_in_future_minor, 6);
	assert_eq!(month.ready_to_assign_minor, -10);
	assert_eq!(month.available_minor, 100);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/report/monthSummaries HTTP/1.1"));
	assert!(
		headers
			.to_ascii_lowercase()
			.contains("authorization: bearer test-token\r\n")
	);
	assert_eq!(
		body,
		json!({"entityId":"entity", "fromMonth":202611, "toMonth":202611})
	);
}

async fn wire_call<T>(
	path: &str,
	token: Option<&str>,
	request: Value,
	response: Value,
	call: impl AsyncFn(&Client) -> Result<T, Error>,
) -> T {
	wire_call_with_rejection(
		path,
		token,
		request,
		response,
		(
			json!({
				"className": "ValidationException",
				"data": {"__className__": "ValidationException", "message": "Rejected"},
			}),
			ServerException::Validation,
		),
		call,
	)
	.await
}

async fn wire_call_with_rejection<T>(
	path: &str,
	token: Option<&str>,
	request: Value,
	response: Value,
	rejection: (Value, ServerException),
	call: impl AsyncFn(&Client) -> Result<T, Error>,
) -> T {
	let mut success = None;

	for (status, reply) in [(200, response), (400, rejection.0)] {
		let (url, capture) = server(status, &reply.to_string()).await;
		let client = Client::new(Environment::Dev, Some(&url)).unwrap();
		let result = call(&client).await;
		let (headers, body) = capture.await.unwrap();
		assert!(
			headers.starts_with(&format!("POST /api/{path} ")),
			"{headers}"
		);
		let authorization = headers.lines().find_map(|line| {
			let (name, value) = line.split_once(':')?;
			name.eq_ignore_ascii_case("authorization")
				.then(|| value.trim())
		});
		let expected_authorization = token.map(|token| format!("Bearer {token}"));
		assert_eq!(authorization, expected_authorization.as_deref());
		assert_eq!(body, request, "request for {path}");

		if status == 200 {
			success = Some(result.unwrap());
		} else {
			assert!(
				matches!(
					result,
					Err(Error::Server {
						status: 400,
						exception: Some(exception),
					}) if exception == rejection.1
				),
				"error for {path}"
			);
		}
	}

	success.unwrap()
}

fn round_trip<T: serde::de::DeserializeOwned + serde::Serialize>(wire: Value) -> T {
	let decoded: T = serde_json::from_value(wire.clone()).unwrap();
	assert_eq!(serde_json::to_value(&decoded).unwrap(), wire);
	decoded
}

const TX_ID: &str = "01951234-0000-7000-8000-000000000001";
const ACCOUNT_ID: &str = "01951234-0000-7000-8000-000000000002";
const ENTITY_ID: &str = "01951234-0000-7000-8000-000000000003";
const ENVELOPE_ID: &str = "01951234-0000-7000-8000-000000000004";
const PAYEE_ID: &str = "01951234-0000-7000-8000-000000000005";
const PEER_ID: &str = "01951234-0000-7000-8000-000000000006";
const PEER_ACCOUNT_ID: &str = "01951234-0000-7000-8000-000000000007";
const TRANSFER_ID: &str = "01951234-0000-7000-8000-000000000008";
const DATE: &str = "2026-11-01T00:00:00.000Z";

fn full_transaction() -> Value {
	json!({
		"__className__": "TransactionView",
		"transaction": {
			"__className__": "Transaction", "id": TX_ID, "entityId": ENTITY_ID,
			"accountId": ACCOUNT_ID, "date": DATE, "amountMinor": -1200, "baseAmountMinor": -960,
			"fxRate": "0.8000", "fxRateDate": DATE, "fxRateSource": "manual", "kind": "standard",
			"status": "cleared", "flag": "blue", "payeeId": PAYEE_ID, "description": "Shop",
			"memo": "Header memo", "revision": 3, "createdAt": DATE, "updatedAt": DATE,
		},
		"lines": [{
			"__className__": "TransactionLine", "transactionId": TX_ID,
			"amountMinor": -1200, "baseAmountMinor": -960, "envelopeId": ENVELOPE_ID,
			"ledgerAccountId": PEER_ID, "taxCategoryCode": "materials", "businessUsePercent": 50,
			"salesTaxMinor": -200, "memo": "Line memo", "sortOrder": 0,
		}],
		"accountCurrencyCode": "EUR", "accountName": "Current", "payeeName": "Shop",
	})
}

#[tokio::test]
async fn transaction_detail_and_search_read_the_generated_models() {
	use openbudget_serverpod_client::FxRateSource;
	use openbudget_serverpod_client::TransactionFlag;
	use openbudget_serverpod_client::TransactionQuery;
	use openbudget_serverpod_client::TransactionStatus;

	let response = full_transaction();
	let tx = wire_call(
		"transaction/get",
		Some("token"),
		json!({"transactionId": TX_ID}),
		response.clone(),
		async |client| client.get_transaction("token", TX_ID).await,
	)
	.await;
	assert_eq!(tx.transaction.status, Some(TransactionStatus::Cleared));
	assert_eq!(tx.transaction.flag, Some(TransactionFlag::Blue));
	assert_eq!(tx.transaction.payee_id.as_deref(), Some(PAYEE_ID));
	assert_eq!(tx.payee_name.as_deref(), Some("Shop"));
	assert_eq!(tx.transaction.memo.as_deref(), Some("Header memo"));
	assert_eq!(tx.transaction.base_amount_minor, Some(-960));
	assert_eq!(tx.transaction.fx_rate.as_deref(), Some("0.8000"));
	assert_eq!(tx.transaction.fx_rate_date.as_deref(), Some(DATE));
	assert_eq!(tx.transaction.fx_rate_source, Some(FxRateSource::Manual));
	assert_eq!(tx.lines[0].envelope_id.as_deref(), Some(ENVELOPE_ID));
	assert_eq!(tx.lines[0].amount_minor, Some(-1200));
	assert_eq!(tx.lines[0].business_use_percent, Some(50));
	assert_eq!(tx.lines[0].sales_tax_minor, Some(-200));
	assert_eq!(tx.lines[0].memo.as_deref(), Some("Line memo"));

	let mut query = TransactionQuery::new(ENTITY_ID);
	assert_eq!(
		serde_json::to_value(&query).unwrap(),
		json!({
			"__className__": "TransactionQuery", "entityId": ENTITY_ID, "uncategorizedOnly": false, "limit": 50,
		})
	);
	query.account_id = Some(ACCOUNT_ID.into());
	query.envelope_id = Some(ENVELOPE_ID.into());
	query.payee_id = Some(PAYEE_ID.into());
	query.from_date = Some(DATE.into());
	query.to_date = Some(DATE.into());
	query.status = Some(TransactionStatus::Reconciled);
	query.uncategorized_only = true;
	query.search = Some("Shop".into());
	query.limit = 12;
	query.cursor = Some("opaque-cursor".into());
	let query_wire = json!({
		"__className__": "TransactionQuery", "entityId": ENTITY_ID, "accountId": ACCOUNT_ID,
		"envelopeId": ENVELOPE_ID, "payeeId": PAYEE_ID, "fromDate": DATE, "toDate": DATE,
		"status": "reconciled", "uncategorizedOnly": true, "search": "Shop", "limit": 12,
		"cursor": "opaque-cursor",
	});
	let _: TransactionQuery = round_trip(query_wire.clone());
	let page = wire_call(
		"transaction/list",
		Some("token"),
		json!({"query": query_wire}),
		json!({"__className__": "TransactionPage", "items": [response], "nextCursor": "next-cursor"}),
		async |client| client.list_transactions("token", &query).await,
	)
	.await;
	assert_eq!(page.items[0].transaction.id.as_deref(), Some(TX_ID));
	assert_eq!(page.next_cursor.as_deref(), Some("next-cursor"));
}

#[tokio::test]
async fn transaction_update_and_delete_use_the_generated_arguments() {
	use openbudget_serverpod_client::TransactionFlag;
	use openbudget_serverpod_client::TransactionInput;
	use openbudget_serverpod_client::TransactionLineInput;
	use openbudget_serverpod_client::TransactionStatus;

	let mut line = TransactionLineInput::new(-1200, Some(ENVELOPE_ID.into()));
	line.ledger_account_id = Some(PEER_ID.into());
	line.tax_category_code = Some("materials".into());
	line.business_use_percent = Some(50);
	line.sales_tax_minor = Some(-200);
	line.memo = Some("Line memo".into());
	let mut input = TransactionInput::new(
		ACCOUNT_ID.into(),
		DATE.into(),
		-1200,
		"Shop".into(),
		vec![line],
	)
	.with_status(TransactionStatus::Cleared);
	input.fx_rate = Some("0.8000".into());
	input.payee_id = Some(PAYEE_ID.into());
	input.memo = Some("Header memo".into());
	input.flag = Some(TransactionFlag::Blue);
	let tx = wire_call(
		"transaction/update",
		Some("token"),
		json!({
			"transactionId": TX_ID,
			"input": {
				"__className__": "TransactionInput", "accountId": ACCOUNT_ID, "date": DATE,
				"amountMinor": -1200, "fxRate": "0.8000", "payeeId": PAYEE_ID, "description": "Shop",
				"memo": "Header memo", "status": "cleared", "flag": "blue",
				"lines": [{
					"__className__": "TransactionLineInput", "amountMinor": -1200,
					"envelopeId": ENVELOPE_ID, "ledgerAccountId": PEER_ID, "taxCategoryCode": "materials",
					"businessUsePercent": 50, "salesTaxMinor": -200, "memo": "Line memo",
				}],
			},
		}),
		full_transaction(),
		async |client| client.update_transaction("token", TX_ID, &input).await,
	)
	.await;
	assert_eq!(tx.transaction.revision, 3);

	wire_call(
		"transaction/delete",
		Some("token"),
		json!({"transactionId": TX_ID}),
		Value::Null,
		async |client| client.delete_transaction("token", TX_ID).await,
	)
	.await;
}

#[tokio::test]
async fn transaction_bulk_metadata_updates_return_changed_counts() {
	use openbudget_serverpod_client::ClearanceStatus;
	use openbudget_serverpod_client::TransactionFlag;

	for (status, wire) in [
		(ClearanceStatus::Cleared, "cleared"),
		(ClearanceStatus::Uncleared, "uncleared"),
	] {
		assert_eq!(
			wire_call(
				"transaction/setStatus",
				Some("token"),
				json!({"transactionIds": [TX_ID, PEER_ID], "status": wire}),
				json!(2),
				async |client| {
					client
						.set_transaction_status("token", &[TX_ID, PEER_ID], status)
						.await
				},
			)
			.await,
			2,
		);
	}

	for (flag, wire) in [
		(Some(TransactionFlag::Blue), json!("blue")),
		(None, Value::Null),
	] {
		assert_eq!(
			wire_call(
				"transaction/setFlag",
				Some("token"),
				json!({"transactionIds": [TX_ID, PEER_ID], "flag": wire}),
				json!(1),
				async |client| {
					client
						.set_transaction_flag("token", &[TX_ID, PEER_ID], flag)
						.await
				},
			)
			.await,
			1,
		);
	}
}

#[tokio::test]
async fn update_transfer_reads_two_linked_legs() {
	use openbudget_serverpod_client::TransactionStatus;
	use openbudget_serverpod_client::TransferInput;
	use openbudget_serverpod_client::TransferReceipt;

	let mut input = TransferInput::new(
		ACCOUNT_ID.into(),
		PEER_ACCOUNT_ID.into(),
		DATE.into(),
		1200,
		TransferReceipt::Explicit(960),
	);
	input.memo = Some("Moved".into());
	input.status = TransactionStatus::Cleared;
	let mut outgoing = full_transaction();
	outgoing["transferPeer"] = json!({
		"__className__": "TransferPeerView", "transferId": TRANSFER_ID, "transactionId": PEER_ID,
		"accountId": PEER_ACCOUNT_ID, "accountName": "Savings", "entityId": ENTITY_ID,
		"amountMinor": 960, "currencyCode": "GBP",
	});
	let mut incoming = full_transaction();
	incoming["transaction"]["id"] = json!(PEER_ID);
	incoming["transaction"]["accountId"] = json!(PEER_ACCOUNT_ID);
	incoming["transaction"]["amountMinor"] = json!(960);
	let [outgoing, incoming] = wire_call(
		"transaction/updateTransfer",
		Some("token"),
		json!({
			"transferId": TRANSFER_ID,
			"input": {
				"__className__": "TransferInput", "fromAccountId": ACCOUNT_ID,
				"toAccountId": PEER_ACCOUNT_ID, "date": DATE, "fromAmountMinor": 1200,
				"toAmountMinor": 960, "useMarketRate": false, "memo": "Moved", "status": "cleared",
			},
		}),
		json!([outgoing, incoming]),
		async |client| client.update_transfer("token", TRANSFER_ID, &input).await,
	)
	.await;
	let peer = outgoing.transfer_peer.unwrap();
	assert_eq!(peer.transfer_id.as_deref(), Some(TRANSFER_ID));
	assert_eq!(peer.transaction_id, incoming.transaction.id);
	assert_eq!(peer.account_id, Some(incoming.transaction.account_id));
	assert_eq!(peer.amount_minor, Some(incoming.transaction.amount_minor));
	assert_eq!(peer.currency_code.as_deref(), Some("GBP"));
}

#[tokio::test]
async fn reconciliation_reads_difference_and_optional_adjustment() {
	use openbudget_serverpod_client::ReconcileResult;

	for (adjust, count) in [(false, 0), (true, 3)] {
		let mut response = json!({
			"__className__": "ReconcileResult", "clearedBalanceMinor": -1200,
			"differenceMinor": 200, "reconciledCount": count,
		});
		if adjust {
			response["adjustmentTransactionId"] = json!(TX_ID);
		}
		let _: ReconcileResult = round_trip(response.clone());
		let result = wire_call(
			"transaction/reconcile",
			Some("token"),
			json!({
				"accountId": ACCOUNT_ID, "statementDate": DATE,
				"statementBalanceMinor": -1000, "createAdjustment": adjust,
			}),
			response,
			async |client| {
				client
					.reconcile("token", ACCOUNT_ID, DATE, -1000, adjust)
					.await
			},
		)
		.await;
		assert_eq!(result.cleared_balance_minor, -1200);
		assert_eq!(result.difference_minor, 200);
		assert_eq!(
			result.adjustment_transaction_id.as_deref(),
			adjust.then_some(TX_ID)
		);
		assert_eq!(result.reconciled_count, count);
	}
}

#[test]
fn transaction_enums_round_trip_generated_names() {
	use openbudget_serverpod_client::ClearanceStatus;
	use openbudget_serverpod_client::FxRateSource;
	use openbudget_serverpod_client::TransactionFlag;
	use openbudget_serverpod_client::TransactionKind;
	use openbudget_serverpod_client::TransactionStatus;

	for wire in ["uncleared", "cleared", "reconciled"] {
		let _: TransactionStatus = round_trip(json!(wire));
	}
	for wire in ["uncleared", "cleared"] {
		let _: ClearanceStatus = round_trip(json!(wire));
	}
	for wire in ["red", "orange", "yellow", "green", "blue", "purple"] {
		let _: TransactionFlag = round_trip(json!(wire));
	}
	for wire in [
		"standard",
		"openingBalance",
		"balanceAdjustment",
		"fxRevaluation",
	] {
		let _: TransactionKind = round_trip(json!(wire));
	}
	for wire in ["identity", "market", "implied", "manual"] {
		let _: FxRateSource = round_trip(json!(wire));
	}
}

const CATEGORY_ID: &str = "01951234-0000-7000-8000-000000000009";
const OTHER_CATEGORY_ID: &str = "01951234-0000-7000-8000-000000000010";
const GOAL_ID: &str = "01951234-0000-7000-8000-000000000011";

fn category_wire() -> Value {
	json!({
		"__className__": "Category", "id": CATEGORY_ID, "entityId": ENTITY_ID,
		"name": "Fixed costs", "sortOrder": 0, "isHidden": false, "createdAt": DATE, "updatedAt": DATE,
	})
}

fn envelope_wire() -> Value {
	json!({
		"__className__": "Envelope", "id": ENVELOPE_ID, "entityId": ENTITY_ID,
		"categoryId": CATEGORY_ID, "name": "Food", "sortOrder": 0, "isHidden": false,
		"createdAt": DATE, "updatedAt": DATE,
	})
}

fn goal_wire(kind: &str, target_date: Option<&str>) -> Value {
	let mut goal = json!({
		"__className__": "EnvelopeGoal", "id": GOAL_ID, "entityId": ENTITY_ID,
		"envelopeId": ENVELOPE_ID, "kind": kind, "amountMinor": 18000,
		"createdAt": DATE, "updatedAt": DATE,
	});

	if let Some(date) = target_date {
		goal["targetDate"] = json!(date);
	}

	goal
}

#[tokio::test]
async fn category_calls_use_group_ids_and_exact_order() {
	let category = category_wire();
	let created = wire_call(
		"category/create",
		Some("token"),
		json!({"entityId": ENTITY_ID, "name": "Fixed costs"}),
		category.clone(),
		async |client| {
			client
				.create_category("token", ENTITY_ID, "Fixed costs")
				.await
		},
	)
	.await;
	assert_eq!(created.name, "Fixed costs");

	let mut hidden = category.clone();
	hidden["isHidden"] = json!(true);
	hidden["name"] = json!("Bills");
	let listed = wire_call(
		"category/list",
		Some("token"),
		json!({"entityId": ENTITY_ID}),
		json!([hidden]),
		async |client| client.list_categories("token", ENTITY_ID).await,
	)
	.await;
	assert!(listed[0].is_hidden);

	let fetched = wire_call(
		"category/get",
		Some("token"),
		json!({"categoryId": CATEGORY_ID}),
		category.clone(),
		async |client| client.get_category("token", CATEGORY_ID).await,
	)
	.await;
	assert_eq!(fetched.id.as_deref(), Some(CATEGORY_ID));

	let updated = wire_call(
		"category/update",
		Some("token"),
		json!({"categoryId": CATEGORY_ID, "name": "Bills", "isHidden": true}),
		hidden.clone(),
		async |client| {
			client
				.update_category("token", CATEGORY_ID, Some("Bills"), Some(true))
				.await
		},
	)
	.await;
	assert_eq!(updated.name, "Bills");
	assert!(updated.is_hidden);

	let mut other = category.clone();
	other["id"] = json!(OTHER_CATEGORY_ID);
	hidden["sortOrder"] = json!(1);
	let reordered = wire_call(
		"category/reorder",
		Some("token"),
		json!({"entityId": ENTITY_ID, "categoryIds": [OTHER_CATEGORY_ID, CATEGORY_ID]}),
		json!([other, hidden]),
		async |client| {
			client
				.reorder_categories("token", ENTITY_ID, &[OTHER_CATEGORY_ID, CATEGORY_ID])
				.await
		},
	)
	.await;
	assert_eq!(reordered[0].id.as_deref(), Some(OTHER_CATEGORY_ID));
	assert_eq!(reordered[1].sort_order, 1);

	wire_call(
		"category/delete",
		Some("token"),
		json!({"categoryId": CATEGORY_ID}),
		Value::Null,
		async |client| client.delete_category("token", CATEGORY_ID).await,
	)
	.await;
}

#[tokio::test]
async fn envelope_calls_cover_move_hide_order_and_reassignment() {
	use openbudget_serverpod_client::CreateEnvelope;
	use openbudget_serverpod_client::UpdateEnvelope;

	let mut envelope = envelope_wire();
	envelope["note"] = json!("Weekly");
	let create = CreateEnvelope {
		category_id: CATEGORY_ID,
		name: "Food",
		note: Some("Weekly"),
		tax_category_code: None,
	};
	let created = wire_call(
		"envelope/create",
		Some("token"),
		json!({"categoryId": CATEGORY_ID, "name": "Food", "note": "Weekly", "taxCategoryCode": null}),
		envelope.clone(),
		async |client| client.create_envelope("token", &create).await,
	)
	.await;
	assert_eq!(created.note.as_deref(), Some("Weekly"));

	let fetched = wire_call(
		"envelope/get",
		Some("token"),
		json!({"envelopeId": ENVELOPE_ID}),
		envelope,
		async |client| client.get_envelope("token", ENVELOPE_ID).await,
	)
	.await;
	assert_eq!(fetched.category_id, CATEGORY_ID);

	let mut update = UpdateEnvelope::new(ENVELOPE_ID);
	update.category_id = Some(OTHER_CATEGORY_ID);
	update.is_hidden = Some(true);
	update.name = Some("Groceries");
	update.note = Some("");
	update.clear_tax_category_code = Some(true);
	update.clear_default_ledger_account = Some(true);
	let mut moved = envelope_wire();
	moved["categoryId"] = json!(OTHER_CATEGORY_ID);
	moved["isHidden"] = json!(true);
	moved["name"] = json!("Groceries");
	let updated = wire_call(
		"envelope/update",
		Some("token"),
		json!({
			"envelopeId": ENVELOPE_ID, "categoryId": OTHER_CATEGORY_ID, "name": "Groceries", "note": "",
			"isHidden": true, "taxCategoryCode": null, "clearTaxCategoryCode": true,
			"defaultLedgerAccountId": null, "clearDefaultLedgerAccount": true,
		}),
		moved.clone(),
		async |client| client.update_envelope("token", &update).await,
	)
	.await;
	assert_eq!(updated.category_id, OTHER_CATEGORY_ID);
	assert!(updated.is_hidden);
	assert!(updated.note.is_none());

	let reordered = wire_call(
		"envelope/reorder",
		Some("token"),
		json!({"categoryId": OTHER_CATEGORY_ID, "envelopeIds": [ENVELOPE_ID]}),
		json!([moved]),
		async |client| {
			client
				.reorder_envelopes("token", OTHER_CATEGORY_ID, &[ENVELOPE_ID])
				.await
		},
	)
	.await;
	assert_eq!(reordered[0].id.as_deref(), Some(ENVELOPE_ID));

	wire_call(
		"envelope/delete",
		Some("token"),
		json!({"envelopeId": ENVELOPE_ID, "reassignToEnvelopeId": PEER_ID}),
		Value::Null,
		async |client| {
			client
				.delete_envelope("token", ENVELOPE_ID, Some(PEER_ID))
				.await
		},
	)
	.await;
}

#[tokio::test]
async fn envelope_goals_cover_each_kind_and_target_date() {
	use openbudget_serverpod_client::EnvelopeGoalKind;

	for (kind, wire, target) in [
		(EnvelopeGoalKind::TargetBalance, "targetBalance", None),
		(EnvelopeGoalKind::MonthlyFunding, "monthlyFunding", None),
		(EnvelopeGoalKind::TargetByDate, "targetByDate", Some(DATE)),
	] {
		assert_eq!(round_trip::<EnvelopeGoalKind>(json!(wire)), kind);
		let goal = wire_call(
			"envelopeGoal/upsert",
			Some("token"),
			json!({"envelopeId": ENVELOPE_ID, "kind": wire, "amountMinor": 18000, "targetDate": target}),
			goal_wire(wire, target),
			async |client| {
				client
					.upsert_envelope_goal("token", ENVELOPE_ID, kind, 18000, target)
					.await
			},
		)
		.await;
		assert_eq!(goal.kind, kind);
		assert_eq!(goal.amount_minor, 18000);
		assert_eq!(goal.target_date.as_deref(), target);
	}

	let goals = wire_call(
		"envelopeGoal/list",
		Some("token"),
		json!({"entityId": ENTITY_ID}),
		json!([goal_wire("monthlyFunding", None)]),
		async |client| client.list_envelope_goals("token", ENTITY_ID).await,
	)
	.await;
	assert_eq!(goals[0].envelope_id, ENVELOPE_ID);

	wire_call(
		"envelopeGoal/delete",
		Some("token"),
		json!({"goalId": GOAL_ID}),
		Value::Null,
		async |client| client.delete_envelope_goal("token", GOAL_ID).await,
	)
	.await;
}

#[tokio::test]
async fn allocation_batch_encodes_absolute_totals_and_reads_goal_and_carryover() {
	use openbudget_serverpod_client::AllocationInput;
	use openbudget_serverpod_client::EnvelopeGoalKind;

	let zero = json!({
		"__className__": "AllocationInput", "envelopeId": PEER_ID, "allocatedMinor": 0,
	});
	let replacement = json!({
		"__className__": "AllocationInput", "envelopeId": ENVELOPE_ID, "allocatedMinor": 12500,
	});
	let allocations = [
		AllocationInput {
			envelope_id: PEER_ID.into(),
			allocated_minor: 0,
		},
		AllocationInput {
			envelope_id: ENVELOPE_ID.into(),
			allocated_minor: 12500,
		},
	];
	let _: AllocationInput = round_trip(replacement.clone());
	let plan = wire_call(
		"budget/setAllocations",
		Some("token"),
		json!({"entityId": ENTITY_ID, "month": 202611, "allocations": [zero, replacement]}),
		json!({
			"__className__": "BudgetMonthView", "entityId": ENTITY_ID,
			"month": 202611, "currencyCode": "GBP",
			"summary": {
				"__className__": "BudgetMonthSummary", "month": 202611, "incomeMinor": 24000,
				"uncategorizedMinor": 0, "fxDifferenceMinor": 0, "allocatedMinor": 12500,
				"activityMinor": -1000, "overspentLastMonthMinor": 0, "assignedInFutureMinor": 0,
				"readyToAssignMinor": 11500, "availableMinor": 11800,
			},
			"categories": [category_wire()],
			"envelopes": [{
				"__className__": "EnvelopeMonthView", "envelope": envelope_wire(),
				"goal": goal_wire("monthlyFunding", None), "carryoverMinor": 300,
				"allocatedMinor": 12500, "activityMinor": -1000, "availableMinor": 11800,
				"goalUnderfundedMinor": 5500,
			}],
		}),
		async |client| {
			client
				.set_allocations("token", ENTITY_ID, 202611, &allocations)
				.await
		},
	)
	.await;
	let envelope = &plan.envelopes[0];
	assert_eq!(
		envelope.goal.as_ref().unwrap().kind,
		EnvelopeGoalKind::MonthlyFunding
	);
	assert_eq!(envelope.carryover_minor, 300);
	assert_eq!(envelope.allocated_minor, 12500);
	assert_eq!(envelope.goal_underfunded_minor, 5500);
	assert_eq!(plan.summary.ready_to_assign_minor, 11500);
}

#[tokio::test]
async fn payee_calls_manage_names_references_and_category_memory() {
	use openbudget_serverpod_client::Payee;

	let payee = json!({
		"__className__": "Payee", "id": PAYEE_ID, "entityId": ENTITY_ID,
		"name": "Corner shop", "createdAt": DATE,
	});
	let _: Payee = round_trip(payee.clone());

	let listed = wire_call(
		"payee/list",
		Some("token"),
		json!({"entityId": ENTITY_ID}),
		json!([payee]),
		async |client| client.list_payees("token", ENTITY_ID).await,
	)
	.await;
	assert_eq!(listed[0].name, "Corner shop");

	let created = wire_call(
		"payee/create",
		Some("token"),
		json!({"name": "Corner shop", "entityId": ENTITY_ID}),
		payee.clone(),
		async |client| client.create_payee("token", ENTITY_ID, "Corner shop").await,
	)
	.await;
	assert_eq!(created.created_at, DATE);

	let fetched = wire_call(
		"payee/get",
		Some("token"),
		json!({"payeeId": PAYEE_ID}),
		payee.clone(),
		async |client| client.get_payee("token", PAYEE_ID).await,
	)
	.await;
	assert_eq!(fetched.id.as_deref(), Some(PAYEE_ID));

	let mut renamed = payee;
	renamed["name"] = json!("Corner market");
	let changed = wire_call(
		"payee/update",
		Some("token"),
		json!({"payeeId": PAYEE_ID, "name": "Corner market"}),
		renamed.clone(),
		async |client| {
			client
				.rename_payee("token", PAYEE_ID, "Corner market")
				.await
		},
	)
	.await;
	assert_eq!(changed.name, "Corner market");

	for envelope in [Some(ENVELOPE_ID), None] {
		let remembered = wire_call(
			"payee/lastUsedEnvelopeId",
			Some("token"),
			json!({"payeeId": PAYEE_ID, "entityId": ENTITY_ID}),
			json!(envelope),
			async |client| {
				client
					.last_used_envelope_id("token", ENTITY_ID, PAYEE_ID)
					.await
			},
		)
		.await;
		assert_eq!(remembered.as_deref(), envelope);
	}

	let moved = wire_call(
		"payee/merge",
		Some("token"),
		json!({"sourcePayeeId": PAYEE_ID, "targetPayeeId": PEER_ID}),
		json!(3),
		async |client| client.merge_payees("token", PAYEE_ID, PEER_ID).await,
	)
	.await;
	assert_eq!(moved, 3);

	let deleted = wire_call(
		"payee/delete",
		Some("token"),
		json!({"payeeId": PAYEE_ID}),
		renamed,
		async |client| client.delete_payee("token", PAYEE_ID).await,
	)
	.await;
	assert_eq!(deleted.id.as_deref(), Some(PAYEE_ID));
}

fn account_wire() -> Value {
	json!({
		"__className__": "Account", "id": ACCOUNT_ID, "entityId": ENTITY_ID,
		"name": "Current", "kind": "checking", "currencyCode": "GBP",
		"balanceSource": "transactions", "balanceMinor": 12000, "onBudget": true,
		"institutionId": PEER_ID, "note": "Bills", "sortOrder": 0,
		"createdAt": DATE, "updatedAt": DATE,
	})
}

#[tokio::test]
async fn account_calls_cover_opening_balance_editing_and_lifecycle() {
	use openbudget_serverpod_client::AccountBalanceSource;
	use openbudget_serverpod_client::AccountDetails;
	use openbudget_serverpod_client::AccountKind;
	use openbudget_serverpod_client::CreateAccount;
	use openbudget_serverpod_client::UpdateAccount;

	let account = account_wire();
	let _: AccountDetails = round_trip(account.clone());
	let input = CreateAccount {
		entity_id: ENTITY_ID,
		name: "Current",
		kind: AccountKind::Checking,
		currency_code: "GBP",
		balance_source: Some(AccountBalanceSource::Transactions),
		on_budget: Some(true),
		opening_balance_minor: Some(12000),
		opening_date: Some(DATE),
		institution_id: Some(PEER_ID),
		note: Some("Bills"),
	};
	let created = wire_call(
		"account/create",
		Some("token"),
		json!({
			"entityId": ENTITY_ID, "name": "Current", "kind": "checking", "currencyCode": "GBP",
			"balanceSource": "transactions", "onBudget": true, "openingBalanceMinor": 12000,
			"openingDate": DATE, "institutionId": PEER_ID, "note": "Bills",
		}),
		account.clone(),
		async |client| client.create_account("token", &input).await,
	)
	.await;
	assert_eq!(created.account.balance_minor, 12000);
	assert_eq!(created.institution_id.as_deref(), Some(PEER_ID));

	let fetched = wire_call(
		"account/get",
		Some("token"),
		json!({"accountId": ACCOUNT_ID}),
		account.clone(),
		async |client| client.get_account("token", ACCOUNT_ID).await,
	)
	.await;
	assert_eq!(fetched.note.as_deref(), Some("Bills"));

	let mut input = UpdateAccount::new(ACCOUNT_ID);
	input.name = Some("Reserve");
	input.kind = Some(AccountKind::Savings);
	input.sort_order = Some(1);
	input.clear_institution = Some(true);
	input.note = Some("");
	let mut updated = account;
	updated["name"] = json!("Reserve");
	updated["kind"] = json!("savings");
	updated["sortOrder"] = json!(1);
	let fields = updated.as_object_mut().unwrap();
	fields.remove("institutionId");
	fields.remove("note");
	let changed = wire_call(
		"account/update",
		Some("token"),
		json!({
			"accountId": ACCOUNT_ID, "name": "Reserve", "kind": "savings", "onBudget": null,
			"institutionId": null, "clearInstitution": true, "note": "", "sortOrder": 1,
		}),
		updated.clone(),
		async |client| client.update_account("token", &input).await,
	)
	.await;
	assert_eq!(changed.account.name, "Reserve");
	assert!(changed.institution_id.is_none());
	assert!(changed.note.is_none());

	let mut other = account_wire();
	other["id"] = json!(PEER_ACCOUNT_ID);
	let ordered = wire_call(
		"account/reorder",
		Some("token"),
		json!({"entityId": ENTITY_ID, "accountIds": [PEER_ACCOUNT_ID, ACCOUNT_ID]}),
		json!([other, updated]),
		async |client| {
			client
				.reorder_accounts("token", ENTITY_ID, &[PEER_ACCOUNT_ID, ACCOUNT_ID])
				.await
		},
	)
	.await;
	assert_eq!(ordered[0].account.id.as_deref(), Some(PEER_ACCOUNT_ID));
	assert_eq!(ordered[1].sort_order, 1);

	updated["balanceMinor"] = json!(0);
	let mut closed = updated.clone();
	closed["closedAt"] = json!(DATE);
	let closed = wire_call(
		"account/close",
		Some("token"),
		json!({"accountId": ACCOUNT_ID}),
		closed,
		async |client| client.close_account("token", ACCOUNT_ID).await,
	)
	.await;
	assert_eq!(closed.account.closed_at.as_deref(), Some(DATE));

	let reopened = wire_call(
		"account/reopen",
		Some("token"),
		json!({"accountId": ACCOUNT_ID}),
		updated,
		async |client| client.reopen_account("token", ACCOUNT_ID).await,
	)
	.await;
	assert!(reopened.account.closed_at.is_none());

	wire_call(
		"account/delete",
		Some("token"),
		json!({"accountId": ACCOUNT_ID}),
		Value::Null,
		async |client| client.delete_account("token", ACCOUNT_ID).await,
	)
	.await;
}

#[tokio::test]
async fn account_balance_and_valuation_calls_read_generated_views() {
	use openbudget_serverpod_client::AccountBalancesView;
	use openbudget_serverpod_client::AccountValuation;
	use openbudget_serverpod_client::ValuationSource;

	let balances = json!({
		"__className__": "AccountBalancesView", "accountId": ACCOUNT_ID, "currencyCode": "GBP",
		"balanceMinor": 530, "clearedMinor": 600, "unclearedMinor": -70,
		"reportedBalanceMinor": 605, "reportedBalanceAt": DATE, "reconciledThroughDate": DATE,
	});
	let _: AccountBalancesView = round_trip(balances.clone());
	let result = wire_call(
		"account/getBalances",
		Some("token"),
		json!({"accountId": ACCOUNT_ID}),
		balances,
		async |client| client.account_balances("token", ACCOUNT_ID).await,
	)
	.await;
	assert_eq!(result.balance_minor, 530);
	assert_eq!(result.cleared_minor, 600);
	assert_eq!(result.uncleared_minor, -70);
	assert_eq!(result.reported_balance_minor, Some(605));
	assert_eq!(result.reported_balance_at.as_deref(), Some(DATE));
	assert_eq!(result.reconciled_through_date.as_deref(), Some(DATE));

	let valuation = json!({
		"__className__": "AccountValuation", "id": TX_ID, "accountId": ACCOUNT_ID,
		"valuationDate": DATE, "valueMinor": -8200, "source": "manual", "note": "Statement",
		"createdAt": DATE, "updatedAt": DATE,
	});
	let _: AccountValuation = round_trip(valuation.clone());
	let entries = wire_call(
		"account/listValuations",
		Some("token"),
		json!({"accountId": ACCOUNT_ID}),
		json!([valuation]),
		async |client| client.list_account_valuations("token", ACCOUNT_ID).await,
	)
	.await;
	assert_eq!(entries[0].value_minor, -8200);

	let updated = wire_call(
		"account/setValuation",
		Some("token"),
		json!({
			"accountId": ACCOUNT_ID, "valuationDate": DATE, "valueMinor": -8200, "note": "Statement",
		}),
		valuation,
		async |client| {
			client
				.set_account_valuation("token", ACCOUNT_ID, DATE, -8200, Some("Statement"))
				.await
		},
	)
	.await;
	assert_eq!(updated.source, ValuationSource::Manual);
	assert_eq!(updated.valuation_date, DATE);

	wire_call(
		"account/deleteValuation",
		Some("token"),
		json!({"valuationId": TX_ID}),
		Value::Null,
		async |client| client.delete_account_valuation("token", TX_ID).await,
	)
	.await;
}

#[test]
fn account_enums_round_trip_generated_names() {
	use openbudget_serverpod_client::AccountBalanceSource;
	use openbudget_serverpod_client::AccountKind;
	use openbudget_serverpod_client::ValuationSource;

	for wire in [
		"cash",
		"checking",
		"savings",
		"creditCard",
		"loan",
		"mortgage",
		"investment",
		"crypto",
		"property",
		"vehicle",
		"otherAsset",
		"otherLiability",
	] {
		let _: AccountKind = round_trip(json!(wire));
	}
	for wire in ["transactions", "valuations"] {
		let _: AccountBalanceSource = round_trip(json!(wire));
	}
	for wire in ["manual", "plaid", "wallet", "imported"] {
		let _: ValuationSource = round_trip(json!(wire));
	}
}

#[tokio::test]
async fn password_reset_sends_unauthenticated_code_flow_and_reads_provider_errors() {
	use openbudget_serverpod_client::PasswordResetReason;

	fn rejection(reason: &'static str, decoded: PasswordResetReason) -> (Value, ServerException) {
		let name = "serverpod_auth_idp.EmailAccountPasswordResetException";
		(
			json!({"className": name, "data": {"__className__": name, "reason": reason}}),
			ServerException::PasswordReset(decoded),
		)
	}

	let request = wire_call_with_rejection(
		"emailIdp/startPasswordReset",
		None,
		json!({"email": "user@example.invalid"}),
		json!(TX_ID),
		rejection("tooManyAttempts", PasswordResetReason::TooManyAttempts),
		async |client| client.start_password_reset("user@example.invalid").await,
	)
	.await;
	assert_eq!(request, TX_ID);

	let finish_token = wire_call_with_rejection(
		"emailIdp/verifyPasswordResetCode",
		None,
		json!({"passwordResetRequestId": TX_ID, "verificationCode": "012345"}),
		json!("reset-finish-token"),
		rejection("expired", PasswordResetReason::Expired),
		async |client| client.verify_password_reset_code(TX_ID, "012345").await,
	)
	.await;
	assert_eq!(finish_token, "reset-finish-token");

	wire_call_with_rejection(
		"emailIdp/finishPasswordReset",
		None,
		json!({
			"finishPasswordResetToken": "reset-finish-token", "newPassword": "example password",
		}),
		Value::Null,
		rejection("policyViolation", PasswordResetReason::PolicyViolation),
		async |client| {
			client
				.finish_password_reset(&finish_token, "example password")
				.await
		},
	)
	.await;

	for wire in [
		"expired",
		"invalid",
		"policyViolation",
		"tooManyAttempts",
		"unknown",
	] {
		let _: PasswordResetReason = round_trip(json!(wire));
	}
}

#[tokio::test]
async fn money_guide_proposals_list_apply_and_dismiss_with_typed_actions() {
	use openbudget_serverpod_client::AgentProposal;
	use openbudget_serverpod_client::AgentProposalKind;
	use openbudget_serverpod_client::AgentProposalPayload;
	use openbudget_serverpod_client::AgentProposalStatus;
	use openbudget_serverpod_client::ProposalEnvelopeTaxCategory;
	use openbudget_serverpod_client::ProposalMoveMoney;
	use openbudget_serverpod_client::ProposalTransactionTaxCategory;

	fn proposal_wire(kind: &str, payload: &Value) -> Value {
		json!({
			"__className__": "AgentProposal", "id": TX_ID, "userId": PEER_ID,
			"entityId": ENTITY_ID, "conversationId": PEER_ACCOUNT_ID, "kind": kind,
			"payloadJson": payload.to_string(), "summary": "Review the change",
			"status": "pending", "createdAt": DATE,
		})
	}

	let move_action = json!({
		"entityId": ENTITY_ID, "fromEnvelopeId": ENVELOPE_ID, "toEnvelopeId": PEER_ID,
		"amountMinor": 1700, "month": 202611, "reason": "Cover groceries",
	});
	let line_action = json!({
		"entityId": ENTITY_ID, "transactionLineId": PEER_ID, "code": "materials",
		"businessUsePercent": null, "reason": "Business purchase",
	});
	let envelope_action = json!({
		"entityId": ENTITY_ID, "envelopeId": ENVELOPE_ID, "code": "materials",
		"reason": "Business supplies",
	});
	let _: ProposalMoveMoney = round_trip(move_action.clone());
	let _: ProposalTransactionTaxCategory = round_trip(line_action.clone());
	let _: ProposalEnvelopeTaxCategory = round_trip(envelope_action.clone());

	let proposal = proposal_wire("moveMoney", &move_action);
	let line = proposal_wire("setTransactionTaxCategory", &line_action);
	let envelope = proposal_wire("setEnvelopeTaxCategory", &envelope_action);
	for wire in [&proposal, &line, &envelope] {
		let _: AgentProposal = round_trip(wire.clone());
	}

	let listed = wire_call(
		"agent/listProposals",
		Some("token"),
		json!({"entityId": ENTITY_ID, "pendingOnly": false}),
		json!([proposal, line, envelope]),
		async |client| client.list_agent_proposals("token", ENTITY_ID, false).await,
	)
	.await;
	assert!(matches!(
		listed[0].payload().unwrap(),
		AgentProposalPayload::MoveMoney(change) if change.amount_minor == 1700 && change.from_envelope_id == ENVELOPE_ID
	));
	assert!(matches!(
		listed[1].payload().unwrap(),
		AgentProposalPayload::SetTransactionTaxCategory(change) if change.transaction_line_id == PEER_ID && change.business_use_percent.is_none()
	));
	assert!(matches!(
		listed[2].payload().unwrap(),
		AgentProposalPayload::SetEnvelopeTaxCategory(change) if change.envelope_id == ENVELOPE_ID && change.code == "materials"
	));

	let mut applied = proposal.clone();
	applied["status"] = json!("applied");
	applied["resolvedAt"] = json!(DATE);
	let result = wire_call(
		"agent/applyProposal",
		Some("token"),
		json!({"proposalId": TX_ID}),
		applied,
		async |client| client.apply_agent_proposal("token", TX_ID).await,
	)
	.await;
	assert_eq!(result.status, AgentProposalStatus::Applied);
	assert_eq!(result.resolved_at.as_deref(), Some(DATE));

	let mut dismissed = proposal_wire("setTransactionTaxCategory", &json!({}));
	dismissed["status"] = json!("dismissed");
	dismissed["resolvedAt"] = json!(DATE);
	let result = wire_call(
		"agent/dismissProposal",
		Some("token"),
		json!({"proposalId": TX_ID}),
		dismissed,
		async |client| client.dismiss_agent_proposal("token", TX_ID).await,
	)
	.await;
	assert_eq!(result.status, AgentProposalStatus::Dismissed);
	assert!(matches!(result.payload(), Err(Error::InvalidPayload)));

	for kind in [
		"moveMoney",
		"setTransactionTaxCategory",
		"setEnvelopeTaxCategory",
	] {
		let _: AgentProposalKind = round_trip(json!(kind));
	}
	for status in ["pending", "applied", "dismissed"] {
		let _: AgentProposalStatus = round_trip(json!(status));
	}
}

#[tokio::test]
async fn ledger_sets_inclusive_lock_and_posts_stored_draft() {
	let lock = wire_call(
		"ledger/setLockDate",
		Some("token"),
		json!({"entityId": ENTITY_ID, "lockDate": DATE}),
		json!({
			"__className__": "LedgerPeriodLock", "id": TX_ID, "entityId": ENTITY_ID,
			"lockDate": DATE, "setBy": PEER_ID, "setAt": DATE,
		}),
		async |client| client.set_ledger_lock_date("token", ENTITY_ID, DATE).await,
	)
	.await;
	assert_eq!(lock.entity_id, ENTITY_ID);
	assert_eq!(lock.lock_date, DATE);

	let journal_date = "2026-11-02T00:00:00.000Z";
	let posted = wire_call(
		"ledger/postJournal",
		Some("token"),
		json!({"journalId": TX_ID}),
		json!({
			"__className__": "Journal", "id": TX_ID, "entityId": ENTITY_ID, "date": journal_date,
			"reference": "JB-2026-0001", "status": "posted", "source": "manual",
			"postedAt": journal_date, "postedBy": PEER_ID, "createdAt": DATE,
		}),
		async |client| client.post_journal("token", TX_ID).await,
	)
	.await;
	assert_eq!(posted.id.as_deref(), Some(TX_ID));
	assert_eq!(posted.date, journal_date);
	assert_eq!(posted.status, "posted");
}

async fn assert_wallet_request(
	capture: tokio::task::JoinHandle<(String, Value)>,
	method: &str,
	expected: Value,
) {
	let (headers, body) = capture.await.unwrap();
	assert!(
		headers.starts_with(&format!("POST /api/wallet/{method} ")),
		"{headers}"
	);
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer test-token")
	);
	assert_eq!(body, expected);
}

/// A wallet as Serverpod's `Wallet.toJsonForProtocol` writes it.
fn wallet_json(status: &str) -> Value {
	json!({
		"__className__": "Wallet", "id": "wallet", "entityId": "entity", "accountId": "account",
		"network": "bitcoinMainnet", "address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa",
		"label": "Genesis", "syncStatus": status, "lastSyncedAt": "2026-12-03T09:00:00.000Z",
		"createdAt": "2026-12-03T08:59:00.000Z", "updatedAt": "2026-12-03T09:00:00.000Z"
	})
}

#[tokio::test]
async fn wallet_supported_networks_reads_names_and_tolerates_new_ones() {
	let (url, capture) = server(200, r#"["bitcoinMainnet","xrplMainnet","someFutureChain"]"#).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let networks = client
		.wallet_supported_networks("test-token")
		.await
		.unwrap();
	assert_eq!(
		networks,
		[
			WalletNetwork::BitcoinMainnet,
			WalletNetwork::XrplMainnet,
			WalletNetwork::Unknown
		]
	);
	assert_wallet_request(capture, "supportedNetworks", json!({})).await;
}

#[tokio::test]
async fn wallet_preview_sends_the_address_and_decodes_each_network_row() {
	let preview = json!({
		"__className__": "WalletPreview", "network": "xrplMainnet",
		"address": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
		"networks": [
			{"__className__": "WalletPreviewNetwork", "network": "xrplMainnet", "holdingCount": 3,
				"pricedHoldingCount": 2, "valueMinor": 124_037, "valueCurrencyCode": "USD"},
		],
		"warnings": []
	});
	let (url, capture) = server(200, &preview.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let read = client
		.preview_wallet("test-token", "entity", "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")
		.await
		.unwrap();
	assert_eq!(read.network, WalletNetwork::XrplMainnet);
	assert_eq!(read.networks[0].holding_count, 3);
	assert_eq!(read.networks[0].priced_holding_count, 2);
	assert_eq!(read.networks[0].value_minor, Some(124_037));
	assert_eq!(read.networks[0].value_currency_code.as_deref(), Some("USD"));
	assert_eq!(read.networks[0].read_error, None);
	assert_wallet_request(
		capture,
		"preview",
		json!({"entityId": "entity", "address": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh"}),
	)
	.await;

	// A family the server cannot read answers with no rows and a warning;
	// a network that failed carries its reason and no value.
	let unread = json!({
		"__className__": "WalletPreview", "network": "solanaMainnet",
		"address": "11111111111111111111111111111111", "networks": [],
		"warnings": ["No reader is set up for that chain yet."]
	});
	let (url, _capture) = server(200, &unread.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let read = client
		.preview_wallet("test-token", "entity", "11111111111111111111111111111111")
		.await
		.unwrap();
	assert!(read.networks.is_empty());
	assert_eq!(read.warnings.len(), 1);

	let failed = json!({
		"__className__": "WalletPreview", "network": "bitcoinMainnet",
		"address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa",
		"networks": [{"__className__": "WalletPreviewNetwork", "network": "bitcoinMainnet",
			"holdingCount": 0, "pricedHoldingCount": 0, "readError": "Bitcoin could not be read."}],
		"warnings": []
	});
	let (url, _capture) = server(200, &failed.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let read = client
		.preview_wallet("test-token", "entity", "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa")
		.await
		.unwrap();
	assert!(read.networks[0].read_error.is_some());
	assert_eq!(read.networks[0].value_minor, None);
}

#[tokio::test]
async fn wallet_preview_names_the_hourly_limit() {
	let refused = json!({
		"className": "WalletPreviewRateLimitedException",
		"data": {"__className__": "WalletPreviewRateLimitedException",
			"message": "Too many wallet previews. Try again in a little while."}
	});
	let (url, _capture) = server(400, &refused.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let error = client
		.preview_wallet("test-token", "entity", "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa")
		.await
		.unwrap_err();
	assert!(matches!(
		error,
		Error::Server {
			status: 400,
			exception: Some(ServerException::WalletPreviewRateLimited)
		}
	));
	// The server's own text is never carried in the error.
	assert!(!format!("{error:?}").contains("Too many"));
}

#[tokio::test]
async fn connect_wallet_sends_only_the_fields_given() {
	let (url, capture) = server(200, &wallet_json("synced").to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let wallet = client
		.connect_wallet(
			"test-token",
			&ConnectWallet {
				entity_id: "entity",
				network: WalletNetwork::BitcoinMainnet,
				address: "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa",
				label: None,
				account_name: Some("Genesis"),
			},
		)
		.await
		.unwrap();
	assert_eq!(wallet.id.as_deref(), Some("wallet"));
	assert_eq!(wallet.account_id, "account");
	assert_eq!(wallet.sync_status, SyncStatus::Synced);
	assert_eq!(
		wallet.last_synced_at.as_deref(),
		Some("2026-12-03T09:00:00.000Z")
	);
	assert_eq!(wallet.scan_networks, None);
	assert_wallet_request(
		capture,
		"connect",
		json!({"entityId": "entity", "network": "bitcoinMainnet",
			"address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa", "accountName": "Genesis"}),
	)
	.await;
}

#[tokio::test]
async fn wallet_reads_use_wallet_and_account_ids() {
	let (url, capture) = server(200, &json!([wallet_json("failed")]).to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let wallets = client.list_wallets("test-token", "entity").await.unwrap();
	assert_eq!(wallets[0].sync_status, SyncStatus::Failed);
	assert_wallet_request(capture, "list", json!({"entityId": "entity"})).await;

	let (url, capture) = server(200, "null").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert_eq!(
		client
			.wallet_for_account("test-token", "account")
			.await
			.unwrap(),
		None
	);
	assert_wallet_request(capture, "getForAccount", json!({"accountId": "account"})).await;

	let holdings = json!([
		{"__className__": "WalletHolding", "id": "h1", "walletId": "wallet", "network": "xrplMainnet",
			"assetId": "native", "position": "available", "symbol": "XRP", "name": "XRP", "decimals": 6,
			"quantityRaw": "123456789012345678901234567890", "isNft": false, "spamVerdict": "clean",
			"priceCurrencyCode": "USD", "unitPrice": "0.51", "valueMinor": 6296, "priceSource": "coingecko",
			"priceQuality": "cached", "priceAsOf": "2026-12-02T09:00:00.000Z", "updatedAt": "2026-12-03T09:00:00.000Z"},
		{"__className__": "WalletHolding", "id": "h2", "walletId": "wallet", "network": "xrplMainnet",
			"assetId": "USD.rIssuer", "position": "staked", "decimals": 15, "quantityRaw": "0",
			"isNft": false, "spamVerdict": "suspected", "priceQuality": "unpriced",
			"updatedAt": "2026-12-03T09:00:00.000Z"}
	]);
	let (url, capture) = server(200, &holdings.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let read = client
		.list_wallet_holdings("test-token", "wallet")
		.await
		.unwrap();
	// Quantities larger than any integer survive as digits.
	assert_eq!(read[0].quantity_raw, "123456789012345678901234567890");
	assert_eq!(read[0].price_quality, PriceQuality::Cached);
	assert_eq!(
		read[0].price_as_of.as_deref(),
		Some("2026-12-02T09:00:00.000Z")
	);
	assert_eq!(read[1].symbol, None);
	assert_eq!(read[1].position, HoldingPosition::Staked);
	assert_eq!(read[1].spam_verdict, SpamVerdict::Suspected);
	assert_eq!(read[1].value_minor, None);
	assert_wallet_request(capture, "listHoldings", json!({"walletId": "wallet"})).await;

	let states = json!([{"__className__": "WalletNetworkState", "id": "s", "walletId": "wallet",
		"network": "xrplMainnet", "lastReadAt": "2026-12-03T09:00:00.000Z",
		"lastError": "XRP Ledger could not be read.", "updatedAt": "2026-12-03T09:00:00.000Z"}]);
	let (url, capture) = server(200, &states.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let read = client
		.list_wallet_network_states("test-token", "wallet")
		.await
		.unwrap();
	assert!(read[0].last_error.is_some());
	assert_wallet_request(capture, "listNetworkStates", json!({"walletId": "wallet"})).await;
}

#[tokio::test]
async fn wallet_sync_and_disconnect_name_the_wallet() {
	let result = json!({
		"__className__": "WalletSyncResult", "walletId": "wallet", "insertedTransactions": 0,
		"updatedTransactions": 0, "holdingCount": 2, "pricedHoldingCount": 1, "cachedHoldingCount": 0,
		"unpricedHoldingCount": 1, "nftHoldingCount": 0, "pricedNftHoldingCount": 0,
		"cachedNftHoldingCount": 0, "unpricedNftHoldingCount": 0, "readNetworks": ["xrplMainnet"],
		"failedNetworks": [], "valuationCoverageRatio": 0.5, "totalValueMinor": 6296,
		"valuationCurrencyCode": "USD", "syncedAt": "2026-12-03T09:00:00.000Z", "warnings": []
	});
	let (url, capture) = server(200, &result.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let read = client.sync_wallet("test-token", "wallet").await.unwrap();
	assert_eq!(read.read_networks, [WalletNetwork::XrplMainnet]);
	assert_eq!(read.total_value_minor, Some(6296));
	assert_eq!(read.unpriced_holding_count, 1);
	assert_wallet_request(capture, "sync", json!({"walletId": "wallet"})).await;

	// A read where every network failed is a plain server error: the
	// provider's message is not a Serverpod exception.
	let (url, _capture) = server(500, "Internal server error").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert!(matches!(
		client.sync_wallet("test-token", "wallet").await,
		Err(Error::Server {
			status: 500,
			exception: None
		})
	));

	let (url, capture) = server(200, "null").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	client
		.disconnect_wallet("test-token", "wallet", true)
		.await
		.unwrap();
	assert_wallet_request(
		capture,
		"disconnect",
		json!({"walletId": "wallet", "deleteAccount": true}),
	)
	.await;
}
