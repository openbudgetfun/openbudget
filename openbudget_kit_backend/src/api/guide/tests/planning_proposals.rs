//! The guide's goal and preference proposals go through the planning
//! module's own scoped writers, so an applied proposal lands exactly as
//! `goal/save` or `purchase/savePreference` would, and only in the budget it
//! was proposed for.

use axum::http::StatusCode;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentProposal;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::LifeGoal;
use openbudget_db::LifePreference;
use openbudget_db::NewEntityMember;
use serde_json::Value;
use serde_json::json;

use super::support;
use crate::api::guide::tools;
use crate::api::guide::tools::ToolContext;
use crate::api::state::BackendState;

struct Person {
	user: Id<AuthAccount>,
	token: String,
	entity: Entity,
}

async fn person(state: &BackendState, name: &str) -> Person {
	let (user, token) = support::person(state, &format!("{name}-{}@openbudget.test", uuid::Uuid::new_v4().simple())).await;
	let entity = support::entity_row(state, user, name, "individual", "GB").await;
	Person { user, token, entity }
}

async fn tool(state: &BackendState, who: &Person, entity: &Entity, name: &str, args: Value) -> Value {
	let context = ToolContext {
		user_id: who.user,
		entity_id: Some(entity.id),
		conversation_id: None,
		can_propose: true,
	};
	let state = state.clone();
	let name = name.to_owned();
	let out = support::big_stack(async move { tools::call(&state, context, &name, args).await }).await;
	serde_json::from_str(&out).expect("json")
}

/// The planning tests' travel goal: ten trips at `cost` each over a year.
fn travel(title: &str, cost: i64) -> Value {
	json!({"kind": "travel", "title": title, "answers": {"trips": 10, "costPerTrip": cost}, "months": 12})
}

async fn goals(state: &BackendState, entity: &Entity) -> Vec<LifeGoal> {
	let id = entity.id;
	LifeGoal::query().filter(|g| g.entity_id.eq(id)).all(&state.db).await.expect("goals")
}

async fn proposal(state: &BackendState, id: &str) -> AgentProposal {
	let id: Id<AgentProposal> = Id::parse(id).expect("proposal id");
	AgentProposal::query().filter(|p| p.id.eq(id)).one(&state.db).await.expect("proposal")
}

/// Everything about a saved goal but its id, envelope id and clock fields,
/// plus the envelope `goal/save` made for it.
async fn shape(state: &BackendState, goal: &LifeGoal) -> Value {
	let envelope = match goal.envelope_id {
		Some(id) => {
			let row = Envelope::query().filter(|e| e.id.eq(id)).one(&state.db).await.expect("envelope");
			json!({"name": row.name, "entity": row.entity_id.to_string()})
		}
		None => Value::Null,
	};
	json!({
		"entity": goal.entity_id.to_string(),
		"kind": goal.kind,
		"title": goal.title,
		"targetMinor": goal.target_minor,
		"currency": goal.currency_code,
		"targetDate": goal.target_date.date_naive().to_string(),
		"answers": serde_json::from_str::<Value>(&goal.answers_json).expect("answers"),
		"growthBps": goal.growth_bps,
		"envelope": envelope,
	})
}

#[tokio::test]
async fn an_applied_goal_proposal_lands_exactly_as_goal_save() {
	let state = support::state().await;
	let alice = person(&state, "alice").await;
	let eid = alice.entity.id.to_string();

	let saved = support::ok(&state, &alice.token, "/goal/save", json!({"entityId": eid, "request": travel("See 10 countries", 80000)})).await;
	assert!(saved.get("goal").is_some(), "{saved}");

	let proposed = tool(&state, &alice, &alice.entity, "propose_set_goal", travel("See 10 countries", 80000)).await;
	assert_eq!(proposed["status"], "pending", "{proposed}");
	assert_eq!(goals(&state, &alice.entity).await.len(), 1, "a proposal saves nothing");

	let id = proposed["proposalId"].as_str().expect("proposalId");
	let applied = support::ok(&state, &alice.token, "/agent/applyProposal", json!({"proposalId": id})).await;
	assert_eq!(applied["status"], "applied", "{applied}");

	let rows = goals(&state, &alice.entity).await;
	assert_eq!(rows.len(), 2);
	assert!(rows.iter().all(|g| g.envelope_id.is_some()), "both made the goal's envelope");
	assert_eq!(shape(&state, &rows[0]).await, shape(&state, &rows[1]).await);
}

