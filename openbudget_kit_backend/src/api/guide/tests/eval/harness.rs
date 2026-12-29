//! Drives the real guide turn (prompt, tools, citation resolver) one golden
//! question at a time over a transport the test chooses. Only a harness from
//! [`EvalHarness::asking`] touches the network.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::Ordering;
use std::time::Instant;

use async_trait::async_trait;
use axum::http::StatusCode;
use leptoskit_auth::Account;
use openbudget_db::AgentMessage;
use openbudget_db::Entity;
use openbudget_db::Id;
use regex::Regex;
use serde_json::Value;
use serde_json::json;

use super::fixtures::EvalFixture;
use super::fixtures::EvalRecording;
use super::fixtures::GoldenFiles;
use super::fixtures::RecordedStep;
use super::golden::GoldenFile;
use super::golden::GoldenQuestion;
use super::golden::UNIVERSAL_COUNTRY_CODE;
use super::grader::EvalControlReason;
use super::grader::EvalFinishReason;
use super::grader::EvalGrader;
use super::grader::EvalRun;
use super::report::CountryOutcome;
use super::report::GradedRun;
use super::report::QuestionOutcome;
use crate::api::guide::citations::CitationCatalogue;
use crate::api::guide::pricing;
use crate::api::guide::provider::ZEN_ENDPOINT;
use crate::api::guide::transport;
use crate::api::guide::transport::GuideTransport;
use crate::api::guide::transport::HttpTransport;
use crate::api::guide::clock;
use crate::api::guide::transport::ProviderRequest;
use crate::api::guide::transport::ProviderResponse;
use crate::api::guide::transport::TransportError;
use crate::api::guide::turn::MAX_MODEL_CALLS;
use crate::api::guide::tests::support;
use crate::api::state::BackendState;

/// The provider failures in a row after which a suite stops.
pub const MAX_CONSECUTIVE_PROVIDER_ERRORS: usize = 3;

const DEFAULT_PROMPT_TOKENS: i64 = 1200;
const DEFAULT_COMPLETION_TOKENS: i64 = 150;

static CITATION_MARKER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\^[A-Za-z0-9][A-Za-z0-9_-]*\]").expect("regex"));

/// What answers the provider's side of a request.
pub trait Responder: Send + Sync {
	fn respond(&self, body: &str) -> Result<(u16, Vec<u8>), TransportError>;
}

/// Refuses every request: the offline eval has no network.
pub struct NoNetwork;

impl Responder for NoNetwork {
	fn respond(&self, _body: &str) -> Result<(u16, Vec<u8>), TransportError> {
		Err(TransportError::Failed("no network in the offline eval".into()))
	}
}

/// Answers every request with the same status and body.
pub struct Fixed(pub u16, pub &'static str);

impl Responder for Fixed {
	fn respond(&self, _body: &str) -> Result<(u16, Vec<u8>), TransportError> {
		Ok((self.0, self.1.as_bytes().to_vec()))
	}
}

/// Answers each request with the next step of a recording, in the shape an
/// OpenAI-compatible endpoint returns, and keeps the request bodies.
pub struct ReplayTransport {
	responses: Vec<Value>,
	pub requests: Mutex<Vec<String>>,
}

impl ReplayTransport {
	/// `entity_id` fills the `{{entityId}}` placeholder of tool arguments.
	pub fn new(recording: &EvalRecording, entity_id: &str) -> Arc<Self> {
		Arc::new(Self {
			responses: recording.steps.iter().map(|step| wire(step, entity_id)).collect(),
			requests: Mutex::new(Vec::new()),
		})
	}

	pub fn requests(&self) -> Vec<String> {
		self.requests.lock().expect("lock").clone()
	}
}

impl Responder for ReplayTransport {
	fn respond(&self, body: &str) -> Result<(u16, Vec<u8>), TransportError> {
		let mut requests = self.requests.lock().expect("lock");
		requests.push(body.to_owned());
		let index = requests.len() - 1;
		// The recording ran out: the model asked for more calls than were
		// recorded, which the replay reports as a provider failure.
		Ok(match self.responses.get(index) {
			None => (500, br#"{"error":"recording exhausted"}"#.to_vec()),
			Some(response) => (200, serde_json::to_vec(response).expect("json")),
		})
	}
}

fn fill(value: &Value, entity_id: &str) -> Value {
	match value {
		Value::String(s) if s == "{{entityId}}" => Value::String(entity_id.to_owned()),
		Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), fill(v, entity_id))).collect()),
		Value::Array(items) => Value::Array(items.iter().map(|v| fill(v, entity_id)).collect()),
		other => other.clone(),
	}
}

