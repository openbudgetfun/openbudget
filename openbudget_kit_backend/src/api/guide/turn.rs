//! One Money guide turn: history, tools, metering and persistence.
//!
//! The handler owns authentication; this module keeps the model loop, so
//! tests drive it through a scripted transport.

use std::collections::HashSet;

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentConversation;
use openbudget_db::AgentMessage;
use openbudget_db::AgentProposal;
use openbudget_db::AgentUsageRecord;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewAgentConversation;
use openbudget_db::NewAgentMessage;
use openbudget_db::UserSettings;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use super::citations::CitationCatalogue;
use super::citations::CitationSource;
use super::completions;
use super::completions::Completion;
use super::completions::CompletionTarget;
use super::completions::CompletionUsage;
use super::completions::ToolCall;
use super::completions::ToolChoice;
use super::context;
use super::context::StoredMessage;
use super::errors;
use super::jurisdiction::EntityShape;
use super::jurisdiction::Jurisdiction;
use super::prompt;
use super::prompt::ProfileAnswers;
use super::proposals;
use super::provider;
use super::provider::Selection;
use super::tools;
use super::tools::ToolContext;
use super::transport;
use super::usage;
use super::views;
use super::widgets;
use crate::api::budget::tax_countries;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

/// The most model calls one turn may make, tool round trips included.
pub const MAX_MODEL_CALLS: usize = 6;

/// The most characters of the first message kept as a title.
pub const TITLE_LENGTH: usize = 60;

pub const PRIVACY_MODE_MESSAGE: &str = "Privacy mode is on, so the guide runs on your device. Turn privacy mode off to use the standard guide.";

