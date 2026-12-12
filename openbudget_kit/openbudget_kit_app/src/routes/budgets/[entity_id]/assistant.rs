//! Money Guide for one entity: earlier conversations, the conversation open
//! now with a composer pinned under it, and the changes the guide suggests,
//! each waiting for an explicit yes.
//!
//! Every reply arrives after an await. The screen may have gone by then, and
//! its state with it, so replies reach the state only through `try_` reads
//! and writes and only while the page is still the one on screen.
use std::collections::BTreeMap;

use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::AgentConversation;
use openbudget_serverpod_client::AgentMessage;
use openbudget_serverpod_client::AgentProposal;
use openbudget_serverpod_client::AgentProposalPayload;
use openbudget_serverpod_client::AgentProposalStatus;
use openbudget_serverpod_client::BudgetMonth;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::PrivateAiStatus;
use openbudget_serverpod_client::PrivateGuide;
use serde_json::Value;

use crate::components::assistant_view;
use crate::components::assistant_view::ViewContext;
use crate::components::budget_navigation::back_to_more;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::sketch_input;
use crate::navigation;
use crate::routes::Login;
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

/// Privacy mode, for a person who has it on.
#[derive(Clone)]
struct Private {
	status: PrivateAiStatus,
	/// Read on the first question.
	guide: Option<PrivateGuide>,
	/// The device conversation, in the chat completions shape.
	history: Vec<Value>,
	/// Numbers the device conversation's messages.
	count: u64,
}

#[derive(Clone, Default)]
struct State {
	currency: Option<String>,
	country: Option<String>,
	conversations: Vec<AgentConversation>,
	selected: Option<String>,
	messages: Vec<AgentMessage>,
	/// Bumped when the composer's words are set for the reader (a
	/// suggested question, a message handed back), so the field shows them.
	draft_version: u64,
	/// A message on its way, shown in the conversation until the reply.
	pending: Option<String>,
	status: String,
	busy: bool,
	uncertain: bool,
	generation: u64,
	/// Phones show the conversations instead of the open one.
	listing: bool,
	proposals: Vec<AgentProposal>,
	/// Budget months read to show a suggested move's Now and After.
	months: BTreeMap<i32, BudgetMonth>,
	proposal_problem: Option<String>,
	proposal_generation: u64,
	/// The suggestion being applied or dismissed.
	acting: Option<String>,
	/// What the last apply, dismiss or undo did.
	notice: String,
	undo: Option<Undo>,
	undoing: bool,
	/// Set while privacy mode is on: questions go to the sealed guide.
	private: Option<Private>,
}

/// Everything a request needs to find its way back to the page.
#[derive(Clone)]
struct Guide {
	session: session::Session,
	nav: Navigation,
	entity: String,
	state: RwSignal<State>,
	draft: RwSignal<String>,
}

impl Guide {
	fn here(&self) -> bool {
		self.nav.current()
			== crate::routes::Route::Assistant(Assistant {
				entity_id: self.entity.clone(),
			})
	}

	/// Whether a reply to the request numbered `generation` may still land:
	/// the page is on screen and nothing newer was asked. A page left
	/// mid-request marks its state interrupted when the state outlives it.
	fn current(&self, generation: u64) -> bool {
		let ours = self
			.state
			.try_with_untracked(|s| s.generation == generation)
			.unwrap_or(false);
		let here = self.here();
		if ours && !here {
			self.state.try_update(|s| {
				s.busy = false;
				s.uncertain = true;
				s.pending = None;
				s.status = "Request interrupted. Refresh conversations to continue.".into();
			});
		}
		ours && here
	}

	fn snapshot(&self) -> Option<State> {
		self.state.try_get_untracked()
	}
}

fn offline(error: &SessionError) -> bool {
	matches!(
		error,
		SessionError::Request(Error::Transport | Error::InvalidUrl)
	)
}

fn refresh(page: Guide) {
	let Some(snapshot) = page.snapshot() else {
		return;
	};
	if snapshot.busy {
		return;
	}
	page.state.update(|s| {
		s.busy = true;
		s.status = "Loading conversations…".into();
		s.generation += 1;
	});
	let generation = page.state.get_untracked().generation;
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let entities = session
			.request(|client, token| async move { client.list_entities(&token, None).await })
			.await;
		let entity = page.entity.clone();
		let away = entities.as_ref().err().is_some_and(offline);
		let entity_info = entities
			.ok()
			.and_then(|items| items.into_iter().find(|e| e.id.as_deref() == Some(&entity)))
			.map(|e| (e.base_currency_code, e.country_code));
		let id = entity.clone();
		let conversations = session
			.request(move |client, token| {
				let id = id.clone();
				async move { client.agent_conversations(&token, &id).await }
			})
			.await;
		let proposals = if conversations.is_ok() && entity_info.is_some() {
			Some(read_proposals(&session, &entity).await)
		} else {
			None
		};
		// Privacy mode decides where questions go. Without an answer they
		// go to the usual guide, which refuses while privacy mode is on.
		let private = if conversations.is_ok() && private_ai::reads_status() {
			session
				.request(|client, token| async move { client.private_ai_status(&token).await })
				.await
				.ok()
				.filter(|status| status.enabled)
		} else {
			None
		};
		if session.generation() != account_generation || !page.current(generation) {
			return;
		}
		let away = away || conversations.as_ref().err().is_some_and(offline);
		page.state.try_update(|s| {
			s.busy = false;
			match (entity_info, conversations) {
				(Some((currency, country)), Ok(items))
					if items.iter().all(|item| item.entity_id == entity) =>
				{
					s.currency = Some(currency);
					s.country = Some(country);
					s.conversations = items;
					s.uncertain = false;
					s.status.clear();
					if let Some((listed, months)) = proposals {
						store_proposals(s, &entity, listed, months);
					}
					s.private = match (private, s.private.take()) {
						(Some(status), Some(kept)) => Some(Private { status, ..kept }),
						(Some(status), None) => Some(Private {
							status,
							guide: None,
							history: Vec::new(),
							count: 0,
						}),
						(None, _) => None,
					};
				}
				_ => {
					s.currency = None;
					s.country = None;
					s.conversations.clear();
					s.messages.clear();
					s.selected = None;
					s.status = if away {
						OFFLINE.into()
					} else {
						"Could not load conversations. Try again.".into()
					};
				}
			}
		});
	});
}