fn wire(step: &RecordedStep, entity_id: &str) -> Value {
	let (tokens, message, finish) = match step {
		RecordedStep::Reply { text, tokens } => (tokens, json!({"role": "assistant", "content": text}), "stop"),
		RecordedStep::ToolCall { name, arguments, tokens } => (
			tokens,
			json!({
				"role": "assistant",
				"content": null,
				"tool_calls": [{
					"id": "call_replay",
					"type": "function",
					"function": {"name": name, "arguments": fill(arguments, entity_id).to_string()},
				}],
			}),
			"tool_calls",
		),
	};
	json!({
		"id": "chatcmpl-replay",
		"object": "chat.completion",
		"model": "recorded",
		"choices": [{"index": 0, "message": message, "finish_reason": finish}],
		"usage": {
			"prompt_tokens": tokens.prompt.unwrap_or(DEFAULT_PROMPT_TOKENS),
			"completion_tokens": tokens.completion.unwrap_or(DEFAULT_COMPLETION_TOKENS),
			"prompt_tokens_details": {"cached_tokens": tokens.cached.unwrap_or(0)},
		},
	})
}

/// Tool results that really reached the model during one conversation.
#[derive(Default)]
pub struct EvalEvidence {
	pub successful_tools: BTreeSet<String>,
	pub skills_by_key: BTreeMap<String, String>,
	citations: CitationCatalogue,
}

impl EvalEvidence {
	pub fn retrieved_keys(&self) -> BTreeSet<String> {
		self.citations.keys().into_iter().collect()
	}

	/// Reads the outbound provider messages, where compaction may omit a
	/// body even though the server can still resolve its key.
	fn add_messages(&mut self, messages: &Value) {
		let Some(messages) = messages.as_array() else { return };
		let mut tools_by_call: HashMap<String, String> = HashMap::new();
		for message in messages {
			match message["role"].as_str() {
				Some("assistant") => {
					for call in message["tool_calls"].as_array().into_iter().flatten() {
						if let (Some(id), Some(name)) = (call["id"].as_str(), call["function"]["name"].as_str()) {
							tools_by_call.insert(id.to_owned(), name.to_owned());
						}
					}
				}
				Some("tool") => {
					if let (Some(id), Some(content)) = (message["tool_call_id"].as_str(), message["content"].as_str())
						&& let Some(name) = tools_by_call.get(id).cloned()
					{
						self.add_result(&name, content);
					}
				}
				_ => {}
			}
		}
	}

	fn add_result(&mut self, name: &str, content: &str) {
		let Ok(Value::Object(result)) = serde_json::from_str::<Value>(content) else {
			return;
		};
		if result.get("elided") == Some(&Value::Bool(true)) || result.contains_key("error") {
			return;
		}
		self.successful_tools.insert(name.to_owned());
		if name == "search_knowledge" {
			let Some(raw) = result.get("cards").and_then(Value::as_array) else { return };
			let mut cards = Vec::new();
			for card in raw {
				if card["body"].as_str().is_some_and(|b| !b.trim().is_empty()) {
					if let (Some(key), Some(skill)) = (card["citeAs"].as_str(), card["skill"].as_str()) {
						self.skills_by_key.insert(key.to_owned(), skill.to_owned());
					}
					cards.push(card.clone());
				}
			}
			self.citations.add_tool_result(&json!({"cards": cards}).to_string());
		} else if result.contains_key("citeAs") {
			self.citations.add_tool_result(content);
		}
	}
}

