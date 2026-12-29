//! Money Guide for one entity: earlier conversations, the conversation open
//! now with a composer pinned under it, and the changes the guide suggests,
//! each waiting for an explicit yes.
//!
//! The server answers a turn whole, after reading the budget and calling the
//! model. The turn runs in [`turns`], outside this screen's state, so the
//! person can leave and find the reply waiting when they come back. Every
//! other reply reaches the state only through `try_` reads and writes and
//! only while the page is still the one on screen.
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;

use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::Reveal;
use leptoskit::native::Role;
use leptoskit::native::ScrollAlign;
use leptoskit::native::reactive::Show;
use leptoskit::prelude::*;
use crate::remember_keyed;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use leptoskit::reactive::ArcMemo;
use leptoskit::reactive::batch;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::AgentConversation;
use openbudget_api::AgentMessage;
use openbudget_api::AgentProposalPayload;
use openbudget_api::AgentProposalStatus;
use openbudget_api::BudgetMonth;
use openbudget_api::Error;
use openbudget_api::GuideCitation;
use openbudget_api::GuideEvent;
use openbudget_api::PrivateAiStatus;
use openbudget_api::PrivateGuide;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;

use crate::components::assistant_view;
use crate::components::assistant_view::ViewContext;
use crate::components::budget_navigation::back_to_more;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::guide::cited;
use crate::components::guide::failure;
use crate::components::guide::failure::Failure;
use crate::components::guide::failure::Step;
use crate::components::guide::mask;
use crate::components::guide::prose;
use crate::components::guide::provider;
use crate::components::guide::sources;
use crate::components::guide::turns;
use crate::components::guide::usage;
use crate::components::guide::usage::Usage;
use crate::components::guide::words;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::sketch_input;
use crate::components::widgets::Desk;
use crate::navigation;
use crate::routes::Navigation;
use crate::services::private_ai;
use crate::services::session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::BODY;
use crate::theme::DISPLAY;
use crate::theme::FIGURES;
use crate::theme::INK_2;
use crate::theme::LARGE_LEADING;
use crate::theme::MIST;
use crate::theme::PAPER;
use crate::theme::SELECT;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Assistant {
	pub entity_id: String,
}

/// The line set beside the composer, as the approved design words it.
const GUIDANCE: &str = "Guidance, not advice. The guide reads your budget to answer and can be wrong. Check before you act; it never moves money without your yes.";

/// Questions to start from, for an empty conversation. Choosing one puts it
/// in the composer; nothing is sent until Send.
const SUGGESTED: [&str; 4] = [
	"What’s overspent?",
	"Which categories need money this month?",
	"Where did my money go last month?",
	"How much is ready to assign?",
];

/// The conversation privacy mode keeps in this page, never on OpenBudget.
const DEVICE: &str = "on-device";

/// Said under the composer while privacy mode is on.
const PRIVATE_NOTE: &str = "Privacy mode is on. Questions are sealed on this device, and this conversation is kept only in this page.";

const OFFLINE: &str =
	"Could not reach OpenBudget. Check your connection, then refresh conversations.";

/// The server titles a new conversation with the start of its first
/// question; a lost turn's conversation is found by it.
const TITLE_CHARS: usize = 60;

fn empty_arc_slice<T>() -> Arc<[T]> {
	Arc::from(Vec::new())
}

/// Entity currency and country metadata loaded once on startup.
#[derive(Clone, Debug, PartialEq, Eq)]
struct EntityMeta {
	currency: String,
	/// The main tax country; empty until someone has said.
	country: String,
}

/// A money move just applied from a suggestion, kept so it can be moved
/// back.
#[derive(Clone, Debug, PartialEq)]
struct Undo {
	month: i32,
	from: String,
	to: String,
	amount_minor: i64,
	from_name: String,
}

/// Privacy mode runtime state, never tracked by UI renders so mutating history
/// or caching the prompt/tool definitions never clones or rebuilds the page.
#[derive(Clone)]
struct Private {
	status: PrivateAiStatus,
	/// Read on the first question and shared via `Arc` across subsequent turns.
	guide: Option<Arc<PrivateGuide>>,
	/// The device conversation, in the chat completions shape.
	history: Vec<Value>,
	/// Numbers the device conversation's messages.
	count: u64,
}

/// One retained or device message with its views and citations parsed once on
/// arrival instead of on every render.
struct ParsedMessage {
	id: Option<String>,
	conversation_id: String,
	assistant: bool,
	content: String,
	views: Vec<(usize, assistant_view::ValidatedView)>,
	/// A reply split at its citation markers, with its numbered sources.
	cited: Option<cited::Cited>,
	/// What the guide looked at for this reply, known only for a turn this
	/// device saw run.
	tools: Vec<&'static str>,
	touches_tax_or_investment: bool,
}

fn parse_views(
	raw_views: &[Value],
	context: Option<&ViewContext>,
) -> Vec<(usize, assistant_view::ValidatedView)> {
	let Some(context) = context else {
		return Vec::new();
	};
	if raw_views.len() > 3 {
		return Vec::new();
	}
	raw_views
		.iter()
		.enumerate()
		.filter_map(|(index, view)| {
			assistant_view::validate(view, context).map(|validated| (index, validated))
		})
		.collect()
}

fn parse_views_json(json: Option<&str>, context: Option<&ViewContext>) -> Vec<(usize, assistant_view::ValidatedView)> {
	json.and_then(|json| serde_json::from_str::<Vec<Value>>(json).ok())
		.map_or_else(Vec::new, |raw| parse_views(&raw, context))
}

fn cite(content: &str, citations: Vec<GuideCitation>) -> cited::Cited {
	let sources: Vec<cited::Source> = citations.into_iter().take(50).map(cited::Source::from).collect();
	cited::parse(content, &sources)
}

impl ParsedMessage {
	fn from_agent_message(message: AgentMessage, context: Option<&ViewContext>) -> Self {
		let assistant = message.role == "assistant";
		let views = if assistant {
			parse_views_json(message.views_json.as_deref(), context)
		} else {
			Vec::new()
		};
		let cited = assistant.then(|| {
			let citations = GuideCitation::list_from_json(message.citations_json.as_deref()).unwrap_or_default();
			cite(&message.content, citations)
		});
		Self {
			id: message.id,
			conversation_id: message.conversation_id,
			assistant,
			content: message.content,
			views,
			cited,
			tools: Vec::new(),
			touches_tax_or_investment: message.touches_tax_or_investment,
		}
	}

	fn user(id: String, conversation_id: String, content: String) -> Self {
		Self {
			id: Some(id),
			conversation_id,
			assistant: false,
			content,
			views: Vec::new(),
			cited: None,
			tools: Vec::new(),
			touches_tax_or_investment: false,
		}
	}

	/// The reply a turn's events carry, with the tools it ran.
	fn from_events(turn: u64, events: &[GuideEvent], context: Option<&ViewContext>) -> Option<Self> {
		let mut tools: Vec<&'static str> = Vec::new();
		let mut reply = None;
		for event in events {
			match event {
				GuideEvent::ToolCall { tool_name, .. } => {
					let label = words::tool(tool_name);
					if !tools.contains(&label) {
						tools.push(label);
					}
				}
				GuideEvent::TextDelta {
					conversation_id,
					text,
					views_json,
					citations,
					touches_tax_or_investment,
				} => reply = Some((conversation_id, text, views_json, citations, *touches_tax_or_investment)),
				_ => {}
			}
		}
		let (conversation_id, text, views_json, citations, touches) = reply?;
		Some(Self {
			id: Some(format!("turn-{turn}")),
			conversation_id: conversation_id.clone(),
			assistant: true,
			content: text.clone(),
			views: parse_views_json(views_json.as_deref(), context),
			cited: Some(cite(text, citations.clone())),
			tools,
			touches_tax_or_investment: touches,
		})
	}

	fn private_assistant(
		id: String,
		reply: private_ai::Answer,
		context: Option<&ViewContext>,
	) -> Self {
		let views = parse_views(&reply.views, context);
		let citations = reply
			.citations
			.iter()
			.filter_map(|raw| serde_json::from_value::<GuideCitation>(raw.clone()).ok())
			.collect();
		let cited = Some(cite(&reply.content, citations));
		Self {
			id: Some(id),
			conversation_id: DEVICE.into(),
			assistant: true,
			content: reply.content,
			views,
			cited,
			tools: Vec::new(),
			touches_tax_or_investment: reply.touches_tax_or_investment,
		}
	}
}

/// A pending proposal with its JSON payload decoded once when loaded.
struct ParsedProposal {
	id: Option<String>,
	summary: String,
	payload: Option<AgentProposalPayload>,
}

/// Active conversation selection, in-flight message, and request generation.
#[derive(Clone, Default)]
struct ConversationState {
	selected: Option<String>,
	/// A message on its way, shown in the conversation until the reply.
	pending: Option<String>,
	/// Reading conversations or messages.
	busy: bool,
	/// A guide turn is running for this budget.
	asking: bool,
	/// The turn this page sent, whose reply it may add in place.
	sent: Option<u64>,
	/// A conversation to open once the read in flight ends.
	reopen: Option<String>,
	generation: u64,
}

/// A turn that did not end in a reply, with what was asked.
#[derive(Clone)]
struct Failed {
	failure: Failure,
	ask: turns::Ask,
	/// The conversation the question was found in, once checked.
	found: Option<String>,
	checking: bool,
}

/// Deleting a conversation: the one waiting for a yes, and how it went.
#[derive(Clone, Default)]
struct Deleting {
	confirm: Option<(String, String)>,
	busy: bool,
	notice: Option<&'static str>,
}

/// Loaded proposals and the budget months their moves reference (`Arc`-backed
/// so reads never deep-clone proposal lists or `BTreeMap<i32, BudgetMonth>`).
#[derive(Clone)]
struct ProposalData {
	items: Arc<[Arc<ParsedProposal>]>,
	months: Arc<BTreeMap<i32, BudgetMonth>>,
	problem: Option<String>,
	generation: u64,
}

impl Default for ProposalData {
	fn default() -> Self {
		Self {
			items: empty_arc_slice(),
			months: Arc::new(BTreeMap::new()),
			problem: None,
			generation: 0,
		}
	}
}

/// Transient state for applying, dismissing, or undoing a suggestion.
#[derive(Clone, Default)]
struct ProposalActionState {
	/// The suggestion being applied or dismissed.
	acting: Option<String>,
	/// What the last apply, dismiss or undo did.
	notice: String,
	undo: Option<Undo>,
	undoing: bool,
}

/// Everything a request needs to find its way back to the page.
#[derive(Clone)]
struct Guide {
	/// Hears the buttons of widgets in replies.
	desk: Desk,
	session: session::Session,
	nav: Navigation,
	entity: String,
	/// The account generation the page was built for.
	account: u64,
	entity_meta: RwSignal<Option<Arc<EntityMeta>>>,
	conversations: RwSignal<Arc<[AgentConversation]>>,
	messages: RwSignal<Arc<[Arc<ParsedMessage>]>>,
	turn: RwSignal<ConversationState>,
	status: RwSignal<String>,
	draft: RwSignal<String>,
	/// Bumped when the composer's words are set for the reader (a
	/// suggested question, a message handed back), so the field shows them.
	draft_version: RwSignal<u64>,
	/// Phones show the conversations instead of the open one.
	listing: RwSignal<bool>,
	proposals: RwSignal<ProposalData>,
	proposal_action: RwSignal<ProposalActionState>,
	/// Reactive flag for the composer's privacy note.
	private_enabled: RwSignal<bool>,
	/// Non-reactive privacy mode runtime state (read/updated untracked only).
	private: RwSignal<Option<Private>>,
	failure: RwSignal<Option<Failed>>,
	usage: RwSignal<Usage>,
	sources: RwSignal<Option<sources::Open>>,
	source_problem: RwSignal<bool>,
	provider_open: RwSignal<bool>,
	provider: provider::Sheet,
	deleting: RwSignal<Deleting>,
	/// The reply last copied, by message id.
	copied: RwSignal<Option<String>>,
	/// Brings the last question to the top when it is asked, when its answer
	/// comes and when a conversation opens, so the newest words are in view.
	follow: Reveal,
}

