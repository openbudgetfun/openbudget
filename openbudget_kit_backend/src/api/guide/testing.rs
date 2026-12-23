//! A scripted provider for tests: it answers queued responses in order,
//! records every request, and resolves every host to fixed addresses.

use std::collections::VecDeque;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use serde_json::json;

use super::transport::GuideTransport;
use super::transport::ProviderRequest;
use super::transport::ProviderResponse;
use super::transport::TransportError;

/// One queued answer.
#[derive(Clone, Debug)]
pub enum Scripted {
	Json(u16, Value),
	Raw(u16, Vec<u8>),
	/// A status with nothing but how long to wait.
	Busy(u16, Option<Duration>),
	Fail(TransportError),
}

/// A recorded request with its decoded body.
#[derive(Clone, Debug)]
pub struct Recorded {
	pub url: String,
	pub api_key: String,
	pub body: Value,
	pub raw_body: String,
	pub pinned: Option<Vec<IpAddr>>,
}

pub struct ScriptedTransport {
	addresses: Option<Vec<IpAddr>>,
	queue: Mutex<VecDeque<Scripted>>,
	pub requests: Mutex<Vec<Recorded>>,
}

impl ScriptedTransport {
	#[must_use]
	pub fn new(responses: Vec<Value>) -> Arc<Self> {
		Self::with(responses.into_iter().map(|r| Scripted::Json(200, r)).collect())
	}

	#[must_use]
	pub fn with(responses: Vec<Scripted>) -> Arc<Self> {
		Arc::new(Self {
			addresses: Some(vec!["203.0.113.10".parse().expect("ip")]),
			queue: Mutex::new(responses.into()),
			requests: Mutex::new(Vec::new()),
		})
	}

	#[must_use]
	pub fn resolving(addresses: Vec<IpAddr>) -> Arc<Self> {
		Arc::new(Self {
			addresses: Some(addresses),
			queue: Mutex::new(VecDeque::new()),
			requests: Mutex::new(Vec::new()),
		})
	}

	#[must_use]
	pub fn unresolvable() -> Arc<Self> {
		Arc::new(Self {
			addresses: None,
			queue: Mutex::new(VecDeque::new()),
			requests: Mutex::new(Vec::new()),
		})
	}

	/// Every request so far, oldest first.
	#[must_use]
	pub fn recorded(&self) -> Vec<Recorded> {
		self.requests.lock().expect("lock").clone()
	}
}

#[async_trait]
impl GuideTransport for ScriptedTransport {
	async fn lookup(&self, _host: &str) -> std::io::Result<Vec<IpAddr>> {
		self.addresses
			.clone()
			.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no such host"))
	}

	async fn post(&self, request: ProviderRequest) -> Result<ProviderResponse, TransportError> {
		let raw_body = String::from_utf8_lossy(&request.body).into_owned();
		self.requests.lock().expect("lock").push(Recorded {
			url: request.url.to_string(),
			api_key: request.api_key.clone(),
			body: serde_json::from_slice(&request.body).unwrap_or(Value::Null),
			raw_body,
			pinned: request.pinned.clone(),
		});
		let next = self.queue.lock().expect("lock").pop_front();
		match next {
			None => Ok(ProviderResponse {
				status: 500,
				body: br#"{"error":"no response queued"}"#.to_vec(),
				retry_after: None,
			}),
			Some(Scripted::Json(status, body)) => Ok(ProviderResponse {
				status,
				body: serde_json::to_vec(&body).expect("json"),
				retry_after: None,
			}),
			Some(Scripted::Raw(status, body)) => Ok(ProviderResponse { status, body, retry_after: None }),
			Some(Scripted::Busy(status, retry_after)) => Ok(ProviderResponse { status, body: Vec::new(), retry_after }),
			Some(Scripted::Fail(error)) => Err(error),
		}
	}
}

/// Set by the tests that ask a real provider, which is busy for real.
pub static REAL_PROVIDER: AtomicBool = AtomicBool::new(false);

/// How long a test waits before asking again: no time, unless the provider
/// is a real one.
pub fn waits(real: [Duration; 2]) -> [Duration; 2] {
	if REAL_PROVIDER.load(Ordering::Relaxed) {
		real
	} else {
		[Duration::from_millis(1); 2]
	}
}

/// The `usage` block of a completion.
#[must_use]
pub fn usage(prompt_tokens: i64, cached_tokens: Option<i64>, completion_tokens: i64) -> Value {
	let mut usage = json!({
		"prompt_tokens": prompt_tokens,
		"completion_tokens": completion_tokens,
	});
	if let Some(cached) = cached_tokens {
		usage["prompt_tokens_details"] = json!({ "cached_tokens": cached });
	}
	usage
}

/// A plain text completion with 1000 prompt and 200 completion tokens.
#[must_use]
pub fn text_response(text: &str) -> Value {
	text_response_with(text, 1000, None, 200)
}

#[must_use]
pub fn text_response_with(
	text: &str,
	prompt_tokens: i64,
	cached_tokens: Option<i64>,
	completion_tokens: i64,
) -> Value {
	json!({
		"id": "chatcmpl-test",
		"object": "chat.completion",
		"model": "test-model",
		"choices": [{
			"index": 0,
			"message": { "role": "assistant", "content": text },
			"finish_reason": "stop",
		}],
		"usage": usage(prompt_tokens, cached_tokens, completion_tokens),
	})
}

/// A completion that asks for one tool call.
#[must_use]
pub fn tool_response(name: &str, arguments: &Value, id: &str) -> Value {
	tool_calls_response(&[(name, arguments.clone(), id)])
}

/// A completion that asks for several tool calls at once.
#[must_use]
pub fn tool_calls_response(calls: &[(&str, Value, &str)]) -> Value {
	let tool_calls: Vec<Value> = calls
		.iter()
		.map(|(name, arguments, id)| {
			json!({
				"id": id,
				"type": "function",
				"function": { "name": name, "arguments": arguments.to_string() },
			})
		})
		.collect();
	json!({
		"id": "chatcmpl-tool",
		"object": "chat.completion",
		"model": "test-model",
		"choices": [{
			"index": 0,
			"message": { "role": "assistant", "content": null, "tool_calls": tool_calls },
			"finish_reason": "tool_calls",
		}],
		"usage": usage(1000, None, 200),
	})
}
