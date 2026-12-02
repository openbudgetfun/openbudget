//! Money Guide conversation for one entity.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::AgentConversation;
use openbudget_serverpod_client::AgentMessage;
use serde_json::Value;

use crate::components::assistant_view;
use crate::components::assistant_view::ViewContext;
use crate::components::calm;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::sketch_input;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Assistant {
	pub entity_id: String,
}

#[derive(Clone, Default)]
struct State {
	currency: Option<String>,
	country: Option<String>,
	conversations: Vec<AgentConversation>,
	selected: Option<String>,
	messages: Vec<AgentMessage>,
	draft: String,
	status: String,
	busy: bool,
	uncertain: bool,
	generation: u64,
}
fn current(nav: &Navigation, entity: &str, state: RwSignal<State>, generation: u64) -> bool {
	let active = nav.current()
		== crate::routes::Route::Assistant(Assistant {
			entity_id: entity.into(),
		})
		&& state.get().generation == generation;
	if !active && state.get().generation == generation {
		state.update(|s| {
			s.busy = false;
			s.uncertain = true;
			s.status = "Request interrupted. Refresh conversations to continue.".into();
		});
	}
	active
}
fn refresh(session: session::Session, nav: Navigation, entity: String, state: RwSignal<State>) {
	if state.get().busy {
		return;
	}
	state.update(|s| {
		s.busy = true;
		s.status = "Loading conversations…".into();
		s.generation += 1;
	});
	let generation = state.get().generation;
	let account_generation = session.generation();
	tasks::spawn(async move {
		let entities = session
			.request(|client, token| async move { client.list_entities(&token, None).await })
			.await;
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
		if session.generation() != account_generation || !current(&nav, &entity, state, generation)
		{
			return;
		}
		state.update(|s| {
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
				}
				_ => {
					s.currency = None;
					s.country = None;
					s.conversations.clear();
					s.messages.clear();
					s.selected = None;
					s.status = "Could not load conversations. Try again.".into();
				}
			}
		});
	});
}
fn open(
	session: session::Session,
	nav: Navigation,
	entity: String,
	conversation: String,
	state: RwSignal<State>,
) {
	if state.get().busy {
		return;
	}
	state.update(|s| {
		s.generation += 1;
		s.busy = true;
		s.selected = Some(conversation.clone());
		s.messages.clear();
		s.status = "Loading messages…".into();
	});
	let generation = state.get().generation;
	let account_generation = session.generation();
	tasks::spawn(async move {
		let id = conversation.clone();
		let result = session
			.request(move |client, token| {
				let id = id.clone();
				async move { client.agent_messages(&token, &id).await }
			})
			.await;
		let id = entity.clone();
		let conversations = session
			.request(move |client, token| {
				let id = id.clone();
				async move { client.agent_conversations(&token, &id).await }
			})
			.await;
		if session.generation() != account_generation || !current(&nav, &entity, state, generation)
		{
			return;
		}
		state.update(|s| {
			s.busy = false;
			match result {
				Ok(messages) if messages.iter().all(|m| m.conversation_id == conversation) => {
					s.messages = messages;
					s.status.clear();
					if let Ok(items) = conversations {
						if items.iter().all(|item| item.entity_id == entity) {
							s.conversations = items;
						}
					}
				}
				_ => {
					s.status =
						"Could not load messages. Try opening this conversation again.".into()
				}
			}
		});
	});
}
fn send(session: session::Session, nav: Navigation, entity: String, state: RwSignal<State>) {
	let s = state.get();
	let message = s.draft.trim().to_owned();
	if s.busy || s.uncertain || s.currency.is_none() || message.is_empty() {
		return;
	}
	let selected = s.selected;
	state.update(|s| {
		s.generation += 1;
		s.busy = true;
		s.status = "Money Guide is responding…".into();
	});
	let generation = state.get().generation;
	let account_generation = session.generation();
	tasks::spawn(async move {
		let id = entity.clone();
		let result = session
			.request(move |client, token| {
				let id = id.clone();
				let selected = selected.clone();
				let message = message.clone();
				async move {
					client
						.agent_chat(&token, &id, selected.as_deref(), &message)
						.await
				}
			})
			.await;
		if session.generation() != account_generation || !current(&nav, &entity, state, generation)
		{
			return;
		}
		state.update(|s| s.busy = false);
		match result {
			Ok(conversation) => {
				state.update(|s| s.draft.clear());
				open(session, nav, entity, conversation, state);
			}
			Err(_) => state.update(|s| {
				s.uncertain = true;
				s.status = "Could not confirm the reply. Refresh conversations before sending again; your message may have been saved.".into();
			}),
		}
	});
}
fn message_view(
	message: AgentMessage,
	context: &ViewContext,
	country: &str,
	session_generation: u64,
) -> Element {
	let assistant = message.role == "assistant";
	let reply_key = message.id.clone().map(|id| {
		format!(
			"{}:{}:{}:{}",
			session_generation, context.entity_id, message.conversation_id, id
		)
	});
	let mut card = View()
		.class("gap-2")
		.child(Text(if assistant { "Money Guide" } else { "You" }).class("font-semibold"))
		.child(Text(message.content));
	if assistant {
		if let Some(views) = message
			.views_json
			.and_then(|json| serde_json::from_str::<Vec<Value>>(&json).ok())
		{
			if views.len() <= 3 {
				for (index, view) in views.into_iter().enumerate() {
					if let (Some(view), Some(key)) =
						(assistant_view::validate(&view, context), &reply_key)
					{
						card = card.child(assistant_view::render(view, &format!("{key}:{index}")));
					}
				}
			}
		}
		if let Some(citations) = message
			.citations_json
			.and_then(|json| serde_json::from_str::<Vec<Value>>(&json).ok())
		{
			if !citations.is_empty() {
				card = card.child(Text("Sources").class(crate::theme::DISPLAY));
			}
			for citation in citations.iter().take(50) {
				if let (Some(key), Some(title), Some(url)) = (
					citation.get("key").and_then(Value::as_str),
					citation.get("title").and_then(Value::as_str),
					citation.get("url").and_then(Value::as_str),
				) {
					card = card.child(Text(format!("[{key}] {title} — {url}")));
				}
			}
		}
		if message.touches_tax_or_investment {
			let disclosure = match country {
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
			};
			card = card.child(Text(disclosure));
		}
	}
	card.class("pb-4").child(crate::components::calm::row_rule(
		crate::components::calm::Rule::Light,
	))
}
#[component]
pub fn Page(route: &Assistant, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text("The server URL is invalid.");
	};
	if !session.is_signed_in() {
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
	let init_session = session.clone();
	let init_nav = navigation.clone();
	let init_entity = entity.clone();
	let _started = remember_keyed(&state_key, move || {
		refresh(init_session, init_nav, init_entity, state);
		true
	});
	let snapshot = state.get();
	let mut history = View().class("gap-2");
	for conversation in snapshot.conversations {
		if let Some(id) = conversation.id {
			let session = session.clone();
			let nav = navigation.clone();
			let entity = entity.clone();
			history = history.child(
				calm::navigation_row(conversation.title)
					.enabled(!snapshot.busy)
					.on_press(move || {
						open(
							session.clone(),
							nav.clone(),
							entity.clone(),
							id.clone(),
							state,
						)
					}),
			);
		}
	}
	let mut messages = View().class("gap-3");
	if let Some(currency) = snapshot.currency {
		let context = ViewContext {
			entity_id: entity.clone(),
			currency,
		};
		for message in snapshot.messages {
			messages = messages.child(message_view(
				message,
				&context,
				snapshot.country.as_deref().unwrap_or(""),
				session_generation,
			));
		}
	}
	let send_session = session.clone();
	let send_nav = navigation.clone();
	let send_entity = entity.clone();
	let refresh_session = session;
	let refresh_nav = navigation.clone();
	let refresh_entity = entity.clone();
	let plan = navigation.clone();
	let retry = !snapshot.busy && !snapshot.status.is_empty();
	calm::page(
		Some(calm::action("‹ Plan").on_press(move || {
			plan.navigate(Plan {
				entity_id: entity.clone(),
			})
		})),
		None,
		"Money Guide",
		View()
			.class("gap-4")
			.child(Text(
				"Ask about your money and return to earlier conversations.",
			))
			.child(calm::section_heading("Conversations"))
			.child(history)
			.child(
				calm::action("New conversation")
					.enabled(!snapshot.busy)
					.on_press(move || {
						state.update(|s| {
							s.generation += 1;
							s.selected = None;
							s.messages.clear();
							s.draft.clear();
							s.status.clear();
						})
					}),
			)
			.children(retry.then(|| {
				calm::action("Refresh conversations")
					.enabled(!snapshot.busy)
					.on_press(move || {
						refresh(
							refresh_session.clone(),
							refresh_nav.clone(),
							refresh_entity.clone(),
							state,
						)
					})
			}))
			.child(messages)
			.child(Status(snapshot.status))
			.child(Text("Message Money Guide").class("font-semibold"))
			.child(sketch_input(
				TextArea()
					.aria_label("Message Money Guide")
					.value(snapshot.draft)
					.on_change(move |value| state.update(|s| s.draft = value.to_owned())),
			))
			.child(
				SketchPrimary("Send")
					.enabled(!snapshot.busy && !snapshot.uncertain)
					.on_press(move || {
						send(
							send_session.clone(),
							send_nav.clone(),
							send_entity.clone(),
							state,
						)
					}),
			),
	)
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
			let mut tester = WidgetTester::new(move || screen.build(|| {
				let view = serde_json::json!({"version":1,"dataset":"envelope_funding","source":{"type":"budget_month","entityId":"entity"},"period":{"month":202611},"currencyCode":"GBP","documentTrust":"model","fields":["assignedMinor"],"truncated":false,"textFallback":"Groceries: assigned £50.00.","document":"<Var name=\"extra\" value={0} />\n\n<Stepper bind=\"extra\" min={0} max={2} step={1} label=\"Extra\" />\n\nHypothetical extra: {extra}\n","data":{"envelopes":[{"id":"1","name":"Groceries","assignedMinor":"5000","assignedDisplay":"£50.00"}]}});
				message_view(AgentMessage { id: Some("reply".into()), conversation_id: "conversation".into(), role: "assistant".into(), content: "Here's your plan.".into(), views_json: Some(serde_json::json!([view]).to_string()), citations_json: None, touches_tax_or_investment: false }, &ViewContext { entity_id: "entity".into(), currency: "GBP".into() }, "GB", 1)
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