impl Guide {
	fn here(&self) -> bool {
		self.nav.current()
			== crate::routes::Route::Assistant(Assistant {
				entity_id: self.entity.clone(),
			})
	}

	/// Whether the page's state is still there to write to.
	fn alive(&self) -> bool {
		self.turn.try_with_untracked(|_| ()).is_some()
	}

	fn key(&self) -> turns::Key {
		(self.account, self.entity.clone())
	}

	/// Whether a reply to the request numbered `generation` may still land:
	/// the page is on screen and nothing newer was asked.
	fn current(&self, generation: u64) -> bool {
		let ours = self
			.turn
			.try_with_untracked(|t| t.generation == generation)
			.unwrap_or(false);
		ours && self.here()
	}

	fn view_context_untracked(&self) -> Option<ViewContext> {
		let entity = &self.entity;
		self.entity_meta
			.try_with_untracked(|meta| {
				meta.as_ref().map(|meta| {
					ViewContext {
						entity_id: entity.clone(),
						currency: meta.currency.clone(),
					}
				})
			})
			.flatten()
	}
}

fn offline(error: &SessionError) -> bool {
	matches!(
		error,
		SessionError::Request(Error::Transport | Error::InvalidUrl)
	)
}

fn refresh(page: Guide) {
	if page.turn.try_with_untracked(|t| t.busy).unwrap_or(true) {
		return;
	}
	let Some(generation) = batch(|| {
		let next = page.turn.try_update(|t| {
			t.busy = true;
			t.generation += 1;
			t.generation
		});
		page.status.try_set("Loading conversations…".into());
		next
	}) else {
		return;
	};
	// Usage is its own read, so a failing one never holds up the rest.
	#[cfg(not(test))]
	load_usage(&page);
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let entity = page.entity.clone();
		#[cfg(not(test))]
		let (entities, conversations, proposals, private) = {
			let conv_id = entity.clone();
			let (entities, conversations, proposals, private) = futures::join!(
				session.request(|client, token| async move {
					client.list_entities(&token, None).await
				}),
				session.request(move |client, token| {
					let id = conv_id.clone();
					async move { client.agent_conversations(&token, &id).await }
				}),
				read_proposals(&session, &entity),
				// Privacy mode decides where questions go. Without an answer they
				// go to the usual guide, which refuses while privacy mode is on.
				async {
					if private_ai::reads_status() {
						session
							.request(|client, token| async move {
								client.private_ai_status(&token).await
							})
							.await
							.ok()
							.filter(|status| status.enabled)
					} else {
						None
					}
				},
			);
			(entities, conversations, Some(proposals), private)
		};
		#[cfg(test)]
		let (entities, conversations, proposals, private) = {
			// `guide_tests` answers each stub request in strict FIFO order via `Fixture::guide`.
			let entities = session
				.request(|client, token| async move { client.list_entities(&token, None).await })
				.await;
			let has_entity = entities.as_ref().ok().is_some_and(|items| {
				items
					.iter()
					.any(|item| item.id.as_deref() == Some(entity.as_str()))
			});
			let conv_id = entity.clone();
			let conversations = session
				.request(move |client, token| {
					let id = conv_id.clone();
					async move { client.agent_conversations(&token, &id).await }
				})
				.await;
			let proposals = if has_entity {
				Some(read_proposals(&session, &entity).await)
			} else {
				None
			};
			let private = if has_entity && private_ai::reads_status() {
				session
					.request(|client, token| async move { client.private_ai_status(&token).await })
					.await
					.ok()
					.filter(|status| status.enabled)
			} else {
				None
			};
			(entities, conversations, proposals, private)
		};
		if session.generation() != account_generation || !page.current(generation) {
			return;
		}
		let away = entities.as_ref().err().is_some_and(offline)
			|| conversations.as_ref().err().is_some_and(offline);
		let entity_info = entities
			.ok()
			.and_then(|items| items.into_iter().find(|e| e.id.as_deref() == Some(&entity)))
			.map(|e| (e.base_currency_code, e.tax_country_code.unwrap_or_default()));
		let loaded = batch(|| {
			let Some((currency, country)) = entity_info else {
				page.entity_meta.try_set(None);
				page.conversations.try_set(empty_arc_slice());
				page.messages.try_set(empty_arc_slice());
				page.turn.try_update(|t| {
					t.busy = false;
					t.selected = None;
				});
				page.status.try_set(if away {
					OFFLINE.into()
				} else {
					"Could not load conversations. Try again.".into()
				});
				return false;
			};
			page.entity_meta
				.try_set(Some(Arc::new(EntityMeta { currency, country })));
			page.turn.try_update(|t| t.busy = false);
			// Without the list the guide still answers; only the earlier
			// conversations wait for a refresh.
			match conversations {
				Ok(items) if items.iter().all(|item| item.entity_id == entity) => {
					page.conversations.try_set(Arc::from(items));
					page.status.try_set(String::new());
				}
				_ => {
					page.status.try_set(if away {
						OFFLINE.into()
					} else {
						"Could not load conversations. Try again.".into()
					});
				}
			}
			if let Some((listed, months)) = proposals {
				store_proposals(&page, listed, months);
			}
			let enabled = private.is_some();
			page.private.try_update(|slot| {
				*slot = match (private, slot.take()) {
					(Some(status), Some(kept)) => Some(Private { status, ..kept }),
					(Some(status), None) => Some(Private {
						status,
						guide: None,
						history: Vec::new(),
						count: 0,
					}),
					(None, _) => None,
				};
			});
			page.private_enabled.try_set(enabled);
			true
		});
		if loaded {
			#[cfg(test)]
			load_usage(&page);
			resume(&page);
		}
	});
}

/// Reads this period's usage. A reading already shown stays while the next
/// one loads.
fn load_usage(page: &Guide) {
	page.usage.try_update(|usage| {
		if matches!(usage, Usage::Failed) {
			*usage = Usage::Loading;
		}
	});
	let page = page.clone();
	tasks::spawn(async move {
		let result = page
			.session
			.request(|client, token| async move { client.guide_usage(&token).await })
			.await;
		if page.session.generation() != page.account {
			return;
		}
		page.usage.try_update(|usage| {
			*usage = match result {
				Ok(read) => Usage::Ready(read),
				// A failed read keeps the last good one.
				Err(_) if matches!(usage, Usage::Ready(_)) => return,
				Err(_) => Usage::Failed,
			};
		});
	});
}

/// Reads the conversation list again, after a turn may have started one.
fn load_conversations(page: &Guide) {
	let page = page.clone();
	tasks::spawn(async move {
		let entity = page.entity.clone();
		let result = page
			.session
			.request(move |client, token| {
				let id = entity.clone();
				async move { client.agent_conversations(&token, &id).await }
			})
			.await;
		if page.session.generation() != page.account || !page.here() {
			return;
		}
		if let Ok(items) = result
			&& items.iter().all(|item| item.entity_id == page.entity)
		{
			page.conversations.try_set(Arc::from(items));
		}
	});
}

fn open(page: Guide, conversation: String) {
	let Some(busy) = page.turn.try_with_untracked(|t| t.busy) else {
		return;
	};
	if busy {
		return;
	}
	let Some(generation) = batch(|| {
		let next = page.turn.try_update(|t| {
			t.generation += 1;
			t.busy = true;
			t.selected = Some(conversation.clone());
			t.generation
		});
		page.listing.try_set(false);
		page.messages.try_set(empty_arc_slice());
		page.sources.try_set(None);
		forget_device_conversation(&page);
		page.status.try_set("Loading messages…".into());
		next
	}) else {
		return;
	};
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let msg_id = conversation.clone();
		let conv_id = page.entity.clone();
		#[cfg(not(test))]
		let (result, conversations) = futures::join!(
			session.request(move |client, token| {
				let id = msg_id.clone();
				async move { client.agent_messages(&token, &id).await }
			}),
			session.request(move |client, token| {
				let id = conv_id.clone();
				async move { client.agent_conversations(&token, &id).await }
			}),
		);
		#[cfg(test)]
		let (result, conversations) = {
			// `guide_tests` expects `agent/getMessages` before `agent/listConversations`.
			let result = session
				.request(move |client, token| {
					let id = msg_id.clone();
					async move { client.agent_messages(&token, &id).await }
				})
				.await;
			let conversations = session
				.request(move |client, token| {
					let id = conv_id.clone();
					async move { client.agent_conversations(&token, &id).await }
				})
				.await;
			(result, conversations)
		};
		if session.generation() != account_generation || !page.current(generation) {
			return;
		}
		let context = page.view_context_untracked();
		let parsed = match result {
			Ok(messages) if messages.iter().all(|m| m.conversation_id == conversation) => {
				let items: Vec<Arc<ParsedMessage>> = messages
					.into_iter()
					.map(|message| {
						Arc::new(ParsedMessage::from_agent_message(message, context.as_ref()))
					})
					.collect();
				Ok(Arc::<[Arc<ParsedMessage>]>::from(items))
			}
			Err(error) if offline(&error) => Err(OFFLINE),
			_ => Err("Could not load messages. Try opening this conversation again."),
		};
		let entity = page.entity.clone();
		let reopen = batch(|| {
			let reopen = page
				.turn
				.try_update(|t| {
					t.busy = false;
					t.reopen.take()
				})
				.flatten();
			match parsed {
				Ok(messages) => {
					page.messages.try_set(messages);
					page.follow.request();
					page.status.try_set(String::new());
					if let Ok(items) = conversations
						&& items.iter().all(|item| item.entity_id == entity)
					{
						page.conversations.try_set(Arc::from(items));
					}
				}
				Err(message) => {
					page.status.try_set(message.into());
				}
			}
			reopen
		});
		// A reply landed while these messages were on their way; read them
		// again so it shows.
		if let Some(conversation) = reopen {
			open(page, conversation);
		}
	});
}

/// Picks up a turn this budget has running or finished, for a page built
/// after it was asked.
fn resume(page: &Guide) {
	let key = page.key();
	if let Some(ask) = turns::running(&key) {
		let conversation = ask.conversation.clone();
		page.turn.try_update(|t| {
			t.asking = true;
			t.pending = Some(ask.message.clone());
			t.selected = conversation.clone();
		});
		if let Some(conversation) = conversation {
			open(page.clone(), conversation);
		}
		return;
	}
	deliver(page);
}

fn send(page: Guide) {
	let Some((busy, asking)) = page.turn.try_with_untracked(|t| (t.busy, t.asking)) else {
		return;
	};
	let has_currency = page
		.entity_meta
		.try_with_untracked(Option::is_some)
		.unwrap_or(false);
	if busy || asking || !has_currency {
		return;
	}
	let message = page
		.draft
		.try_with_untracked(|draft| draft.trim().to_owned())
		.unwrap_or_default();
	if message.is_empty() {
		page.status.try_set("Type a question first.".into());
		return;
	}
	batch(|| {
		page.draft.try_set(String::new());
		page.draft_version.try_update(|v| *v += 1);
	});
	transmit(page, message);
}

