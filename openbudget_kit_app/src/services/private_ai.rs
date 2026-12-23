//! Privacy mode on this device: the Money Guide's loop runs here.
//!
//! Each question is sealed in the browser, by Tinfoil's SDK, to an enclave
//! whose hardware report and published code were checked first. OpenBudget's
//! relay passes the sealed bytes on and meters the call, but holds no key
//! that opens them, and the conversation is kept only in this page. What
//! does reach OpenBudget in the clear: the budget brief it builds for the
//! guide, each tool call and its result (the tools run on OpenBudget, one
//! call at a time, as they do for the app itself), and any suggestion the
//! guide makes, which is stored until the person handles it. The questions
//! and answers around them are never sent there.
//!
//! The SDK is a pinned bundle served from the app's own origin
//! (`public/private-ai/`, served at `/private-ai/`), loaded only when privacy
//! mode is used.

use openbudget_api::Error;
use openbudget_api::PrivateAiStatus;
use openbudget_api::PrivateGuide;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;
use serde_json::json;

use crate::services::session::Session;
use crate::services::session::SessionError;

/// The pinned SDK bundle; `tools/private-ai/build.sh` makes it.
#[cfg_attr(
	not(all(target_arch = "wasm32", feature = "web", not(feature = "extension"))),
	allow(dead_code)
)]
pub(crate) const BRIDGE: &str = "/private-ai/tinfoil-bridge-1.4.0.js";

/// The most model calls one question may take, as on the server.
pub(crate) const MAX_MODEL_CALLS: usize = 6;

/// Tools whose result carries a view the app can draw, as on the server.
const VIEW_TOOLS: [&str; 4] = [
	"compose_budget_view",
	"ask_budget_question",
	"show_widget",
	"offer_screens",
];

/// Pure read/compute tools that never mutate server state or count against
/// the per-turn view cap, so multiple calls in one model turn can run
/// concurrently without changing observable semantics.
const PARALLEL_READ_TOOLS: [&str; 24] = [
	"get_agent_ui_reference",
	"list_entities",
	"list_envelopes",
	"search_transactions",
	"get_tax_report",
	"list_tax_categories",
	"search_knowledge",
	"get_net_worth",
	"get_spending_summary",
	"get_tax_calendar",
	"list_notices",
	"review_fines_and_fees",
	"get_tax_summary",
	"plan_home_purchase",
	"plan_car_purchase",
	"get_house_price_trend",
	"list_preferences",
	"list_goal_templates",
	"plan_goal",
	"list_life_goals",
	"get_income_ideas",
	"list_imagine_ideas",
	"imagine_future",
	"estimate_take_home",
];

fn is_parallel_read_tool(name: &str) -> bool {
	PARALLEL_READ_TOOLS.contains(&name)
}

/// What this device checked about the enclave before sealing anything to it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Attested {
	/// The enclave's address, such as `https://router.inf6.tinfoil.sh`.
	pub enclave: String,
	/// The fingerprint of the code Tinfoil published for it.
	pub code: Option<String>,
	/// The fingerprint the enclave's hardware reported. It matches `code`
	/// when the enclave runs exactly the published code.
	pub hardware: Option<String>,
}

/// Why privacy mode could not answer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Problem {
	/// This app (a native build, or the extension) cannot seal requests yet.
	Unsupported,
	/// The page is not served over HTTPS, so the enclave cannot be checked.
	NeedsHttps,
	/// The enclave could not be checked, so nothing was sent.
	Unverified,
	/// The relay or the enclave could not be reached.
	Offline,
	/// Signed out, or the session changed while asking.
	SignedOut,
	/// The relay refused, with its status and reason code.
	Refused(u16, String),
	/// The guide took more steps than one question may.
	TooManySteps,
	/// The enclave's reply could not be read.
	BadReply,
}