/// Runs one turn and returns its events in order: `usage` after each model
/// call, `toolCall` for each requested tool, `proposal` for each change a
/// tool proposed, one `textDelta` with the reply, then `done`.
///
/// # Errors
///
/// `ValidationException` in privacy mode or for an empty or long message,
/// the provider's errors before anything is written, and
/// `AgentProviderException` for a failed reply, or one empty twice.
pub async fn chat(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	conversation_id: Option<Id<AgentConversation>>,
	message: &str,
) -> Result<Vec<Value>, ApiError> {
	// In privacy mode the conversation must never reach the server: the
	// device runs the guide against the enclave through `private_ai`.
	if private_guide(state, user_id).await? {
		return Err(ApiError::validation(PRIVACY_MODE_MESSAGE));
	}
	let trimmed = message.trim();
	if trimmed.is_empty() {
		return Err(ApiError::validation("Message must not be empty."));
	}
	if context::estimate_tokens(trimmed) > context::MAX_MESSAGE_TOKENS {
		return Err(ApiError::validation("Message is too long."));
	}

	// Resolve before writing anything, so a missing plan or key leaves no
	// half-started conversation behind.
	provider::resolve(state, user_id, true).await?;
	let (entity, _) = state.require_entity(user_id, entity_id, RoleLevel::Viewer).await?;

	let mut conversation = match conversation_id {
		None => {
			NewAgentConversation {
				user_id,
				entity_id,
				title: title_of(trimmed),
			}
			.insert(&state.db)
			.await?
		}
		Some(id) => require_conversation(state, user_id, id, Some(entity_id)).await?,
	};
	let id = conversation.id;
	append(state, id, "user", trimmed.to_owned(), Appended::default()).await?;
	touch(state, &mut conversation).await?;

	let tools = tools::definitions(true);
	let mut citations = citation_catalogue(state, id).await?;
	// One brief per turn: the static rules and the brief stay identical
	// across the turn's model calls, so the provider can cache them.
	let system = prompt::system_messages(&entity_brief(state, &entity).await?);
	let fixed_tokens = context::estimate_json_tokens(&Value::Array(system.clone()))
		+ context::estimate_json_tokens(&Value::Array(tools.clone()));
	let mut turn_start: Option<usize> = None;
	let mut logged_compactions = 0;
	let mut views: Vec<Value> = Vec::new();
	let mut events = Vec::new();
	let mut said = Said::default();
	let mut asked_again = false;
	let mut silences = 0;
	let mut widget_failed = None;
	let mut note = Vec::new();
	let mut called_a_view = false;

	for call in 1..=MAX_MODEL_CALLS {
		let selection = provider::resolve(state, user_id, false).await?;
		let window = context::window(&stored_messages(state, id).await?, fixed_tokens);
		if !window.fits {
			return Err(ApiError::validation(
				"This conversation is too long to continue. Start a new one.",
			));
		}
		// The new user message is the last one stored before the first call.
		let first = *turn_start.get_or_insert(window.messages.len().saturating_sub(1));
		let compactions = window.compaction_positions.iter().filter(|p| **p >= first).count();
		if compactions > logged_compactions {
			logged_compactions = compactions;
			// Ids and counts only: never message text.
			eprintln!(
				"guide: compacted history conversation={id} elided={} tokens={}",
				window.elided_results, window.history_tokens
			);
		}
		let mut messages = system.clone();
		messages.extend(window.messages);
		messages.append(&mut note);
		// A turn with no call left has to end in words.
		let choice = if call < MAX_MODEL_CALLS { ToolChoice::Auto } else { ToolChoice::None };
		let reply = complete(state, user_id, Some(id), &selection, &messages, &tools, choice).await?;
		events.push(json!({
			"kind": "usage",
			"conversationId": id.to_string(),
			"costMicroUsd": if selection.metered() { reply.usage.cost_micro_usd().unwrap_or(0) } else { 0 },
		}));

		// Resolve before anything is stored or sent, so the stored text, the
		// returned text and the history the model sees next all agree.
		let mut resolution = citations.resolve(reply.content.as_deref().unwrap_or(""));
		if resolution.stripped_count > 0 {
			eprintln!(
				"guide: stripped unresolved citation keys conversation={id} stripped={}",
				resolution.stripped_count
			);
		}
		let ends = reply.tool_calls.is_empty();
		// Nothing is shown without a call, whatever the reply says is there.
		if ends && !called_a_view && !asked_again && call < MAX_MODEL_CALLS && speaks_of_a_widget(&resolution.text) {
			asked_again = true;
			note = vec![
				json!({"role": "assistant", "content": resolution.text}),
				json!({"role": "system", "content": NOTHING_SHOWN}),
			];
			continue;
		}
		// A view with no word beside it says what it is.
		if ends && resolution.text.is_empty() && !said.answers() {
			resolution.text = views.last().map_or_else(String::new, views::fallback);
			// A model that said nothing at all usually answers the second
			// time, or the third.
			if resolution.text.is_empty() && silences < MOST_SILENCES && call < MAX_MODEL_CALLS {
				silences += 1;
				note = vec![json!({"role": "system", "content": NOTHING_SAID})];
				continue;
			}
		}
		let cited: Vec<Value> = resolution.sources.iter().map(citation_json).collect();
		let names = reply.tool_calls.iter().map(|call| call.name.as_str());
		called_a_view |= names.clone().any(|name| views::VIEW_TOOL_NAMES.contains(&name));
		said.add(&resolution.text, &cited, resolution.touches_tax_or_investment, looks_up(names));
		append(
			state,
			id,
			"assistant",
			resolution.text.clone(),
			Appended {
				tool_calls_json: (!reply.tool_calls.is_empty())
					.then(|| Value::Array(reply.tool_calls.iter().map(ToolCall::to_json).collect()).to_string()),
				citations_json: (!cited.is_empty()).then(|| Value::Array(cited.clone()).to_string()),
				touches_tax_or_investment: resolution.touches_tax_or_investment,
				tool_call_id: None,
			},
		)
		.await?;

		if reply.tool_calls.is_empty() {
			if said.text.is_empty() {
				return Err(errors::provider_failed("The assistant returned an empty reply."));
			}
			events.push(json!({
				"kind": "textDelta",
				"conversationId": id.to_string(),
				"text": said.text,
				"viewsJson": (!views.is_empty()).then(|| Value::Array(views.clone()).to_string()),
				"citations": said.cited,
				"touchesTaxOrInvestment": said.touches_tax_or_investment,
			}));
			break;
		}

		for call in &reply.tool_calls {
			events.push(json!({
				"kind": "toolCall",
				"conversationId": id.to_string(),
				"toolName": call.name,
			}));
			let is_view = views::VIEW_TOOL_NAMES.contains(&call.name.as_str());
			let output = if is_view && views.len() >= views::MAX_VIEWS_PER_TURN {
				json!({"error": "At most three views are allowed per turn."}).to_string()
			} else if call.name == widgets::MAKE
				&& let Some(failed) = &widget_failed
			{
				String::clone(failed)
			} else {
				run_tool(state, user_id, entity_id, id, call).await
			};
			if call.name == widgets::MAKE && widgets::not_made(&output) {
				widget_failed = Some(output.clone());
			}
			if is_view && let Some(view) = views::view_from(&output) {
				views.push(view);
			}
			append(
				state,
				id,
				"tool",
				output.clone(),
				Appended {
					tool_call_id: Some(call.id.clone()),
					..Appended::default()
				},
			)
			.await?;
			citations.add_tool_result(&output);
			if let Some(proposal) = proposal_from(state, user_id, &output).await? {
				events.push(json!({
					"kind": "proposal",
					"conversationId": id.to_string(),
					"proposal": proposals::json(&proposal),
				}));
			}
		}
		touch(state, &mut conversation).await?;
	}

	events.push(json!({"kind": "done", "conversationId": id.to_string()}));
	Ok(events)
}