fn open(page: Guide, conversation: String) {
	let Some(snapshot) = page.snapshot() else {
		return;
	};
	if snapshot.busy {
		return;
	}
	page.state.update(|s| {
		s.generation += 1;
		s.busy = true;
		s.listing = false;
		s.selected = Some(conversation.clone());
		s.messages.clear();
		forget_device_conversation(s);
		s.status = "Loading messages…".into();
	});
	let generation = page.state.get_untracked().generation;
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let id = conversation.clone();
		let result = session
			.request(move |client, token| {
				let id = id.clone();
				async move { client.agent_messages(&token, &id).await }
			})
			.await;
		let id = page.entity.clone();
		let conversations = session
			.request(move |client, token| {
				let id = id.clone();
				async move { client.agent_conversations(&token, &id).await }
			})
			.await;
		if session.generation() != account_generation || !page.current(generation) {
			return;
		}
		let entity = page.entity.clone();
		page.state.try_update(|s| {
			s.busy = false;
			match result {
				Ok(messages) if messages.iter().all(|m| m.conversation_id == conversation) => {
					s.messages = messages;
					s.status.clear();
					if let Ok(items) = conversations
						&& items.iter().all(|item| item.entity_id == entity)
					{
						s.conversations = items;
					}
				}
				Err(error) if offline(&error) => s.status = OFFLINE.into(),
				_ => {
					s.status =
						"Could not load messages. Try opening this conversation again.".into()
				}
			}
		});
	});
}

fn send(page: Guide) {
	let Some(s) = page.snapshot() else {
		return;
	};
	let message = page.draft.get_untracked().trim().to_owned();
	if s.busy || s.uncertain || s.currency.is_none() {
		return;
	}
	if message.is_empty() {
		page.state
			.update(|s| s.status = "Type a question first.".into());
		return;
	}
	page.draft.set(String::new());
	page.state.update(|s| s.draft_version += 1);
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
		page.state.try_update(|s| {
			s.status = "That answer is too long. Type a shorter one.".into();
		});
		return;
	}
	let Some(s) = page.snapshot() else {
		return;
	};
	if s.busy || s.uncertain || s.currency.is_none() {
		page.state.try_update(|s| {
			s.status = "Wait for the current reply before sending another message.".into();
		});
		return;
	}
	transmit(page, text.to_owned());
}

/// Sends one message through the existing turn, retaining it when the reply
/// cannot be confirmed. The caller has already checked that it may send.
fn transmit(page: Guide, message: String) {
	let Some(s) = page.snapshot() else {
		return;
	};
	if s.private.is_some() {
		transmit_private(page, message);
		return;
	}
	let selected = s.selected;
	page.state.update(|s| {
		s.generation += 1;
		s.busy = true;
		s.pending = Some(message.clone());
		s.status.clear();
	});
	let generation = page.state.get_untracked().generation;
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let id = page.entity.clone();
		let sent = message.clone();
		let result = session
			.request(move |client, token| {
				let id = id.clone();
				let selected = selected.clone();
				let message = sent.clone();
				async move {
					client
						.agent_chat(&token, &id, selected.as_deref(), &message)
						.await
				}
			})
			.await;
		if session.generation() != account_generation || !page.current(generation) {
			return;
		}
		match result {
			Ok(conversation) => {
				page.state.try_update(|s| {
					s.busy = false;
					s.pending = None;
				});
				open(page.clone(), conversation);
				// A reply may have suggested a change.
				load_proposals(page);
			}
			Err(_) => {
				// The words go back in the composer: the message may or may
				// not have been saved, so nothing is lost either way.
				page.draft.try_set(message);
				page.state.try_update(|s| {
					s.busy = false;
					s.pending = None;
					s.draft_version += 1;
					s.uncertain = true;
					s.status = "Could not confirm the reply. Refresh conversations before sending again; your message may have been saved.".into();
				});
			}
		}
	});
}