impl Problem {
	/// What to tell the person.
	pub(crate) fn message(&self) -> String {
		match self {
			Problem::Unsupported => {
				"Privacy mode works in the web app for now. Open OpenBudget in a browser to use it."
					.into()
			}
			Problem::NeedsHttps => {
				"Privacy mode needs a secure (https) connection to check the enclave.".into()
			}
			Problem::Unverified => {
				"Could not verify the private enclave, so nothing was sent. Try again in a moment."
					.into()
			}
			Problem::Offline => {
				"Could not reach the private guide. Check your connection and try again.".into()
			}
			Problem::SignedOut => "Your sign-in changed. Sign in again to keep going.".into(),
			Problem::Refused(_, code) => match code.as_str() {
				"private_plan_required" => En.plan_needs_plan_privacy().to_string(),
				"allowance_exhausted" => "This month's AI allowance is used up.".into(),
				"private_ai_unavailable" => En.private_mode_unavailable().to_string(),
				"request_too_large" => {
					"This conversation is too long to continue. Start a new one.".into()
				}
				_ => "The private guide could not answer. Try again.".into(),
			},
			Problem::TooManySteps => {
				"The guide took too many steps on that one. Try a narrower question.".into()
			}
			Problem::BadReply => "The private guide's reply could not be read. Try again.".into(),
		}
	}
}

/// Why the SDK bridge failed, before any status came back.
#[derive(Clone, Debug, PartialEq)]
// Each build makes only the failures its own bridge can have.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum BridgeError {
	Unsupported,
	/// Attestation or verification failed.
	Unverified,
	/// The request could not be sent or its reply opened.
	Network,
}

/// The relay's base URL and attestation URL on this app's own origin.
pub(crate) fn relay(status: &PrivateAiStatus) -> Result<(String, String), Problem> {
	let origin = origin().ok_or(Problem::Unsupported)?;
	if !origin.starts_with("https://") {
		return Err(Problem::NeedsHttps);
	}
	Ok(status.relay_urls(&origin))
}

/// Whether the Money Guide reads privacy mode's status when it opens.
/// Tests opt in, so the many that never touch privacy mode keep their exact
/// requests.
#[allow(clippy::needless_return)]
pub(crate) fn reads_status() -> bool {
	#[cfg(test)]
	return TEST_READS_STATUS.with(std::cell::Cell::get);
	#[cfg(not(test))]
	true
}

#[cfg(test)]
thread_local! {
	pub(crate) static TEST_READS_STATUS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
	/// The page's origin, in place of the browser's.
	pub(crate) static TEST_ORIGIN: std::cell::RefCell<Option<String>> =
		const { std::cell::RefCell::new(None) };
	/// What the tests' stand-in for the SDK answers, and records.
	pub(crate) static TEST_BRIDGE: std::cell::RefCell<Option<std::rc::Rc<TestBridge>>> =
		const { std::cell::RefCell::new(None) };
}

/// What the stand-in answers one chat with: a status and the opened body.
#[cfg(test)]
pub(crate) type TestReply = Result<(u16, String), BridgeError>;

/// A scripted stand-in for the SDK. Each chat takes the next reply.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct TestBridge {
	pub verify: std::cell::RefCell<Option<Result<String, BridgeError>>>,
	/// How many times the enclave was checked.
	pub verify_calls: std::cell::Cell<usize>,
	pub replies: std::cell::RefCell<std::collections::VecDeque<TestReply>>,
	/// Every chat sent: the token, the model and the plain body.
	pub sent: std::cell::RefCell<Vec<(String, String, Value)>>,
}

#[cfg(test)]
impl TestBridge {
	pub(crate) fn install(self) -> std::rc::Rc<Self> {
		let bridge = std::rc::Rc::new(self);
		TEST_BRIDGE.with(|slot| *slot.borrow_mut() = Some(bridge.clone()));
		TEST_ORIGIN.with(|origin| *origin.borrow_mut() = Some("https://openbudget.test".into()));
		TEST_READS_STATUS.with(|reads| reads.set(true));
		bridge
	}