/// A conversation's title: how its first message begins, up to a whole word.
fn title_of(message: &str) -> String {
	let words = message.split_whitespace().collect::<Vec<_>>().join(" ");
	if words.chars().count() <= TITLE_LENGTH {
		return words;
	}
	let start: String = words.chars().take(TITLE_LENGTH).collect();
	let whole = start.rsplit_once(' ').map_or("", |(whole, _)| whole);
	// Text without spaces, such as Japanese, is cut where it is.
	let cut: String = start.chars().take(TITLE_LENGTH - 1).collect();
	let whole = if whole.chars().count() < TITLE_LENGTH / 2 { cut.as_str() } else { whole };
	format!("{}…", whole.trim_end_matches([' ', ',', ';', ':', '.']))
}

/// What the model hears when its reply speaks of a widget it never showed.
const NOTHING_SHOWN: &str = "The person has not seen that reply. You called no tool that shows something, so there is no widget or \
	button under it. If the reply says there is one, call show_widget, make_widget or offer_screens now. If it does not, write it again \
	as it was.";

/// What the model hears when its reply had nothing in it.
const NOTHING_SAID: &str = "Your last reply was empty, so the person has seen nothing. Answer them now, from what the tools returned.";

/// How often a model that says nothing is asked once more in one turn.
const MOST_SILENCES: u32 = 2;

/// Whether `reply` may say that a widget is there. The word is the same in
/// most languages, and a false alarm costs one more call.
fn speaks_of_a_widget(reply: &str) -> bool {
	let reply = reply.to_lowercase();
	["widget", "quick-add", "quick add"].iter().any(|name| reply.contains(name))
}

/// Whether the tools called beside a text only look something up.
fn looks_up<'a>(mut tools: impl Iterator<Item = &'a str> + Clone) -> bool {
	tools.clone().next().is_some()
		&& tools.all(|name| !views::VIEW_TOOL_NAMES.contains(&name) && !tools::PROPOSE_TOOLS.contains(&name))
}

/// The longest text beside a lookup that is taken for "I'll look at your
/// envelopes" rather than for an answer.
const ASIDE: usize = 240;

/// What the guide said in one turn. A model can write part of its answer
/// beside a tool call and the rest after it, and the person reads one reply.
#[derive(Default)]
struct Said {
	text: String,
	cited: Vec<Value>,
	touches_tax_or_investment: bool,
	/// Only what it was about to look up.
	aside: bool,
}

impl Said {
	/// Whether there is an answer yet.
	fn answers(&self) -> bool {
		!self.text.is_empty() && !self.aside
	}

	fn add(&mut self, text: &str, cited: &[Value], touches_tax_or_investment: bool, looking: bool) {
		let text = text.trim();
		if !text.is_empty() {
			let aside = looking && text.chars().count() <= ASIDE;
			if aside && self.answers() {
				return;
			}
			// What it was about to do gives way to what it found.
			if self.aside {
				*self = Self::default();
			}
			self.aside = aside;
		}
		// What is said again, usually in full after the last tool, is said
		// once.
		if text.contains(self.text.as_str()) || (retells(text, &self.text) && text.len() * 2 > self.text.len()) {
			text.clone_into(&mut self.text);
		} else if !self.text.contains(text) && !retells(text, &self.text) {
			self.text.push_str("\n\n");
			self.text.push_str(text);
		}
		for source in cited {
			if !self.cited.contains(source) {
				self.cited.push(source.clone());
			}
		}
		self.touches_tax_or_investment |= touches_tax_or_investment;
	}
}

