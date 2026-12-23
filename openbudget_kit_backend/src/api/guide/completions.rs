//! Talks to an OpenAI-compatible Chat Completions endpoint.
//!
//! The request is deliberately small: the model, the messages, the tools,
//! `tool_choice: auto` and `stream: false`, plus `max_tokens` for the
//! metered provider. No user identity is sent, and the API key only ever
//! goes in the `Authorization` header of the provider that issued it.

use std::net::IpAddr;
use std::time::Duration;

use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use url::Url;

use super::errors;
use super::pricing;
use super::transport::GuideTransport;
use super::transport::ProviderRequest;
use super::transport::ProviderResponse;
use super::transport::TransportError;
use crate::api::codec::ApiError;

/// How long one provider call may take, response body included.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);

/// Token counts a provider reports for one completion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompletionUsage {
	pub prompt_tokens: i64,
	/// Prompt tokens the provider served from its cache.
	pub cached_tokens: i64,
	pub completion_tokens: i64,
}

impl CompletionUsage {
	fn from_json(json: &Map<String, Value>) -> Self {
		let cached = json
			.get("prompt_tokens_details")
			.and_then(Value::as_object)
			.map_or(0, |d| as_count(d.get("cached_tokens")));
		Self {
			prompt_tokens: as_count(json.get("prompt_tokens")),
			cached_tokens: cached,
			completion_tokens: as_count(json.get("completion_tokens")),
		}
	}

	/// The cost of this call at the built-in provider's prices.
	///
	/// # Errors
	///
	/// When the cost does not fit the database column.
	pub fn cost_micro_usd(&self) -> Result<i64, pricing::CostOverflow> {
		pricing::cost_micro_usd(self.prompt_tokens, self.cached_tokens, self.completion_tokens)
	}

	/// Whether the counts stay inside the sanity bounds on provider reports.
	#[must_use]
	pub fn within_bounds(&self) -> bool {
		self.prompt_tokens <= pricing::MAX_REPORTED_PROMPT_TOKENS
			&& self.cached_tokens <= pricing::MAX_REPORTED_PROMPT_TOKENS
			&& self.completion_tokens <= pricing::MAX_REPORTED_COMPLETION_TOKENS
	}
}

fn as_count(value: Option<&Value>) -> i64 {
	match value {
		Some(Value::Number(n)) => n
			.as_i64()
			.or_else(|| n.as_f64().map(|f| f as i64))
			.unwrap_or(0)
			.max(0),
		_ => 0,
	}
}

/// One tool call the model asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCall {
	pub id: String,
	pub name: String,
	/// The arguments as a JSON string, ready to decode.
	pub arguments_json: String,
}

impl ToolCall {
	fn from_json(json: &Map<String, Value>, index: usize) -> Result<Self, ApiError> {
		let function = json.get("function").and_then(Value::as_object);
		let name = function
			.and_then(|f| f.get("name"))
			.and_then(Value::as_str)
			.filter(|n| !n.is_empty())
			.ok_or_else(|| {
				errors::provider_failed("The provider returned a tool call without a function name.")
			})?;
		let arguments_json = match function.and_then(|f| f.get("arguments")) {
			Some(Value::String(s)) => s.clone(),
			None | Some(Value::Null) => "{}".to_owned(),
			Some(other) => other.to_string(),
		};
		let id = json
			.get("id")
			.and_then(Value::as_str)
			.filter(|id| !id.is_empty())
			.map_or_else(|| format!("call_{index}"), str::to_owned);
		Ok(Self {
			id,
			name: name.to_owned(),
			arguments_json,
		})
	}

	/// The wire form used for both persisted history and assistant messages.
	#[must_use]
	pub fn to_json(&self) -> Value {
		json!({
			"id": self.id,
			"type": "function",
			"function": { "name": self.name, "arguments": self.arguments_json },
		})
	}
}

/// The assistant message one completion produced, plus its usage.
#[derive(Clone, Debug)]
pub struct Completion {
	pub content: Option<String>,
	pub tool_calls: Vec<ToolCall>,
	pub usage: CompletionUsage,
}

/// Where and how to send one completion.
pub struct CompletionTarget<'a> {
	pub endpoint: &'a Url,
	pub api_key: &'a str,
	pub model: &'a str,
	pub max_completion_tokens: Option<i64>,
	pub pinned: Option<Vec<IpAddr>>,
	pub timeout: Duration,
}