	pub(crate) fn verified() -> Result<String, BridgeError> {
		Ok(json!({
			"enclave": "https://router.inf6.tinfoil.sh",
			"codeFingerprint": "c0de",
			"enclaveFingerprint": "c0de",
			"securityVerified": true
		})
		.to_string())
	}

	/// A chat completion that answers in words.
	pub(crate) fn says(text: &str) -> TestReply {
		Ok((
			200,
			json!({"choices": [{"message": {"role": "assistant", "content": text}}]}).to_string(),
		))
	}

	/// A chat completion that asks for one tool.
	pub(crate) fn calls(id: &str, name: &str, arguments: Value) -> TestReply {
		Ok((
			200,
			json!({"choices": [{"message": {
				"role": "assistant",
				"content": null,
				"tool_calls": [{
					"id": id,
					"type": "function",
					"function": {"name": name, "arguments": arguments.to_string()}
				}]
			}}]})
			.to_string(),
		))
	}
}

#[allow(clippy::needless_return)]
fn origin() -> Option<String> {
	#[cfg(test)]
	return TEST_ORIGIN.with(|origin| origin.borrow().clone());
	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		feature = "web",
		not(feature = "extension")
	))]
	return web_sys::window().and_then(|window| window.location().origin().ok());
	#[cfg(all(
		not(test),
		not(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))
	))]
	return None;
}

#[cfg(all(
	not(test),
	target_arch = "wasm32",
	feature = "web",
	not(feature = "extension")
))]
mod js {
	use wasm_bindgen::prelude::*;

	// Loads the bundle the first time privacy mode is used, from the app's
	// own origin, so the page's script policy stays `'self'`.
	#[wasm_bindgen(inline_js = r#"
let bridge;
const load = url => (bridge ??= import(url).catch(err => {
	bridge = null;
	throw err;
}));
export function private_verify(url, base, attestation) {
	return load(url).then(b => b.verify(base, attestation));
}
export function private_chat(url, base, attestation, token, model, maxTokens, body) {
	return load(url).then(b => b.chat(base, attestation, token, model, maxTokens, body));
}
"#)]
	extern "C" {
		pub(super) fn private_verify(url: &str, base: &str, attestation: &str) -> js_sys::Promise;
		#[allow(clippy::too_many_arguments)]
		pub(super) fn private_chat(
			url: &str,
			base: &str,
			attestation: &str,
			token: &str,
			model: &str,
			max_tokens: f64,
			body: &str,
		) -> js_sys::Promise;
	}

	pub(super) async fn settle(promise: js_sys::Promise) -> Result<String, ()> {
		wasm_bindgen_futures::JsFuture::from(promise)
			.await
			.ok()
			.and_then(|value| value.as_string())
			.ok_or(())
	}
}

#[allow(clippy::needless_return)]
async fn bridge_verify(base: &str, attestation: &str) -> Result<String, BridgeError> {
	#[cfg(test)]
	{
		let _ = (base, attestation);
		let bridge = TEST_BRIDGE.with(|slot| slot.borrow().clone());
		if let Some(bridge) = bridge {
			bridge.verify_calls.set(bridge.verify_calls.get() + 1);
			return bridge
				.verify
				.borrow()
				.clone()
				.unwrap_or(Err(BridgeError::Unsupported));
		}
		return Err(BridgeError::Unsupported);
	}
	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		feature = "web",
		not(feature = "extension")
	))]
	return js::settle(js::private_verify(BRIDGE, base, attestation))
		.await
		.map_err(|()| BridgeError::Unverified);
	#[cfg(all(
		not(test),
		not(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))
	))]
	{
		let _ = (base, attestation);
		Err(BridgeError::Unsupported)
	}
}