/// Forgets the device conversation: privacy mode keeps it only while it is
/// open.
fn forget_device_conversation(s: &mut State) {
	if let Some(private) = &mut s.private {
		private.history.clear();
	}
}

/// Asks the sealed guide on this device. Nothing about the question reaches
/// OpenBudget except the tools the guide runs, so a failed question is
/// simply handed back to ask again.
fn transmit_private(page: Guide, message: String) {
	let Some(s) = page.snapshot() else {
		return;
	};
	let Some(private) = s.private else {
		return;
	};
	page.state.update(|s| {
		s.generation += 1;
		s.busy = true;
		s.pending = Some(message.clone());
		s.status.clear();
		if s.selected.as_deref() != Some(DEVICE) {
			s.selected = Some(DEVICE.into());
			s.messages.clear();
			forget_device_conversation(s);
		}
	});
	let generation = page.state.get_untracked().generation;
	let account_generation = page.session.generation();
	let mut history = if s.selected.as_deref() == Some(DEVICE) {
		private.history.clone()
	} else {
		Vec::new()
	};
	tasks::spawn(async move {
		let session = page.session.clone();
		let guide = match private.guide.clone() {
			Some(guide) => Ok(guide),
			None => {
				let id = page.entity.clone();
				session
					.request(move |client, token| {
						let id = id.clone();
						async move { client.private_guide(&token, &id).await }
					})
					.await
			}
		};
		let result = match &guide {
			Ok(guide) => private_ai::ask(
				&session,
				&page.entity,
				&private.status,
				guide,
				&mut history,
				&message,
			)
			.await
			.map_err(|problem| problem.message()),
			Err(error) if offline(error) => Err(OFFLINE.to_owned()),
			Err(_) => Err("Could not start the private guide. Check privacy mode in More.".to_owned()),
		};
		if session.generation() != account_generation || !page.current(generation) {
			return;
		}
		match result {
			Ok(reply) => {
				page.state.try_update(|s| {
					s.busy = false;
					s.pending = None;
					let Some(private) = &mut s.private else {
						return;
					};
					private.guide = guide.ok();
					private.history = history;
					private.count += 2;
					let number = private.count;
					s.messages.push(AgentMessage {
						id: Some(format!("{DEVICE}-{}", number - 1)),
						conversation_id: DEVICE.into(),
						role: "user".into(),
						content: message,
						views_json: None,
						citations_json: None,
						touches_tax_or_investment: false,
					});
					s.messages.push(AgentMessage {
						id: Some(format!("{DEVICE}-{number}")),
						conversation_id: DEVICE.into(),
						role: "assistant".into(),
						content: reply.content,
						views_json: (!reply.views.is_empty())
							.then(|| Value::Array(reply.views).to_string()),
						citations_json: (!reply.citations.is_empty())
							.then(|| Value::Array(reply.citations).to_string()),
						touches_tax_or_investment: reply.touches_tax_or_investment,
					});
				});
				if reply.proposed {
					load_proposals(page);
				}
			}
			Err(problem) => {
				// Nothing was kept anywhere, so the words go back to ask again.
				page.draft.try_set(message);
				page.state.try_update(|s| {
					s.busy = false;
					s.pending = None;
					s.draft_version += 1;
					s.status = problem;
					if let (Some(private), Ok(guide)) = (&mut s.private, guide) {
						private.guide = Some(guide);
					}
				});
			}
		}
	});
}

/// Reads the suggestions waiting for a yes, and the budget months their
/// moves touch, so each card can say what changes.
fn load_proposals(page: Guide) {
	let Some(generation) = page.state.try_update(|s| {
		s.proposal_generation += 1;
		s.proposal_generation
	}) else {
		return;
	};
	let account_generation = page.session.generation();
	tasks::spawn(async move {
		let session = page.session.clone();
		let (listed, months) = read_proposals(&session, &page.entity).await;
		let ours = page
			.state
			.try_with_untracked(|s| s.proposal_generation == generation)
			.unwrap_or(false);
		if session.generation() != account_generation || !ours || !page.here() {
			return;
		}
		page.state
			.try_update(|s| store_proposals(s, &page.entity, listed, months));
	});
}

type Proposals = Result<Vec<AgentProposal>, SessionError>;

/// The suggestions waiting for a yes, with the budget months their moves
/// touch.
async fn read_proposals(
	session: &session::Session,
	entity: &str,
) -> (Proposals, BTreeMap<i32, BudgetMonth>) {
	let id = entity.to_owned();
	let listed = session
		.request(move |client, token| {
			let id = id.clone();
			async move { client.list_agent_proposals(&token, &id, true).await }
		})
		.await;
	let mut months = BTreeMap::new();
	if let Ok(items) = &listed {
		let wanted: std::collections::BTreeSet<i32> = items
			.iter()
			.filter_map(|item| {
				match item.payload() {
					Ok(AgentProposalPayload::MoveMoney(change)) => Some(change.month),
					_ => None,
				}
			})
			.collect();
		for month in wanted {
			let id = entity.to_owned();
			let read = session
				.request(move |client, token| {
					let id = id.clone();
					async move { client.budget_month(&token, &id, month).await }
				})
				.await;
			if let Ok(read) = read
				&& read.entity_id == entity
				&& read.month == month
			{
				months.insert(month, read);
			}
		}
	}
	(listed, months)
}