#[tokio::test]
async fn an_applied_preference_proposal_lands_exactly_as_save_preference() {
	let state = support::state().await;
	let alice = person(&state, "alice").await;
	let eid = alice.entity.id.to_string();
	let args = json!({"topic": "home", "statement": "A garden matters more than a short commute.", "importance": 4});

	let mut direct = args.clone();
	direct["entityId"] = json!(eid);
	support::ok(&state, &alice.token, "/purchase/savePreference", direct).await;
	let proposed = tool(&state, &alice, &alice.entity, "propose_remember_preference", args).await;
	let id = proposed["proposalId"].as_str().expect("proposalId");
	support::ok(&state, &alice.token, "/agent/applyProposal", json!({"proposalId": id})).await;

	let entity = alice.entity.id;
	let rows = LifePreference::query().filter(|p| p.entity_id.eq(entity)).all(&state.db).await.expect("preferences");
	assert_eq!(rows.len(), 2);
	let fields = |p: &LifePreference| (p.topic.clone(), p.statement.clone(), p.importance, p.question_key.clone());
	assert_eq!(fields(&rows[0]), fields(&rows[1]));
}

#[tokio::test]
async fn a_goal_proposal_for_another_budget_is_refused() {
	let state = support::state().await;
	let alice = person(&state, "alice").await;
	let bob = person(&state, "bob").await;

	let mut args = travel("Not mine", 80000);
	args["entityId"] = json!(bob.entity.id.to_string());
	let out = tool(&state, &alice, &alice.entity, "propose_set_goal", args).await;
	assert!(out.get("error").is_some(), "{out}");
	let alice_id = alice.user;
	let proposals = AgentProposal::query().filter(|p| p.user_id.eq(alice_id)).count(&state.db).await.expect("count");
	assert_eq!(proposals, 0);
	assert!(goals(&state, &bob.entity).await.is_empty());
}

#[tokio::test]
async fn another_owner_cannot_apply_a_goal_proposal() {
	let state = support::state().await;
	let alice = person(&state, "alice").await;
	let bob = person(&state, "bob").await;
	let proposed = tool(&state, &alice, &alice.entity, "propose_set_goal", travel("Alice's trips", 80000)).await;
	let id = proposed["proposalId"].as_str().expect("proposalId");

	let (status, body) = support::call(&state, &bob.token, "/agent/applyProposal", json!({"proposalId": id})).await;
	assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
	assert_eq!(body["code"], "NotFoundException");
	assert_eq!(proposal(&state, id).await.status, "pending");
	assert!(goals(&state, &alice.entity).await.is_empty());
	assert!(goals(&state, &bob.entity).await.is_empty());
}

#[tokio::test]
async fn a_goal_proposal_is_refused_once_its_proposer_loses_the_budget() {
	let state = support::state().await;
	let alice = person(&state, "alice").await;
	let bob = person(&state, "bob").await;
	// Bob edits Alice's budget, proposes a goal there, then is removed.
	let member = NewEntityMember {
		entity_id: alice.entity.id,
		user_id: bob.user,
		role: "editor".into(),
		invited_by_id: None,
	}
	.insert(&state.db)
	.await
	.expect("member");
	let proposed = tool(&state, &bob, &alice.entity, "propose_set_goal", travel("Bob's idea", 80000)).await;
	let id = proposed["proposalId"].as_str().expect("proposalId").to_owned();
	member.destroy(&state.db).await.expect("remove");
	// As the member-removal RPC does, so the role cache forgets Bob.
	state.invalidate_entity(alice.entity.id);

	let (status, body) = support::call(&state, &bob.token, "/agent/applyProposal", json!({"proposalId": id})).await;
	assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
	assert_eq!(proposal(&state, &id).await.status, "pending");
	assert!(goals(&state, &alice.entity).await.is_empty());
}

#[tokio::test]
async fn a_goal_the_planner_refuses_leaves_the_proposal_pending() {
	let state = support::state().await;
	let alice = person(&state, "alice").await;
	let proposed = tool(&state, &alice, &alice.entity, "propose_set_goal", travel("Trips", 80000)).await;
	let id = proposed["proposalId"].as_str().expect("proposalId").to_owned();
	// The stored request is corrupted after it was proposed: the planner's
	// own validation refuses it, and the claim is handed back.
	let mut row = proposal(&state, &id).await;
	row.payload_json = json!({"request": {"kind": "yacht"}}).to_string();
	row.save(&state.db).await.expect("save");

	let (status, body) = support::call(&state, &alice.token, "/agent/applyProposal", json!({"proposalId": id})).await;
	assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
	assert_eq!(body["code"], "ValidationException");
	assert_eq!(proposal(&state, &id).await.status, "pending");
	assert!(goals(&state, &alice.entity).await.is_empty());
}
