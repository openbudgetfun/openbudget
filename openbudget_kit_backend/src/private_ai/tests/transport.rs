//! The production transport against a local listener: it connects only to
//! the pinned addresses, and it tells a request that never left from one
//! lost after it was sent, which decides whether the call is charged.

use std::net::IpAddr;
use std::net::SocketAddr;
use std::time::Duration;

use axum::body::Bytes;
use axum::http::Method;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use url::Url;

use crate::private_ai::transport::EnclaveError;
use crate::private_ai::transport::EnclaveRequest;
use crate::private_ai::transport::EnclaveTransport;
use crate::private_ai::transport::HttpEnclave;

const LOCAL: &str = "127.0.0.1";

/// A request to a name that never resolves (`.invalid`), pinned to `pinned`.
fn request(port: u16, pinned: Vec<IpAddr>, timeout: Duration, max_response_bytes: usize) -> EnclaveRequest {
	EnclaveRequest {
		method: Method::POST,
		url: Url::parse(&format!("http://enclave.invalid:{port}/v1/chat/completions")).unwrap(),
		headers: Vec::new(),
		body: Bytes::from_static(b"sealed"),
		timeout,
		max_response_bytes,
		pinned,
	}
}

/// Accepts one connection, reads the request, then does `then` with it.
async fn listener(then: impl FnOnce(tokio::net::TcpStream) -> futures_util::future::BoxFuture<'static, ()> + Send + 'static) -> SocketAddr {
	let listener = TcpListener::bind((LOCAL, 0)).await.unwrap();
	let address = listener.local_addr().unwrap();
	tokio::spawn(async move {
		let (mut stream, _) = listener.accept().await.unwrap();
		let mut buffer = vec![0_u8; 64 * 1024];
		let _ = stream.read(&mut buffer).await;
		then(stream).await;
	});
	address
}

fn answer(body: &'static [u8]) -> impl FnOnce(tokio::net::TcpStream) -> futures_util::future::BoxFuture<'static, ()> + Send + 'static {
	move |mut stream| {
		Box::pin(async move {
			let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
			let _ = stream.write_all(head.as_bytes()).await;
			let _ = stream.write_all(body).await;
			let _ = stream.shutdown().await;
		})
	}
}

#[tokio::test]
async fn the_request_goes_to_the_pinned_address_and_no_other() {
	let address = listener(answer(b"sealed-reply")).await;
	let reply = HttpEnclave
		.send(request(address.port(), vec![LOCAL.parse().unwrap()], Duration::from_secs(10), 1024))
		.await
		.expect("the pinned address answered, though the name resolves nowhere");
	assert_eq!(reply.status, 200);
	assert_eq!(&reply.body[..], b"sealed-reply");
}

#[tokio::test]
async fn a_connection_that_cannot_be_made_was_never_sent() {
	// Bound and dropped: nothing listens on this port.
	let port = TcpListener::bind((LOCAL, 0)).await.unwrap().local_addr().unwrap().port();
	let outcome = HttpEnclave
		.send(request(port, vec![LOCAL.parse().unwrap()], Duration::from_secs(10), 1024))
		.await;
	assert_eq!(outcome.unwrap_err(), EnclaveError::NotSent);
	// With no pinned address there is nowhere to connect.
	let outcome = HttpEnclave.send(request(port, Vec::new(), Duration::from_secs(10), 1024)).await;
	assert_eq!(outcome.unwrap_err(), EnclaveError::NotSent);
}

#[tokio::test]
async fn an_answer_that_never_comes_after_sending_is_lost() {
	let address = listener(|stream| {
		Box::pin(async move {
			tokio::time::sleep(Duration::from_secs(30)).await;
			drop(stream);
		})
	})
	.await;
	let outcome = HttpEnclave
		.send(request(address.port(), vec![LOCAL.parse().unwrap()], Duration::from_millis(300), 1024))
		.await;
	assert_eq!(outcome.unwrap_err(), EnclaveError::Lost);
}

#[tokio::test]
async fn a_connection_closed_after_sending_is_lost() {
	let address = listener(|stream| Box::pin(async move { drop(stream) })).await;
	let outcome = HttpEnclave
		.send(request(address.port(), vec![LOCAL.parse().unwrap()], Duration::from_secs(10), 1024))
		.await;
	assert_eq!(outcome.unwrap_err(), EnclaveError::Lost);
}

#[tokio::test]
async fn a_reply_past_the_limit_is_too_large() {
	let address = listener(answer(&[b'x'; 2048])).await;
	let outcome = HttpEnclave
		.send(request(address.port(), vec![LOCAL.parse().unwrap()], Duration::from_secs(10), 1024))
		.await;
	assert_eq!(outcome.unwrap_err(), EnclaveError::TooLarge);
}