/// Whether `later` says in other words what `earlier` said: of the longer
/// words in the one that has fewer, nearly half are in the other too.
fn retells(later: &str, earlier: &str) -> bool {
	let words = |text: &str| -> HashSet<String> {
		text.split(|letter: char| !letter.is_alphanumeric())
			.filter(|word| word.chars().count() > 3)
			.map(str::to_lowercase)
			.collect()
	};
	let (later, earlier) = (words(later), words(earlier));
	let fewer = later.len().min(earlier.len());
	fewer >= 6 && later.intersection(&earlier).count() * 5 >= fewer * 2
}

/// Runs a turn for clients without streaming and returns only the
/// conversation id; the client then loads the retained messages.
///
/// # Errors
///
/// What [`chat`] returns, and `StateError` when the turn ended without a
/// reply.
pub async fn chat_complete(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	conversation_id: Option<Id<AgentConversation>>,
	message: &str,
) -> Result<String, ApiError> {
	let events = chat(state, user_id, entity_id, conversation_id, message).await?;
	completed(&events).ok_or_else(errors::turn_incomplete)
}

/// The conversation id of a turn that replied and finished.
#[must_use]
pub fn completed(events: &[Value]) -> Option<String> {
	let replied = events
		.iter()
		.any(|e| e["kind"] == "textDelta" && e["text"].as_str().is_some_and(|t| !t.is_empty()));
	let done = events
		.iter()
		.rev()
		.find(|e| e["kind"] == "done")
		.and_then(|e| e["conversationId"].as_str())
		.map(str::to_owned);
	done.filter(|_| replied)
}

/// Whether the person keeps the guide on their own device, so nothing they
/// ask an AI may pass through the server.
pub(in crate::api) async fn private_guide(state: &BackendState, user_id: Id<AuthAccount>) -> Result<bool, ApiError> {
	Ok(UserSettings::query()
		.filter(|s| s.user_id.eq(user_id))
		.first(&state.db)
		.await?
		.is_some_and(|s| s.private_guide))
}

/// Each provider round trip claims its own hold. A call to the person's own
/// provider only records usage and never enters the allowance.
///
/// The hold is taken here, while the person is still waiting: a person who
/// leaves before it is taken leaves nothing behind. The call and its
/// settlement then run as one task of their own, so a person who closes
/// the page while the provider is answering drops this turn but not the
/// call, and what the provider billed is still charged (or the hold
/// released) instead of the hold lingering until it expires.
pub(in crate::api) async fn complete(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	conversation_id: Option<Id<AgentConversation>>,
	selection: &Selection,
	messages: &[Value],
	tools: &[Value],
	choice: ToolChoice,
) -> Result<Completion, ApiError> {
	let attempt = selection.metered().then(Uuid::new_v4);
	if let Some(attempt) = attempt {
		usage::reserve_chat(&state.db, attempt, user_id).await?;
	}
	let call = call_provider(
		state.clone(),
		user_id,
		conversation_id,
		attempt,
		Selection {
			kind: selection.kind,
			endpoint: selection.endpoint.clone(),
			model: selection.model.clone(),
			api_key: selection.api_key.clone(),
			pinned: selection.pinned.clone(),
		},
		messages.to_vec(),
		tools.to_vec(),
		choice,
	);
	tokio::spawn(call).await.unwrap_or_else(|_| {
		eprintln!("guide: a provider call stopped");
		Err(errors::provider_failed("The assistant could not answer."))
	})
}