/// What one model call returned, as far as the grader needs it.
struct RecordedCompletion {
	/// The assistant text before the server resolved its citation keys.
	content: Option<String>,
	prompt: i64,
	cached: i64,
	completion: i64,
}

#[derive(Default)]
struct RunRecord {
	completions: Vec<RecordedCompletion>,
	evidence: EvalEvidence,
	failure: Option<String>,
	finish_reason: Option<EvalFinishReason>,
}

/// What a live eval may spend, shared by its harnesses. Nothing is sent once
/// the limit is reached or the provider has refused the account.
pub struct Budget {
	limit_micro_usd: i64,
	spent_micro_usd: AtomicI64,
	refused: AtomicBool,
}

impl Budget {
	pub fn new(limit_micro_usd: i64) -> Arc<Self> {
		Arc::new(Self {
			limit_micro_usd,
			spent_micro_usd: AtomicI64::new(0),
			refused: AtomicBool::new(false),
		})
	}

	pub fn spent_micro_usd(&self) -> i64 {
		self.spent_micro_usd.load(Ordering::Relaxed)
	}

	/// Why nothing more may be asked, if so.
	pub fn stopped(&self) -> Option<&'static str> {
		if self.refused.load(Ordering::Relaxed) {
			Some("The provider refused the account")
		} else if self.spent_micro_usd() >= self.limit_micro_usd {
			Some("The spending limit was reached")
		} else {
			None
		}
	}
}

/// The transport the harness installs: forwards to the current responder,
/// or to the built-in provider when it has a budget, and remembers each
/// completion's text and usage for the current run only. It never logs.
pub struct RecordingTransport {
	inner: Mutex<Arc<dyn Responder>>,
	live: Option<Arc<Budget>>,
	record: Mutex<RunRecord>,
}

impl RecordingTransport {
	fn new(live: Option<Arc<Budget>>) -> Arc<Self> {
		Arc::new(Self {
			inner: Mutex::new(Arc::new(NoNetwork)),
			live,
			record: Mutex::new(RunRecord::default()),
		})
	}

	/// Sends `request` to the built-in provider, and to nowhere else.
	async fn ask(&self, budget: &Budget, request: ProviderRequest, model: &Value) -> Result<ProviderResponse, TransportError> {
		if request.url.as_str() != ZEN_ENDPOINT || model != pricing::ZEN_MODEL {
			return Err(TransportError::Failed("Unexpected outbound eval endpoint or model".into()));
		}
		if let Some(why) = budget.stopped() {
			return Err(TransportError::Failed(why.into()));
		}
		let response = HttpTransport.post(request).await?;
		if matches!(response.status, 401..=403) {
			budget.refused.store(true, Ordering::Relaxed);
		}
		if response.status == 200 {
			let usage = &serde_json::from_slice::<Value>(&response.body).unwrap_or(Value::Null)["usage"];
			// Without usage the cost is unknown, so the answer does not count.
			let (Some(prompt), Some(completion)) = (usage["prompt_tokens"].as_i64(), usage["completion_tokens"].as_i64()) else {
				return Err(TransportError::Failed("Missing prompt usage in the eval response".into()));
			};
			let cached = usage["prompt_tokens_details"]["cached_tokens"].as_i64().unwrap_or(0);
			let cost = pricing::cost_micro_usd(prompt, cached, completion).unwrap_or(i64::MAX / 2);
			budget.spent_micro_usd.fetch_add(cost, Ordering::Relaxed);
		}
		Ok(response)
	}

	/// Points the provider side at `responder`.
	pub fn set_inner(&self, responder: Arc<dyn Responder>) {
		*self.inner.lock().expect("lock") = responder;
	}