#[allow(clippy::needless_return)]
async fn bridge_chat(
	base: &str,
	attestation: &str,
	token: &str,
	model: &str,
	max_tokens: i32,
	body: &str,
) -> Result<(u16, String), BridgeError> {
	#[cfg(test)]
	{
		let _ = (base, attestation, max_tokens);
		let Some(bridge) = TEST_BRIDGE.with(|slot| slot.borrow().clone()) else {
			return Err(BridgeError::Unsupported);
		};
		bridge.sent.borrow_mut().push((
			token.to_owned(),
			model.to_owned(),
			serde_json::from_str(body).unwrap_or(Value::Null),
		));
		return bridge
			.replies
			.borrow_mut()
			.pop_front()
			.unwrap_or(Err(BridgeError::Network));
	}
	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		feature = "web",
		not(feature = "extension")
	))]
	{
		let text = js::settle(js::private_chat(
			BRIDGE,
			base,
			attestation,
			token,
			model,
			f64::from(max_tokens),
			body,
		))
		.await
		.map_err(|()| BridgeError::Network)?;
		let reply: Value = serde_json::from_str(&text).map_err(|_| BridgeError::Network)?;
		let status = reply
			.get("status")
			.and_then(Value::as_u64)
			.and_then(|status| u16::try_from(status).ok())
			.ok_or(BridgeError::Network)?;
		let body = reply
			.get("body")
			.and_then(Value::as_str)
			.unwrap_or_default()
			.to_owned();
		return Ok((status, body));
	}
	#[cfg(all(
		not(test),
		not(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))
	))]
	{
		let _ = (base, attestation, token, model, max_tokens, body);
		Err(BridgeError::Unsupported)
	}
}

/// Checks the enclave from this device and says what was checked.
pub(crate) async fn verify(status: &PrivateAiStatus) -> Result<Attested, Problem> {
	if !status.available {
		return Err(Problem::Refused(503, "private_ai_unavailable".to_owned()));
	}
	let (base, attestation) = relay(status)?;
	let text = bridge_verify(&base, &attestation)
		.await
		.map_err(|error| match error {
			BridgeError::Unsupported => Problem::Unsupported,
			_ => Problem::Unverified,
		})?;
	let document: Value = serde_json::from_str(&text).map_err(|_| Problem::Unverified)?;
	let text = |key: &str| {
		document
			.get(key)
			.and_then(Value::as_str)
			.filter(|value| !value.is_empty())
			.map(str::to_owned)
	};
	let enclave = text("enclave").ok_or(Problem::Unverified)?;
	// The SDK throws when a check fails; a document that says otherwise is
	// still refused.
	if document.get("securityVerified").and_then(Value::as_bool) == Some(false) {
		return Err(Problem::Unverified);
	}
	Ok(Attested {
		enclave,
		code: text("codeFingerprint"),
		hardware: text("enclaveFingerprint"),
	})
}

/// One answer from the private guide.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Answer {
	pub content: String,
	/// The views the guide drew, at most three.
	pub views: Vec<Value>,
	/// The sources the answer cites, as `{key, title, url}`.
	pub citations: Vec<Value>,
	pub touches_tax_or_investment: bool,
	/// A tool suggested a change waiting for a yes.
	pub proposed: bool,
}

struct ParsedToolCall {
	id: String,
	name: String,
	arguments: String,
}

fn record_tool_output(
	call: ParsedToolCall,
	output: String,
	view: bool,
	answer: &mut Answer,
	citations: &mut Citations,
	messages: &mut Vec<Value>,
) {
	if let Ok(Value::Object(mut result)) = serde_json::from_str::<Value>(&output) {
		citations.add(&result);
		if result
			.get("proposalId")
			.and_then(Value::as_str)
			.is_some_and(|id| !id.is_empty())
		{
			answer.proposed = true;
		}
		if view && let Some(drawn) = result.remove("view") {
			answer.views.push(drawn);
		}
	}
	messages.push(json!({"role": "tool", "tool_call_id": call.id, "content": output}));
}