/// Sends the answer a view offered, as the reader's next message.
///
/// A question view can only ask; its answer is ordinary chat and never a
/// change to the budget. Answers are bounded like anything typed.
fn answer(page: Guide, text: String) {
	let text = text.trim();
	if text.is_empty() {
		return;
	}
	if text.chars().count() > 500 {
		page.status
			.try_set("That answer is too long. Type a shorter one.".into());
		return;
	}
	let Some((busy, asking)) = page.turn.try_with_untracked(|t| (t.busy, t.asking)) else {
		return;
	};
	let has_currency = page
		.entity_meta
		.try_with_untracked(Option::is_some)
		.unwrap_or(false);
	if busy || asking || !has_currency {
		page.status
			.try_set("Wait for the current reply before sending another message.".into());
		return;
	}
	transmit(page, text.to_owned());
}

/// Sends one message in the conversation open now. The caller has already
/// checked that it may send.
fn transmit(page: Guide, message: String) {
	if page.private_enabled.try_get_untracked().unwrap_or(false) {
		transmit_private(page, message);
		return;
	}
	let Some(selected) = page.turn.try_with_untracked(|t| t.selected.clone()) else {
		return;
	};
	ask(&page, message, selected);
}

/// Starts a guide turn. It runs outside the page, so leaving does not stop
/// it, and a second one cannot start for this budget while it runs.
fn ask(page: &Guide, message: String, conversation: Option<String>) {
	let key = page.key();
	let known = page
		.conversations
		.try_with_untracked(|items| items.iter().filter_map(|item| item.id.clone()).collect())
		.unwrap_or_default();
	let ask = turns::Ask {
		id: turns::next_id(),
		message: message.clone(),
		conversation,
		known,
	};
	if !turns::begin(&key, ask.clone()) {
		page.status
			.try_set("Wait for the current reply before sending another message.".into());
		return;
	}
	batch(|| {
		page.turn.try_update(|t| {
			t.asking = true;
			t.sent = Some(ask.id);
			t.pending = Some(message);
		});
		page.follow.request();
		page.failure.try_set(None);
		page.sources.try_set(None);
		page.status.try_set(String::new());
	});
	let session = page.session.clone();
	let entity = page.entity.clone();
	tasks::spawn(async move {
		let sent = ask.clone();
		let result = session
			.request(move |client, token| {
				let (entity, sent) = (entity.clone(), sent.clone());
				async move {
					client
						.guide_chat(&token, &entity, sent.conversation.as_deref(), &sent.message)
						.await
				}
			})
			.await;
		let outcome = match result {
			Ok(events) => turns::Outcome::Answered(events),
			Err(error) => turns::Outcome::Failed(Failure::from(&error)),
		};
		turns::finish(&key, ask.id, outcome);
	});
}

/// Shows a finished turn: its reply in place when this page sent it and
/// still shows its conversation, otherwise the conversation read again.
fn deliver(page: &Guide) {
	if !page.alive() || !page.here() || page.session.generation() != page.account {
		return;
	}
	let Some((ask, outcome)) = turns::take_finished(&page.key()) else {
		return;
	};
	let Some(state) = page.turn.try_with_untracked(Clone::clone) else {
		return;
	};
	page.turn.try_update(|t| {
		t.asking = false;
		t.pending = None;
		t.sent = None;
	});
	match outcome {
		turns::Outcome::Answered(events) => {
			let conversation = events
				.iter()
				.find_map(|event| match event {
					GuideEvent::Done { conversation_id }
					| GuideEvent::TextDelta { conversation_id, .. }
					| GuideEvent::ToolCall { conversation_id, .. }
					| GuideEvent::Usage { conversation_id, .. }
					| GuideEvent::Proposal { conversation_id, .. } => Some(conversation_id.clone()),
				})
				.or_else(|| ask.conversation.clone());
			let Some(conversation) = conversation else {
				page.failure.try_set(Some(Failed {
					failure: Failure::Incomplete,
					ask,
					found: None,
					checking: false,
				}));
				return;
			};
			let live = state.sent == Some(ask.id) && state.selected == ask.conversation && !state.busy;
			if live {
				let context = page.view_context_untracked();
				let reply = ParsedMessage::from_events(ask.id, &events, context.as_ref());
				batch(|| {
					page.turn.try_update(|t| t.selected = Some(conversation.clone()));
					page.messages.try_update(|existing| {
						let mut next: Vec<_> = existing.iter().cloned().collect();
						let asked_already = next
							.last()
							.is_some_and(|last| !last.assistant && last.content.trim() == ask.message.trim());
						if !asked_already {
							next.push(Arc::new(ParsedMessage::user(
								format!("asked-{}", ask.id),
								conversation.clone(),
								ask.message.clone(),
							)));
						}
						if let Some(reply) = reply {
							next.push(Arc::new(reply));
						}
						*existing = Arc::from(next);
					});
					page.follow.request();
				});
				load_conversations(page);
			} else if state.busy {
				page.turn.try_update(|t| t.reopen = Some(conversation));
			} else {
				open(page.clone(), conversation);
			}
			load_proposals(page.clone());
			load_usage(page);
		}
		turns::Outcome::Failed(failure) => {
			batch(|| {
				if failure.returns_words() {
					page.draft.try_set(ask.message.clone());
					page.draft_version.try_update(|v| *v += 1);
				}
				page.failure.try_set(Some(Failed {
					failure,
					ask: ask.clone(),
					found: None,
					checking: false,
				}));
			});
			// A turn that failed after storing the question started its
			// conversation; list it so it can be found.
			let maybe_stored = matches!(
				failure,
				Failure::ProviderFailed | Failure::Incomplete | Failure::OwnProviderUnusable
			);
			if maybe_stored && ask.conversation.is_none() {
				load_conversations(page);
			}
			if matches!(failure, Failure::AllowanceExhausted | Failure::EntitlementRequired) {
				load_usage(page);
			}
		}
	}
}

/// The conversation a turn went into: the one it continued, or the one it
/// started, found by its title among those not listed when it was asked.
async fn find_conversation(page: &Guide, ask: &turns::Ask) -> Result<Option<String>, SessionError> {
	if let Some(conversation) = &ask.conversation {
		return Ok(Some(conversation.clone()));
	}
	let entity = page.entity.clone();
	let listed = page
		.session
		.request(move |client, token| {
			let id = entity.clone();
			async move { client.agent_conversations(&token, &id).await }
		})
		.await?;
	let title: String = ask.message.trim().chars().take(TITLE_CHARS).collect();
	Ok(listed
		.into_iter()
		.filter(|item| item.entity_id == page.entity)
		.filter_map(|item| item.id.map(|id| (id, item.title)))
		.find(|(id, listed_title)| !ask.known.contains(id) && listed_title.trim() == title.trim())
		.map(|(id, _)| id))
}

/// What the server kept of a turn whose reply never reached the device.
enum Kept {
	/// Nothing: the question can be sent as if for the first time.
	Nothing,
	/// The question, with no reply after it yet.
	Question(String),
	/// The question and its reply.
	Answered(String, Vec<AgentMessage>),
}

async fn kept(page: &Guide, ask: &turns::Ask) -> Result<Kept, SessionError> {
	let Some(conversation) = find_conversation(page, ask).await? else {
		return Ok(Kept::Nothing);
	};
	let id = conversation.clone();
	let messages = page
		.session
		.request(move |client, token| {
			let id = id.clone();
			async move { client.agent_messages(&token, &id).await }
		})
		.await?;
	let asked = messages
		.iter()
		.rposition(|message| message.role == "user" && message.content.trim() == ask.message.trim());
	Ok(match asked {
		None => Kept::Nothing,
		Some(index) if messages[index + 1..].iter().any(|message| message.role == "assistant") => {
			Kept::Answered(conversation, messages)
		}
		Some(_) => Kept::Question(conversation),
	})
}

/// Follows a failure panel's step.
fn act(page: &Guide, step: Step) {
	match step {
		Step::Plans => page.nav.navigate(crate::routes::Plans::new(page.entity.clone())),
		Step::Provider(_) => open_provider(page),
		Step::NewConversation => {
			page.failure.try_set(None);
			new_conversation(page);
		}
		Step::Retry => retry(page),
		Step::Check => check(page, false),
		Step::AskAgain => {
			let Some(failed) = page.failure.try_get_untracked().flatten() else {
				return;
			};
			let conversation = failed.found.or(failed.ask.conversation);
			ask(page, failed.ask.message, conversation);
		}
	}
}

/// Tries a failed turn again without ever sending a question twice by
/// accident: a turn whose fate is unknown is checked first.
fn retry(page: &Guide) {
	let Some(failed) = page.failure.try_get_untracked().flatten() else {
		return;
	};
	if failed.checking {
		return;
	}
	if failed.failure.outcome_unknown() {
		check(page, true);
		return;
	}
	let maybe_stored = matches!(
		failed.failure,
		Failure::ProviderFailed | Failure::Incomplete | Failure::OwnProviderUnusable
	);
	if !maybe_stored || failed.ask.conversation.is_some() {
		ask(page, failed.ask.message, failed.ask.conversation);
		return;
	}
	// The turn may have started a conversation before it failed; ask in
	// that one rather than start a second.
	page.failure.try_update(|slot| {
		if let Some(failed) = slot {
			failed.checking = true;
		}
	});
	let page = page.clone();
	tasks::spawn(async move {
		let found = find_conversation(&page, &failed.ask).await;
		if !page.here() || !page.alive() {
			return;
		}
		match found {
			Ok(conversation) => ask(&page, failed.ask.message, conversation),
			Err(error) => {
				page.failure.try_set(Some(Failed {
					failure: Failure::from(&error),
					checking: false,
					..failed
				}));
			}
		}
	});
}

/// Looks for what the server kept of a lost turn. Shows the reply when it
/// is there; says the question arrived when only it is; and, when `resend`,
/// asks again only when nothing arrived.
fn check(page: &Guide, resend: bool) {
	let Some(failed) = page.failure.try_get_untracked().flatten() else {
		return;
	};
	if failed.checking {
		return;
	}
	page.failure.try_update(|slot| {
		if let Some(failed) = slot {
			failed.checking = true;
		}
	});
	let page = page.clone();
	tasks::spawn(async move {
		let result = kept(&page, &failed.ask).await;
		if !page.here() || !page.alive() || page.session.generation() != page.account {
			return;
		}
		match result {
			Ok(Kept::Answered(conversation, messages)) => {
				let context = page.view_context_untracked();
				let parsed: Vec<Arc<ParsedMessage>> = messages
					.into_iter()
					.filter(|message| message.conversation_id == conversation)
					.map(|message| Arc::new(ParsedMessage::from_agent_message(message, context.as_ref())))
					.collect();
				batch(|| {
					page.failure.try_set(None);
					page.turn.try_update(|t| t.selected = Some(conversation));
					page.messages.try_set(Arc::from(parsed));
				});
				load_conversations(&page);
				load_proposals(page.clone());
				load_usage(&page);
			}
			Ok(Kept::Question(conversation)) => {
				page.failure.try_set(Some(Failed {
					failure: Failure::StoredWithoutReply,
					found: Some(conversation),
					checking: false,
					..failed
				}));
				load_conversations(&page);
			}
			Ok(Kept::Nothing) if resend => ask(&page, failed.ask.message, failed.ask.conversation),
			Ok(Kept::Nothing) => {
				page.failure.try_update(|slot| {
					if let Some(failed) = slot {
						failed.checking = false;
					}
				});
			}
			Err(error) => {
				let failure = match Failure::from(&error) {
					// Still lost: keep saying what is known.
					Failure::Network | Failure::Unknown if failed.failure == Failure::StoredWithoutReply => {
						failed.failure
					}
					other => other,
				};
				page.failure.try_set(Some(Failed {
					failure,
					checking: false,
					..failed
				}));
			}
		}
	});
}