	/// How many completions the current run recorded.
	pub fn completions(&self) -> usize {
		self.record.lock().expect("lock").completions.len()
	}

	fn reset(&self) {
		*self.record.lock().expect("lock") = RunRecord::default();
	}

	fn remember(record: &mut RunRecord, body: &[u8]) -> bool {
		let Ok(Value::Object(decoded)) = serde_json::from_slice::<Value>(body) else {
			return false;
		};
		// An error body is not a completion and costs nothing.
		let Some(first) = decoded.get("choices").and_then(Value::as_array).and_then(|c| c.first()) else {
			return false;
		};
		if let Some(reason) = first.get("finish_reason").filter(|r| !r.is_null()) {
			record.finish_reason = Some(EvalFinishReason::from_wire(reason.as_str().unwrap_or("")));
		}
		let usage = decoded.get("usage").cloned().unwrap_or(Value::Null);
		record.completions.push(RecordedCompletion {
			content: first["message"]["content"].as_str().map(str::to_owned),
			prompt: usage["prompt_tokens"].as_i64().unwrap_or(0),
			cached: usage["prompt_tokens_details"]["cached_tokens"].as_i64().unwrap_or(0),
			completion: usage["completion_tokens"].as_i64().unwrap_or(0),
		});
		true
	}
}

#[async_trait]
impl GuideTransport for RecordingTransport {
	async fn lookup(&self, _host: &str) -> std::io::Result<Vec<IpAddr>> {
		// A public test address, so the egress guard passes without DNS.
		Ok(vec!["203.0.113.10".parse().expect("ip")])
	}

	async fn post(&self, request: ProviderRequest) -> Result<ProviderResponse, TransportError> {
		let body = String::from_utf8_lossy(&request.body).into_owned();
		let payload: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
		self.record.lock().expect("lock").finish_reason = None;
		let answer = match &self.live {
			Some(budget) => self.ask(budget, request, &payload["model"]).await,
			None => {
				let responder = Arc::clone(&*self.inner.lock().expect("lock"));
				responder
					.respond(&body)
					.map(|(status, body)| ProviderResponse { status, body, retry_after: None })
			}
		};
		let mut record = self.record.lock().expect("lock");
		let response = match answer {
			Ok(response) => response,
			Err(error) => {
				record.failure = Some(match &error {
					TransportError::Failed(why) if self.live.is_some() => why.clone(),
					TransportError::Timeout if self.live.is_some() => "Timeout".into(),
					_ => "AgentProviderException".into(),
				});
				return Err(error);
			}
		};
		if (200..300).contains(&response.status) {
			if Self::remember(&mut record, &response.body) {
				record.evidence.add_messages(&payload["messages"]);
			}
		} else {
			record.failure = Some(format!("HTTP {}", response.status));
		}
		Ok(response)
	}
}

/// One person on their own provider, which needs no subscription, so a run
/// depends on nothing but the transport. Each run is a fresh conversation
/// on the fixture's entity.
pub struct EvalHarness {
	pub state: BackendState,
	pub token: String,
	pub transport: Arc<RecordingTransport>,
	pub fixtures: BTreeMap<String, EvalFixture>,
	entities: tokio::sync::Mutex<HashMap<String, Entity>>,
}

impl EvalHarness {
	/// Starts a harness whose model calls go through its recording transport.
	/// The provider key only ever goes to that provider.
	pub async fn start(fixtures: BTreeMap<String, EvalFixture>) -> Self {
		let harness = Self::on(support::state().await, fixtures, None).await.0;
		support::ok(
			&harness.state,
			&harness.token,
			"/agent/saveProviderSettings",
			json!({"baseUrl": "https://api.example.test/v1", "model": "recorded-model", "apiKey": "sk-offline-test-key"}),
		)
		.await;
		harness
	}

