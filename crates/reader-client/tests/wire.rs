use openbudget_reader_client::Client;
use openbudget_reader_client::Error;
use openbudget_reader_client::Input;
use openbudget_reader_client::MediaType;
use openbudget_reader_client::ProblemCode;
use openbudget_reader_client::Progress;
use openbudget_reader_client::ReceiptCodes;
use openbudget_reader_client::Submission;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::net::TcpListener;
use uuid::Uuid;

const ENTITY: Uuid = Uuid::from_u128(100);
const JOB: Uuid = Uuid::from_u128(101);

async fn exchange(
	listener: &TcpListener,
	method: &str,
	path: &str,
	status: &str,
	reply: Value,
) -> Vec<u8> {
	let (socket, _) = listener.accept().await.unwrap();
	let mut socket = BufReader::new(socket);
	let mut line = String::new();
	socket.read_line(&mut line).await.unwrap();
	assert_eq!(line, format!("{method} {path} HTTP/1.1\r\n"));
	let mut length = 0;
	let mut signed = false;
	let mut content_type = None;
	loop {
		line.clear();
		socket.read_line(&mut line).await.unwrap();
		if line == "\r\n" {
			break;
		}
		let (name, value) = line.split_once(':').unwrap();
		match name.to_ascii_lowercase().as_str() {
			"content-length" => length = value.trim().parse().unwrap(),
			"authorization" => signed = value.trim() == "Bearer test-access-token",
			"content-type" => content_type = Some(value.trim().to_owned()),
			_ => {}
		}
	}
	assert!(signed);
	assert_eq!(
		content_type.as_deref(),
		(method == "POST").then_some("application/json")
	);
	let mut body = vec![0; length];
	socket.read_exact(&mut body).await.unwrap();
	let reply = reply.to_string();
	socket.get_mut().write_all(format!(
		"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
		reply.len(),
	).as_bytes()).await.unwrap();
	body
}

#[tokio::test]
async fn submit_upload_and_poll_use_the_versioned_bearer_wire_contract() {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let origin = format!("http://{}", listener.local_addr().unwrap());
	let server = tokio::spawn(async move {
		let base = format!("/api/reader/v1/budgets/{ENTITY}/jobs");
		let body = exchange(
			&listener,
			"POST",
			&base,
			"202 Accepted",
			json!({
				"job_id": JOB, "expires_in_seconds": 600, "progress": {"status": "preparing"},
			}),
		)
		.await;
		assert_eq!(
			serde_json::from_slice::<Value>(&body).unwrap(),
			json!({
				"input": {"type": "file", "mime": "text/plain", "data": "Y29mZmVlIDQuNTA="},
				"context": {"currency": "GBP", "locale": "en-GB", "today": "2026-12-03",
					"accounts": [{"id": "00000000-0000-0000-0000-000000000003", "name": "Current"}],
					"categories": []}
			})
		);
		let path = format!("{base}/{JOB}");
		assert!(
			exchange(
				&listener,
				"GET",
				&path,
				"200 OK",
				json!({
					"status": "complete",
					"result": {
						"kind": "receipt", "confidence": "high",
						"total": {"minor": 450, "currency": "GBP"},
						"actions": [{"summary": "Review", "change": {"type": "nothing"}}],
					}
				})
			)
			.await
			.is_empty()
		);
		exchange(
			&listener,
			"GET",
			&path,
			"404 Not Found",
			json!({
				"code": "job_unavailable", "message": "This reader job is unavailable or has expired."
			}),
		)
		.await;
	});
	let client = Client::new(&origin).unwrap();
	let submission = Submission {
		input: Input::file(MediaType::Text, b"coffee 4.50").unwrap(),
		context: serde_json::from_value(json!({
			"currency": "GBP", "locale": "en-GB", "today": "2026-12-03",
			"accounts": [{"id": "00000000-0000-0000-0000-000000000003", "name": "Current"}],
		}))
		.unwrap(),
	};

	let accepted = client
		.submit("test-access-token", ENTITY, &submission)
		.await
		.unwrap();
	assert_eq!(accepted.job_id, Some(JOB));
	assert_eq!(accepted.expires_in_seconds, 600);
	assert_eq!(accepted.progress, Progress::Preparing);
	let result = client.poll("test-access-token", ENTITY, JOB).await.unwrap();
	let Progress::Complete { result } = result else {
		panic!("expected completed job")
	};
	assert_eq!(result.total.unwrap().minor, 450);
	let error = client
		.poll("test-access-token", ENTITY, JOB)
		.await
		.unwrap_err();
	assert!(
		matches!(error, Error::Rejected { status: 404, problem, .. } if problem.code == ProblemCode::JobUnavailable)
	);
	server.await.unwrap();
}

#[test]
fn a_kept_receipt_is_a_reference_without_file_data() {
	let receipt = Uuid::from_u128(77);
	let codes = ReceiptCodes::new(vec!["Receipt £23.80".into()]).unwrap();
	let input = Input::receipt(receipt, codes.clone()).unwrap();
	assert_eq!(
		serde_json::to_value(input).unwrap(),
		json!({
			"type": "receipt",
			"receipt_id": receipt,
			"receipt_qr_codes": codes,
		})
	);
	assert!(matches!(
		Input::receipt(Uuid::nil(), ReceiptCodes::default()),
		Err(ProblemCode::InvalidRequest)
	));
}

#[tokio::test]
async fn client_rejects_unsafe_origins_and_oversized_inputs() {
	for origin in [
		"http://192.0.2.1",
		"https://user@example.invalid",
		"https://example.invalid/subpath",
		"https://example.invalid/?x=1",
		"https://example.invalid/#x",
	] {
		assert!(
			matches!(Client::new(origin), Err(Error::InvalidOrigin)),
			"{origin}"
		);
	}
	assert!(Client::new("http://127.0.0.1").is_ok());
	assert!(matches!(
		Input::file(
			MediaType::Pdf,
			&vec![0; openbudget_reader_client::MAX_FILE_BYTES + 1]
		),
		Err(ProblemCode::InputTooLarge),
	));
}