#[allow(clippy::too_many_arguments)]
async fn call_provider(
	state: BackendState,
	user_id: Id<AuthAccount>,
	conversation_id: Option<Id<AgentConversation>>,
	attempt: Option<Uuid>,
	selection: Selection,
	messages: Vec<Value>,
	tools: Vec<Value>,
	choice: ToolChoice,
) -> Result<Completion, ApiError> {
	let state = &state;
	let transport = transport::for_state(state);
	let outcome = completions::complete(
		transport.as_ref(),
		CompletionTarget {
			endpoint: &selection.endpoint,
			api_key: &selection.api_key,
			model: &selection.model,
			max_completion_tokens: selection.metered().then_some(usage::MAX_ZEN_COMPLETION_TOKENS),
			pinned: selection.pinned.clone(),
			timeout: completions::REQUEST_TIMEOUT,
		},
		&messages,
		&tools,
		choice,
	)
	.await;
	let mut result = outcome.result;
	let mut reported = outcome.reported_usage;
	if attempt.is_some() && reported.is_some_and(|u| !u.within_bounds()) {
		// Usage a provider could not have billed is refused before it can
		// reach the allowance.
		reported = None;
		result = Err(errors::provider_failed("The provider reported invalid usage."));
	}

	let Some(attempt) = attempt else {
		let reply = result?;
		usage::record_byo(&state.db, user_id, conversation_id, &selection.model, reply.usage).await?;
		return Ok(reply);
	};
	let billed: Option<CompletionUsage> = result.as_ref().ok().map(|r| r.usage).or(reported);
	let finished = match billed {
		None => usage::release(&state.db, attempt, user_id, usage::Purpose::Chat).await.map(|_| ()),
		Some(billed) => usage::settle(
			&state.db,
			attempt,
			user_id,
			usage::Purpose::Chat,
			usage::Charge::zen(billed, conversation_id),
			Utc::now(),
		)
		.await
		.map(|_| ()),
	};
	if finished.is_err() {
		eprintln!("guide: managed chat usage could not be finalized");
		// The provider error takes precedence when the call already failed.
		if result.is_ok() {
			return Err(errors::provider_failed("The assistant usage could not be recorded."));
		}
	}
	result
}

/// The guide's brief for one budget, with the guardrail answers recorded on
/// its tax profile and the other countries it pays tax in. Only the four tax
/// packs keep a profile.
///
/// # Errors
///
/// `TaxRulesUnavailableException` when the pack has no rules for this year.
pub async fn entity_brief(state: &BackendState, entity: &Entity) -> Result<String, ApiError> {
	let mut profile = ProfileAnswers::default();
	let countries = tax_countries::rows(&state.db, entity).await?;
	let (main, others) = match countries.split_first() {
		Some((main, others)) => (Some(main), others),
		None => (None, [].as_slice()),
	};
	if entity.tax_country().and_then(Jurisdiction::from_country_code).is_some()
		&& let Some(record) = crate::api::tax::saved_profile(&state.db, entity).await?
		&& let Ok(Value::Object(answers)) = serde_json::from_str::<Value>(&record.profile_json)
	{
		profile.tax_resident = answers.get("taxResident").and_then(Value::as_bool);
		profile.us_person = answers.get("usPerson").and_then(Value::as_bool);
	}
	// What the person said of their main country answers the same question.
	profile.tax_resident = profile
		.tax_resident
		.or_else(|| main.and_then(|row| row.basis.as_deref()).map(|basis| basis == "resident"));
	let mut brief = prompt::brief(
		&EntityShape::from(entity),
		&entity.base_currency_code,
		super::clock::now(state),
		profile,
		None,
	)?;
	if let Some(line) = prompt::other_countries_line(entity, others) {
		brief.push('\n');
		brief.push_str(&line);
	}
	Ok(brief)
}

/// The caller's conversations in one budget, most recently used first.
///
/// # Errors
///
/// When the caller cannot read the budget.
pub async fn list_conversations(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
) -> Result<Vec<Value>, ApiError> {
	state.require_entity(user_id, entity_id, RoleLevel::Viewer).await?;
	let mut rows = AgentConversation::query()
		.filter(|c| c.entity_id.eq(entity_id) & c.user_id.eq(user_id))
		.all(&state.db)
		.await?;
	rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| b.id.cmp(&a.id)));
	Ok(rows.iter().map(conversation_json).collect())
}

