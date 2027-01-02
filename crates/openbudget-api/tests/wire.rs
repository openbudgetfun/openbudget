use openbudget_api::Client;
use openbudget_api::ConnectWallet;
use openbudget_api::CreateEntity;
use openbudget_api::CreateRecurring;
use openbudget_api::EntityKind;
use openbudget_api::Environment;
use openbudget_api::Error;
use openbudget_api::HoldingPosition;
use openbudget_api::ImportRow;
use openbudget_api::PriceQuality;
use openbudget_api::RecurrenceFrequency;
use openbudget_api::RecurringField;
use openbudget_api::ServerException;
use openbudget_api::SpamVerdict;
use openbudget_api::SyncStatus;
use openbudget_api::UpdateRecurring;
use openbudget_api::WalletNetwork;
use openbudget_api::document::Attach;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

const INBOX_RECEIPT: &str = r#"{"id":"receipt","fileName":"lunch.png","mimeType":"image/png","sizeBytes":42,"keptAt":"2026-12-04T08:00:00.000Z"}"#;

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
			"https://upstream.invalid/api/storage/v1/blob?{query}"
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
					"{}/api/storage/v1/blob?{query}",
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
	const SCAN: &str = r#"{"id":"scan","fileName":"Scan.pdf","mimeType":"application/pdf","sizeBytes":4096,"keptAt":"2026-12-06T09:00:00.000Z","title":"Car insurance","pageCount":3,"linkCount":0}"#;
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

	const LINK: &str = r#"{"id":"link","documentId":"scan","transactionId":"tx","label":"Tesco","date":"2026-11-28T00:00:00.000Z","amountMinor":-2450,"currencyCode":"GBP","suggested":true}"#;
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

	const READING: &str = r#"{"supplier":"Tesco","date":"2026-11-29T00:00:00.000Z","totalMinor":2450,"currencyCode":"GBP","suggestions":[{"transactionId":"tx","label":"Tesco","date":"2026-11-28T00:00:00.000Z","amountMinor":-2450,"currencyCode":"GBP","amountMatches":true,"daysApart":1,"nameMatches":true}]}"#;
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

#[tokio::test]
async fn documents_attached_to_a_transaction_or_an_account_list_through_the_document_endpoint() {
	const KEPT: &str = r#"[{"id":"scan","fileName":"Camera photo.jpg","mimeType":"image/jpeg","sizeBytes":4096,"keptAt":"2026-12-06T09:00:00.000Z","optimized":true,"originalSizeBytes":6291456,"title":null,"pageCount":null,"linkCount":2}]"#;
	let (url, capture) = server(200, KEPT).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let listed = client
		.transaction_documents("test-token", "home", "tx")
		.await
		.unwrap();
	assert_eq!(listed[0].id, "scan");
	assert_eq!(listed[0].link_count, Some(2));
	assert!(listed[0].optimized);
	assert_eq!(listed[0].original_size_bytes, Some(6_291_456));
	assert_document_request(
		capture,
		"listForTransaction",
		json!({"entityId":"home","transactionId":"tx"}),
	)
	.await;

	let (url, capture) = server(200, "[]").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert!(
		client
			.account_documents("test-token", "home", "card")
			.await
			.unwrap()
			.is_empty()
	);
	assert_document_request(
		capture,
		"listForAccount",
		json!({"entityId":"home","accountId":"card"}),
	)
	.await;
}

/// A refused upload reaches the caller as the server's status, and the
/// stage it began is discarded.
#[tokio::test]
async fn a_refused_upload_keeps_its_status_and_discards_the_stage() {
	for (status, reply, expected) in [
		(
			409,
			r#"{"code":"ValidationException","message":"This receipt was already uploaded."}"#,
			Some(ServerException::Validation),
		),
		(
			403,
			r#"{"code":"ForbiddenException","message":"Invalid storage capability."}"#,
			Some(ServerException::Forbidden),
		),
		(
			400,
			r#"{"code":"ValidationException","message":"The upload does not match the size it was begun with."}"#,
			Some(ServerException::Validation),
		),
	] {
		let (url, requests) = exchange(vec![
			(200, BEGUN.to_owned()),
			(status, reply.to_owned()),
			(200, "null".to_owned()),
		])
		.await;
		let client = Client::new(Environment::Dev, Some(&url)).unwrap();
		let result = client
			.upload_inbox_receipt("test-token", "home", "lunch.png", "image/png", b"png bytes")
			.await;
		match result {
			Err(Error::Server { status: got, exception }) => {
				assert_eq!(got, status);
				assert_eq!(exception, expected);
			}
			other => panic!("{status}: {other:?}"),
		}
		let requests = requests.await.unwrap();
		assert!(requests[1].0.starts_with("POST /api/storage/v1/blob?"), "{}", requests[1].0);
		// The capability, not the login token, authorizes the bytes.
		assert!(!requests[1].0.to_lowercase().contains("authorization"));
		assert_eq!(requests[1].1, b"png bytes");
		assert!(requests[2].0.starts_with("POST /api/receipt/discardInboxUpload "));
		assert_eq!(
			decoded(&requests[2]),
			json!({"entityId":"home","receiptId":"stage"})
		);
	}
}