/// The outcome of a call: the parsed completion, or the error and any usage
/// the provider reported before the reply turned out unusable, because a
/// provider can bill for a reply it then garbles.
pub struct CallOutcome {
	pub result: Result<Completion, ApiError>,
	pub reported_usage: Option<CompletionUsage>,
}

/// Whether the model can call a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolChoice {
	Auto,
	/// It has to answer in words. The tools are still sent, so the provider
	/// keeps what it cached.
	None,
}

/// Builds the request body. Identity never enters it.
#[must_use]
pub fn request_body(
	model: &str,
	messages: &[Value],
	tools: &[Value],
	choice: ToolChoice,
	max_completion_tokens: Option<i64>,
) -> Value {
	let mut body = json!({
		"model": model,
		"messages": messages,
		"stream": false,
	});
	// A provider refuses an empty list of tools.
	if !tools.is_empty() {
		body["tools"] = json!(tools);
		body["tool_choice"] = match choice {
			ToolChoice::Auto => json!("auto"),
			ToolChoice::None => json!("none"),
		};
	}
	if let Some(max) = max_completion_tokens {
		body["max_tokens"] = json!(max);
	}
	body
}

/// How long to wait before asking a busy provider again, each time.
const WAITS: [Duration; 2] = [Duration::from_millis(1200), Duration::from_secs(4)];
/// The longest wait a provider can ask for. One that wants longer has shut
/// the door for now, and the person hears so at once.
const LONGEST_WAIT: Duration = Duration::from_secs(8);

/// Posts `request`. A provider that is busy answers nothing and bills
/// nothing, so it is asked again after a moment, within the request's own
/// time.
async fn post(
	transport: &dyn GuideTransport,
	request: ProviderRequest,
) -> Result<ProviderResponse, TransportError> {
	let until = tokio::time::Instant::now() + request.timeout;
	#[cfg(test)]
	let waits = super::testing::waits(WAITS);
	#[cfg(not(test))]
	let waits = WAITS;
	for wait in waits {
		let response = transport.post(request.clone()).await?;
		let wait = response.retry_after.unwrap_or(wait);
		if !matches!(response.status, 429 | 503)
			|| wait > LONGEST_WAIT
			|| tokio::time::Instant::now() + wait >= until
		{
			return Ok(response);
		}
		tokio::time::sleep(wait).await;
	}
	let timeout = until.saturating_duration_since(tokio::time::Instant::now());
	transport.post(ProviderRequest { timeout, ..request }).await
}

/// Sends one completion and parses it.
pub async fn complete(
	transport: &dyn GuideTransport,
	target: CompletionTarget<'_>,
	messages: &[Value],
	tools: &[Value],
	choice: ToolChoice,
) -> CallOutcome {
	let body = request_body(target.model, messages, tools, choice, target.max_completion_tokens);
	let request = ProviderRequest {
		url: target.endpoint.clone(),
		api_key: target.api_key.to_owned(),
		body: serde_json::to_vec(&body).unwrap_or_default(),
		timeout: target.timeout,
		pinned: target.pinned,
	};
	let fail = |message: String| CallOutcome {
		result: Err(errors::provider_failed(message)),
		reported_usage: None,
	};
	let response = match post(transport, request).await {
		Ok(response) => response,
		Err(TransportError::Timeout) => {
			return fail("The provider did not answer in time.".to_owned());
		}
		Err(TransportError::Failed(message)) => {
			return fail(format!("The provider request failed: {message}"));
		}
	};
	if !(200..300).contains(&response.status) {
		return fail(format!("The provider returned HTTP {}.", response.status));
	}
	let decoded: Value = match serde_json::from_slice(&response.body) {
		Ok(value) => value,
		Err(_) => return fail("The provider did not return JSON.".to_owned()),
	};
	let Some(object) = decoded.as_object() else {
		return fail("The provider returned an unexpected response shape.".to_owned());
	};
	let reported = object
		.get("usage")
		.and_then(Value::as_object)
		.map(CompletionUsage::from_json);
	CallOutcome {
		result: parse(object, reported.unwrap_or_default()),
		reported_usage: reported,
	}
}