/// Asks the private guide one question.
///
/// `history` holds the conversation so far, in the chat completions shape,
/// without the system messages; it grows by this turn only when the guide
/// answers, so a failed question can simply be asked again.
pub(crate) async fn ask(
	session: &Session,
	entity: &str,
	status: &PrivateAiStatus,
	guide: &PrivateGuide,
	history: &mut Vec<Value>,
	question: &str,
) -> Result<Answer, Problem> {
	let (base, attestation) = relay(status)?;
	let mut full_messages: Vec<Value> =
		serde_json::from_str(&guide.system_messages_json).map_err(|_| Problem::BadReply)?;
	let system_len = full_messages.len();
	let tools: Vec<Value> =
		serde_json::from_str(&guide.tools_json).map_err(|_| Problem::BadReply)?;
	full_messages.reserve(history.len() + 1);
	full_messages.extend(history.iter().cloned());
	full_messages.push(json!({"role": "user", "content": question}));

	// Hoist the static envelope (`model`, `tools`, `system`, `tool_choice`,
	// `stream`, `max_tokens`) outside the loop so multi-turn calls append to
	// `messages` in place without deep-cloning `system` or `tools` each turn.
	let mut request = json!({
		"model": &guide.model,
		"messages": Value::Array(full_messages),
		"tools": tools,
		"tool_choice": "auto",
		// The relay reads whole replies; streamed usage would come too late.
		"stream": false,
		"max_tokens": status.max_output_tokens,
	});
	let mut answer = Answer::default();
	let mut citations = Citations::default();

	for _ in 0..MAX_MODEL_CALLS {
		let body = request.to_string();
		let mut reply =
			sealed_chat(session, &base, &attestation, &guide.model, status, &body).await?;
		let mut message = reply
			.pointer_mut("/choices/0/message")
			.map(Value::take)
			.ok_or(Problem::BadReply)?;
		let raw = message
			.get("content")
			.and_then(Value::as_str)
			.unwrap_or_default();
		let (content, touches) = citations.resolve(raw);
		answer.touches_tax_or_investment |= touches;
		let calls: Vec<Value> = message
			.get_mut("tool_calls")
			.and_then(|value| {
				match value.take() {
					Value::Array(array) => Some(array),
					_ => None,
				}
			})
			.unwrap_or_default();
		let parsed_calls: Vec<ParsedToolCall> = calls
			.iter()
			.map(|call| {
				ParsedToolCall {
					id: call
						.get("id")
						.and_then(Value::as_str)
						.unwrap_or_default()
						.to_owned(),
					name: call
						.pointer("/function/name")
						.and_then(Value::as_str)
						.unwrap_or_default()
						.to_owned(),
					arguments: call
						.pointer("/function/arguments")
						.and_then(Value::as_str)
						.unwrap_or("{}")
						.to_owned(),
				}
			})
			.collect();
		let mut stored = json!({"role": "assistant", "content": &content});
		if !calls.is_empty() {
			stored["tool_calls"] = Value::Array(calls);
		}
		request["messages"]
			.as_array_mut()
			.ok_or(Problem::BadReply)?
			.push(stored);

		if parsed_calls.is_empty() {
			if content.trim().is_empty() {
				return Err(Problem::BadReply);
			}
			answer.content = content;
			answer.citations = citations.cited(&answer.content);
			if let Value::Array(mut full_messages) = request["messages"].take() {
				full_messages.drain(..system_len);
				*history = full_messages;
			}
			return Ok(answer);
		}
		if parsed_calls.len() > 1
			&& parsed_calls
				.iter()
				.all(|call| is_parallel_read_tool(&call.name))
		{
			let outputs = futures::future::try_join_all(
				parsed_calls
					.iter()
					.map(|call| run_tool(session, entity, &call.name, &call.arguments)),
			)
			.await?;
			let messages = request["messages"]
				.as_array_mut()
				.ok_or(Problem::BadReply)?;
			for (call, output) in parsed_calls.into_iter().zip(outputs) {
				record_tool_output(call, output, false, &mut answer, &mut citations, messages);
			}
		} else {
			for call in parsed_calls {
				let view = VIEW_TOOLS.contains(&call.name.as_str());
				let output = if view && answer.views.len() >= 3 {
					json!({"error": "At most three views are allowed per turn."}).to_string()
				} else {
					run_tool(session, entity, &call.name, &call.arguments).await?
				};
				let messages = request["messages"]
					.as_array_mut()
					.ok_or(Problem::BadReply)?;
				record_tool_output(call, output, view, &mut answer, &mut citations, messages);
			}
		}
	}
	Err(Problem::TooManySteps)
}