/// A 401 from a storage capability is not the login expiring, so it stays
/// out of the token refresh path.
#[tokio::test]
async fn an_unauthorized_upload_is_a_transport_failure() {
	let (url, requests) = exchange(vec![
		(200, BEGUN.to_owned()),
		(401, r#"{"code":"AuthenticationRequiredException"}"#.to_owned()),
		(200, "null".to_owned()),
	])
	.await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let result = client
		.upload_receipt("test-token", "home", "lunch.png", "image/png", b"png bytes")
		.await;
	assert!(matches!(result, Err(Error::Transport)), "{result:?}");
	let requests = requests.await.unwrap();
	assert!(requests[2].0.starts_with("POST /api/receipt/discard "));
}

#[tokio::test]
async fn an_accepted_upload_returns_its_stage() {
	let (url, requests) = exchange(vec![(200, BEGUN.to_owned()), (200, String::new())]).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert_eq!(
		client
			.upload_inbox_receipt("test-token", "home", "lunch.png", "image/png", b"png bytes")
			.await
			.unwrap(),
		"stage"
	);
	let requests = requests.await.unwrap();
	assert!(requests[0].0.starts_with("POST /api/receipt/beginInboxUpload "));
	assert_eq!(
		decoded(&requests[0]),
		json!({"entityId":"home","fileName":"lunch.png","mimeType":"image/png","sizeBytes":9})
	);
}

/// Bytes sent apart from the begin call name why the capability refused
/// them, and nothing is discarded by the client: the caller owns the stage.
#[tokio::test]
async fn a_sent_upload_names_why_the_capability_refused_it() {
	use openbudget_api::receipt::UploadRefusal;
	for (status, expected) in [
		(403, Some(UploadRefusal::Expired)),
		(404, Some(UploadRefusal::Expired)),
		(409, Some(UploadRefusal::AlreadyUploaded)),
		(400, Some(UploadRefusal::SizeChanged)),
		(413, Some(UploadRefusal::TooLarge)),
		(500, None),
	] {
		let (url, requests) = exchange(vec![
			(200, BEGUN.to_owned()),
			(status, r#"{"code":"ValidationException"}"#.to_owned()),
		])
		.await;
		let client = Client::new(Environment::Dev, Some(&url)).unwrap();
		let staging = client
			.begin_inbox_upload("test-token", "home", "lunch.png", "image/png", 9)
			.await
			.unwrap();
		let error = client.send_upload(&staging, b"png bytes").await.unwrap_err();
		assert!(matches!(error, Error::Server { status: got, .. } if got == status), "{error:?}");
		assert_eq!(UploadRefusal::of(&error), expected, "{status}");
		let requests = requests.await.unwrap();
		assert_eq!(requests.len(), 2);
		assert!(!requests[1].0.to_lowercase().contains("authorization"));
		assert_eq!(requests[1].1, b"png bytes");
	}
	assert_eq!(UploadRefusal::of(&Error::Transport), None);
	assert_eq!(UploadRefusal::of(&Error::InvalidPayload), None);
}

/// Only the server's own busy note marks a read as busy; any other note,
/// or none, is an unread receipt.
#[test]
fn only_the_busy_note_marks_the_reader_busy() {
	use openbudget_api::receipt::ReceiptSuggestions;
	let read = |message: Value| {
		serde_json::from_value::<ReceiptSuggestions>(json!({
			"details": {}, "date": null, "rawText": null, "message": message,
		}))
		.unwrap()
	};
	assert!(read(json!("Receipt reading is busy. Try again or enter the details yourself.")).reader_busy());
	assert!(!read(json!("We could not read this receipt. You can enter the details yourself.")).reader_busy());
	assert!(!read(Value::Null).reader_busy());
}

/// A captured RPC body, in whichever wire format the client chose.
fn decoded((headers, body): &(String, Vec<u8>)) -> Value {
	let wire = headers.lines().any(|line| {
		line.split_once(':').is_some_and(|(key, value)| {
			key.eq_ignore_ascii_case("content-type") && value.trim().starts_with(leptoskit_wire::CONTENT_TYPE)
		})
	});
	if wire {
		leptoskit_wire::to_json_value(body).unwrap()
	} else {
		serde_json::from_slice(body).unwrap()
	}
}

const BEGUN: &str = r#"{"receiptId":"stage","uploadDescription":"{\"url\":\"https://upstream.invalid/api/storage/v1/blob?method=upload&storage=private&key=opaque\",\"type\":\"binary\",\"method\":\"POST\"}"}"#;

/// Answers one request per reply, in order, and returns each request's
/// head and raw body.
async fn exchange(replies: Vec<(u16, String)>) -> (String, tokio::task::JoinHandle<Vec<(String, Vec<u8>)>>) {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let url = format!("http://{}/api", listener.local_addr().unwrap());
	let task = tokio::spawn(async move {
		let mut seen = Vec::new();
		for (status, response) in replies {
			let (mut stream, _) = listener.accept().await.unwrap();
			let mut data = Vec::new();
			let header_end = loop {
				let mut buf = [0; 4096];
				let count = stream.read(&mut buf).await.unwrap();
				assert!(count > 0);
				data.extend_from_slice(&buf[..count]);
				if let Some(pos) = data.windows(4).position(|s| s == b"\r\n\r\n") {
					break pos + 4;
				}
			};
			let headers = String::from_utf8(data[..header_end].to_vec()).unwrap();
			let length: usize = headers
				.lines()
				.find_map(|line| {
					let (key, value) = line.split_once(':')?;
					key.eq_ignore_ascii_case("content-length")
						.then(|| value.trim().parse().unwrap())
				})
				.unwrap_or(0);
			while data.len() - header_end < length {
				let mut buf = [0; 4096];
				let count = stream.read(&mut buf).await.unwrap();
				assert!(count > 0);
				data.extend_from_slice(&buf[..count]);
			}
			let reply = format!(
				"HTTP/1.1 {status} response\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
				response.len()
			);
			stream.write_all(reply.as_bytes()).await.unwrap();
			seen.push((headers, data[header_end..header_end + length].to_vec()));
		}
		seen
	});
	(url, task)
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
async fn recurring_requests_use_api_method_names_and_identifiers() {
	let schedule = json!({
		"id": "schedule", "entityId": "entity",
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
		let content_type = headers
			.lines()
			.find_map(|line| {
				let (key, value) = line.split_once(':')?;
				key.eq_ignore_ascii_case("content-type")
					.then(|| value.trim().to_owned())
			})
			.unwrap_or_default();
		let raw = &data[header_end..header_end + length];
		let body: Value = if content_type.starts_with(leptoskit_wire::CONTENT_TYPE) {
			leptoskit_wire::to_json_value(raw).unwrap()
		} else {
			serde_json::from_slice(raw).unwrap()
		};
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
	let (url, capture) = server(200, r#"{"fromCurrencyCode":"JPY","toCurrencyCode":"KWD","rate":"0.0204999999999999","rateDate":"2026-11-27T00:00:00.000Z","source":"market","isStale":true}"#).await;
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
		r#"{"insertedCount":1,"skippedDuplicateCount":1,"errors":["2: Period locked"]}"#,
	).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let result = client.import_rows("token", "bank", &rows).await.unwrap();
	assert_eq!(result.inserted_count, 1);
	assert_eq!(result.skipped_duplicate_count, 1);
	assert_eq!(result.errors, ["2: Period locked"]);
	// A server from before it named them leaves the inserted rows out.
	assert!(result.inserted.is_empty());

	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/transaction/importRows "));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer token")
	);
	let derived = json!({"date":date,"amountMinor":420,"description":"Repeatable"});
	assert_eq!(
		body,
		json!({"accountId":"bank","rows":[
			derived,
			{"date":date,"amountMinor":-120005,"description":"Bank fee","externalId":"source-1"},
			derived,
		]})
	);
}

#[tokio::test]
async fn a_review_sends_only_dates_and_amounts_and_reads_both_answers() {
	let date = "2026-01-15T00:00:00.000Z";
	let rows = [
		ImportRow::new(date.into(), -420, "Coffee".into(), Some("source-1".into())),
		ImportRow::new(date.into(), 900, "Refund".into(), None),
	];
	let (url, capture) = server(200, r#"{"duplicates":[1],"categories":{"shop":"food"}}"#).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let review = client
		.review_import("token", "bank", &rows, &["shop".into()])
		.await
		.unwrap();
	assert_eq!(review.duplicates, [1]);
	assert_eq!(review.categories["shop"], "food");
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/transaction/reviewImport "));
	assert_eq!(
		body,
		json!({"accountId":"bank","payeeIds":["shop"],"rows":[
			{"date":date,"amountMinor":-420},
			{"date":date,"amountMinor":900},
		]})
	);
}

#[tokio::test]
async fn deleting_many_sends_their_ids_and_reads_the_count() {
	let (url, capture) = server(200, "2").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let ids = ["one".to_owned(), "two".to_owned()];
	assert_eq!(client.delete_transactions("token", &ids).await.unwrap(), 2);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/transaction/deleteMany "));
	assert_eq!(body, json!({"transactionIds":["one","two"]}));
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
	row.envelope_id = Some("food".into());
	row.occurrence = Some(1);
	assert_eq!(
		serde_json::to_value(&row).unwrap(),
		json!({
			"date":"2026-03-03T00:00:00.000Z","amountMinor":-4618,
			"description":"Corner Fresh","payeeName":"Corner Fresh",
			"memo":"Bank description: CORNER FRESH 0442","externalId":"ref-1",
			"envelopeId":"food","occurrence":1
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
async fn login_and_refresh_use_uncredentialed_wire_posts() {
	let (url, capture) = server(200, AUTH).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let auth = client
		.sign_in("person@example.test", "password-secret")
		.await
		.unwrap();
	assert!(!format!("{auth:?}").contains("secret"));
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/emailIdp/login HTTP/1.1"));
	let lower = headers.to_lowercase();
	assert!(lower.contains("content-type: application/vnd.leptoskit.wire.v1"));
	assert!(lower.contains("accept: application/vnd.leptoskit.wire.v1, application/json;q=0.9"));
	assert!(!lower.contains("authorization:"));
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
		tax_countries: &[],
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
	assert!(h.starts_with("POST /api/auth/signOut "));
	assert!(
		h.to_lowercase()
			.contains("authorization: bearer secret-token")
	);
	assert_eq!(b, json!({}));
	let (url, _) = server(
		401,
		r#"{"code":"RefreshTokenExpiredException","message":"secret-token"}"#,
	)
	.await;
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
async fn register_uses_generated_api_shapes() {
	use openbudget_api::TransactionInput;
	use openbudget_api::TransactionLineInput;
	use openbudget_api::TransactionQuery;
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
	let mut query = TransactionQuery::new("e");
	query.account_id = Some("a".into());
	let page = client.list_transactions("token", &query).await.unwrap();
	assert_eq!(page.items[0].transaction.amount_minor, -123);
	assert_eq!(page.items[0].account_currency_code, "JPY");
	assert_eq!(page.next_cursor.as_deref(), Some("next"));
	let (_, body) = handle.await.unwrap();
	assert_eq!(
		body,
		json!({"query":{"entityId":"e", "accountId":"a", "uncategorizedOnly":false, "limit":50}})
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
		json!({"input":{"accountId":"a", "date":"2026-01-01T00:00:00.000Z", "amountMinor":-123, "description":"Lunch", "status":"uncleared", "lines":[{"amountMinor":-123, "envelopeId":"envelope"}]}})
	);
}

#[tokio::test]
async fn tax_report_uses_api_year_and_preserves_minor_units() {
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
async fn country_reference_reads_the_research_and_a_typed_none() {
	let reply = json!({"entityId":"entity-id","countryCode":"CA","status":"found","reference":{
		"name":"Canada","authority":{"name":"Canada Revenue Agency","url":"https://www.canada.ca"},
		"verifiedOn":"2026-11-13","caveats":["Provincial rates vary."],
		"indirectTax":{"kind":"gst","localName":"GST/HST","rates":[{"label":"gst","ratePerMillion":50000,"from":"2008-01-01","to":null,"appliesTo":null,"source":6}],
			"registrationThreshold":{"amountMinor":3000000,"currency":"CAD","period":"fourConsecutiveQuarters","source":6},
			"subdivisions":[{"code":"QC","rates":[{"label":"qst","ratePerMillion":99750,"from":"2013-01-01","to":null,"appliesTo":null,"source":6}]}]},
		"sources":{"6":{"title":"CRA","url":"https://www.canada.ca/gst","grade":"primary","retrievedOn":"2026-11-13"}}}});
	let (url, capture) = server(200, &reply.to_string()).await;
	let found = Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.tax_country_reference("token", "entity-id")
		.await
		.unwrap();
	assert_eq!(found.status, openbudget_api::tax::ReferenceStatus::Found);
	assert_eq!(found.country_code, "CA");
	let reference = found.reference.unwrap();
	let tax = reference.indirect_tax.unwrap();
	assert_eq!(tax.kind, openbudget_api::tax::IndirectTaxKind::Gst);
	assert_eq!(tax.rates[0].rate_per_million, 50_000);
	assert_eq!(tax.subdivisions[0].rates[0].rate_per_million, 99_750);
	assert_eq!(tax.registration_threshold.unwrap().amount_minor, 3_000_000);
	assert_eq!(reference.sources[&6].grade, "primary");
	assert_eq!(reference.verified_on.as_deref(), Some("2026-11-13"));
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/tax/getCountryReference "));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer token")
	);
	assert_eq!(body, json!({"entityId":"entity-id"}));

	let none = json!({"entityId":"entity-id","countryCode":"GB","status":"none","reference":null});
	let (url, capture) = server(200, &none.to_string()).await;
	let answer = Client::new(Environment::Dev, Some(&url))
		.unwrap()
		.tax_country_reference("token", "entity-id")
		.await
		.unwrap();
	assert_eq!(answer.status, openbudget_api::tax::ReferenceStatus::None);
	assert!(answer.reference.is_none());
	capture.await.unwrap();

	// Another budget's answer, or a status that contradicts the material,
	// is refused rather than shown.
	for wrong in [
		json!({"entityId":"other","countryCode":"GB","status":"none","reference":null}),
		json!({"entityId":"entity-id","countryCode":"GB","status":"found","reference":null}),
	] {
		let (url, capture) = server(200, &wrong.to_string()).await;
		assert!(matches!(
			Client::new(Environment::Dev, Some(&url))
				.unwrap()
				.tax_country_reference("token", "entity-id")
				.await,
			Err(Error::InvalidPayload)
		));
		capture.await.unwrap();
	}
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
		Err(openbudget_api::Error::InvalidPayload)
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
	use openbudget_api::TransferInput;
	use openbudget_api::TransferReceipt;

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
			"fromAccountId": "source",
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
	use openbudget_api::TransferInput;
	use openbudget_api::TransferReceipt;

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
		r#"{"className":"FxRateUnavailableException","data":{"className":"FxRateUnavailableException"}}"#,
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
	use openbudget_api::ReportGrouping;

	let response = r#"[
		{"groupId":"a5a3c27b-3353-4584-8f95-69531050d5b8","month":202611,"name":"Food","outflowMinor":-9007199254740991,"inflowMinor":99,"transactionCount":2},
		{"name":"No category","outflowMinor":-1,"inflowMinor":0,"transactionCount":1}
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
	let response = r#"[{"month":202611,"incomeMinor":9007199254740991,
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
	assert_eq!(month.allocated_minor, 200);
	assert_eq!(month.activity_minor, -100);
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
				"data": {"message": "Rejected"},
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
		"transaction": {
			"id": TX_ID, "entityId": ENTITY_ID,
			"accountId": ACCOUNT_ID, "date": DATE, "amountMinor": -1200, "baseAmountMinor": -960,
			"fxRate": "0.8000", "fxRateDate": DATE, "fxRateSource": "manual", "kind": "standard",
			"status": "cleared", "flag": "blue", "payeeId": PAYEE_ID, "description": "Shop",
			"memo": "Header memo", "revision": 3, "createdAt": DATE, "updatedAt": DATE,
		},
		"lines": [{
			"transactionId": TX_ID,
			"amountMinor": -1200, "baseAmountMinor": -960, "envelopeId": ENVELOPE_ID,
			"ledgerAccountId": PEER_ID, "taxCategoryCode": "materials", "businessUsePercent": 50,
			"salesTaxMinor": -200, "memo": "Line memo", "sortOrder": 0,
		}],
		"accountCurrencyCode": "EUR", "accountName": "Current", "payeeName": "Shop",
	})
}

#[tokio::test]
async fn transaction_detail_and_search_read_the_generated_models() {
	use openbudget_api::FxRateSource;
	use openbudget_api::TransactionFlag;
	use openbudget_api::TransactionQuery;
	use openbudget_api::TransactionStatus;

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
			"entityId": ENTITY_ID, "uncategorizedOnly": false, "limit": 50,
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
		"entityId": ENTITY_ID, "accountId": ACCOUNT_ID,
		"envelopeId": ENVELOPE_ID, "payeeId": PAYEE_ID, "fromDate": DATE, "toDate": DATE,
		"status": "reconciled", "uncategorizedOnly": true, "search": "Shop", "limit": 12,
		"cursor": "opaque-cursor",
	});
	let _: TransactionQuery = round_trip(query_wire.clone());
	let page = wire_call(
		"transaction/list",
		Some("token"),
		json!({"query": query_wire}),
		json!({"items": [response], "nextCursor": "next-cursor"}),
		async |client| client.list_transactions("token", &query).await,
	)
	.await;
	assert_eq!(page.items[0].transaction.id.as_deref(), Some(TX_ID));
	assert_eq!(page.next_cursor.as_deref(), Some("next-cursor"));
}

#[tokio::test]
async fn transaction_update_and_delete_use_the_generated_arguments() {
	use openbudget_api::TransactionFlag;
	use openbudget_api::TransactionInput;
	use openbudget_api::TransactionLineInput;
	use openbudget_api::TransactionStatus;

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
				"accountId": ACCOUNT_ID, "date": DATE,
				"amountMinor": -1200, "fxRate": "0.8000", "payeeId": PAYEE_ID, "description": "Shop",
				"memo": "Header memo", "status": "cleared", "flag": "blue",
				"lines": [{
					"amountMinor": -1200,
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
	use openbudget_api::ClearanceStatus;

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
}

#[tokio::test]
async fn update_transfer_reads_two_linked_legs() {
	use openbudget_api::TransactionStatus;
	use openbudget_api::TransferInput;
	use openbudget_api::TransferReceipt;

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
		"transferId": TRANSFER_ID, "transactionId": PEER_ID,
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
				"fromAccountId": ACCOUNT_ID,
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
	use openbudget_api::ReconcileResult;

	for (adjust, count) in [(false, 0), (true, 3)] {
		let mut response = json!({
			"clearedBalanceMinor": -1200,
			"differenceMinor": 200, "reconciledCount": count,
		});
		if adjust {
			response["adjustmentTransactionId"] = json!(TX_ID);
		}
		let _: ReconcileResult = serde_json::from_value(response.clone()).unwrap();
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
	use openbudget_api::ClearanceStatus;
	use openbudget_api::FxRateSource;
	use openbudget_api::TransactionFlag;
	use openbudget_api::TransactionKind;
	use openbudget_api::TransactionStatus;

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
		let _: TransactionKind = serde_json::from_value(json!(wire)).unwrap();
	}
	for wire in ["identity", "market", "implied", "manual"] {
		let _: FxRateSource = serde_json::from_value(json!(wire)).unwrap();
	}
}

const CATEGORY_ID: &str = "01951234-0000-7000-8000-000000000009";
const OTHER_CATEGORY_ID: &str = "01951234-0000-7000-8000-000000000010";
const GOAL_ID: &str = "01951234-0000-7000-8000-000000000011";

fn category_wire() -> Value {
	json!({
		"id": CATEGORY_ID, "entityId": ENTITY_ID,
		"name": "Fixed costs", "sortOrder": 0, "isHidden": false, "createdAt": DATE, "updatedAt": DATE,
	})
}

fn envelope_wire() -> Value {
	json!({
		"id": ENVELOPE_ID, "entityId": ENTITY_ID,
		"categoryId": CATEGORY_ID, "name": "Food", "sortOrder": 0, "isHidden": false,
		"createdAt": DATE, "updatedAt": DATE,
	})
}

fn goal_wire(kind: &str, target_date: Option<&str>) -> Value {
	let mut goal = json!({
		"id": GOAL_ID, "entityId": ENTITY_ID,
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

	let updated = wire_call(
		"category/update",
		Some("token"),
		json!({"categoryId": CATEGORY_ID, "name": "Bills", "isHidden": true}),
		hidden,
		async |client| {
			client
				.update_category("token", CATEGORY_ID, Some("Bills"), Some(true))
				.await
		},
	)
	.await;
	assert_eq!(updated.name, "Bills");
	assert!(updated.is_hidden);

	let mut other = category_wire();
	other["id"] = json!(OTHER_CATEGORY_ID);
	other["sortOrder"] = json!(0);
	let mut first = category_wire();
	first["sortOrder"] = json!(1);
	let reordered = wire_call(
		"category/reorder",
		Some("token"),
		json!({"entityId": ENTITY_ID, "categoryIds": [OTHER_CATEGORY_ID, CATEGORY_ID]}),
		json!([other, first]),
		async |client| {
			client
				.reorder_categories("token", ENTITY_ID, &[OTHER_CATEGORY_ID, CATEGORY_ID])
				.await
		},
	)
	.await;
	assert_eq!(reordered[0].id.as_deref(), Some(OTHER_CATEGORY_ID));
	assert_eq!(reordered[1].id.as_deref(), Some(CATEGORY_ID));
}

/// A month as the plan writes answer it, in a zero-decimal currency so a
/// figure cannot pass through a fractional conversion unnoticed.
fn plan_month_wire(month: i32, allocated: i64) -> Value {
	json!({
		"entityId": ENTITY_ID, "month": month, "currencyCode": "JPY",
		"summary": {"month": month, "incomeMinor": 0, "uncategorizedMinor": 0, "fxDifferenceMinor": 0,
			"allocatedMinor": allocated, "activityMinor": 0, "overspentLastMonthMinor": 0,
			"assignedInFutureMinor": 0, "readyToAssignMinor": -allocated, "availableMinor": allocated},
		"categories": [category_wire()],
		"envelopes": [{"envelope": envelope_wire(), "carryoverMinor": 0, "allocatedMinor": allocated,
			"activityMinor": 0, "availableMinor": allocated, "goalUnderfundedMinor": 0}],
	})
}

#[tokio::test]
async fn copy_month_names_both_months_and_returns_the_target() {
	let copied = wire_call(
		"budget/copyMonth",
		Some("token"),
		json!({"entityId": ENTITY_ID, "fromMonth": 202611, "toMonth": 202612}),
		plan_month_wire(202612, 9_007_199_254_740_991),
		async |client| client.copy_month("token", ENTITY_ID, 202611, 202612).await,
	)
	.await;
	assert_eq!(copied.month, 202612);
	assert_eq!(copied.envelopes[0].allocated_minor, 9_007_199_254_740_991);
}

#[tokio::test]
async fn budget_templates_save_list_read_apply_and_delete() {
	const TEMPLATE_ID: &str = "01951234-0000-7000-8000-000000000012";
	let template = json!({
		"id": TEMPLATE_ID, "entityId": ENTITY_ID, "name": "Standard month",
		"createdAt": DATE, "updatedAt": DATE,
	});
	let saved = wire_call(
		"budget/saveTemplate",
		Some("token"),
		json!({"entityId": ENTITY_ID, "month": 202611, "name": "Standard month"}),
		template.clone(),
		async |client| {
			client
				.save_budget_template("token", ENTITY_ID, 202611, "Standard month")
				.await
		},
	)
	.await;
	assert_eq!(saved.id, TEMPLATE_ID);
	assert_eq!(saved.name, "Standard month");

	let listed = wire_call(
		"budget/listTemplates",
		Some("token"),
		json!({"entityId": ENTITY_ID}),
		json!([template]),
		async |client| client.list_budget_templates("token", ENTITY_ID).await,
	)
	.await;
	assert_eq!(listed.len(), 1);
	assert_eq!(listed[0].entity_id, ENTITY_ID);

	let lines = wire_call(
		"budget/getTemplateLines",
		Some("token"),
		json!({"templateId": TEMPLATE_ID}),
		json!([{"id": GOAL_ID, "templateId": TEMPLATE_ID, "envelopeId": ENVELOPE_ID, "allocatedMinor": 120_000}]),
		async |client| client.budget_template_lines("token", TEMPLATE_ID).await,
	)
	.await;
	assert_eq!(lines[0].envelope_id, ENVELOPE_ID);
	assert_eq!(lines[0].allocated_minor, 120_000);

	let applied = wire_call(
		"budget/applyTemplate",
		Some("token"),
		json!({"templateId": TEMPLATE_ID, "month": 202612}),
		plan_month_wire(202612, 120_000),
		async |client| {
			client
				.apply_budget_template("token", TEMPLATE_ID, 202612)
				.await
		},
	)
	.await;
	assert_eq!(applied.month, 202612);
	assert_eq!(applied.summary.allocated_minor, 120_000);

	wire_call(
		"budget/deleteTemplate",
		Some("token"),
		json!({"templateId": TEMPLATE_ID}),
		Value::Null,
		async |client| client.delete_budget_template("token", TEMPLATE_ID).await,
	)
	.await;
}

#[tokio::test]
async fn age_of_money_reads_days_or_too_little_history() {
	// Ported from the earlier app's age of money provider tests: the figure
	// comes straight from `report.ageOfMoney`, and null stays null.
	let days = wire_call(
		"report/ageOfMoney",
		Some("token"),
		json!({"entityId": ENTITY_ID}),
		json!(42),
		async |client| client.report_age_of_money("token", ENTITY_ID).await,
	)
	.await;
	assert_eq!(days, Some(42));
	let none = wire_call(
		"report/ageOfMoney",
		Some("token"),
		json!({"entityId": ENTITY_ID}),
		Value::Null,
		async |client| client.report_age_of_money("token", ENTITY_ID).await,
	)
	.await;
	assert_eq!(none, None);
}

#[tokio::test]
async fn envelope_calls_cover_move_hide_order_and_reassignment() {
	use openbudget_api::CreateEnvelope;
	use openbudget_api::UpdateEnvelope;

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
		envelope,
		async |client| client.create_envelope("token", &create).await,
	)
	.await;
	assert_eq!(created.note.as_deref(), Some("Weekly"));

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
	use openbudget_api::EnvelopeGoalKind;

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
	use openbudget_api::AllocationInput;
	use openbudget_api::EnvelopeGoalKind;

	let zero = json!({
		"envelopeId": PEER_ID, "allocatedMinor": 0,
	});
	let replacement = json!({
		"envelopeId": ENVELOPE_ID, "allocatedMinor": 12500,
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
			"entityId": ENTITY_ID,
			"month": 202611, "currencyCode": "GBP",
			"summary": {
				"month": 202611, "incomeMinor": 24000,
				"uncategorizedMinor": 0, "fxDifferenceMinor": 0, "allocatedMinor": 12500,
				"activityMinor": -1000, "overspentLastMonthMinor": 0, "assignedInFutureMinor": 0,
				"readyToAssignMinor": 11500, "availableMinor": 11800,
			},
			"categories": [category_wire()],
			"envelopes": [{
				"envelope": envelope_wire(),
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
	let payee = json!({
		"id": PAYEE_ID, "entityId": ENTITY_ID,
		"name": "Corner shop", "createdAt": DATE,
	});

	let listed = wire_call(
		"payee/list",
		Some("token"),
		json!({"entityId": ENTITY_ID}),
		json!([payee]),
		async |client| client.list_payees("token", ENTITY_ID).await,
	)
	.await;
	assert_eq!(listed[0].name, "Corner shop");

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
}

fn account_wire() -> Value {
	json!({
		"id": ACCOUNT_ID, "entityId": ENTITY_ID,
		"name": "Current", "kind": "checking", "currencyCode": "GBP",
		"balanceSource": "transactions", "balanceMinor": 12000, "onBudget": true,
		"institutionId": PEER_ID, "note": "Bills", "sortOrder": 0,
		"createdAt": DATE, "updatedAt": DATE,
	})
}

#[tokio::test]
async fn account_calls_cover_opening_balance_editing_and_lifecycle() {
	use openbudget_api::AccountBalanceSource;
	use openbudget_api::AccountDetails;
	use openbudget_api::AccountKind;
	use openbudget_api::CreateAccount;
	use openbudget_api::UpdateAccount;

	let account = account_wire();
	let _: AccountDetails = serde_json::from_value(account.clone()).unwrap();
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
}

#[tokio::test]
async fn account_balance_calls_read_generated_views() {
	use openbudget_api::AccountBalancesView;

	let balances = json!({
		"accountId": ACCOUNT_ID, "currencyCode": "GBP",
		"balanceMinor": 530, "clearedMinor": 600, "unclearedMinor": -70,
		"reportedBalanceMinor": 605, "reportedBalanceAt": DATE, "reconciledThroughDate": DATE,
	});
	let _: AccountBalancesView = serde_json::from_value(balances.clone()).unwrap();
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
}

#[test]
fn account_enums_round_trip_generated_names() {
	use openbudget_api::AccountBalanceSource;
	use openbudget_api::AccountKind;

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
}

#[tokio::test]
async fn password_reset_sends_unauthenticated_code_flow_and_reads_provider_errors() {
	use openbudget_api::PasswordResetReason;

	fn rejection(reason: &'static str, decoded: PasswordResetReason) -> (Value, ServerException) {
		let name = "PasswordResetException";
		(
			json!({"className": name, "data": {"className": name, "reason": reason}}),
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
		json!({"ok": true}),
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
		let _: PasswordResetReason = serde_json::from_value(json!(wire)).unwrap();
	}
}

#[tokio::test]
async fn password_reset_requires_an_affirmative_acknowledgement() {
	for reply in [
		"null",
		"{}",
		r#"{"ok":false}"#,
		r#"{"ok":"true"}"#,
		r#"{"ok":true,"second_factor":null}"#,
		r#"{"ok":true,"second_factor":{"token":"pending","factors":["totp"],"expires_in":300}}"#,
		r#"{"second_factor":{"token":"pending","factors":["totp"],"expires_in":300}}"#,
		"[true]",
		"true",
		"",
	] {
		let (url, capture) = server(200, reply).await;
		let client = Client::new(Environment::Dev, Some(&url)).unwrap();
		let result = client
			.finish_password_reset("verified", "example password")
			.await;
		assert!(matches!(result, Err(Error::InvalidPayload)), "{reply:?}");
		capture.await.unwrap();
	}
}

#[tokio::test]
async fn step_aware_password_reset_accepts_only_an_acknowledgement_or_a_usable_challenge() {
	use openbudget_api::verification::ResetStep;

	async fn reset(reply: Value) -> Result<ResetStep, Error> {
		let (url, capture) = server_lkw(200, &reply).await;
		let client = Client::new(Environment::Dev, Some(&url)).unwrap();
		let result = client.reset_step("verified", "example password").await;
		capture.await.unwrap();
		result
	}

	let challenge = json!({"token":"pending","factors":["totp","recovery_code"],"expires_in":300});
	assert!(matches!(
		reset(json!({"ok":true})).await,
		Ok(ResetStep::Changed)
	));
	let Ok(ResetStep::Verify(pending)) = reset(json!({"second_factor":challenge})).await else {
		panic!("expected a second step");
	};
	assert_eq!(pending.second_factor.token.as_deref(), Some("pending"));
	assert_eq!(pending.second_factor.factors.len(), 2);

	for reply in [
		Value::Null,
		json!([true]),
		json!(true),
		json!({}),
		json!({"ok":false}),
		json!({"ok":"true"}),
		json!({"ok":true,"token":"unconfirmed"}),
		json!({"ok":true,"second_factor":challenge}),
		json!({"ok":false,"second_factor":challenge}),
		json!([challenge]),
		json!({"second_factor":[["totp"],300,"pending"]}),
		json!({"second_factor":{"factors":["totp"],"expires_in":300}}),
		json!({"second_factor":{"token":"  ","factors":["totp"],"expires_in":300}}),
		json!({"second_factor":{"token":"pending","factors":[],"expires_in":300}}),
		json!({"second_factor":{"token":"pending","factors":["unknown"],"expires_in":300}}),
		json!({"second_factor":{"token":"pending","factors":["totp","totp"],"expires_in":300}}),
		json!({"second_factor":{"token":"pending","factors":["totp"],"expires_in":0}}),
	] {
		assert!(matches!(reset(reply).await, Err(Error::InvalidPayload)));
	}
}

#[tokio::test]
async fn money_guide_proposals_list_apply_and_dismiss_with_typed_actions() {
	use openbudget_api::AgentProposal;
	use openbudget_api::AgentProposalKind;
	use openbudget_api::AgentProposalPayload;
	use openbudget_api::AgentProposalStatus;
	use openbudget_api::ProposalEnvelopeTaxCategory;
	use openbudget_api::ProposalMoveMoney;
	use openbudget_api::ProposalTransactionTaxCategory;

	fn proposal_wire(kind: &str, payload: &Value) -> Value {
		json!({
			"id": TX_ID, "userId": PEER_ID,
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
	let _: ProposalMoveMoney = serde_json::from_value(move_action.clone()).unwrap();
	let _: ProposalTransactionTaxCategory = serde_json::from_value(line_action.clone()).unwrap();
	let _: ProposalEnvelopeTaxCategory = serde_json::from_value(envelope_action.clone()).unwrap();

	let proposal = proposal_wire("moveMoney", &move_action);
	let line = proposal_wire("setTransactionTaxCategory", &line_action);
	let envelope = proposal_wire("setEnvelopeTaxCategory", &envelope_action);
	for wire in [&proposal, &line, &envelope] {
		let _: AgentProposal = serde_json::from_value(wire.clone()).unwrap();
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
		AgentProposalPayload::SetTransactionTaxCategory(change) if change.code == "materials" && change.business_use_percent.is_none()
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
		let _: AgentProposalKind = serde_json::from_value(json!(kind)).unwrap();
	}
	for status in ["pending", "applied", "dismissed"] {
		let _: AgentProposalStatus = serde_json::from_value(json!(status)).unwrap();
	}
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

/// A wallet as API's `Wallet.toJsonForProtocol` writes it.
fn wallet_json(status: &str) -> Value {
	json!({
		"id": "wallet", "entityId": "entity", "accountId": "account",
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
		"network": "xrplMainnet",
		"address": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
		"networks": [
			{"network": "xrplMainnet", "holdingCount": 3,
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
		"network": "solanaMainnet",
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
		"network": "bitcoinMainnet",
		"address": "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa",
		"networks": [{"network": "bitcoinMainnet",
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
		"data": {"message": "Too many wallet previews. Try again in a little while."}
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
		{"id": "h1", "walletId": "wallet", "network": "xrplMainnet",
			"assetId": "native", "position": "available", "symbol": "XRP", "name": "XRP", "decimals": 6,
			"quantityRaw": "123456789012345678901234567890", "isNft": false, "spamVerdict": "clean",
			"priceCurrencyCode": "USD", "unitPrice": "0.51", "valueMinor": 6296, "priceSource": "coingecko",
			"priceQuality": "cached", "priceAsOf": "2026-12-02T09:00:00.000Z", "updatedAt": "2026-12-03T09:00:00.000Z"},
		{"id": "h2", "walletId": "wallet", "network": "xrplMainnet",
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
}

#[tokio::test]
async fn wallet_sync_and_disconnect_name_the_wallet() {
	let result = json!({
		"walletId": "wallet", "insertedTransactions": 0,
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
	// provider's message is not an API exception.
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

async fn server_lkw<T: serde::Serialize>(
	status: u16,
	response: &T,
) -> (String, tokio::task::JoinHandle<(String, Value)>) {
	let encoded = leptoskit_wire::to_bytes_with(
		response,
		leptoskit_wire::Options::lz4().human_readable(true),
	)
	.unwrap();
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let url = format!("http://{}/api", listener.local_addr().unwrap());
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
		let content_type = headers
			.lines()
			.find_map(|line| {
				let (key, value) = line.split_once(':')?;
				key.eq_ignore_ascii_case("content-type")
					.then(|| value.trim().to_owned())
			})
			.unwrap_or_default();
		let raw = &data[header_end..header_end + length];
		let body: Value = if content_type.starts_with(leptoskit_wire::CONTENT_TYPE) {
			leptoskit_wire::to_json_value(raw).unwrap()
		} else {
			serde_json::from_slice(raw).unwrap()
		};
		let head = format!(
			"HTTP/1.1 {status} response\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
			leptoskit_wire::CONTENT_TYPE,
			encoded.len()
		);
		stream.write_all(head.as_bytes()).await.unwrap();
		stream.write_all(&encoded).await.unwrap();
		(headers, body)
	});
	(url, task)
}

fn sample_spending_cuts_review() -> openbudget_api::SpendingCutsReview {
	use openbudget_api::ActiveSpendingCutTarget;
	use openbudget_api::AvoidableFeesSummary;
	use openbudget_api::EmailCrossCheckPrompt;
	use openbudget_api::EnjoyPreference;
	use openbudget_api::EnvelopeTrimFinding;
	use openbudget_api::FrequentSpendFinding;
	use openbudget_api::PossibleDuplicateFinding;
	use openbudget_api::RecurringChargeFinding;
	use openbudget_api::RisingCategoryFinding;
	use openbudget_api::SpendingCutProgress;
	use openbudget_api::SpendingCutsReview;
	use openbudget_api::SpendingReductionItem;

	SpendingCutsReview {
		entity_id: "home".into(),
		entity_name: "Household".into(),
		currency_code: "GBP".into(),
		as_of_date: "2026-12-11".into(),
		lookback_days: 90,
		progress: SpendingCutProgress {
			target: Some(ActiveSpendingCutTarget {
				monthly_target_minor: 20_000,
				currency_code: "GBP".into(),
				baseline_monthly_spend_minor: 150_000,
				baseline_window_days: 90,
				baseline_set_at: "2026-11-01T00:00:00Z".into(),
				note: Some("Trim recurring bills".into()),
			}),
			baseline_monthly_spend_minor: 150_000,
			recent_monthly_spend_minor: 135_000,
			saved_per_month_minor: 15_000,
			change_vs_baseline_minor: -15_000,
			remaining_gap_minor: 5_000,
			target_met: false,
			potential_monthly_cuts_minor: 12_500,
		},
		already_reduced_envelopes: vec![SpendingReductionItem {
			name: "Takeaways".into(),
			id: Some("env-1".into()),
			prior_monthly_minor: 18_000,
			recent_monthly_minor: 11_000,
			saved_per_month_minor: 7_000,
		}],
		already_reduced_merchants: vec![SpendingReductionItem {
			name: "Deliveroo".into(),
			id: None,
			prior_monthly_minor: 14_000,
			recent_monthly_minor: 9_000,
			saved_per_month_minor: 5_000,
		}],
		recurring_charges: vec![RecurringChargeFinding {
			merchant_key: "netflix".into(),
			merchant_name: "Netflix".into(),
			cadence: "monthly".into(),
			source: "detected".into(),
			latest_amount_minor: 1_799,
			estimated_monthly_minor: 1_799,
			charge_count: 3,
			last_charged_on: "2026-12-02".into(),
			price_increased: true,
			price_increase_minor: 200,
			account_names: vec!["Current".into()],
			envelope_name: Some("Streaming".into()),
			email_search_terms: vec!["Netflix".into()],
			note: "Price increased by £2.00 vs earlier charge.".into(),
		}],
		possible_duplicates: vec![PossibleDuplicateFinding {
			kind: "overlapping_category".into(),
			title: "Video streaming subscriptions".into(),
			merchants: vec!["Netflix".into(), "Disney+".into()],
			accounts: vec!["Current".into()],
			dates: vec!["2026-12-02".into(), "2026-12-05".into()],
			amount_minor: 1_099,
			estimated_monthly_saving_minor: 1_099,
			email_search_terms: vec!["Netflix".into(), "Disney+".into()],
			explanation: "Two active video streaming subscriptions appeared in the last 90 days."
				.into(),
		}],
		rising_categories: vec![RisingCategoryFinding {
			envelope_id: Some("env-2".into()),
			envelope_name: "Utilities".into(),
			prior_monthly_minor: 12_000,
			recent_monthly_minor: 16_000,
			increase_monthly_minor: 4_000,
			increase_bps: 3_333,
			explanation: "Monthly spend rose by 33% over the prior period.".into(),
		}],
		frequent_spend: vec![FrequentSpendFinding {
			merchant_key: "pret".into(),
			merchant_name: "Pret A Manger".into(),
			visit_count: 18,
			average_visit_minor: 450,
			monthly_spend_minor: 2_700,
			trim_quarter_monthly_minor: 675,
			envelope_name: Some("Coffee".into()),
			explanation: "18 visits across the lookback window.".into(),
		}],
		envelope_trims: vec![EnvelopeTrimFinding {
			envelope_id: "env-3".into(),
			envelope_name: "Dining out".into(),
			category_name: Some("Lifestyle".into()),
			monthly_spend_minor: 24_000,
			suggested_trim_monthly_minor: 4_800,
			preference: EnjoyPreference::CutFirst,
			explanation: "Marked as cut first; a 20% trim equals £48.00/month.".into(),
		}],
		avoidable_fees: Some(AvoidableFeesSummary {
			currency_code: "GBP".into(),
			total_spent_minor: 12_000,
			could_have_saved_up_to_minor: 6_000,
			monthly_up_to_minor: 500,
			has_saved_minor: 3_000,
			explanation: "Tracked notices and late fees over the last 12 months.".into(),
		}),
		suggested_email_queries: vec![EmailCrossCheckPrompt {
			label: "Netflix price increase".into(),
			query_hint: "from:netflix OR \"Netflix\" price OR plan".into(),
			reason: "Check whether the plan tier changed.".into(),
		}],
		assumptions: vec!["Figures use outgoing transactions in GBP.".into()],
		disclaimer: "Guidance, not advice. Check charges before cancelling.".into(),
		email_privacy_note: "OpenBudget never connects to your email or reads your inbox.".into(),
	}
}

#[tokio::test]
async fn lkw_v1_binary_roundtrip_and_json_fallback_work_for_spending_cuts() {
	let expected = sample_spending_cuts_review();

	// 1. Default Client::new sends LKW v1 binary and decodes LKW v1 binary response.
	let (url, capture) = server_lkw(200, &expected).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let review = client
		.review_spending_cuts("test-token", "home", Some(90))
		.await
		.unwrap();
	assert_eq!(review, expected);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/spendingCut/review "));
	let lower = headers.to_lowercase();
	assert!(
		lower.contains("content-type: application/vnd.leptoskit.wire.v1"),
		"{headers}"
	);
	assert!(
		lower.contains("accept: application/vnd.leptoskit.wire.v1, application/json;q=0.9"),
		"{headers}"
	);
	assert_eq!(body, json!({"entityId": "home", "lookbackDays": 90}));

	// 2. Default Client::new seamlessly falls back to decoding JSON responses.
	let (url, capture) = server(200, &serde_json::to_string(&expected).unwrap()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let review = client
		.set_spending_cut_target("test-token", "home", 20_000, Some(90), true, Some("Trim"))
		.await
		.unwrap();
	assert_eq!(review, expected);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/spendingCut/setTarget "));
	assert_eq!(
		body,
		json!({
			"entityId": "home",
			"monthlyTargetMinor": 20_000,
			"baselineWindowDays": 90,
			"resetBaseline": true,
			"note": "Trim"
		})
	);

	// 3. Client::new_json sends JSON requests and decodes JSON responses.
	let (url, capture) = server(200, &serde_json::to_string(&expected).unwrap()).await;
	let client = Client::new_json(Environment::Dev, Some(&url)).unwrap();
	let review = client
		.clear_spending_cut_target("test-token", "home")
		.await
		.unwrap();
	assert_eq!(review, expected);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/spendingCut/clearTarget "));
	let lower = headers.to_lowercase();
	assert!(lower.contains("content-type: application/json"), "{headers}");
	assert!(lower.contains("accept: application/json"), "{headers}");
	assert_eq!(body, json!({"entityId": "home"}));

	// 4. Inline enjoy preference writes questionKey enjoy_envelope:{id} via purchase/savePreference.
	let pref_reply = json!({
		"id": "pref-1",
		"entityId": "home",
		"topic": "enjoyment",
		"statement": "I enjoy spending on Dining out",
		"importance": 5,
		"questionKey": "enjoy_envelope:env-3"
	});
	let (url, capture) = server_lkw(200, &pref_reply).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let pref = client
		.save_envelope_enjoy_preference(
			"test-token",
			"home",
			"env-3",
			"Dining out",
			openbudget_api::EnjoyPreference::Enjoy,
		)
		.await
		.unwrap();
	assert_eq!(pref.importance, 5);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/purchase/savePreference "));
	assert_eq!(
		body,
		json!({
			"entityId": "home",
			"topic": "enjoyment",
			"statement": "I enjoy spending on Dining out",
			"importance": 5,
			"questionKey": "enjoy_envelope:env-3"
		})
	);
}


#[tokio::test]
async fn wallet_scan_networks_and_network_states_name_the_wallet() {
	let mut scanned = wallet_json("synced");
	scanned["network"] = json!("ethereumMainnet");
	scanned["scanNetworks"] = json!(["ethereumMainnet", "baseMainnet", "laterChain"]);
	scanned["lastSyncError"] = Value::Null;
	let (url, capture) = server(200, &scanned.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let wallet = client
		.set_wallet_scan_networks(
			"test-token",
			"wallet",
			Some(&[WalletNetwork::EthereumMainnet, WalletNetwork::BaseMainnet]),
		)
		.await
		.unwrap();
	assert_eq!(
		wallet.scan_networks,
		Some(vec![
			WalletNetwork::EthereumMainnet,
			WalletNetwork::BaseMainnet,
			WalletNetwork::Unknown
		])
	);
	assert_wallet_request(
		capture,
		"setScanNetworks",
		json!({"walletId": "wallet", "networks": ["ethereumMainnet", "baseMainnet"]}),
	)
	.await;

	let states = json!([{"id": "s1", "walletId": "wallet", "network": "baseMainnet",
		"lastReadAt": "2026-12-03T09:00:00.000Z", "lastError": null,
		"updatedAt": "2026-12-03T09:00:00.000Z"}]);
	let (url, capture) = server(200, &states.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let read = client
		.list_wallet_network_states("test-token", "wallet")
		.await
		.unwrap();
	assert_eq!(read[0].network, WalletNetwork::BaseMainnet);
	assert_eq!(read[0].last_error, None);
	assert_wallet_request(capture, "listNetworkStates", json!({"walletId": "wallet"})).await;
}

#[tokio::test]
async fn connect_wallet_on_sends_the_scan_networks() {
	let (url, capture) = server(200, &wallet_json("synced").to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	client
		.connect_wallet_on(
			"test-token",
			&ConnectWallet {
				entity_id: "entity",
				network: WalletNetwork::EthereumMainnet,
				address: "0x1111111111111111111111111111111111111111",
				label: None,
				account_name: None,
			},
			&[WalletNetwork::BaseMainnet],
		)
		.await
		.unwrap();
	assert_wallet_request(
		capture,
		"connect",
		json!({"entityId": "entity", "network": "ethereumMainnet",
			"address": "0x1111111111111111111111111111111111111111", "scanNetworks": ["baseMainnet"]}),
	)
	.await;
}

#[tokio::test]
async fn wallet_holding_verdicts_and_transactions_keep_their_figures() {
	let holding = json!({"id": "h1", "walletId": "wallet", "network": "solanaMainnet",
		"assetId": "mint", "position": "available", "decimals": 6, "quantityRaw": "5",
		"isNft": false, "spamVerdict": "hiddenByUser", "priceQuality": "unpriced",
		"unitPrice": null, "costBasisMinor": 120, "realizedPnlMinor": -15});
	let (url, capture) = server(200, &holding.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let read = client
		.set_wallet_holding_verdict("test-token", "h1", openbudget_api::HoldingVerdict::HiddenByUser)
		.await
		.unwrap();
	assert_eq!(read.spam_verdict, SpamVerdict::HiddenByUser);
	assert_eq!(read.cost_basis_minor, Some(120));
	assert_eq!(read.realized_pnl_minor, Some(-15));
	assert_wallet_request(
		capture,
		"setHoldingVerdict",
		json!({"walletHoldingId": "h1", "verdict": "hiddenByUser"}),
	)
	.await;

	let transactions = json!([{"id": "t1", "walletId": "wallet", "network": "solanaMainnet",
		"signature": "sig", "occurredAt": "2026-12-01T09:00:00+00:00", "slot": 7,
		"description": "Swap", "txType": "SWAP", "source": "JUPITER", "category": "Trading",
		"tags": ["tag"], "memo": null, "pnlCurrencyCode": "USD", "costBasisMinor": 1000,
		"proceedsMinor": 1250, "realizedPnlMinor": 250}]);
	let (url, capture) = server(200, &transactions.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let read = client
		.list_wallet_transactions("test-token", "wallet", Some("2026-12-02T00:00:00Z"), Some(50))
		.await
		.unwrap();
	assert_eq!(read[0].tags.as_deref(), Some(&["tag".to_owned()][..]));
	assert_eq!(read[0].realized_pnl_minor, Some(250));
	assert_wallet_request(
		capture,
		"listTransactions",
		json!({"walletId": "wallet", "before": "2026-12-02T00:00:00Z", "limit": 50}),
	)
	.await;

	let (url, capture) = server(200, &transactions[0].to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let tags = ["tag".to_owned()];
	client
		.update_wallet_transaction_metadata(
			"test-token",
			"t1",
			&openbudget_api::WalletTransactionMetadata {
				category: Some("Trading"),
				tags: Some(&tags),
				memo: None,
			},
		)
		.await
		.unwrap();
	assert_wallet_request(
		capture,
		"updateTransactionMetadata",
		json!({"walletTransactionId": "t1", "category": "Trading", "tags": ["tag"]}),
	)
	.await;
}

#[tokio::test]
async fn wallet_tax_year_summaries_keep_currency_and_minor_units() {
	let summaries = json!([{"walletId": "wallet", "taxYear": 2025, "transactionCount": 3,
		"pnlCurrencyCode": "USD", "realizedPnlMinor": 250, "proceedsMinor": 1250,
		"costBasisMinor": 1000}]);
	let (url, capture) = server(200, &summaries.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let read = client
		.list_wallet_tax_year_summaries("test-token", "wallet")
		.await
		.unwrap();
	assert_eq!(read[0].tax_year, 2025);
	assert_eq!(read[0].pnl_currency_code, "USD");
	assert_eq!(read[0].realized_pnl_minor, 250);
	assert_wallet_request(capture, "listTaxYearSummaries", json!({"walletId": "wallet"})).await;
}

#[tokio::test]
async fn a_wallet_reader_that_is_not_set_up_is_named_without_its_text() {
	let body = json!({"code": "WalletProviderException",
		"message": "Solana wallets are not set up on this server yet. No wallet data was changed."});
	let (url, _capture) = server(503, &body.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let error = client.sync_wallet("test-token", "wallet").await.unwrap_err();
	assert!(matches!(
		error,
		Error::Server {
			status: 503,
			exception: Some(ServerException::WalletProvider)
		}
	));
	assert!(!format!("{error:?}").contains("not set up"));
}

/// `entity/update` carries only the settings being changed, beside the
/// budget's id, and returns the budget as saved.
#[tokio::test]
async fn updating_a_budget_sends_only_the_changed_settings() {
	use openbudget_api::UpdateEntity;
	let saved = r#"{"id":"home","ownerId":"user","name":"Home","kind":"company","countryCode":"GB",
		"baseCurrencyCode":"GBP","timeZone":"Europe/Dublin","accountingMode":"cash",
		"fiscalYearEndMonth":3,"fiscalYearEndDay":31,"includeInNetWorth":false,"sortOrder":0}"#;
	for (changes, expected) in [
		(
			UpdateEntity { time_zone: Some("Europe/Dublin"), ..Default::default() },
			json!({"entityId":"home","timeZone":"Europe/Dublin"}),
		),
		(
			UpdateEntity {
				fiscal_year_end_month: Some(3),
				fiscal_year_end_day: Some(31),
				..Default::default()
			},
			json!({"entityId":"home","fiscalYearEndMonth":3,"fiscalYearEndDay":31}),
		),
		(
			UpdateEntity {
				include_in_net_worth: Some(false),
				clear_linked_personal_entity: true,
				..Default::default()
			},
			json!({"entityId":"home","includeInNetWorth":false,"clearLinkedPersonalEntity":true}),
		),
		(
			UpdateEntity {
				linked_personal_entity_id: Some("me"),
				base_currency_code: Some("EUR"),
				name: Some("Shop"),
				sort_order: Some(2),
				..Default::default()
			},
			json!({"entityId":"home","linkedPersonalEntityId":"me","baseCurrencyCode":"EUR","name":"Shop","sortOrder":2}),
		),
		(
			UpdateEntity { country_code: Some("GB"), ..Default::default() },
			json!({"entityId":"home","countryCode":"GB"}),
		),
	] {
		let (url, capture) = server(200, saved).await;
		let client = Client::new_json(Environment::Dev, Some(&url)).unwrap();
		let entity = client.update_entity("test-token", "home", &changes).await.unwrap();
		assert_eq!(entity.time_zone, "Europe/Dublin");
		let (headers, body) = capture.await.unwrap();
		assert!(headers.starts_with("POST /api/entity/update "), "{headers}");
		assert_eq!(body, expected);
	}
	// A reply for another budget is not taken as this one saved.
	let (url, _capture) = server(200, &saved.replace("\"home\"", "\"other\"")).await;
	let client = Client::new_json(Environment::Dev, Some(&url)).unwrap();
	assert!(matches!(
		client.update_entity("test-token", "home", &UpdateEntity::default()).await,
		Err(Error::InvalidPayload)
	));
}

/// A refused country change says which saved thing holds the country; an
/// unknown reason, and any other refusal, stay a plain validation error.
#[tokio::test]
async fn a_refused_country_change_carries_its_reason() {
	use openbudget_api::CountryProblem;
	use openbudget_api::UpdateEntity;
	for (reason, expected) in [
		("countryNotServed", ServerException::Country(CountryProblem::NotServed)),
		("countryTaxProfile", ServerException::Country(CountryProblem::TaxProfile)),
		("countryBooks", ServerException::Country(CountryProblem::Books)),
		("countryLinkedBudget", ServerException::Country(CountryProblem::LinkedBudget)),
		("countryTaxCategories", ServerException::Country(CountryProblem::TaxCategories)),
		("somethingNew", ServerException::Validation),
	] {
		let body = format!(r#"{{"code":"ValidationException","message":"private","reason":"{reason}"}}"#);
		let (url, _capture) = server(400, &body).await;
		let client = Client::new_json(Environment::Dev, Some(&url)).unwrap();
		let changes = UpdateEntity { country_code: Some("GB"), ..Default::default() };
		let error = client.update_entity("test-token", "home", &changes).await.unwrap_err();
		assert!(!format!("{error:?}").contains("private"));
		assert!(
			matches!(&error, Error::Server { status: 400, exception: Some(found) } if *found == expected),
			"{reason}: {error:?}"
		);
	}
}

/// Where a budget pays tax is read and saved whole, the main country first,
/// with only what was said about each. A budget nobody has answered for says
/// so with an empty list and no `taxCountryCode`.
#[tokio::test]
async fn where_a_budget_pays_tax_is_read_and_saved_whole() {
	use openbudget_api::TaxBasis;
	use openbudget_api::TaxCountryAnswer;
	let entity = |country: &str, tax: Value| {
		json!({"id":"home","ownerId":"user","name":"Home","kind":"individual","countryCode":country,
			"taxCountryCode":tax,"baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope",
			"fiscalYearEndMonth":4,"fiscalYearEndDay":5})
	};
	let unsaid = json!({"entity": entity("US", Value::Null), "countries": []}).to_string();
	let (url, capture) = server(200, &unsaid).await;
	let client = Client::new_json(Environment::Dev, Some(&url)).unwrap();
	let read = client.tax_countries("test-token", "home").await.unwrap();
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/entity/listTaxCountries "), "{headers}");
	assert_eq!(body, json!({"entityId":"home"}));
	assert!(read.countries.is_empty());
	assert_eq!((read.entity.tax_country(), &*read.entity.country_code), (None, "US"));

	let said = json!({"entity": entity("GB", json!("GB")), "countries": [
		{"id":"1","countryCode":"GB","basis":"resident","startsOn":null,"endsOn":null,"isMain":true},
		{"id":"2","countryCode":"US","basis":"liable","startsOn":"2026-08-01T00:00:00Z","endsOn":null,"isMain":false},
	]})
	.to_string();
	let (url, capture) = server(200, &said).await;
	let client = Client::new_json(Environment::Dev, Some(&url)).unwrap();
	let mut answers = vec![TaxCountryAnswer::new("GB"), TaxCountryAnswer::new("US")];
	answers[1].basis = Some(TaxBasis::Liable);
	let saved = client.save_tax_countries("test-token", "home", &answers).await.unwrap();
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/entity/saveTaxCountries "), "{headers}");
	assert_eq!(
		body,
		json!({"entityId":"home","countries":[{"countryCode":"GB"},{"countryCode":"US","basis":"liable"}]})
	);
	assert_eq!(saved.entity.tax_country(), Some("GB"));
	assert!(saved.countries[0].is_main && !saved.countries[1].is_main);
	// What was read goes back as it was, dates and all.
	let again: TaxCountryAnswer = saved.countries[1].clone().into();
	assert_eq!(again.basis, Some(TaxBasis::Liable));
	assert_eq!(again.starts_on.as_deref(), Some("2026-08-01T00:00:00Z"));

	// A reply for another budget is not taken as this one's.
	let (url, _capture) = server(200, &said.replace("\"home\"", "\"other\"")).await;
	let client = Client::new_json(Environment::Dev, Some(&url)).unwrap();
	assert!(matches!(client.tax_countries("test-token", "home").await, Err(Error::InvalidPayload)));
}

/// Deleting a budget names it, and a name that does not match is refused
/// as a validation error the screen can explain.
#[tokio::test]
async fn deleting_a_budget_sends_the_typed_name() {
	let (url, capture) = server(200, "null").await;
	let client = Client::new_json(Environment::Dev, Some(&url)).unwrap();
	client.delete_entity("test-token", "home", "Home").await.unwrap();
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/entity/delete "), "{headers}");
	assert_eq!(body, json!({"entityId":"home","confirmName":"Home"}));

	let (url, _capture) = server(
		400,
		r#"{"code":"ValidationException","message":"Type the exact entity name to confirm deletion"}"#,
	)
	.await;
	let client = Client::new_json(Environment::Dev, Some(&url)).unwrap();
	assert!(matches!(
		client.delete_entity("test-token", "home", "home").await,
		Err(Error::Server { status: 400, exception: Some(ServerException::Validation) })
	));
}

/// One summaries read carries each budget's counts and figures for Home;
/// a server that sends only the budget and month leaves them unknown.
#[tokio::test]
async fn budget_summaries_carry_home_counts_when_the_server_sends_them() {
	let reply = r#"[{"entity":{"id":"home","ownerId":"user","name":"Home","kind":"individual","countryCode":"GB",
		"baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope",
		"fiscalYearEndMonth":4,"fiscalYearEndDay":5},
		"month":202612,"readyToAssignMinor":9007199254740991,"overspentEnvelopeCount":2,"netWorthMinor":-150,
		"netWorthComplete":false,"uncategorizedCount":3,"pendingProposalCount":1,"dueRecurringCount":4,"role":"owner"},
		{"entity":{"id":"old","ownerId":"user","name":"Old","kind":"individual","countryCode":"GB",
		"baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope",
		"fiscalYearEndMonth":4,"fiscalYearEndDay":5},"month":202612}]"#;
	let (url, capture) = server(200, reply).await;
	let client = Client::new_json(Environment::Dev, Some(&url)).unwrap();
	let summaries = client.list_entity_summaries("test-token").await.unwrap();
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/entity/listSummaries "), "{headers}");
	assert_eq!(body, json!({}));
	let home = &summaries[0];
	assert_eq!(home.ready_to_assign_minor, Some(9_007_199_254_740_991));
	assert_eq!(home.overspent_envelope_count, Some(2));
	assert_eq!(home.uncategorized_count, Some(3));
	assert_eq!(home.pending_proposal_count, Some(1));
	assert_eq!(home.due_recurring_count, Some(4));
	assert_eq!(home.net_worth_minor, Some(-150));
	assert_eq!(home.net_worth_complete, Some(false));
	let old = &summaries[1];
	assert_eq!(old.overspent_envelope_count, None);
	assert_eq!(old.due_recurring_count, None);
	assert_eq!(old.role, None);
}

#[tokio::test]
async fn quote_metadata_and_structured_miss() {
	let (url, capture) = server(200, r#"{"fromCurrencyCode":"JPY","toCurrencyCode":"KWD","rate":"0.00204666666667","rateDate":"2026-03-09","source":"market","fetchedAt":"2026-03-09T02:00:00Z","isStale":false}"#).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let reply = client.fx_quote_with_metadata("token", "JPY", "KWD", "2026-03-09").await.unwrap();
	assert_eq!(reply.fetched_at.as_deref(), Some("2026-03-09T02:00:00Z"));
	assert_eq!(reply.quote.rate, "0.00204666666667");
	assert_eq!(capture.await.unwrap().1["date"], "2026-03-09");
	let (url, capture) = server(400, r#"{"className":"FxRateUnavailableException","code":"FxRateUnavailableException","message":"Exchange rate not available","fromCurrencyCode":"EUR","toCurrencyCode":"JPY","date":"2026-03-09T00:00:00.000Z"}"#).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert!(matches!(
		client.fx_quote("token", "EUR", "JPY", "2026-03-09").await,
		Err(Error::Server { status: 400, exception: Some(ServerException::FxRateUnavailable) })
	));
	capture.await.unwrap();
}

#[tokio::test]
async fn billing_reads_the_offer_and_classifies_rail_and_payment_refusals() {
	let (url, capture) = server(
		200,
		r#"{"plans":[{"planId":"openbudget_plus_monthly","priceMinor":2000,"currencyCode":"USD","interval":"month","includedGuideUsageMinor":500,"includesPrivacy":false,"card":true,"usdc":false,"storeProducts":[]}],"store":{"appleApiKey":null,"googleApiKey":null}}"#,
	)
	.await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let offer = client.billing_offer("test-token").await.unwrap();
	assert_eq!(offer.plans[0].price_minor, 2000);
	assert!(offer.plans[0].card);
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with("POST /api/billing/getOffer "));
	assert!(
		headers
			.to_lowercase()
			.contains("authorization: bearer test-token")
	);
	assert_eq!(body, json!({}));

	for (code, expected) in [
		("BillingRailUnavailableException", ServerException::BillingRailUnavailable),
		("BillingPaymentPendingException", ServerException::BillingPaymentPending),
		(
			"BillingPaymentInProgressException",
			ServerException::BillingPaymentInProgress,
		),
		("EntitlementRequiredException", ServerException::EntitlementRequired),
	] {
		let (url, _capture) = server(503, &format!(r#"{{"code":"{code}","message":"x"}}"#)).await;
		let client = Client::new(Environment::Dev, Some(&url)).unwrap();
		match client
			.confirm_solana_subscription("test-token", "wallet", "message", "signature")
			.await
		{
			Err(Error::Server { exception, .. }) => assert_eq!(exception, Some(expected), "{code}"),
			other => panic!("{code}: {other:?}"),
		}
	}
}

/// Asserts one captured household request: its path, the caller's token
/// and the exact body.
async fn assert_call(capture: tokio::task::JoinHandle<(String, Value)>, path: &str, expected: Value) {
	let (headers, body) = capture.await.unwrap();
	assert!(headers.starts_with(&format!("POST /api/{path} ")), "{headers}");
	assert!(headers.to_lowercase().contains("authorization: bearer test-token"));
	assert_eq!(body, expected);
}

const ACCOUNT_VIEW: &str = r#"{"id":"account","entityId":"entity","name":"Current","kind":"checking","currencyCode":"GBP","balanceSource":"transactions","balanceMinor":-1250,"onBudget":true,"institutionId":null,"reportedBalanceMinor":4200,"reportedBalanceAt":"2026-12-01T08:00:00.000Z","ledgerAccountId":null,"reconciledThroughDate":null,"note":"Joint","sortOrder":2,"closedAt":null,"createdAt":"2026-01-01T00:00:00.000Z","updatedAt":"2026-12-01T08:00:00.000Z"}"#;

#[tokio::test]
async fn an_account_loads_in_full_and_accounts_reorder() {
	let (url, capture) = server(200, ACCOUNT_VIEW).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let account = client.account("test-token", "account").await.unwrap();
	assert_eq!(account.kind, openbudget_api::AccountKind::Checking);
	assert_eq!(account.balance_source, openbudget_api::AccountBalanceSource::Transactions);
	assert_eq!((account.balance_minor, account.reported_balance_minor), (-1250, Some(4200)));
	assert_eq!((account.note.as_deref(), account.sort_order), (Some("Joint"), 2));
	assert_call(capture, "account/get", json!({"accountId": "account"})).await;

	// An answer for another account is refused, as for the note.
	let (url, _) = server(200, ACCOUNT_VIEW).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert!(matches!(client.account("test-token", "other").await, Err(Error::InvalidPayload)));

	let (url, capture) = server(200, &format!("[{ACCOUNT_VIEW}]")).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let ordered = client.reorder_accounts("test-token", "entity", &["account"]).await.unwrap();
	assert_eq!(ordered[0].id, "account");
	assert_call(capture, "account/reorder", json!({"entityId": "entity", "accountIds": ["account"]})).await;
}

#[tokio::test]
async fn plan_groups_load_reorder_and_delete_and_an_envelope_loads() {
	let group = json!({"id": "group", "entityId": "entity", "name": "Bills", "isHidden": false, "sortOrder": 0});
	let (url, capture) = server(200, &group.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert_eq!(client.category("test-token", "group").await.unwrap().name, "Bills");
	assert_call(capture, "category/get", json!({"categoryId": "group"})).await;

	let (url, capture) = server(200, &json!([group]).to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let groups = client.reorder_categories("test-token", "entity", &["group"]).await.unwrap();
	assert_eq!(groups[0].id.as_deref(), Some("group"));
	assert_call(capture, "category/reorder", json!({"entityId": "entity", "categoryIds": ["group"]})).await;

	let (url, capture) = server(200, "null").await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	client.delete_category("test-token", "group").await.unwrap();
	assert_call(capture, "category/delete", json!({"categoryId": "group"})).await;

	let envelope = json!({"id": "rent", "entityId": "entity", "categoryId": "group", "name": "Rent",
		"sortOrder": 0, "note": null, "taxCategoryCode": null, "isHidden": false});
	let (url, capture) = server(200, &envelope.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert_eq!(client.envelope("test-token", "rent").await.unwrap().category_id, "group");
	assert_call(capture, "envelope/get", json!({"envelopeId": "rent"})).await;
}

#[tokio::test]
async fn a_schedule_moves_account_and_pauses_through_update() {
	let schedule = json!({
		"id": "schedule", "entityId": "entity", "accountId": "savings", "description": "Rent",
		"amountMinor": -12345, "frequency": "monthly", "nextDate": "2027-01-31T00:00:00.000Z", "isActive": true
	});
	let (url, capture) = server(200, &schedule.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let moved = client.move_recurring_to_account("test-token", "schedule", "savings").await.unwrap();
	assert_eq!(moved.account_id, "savings");
	assert_recurring_request(capture, "update", json!({"recurringTransactionId": "schedule", "accountId": "savings"})).await;

	let mut paused = schedule.clone();
	paused["isActive"] = json!(false);
	let (url, capture) = server(200, &paused.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	assert!(!client.set_recurring_active("test-token", "schedule", false).await.unwrap().is_active);
	assert_recurring_request(capture, "update", json!({"recurringTransactionId": "schedule", "isActive": false})).await;
}

#[tokio::test]
async fn an_invite_reports_whether_its_link_was_mailed() {
	let created = json!({
		"invite": {"id": "invite", "entityId": "entity", "email": "guest@example.test", "role": "viewer",
			"expiresAt": "2026-12-13T10:00:00.000Z", "createdAt": "2026-12-06T10:00:00.000Z"},
		"token": "obi_abc",
		"emailSent": true
	});
	let (url, capture) = server(200, &created.to_string()).await;
	let client = Client::new(Environment::Dev, Some(&url)).unwrap();
	let invite = client
		.invite_member("test-token", "entity", openbudget_api::EntityRole::Viewer, Some("guest@example.test"))
		.await
		.unwrap();
	assert!(invite.email_sent);
	assert_eq!(invite.token, "obi_abc");
	assert_call(capture, "member/invite", json!({"entityId": "entity", "role": "viewer", "email": "guest@example.test"})).await;
}