fn parse(json: &Map<String, Value>, usage: CompletionUsage) -> Result<Completion, ApiError> {
	let choice = json
		.get("choices")
		.and_then(Value::as_array)
		.and_then(|c| c.first())
		.ok_or_else(|| errors::provider_failed("The provider returned no choices."))?;
	let message = choice
		.get("message")
		.and_then(Value::as_object)
		.ok_or_else(|| errors::provider_failed("The provider returned no message."))?;
	let mut tool_calls = Vec::new();
	if let Some(raw) = message.get("tool_calls").and_then(Value::as_array) {
		for (index, call) in raw.iter().enumerate() {
			if let Some(call) = call.as_object() {
				tool_calls.push(ToolCall::from_json(call, index)?);
			}
		}
	}
	let content = match message.get("content") {
		None | Some(Value::Null) => None,
		Some(Value::String(s)) => Some(s.clone()),
		Some(_) => {
			return Err(errors::provider_failed(
				"The provider returned unexpected message content.",
			));
		}
	};
	Ok(Completion {
		content,
		tool_calls,
		usage,
	})
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;
	use std::sync::atomic::AtomicUsize;
	use std::sync::atomic::Ordering;

	use tokio::io::AsyncReadExt;
	use tokio::io::AsyncWriteExt;
	use tokio::net::TcpListener;

	use super::*;
	use crate::api::guide::transport::HttpTransport;

	async fn read_request(stream: &mut tokio::net::TcpStream) {
		let mut buf = vec![0_u8; 65536];
		let mut seen = Vec::new();
		loop {
			let n = stream.read(&mut buf).await.unwrap_or(0);
			if n == 0 {
				return;
			}
			seen.extend_from_slice(&buf[..n]);
			if let Some(end) = seen.windows(4).position(|w| w == b"\r\n\r\n") {
				let head = String::from_utf8_lossy(&seen[..end]).to_lowercase();
				let length = head
					.lines()
					.find_map(|l| l.strip_prefix("content-length:"))
					.and_then(|v| v.trim().parse::<usize>().ok())
					.unwrap_or(0);
				if seen.len() >= end + 4 + length {
					return;
				}
			}
		}
	}

	fn target(url: &Url, timeout: Duration) -> CompletionTarget<'_> {
		CompletionTarget {
			endpoint: url,
			api_key: "test-key",
			model: "test-model",
			max_completion_tokens: None,
			pinned: None,
			timeout,
		}
	}

	// the earlier chat_completions_client_test
	#[tokio::test]
	async fn the_provider_timeout_includes_a_response_body_that_stalls_after_headers() {
		let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let port = listener.local_addr().unwrap().port();
		let (head_sent_tx, head_sent_rx) = tokio::sync::oneshot::channel::<()>();
		let server = tokio::spawn(async move {
			let (mut stream, _) = listener.accept().await.unwrap();
			read_request(&mut stream).await;
			stream
				.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 100\r\n\r\n{")
				.await
				.unwrap();
			stream.flush().await.unwrap();
			let _ = head_sent_tx.send(());
			tokio::time::sleep(Duration::from_secs(5)).await;
		});
		let url = Url::parse(&format!("http://127.0.0.1:{port}/v1/chat/completions")).unwrap();
		let outcome = complete(
			&HttpTransport,
			target(&url, Duration::from_millis(300)),
			&[],
			&[],
			ToolChoice::Auto,
		)
		.await;
		tokio::time::timeout(Duration::from_secs(5), head_sent_rx)
			.await
			.unwrap()
			.unwrap();
		let err = outcome.result.unwrap_err();
		assert_eq!(err.code, "AgentProviderException");
		assert!(err.message.contains("in time"), "{}", err.message);
		server.abort();
	}

	#[tokio::test]
	async fn when_the_provider_answers_a_redirect_then_it_is_not_followed_and_the_call_fails() {
		for status in [302_u16, 307] {
			let target_hits = Arc::new(AtomicUsize::new(0));
			let redirect_target = TcpListener::bind("127.0.0.1:0").await.unwrap();
			let target_port = redirect_target.local_addr().unwrap().port();
			let hits = Arc::clone(&target_hits);
			let target_server = tokio::spawn(async move {
				while let Ok((mut stream, _)) = redirect_target.accept().await {
					hits.fetch_add(1, Ordering::SeqCst);
					read_request(&mut stream).await;
					let body = r#"{"choices":[{"message":{"content":"followed","tool_calls":[]}}],"usage":{"prompt_tokens":1,"completion_tokens":1}}"#;
					let _ = stream
						.write_all(
							format!(
								"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
								body.len()
							)
							.as_bytes(),
						)
						.await;
				}
			});
			let origin = TcpListener::bind("127.0.0.1:0").await.unwrap();
			let origin_port = origin.local_addr().unwrap().port();
			let origin_server = tokio::spawn(async move {
				while let Ok((mut stream, _)) = origin.accept().await {
					read_request(&mut stream).await;
					let _ = stream
						.write_all(
							format!(
								"HTTP/1.1 {status} Redirect\r\nlocation: http://127.0.0.1:{target_port}/v1/chat/completions\r\ncontent-length: 0\r\n\r\n"
							)
							.as_bytes(),
						)
						.await;
				}
			});
			let url =
				Url::parse(&format!("http://127.0.0.1:{origin_port}/v1/chat/completions")).unwrap();
			let outcome = complete(
				&HttpTransport,
				target(&url, REQUEST_TIMEOUT),
				&[json!({"role": "user", "content": "hello"})],
				&[],
				ToolChoice::Auto,
			)
			.await;
			let err = outcome.result.unwrap_err();
			assert_eq!(err.code, "AgentProviderException", "{status}");
			assert_eq!(target_hits.load(Ordering::SeqCst), 0, "{status}");
			origin_server.abort();
			target_server.abort();
		}
	}

	#[tokio::test]
	async fn a_busy_provider_is_asked_again_and_one_that_stays_busy_gives_up() {
		use crate::api::guide::testing::Scripted;
		use crate::api::guide::testing::ScriptedTransport;

		let answer = json!({"choices": [{"message": {"content": "Hello"}}]});
		let url = Url::parse("https://provider.example/v1").unwrap();
		let moment = Some(Duration::from_millis(1));
		for (queue, asked, answered) in [
			(vec![Scripted::Busy(429, moment), Scripted::Json(200, answer.clone())], 2, true),
			(vec![Scripted::Busy(503, None), Scripted::Busy(429, None), Scripted::Json(200, answer.clone())], 3, true),
			(vec![Scripted::Busy(429, None), Scripted::Busy(429, None), Scripted::Busy(429, None)], 3, false),
			// It wants longer than anyone waits, or it is not busy but wrong.
			(vec![Scripted::Busy(429, Some(Duration::from_secs(600)))], 1, false),
			(vec![Scripted::Busy(500, None)], 1, false),
		] {
			let transport = ScriptedTransport::with(queue);
			let outcome = complete(&*transport, target(&url, Duration::from_secs(5)), &[], &[], ToolChoice::Auto).await;
			assert_eq!(outcome.result.is_ok(), answered);
			assert_eq!(transport.recorded().len(), asked);
		}

		let transport = ScriptedTransport::with(vec![Scripted::Busy(429, Some(Duration::from_secs(3)))]);
		complete(&*transport, target(&url, Duration::from_secs(2)), &[], &[], ToolChoice::Auto).await;
		assert_eq!(transport.recorded().len(), 1, "a wait past the request's own time");
	}

	#[test]
	fn a_tool_call_without_an_id_is_numbered_and_object_arguments_are_encoded() {
		let json = json!({
			"choices": [{"message": {"content": null, "tool_calls": [
				{"function": {"name": "list_entities", "arguments": {"a": 1}}},
				{"id": "x", "function": {"name": "search_knowledge"}},
			]}}],
		});
		let parsed = parse(json.as_object().unwrap(), CompletionUsage::default()).unwrap();
		assert_eq!(parsed.tool_calls[0].id, "call_0");
		assert_eq!(parsed.tool_calls[0].arguments_json, r#"{"a":1}"#);
		assert_eq!(parsed.tool_calls[1].arguments_json, "{}");
		assert!(parsed.content.is_none());
	}

	#[test]
	fn a_tool_call_without_a_name_and_non_string_content_are_provider_errors() {
		let no_name = json!({"choices": [{"message": {"tool_calls": [{"function": {}}]}}]});
		assert_eq!(
			parse(no_name.as_object().unwrap(), CompletionUsage::default())
				.unwrap_err()
				.code,
			"AgentProviderException"
		);
		let bad_content = json!({"choices": [{"message": {"content": 4}}]});
		assert!(parse(bad_content.as_object().unwrap(), CompletionUsage::default()).is_err());
		let no_choices = json!({"choices": []});
		assert!(parse(no_choices.as_object().unwrap(), CompletionUsage::default()).is_err());
	}
}