/// Sends one sealed request, signing in again once if the relay asks.
async fn sealed_chat(
	session: &Session,
	base: &str,
	attestation: &str,
	model: &str,
	status: &PrivateAiStatus,
	body: &str,
) -> Result<Value, Problem> {
	let max_tokens = status.max_output_tokens;
	let result = session
		.request(|_, token| async move {
			match bridge_chat(base, attestation, &token, model, max_tokens, body).await {
				// The session renews its token and asks once more.
				Ok((401, _)) => Err(Error::Server {
					status: 401,
					exception: None,
				}),
				other => Ok(other),
			}
		})
		.await
		.map_err(|error| match error {
			SessionError::Request(Error::Transport) => Problem::Offline,
			_ => Problem::SignedOut,
		})?;
	let (code, text) = result.map_err(|error| match error {
		BridgeError::Unsupported => Problem::Unsupported,
		BridgeError::Unverified => Problem::Unverified,
		BridgeError::Network => Problem::Offline,
	})?;
	if code != 200 {
		let reason = serde_json::from_str::<Value>(&text)
			.ok()
			.and_then(|value| {
				value
					.get("error")
					.and_then(Value::as_str)
					.map(str::to_owned)
			})
			.unwrap_or_default();
		return Err(Problem::Refused(code, reason));
	}
	serde_json::from_str(&text).map_err(|_| Problem::BadReply)
}

/// Runs one tool on OpenBudget. A tool OpenBudget refuses comes back to the
/// model as an error it can explain; only a lost connection ends the turn.
async fn run_tool(
	session: &Session,
	entity: &str,
	name: &str,
	arguments: &str,
) -> Result<String, Problem> {
	let result = session
		.request(|client, token| async move {
			client
				.private_run_tool(&token, entity, name, arguments)
				.await
		})
		.await;
	match result {
		Ok(output) => Ok(output),
		Err(SessionError::Request(Error::Transport | Error::InvalidUrl)) => Err(Problem::Offline),
		Err(SessionError::Request(_)) => {
			Ok(json!({"error": "OpenBudget could not run this tool."}).to_string())
		}
		Err(_) => Err(Problem::SignedOut),
	}
}

/// The sources tool results offered this turn, so the answer can cite only
/// those, as the server's citation resolver does.
#[derive(Default)]
struct Citations {
	keys: Vec<Citable>,
}

/// A key the answer may cite: its `(title, url)` sources, and whether it
/// touches tax or investments.
struct Citable {
	key: String,
	sources: Vec<(String, String)>,
	touches: bool,
}

impl Citations {
	/// Registers the keys a tool result carries at its top level.
	fn add(&mut self, result: &serde_json::Map<String, Value>) {
		if let Some(cards) = result.get("cards").and_then(Value::as_array) {
			for card in cards.iter().filter_map(Value::as_object) {
				let Some(key) = card.get("citeAs").and_then(Value::as_str) else {
					continue;
				};
				let sources: Vec<(String, String)> = card
					.get("sources")
					.and_then(Value::as_array)
					.into_iter()
					.flatten()
					.filter_map(|source| {
						let url = source.get("url")?.as_str().filter(|url| !url.is_empty())?;
						let title = source
							.get("title")
							.and_then(Value::as_str)
							.filter(|title| !title.is_empty())
							.unwrap_or(url);
						Some((title.to_owned(), url.to_owned()))
					})
					.collect();
				let touches = card.get("perimeter").and_then(Value::as_str) != Some("general");
				self.insert(key, sources, touches);
			}
		}
		if let (Some(key), Some(sources)) = (
			result.get("citeAs").and_then(Value::as_str),
			result.get("sources").and_then(Value::as_array),
		) {
			let sources = sources
				.iter()
				.filter_map(Value::as_str)
				.filter(|url| !url.is_empty())
				.map(|url| (format!("Tax figures: {}", host(url)), url.to_owned()))
				.collect();
			self.insert(key, sources, true);
		}
	}