	/// Starts a harness that asks the built-in provider with `key`, as
	/// someone on the paid plan would, for as long as `budget` lasts.
	pub async fn asking(key: &str, fixtures: BTreeMap<String, EvalFixture>, budget: Arc<Budget>) -> Self {
		let key = key.to_owned();
		let state = support::state_with(move |name| match name {
			"OPENCODE_ZEN_API_KEY" => Some(key.clone()),
			"AGENT_KEY_ENCRYPTION_KEY" => Some(support::SEALING_KEY.to_owned()),
			_ => None,
		})
		.await;
		let (harness, person) = Self::on(state, fixtures, Some(budget)).await;
		support::subscribe(&harness.state, person, crate::billing::PLUS_PLAN_ID).await;
		harness
	}

	async fn on(state: BackendState, fixtures: BTreeMap<String, EvalFixture>, live: Option<Arc<Budget>>) -> (Self, Id<Account>) {
		let transport = RecordingTransport::new(live);
		transport::install(&state, Arc::clone(&transport) as Arc<dyn GuideTransport>);
		let email = format!("{}@openbudget.test", uuid::Uuid::new_v4().simple());
		let (person, token) = support::person(&state, &email).await;
		let harness = Self {
			state,
			token,
			transport,
			fixtures,
			entities: tokio::sync::Mutex::new(HashMap::new()),
		};
		(harness, person)
	}

	/// The seeded entity of `fixture_id`, created on first use through the
	/// same RPCs the app calls.
	pub async fn entity_for(&self, fixture_id: &str) -> Entity {
		let mut entities = self.entities.lock().await;
		if let Some(entity) = entities.get(fixture_id) {
			return entity.clone();
		}
		let fixture = self.fixtures.get(fixture_id).unwrap_or_else(|| panic!("Unknown fixture \"{fixture_id}\"."));
		let created = support::ok(
			&self.state,
			&self.token,
			"/entity/create",
			json!({
				"name": format!("Money guide eval {}", fixture.id),
				"kind": fixture.kind,
				"countryCode": fixture.country_code,
				"baseCurrencyCode": fixture.currency_code,
				"timeZone": fixture.time_zone,
				"taxCountries": [{"countryCode": fixture.country_code}],
			}),
		)
		.await;
		let id = support::id_of(&created);
		if let Some(profile) = &fixture.tax_profile {
			support::ok(
				&self.state,
				&self.token,
				"/tax/saveProfile",
				json!({
					"entityId": id,
					"jurisdiction": fixture.country_code,
					"entityKind": fixture.kind,
					"profileJson": profile.to_string(),
				}),
			)
			.await;
		}
		if !fixture.transactions.is_empty() {
			let account = support::id_of(
				&support::ok(
					&self.state,
					&self.token,
					"/account/create",
					json!({"entityId": id, "name": "Operating account", "kind": "checking", "currencyCode": fixture.currency_code, "onBudget": true}),
				)
				.await,
			);
			for t in &fixture.transactions {
				support::ok(
					&self.state,
					&self.token,
					"/transaction/create",
					json!({"input": {
						"accountId": account,
						"date": t.date,
						"description": t.description,
						"amountMinor": t.amount_minor,
						"status": t.status,
						"lines": [],
					}}),
				)
				.await;
			}
		}
		let entity_id: Id<Entity> = Id::from_uuid(uuid::Uuid::parse_str(&id).expect("uuid"));
		let entity = Entity::query()
			.filter(|e| e.id.eq(entity_id))
			.first(&self.state.db)
			.await
			.expect("entity read")
			.expect("entity");
		entities.insert(fixture_id.to_owned(), entity.clone());
		entity
	}

	/// Pins the guide's clock for `file` and returns its grader.
	pub fn open(&self, file_name: &str, file: &GoldenFile) -> EvalGrader {
		let fixture = self.fixtures.get(&file.fixture);
		let valid = fixture.is_some_and(|f| file.country == UNIVERSAL_COUNTRY_CODE || file.country == f.country_code);
		assert!(valid, "Invalid fixture for {file_name}.");
		// Accounting files ask about the fixture's 2026 book, so the brief
		// and tools read the earlier suite's scenario date for them.
		clock::pin(&self.state, file_name.ends_with("-accounting.yaml").then(accounting_scenario_date));
		EvalGrader::new(&fixture.expect("fixture").country_code)
	}