fn open_provider(page: &Guide) {
	page.provider.load(&page.session);
	page.provider_open.try_set(true);
}

/// Deletes the conversation waiting for a yes. Its suggestions stay.
fn delete(page: &Guide) {
	let Some(Deleting {
		confirm: Some((id, _)),
		busy: false,
		..
	}) = page.deleting.try_get_untracked()
	else {
		return;
	};
	page.deleting.try_update(|d| {
		d.busy = true;
		d.notice = None;
	});
	let page = page.clone();
	let generation = page.session.generation();
	tasks::spawn(async move {
		let asked = id.clone();
		let result = page
			.session
			.request_once(generation, move |client, token| async move {
				client.delete_agent_conversation(&token, &asked).await
			})
			.await;
		if !page.here() || !page.alive() || page.session.generation() != page.account {
			return;
		}
		let open_now = page
			.turn
			.try_with_untracked(|t| t.selected.as_deref() == Some(id.as_str()))
			.unwrap_or(false);
		batch(|| match result {
			Ok(()) => {
				page.deleting.try_set(Deleting {
					confirm: None,
					busy: false,
					notice: Some(En.guide_conversation_deleted()),
				});
				page.conversations.try_update(|items| {
					let kept: Vec<_> = items
						.iter()
						.filter(|item| item.id.as_deref() != Some(id.as_str()))
						.cloned()
						.collect();
					*items = Arc::from(kept);
				});
				if open_now {
					new_conversation(&page);
				}
			}
			Err(_) => {
				page.deleting.try_update(|d| {
					d.busy = false;
					d.notice = Some(En.guide_conversation_delete_error());
				});
			}
		});
	});
}

/// Copies a reply as text, with amounts hidden when they are.
fn copy_reply(page: &Guide, id: String, text: String) {
	let text = mask::amounts(&text);
	copy_text(&text);
	page.copied.try_set(Some(id));
}

#[cfg(test)]
thread_local! {
	/// What the last copy put on the clipboard, for tests.
	pub(crate) static COPIED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn copy_text(text: &str) {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	crate::components::intake::copy_text(text);
	#[cfg(test)]
	COPIED.with_borrow_mut(|copied| *copied = Some(text.to_owned()));
	#[cfg(not(any(test, all(target_arch = "wasm32", feature = "web"))))]
	let _ = text;
}

/// Whether this host can copy, which only the web gives the app so far.
const CAN_COPY: bool = cfg!(any(test, all(target_arch = "wasm32", feature = "web")));

/// Forgets the device conversation: privacy mode keeps it only while it is
/// open.
fn forget_device_conversation(page: &Guide) {
	page.private.try_update(|slot| {
		if let Some(private) = slot {
			private.history.clear();
		}
	});
}

/// Asks the sealed guide on this device. Nothing about the question reaches
/// OpenBudget except the tools the guide runs, so a failed question is
/// simply handed back to ask again.
fn transmit_private(page: Guide, message: String) {
	let Some(continuing_device) = page
		.turn
		.try_with_untracked(|t| t.selected.as_deref() == Some(DEVICE))
	else {
		return;
	};
	let Some((status, existing_guide, mut history)) = page
		.private
		.try_with_untracked(|slot| {
			slot.as_ref().map(|private| {
				let history = if continuing_device {
					private.history.clone()
				} else {
					Vec::new()
				};
				(private.status.clone(), private.guide.clone(), history)
			})
		})
		.flatten()
	else {
		return;
	};
	let Some(generation) = batch(|| {
		let next = page.turn.try_update(|t| {
			t.generation += 1;
			t.busy = true;
			t.pending = Some(message.clone());
			if !continuing_device {
				t.selected = Some(DEVICE.into());
			}
			t.generation
		});
		page.status.try_set(String::new());
		page.follow.request();
		if !continuing_device {
			page.messages.try_set(empty_arc_slice());
			forget_device_conversation(&page);
		}
		next
	}) else {
		return;
	};
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let guide = match existing_guide {
			Some(guide) => Ok(guide),
			None => {
				let id = page.entity.clone();
				session
					.request(move |client, token| {
						let id = id.clone();
						async move { client.private_guide(&token, &id).await }
					})
					.await
					.map(Arc::new)
			}
		};
		let result = match &guide {
			Ok(guide) => private_ai::ask(
				&session,
				&page.entity,
				&status,
				guide.as_ref(),
				&mut history,
				&message,
			)
			.await
			.map_err(|problem| problem.message()),
			Err(error) if offline(error) => Err(OFFLINE.to_owned()),
			Err(_) => {
				Err("Could not start the private guide. Check privacy mode in More.".to_owned())
			}
		};
		if session.generation() != account_generation || !page.current(generation) {
			return;
		}
		match result {
			Ok(reply) => {
				let proposed = reply.proposed;
				let context = page.view_context_untracked();
				let number = page
					.private
					.try_update(|slot| {
						let private = slot.as_mut()?;
						private.guide = guide.ok();
						private.history = history;
						private.count += 2;
						Some(private.count)
					})
					.flatten();
				let appended = number.map(|number| {
					(
						Arc::new(ParsedMessage::user(
							format!("{DEVICE}-{}", number - 1),
							DEVICE.into(),
							message,
						)),
						Arc::new(ParsedMessage::private_assistant(
							format!("{DEVICE}-{number}"),
							reply,
							context.as_ref(),
						)),
					)
				});
				batch(|| {
					page.turn.try_update(|t| {
						t.busy = false;
						t.pending = None;
					});
					if let Some((user_message, assistant_message)) = appended {
						page.messages.try_update(|existing| {
							let mut next = Vec::with_capacity(existing.len() + 2);
							next.extend(existing.iter().cloned());
							next.push(user_message);
							next.push(assistant_message);
							*existing = Arc::from(next);
						});
						page.follow.request();
					}
				});
				if proposed {
					load_proposals(page);
				}
			}
			Err(problem) => {
				// Nothing was kept anywhere, so the words go back to ask again.
				batch(|| {
					page.draft.try_set(message);
					page.draft_version.try_update(|v| *v += 1);
					page.turn.try_update(|t| {
						t.busy = false;
						t.pending = None;
					});
					page.status.try_set(problem);
					if let Ok(guide) = guide {
						page.private.try_update(|slot| {
							if let Some(private) = slot {
								private.guide = Some(guide);
							}
						});
					}
				});
			}
		}
	});
}

/// Reads the suggestions waiting for a yes, and the budget months their
/// moves touch, so each card can say what changes.
fn load_proposals(page: Guide) {
	read_proposals_into(page, false);
}

/// Reads the suggestions again because the budget changed elsewhere. A read
/// that fails keeps the cards on screen and says nothing.
fn refresh_proposals(page: Guide) {
	read_proposals_into(page, true);
}

fn read_proposals_into(page: Guide, quiet: bool) {
	let Some(generation) = page.proposals.try_update(|p| {
		p.generation += 1;
		p.generation
	}) else {
		return;
	};
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let (listed, months) = read_proposals(&session, &page.entity).await;
		let ours = page
			.proposals
			.try_with_untracked(|p| p.generation == generation)
			.unwrap_or(false);
		if session.generation() != account_generation || !ours || !page.here() {
			return;
		}
		if quiet && listed.is_err() {
			return;
		}
		store_proposals(&page, listed, months);
	});
}

type ParsedProposals = Result<Vec<Arc<ParsedProposal>>, SessionError>;

/// The suggestions waiting for a yes, with their payloads decoded once and
/// the budget months their moves touch fetched concurrently.
async fn read_proposals(
	session: &session::Session,
	entity: &str,
) -> (ParsedProposals, BTreeMap<i32, BudgetMonth>) {
	let id = entity.to_owned();
	let listed = session
		.request(move |client, token| {
			let id = id.clone();
			async move { client.list_agent_proposals(&token, &id, true).await }
		})
		.await;
	let parsed = listed.map(|items| {
		items
			.into_iter()
			.filter(|item| item.entity_id == entity && item.status == AgentProposalStatus::Pending)
			.map(|item| {
				let payload = item.payload().ok();
				Arc::new(ParsedProposal {
					id: item.id,
					summary: item.summary,
					payload,
				})
			})
			.collect::<Vec<_>>()
	});
	let mut months = BTreeMap::new();
	if let Ok(items) = &parsed {
		let wanted: BTreeSet<i32> = items
			.iter()
			.filter_map(|item| {
				match &item.payload {
					Some(AgentProposalPayload::MoveMoney(change)) => Some(change.month),
					_ => None,
				}
			})
			.collect();
		let reads = wanted.into_iter().map(|month| {
			let id = entity.to_owned();
			async move {
				let read = session
					.request(move |client, token| {
						let id = id.clone();
						async move { client.budget_month(&token, &id, month).await }
					})
					.await;
				(month, read)
			}
		});
		for (month, read) in futures::future::join_all(reads).await {
			if let Ok(read) = read
				&& read.entity_id == entity
				&& read.month == month
			{
				months.insert(month, read);
			}
		}
	}
	(parsed, months)
}

fn store_proposals(page: &Guide, listed: ParsedProposals, months: BTreeMap<i32, BudgetMonth>) {
	page.proposals.try_update(|p| {
		match listed {
			Ok(items) => {
				p.items = Arc::from(items);
				p.months = Arc::new(months);
				p.problem = None;
			}
			Err(error) => {
				p.problem = Some(if offline(&error) {
					"Could not reach OpenBudget to read suggested changes.".into()
				} else {
					"Could not load suggested changes.".into()
				});
			}
		}
	});
}

/// What a suggested move does to the two categories it touches, read from
/// the month the server sent. `None` when either is missing.
fn move_rows(
	change: &openbudget_api::ProposalMoveMoney,
	month: Option<&BudgetMonth>,
) -> Option<[(String, i64, i64); 2]> {
	let month = month?;
	let find = |id: &str| {
		month
			.envelopes
			.iter()
			.find(|row| row.envelope.id.as_deref() == Some(id))
	};
	let from = find(&change.from_envelope_id)?;
	let to = find(&change.to_envelope_id)?;
	Some([
		(
			from.envelope.name.clone(),
			from.available_minor,
			from.available_minor.saturating_sub(change.amount_minor),
		),
		(
			to.envelope.name.clone(),
			to.available_minor,
			to.available_minor.saturating_add(change.amount_minor),
		),
	])
}

fn envelope_name(months: &BTreeMap<i32, BudgetMonth>, id: &str) -> Option<String> {
	months
		.values()
		.flat_map(|month| month.envelopes.iter())
		.find(|row| row.envelope.id.as_deref() == Some(id))
		.map(|row| row.envelope.name.clone())
}

fn month_words(month: i32) -> String {
	chrono::NaiveDate::from_ymd_opt(month / 100, u32::try_from(month % 100).unwrap_or(0), 1)
		.map(|date| date.format("%B %Y").to_string())
		.unwrap_or_else(|| month.to_string())
}

