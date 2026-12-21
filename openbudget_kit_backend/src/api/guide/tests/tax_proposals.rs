//! The guide's tax coding proposals are applied through the tax writer, the
//! one the tax screen uses, and only inside the budget they were proposed
//! for. A refusal leaves the proposal pending.

use axum::http::StatusCode;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentProposal;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use serde_json::Value;
use serde_json::json;

use super::support;
use crate::api::guide::proposals;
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

/// One coded line in `who`'s budget, made through the register.
async fn coded_line(state: &BackendState, who: &Person) -> (String, TransactionLine) {
	let envelope = support::envelopes(state, &who.token, &who.entity, &["Office"]).await.remove(0);
	let account = support::account(state, &who.token, &who.entity).await;
	support::transaction(
		state,
		&who.token,
		&account,
		"2026-06-10",
		-5000,
		"Printer paper",
		json!([{"amountMinor": -5000, "envelopeId": envelope, "taxCategoryCode": "gb.ind.employment"}]),
	)
	.await;
	let entity = who.entity.id;
	let header = Transaction::query().filter(|t| t.entity_id.eq(entity)).one(&state.db).await.expect("transaction");
	let line = TransactionLine::query().filter(|l| l.transaction_id.eq(header.id)).one(&state.db).await.expect("line");
	(envelope, line)
}

async fn propose(state: &BackendState, who: &Person, kind: &str, payload: &Value) -> AgentProposal {
	proposals::create(state, who.user, who.entity.id, None, kind, payload, "Tax coding", None).await.expect("proposal")
}

async fn apply(state: &BackendState, who: &Person, proposal: &AgentProposal) -> (StatusCode, Value) {
	support::rpc(state, &who.token, "applyProposal", json!({"proposalId": proposal.id.to_string()})).await
}

async fn status(state: &BackendState, proposal: &AgentProposal) -> String {
	let id = proposal.id;
	AgentProposal::query().filter(|p| p.id.eq(id)).one(&state.db).await.expect("proposal").status
}

async fn line_code(state: &BackendState, line: &TransactionLine) -> Option<String> {
	let id = line.id;
	TransactionLine::query().filter(|l| l.id.eq(id)).one(&state.db).await.expect("line").tax_category_code
}

#[tokio::test]
async fn a_line_tax_proposal_naming_another_budgets_line_is_refused_and_stays_pending() {
	let state = support::state().await;
	let alice = person(&state, "alice").await;
	let bob = person(&state, "bob").await;
	let (_, bobs_line) = coded_line(&state, &bob).await;

	let proposal = propose(
		&state,
		&alice,
		"setTransactionTaxCategory",
		&json!({"entityId": alice.entity.id.to_string(), "transactionLineId": bobs_line.id.to_string(), "code": "gb.ind.property", "reason": "Test"}),
	)
	.await;
	let (code, body) = apply(&state, &alice, &proposal).await;

	assert_eq!(code, StatusCode::NOT_FOUND, "{body}");
	assert_eq!(status(&state, &proposal).await, "pending");
	assert_eq!(line_code(&state, &bobs_line).await.as_deref(), Some("gb.ind.employment"));
}

#[tokio::test]
async fn an_envelope_tax_proposal_naming_another_budgets_envelope_is_refused_and_stays_pending() {
	let state = support::state().await;
	let alice = person(&state, "alice").await;
	let bob = person(&state, "bob").await;
	let bobs_envelope = support::envelopes(&state, &bob.token, &bob.entity, &["Office"]).await.remove(0);

	let proposal = propose(
		&state,
		&alice,
		"setEnvelopeTaxCategory",
		&json!({"entityId": alice.entity.id.to_string(), "envelopeId": bobs_envelope, "code": "gb.ind.property", "reason": "Test"}),
	)
	.await;
	let (code, body) = apply(&state, &alice, &proposal).await;

	assert_eq!(code, StatusCode::NOT_FOUND, "{body}");
	assert_eq!(status(&state, &proposal).await, "pending");
	let id: Id<Envelope> = Id::parse(&bobs_envelope).expect("envelope id");
	let envelope = Envelope::query().filter(|e| e.id.eq(id)).one(&state.db).await.expect("envelope");
	assert_eq!(envelope.tax_category_code, None);
}

#[tokio::test]
async fn a_code_the_tax_writer_refuses_leaves_the_proposal_pending_and_the_line_unchanged() {
	let state = support::state().await;
	let alice = person(&state, "alice").await;
	let (_, line) = coded_line(&state, &alice).await;

	let proposal = propose(
		&state,
		&alice,
		"setTransactionTaxCategory",
		&json!({"entityId": alice.entity.id.to_string(), "transactionLineId": line.id.to_string(), "code": "gb.ind.no_such_category", "reason": "Test"}),
	)
	.await;
	let (code, body) = apply(&state, &alice, &proposal).await;

	assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");
	assert_eq!(body["code"], "ValidationException");
	assert_eq!(status(&state, &proposal).await, "pending");
	assert_eq!(line_code(&state, &line).await.as_deref(), Some("gb.ind.employment"));
}

#[tokio::test]
async fn an_applied_envelope_tax_proposal_lands_as_the_tax_screen_would_set_it() {
	let state = support::state().await;
	let alice = person(&state, "alice").await;
	let mut envelopes = support::envelopes(&state, &alice.token, &alice.entity, &["Office", "Desk"]).await;
	let (proposed, direct) = (envelopes.remove(0), envelopes.remove(0));

	// Setting an envelope's tax category needs the budget's tax profile.
	support::ok(
		&state,
		&alice.token,
		"/tax/saveProfile",
		json!({
			"entityId": alice.entity.id.to_string(),
			"jurisdiction": "GB",
			"entityKind": "individual",
			"profileJson": json!({"entityKind": "individual"}).to_string(),
		}),
	)
	.await;
	support::ok(&state, &alice.token, "/tax/setEnvelopeTaxCategory", json!({"envelopeId": direct, "code": "gb.ind.property"})).await;
	let proposal = propose(
		&state,
		&alice,
		"setEnvelopeTaxCategory",
		&json!({"entityId": alice.entity.id.to_string(), "envelopeId": proposed, "code": "gb.ind.property", "reason": "Test"}),
	)
	.await;
	let (code, body) = apply(&state, &alice, &proposal).await;
	assert_eq!(code, StatusCode::OK, "{body}");
	assert_eq!(body["status"], "applied");

	let code_of = |raw: &str| {
		let id: Id<Envelope> = Id::parse(raw).expect("envelope id");
		let state = state.clone();
		async move { Envelope::query().filter(|e| e.id.eq(id)).one(&state.db).await.expect("envelope").tax_category_code }
	};
	assert_eq!(code_of(&proposed).await, code_of(&direct).await);
	assert_eq!(code_of(&proposed).await.as_deref(), Some("gb.ind.property"));
}