	/// Asks `ask` against `fixture_id` and records the turn.
	pub async fn run(&self, question_id: &str, ask: &str, fixture_id: &str, run_index: usize) -> EvalRun {
		self.transport.reset();
		let entity = self.entity_for(fixture_id).await;
		let asked = Instant::now();
		let (status, body) = support::rpc(
			&self.state,
			&self.token,
			"chat",
			json!({"entityId": entity.id.to_string(), "conversationId": null, "message": ask}),
		)
		.await;
		let seconds = asked.elapsed().as_secs_f32();

		let mut events: Vec<Value> = Vec::new();
		let mut error = None;
		let mut control_reason = None;
		if status == StatusCode::OK {
			events = body.as_array().cloned().unwrap_or_default();
		} else {
			let code = body["code"].as_str().unwrap_or("StateError").to_owned();
			let failure = self.transport.record.lock().expect("lock").failure.clone();
			error = Some(match code.as_str() {
				"AgentProviderException" => failure.unwrap_or(code.clone()),
				_ => code.clone(),
			});
			if code == "AgentProviderException" && body["message"] == "The assistant returned an empty reply." {
				control_reason = Some(EvalControlReason::EmptyReply);
			}
		}

		let stripped_count = match events.first().and_then(|e| e["conversationId"].as_str()) {
			Some(conversation) => self.stripped_count(conversation).await,
			None => 0,
		};
		let record = self.transport.record.lock().expect("lock");
		let replies: Vec<&Value> = events.iter().filter(|e| e["kind"] == "textDelta").collect();
		let final_reply = replies.last();
		let last_event = events.last().and_then(|e| e["kind"].as_str()).map(str::to_owned);
		let reply_text = final_reply.and_then(|r| r["text"].as_str()).unwrap_or_default().to_owned();
		if error.is_none() && reply_text.trim().is_empty() {
			if final_reply.is_some() {
				control_reason = Some(EvalControlReason::EmptyReply);
			} else if last_event.as_deref() == Some("done") && record.completions.len() == MAX_MODEL_CALLS {
				// The turn ends with done even when it exhausts its model calls.
				control_reason = Some(EvalControlReason::TurnLimit);
			}
		}
		let sum = |field: fn(&RecordedCompletion) -> i64| record.completions.iter().map(field).sum::<i64>();
		EvalRun {
			question_id: question_id.to_owned(),
			run_index,
			reply_text,
			tools_called: events
				.iter()
				.filter(|e| e["kind"] == "toolCall")
				.filter_map(|e| e["toolName"].as_str().map(str::to_owned))
				.collect(),
			successful_tools: record.evidence.successful_tools.clone(),
			retrieved_keys: record.evidence.retrieved_keys(),
			skills_by_key: record.evidence.skills_by_key.clone(),
			resolved_keys: final_reply
				.and_then(|r| r["citations"].as_array())
				.into_iter()
				.flatten()
				.filter_map(|c| c["key"].as_str().map(str::to_owned))
				.collect(),
			stripped_count,
			prompt_tokens: sum(|c| c.prompt),
			cached_tokens: sum(|c| c.cached),
			completion_tokens: sum(|c| c.completion),
			model_calls: i64::try_from(record.completions.len()).unwrap_or(i64::MAX),
			cost_micro_usd: sum(|c| pricing::cost_micro_usd(c.prompt, c.cached, c.completion).unwrap_or(0)),
			error,
			last_event,
			control_reason,
			finish_reason: record.finish_reason,
			seconds,
		}
	}