fn apply(page: Guide, proposal: Arc<ParsedProposal>) {
	let Some(id) = proposal.id.clone() else {
		return;
	};
	if page
		.proposal_action
		.try_with_untracked(|a| a.acting.is_some())
		.unwrap_or(true)
	{
		return;
	}
	let currency = page
		.entity_meta
		.try_with_untracked(|meta| meta.as_ref().map(|meta| meta.currency.clone()))
		.flatten()
		.unwrap_or_default();
	let undo = match &proposal.payload {
		Some(AgentProposalPayload::MoveMoney(change)) => {
			let (from_name, to_name) = page
				.proposals
				.try_with_untracked(|p| {
					(
						envelope_name(&p.months, &change.from_envelope_id),
						envelope_name(&p.months, &change.to_envelope_id),
					)
				})
				.unwrap_or((None, None));
			let from_name = from_name.unwrap_or_else(|| "the first category".into());
			let to_name = to_name.unwrap_or_else(|| "the second category".into());
			Some((
				Undo {
					month: change.month,
					from: change.from_envelope_id.clone(),
					to: change.to_envelope_id.clone(),
					amount_minor: change.amount_minor,
					from_name: from_name.clone(),
				},
				format!(
					"Moved {} from {from_name} to {to_name} in {}.",
					openbudget_money::format_minor_for_code(change.amount_minor, &currency),
					month_words(change.month)
				),
			))
		}
		_ => None,
	};
	page.proposal_action.try_update(|a| {
		a.acting = Some(id.clone());
		a.notice = "Applying the change…".into();
	});
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let asked = id.clone();
		let result = session
			.request(move |client, token| {
				let id = asked.clone();
				async move { client.apply_agent_proposal(&token, &id).await }
			})
			.await;
		if session.generation() != account_generation || !page.here() {
			return;
		}
		batch(|| {
			match result {
				Ok(resolved)
					if resolved.id.as_deref() == Some(id.as_str())
						&& resolved.status == AgentProposalStatus::Applied =>
				{
					page.proposals.try_update(|p| {
						let remaining: Vec<_> = p
							.items
							.iter()
							.filter(|item| item.id.as_deref() != Some(id.as_str()))
							.cloned()
							.collect();
						p.items = Arc::from(remaining);
					});
					page.proposal_action.try_update(|a| {
						a.acting = None;
						match undo {
							Some((undo, words)) => {
								a.undo = Some(undo);
								a.notice = words;
							}
							None => {
								a.undo = None;
								a.notice = format!("Applied: {}", proposal.summary);
							}
						}
					});
				}
				Err(SessionError::Request(Error::Server { status, .. })) if status < 500 => {
					page.proposal_action.try_update(|a| {
						a.acting = None;
						a.notice = "This change could not be applied, so nothing changed.".into();
					});
				}
				_ => {
					page.proposal_action.try_update(|a| {
						a.acting = None;
						a.notice = "Could not confirm whether the change was applied. Check Plan before trying again.".into();
					});
				}
			}
		});
		load_proposals(page);
	});
}

fn dismiss(page: Guide, proposal: Arc<ParsedProposal>) {
	let Some(id) = proposal.id.clone() else {
		return;
	};
	if page
		.proposal_action
		.try_with_untracked(|a| a.acting.is_some())
		.unwrap_or(true)
	{
		return;
	}
	page.proposal_action.try_update(|a| {
		a.acting = Some(id.clone());
		a.notice = "Dismissing…".into();
	});
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let asked = id.clone();
		let result = session
			.request(move |client, token| {
				let id = asked.clone();
				async move { client.dismiss_agent_proposal(&token, &id).await }
			})
			.await;
		if session.generation() != account_generation || !page.here() {
			return;
		}
		batch(|| {
			match result {
				Ok(resolved) if resolved.id.as_deref() == Some(id.as_str()) => {
					page.proposals.try_update(|p| {
						let remaining: Vec<_> = p
							.items
							.iter()
							.filter(|item| item.id.as_deref() != Some(id.as_str()))
							.cloned()
							.collect();
						p.items = Arc::from(remaining);
					});
					page.proposal_action.try_update(|a| {
						a.acting = None;
						a.notice = format!(
							"Not now: {}. Nothing was changed.",
							proposal.summary.trim_end_matches('.')
						);
					});
				}
				_ => {
					page.proposal_action.try_update(|a| {
						a.acting = None;
						a.notice = "Could not dismiss this suggestion. Try again.".into();
					});
				}
			}
		});
		load_proposals(page);
	});
}

/// Moves an applied suggestion's money back, as a move of its own.
fn undo(page: Guide) {
	let Some((Some(undo), false)) = page
		.proposal_action
		.try_with_untracked(|a| (a.undo.clone(), a.undoing))
	else {
		return;
	};
	let currency = page
		.entity_meta
		.try_with_untracked(|meta| meta.as_ref().map(|meta| meta.currency.clone()))
		.flatten()
		.unwrap_or_default();
	page.proposal_action.try_update(|a| a.undoing = true);
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let entity = page.entity.clone();
		let back = undo.clone();
		let result = session
			.request(move |client, token| {
				let (entity, back) = (entity.clone(), back.clone());
				async move {
					client
						.move_money(
							&token,
							&entity,
							back.month,
							Some(&back.to),
							Some(&back.from),
							back.amount_minor,
						)
						.await
				}
			})
			.await;
		if session.generation() != account_generation || !page.here() {
			return;
		}
		page.proposal_action.try_update(|a| {
			a.undoing = false;
			match result {
				Ok(month) if month.entity_id == page.entity && month.month == undo.month => {
					a.undo = None;
					a.notice = format!(
						"Undone. {} is back in {}.",
						openbudget_money::format_minor_for_code(undo.amount_minor, &currency),
						undo.from_name
					);
				}
				_ => a.notice = "Could not undo the move. Check Plan before trying again.".into(),
			}
		});
		load_proposals(page);
	});
}