/// The user and assistant messages of one conversation, oldest first. Tool
/// traffic stays hidden, and what the guide said in one turn is one reply,
/// with the views that turn composed.
///
/// # Errors
///
/// `NotFoundException` for another person's conversation.
pub async fn get_messages(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	conversation_id: Id<AgentConversation>,
) -> Result<Vec<Value>, ApiError> {
	let conversation = require_conversation(state, user_id, conversation_id, None).await?;
	// A member removed from the budget no longer reads its guide history.
	state.require_entity(user_id, conversation.entity_id, RoleLevel::Viewer).await?;
	let messages = all_messages(state, conversation_id).await?;
	let mut visible = Vec::new();
	let mut views: Vec<Value> = Vec::new();
	let mut view_calls: Vec<String> = Vec::new();
	let mut said = Said::default();
	for message in &messages {
		match message.role.as_str() {
			"user" => {
				views.clear();
				view_calls.clear();
				said = Said::default();
				visible.push(message_json(message, None));
			}
			"assistant" => {
				let calls: Vec<Value> = message
					.tool_calls_json
					.as_deref()
					.and_then(|raw| serde_json::from_str(raw).ok())
					.unwrap_or_default();
				let names = calls.iter().map(|call| call["function"]["name"].as_str().unwrap_or(""));
				for (call, name) in calls.iter().zip(names.clone()) {
					if let (true, Some(call_id)) = (views::VIEW_TOOL_NAMES.contains(&name), call["id"].as_str()) {
						view_calls.push(call_id.to_owned());
					}
				}
				// The reply so far makes way for the longer one.
				if !said.text.is_empty() {
					visible.pop();
				}
				let cited: Vec<Value> = message
					.citations_json
					.as_deref()
					.and_then(|raw| serde_json::from_str(raw).ok())
					.unwrap_or_default();
				said.add(&message.content, &cited, message.touches_tax_or_investment, looks_up(names));
				if !said.text.is_empty() {
					let views_json = (!views.is_empty()).then(|| Value::Array(views.clone()).to_string());
					let mut reply = message_json(message, views_json);
					reply["content"] = json!(said.text);
					reply["citationsJson"] = json!((!said.cited.is_empty()).then(|| Value::Array(said.cited.clone()).to_string()));
					reply["touchesTaxOrInvestment"] = json!(said.touches_tax_or_investment);
					visible.push(reply);
				}
			}
			"tool" => {
				if message.tool_call_id.as_ref().is_some_and(|id| view_calls.contains(id))
					&& let Some(view) = views::view_from(&message.content)
				{
					views.push(view);
				}
			}
			_ => {}
		}
	}
	Ok(visible)
}

/// Deletes a conversation and its messages. Proposals survive, so the
/// person can still review what was suggested; usage rows keep their cost
/// and lose the link to the deleted conversation.
///
/// # Errors
///
/// `NotFoundException` for another person's conversation.
pub async fn delete_conversation(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	conversation_id: Id<AgentConversation>,
) -> Result<(), ApiError> {
	let conversation = require_conversation(state, user_id, conversation_id, None).await?;
	let tx = state.db.begin().await?;
	AgentMessage::query()
		.filter(|m| m.conversation_id.eq(conversation_id))
		.delete(&tx)
		.await?;
	AgentUsageRecord::update()
		.filter(|u| u.conversation_id.eq(Some(conversation_id)))
		.set(|u| u.conversation_id, None)
		.run(&tx)
		.await?;
	conversation.destroy(&tx).await?;
	tx.commit().await?;
	Ok(())
}

/// The conversation, if the caller started it (and, given `entity_id`, in
/// that budget). Anything else answers as missing.
async fn require_conversation(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	conversation_id: Id<AgentConversation>,
	entity_id: Option<Id<Entity>>,
) -> Result<AgentConversation, ApiError> {
	AgentConversation::query()
		.filter(|c| c.id.eq(conversation_id) & c.user_id.eq(user_id))
		.first(&state.db)
		.await?
		.filter(|c| entity_id.is_none_or(|e| c.entity_id == e))
		.ok_or_else(|| ApiError::not_found("Conversation not found"))
}

#[derive(Default)]
struct Appended {
	tool_calls_json: Option<String>,
	tool_call_id: Option<String>,
	citations_json: Option<String>,
	touches_tax_or_investment: bool,
}