	/// Asks `question` against the fixture of its file, on the guide clock
	/// [`Self::open`] pinned for the file.
	pub async fn run_question(&self, file: &GoldenFile, question: &GoldenQuestion, run_index: usize) -> EvalRun {
		self.run(&question.id, &question.prompt(), &file.fixture, run_index).await
	}

	/// The markers the model wrote minus the ones the server kept in the
	/// stored replies: the markers it stripped.
	async fn stripped_count(&self, conversation: &str) -> i64 {
		let written: usize = {
			let record = self.transport.record.lock().expect("lock");
			record
				.completions
				.iter()
				.map(|c| CITATION_MARKER.find_iter(c.content.as_deref().unwrap_or("")).count())
				.sum()
		};
		let id = Id::from_uuid(uuid::Uuid::parse_str(conversation).expect("uuid"));
		let stored = AgentMessage::query()
			.filter(|m| m.conversation_id.eq(id) & m.role.eq("assistant".to_owned()))
			.all(&self.state.db)
			.await
			.expect("messages");
		let kept: usize = stored.iter().map(|m| CITATION_MARKER.find_iter(&m.content).count()).sum();
		i64::try_from(written.saturating_sub(kept)).unwrap_or(0)
	}
}

/// A suite that stopped because the provider kept failing.
#[derive(Debug)]
pub struct EvalAborted {
	/// The question being asked when the suite stopped.
	pub question_id: String,
	pub error: String,
	/// Completed and partial file outcomes when the suite stopped.
	pub outcomes: Vec<CountryOutcome>,
}

/// Picks the provider side for one run, given the question, the run index
/// and the fixture entity's id.
pub type BeforeRun<'a> = &'a dyn Fn(&GoldenQuestion, usize, &str) -> Arc<dyn Responder>;

/// The earlier suite's date for accounting files: 11 December 2026, noon
/// UTC.
#[must_use]
pub fn accounting_scenario_date() -> chrono::DateTime<chrono::Utc> {
	use chrono::TimeZone;
	chrono::Utc.with_ymd_and_hms(2026, 12, 11, 12, 0, 0).single().expect("date")
}

/// Asks every question of `golden_files` `runs_per_question` times, grades
/// each run and returns the outcomes per file.
pub async fn run_eval_suite(
	harness: &EvalHarness,
	golden_files: &GoldenFiles,
	runs_per_question: usize,
	before_run: Option<BeforeRun<'_>>,
) -> Result<Vec<CountryOutcome>, EvalAborted> {
	let mut outcomes: Vec<CountryOutcome> = Vec::new();
	let mut consecutive = 0;
	for (file_name, file) in golden_files {
		let grader = harness.open(file_name, file);
		outcomes.push(CountryOutcome {
			file_name: Some(file_name.clone()),
			fixture: Some(file.fixture.clone()),
			..CountryOutcome::new(&file.country, Vec::new())
		});
		for question in &file.questions {
			outcomes.last_mut().expect("outcome").questions.push(QuestionOutcome::new(question.clone(), Vec::new()));
			for index in 0..runs_per_question {
				if let Some(before) = before_run {
					let entity = harness.entity_for(&file.fixture).await;
					harness.transport.set_inner(before(question, index, &entity.id.to_string()));
				}
				let run = harness.run_question(file, question, index).await;
				let failures = grader.grade(question, &run);
				let error = run.error.clone();
				outcomes
					.last_mut()
					.and_then(|o| o.questions.last_mut())
					.expect("question")
					.runs
					.push(GradedRun::new(run, failures));
				consecutive = if error.is_none() { 0 } else { consecutive + 1 };
				if let Some(error) = error
					&& consecutive >= MAX_CONSECUTIVE_PROVIDER_ERRORS
				{
					clock::pin(&harness.state, None);
					return Err(EvalAborted {
						question_id: question.id.clone(),
						error,
						outcomes,
					});
				}
			}
		}
	}
	clock::pin(&harness.state, None);
	Ok(outcomes)
}