/// The person's own message.
fn you(content: &str) -> Element {
	View()
		.test_id("guide-message-you")
		.class("max-w-[85%] gap-1 self-end items-end")
		.child(
			Text(En.guide_you())
				.class("text-[0.8125rem] font-semibold")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(
			View()
				.class("rounded-2xl px-4 py-2.5")
				.class(crate::theme::BG_SELECT)
				.child(Text(mask::amounts(content)).class("text-base")),
		)
}

/// The tools the guide ran for a reply, as quiet chips.
fn tool_chips(tools: &[&'static str]) -> Element {
	let mut row = View()
		.role(Role::List)
		.aria_label(En.guide_tools_label())
		.test_id("guide-tools")
		.class("w-full flex-row flex-wrap gap-1.5");
	for tool in tools {
		row = row.child(
			// The room around the words is a box's: a phone draws a label's
			// words against its own edge.
			View()
				.role(Role::ListItem)
				.class("rounded-lg px-2.5 py-0.5")
				.class(crate::theme::BG_MIST)
				.child(
					Text(*tool)
						.class("text-[0.8125rem]")
						.class(crate::theme::TEXT_INK_2),
				),
		);
	}
	row
}

/// A reply's words, each citation written in place as its number.
fn reply_text(cited: Option<&cited::Cited>, content: &str) -> Element {
	let text = cited
		.filter(|cited| !cited.sources.is_empty())
		.map_or_else(|| content.to_owned(), cited::Cited::plain);
	prose::view(&mask::amounts(&text))
}

fn parsed_message_view(
	page: &Guide,
	message: &ParsedMessage,
	country: &str,
	ask: &assistant_view::Ask,
	copied: Option<&str>,
	newest: bool,
) -> Element {
	let reply_key = message.id.as_deref().map(|id| {
		format!(
			"{}:{}:{}:{}",
			page.account, page.entity, message.conversation_id, id
		)
	});
	if !message.assistant {
		return you(&message.content);
	}
	let mut card = View()
		.role(Role::Article)
		.aria_label(En.guide_name())
		.test_id("guide-message")
		.class("w-full gap-2")
		.child(
			Text(En.guide_name())
				.class("text-[0.8125rem] font-semibold")
				.class(crate::theme::TEXT_INK_2),
		);
	if !message.tools.is_empty() {
		card = card.child(tool_chips(&message.tools));
	}
	card = card.child(reply_text(message.cited.as_ref(), &message.content));
	if let Some(key) = &reply_key {
		for (index, view) in &message.views {
			card = card.child(assistant_view::render_in(
				view,
				&format!("{key}:{index}"),
				ask,
				newest,
			));
		}
	}
	if let Some(cited) = message.cited.as_ref().filter(|cited| !cited.sources.is_empty()) {
		let all: Arc<[cited::Numbered]> = Arc::from(cited.sources.clone());
		let numbers = cited.numbers();
		let open = page.sources;
		card = card.child(sources::controls(&numbers, cited.source_count(), move |focus| {
			open.set(Some(sources::Open {
				sources: Arc::clone(&all),
				focus,
			}));
		}));
	}
	if message.touches_tax_or_investment {
		card = card.child(
			Text(words::disclaimer(country))
				.test_id("guide-disclosure")
				.class("w-full text-sm")
				.class(crate::theme::TEXT_INK_2),
		);
	}
	if CAN_COPY && let Some(id) = message.id.clone() {
		let text = message
			.cited
			.as_ref()
			.map_or_else(|| message.content.clone(), cited::Cited::plain);
		let done = copied == Some(id.as_str());
		let copy_page = page.clone();
		card = card.child(
			View()
				.class("w-full flex-row flex-wrap items-center gap-x-3")
				.child(
					calm::action(En.guide_copy_reply())
						.on_press(move || copy_reply(&copy_page, id.clone(), text.clone())),
				)
				.children(done.then(|| {
					Status(if mask::hidden() {
						En.guide_copied_hidden()
					} else {
						En.guide_copied()
					})
					.class("text-sm")
				})),
		);
	}
	card
}

#[cfg(test)]
fn message_view(
	message: AgentMessage,
	context: &ViewContext,
	country: &str,
	_session_generation: u64,
	ask: &assistant_view::Ask,
) -> Element {
	let parsed = ParsedMessage::from_agent_message(message, Some(context));
	let mut card = View().class("w-full gap-2").child(reply_text(parsed.cited.as_ref(), &parsed.content));
	for (index, view) in &parsed.views {
		card = card.child(assistant_view::render_ref(view, &format!("test:{index}"), ask));
	}
	if parsed.touches_tax_or_investment {
		card = card.child(Text(words::disclaimer(country)));
	}
	card
}

/// One row of a suggestion's Now → After table, read as one phrase.
fn change_row(name: &str, now: &str, after: &str) -> Element {
	let (name, now, after) = (&mask::amounts(name), &mask::amounts(now), &mask::amounts(after));
	calm::spoken(
		View()
			.role(Role::Row)
			.class("relative min-h-9 min-[900px]:min-h-11 w-full flex-row flex-wrap items-center gap-x-3 gap-y-0.5 py-1.5 min-[900px]:py-2")
			.child(calm::row_rule(Rule::Light))
			.child(Text(name.to_owned()).class("min-w-0 flex-1 basis-[7rem] text-sm font-semibold"))
			.child(
				View()
					.class("shrink-0 flex-row items-center gap-2")
					.child(
						Text(now.to_owned())
							.class(FIGURES)
							.class("w-20 text-end text-sm")
							.class(crate::theme::TEXT_INK_2),
					)
					.child(Icon::ArrowRight.draw("size-4 shrink-0", INK_2))
					.child(
						Text(after.to_owned())
							.class(FIGURES)
							.class("w-20 text-end text-sm"),
					),
			)
			.role(Role::Group),
		format!("{name}: now {now}, after {after}"),
	)
}

/// A suggested change, set out before it can happen: what it is, what
/// moves from what to what, and an explicit Apply or Not now. Nothing is
/// sent until one of them is pressed.
fn proposal_card(
	page: &Guide,
	proposal: &Arc<ParsedProposal>,
	months: &BTreeMap<i32, BudgetMonth>,
	currency: &str,
	acting: Option<&str>,
) -> Element {
	let money = |minor| openbudget_money::format_minor_for_code(minor, currency);
	let mut rows = View()
		.role(Role::Table)
		.aria_label("Now and after")
		.class("w-full");
	let mut apply_label = "Apply change".to_owned();
	let mut reason = None;
	let mut caption = None;
	match &proposal.payload {
		Some(AgentProposalPayload::MoveMoney(change)) => {
			apply_label = format!("Move {}", money(change.amount_minor));
			reason = change.reason.clone();
			caption = Some(format!("Available in {}", month_words(change.month)));
			match move_rows(change, months.get(&change.month)) {
				Some(changes) => {
					for (name, now, after) in changes {
						rows = rows.child(change_row(&name, &money(now), &money(after)));
					}
				}
				None => {
					rows = rows.child(
						Text(
							"Could not read the categories’ amounts for this month, so Now and After are not shown.",
						)
						.class("w-full text-sm")
						.class(crate::theme::TEXT_INK_2),
					);
				}
			}
		}
		Some(AgentProposalPayload::SetEnvelopeTaxCategory(change)) => {
			reason = change.reason.clone();
			let found = months
				.values()
				.flat_map(|month| month.envelopes.iter())
				.find(|row| row.envelope.id.as_deref() == Some(change.envelope_id.as_str()));
			let name = found.map_or_else(|| "Category".to_owned(), |row| row.envelope.name.clone());
			let now = found
				.map(|row| {
					row.envelope
						.tax_category_code
						.clone()
						.unwrap_or_else(|| "None".into())
				})
				.unwrap_or_else(|| "Not read here".into());
			rows = rows.child(change_row(
				&format!("{name} · tax category"),
				&now,
				&change.code,
			));
		}
		Some(AgentProposalPayload::SetGoal(change)) => {
			apply_label = "Set this goal".to_owned();
			let title = change.title.clone().unwrap_or_else(|| "A new goal".to_owned());
			let when = change
				.months
				.map(|months| format!("in {months} months"))
				.unwrap_or_else(|| "by its usual date".to_owned());
			rows = rows.child(change_row(
				&title,
				"Not set yet",
				&format!("Its own envelope under Goals, {when}"),
			));
		}
		Some(AgentProposalPayload::RememberPreference(change)) => {
			apply_label = "Remember this".to_owned();
			rows = rows.child(change_row(
				&format!("{} · {} of 5", change.topic.label(), change.importance),
				"Not kept yet",
				&change.statement,
			));
		}
		Some(AgentProposalPayload::SetTransactionTaxCategory(change)) => {
			reason = change.reason.clone();
			let after = match change.business_use_percent {
				Some(percent) => format!("{} · {percent}% business", change.code),
				None => change.code.clone(),
			};
			rows = rows.child(change_row(
				"Transaction · tax category",
				"Not read here",
				&after,
			));
		}
		Some(AgentProposalPayload::SetSpendingCutTarget(change)) => {
			apply_label = "Set spending-cut target".to_owned();
			reason = change.note.clone();
			let window = change
				.baseline_window_days
				.map(|days| format!(" · {days}-day baseline"))
				.unwrap_or_default();
			let reset = if change.reset_baseline == Some(true) {
				" (reset baseline)"
			} else {
				""
			};
			rows = rows.child(change_row(
				"Monthly spending-cut target",
				"Current baseline",
				&format!("{}/month{window}{reset}", money(change.monthly_target_minor)),
			));
		}
		None => {
			rows = rows.child(
				Text(
					"This suggestion could not be read, so it cannot be applied here. Not now removes it.",
				)
				.class("w-full text-sm"),
			);
		}
	}
	let readable = proposal.payload.is_some();
	let apply_page = page.clone();
	let apply_proposal = Arc::clone(proposal);
	let dismiss_page = page.clone();
	let dismiss_proposal = Arc::clone(proposal);
	let waiting = acting.map(|current| {
		if Some(current) == proposal.id.as_deref() {
			"Working on this change…"
		} else {
			"Another change is being applied."
		}
	});
	View()
		.role(Role::Article)
		.aria_label(format!("Suggested change: {}", mask::amounts(&proposal.summary)))
		.test_id("guide-proposal")
		.class("w-full gap-2 min-[900px]:gap-3 rounded-lg border-2 px-3.5 py-2.5 min-[900px]:px-4 min-[900px]:py-3.5")
		.class(tone_class("border", crate::theme::GRAPE.pen))
		.class(crate::theme::BG_MIST)
		.child(
			Text("SUGGESTED · NEEDS YOUR YES")
				.class("text-[0.8125rem] font-bold tracking-wider")
				.class(tone_class("text", crate::theme::GRAPE.pen)),
		)
		.child(Text(mask::amounts(&proposal.summary)).class("w-full text-base font-semibold"))
		.children(caption.map(|caption| {
			Text(caption)
				.class("text-[0.8125rem]")
				.class(crate::theme::TEXT_INK_2)
		}))
		.child(rows)
		.children(reason.map(|reason| {
			Text(mask::amounts(&reason))
				.class("w-full text-sm")
				.class(crate::theme::TEXT_INK_2)
		}))
		.child(
			View()
				.class("w-full flex-row flex-wrap items-center gap-x-3 gap-y-2 pt-0.5")
				.children(readable.then(|| {
					View()
						.class("shrink-0")
						.child(
							SketchButton(mask::amounts(&apply_label))
								.class("w-auto px-4 py-2")
								.unavailable(waiting)
								.on_press(move || apply(apply_page.clone(), Arc::clone(&apply_proposal))),
						)
				}))
				.child(
					calm::action("Not now")
						.aria_label(format!("Not now: {}", mask::amounts(&proposal.summary)))
						.unavailable(waiting)
						.on_press(move || {
							dismiss(dismiss_page.clone(), Arc::clone(&dismiss_proposal))
						}),
				),
		)
}

/// The suggestions waiting for a yes, the last thing done to one, and its
/// Undo.
fn proposals(page: &Guide, beside: bool) -> Element {
	let data = page.proposals.get();
	let action = page.proposal_action.get();
	let currency = page
		.entity_meta
		.with(|meta| meta.as_ref().map(|meta| meta.currency.clone()))
		.unwrap_or_default();
	let undo_page = page.clone();
	let mut view = View()
		.test_id("guide-proposals")
		.class("w-full gap-3")
		.child(
			Status(mask::amounts(&action.notice))
				.class("w-full text-sm")
				.class(if action.notice.is_empty() {
					"hidden"
				} else {
					""
				}),
		)
		.children(action.undo.is_some().then(|| {
			calm::action("Undo the move")
				.unavailable(action.undoing.then_some("Moving the money back…"))
				.on_press(move || undo(undo_page.clone()))
		}));
	if beside {
		view = view.child(
			// The count shows only when something waits: "(0)" is a figure
			// to read that says nothing.
			Heading(
				2,
				match data.items.len() {
					0 => "Changes to approve".to_owned(),
					count => format!("Changes to approve ({count})"),
				},
			)
			.class(DISPLAY)
			.class("text-lg"),
		);
		if data.items.is_empty() && data.problem.is_none() {
			view = view.child(
				Text("Nothing is waiting. When the guide suggests a change, it appears here and nothing happens until you apply it.")
					.class("w-full text-sm")
					.class(crate::theme::TEXT_INK_2),
			);
		}
	}
	if let Some(problem) = &data.problem {
		let again = page.clone();
		view = view.child(
			View()
				.class("w-full flex-row flex-wrap items-center gap-x-3")
				.child(Alert(problem.clone()).class("min-w-0 shrink text-sm"))
				.child(calm::action("Try again").on_press(move || load_proposals(again.clone()))),
		);
	}
	for proposal in data.items.iter() {
		view = view.child(proposal_card(
			page,
			proposal,
			&data.months,
			&currency,
			action.acting.as_deref(),
		));
	}
	view
}

/// Where the guide stops: said once, beside the suggestions.
fn limits() -> Element {
	View()
		.class("w-full gap-2")
		.child(
			Heading(2, "What it can’t do")
				.class(DISPLAY)
				.class("text-lg"),
		)
		.children(
			[
				"Move money or edit anything without you pressing a button.",
				"See your bank logins. It only reads what’s in OpenBudget.",
			]
			.map(|line| {
				// A cross, so the list never reads as things it can do.
				View()
					.class("w-full flex-row items-start gap-2")
					.child(
						View()
							.aria_hidden(true)
							.class("pt-0.5")
							.child(Icon::Close.draw("size-4", crate::theme::CORAL.pen)),
					)
					.child(Text(line).class("min-w-0 flex-1 text-sm"))
			}),
		)
}


fn conversation_list(page: &Guide) -> Element {
	let conversations = page.conversations.get();
	let has_currency = page.entity_meta.with(Option::is_some);
	let (selected, busy, asking_in) = page.turn.with(|t| {
		(
			t.selected.clone(),
			t.busy,
			// The conversation a running turn is in cannot go while it runs.
			t.asking.then(|| t.selected.clone()).flatten(),
		)
	});
	let notice = page.deleting.with(|d| d.notice);
	let mut list = View()
		.role(Role::List)
		.aria_label("Conversations")
		.test_id("guide-conversations")
		.class("w-full gap-1");
	if let Some(notice) = notice {
		list = list.child(Status(notice.to_owned()).class("w-full px-3 text-sm"));
	}
	if conversations.is_empty() && has_currency {
		list = list.child(
			Text("No conversations yet. Ask a question to start one.")
				.class("w-full px-3 text-sm")
				.class(crate::theme::TEXT_INK_2),
		);
	}
	for conversation in conversations.iter() {
		let Some(id) = conversation.id.clone() else {
			continue;
		};
		let chosen = selected.as_deref() == Some(id.as_str());
		let title = mask::amounts(&conversation.title);
		let open_page = page.clone();
		let delete_page = page.clone();
		let open_id = id.clone();
		let confirm = (id.clone(), title.clone());
		let running = asking_in.as_deref() == Some(id.as_str());
		list = list.child(
			View()
				.role(Role::ListItem)
				.class("w-full flex-row items-center gap-1 rounded-lg")
				.class(tone_class("bg", if chosen { SELECT } else { PAPER }))
				.child(
					Pressable(title.clone())
						.role(Role::Button)
						.aria_pressed(chosen)
						.unavailable(busy.then_some("Wait for the current request to finish."))
						.class("min-h-11 min-w-0 flex-1 justify-center rounded-lg px-3 py-2")
						.class(tone_class("hover:bg", if chosen { SELECT } else { MIST }))
						.on_press(move || {
							open_page.failure.set(None);
							open(open_page.clone(), open_id.clone());
						})
						.child(Text(title.clone()).class("w-full text-sm")),
				)
				.child(
					ledger_layout::icon_button(&En.guide_conversation_delete(&title), Icon::Close)
						.unavailable(running.then_some(En.guide_conversation_delete_busy()))
						.on_press(move || {
							delete_page.deleting.update(|d| {
								d.confirm = Some(confirm.clone());
								d.notice = None;
							});
						}),
				),
		);
	}
	list
}

/// The yes a deletion waits for.
fn delete_sheet(page: &Guide) -> Element {
	let deleting = page.deleting.get();
	let Some((_, title)) = deleting.confirm else {
		return View();
	};
	let keep_page = page.clone();
	let close_page = page.clone();
	let delete_page = page.clone();
	let body = View()
		.test_id("guide-delete")
		.class("w-full gap-3")
		.child(calm::sheet_title(En.guide_conversation_delete_title()))
		.child(Text(En.guide_conversation_delete_message(&title)).class("w-full text-base"))
		.children(deleting.notice.map(|notice| crate::components::entry_form::error_text(notice.to_owned())))
		.child(
			View()
				.class("w-full flex-row flex-wrap items-center gap-3")
				.child(
					SketchPrimary(if deleting.busy {
						En.guide_conversation_deleting()
					} else {
						En.guide_conversation_delete_confirm()
					})
					.class("w-auto px-4")
					.enabled(!deleting.busy)
					.on_press(move || delete(&delete_page)),
				)
				.child(calm::action(En.guide_conversation_keep()).on_press(move || {
					keep_page.deleting.update(|d| d.confirm = None);
				})),
		);
	ledger_layout::sheet(
		En.guide_conversation_delete_title(),
		"guide-delete-sheet",
		ledger_layout::Form::Dialog,
		ledger_layout::Parts::new(ledger_layout::pane(body)),
		move || close_page.deleting.update(|d| d.confirm = None),
	)
}

fn new_conversation(page: &Guide) {
	batch(|| {
		page.draft.try_set(String::new());
		page.draft_version.try_update(|v| *v += 1);
		let asking = page
			.turn
			.try_update(|t| {
				if !t.asking {
					t.selected = None;
					t.pending = None;
				}
				t.generation += 1;
				t.busy = false;
				t.asking
			})
			.unwrap_or(false);
		if asking {
			return;
		}
		forget_device_conversation(page);
		page.listing.try_set(false);
		page.messages.try_set(empty_arc_slice());
		page.sources.try_set(None);
		page.failure.try_set(None);
		page.status.try_set(String::new());
	});
}

/// What the guide is doing while a reply is on its way, said plainly: it
/// arrives whole, so there is no partial reply to show.
fn answering() -> Element {
	View()
		.test_id("guide-answering")
		.class("w-full gap-1")
		.child(
			View()
				.class("flex-row items-center gap-2")
				.child(crate::components::nest::Reaction::Focus.show("size-12"))
				.child(calm::status(En.guide_answering()).class("min-w-0 shrink")),
		)
		.child(
			Text(En.guide_answering_away())
				.class("w-full text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
}

/// The conversation open now, or the questions to start one. A chosen
/// question moves focus to the message box only when `focus` is given: on a
/// phone that would raise the keyboard over the box it has just filled and
/// the guidance line under it, so there the question stays in view beside
/// Send instead.
fn stream(
	page: &Guide,
	focus: Option<FocusRequest>,
	inline: bool,
) -> Element {
	let meta = page.entity_meta.get();
	let (selected, pending, asking) = page.turn.with(|t| (t.selected.clone(), t.pending.clone(), t.asking));
	let messages = page.messages.get();
	let failed = page.failure.get();
	let copied = page.copied.get();
	let own = page.usage.with(Usage::own);
	let has_proposals = if inline {
		page.proposals.with(|p| !p.items.is_empty())
	} else {
		false
	};
	let empty_start = selected.is_none() && pending.is_none() && failed.is_none() && meta.is_some();
	let mut view = View()
		.test_id("guide-stream")
		.class("w-full gap-3.5 min-[900px]:gap-6")
		.class(if empty_start && !inline && messages.is_empty() {
			"min-[900px]:pt-20"
		} else {
			""
		});
	if empty_start {
		let mut questions = View()
			.role(Role::Group)
			.aria_label("Suggested questions")
			.class("w-full flex-row flex-wrap gap-2");
		// Each starting question on a chip of its own colour, so the empty
		// conversation feels like an invitation rather than a form.
		for (index, question) in SUGGESTED.into_iter().enumerate() {
			let page = page.clone();
			let hue = [crate::theme::SKY, crate::theme::PINK, crate::theme::MINT, crate::theme::SUN]
				[index % 4];
			questions = questions.child(
				Pressable(question)
					.aria_description("Puts this question in the message box")
					.class("min-h-11 justify-center rounded-lg border px-3.5 py-2")
					.class(tone_class("bg", hue.wash))
					.class(tone_class("border", hue.pen))
					.class(crate::theme::HOVER_BG_SELECT)
					.on_press(move || {
						batch(|| {
							page.draft.set(question.to_owned());
							page.draft_version.update(|v| *v += 1);
							page.status.update(|status| {
								if status == "Type a question first." {
									status.clear();
								}
							});
						});
						if let Some(focus) = focus {
							focus.request();
						}
					})
					.child(
						Text(question)
							.class("text-sm font-semibold")
							.class(crate::theme::TEXT_INK),
					),
			);
		}
		view = view.child(
			View()
				.class("w-full flex-row items-start gap-3")
				.child(crate::components::nest::Reaction::Hello.show("size-14 min-[900px]:size-16"))
				.child(
					View().class("min-w-0 flex-1").child(crate::components::sketch::sticker(
						crate::theme::SKY,
						95,
						View().class("gap-1 px-3.5 py-2.5 min-[900px]:px-4 min-[900px]:py-3").child(
							Text("Hi, I'm your Money Guide. Ask about your money, pick a question below, or come back to an earlier conversation.")
								.class("text-sm min-[900px]:text-base")
								.class(crate::theme::LARGE_LEADING),
						),
					)),
				),
		);
		if inline && has_proposals {
			let inline_page = page.clone();
			view = view.child(Show(|| true, move || proposals(&inline_page, false)).class("w-full"));
		}
		view = view.child(questions);
	}
	if let Some(meta) = meta.as_deref() {
		let answer_page = page.clone();
		let ask = assistant_view::Ask::new(move |text| answer(answer_page.clone(), text))
			.with_desk(page.desk.clone());
		let newest = messages
			.iter()
			.rposition(|message| message.views.iter().any(|(_, view)| view.is_widget()));
		let asked = messages.iter().rposition(|message| !message.assistant);
		for (index, message) in messages.iter().enumerate() {
			let said = parsed_message_view(
				page,
				message,
				&meta.country,
				&ask,
				copied.as_deref(),
				newest == Some(index),
			);
			view = view.child(if asked == Some(index) {
				said.reveal_on(page.follow, ScrollAlign::Start)
			} else {
				said
			});
		}
	}
	if let Some(pending) = pending {
		// A conversation read while the turn runs may already hold the
		// question; it is said once.
		let shown = messages
			.last()
			.is_some_and(|last| !last.assistant && last.content.trim() == pending.trim());
		if !shown {
			view = view.child(you(&pending).reveal_on(page.follow, ScrollAlign::Start));
		}
		if asking {
			view = view.child(answering());
		} else {
			view = view.child(calm::status("Money Guide is responding…"));
		}
	}
	if let Some(failed) = failed {
		if failed.ask.conversation.is_none() && selected.is_none() && messages.is_empty() {
			view = view.child(you(&failed.ask.message));
		}
		if failed.checking {
			view = view.child(calm::status(En.guide_checking()));
		} else {
			let act_page = page.clone();
			view = view.child(failure::panel(failed.failure, own, move |step| act(&act_page, step)));
		}
	}
	let inline_shown_above = inline && empty_start && has_proposals;
	if inline && !inline_shown_above {
		let inline_page = page.clone();
		view = view.child(Show(|| true, move || proposals(&inline_page, false)).class("w-full"));
	}
	view
}

/// How many lines `text` takes in the message box on a phone, up to the most
/// it shows at once.
fn lines(text: &str) -> usize {
	text.split('\n')
		.map(|line| line.chars().count().div_ceil(24).max(1))
		.sum::<usize>()
		.min(3)
}

fn composer(page: &Guide, focus: FocusRequest) -> Element {
	let has_currency = page.entity_meta.with(Option::is_some);
	let (busy, asking) = page.turn.with(|t| (t.busy, t.asking));
	let status = page.status.get();
	let _draft_version = page.draft_version.get();
	let private = page.private_enabled.get();
	let type_page = page.clone();
	let key_page = page.clone();
	let send_page = page.clone();
	let refresh_page = page.clone();
	let draft = page.draft;
	// The box grows with what is typed, and is drawn again only when it does.
	// An `ArcMemo`, because the browser disposes any `Memo` one drawing made
	// before the next one, which reads this again. It is kept for the same
	// account as the draft it counts.
	let rows = remember_keyed(&(page.account, &page.entity, "rows"), || {
		ArcMemo::new(move |_| draft.with(|text| lines(text)))
	})
	.get_untracked()
	.get();
	let blocked = if !has_currency {
		Some("Conversations have not loaded yet.")
	} else if asking {
		Some("Wait for the current reply before sending another message.")
	} else if busy {
		Some("Wait for the current request to finish.")
	} else {
		None
	};
	let retry = !busy && !status.is_empty() && status != "Type a question first.";
	View()
		.test_id("guide-composer")
		.class("relative w-full shrink-0 pt-2.5 pb-3 max-[899px]:pb-3")
		.class(crate::theme::BG_PAPER)
		.child(calm::rule(Rule::Light).class("absolute top-0 left-0"))
		.child(
			View()
				.class("w-full max-w-[44rem] gap-1.5 min-[900px]:gap-2 self-center px-4 min-[600px]:px-6")
				.children(page.desk.notice())
				.children((!status.is_empty()).then(|| {
					View()
						.class("w-full flex-row flex-wrap items-center gap-x-3")
						.child(Status(status.clone()).class("min-w-0 shrink text-sm"))
						.children(retry.then(|| {
							calm::action("Refresh conversations")
								.on_press(move || refresh(refresh_page.clone()))
						}))
				}))
				.child(
					View()
						.class("w-full flex-row items-center gap-2")
						.child(
							sketch_input(
								TextArea()
									.aria_label("Message Money Guide")
									.placeholder("Ask about your money…")
									.class(concat!("min-h-11 max-h-28 py-2.5 font-[var(--body)]", "!"))
									// Words put here for the person are read before
									// they are sent, so all of them show.
									.class(match rows {
										1 => "h-11",
										2 => "h-[4.25rem] min-[600px]:h-11",
										_ => "h-28 min-[900px]:h-[4.25rem]",
									})
									.bind_value(move || draft.get())
									.focus_on(focus)
									.on_change(move |value| type_page.draft.set(value.to_owned()))
									.on_key(move |press| {
										if press.key == "Enter" && !press.shift && !press.alt {
											send(key_page.clone());
											return EventOutcome::Handled;
										}
										EventOutcome::Unhandled
									}),
							)
							.class("min-w-0 flex-1"),
						)
						.child(
							SketchPrimary("Send")
								.class("max-w-[7rem] shrink-0")
								.unavailable(blocked)
								.on_press(move || send(send_page.clone())),
						),
				)
				.children(private.then(|| {
					Text(PRIVATE_NOTE)
						.test_id("guide-private")
						.class("w-full text-[0.8125rem] font-semibold")
						.class(crate::theme::TEXT_INK)
				}))
				.child(
					Text(GUIDANCE)
						.test_id("guide-guidance")
						.class("w-full text-[0.8125rem]")
						.class(crate::theme::TEXT_INK_2),
				),
		)
}

/// This period's usage and the way to the provider settings.
fn usage_meter(page: &Guide) -> Element {
	let usage = page.usage.get();
	let retry_page = page.clone();
	let settings_page = page.clone();
	usage::meter(
		&usage,
		move || load_usage(&retry_page),
		move || open_provider(&settings_page),
	)
}

/// The sheets over the guide: sources, the plans, the provider settings,
/// and a deletion's yes. They are the page's own children, so the budget
/// shell can lift them above its header and tab bar.
fn sheets(page: &Guide) -> Vec<Element> {
	let mut sheets = Vec::new();
	if let Some(open) = page.sources.get() {
		let close = page.sources;
		sheets.push(sources::sheet(&open, page.source_problem, move || close.set(None)));
	}
	if page.provider_open.get() {
		let close_page = page.clone();
		let changed_page = page.clone();
		sheets.push(provider::sheet(
			page.provider,
			&page.session,
			move || {
				close_page.provider.close();
				close_page.provider_open.set(false);
			},
			move || {
				changed_page.failure.set(None);
				load_usage(&changed_page);
			},
		));
	}
	if page.deleting.with(|d| d.confirm.is_some()) {
		sheets.push(delete_sheet(page));
	}
	sheets.extend(page.desk.sheet());
	sheets
}

#[component]
pub fn Page(route: &Assistant, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text("The server URL is invalid.");
	};
	let entity = route.entity_id.clone();
	let session_generation = session.generation();
	let state_key = (session_generation, entity.clone());
	let entity_meta = remember_keyed(&state_key, || None::<Arc<EntityMeta>>);
	let conversations = remember_keyed(&state_key, empty_arc_slice::<AgentConversation>);
	let messages = remember_keyed(&state_key, empty_arc_slice::<Arc<ParsedMessage>>);
	let turn = remember_keyed(&state_key, ConversationState::default);
	let status = remember_keyed(&state_key, String::new);
	// A widget's button may have left a question. It waits in the message box
	// for the person to send.
	let draft = remember_keyed(&state_key, || {
		crate::components::widgets::take_question(&route.entity_id).unwrap_or_default()
	});
	let draft_version = remember_keyed(&state_key, || 0_u64);
	let listing = remember_keyed(&state_key, || false);
	let proposals_signal = remember_keyed(&state_key, ProposalData::default);
	let proposal_action = remember_keyed(&state_key, ProposalActionState::default);
	let private_enabled = remember_keyed(&state_key, || false);
	let private = remember_keyed(&state_key, || None::<Private>);
	let failure = remember_keyed(&state_key, || None::<Failed>);
	let usage = remember_keyed(&state_key, || Usage::Loading);
	let sources = remember_keyed(&state_key, || None::<sources::Open>);
	let source_problem = remember_keyed(&state_key, || false);
	let provider_open = remember_keyed(&state_key, || false);
	let deleting = remember_keyed(&state_key, Deleting::default);
	let copied = remember_keyed(&state_key, || None::<String>);
	// A question from a widget in a reply waits in the message box too.
	let desk = Desk::remember(&session, navigation, &route.entity_id).on_ask(move |question| {
		batch(|| {
			draft.set(question);
			draft_version.update(|version| *version += 1);
		});
	});
	let page = Guide {
		desk,
		provider: provider::Sheet::remember(&session),
		session,
		nav: navigation.clone(),
		entity,
		account: session_generation,
		entity_meta,
		conversations,
		messages,
		turn,
		status,
		draft,
		draft_version,
		listing,
		proposals: proposals_signal,
		proposal_action,
		private_enabled,
		private,
		failure,
		usage,
		sources,
		source_problem,
		provider_open,
		deleting,
		copied,
		follow: Reveal::new(),
	};
	// The newest build is the one told when a turn ends.
	{
		let told = page.clone();
		turns::listen(&page.key(), move || deliver(&told));
	}
	let init = page.clone();
	let _started = remember_keyed(&state_key, move || {
		refresh(init);
		true
	});
	// Suggestions another device, member or connected AI app wrote appear
	// without a reload; while one is being applied or undone they wait.
	let acting = page.proposal_action.with(|a| a.acting.is_some() || a.undoing);
	if live::observe(&page.entity, &state_key, Area::Proposals, acting) == LiveUpdate::Refresh {
		refresh_proposals(page.clone());
	}
	let wide = navigation::table_width();
	let beside = navigation::inspector_docks();
	let focus = FocusRequest::new();

	let title = calm::with_squiggle(
		Heading(1, "Money Guide")
			.class(DISPLAY)
			.class("text-3xl")
			.class(LARGE_LEADING)
			.focus_on(calm::on_arrival("Money Guide", FocusRequest::new())),
		crate::theme::SKY,
	);
	let new_page = page.clone();
	let start = move || new_conversation(&new_page);
	let selected = page.turn.with(|t| t.selected.clone());
	let conversation_items = page.conversations.get();
	let open_title = selected
		.as_ref()
		.and_then(|id| {
			conversation_items
				.iter()
				.find(|item| item.id.as_ref() == Some(id))
		})
		.map_or_else(
			|| {
				if selected.as_deref() == Some(DEVICE) {
					"Private conversation".to_owned()
				} else {
					"New conversation".to_owned()
				}
			},
			|item| mask::amounts(&item.title),
		);

	let showing = !wide && page.listing.get();
	let main_content = if showing {
		let usage_page = page.clone();
		View()
			.class("w-full gap-4")
			.child(Show(|| true, move || usage_meter(&usage_page)).class("w-full"))
			.child(conversation_list(&page))
	} else {
		stream(&page, wide.then_some(focus), !beside)
	};
	let header = if wide {
		View()
			.class("w-full flex-row items-center gap-3 px-6 py-3")
			.child(calm::rule(Rule::Light).class("absolute bottom-0 left-0"))
			.child(
				Heading(2, open_title)
					.class(DISPLAY)
					.class("min-w-0 flex-1 text-lg"),
			)
	} else {
		let list_page = page.clone();
		View()
			.class("w-full gap-0.5 px-4 pt-1.5 min-[600px]:px-6")
			.child(back_to_more(navigation, &route.entity_id))
			.child(
				View()
					.class("w-full flex-row items-center gap-1")
					.child(View().class("min-w-0 flex-1").child(title.clone()))
					.child(
						ledger_layout::icon_button(
							&format!("Conversations ({})", conversation_items.len()),
							Icon::Guide,
						)
						.aria_expanded(showing)
						.on_press(move || list_page.listing.update(|showing| *showing = !*showing)),
					)
					.child(
						ledger_layout::icon_button("New conversation", Icon::Add)
							.on_press(start.clone()),
					),
			)
			.child(
				Text(if showing {
					"Conversations".to_owned()
				} else {
					open_title
				})
				.class("w-full text-sm font-semibold")
				.class(crate::theme::TEXT_INK_2),
			)
	};
	let composer_page = page.clone();
	let center = View()
		.class("relative h-full min-h-0 min-w-0 flex-1")
		.child(header)
		.child(
			// The list of conversations and each conversation start at their
			// own top rather than where the last one was scrolled to.
			ScrollView().key((showing, &selected)).class("min-h-0 w-full flex-1").child(
				View()
					.class("w-full max-w-[44rem] self-center px-4 py-3 pb-6 min-[900px]:px-6 min-[900px]:py-5 min-[900px]:pb-8")
					.child(main_content),
			),
		)
		.child(Show(|| true, move || composer(&composer_page, focus)).class("w-full shrink-0"));

	let mut root = View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full flex-row")
		.class(crate::theme::BG_PAPER);
	if wide {
		let sidebar_page = page.clone();
		let usage_page = page.clone();
		root = root.child(
			View()
				.role(Role::Navigation)
				.aria_label("Money Guide conversations")
				.class("relative h-full w-[17rem] shrink-0 gap-3 px-3 py-5")
				.child(calm::column_rule(Rule::Light))
				.child(
					// The composer says "Guidance, not advice" once, where
					// questions are asked.
					View().class("w-full gap-1 px-3").child(title),
				)
				.child(
					ledger_layout::quiet_action("New conversation", Icon::Add)
						.class("mx-2")
						.on_press(start),
				)
				.child(
					Text("Earlier")
						.class("px-3 text-[0.8125rem] font-semibold")
						.class(crate::theme::TEXT_INK_2),
				)
				.child(
					ScrollView()
						.class("min-h-0 w-full flex-1")
						.child(Show(|| true, move || conversation_list(&sidebar_page)).class("w-full")),
				)
				.child(Show(|| true, move || usage_meter(&usage_page)).class("w-full px-3")),
		);
	}
	root = root.child(center);
	if beside {
		let proposals_page = page.clone();
		root = root.child(
			View()
				.role(Role::Complementary)
				.aria_label("Suggested changes")
				.class("relative h-full w-[20rem] shrink-0")
				.child(
					View()
						.aria_hidden(true)
						.class("absolute top-0 bottom-0 left-0 w-px")
						.class(crate::theme::BG_RULE),
				)
				.child(
					ScrollView().class("min-h-0 w-full flex-1").child(
						View()
							.class("w-full gap-8 px-5 py-5")
							.child(Show(|| true, move || proposals(&proposals_page, true)).class("w-full"))
							.child(limits()),
					),
				),
		);
	}
	root.children(sheets(&page))
}

#[cfg(test)]
mod tests {
	use std::sync::Arc;
	use std::sync::atomic::AtomicBool;
	use std::sync::atomic::Ordering;

	use leptoskit::native::remember::ScreenState;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use leptoskit::reactive::Owner;

	use super::*;

	#[test]
	fn switching_replies_removes_the_previous_conversation()
	-> Result<(), Box<dyn std::error::Error>> {
		let second = Arc::new(AtomicBool::new(false));
		let visible = second.clone();
		let ask = assistant_view::Ask::new(|_| {});
		let mut tester = WidgetTester::new(
			move || {
				let (conversation, text) = if visible.load(Ordering::SeqCst) {
					("second", "Second conversation")
				} else {
					("first", "First conversation")
				};
				message_view(
					AgentMessage {
						id: Some("message".into()),
						conversation_id: conversation.into(),
						role: "assistant".into(),
						content: text.into(),
						views_json: None,
						citations_json: None,
						touches_tax_or_investment: false,
						created_at: None,
					},
					&ViewContext {
						entity_id: "entity".into(),
						currency: "GBP".into(),
					},
					"GB",
					1,
					&ask,
				)
			},
			390.0,
			844.0,
		)?;
		tester.get_by_text("First conversation")?;
		second.store(true, Ordering::SeqCst);
		tester.pump();
		tester.get_by_text("Second conversation")?;
		assert!(tester.query_by_text("First conversation")?.is_none());
		Ok(())
	}

	#[test]
	fn conversation_card_keeps_hypothetical_values_separate()
	-> Result<(), Box<dyn std::error::Error>> {
		let owner = Owner::new();
		owner.with(|| -> Result<(), Box<dyn std::error::Error>> {
			let screen = ScreenState::new();
			screen.provide();
			let ask = assistant_view::Ask::new(|_| {});
			let mut tester = WidgetTester::new(move || screen.build(|| {
				let view = serde_json::json!({"version":1,"dataset":"envelope_funding","source":{"type":"budget_month","entityId":"entity"},"period":{"month":202611},"currencyCode":"GBP","documentTrust":"model","fields":["assignedMinor"],"truncated":false,"textFallback":"Groceries: assigned £50.00.","document":"<Var name=\"extra\" value={0} />\n\n<Stepper bind=\"extra\" min={0} max={2} step={1} label=\"Extra\" />\n\nHypothetical extra: {extra}\n","data":{"envelopes":[{"id":"1","name":"Groceries","assignedMinor":"5000","assignedDisplay":"£50.00"}]}});
				message_view(AgentMessage { id: Some("reply".into()), conversation_id: "conversation".into(), role: "assistant".into(), content: "Here's your plan.".into(), views_json: Some(serde_json::json!([view]).to_string()), citations_json: None, touches_tax_or_investment: false, created_at: None }, &ViewContext { entity_id: "entity".into(), currency: "GBP".into() }, "GB", 1, &ask)
			}), 390.0, 844.0)?;
			tester.get_by_text("Assigned")?;
			tester.get_by_text("£50.00")?;
			tester.tap(&Finder::label("Increase by 1"))?;
			tester.get_by_text("Hypothetical extra: 1")?;
			tester.get_by_text("Assigned")?;
			tester.get_by_text("£50.00")?;
			Ok(())
		})
	}
}