async fn append(
	state: &BackendState,
	conversation_id: Id<AgentConversation>,
	role: &str,
	content: String,
	extra: Appended,
) -> Result<AgentMessage, ApiError> {
	Ok(NewAgentMessage {
		conversation_id,
		role: role.to_owned(),
		content,
		tool_calls_json: extra.tool_calls_json,
		tool_call_id: extra.tool_call_id,
		citations_json: extra.citations_json,
		touches_tax_or_investment: extra.touches_tax_or_investment,
	}
	.insert(&state.db)
	.await?)
}

async fn touch(state: &BackendState, conversation: &mut AgentConversation) -> Result<(), ApiError> {
	conversation.updated_at = Utc::now();
	conversation.save(&state.db).await?;
	Ok(())
}

/// Every stored message, oldest first. Compaction reads these rows and never
/// rewrites them.
async fn all_messages(state: &BackendState, conversation_id: Id<AgentConversation>) -> Result<Vec<AgentMessage>, ApiError> {
	let mut rows = AgentMessage::query()
		.filter(|m| m.conversation_id.eq(conversation_id))
		.all(&state.db)
		.await?;
	rows.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
	Ok(rows)
}

async fn stored_messages(state: &BackendState, conversation_id: Id<AgentConversation>) -> Result<Vec<StoredMessage>, ApiError> {
	Ok(all_messages(state, conversation_id).await?.iter().map(StoredMessage::from).collect())
}

/// The keys every stored tool result makes citable, so a later turn can
/// cite what an earlier turn retrieved.
async fn citation_catalogue(state: &BackendState, conversation_id: Id<AgentConversation>) -> Result<CitationCatalogue, ApiError> {
	let mut catalogue = CitationCatalogue::new();
	for message in all_messages(state, conversation_id).await? {
		if message.role == "tool" {
			catalogue.add_tool_result(&message.content);
		}
	}
	Ok(catalogue)
}

async fn run_tool(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	conversation_id: Id<AgentConversation>,
	call: &ToolCall,
) -> String {
	let arguments = if call.arguments_json.trim().is_empty() {
		Value::Object(Map::new())
	} else {
		match serde_json::from_str::<Value>(&call.arguments_json) {
			Ok(value @ Value::Object(_)) => value,
			_ => return json!({"error": "Tool arguments were not valid JSON."}).to_string(),
		}
	};
	tools::call(
		state,
		ToolContext {
			user_id,
			entity_id: Some(entity_id),
			conversation_id: Some(conversation_id),
			can_propose: true,
		},
		&call.name,
		arguments,
	)
	.await
}

async fn proposal_from(state: &BackendState, user_id: Id<AuthAccount>, output: &str) -> Result<Option<AgentProposal>, ApiError> {
	let Ok(Value::Object(decoded)) = serde_json::from_str::<Value>(output) else {
		return Ok(None);
	};
	let Some(raw) = decoded.get("proposalId").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
		return Ok(None);
	};
	let Ok(id) = Id::<AgentProposal>::parse(raw) else {
		return Ok(None);
	};
	Ok(AgentProposal::query()
		.filter(|p| p.id.eq(id) & p.user_id.eq(user_id))
		.first(&state.db)
		.await?)
}

fn citation_json(source: &CitationSource) -> Value {
	json!({
		"key": source.key,
		"title": source.title,
		"url": source.url,
		"authority": source.authority,
		"verifiedOn": source.verified_on,
		"grade": source.grade,
		"announced": source.announced,
	})
}

/// The JSON a client reads for one conversation.
#[must_use]
pub fn conversation_json(c: &AgentConversation) -> Value {
	json!({
		"id": c.id.to_string(),
		"userId": c.user_id.to_string(),
		"entityId": c.entity_id.to_string(),
		"title": c.title,
		"createdAt": c.created_at.to_rfc3339(),
		"updatedAt": c.updated_at.to_rfc3339(),
	})
}

fn message_json(m: &AgentMessage, views_json: Option<String>) -> Value {
	json!({
		"id": m.id.to_string(),
		"conversationId": m.conversation_id.to_string(),
		"role": m.role,
		"content": m.content,
		"viewsJson": views_json,
		"citationsJson": m.citations_json,
		"touchesTaxOrInvestment": m.touches_tax_or_investment,
		"createdAt": m.created_at.to_rfc3339(),
	})
}