fn store_proposals(
	s: &mut State,
	entity: &str,
	listed: Proposals,
	months: BTreeMap<i32, BudgetMonth>,
) {
	match listed {
		Ok(items) => {
			s.proposals = items
				.into_iter()
				.filter(|item| {
					item.entity_id == entity && item.status == AgentProposalStatus::Pending
				})
				.collect();
			s.months = months;
			s.proposal_problem = None;
		}
		Err(error) => {
			s.proposal_problem = Some(if offline(&error) {
				"Could not reach OpenBudget to read suggested changes.".into()
			} else {
				"Could not load suggested changes.".into()
			});
		}
	}
}

/// What a suggested move does to the two categories it touches, read from
/// the month the server sent. `None` when either is missing.
fn move_rows(
	change: &openbudget_serverpod_client::ProposalMoveMoney,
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

fn apply(page: Guide, proposal: AgentProposal) {
	let Some(id) = proposal.id.clone() else {
		return;
	};
	let Some(snapshot) = page.snapshot() else {
		return;
	};
	if snapshot.acting.is_some() {
		return;
	}
	let currency = snapshot.currency.clone().unwrap_or_default();
	let undo = match proposal.payload() {
		Ok(AgentProposalPayload::MoveMoney(change)) => {
			let from_name = envelope_name(&snapshot.months, &change.from_envelope_id)
				.unwrap_or_else(|| "the first category".into());
			let to_name = envelope_name(&snapshot.months, &change.to_envelope_id)
				.unwrap_or_else(|| "the second category".into());
			Some((
				Undo {
					month: change.month,
					from: change.from_envelope_id,
					to: change.to_envelope_id,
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
	page.state.update(|s| {
		s.acting = Some(id.clone());
		s.notice = "Applying the change…".into();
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
		page.state.try_update(|s| {
			s.acting = None;
			match result {
				Ok(resolved)
					if resolved.id.as_deref() == Some(id.as_str())
						&& resolved.status == AgentProposalStatus::Applied =>
				{
					s.proposals.retain(|item| item.id.as_deref() != Some(id.as_str()));
					match undo {
						Some((undo, words)) => {
							s.undo = Some(undo);
							s.notice = words;
						}
						None => {
							s.undo = None;
							s.notice = format!("Applied: {}", proposal.summary);
						}
					}
				}
				Err(SessionError::Request(Error::Server { status, .. })) if status < 500 => {
					s.notice = "This change could not be applied, so nothing changed.".into();
				}
				_ => {
					s.notice = "Could not confirm whether the change was applied. Check Plan before trying again.".into();
				}
			}
		});
		load_proposals(page);
	});
}

fn dismiss(page: Guide, proposal: AgentProposal) {
	let Some(id) = proposal.id.clone() else {
		return;
	};
	if page.snapshot().is_none_or(|s| s.acting.is_some()) {
		return;
	}
	page.state.update(|s| {
		s.acting = Some(id.clone());
		s.notice = "Dismissing…".into();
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
		page.state.try_update(|s| {
			s.acting = None;
			match result {
				Ok(resolved) if resolved.id.as_deref() == Some(id.as_str()) => {
					s.proposals
						.retain(|item| item.id.as_deref() != Some(id.as_str()));
					s.notice = format!("Not now: {}. Nothing was changed.", proposal.summary);
				}
				_ => s.notice = "Could not dismiss this suggestion. Try again.".into(),
			}
		});
		load_proposals(page);
	});
}

/// Moves an applied suggestion's money back, as a move of its own.
fn undo(page: Guide) {
	let Some(snapshot) = page.snapshot() else {
		return;
	};
	let (Some(undo), false) = (snapshot.undo.clone(), snapshot.undoing) else {
		return;
	};
	let currency = snapshot.currency.unwrap_or_default();
	page.state.update(|s| s.undoing = true);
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
		page.state.try_update(|s| {
			s.undoing = false;
			match result {
				Ok(month) if month.entity_id == page.entity && month.month == undo.month => {
					s.undo = None;
					s.notice = format!(
						"Undone. {} is back in {}.",
						openbudget_money::format_minor_for_code(undo.amount_minor, &currency),
						undo.from_name
					);
				}
				_ => s.notice = "Could not undo the move. Check Plan before trying again.".into(),
			}
		});
		load_proposals(page);
	});
}

fn message_view(
	message: AgentMessage,
	context: &ViewContext,
	country: &str,
	session_generation: u64,
	ask: &assistant_view::Ask,
) -> Element {
	let assistant = message.role == "assistant";
	let reply_key = message.id.clone().map(|id| {
		format!(
			"{}:{}:{}:{}",
			session_generation, context.entity_id, message.conversation_id, id
		)
	});
	if !assistant {
		return View()
			.test_id("guide-message-you")
			.class("max-w-[85%] gap-1 self-end items-end")
			.child(
				Text("You")
					.class("text-[0.8125rem] font-semibold")
					.class(tone_class("text", INK_2)),
			)
			.child(
				View()
					.class("rounded-2xl px-4 py-2.5")
					.class(tone_class("bg", SELECT))
					.child(Text(message.content).class("text-base")),
			);
	}
	let mut card = View()
		.test_id("guide-message")
		.class("w-full gap-2")
		.child(
			Text("Money Guide")
				.class("text-[0.8125rem] font-semibold")
				.class(tone_class("text", INK_2)),
		)
		.child(Text(message.content).class("w-full text-base"));
	if let Some(views) = message
		.views_json
		.and_then(|json| serde_json::from_str::<Vec<Value>>(&json).ok())
		&& views.len() <= 3
	{
		for (index, view) in views.into_iter().enumerate() {
			if let (Some(view), Some(key)) = (assistant_view::validate(&view, context), &reply_key)
			{
				card = card.child(assistant_view::render(
					view,
					&format!("{key}:{index}"),
					ask,
				));
			}
		}
	}
	if let Some(citations) = message
		.citations_json
		.and_then(|json| serde_json::from_str::<Vec<Value>>(&json).ok())
	{
		if !citations.is_empty() {
			card = card.child(Text("Sources").class(DISPLAY).class("text-base"));
		}
		for citation in citations.iter().take(50) {
			if let (Some(key), Some(title), Some(url)) = (
				citation.get("key").and_then(Value::as_str),
				citation.get("title").and_then(Value::as_str),
				citation.get("url").and_then(Value::as_str),
			) {
				card = card.child(
					Text(format!("[{key}] {title} — {url}"))
						.class("w-full text-sm")
						.class(tone_class("text", INK_2)),
				);
			}
		}
	}
	if message.touches_tax_or_investment {
		card = card.child(
			Text(disclosure(country))
				.test_id("guide-disclosure")
				.class("w-full text-sm")
				.class(tone_class("text", INK_2)),
		);
	}
	card
}

/// The information-only line under a reply that touches tax or
/// investments, in the words for the entity's country.
fn disclosure(country: &str) -> &'static str {
	match country {
		"GB" => {
			"Information only, not tax, legal or investment advice, and it doesn't recommend any investment, pension or ISA product. Rules change, so check with a qualified professional."
		}
		"US" => {
			"Information only, not tax, legal or investment advice. A general educational calculation, not a written federal tax opinion. Rules change, so check with a qualified professional."
		}
		"DE" => {
			"General information, not tax advice for your individual case. Rules change. For your situation, ask a Steuerberater or a Lohnsteuerhilfeverein."
		}
		"NG" => {
			"Information only, not tax, legal or investment advice. Rules change, so confirm with a registered tax practitioner and the tax authority before relying on this."
		}
		_ => {
			"Information only, not tax, legal or investment advice. Rules change, so check with a qualified professional before you act on it."
		}
	}
}

/// One row of a suggestion's Now → After table, read as one phrase.
fn change_row(name: &str, now: &str, after: &str) -> Element {
	// The docked suggestion can be as narrow as a phone. Let each labelled
	// value take a whole line when the pair won't fit.
	let value = |label: &'static str, text: &str| {
		View()
			.class("min-w-0 grow shrink basis-[14rem] flex-row items-start gap-2")
			.child(
				Text(label)
					.class("shrink-0 text-sm")
					.class(tone_class("text", INK_2)),
			)
			.child(
				Text(text.to_owned())
					.class(FIGURES)
					.class("min-w-0 flex-1 text-end text-sm"),
			)
	};
	calm::spoken(
		View()
			.role(Role::Group)
			.class("relative w-full gap-1 py-1.5 min-[900px]:py-2")
			.child(calm::row_rule(Rule::Light))
			.child(Text(name.to_owned()).class("w-full text-sm font-semibold"))
			.child(
				View()
					.class("w-full flex-row flex-wrap gap-x-4 gap-y-0.5")
					.child(value("Now", now))
					.child(value("After", after)),
			),
		format!("{name}: now {now}, after {after}"),
	)
}

/// A suggested change, set out before it can happen: what it is, what
/// moves from what to what, and an explicit Apply or Not now. Nothing is
/// sent until one of them is pressed.
fn proposal_card(page: &Guide, proposal: &AgentProposal, snapshot: &State) -> Element {
	let currency = snapshot.currency.clone().unwrap_or_default();
	let money = |minor| openbudget_money::format_minor_for_code(minor, &currency);
	let busy = snapshot.acting.is_some();
	let mut rows = View()
		.role(Role::Table)
		.aria_label("Now and after")
		.class("w-full");
	let mut apply_label = "Apply change".to_owned();
	let mut reason = None;
	let mut caption = None;
	match proposal.payload() {
		Ok(AgentProposalPayload::MoveMoney(change)) => {
			apply_label = format!("Move {}", money(change.amount_minor));
			reason = change.reason.clone();
			caption = Some(format!("Available in {}", month_words(change.month)));
			match move_rows(&change, snapshot.months.get(&change.month)) {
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
						.class(tone_class("text", INK_2)),
					);
				}
			}
		}
		Ok(AgentProposalPayload::SetEnvelopeTaxCategory(change)) => {
			reason = change.reason.clone();
			let found = snapshot
				.months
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
		Ok(AgentProposalPayload::SetGoal(change)) => {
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
		Ok(AgentProposalPayload::RememberPreference(change)) => {
			apply_label = "Remember this".to_owned();
			rows = rows.child(change_row(
				&format!("{} · {} of 5", change.topic.label(), change.importance),
				"Not kept yet",
				&change.statement,
			));
		}
		Ok(AgentProposalPayload::SetTransactionTaxCategory(change)) => {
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
		Err(_) => {
			rows = rows.child(
				Text(
					"This suggestion could not be read, so it cannot be applied here. Not now removes it.",
				)
				.class("w-full text-sm"),
			);
		}
	}
	let readable = proposal.payload().is_ok();
	let apply_page = page.clone();
	let apply_proposal = proposal.clone();
	let dismiss_page = page.clone();
	let dismiss_proposal = proposal.clone();
	let waiting = busy.then(|| {
		if snapshot.acting.as_deref() == proposal.id.as_deref() {
			"Working on this change…"
		} else {
			"Another change is being applied."
		}
	});
	View()
		.role(Role::Article)
		.aria_label(format!("Suggested change: {}", proposal.summary))
		.test_id("guide-proposal")
		.class("w-full gap-2 min-[900px]:gap-3 rounded-lg border-2 px-3.5 py-2.5 min-[900px]:px-4 min-[900px]:py-3.5")
		.class(tone_class("border", crate::theme::GRAPE.pen))
		.class(tone_class("bg", MIST))
		.child(
			Text("SUGGESTED · NEEDS YOUR YES")
				.class("text-[0.8125rem] font-bold tracking-wider")
				.class(tone_class("text", crate::theme::GRAPE.pen)),
		)
		.child(Text(proposal.summary.clone()).class("w-full text-base font-semibold"))
		.children(caption.map(|caption| {
			Text(caption)
				.class("text-[0.8125rem]")
				.class(tone_class("text", INK_2))
		}))
		.child(rows)
		.children(reason.map(|reason| {
			Text(reason)
				.class("w-full text-sm")
				.class(tone_class("text", INK_2))
		}))
		.child(
			View()
				.class("w-full flex-row flex-wrap items-center gap-x-3 gap-y-2 pt-0.5")
				.children(readable.then(|| {
					View()
						.class("shrink-0")
						.child(
							SketchButton(apply_label.clone())
								.class("w-auto px-4 py-2")
								.unavailable(waiting)
								.on_press(move || apply(apply_page.clone(), apply_proposal.clone())),
						)
				}))
				.child(
					calm::action("Not now")
						.aria_label(format!("Not now: {}", proposal.summary))
						.unavailable(waiting)
						.on_press(move || dismiss(dismiss_page.clone(), dismiss_proposal.clone())),
				),
		)
}

/// The suggestions waiting for a yes, the last thing done to one, and its
/// Undo.
fn proposals(page: &Guide, snapshot: &State, beside: bool) -> Element {
	let undo_page = page.clone();
	let mut view = View()
		.test_id("guide-proposals")
		.class("w-full gap-3")
		.child(
			Status(snapshot.notice.clone())
				.class("w-full text-sm")
				.class(if snapshot.notice.is_empty() {
					"hidden"
				} else {
					""
				}),
		)
		.children(snapshot.undo.is_some().then(|| {
			calm::action("Undo the move")
				.unavailable(snapshot.undoing.then_some("Moving the money back…"))
				.on_press(move || undo(undo_page.clone()))
		}));
	if beside {
		view = view.child(
			// The count shows only when something waits: "(0)" is a figure
			// to read that says nothing.
			Heading(
				2,
				match snapshot.proposals.len() {
					0 => "Changes to approve".to_owned(),
					count => format!("Changes to approve ({count})"),
				},
			)
			.class(DISPLAY)
			.class("text-lg"),
		);
		if snapshot.proposals.is_empty() && snapshot.proposal_problem.is_none() {
			view = view.child(
				Text("Nothing is waiting. When the guide suggests a change, it appears here and nothing happens until you apply it.")
					.class("w-full text-sm")
					.class(tone_class("text", INK_2)),
			);
		}
	}
	if let Some(problem) = &snapshot.proposal_problem {
		let again = page.clone();
		view = view.child(
			View()
				.class("w-full flex-row flex-wrap items-center gap-x-3")
				.child(Alert(problem.clone()).class("min-w-0 shrink text-sm"))
				.child(calm::action("Try again").on_press(move || load_proposals(again.clone()))),
		);
	}
	for proposal in &snapshot.proposals {
		view = view.child(proposal_card(page, proposal, snapshot));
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

fn conversation_list(page: &Guide, snapshot: &State) -> Element {
	let mut list = View()
		.role(Role::List)
		.aria_label("Conversations")
		.test_id("guide-conversations")
		.class("w-full gap-1");
	if snapshot.conversations.is_empty() && snapshot.currency.is_some() {
		list = list.child(
			Text("No conversations yet. Ask a question to start one.")
				.class("w-full px-3 text-sm")
				.class(tone_class("text", INK_2)),
		);
	}
	for conversation in &snapshot.conversations {
		let Some(id) = conversation.id.clone() else {
			continue;
		};
		let chosen = snapshot.selected.as_deref() == Some(id.as_str());
		let page = page.clone();
		list = list.child(
			Pressable(conversation.title.clone())
				.role(Role::Button)
				.aria_pressed(chosen)
				.unavailable(
					snapshot
						.busy
						.then_some("Wait for the current request to finish."),
				)
				.class("min-h-11 w-full justify-center rounded-lg px-3 py-2")
				.class(tone_class("bg", if chosen { SELECT } else { PAPER }))
				.class(tone_class("hover:bg", if chosen { SELECT } else { MIST }))
				.on_press(move || open(page.clone(), id.clone()))
				.child(Text(conversation.title.clone()).class("w-full text-sm")),
		);
	}
	list
}

fn new_conversation(page: &Guide) {
	page.draft.set(String::new());
	page.state.update(|s| {
		s.generation += 1;
		s.selected = None;
		forget_device_conversation(s);
		s.listing = false;
		s.messages.clear();
		s.pending = None;
		s.busy = false;
		s.draft_version += 1;
		if !s.uncertain {
			s.status.clear();
		}
	});
}

/// The conversation open now, or the questions to start one. A chosen
/// question moves focus to the message box only when `focus` is given: on a
/// phone that would raise the keyboard over the box it has just filled and
/// the guidance line under it, so there the question stays in view beside
/// Send instead.
fn stream(
	page: &Guide,
	snapshot: &State,
	session_generation: u64,
	focus: Option<FocusRequest>,
	inline: bool,
) -> Element {
	let empty_start =
		snapshot.selected.is_none() && snapshot.pending.is_none() && snapshot.currency.is_some();
	let mut view = View()
		.test_id("guide-stream")
		.class("w-full gap-3.5 min-[900px]:gap-6")
		.class(if empty_start && !inline && snapshot.messages.is_empty() {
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
					.class(tone_class("hover:bg", SELECT))
					.on_press(move || {
						page.draft.set(question.to_owned());
						page.state.update(|s| {
							s.draft_version += 1;
							if s.status == "Type a question first." {
								s.status.clear();
							}
						});
						if let Some(focus) = focus {
							focus.request();
						}
					})
					.child(
						Text(question)
							.class("text-sm font-semibold")
							.class(tone_class("text", crate::theme::INK)),
					),
			);
		}
		view = view.child(
			View()
				.class("w-full flex-row items-start gap-3")
				.child(crate::routes::index::brand_mark("size-12 min-[900px]:size-14 mt-0.5 min-[900px]:mt-1"))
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
		if inline && !snapshot.proposals.is_empty() {
			view = view.child(proposals(page, snapshot, false));
		}
		view = view.child(questions);
	}
	if let Some(currency) = snapshot.currency.clone() {
		let context = ViewContext {
			entity_id: page.entity.clone(),
			currency,
		};
		let answer_page = page.clone();
		let ask = assistant_view::Ask::new(move |text| answer(answer_page.clone(), text));
		for message in snapshot.messages.clone() {
			view = view.child(message_view(
				message,
				&context,
				snapshot.country.as_deref().unwrap_or(""),
				session_generation,
				&ask,
			));
		}
	}
	if let Some(pending) = &snapshot.pending {
		view = view
			.child(
				View()
					.class("max-w-[85%] gap-1 self-end items-end")
					.child(
						Text("You")
							.class("text-[0.8125rem] font-semibold")
							.class(tone_class("text", INK_2)),
					)
					.child(
						View()
							.class("rounded-2xl px-4 py-2.5")
							.class(tone_class("bg", SELECT))
							.child(Text(pending.clone()).class("text-base")),
					),
			)
			.child(calm::status("Money Guide is responding…"));
	}
	let inline_shown_above =
		inline && snapshot.selected.is_none() && snapshot.pending.is_none() && snapshot.currency.is_some() && !snapshot.proposals.is_empty();
	if inline && !inline_shown_above {
		view = view.child(proposals(page, snapshot, false));
	}
	view
}

fn composer(page: &Guide, snapshot: &State, focus: FocusRequest) -> Element {
	let type_page = page.clone();
	let key_page = page.clone();
	let send_page = page.clone();
	let refresh_page = page.clone();
	let draft = page.draft;
	let blocked = if snapshot.currency.is_none() {
		Some("Conversations have not loaded yet.")
	} else if snapshot.uncertain {
		Some("Refresh conversations before sending again.")
	} else if snapshot.busy {
		Some("Wait for the current request to finish.")
	} else {
		None
	};
	let retry = !snapshot.busy
		&& !snapshot.status.is_empty()
		&& snapshot.status != "Type a question first.";
	View()
		.test_id("guide-composer")
		.class("relative w-full shrink-0 pt-2.5 pb-3 max-[899px]:pb-3")
		.class(tone_class("bg", PAPER))
		.child(calm::rule(Rule::Light).class("absolute top-0 left-0"))
		.child(
			View()
				.class("w-full max-w-[44rem] gap-1.5 min-[900px]:gap-2 self-center px-4 min-[600px]:px-6")
				.children((!snapshot.status.is_empty()).then(|| {
					View()
						.class("w-full flex-row flex-wrap items-center gap-x-3")
						.child(Status(snapshot.status.clone()).class("min-w-0 shrink text-sm"))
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
									.class(concat!("h-11 min-h-11 max-h-28 py-2.5 font-[var(--body)]", "!"))
									.value(draft.get_untracked())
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
				.children(snapshot.private.is_some().then(|| {
					Text(PRIVATE_NOTE)
						.test_id("guide-private")
						.class("w-full text-[0.8125rem] font-semibold")
						.class(tone_class("text", crate::theme::INK))
				}))
				.child(
					Text(GUIDANCE)
						.test_id("guide-guidance")
						.class("w-full text-[0.8125rem]")
						.class(tone_class("text", INK_2)),
				),
		)
}

#[component]
pub fn Page(route: &Assistant, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text("The server URL is invalid.");
	};
	if session.signed_out() {
		let nav = navigation.clone();
		return View()
			.class("gap-4 p-6")
			.child(Text("Sign in to open Money Guide."))
			.child(SketchButton("Sign in").on_press(move || nav.replace(Login)));
	}
	let entity = route.entity_id.clone();
	let session_generation = session.generation();
	let state_key = (session_generation, entity.clone());
	let state = remember_keyed(&state_key, State::default);
	let draft = remember_keyed(&state_key, String::new);
	let page = Guide {
		session,
		nav: navigation.clone(),
		entity: entity.clone(),
		state,
		draft,
	};
	let init = page.clone();
	let _started = remember_keyed(&state_key, move || {
		refresh(init);
		true
	});
	let wide = navigation::table_width();
	let beside = navigation::inspector_docks();
	let focus = FocusRequest::new();
	let snapshot = state.get();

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
	let open_title = snapshot
		.selected
		.as_ref()
		.and_then(|id| {
			snapshot
				.conversations
				.iter()
				.find(|item| item.id.as_ref() == Some(id))
		})
		.map_or_else(
			|| {
				if snapshot.selected.as_deref() == Some(DEVICE) {
					"Private conversation".to_owned()
				} else {
					"New conversation".to_owned()
				}
			},
			|item| item.title.clone(),
		);

	let listing = !wide && snapshot.listing;
	let main_content = if listing {
		conversation_list(&page, &snapshot)
	} else {
		stream(
			&page,
			&snapshot,
			session_generation,
			wide.then_some(focus),
			!beside,
		)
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
		View()
			.class("w-full gap-0.5 px-4 pt-1.5 min-[600px]:px-6")
			.child(if listing {
				ledger_layout::quiet_action("Back to chat", Icon::Left)
					.class("self-start")
					.on_press(move || state.update(|s| s.listing = false))
			} else {
				back_to_more(navigation, &route.entity_id)
			})
			.child(
				View()
					.class("w-full flex-row items-center gap-1")
					.child(View().class("min-w-0 flex-1").child(title.clone()))
					.children((!listing).then(|| {
						ledger_layout::icon_button(
							&format!("Conversations ({})", snapshot.conversations.len()),
							Icon::Guide,
						)
						.on_press(move || state.update(|s| s.listing = true))
					}))
					.child(
						ledger_layout::icon_button("New conversation", Icon::Add)
							.on_press(start.clone()),
					),
			)
			.child(
				Text(if listing {
					"Conversations".to_owned()
				} else {
					open_title
				})
				.class("w-full text-sm font-semibold")
				.class(tone_class("text", INK_2)),
			)
	};
	let center = View()
		.class("relative h-full min-h-0 min-w-0 flex-1")
		.child(header)
		.child(
			ScrollView().class("min-h-0 w-full flex-1").child(
				View()
					.class("w-full max-w-[44rem] self-center px-4 py-3 pb-6 min-[900px]:px-6 min-[900px]:py-5 min-[900px]:pb-8")
					.child(main_content),
			),
		)
		.children((!listing).then(|| composer(&page, &snapshot, focus)));

	let mut root = View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full flex-row")
		.class(tone_class("bg", PAPER));
	if wide {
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
						.class(tone_class("text", INK_2)),
				)
				.child(
					ScrollView()
						.class("min-h-0 w-full flex-1")
						.child(conversation_list(&page, &snapshot)),
				),
		);
	}
	root = root.child(center);
	if beside {
		root = root.child(
			View()
				.role(Role::Complementary)
				.aria_label("Suggested changes")
				.class("relative h-full w-[20rem] shrink-0")
				.child(
					View()
						.aria_hidden(true)
						.class("absolute top-0 bottom-0 left-0 w-px")
						.class(tone_class("bg", crate::theme::RULE)),
				)
				.child(
					ScrollView().class("min-h-0 w-full flex-1").child(
						View()
							.class("w-full gap-8 px-5 py-5")
							.child(proposals(&page, &snapshot, true))
							.child(limits()),
					),
				),
		);
	}
	root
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
	use reactive_graph::owner::Owner;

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
				message_view(AgentMessage { id: Some("reply".into()), conversation_id: "conversation".into(), role: "assistant".into(), content: "Here's your plan.".into(), views_json: Some(serde_json::json!([view]).to_string()), citations_json: None, touches_tax_or_investment: false }, &ViewContext { entity_id: "entity".into(), currency: "GBP".into() }, "GB", 1, &ask)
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