	fn insert(&mut self, key: &str, sources: Vec<(String, String)>, touches: bool) {
		// A key with nothing behind it cannot be cited.
		if key.is_empty() || sources.is_empty() {
			return;
		}
		self.keys.retain(|known| known.key != key);
		self.keys.push(Citable {
			key: key.to_owned(),
			sources,
			touches,
		});
	}

	fn find(&self, key: &str) -> Option<&Citable> {
		self.keys.iter().find(|known| known.key == key)
	}

	/// Removes markers like `[^key]` no tool offered, and says whether a
	/// kept one touches tax or investments.
	fn resolve(&self, text: &str) -> (String, bool) {
		let mut out = String::with_capacity(text.len());
		let mut touches = false;
		let mut rest = text;
		while let Some(start) = rest.find("[^") {
			let (before, marker) = rest.split_at(start);
			let Some(end) = marker.find(']') else {
				break;
			};
			let key = &marker[2..end];
			let valid = !key.is_empty()
				&& key.starts_with(|c: char| c.is_ascii_alphanumeric())
				&& key
					.chars()
					.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
			if !valid {
				out.push_str(before);
				out.push_str("[^");
				rest = &marker[2..];
				continue;
			}
			match self.find(key) {
				Some(known) => {
					touches |= known.touches;
					out.push_str(before);
					out.push_str(&marker[..=end]);
				}
				None => {
					out.push_str(before.trim_end_matches([' ', '\t']));
					let after = &marker[end + 1..];
					if after.starts_with(|c: char| c.is_alphanumeric()) {
						out.push(' ');
					}
				}
			}
			rest = &marker[end + 1..];
		}
		out.push_str(rest);
		(out, touches)
	}

	/// The sources of every key the final answer kept.
	fn cited(&self, text: &str) -> Vec<Value> {
		let mut cited = Vec::new();
		for known in &self.keys {
			if text.contains(&format!("[^{}]", known.key)) {
				for (title, url) in &known.sources {
					cited.push(json!({"key": known.key, "title": title, "url": url}));
				}
			}
		}
		cited
	}
}

fn host(url: &str) -> &str {
	let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
	rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn unknown_citation_markers_are_removed_and_known_ones_kept() {
		let mut citations = Citations::default();
		let card = json!({"cards": [{
			"citeAs": "isa-allowance",
			"perimeter": "tax",
			"sources": [{"title": "ISAs", "url": "https://www.gov.uk/individual-savings-accounts"}]
		}]});
		citations.add(card.as_object().unwrap());
		let (text, touches) =
			citations.resolve("You can save £20,000 [^isa-allowance] a year [^made-up]. Done");
		assert_eq!(text, "You can save £20,000 [^isa-allowance] a year. Done");
		assert!(touches);
		let cited = citations.cited(&text);
		assert_eq!(cited.len(), 1);
		assert_eq!(
			cited[0]["url"],
			"https://www.gov.uk/individual-savings-accounts"
		);

		let (text, touches) = citations.resolve("Plain [^gone]words and [^ not a key]");
		assert_eq!(text, "Plain words and [^ not a key]");
		assert!(!touches);
	}

	#[test]
	fn a_report_cites_its_authority_pages() {
		let mut citations = Citations::default();
		let report = json!({
			"citeAs": "report-2026",
			"sources": ["https://www.gov.uk/income-tax-rates"]
		});
		citations.add(report.as_object().unwrap());
		let (text, touches) = citations.resolve("Tax due [^report-2026].");
		assert!(touches);
		assert_eq!(
			citations.cited(&text)[0]["title"],
			"Tax figures: www.gov.uk"
		);
	}

	#[test]
	fn plain_http_pages_cannot_use_privacy_mode() {
		TEST_ORIGIN.with(|origin| *origin.borrow_mut() = Some("http://localhost:3000".into()));
		let status: PrivateAiStatus = serde_json::from_value(json!({
			"available": true, "entitled": true, "enabled": true,
			"defaultModel": "m", "models": ["m"], "transcriptionModel": "t",
			"maxOutputTokens": 8192, "relayPath": "/private-ai", "enclaveHost": "tinfoil.sh"
		}))
		.unwrap();
		assert_eq!(relay(&status), Err(Problem::NeedsHttps));
		TEST_ORIGIN.with(|origin| *origin.borrow_mut() = Some("https://openbudget.test".into()));
		assert_eq!(
			relay(&status),
			Ok((
				"https://openbudget.test/private-ai/v1/".into(),
				"https://openbudget.test/private-ai".into()
			))
		);
		TEST_ORIGIN.with(|origin| *origin.borrow_mut() = None);
		assert_eq!(relay(&status), Err(Problem::Unsupported));
	}

	#[tokio::test]
	async fn verify_fails_closed_when_server_reports_unavailable() {
		let bridge = TestBridge::default().install();
		*bridge.verify.borrow_mut() = Some(TestBridge::verified());
		let status: PrivateAiStatus = serde_json::from_value(json!({
			"available": false,
			"entitled": false,
			"enabled": false,
			"defaultModel": "deepseek-v4-1-flash",
			"models": ["deepseek-v4-1-flash"],
			"transcriptionModel": "whisper-large-v3-turbo",
			"maxOutputTokens": 8192,
			"relayPath": "/private-ai",
			"enclaveHost": "tinfoil.sh"
		}))
		.unwrap();
		assert_eq!(
			verify(&status).await,
			Err(Problem::Refused(503, "private_ai_unavailable".to_owned()))
		);
		assert_eq!(bridge.verify_calls.get(), 0);
	}

	#[tokio::test]
	async fn a_sealed_question_carries_the_session_and_reads_the_relays_refusal() {
		let bridge = TestBridge::default().install();
		bridge.replies.borrow_mut().push_back(Ok((
			402,
			json!({"error": "private_plan_required"}).to_string(),
		)));
		let mut signed_in = crate::test_api::Fixture::new().await;
		let status: PrivateAiStatus = serde_json::from_value(json!({
			"available": true, "entitled": true, "enabled": true,
			"defaultModel": "deepseek-v4-1-flash", "models": ["deepseek-v4-1-flash"],
			"transcriptionModel": "whisper-large-v3-turbo", "maxOutputTokens": 8192,
			"relayPath": "/private-ai", "enclaveHost": "tinfoil.sh"
		}))
		.unwrap();
		let guide: PrivateGuide = serde_json::from_value(json!({
			"systemMessagesJson": json!([{"role": "system", "content": "You are the Money Guide."}]).to_string(),
			"toolsJson": "[]",
			"canPropose": true,
			"model": "deepseek-v4-1-flash"
		}))
		.unwrap();
		let mut history = Vec::new();
		let refused = ask(&signed_in.session, "studio", &status, &guide, &mut history, "What is left?").await;
		assert_eq!(refused, Err(Problem::Refused(402, "private_plan_required".to_owned())));
		assert_eq!(refused.unwrap_err().message(), En.plan_needs_plan_privacy());
		assert_eq!(
			Problem::Refused(503, "private_ai_unavailable".to_owned()).message(),
			"Privacy mode is not available on this server or plan."
		);
		assert!(history.is_empty());
		let sent = bridge.sent.borrow().clone();
		assert_eq!(sent.len(), 1);
		assert_eq!(sent[0].0, "test-token");
		assert_eq!(sent[0].2["stream"], false);
		assert_eq!(sent[0].2["max_tokens"], 8192);
		signed_in.quiet().await;
	}
}
