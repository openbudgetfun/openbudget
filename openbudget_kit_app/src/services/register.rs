//! Shared write boundary for quick spending and the full register.
use std::sync::Arc;

use leptoskit::prelude::*;
use leptoskit::reactive::ArcRwSignal;
use openbudget_api::Account;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::TransactionInput;
use openbudget_api::TransactionView;

use super::budget_accounts::BudgetAccounts;
use super::session::Session;
use super::session::SessionError;
use super::tasks;
use crate::admission;

/// Whether the account can receive a manually recorded transaction.
pub(crate) fn is_writable(account: &Account, entity_id: &str) -> bool {
	account.entity_id == entity_id
		&& account.balance_source == "transactions"
		&& account.closed_at.is_none()
		&& account.id.is_some()
}

/// Whether the account carries a watched wallet's value: an off-budget
/// crypto account valued from what the wallet holds, never from
/// transactions.
pub(crate) fn is_watched_wallet(account: &Account) -> bool {
	account.kind == "crypto" && account.balance_source == "valuations"
}

/// Restoring a deleted transaction is the register's existing Undo operation.
pub(crate) async fn restore_deleted(
	session: &Session,
	generation: u64,
	input: TransactionInput,
) -> Result<TransactionView, SessionError> {
	if session.generation() != generation {
		return Err(SessionError::Changed);
	}

	session
		.request(move |client, token| {
			let input = input.clone();
			async move { client.create_transaction(&token, &input).await }
		})
		.await
}

pub(crate) const UNKNOWN: &str = "Save unconfirmed. Check the latest register before recording anything again. Your draft is kept.";
pub(crate) const CHANGED: &str =
	"Nothing sent. The account, budget or draft changed. Review your entry before saving.";

/// Shared by both entry points for one budget. No transaction payload is kept here.
#[derive(Clone, Default)]
pub(crate) struct Creates(ArcRwSignal<State>);

#[derive(Clone, Default)]
struct State {
	epoch: Arc<()>,
	busy: bool,
	review: Option<String>,
}

impl Creates {
	pub(crate) fn busy(&self) -> bool {
		self.0.with(|state| state.busy)
	}

	/// Capture a single-use intent when rendering, not when a delayed callback runs.
	pub(crate) fn intent(&self, session: &Session, budget: &str) -> Intent {
		Intent {
			gate: self.clone(),
			epoch: self.0.with(|state| state.epoch.clone()),
			generation: session.generation(),
			user: session.account_id(),
			budget: budget.to_owned(),
			owner: session.budget_entity(budget).map(|entity| entity.owner_id),
		}
	}

	pub(crate) fn blocked(&self) -> Option<&'static str> {
		self.0.with(|state| {
			if state.review.is_some() {
				Some(UNKNOWN)
			} else {
				state.busy.then_some("Another transaction is being saved.")
			}
		})
	}

	pub(crate) fn review(&self) -> Option<(String, Arc<()>)> {
		self.0
			.with(|state| Some((state.review.clone()?, state.epoch.clone())))
	}

	/// Only a person reviewing a fresh register can reopen local entry.
	/// This says nothing about any other work held by the host.
	pub(crate) fn reviewed(&self, epoch: &Arc<()>) {
		self.0.update(|state| {
			if state.review.is_some() && Arc::ptr_eq(epoch, &state.epoch) {
				*state = State::default();
			}
		});
	}
}

#[derive(Clone)]
pub(crate) struct Intent {
	gate: Creates,
	epoch: Arc<()>,
	generation: u64,
	user: Option<String>,
	budget: String,
	owner: Option<String>,
}

impl Intent {
	pub(crate) fn is_latest(&self) -> bool {
		self.gate
			.0
			.with_untracked(|state| Arc::ptr_eq(&state.epoch, &self.epoch))
	}

	pub(crate) fn current(&self, session: &Session) -> bool {
		let entity = session.budget_entity(&self.budget);
		session.generation() == self.generation
			&& session.is_signed_in()
			&& self
				.user
				.as_ref()
				.is_some_and(|user| session.is_account(user))
			&& entity
				.as_ref()
				.is_none_or(|e| e.archived_at.is_none() && !e.owner_id.is_empty())
			&& entity.map(|e| e.owner_id) == self.owner
	}

	pub(crate) fn claim(&self, session: &Session) -> Option<Attempt> {
		if !self.current(session) || !self.is_latest() || self.gate.blocked().is_some() {
			return None;
		}
		self.gate.0.set(State {
			busy: true,
			..State::default()
		});
		Some(Attempt {
			intent: self.clone(),
			dispatched: None,
		})
	}
}

pub(crate) struct Attempt {
	intent: Intent,
	dispatched: Option<String>,
}

impl Drop for Attempt {
	fn drop(&mut self) {
		// An interrupted request is also ambiguous. Invalidate callbacks
		// rendered both before admission and while this write was pending.
		self.intent.gate.0.set(State {
			review: self.dispatched.take(),
			..State::default()
		});
	}
}

pub(crate) enum Failure {
	Blocked(&'static str),
	Refused,
	Unknown,
}

/// One new entry, never replayed by credential refresh. Only an unused
/// grant or a known final result may release a live operation token.
pub(crate) async fn save(
	session: &Session,
	mut attempt: Attempt,
	accounts: BudgetAccounts,
	input: &TransactionInput,
	currency: &str,
	active: impl Fn() -> bool,
) -> Result<TransactionView, Failure> {
	let intent = &attempt.intent;
	let ready = || {
		intent.current(session)
			&& active()
			&& accounts
				.current_account(&input.account_id)
				.is_some_and(|account| {
					!input.account_id.is_empty()
						&& is_writable(&account, &intent.budget)
						&& account.currency_code == currency
				})
	};
	if !ready() {
		return Err(Failure::Blocked(CHANGED));
	}
	let permit = match admission::check() {
		Some(check) => check.await.map_err(Failure::Blocked)?,
		None => admission::Permit::disabled(),
	};
	if !ready() {
		tasks::spawn(permit.settle());
		return Err(Failure::Blocked(CHANGED));
	}
	let result = session
		.request_once(intent.generation, |client, token| {
			attempt.dispatched = Some(input.account_id.clone());
			async move { client.create_transaction(&token, input).await }
		})
		.await;
	let outcome = if attempt.dispatched.is_none() {
		Err(Failure::Blocked(CHANGED))
	} else if !intent.current(session) {
		return Err(Failure::Unknown);
	} else {
		match result {
			Ok(view) if matches_input(&view, input, currency) => Ok(view),
			Err(SessionError::Request(Error::Server { status: 401, .. })) => Err(Failure::Blocked(
				"Not saved. Sign in again and review your draft.",
			)),
			Err(SessionError::Request(
				Error::Server {
					status: 403 | 422, ..
				}
				| Error::Server {
					status: 400,
					exception:
						Some(
							ServerException::Validation
							| ServerException::AuthenticationRequired
							| ServerException::Forbidden,
						),
				},
			)) => Err(Failure::Refused),
			_ => return Err(Failure::Unknown),
		}
	};
	attempt.dispatched = None;
	tasks::spawn(permit.settle());
	outcome
}

fn matches_input(view: &TransactionView, input: &TransactionInput, currency: &str) -> bool {
	let row = &view.transaction;
	row.id
		.as_deref()
		.is_some_and(|id| !id.trim().is_empty() && id != "new-entry")
		&& row.account_id == input.account_id
		&& view.account_currency_code == currency
		&& row.amount_minor == input.amount_minor
		&& chrono::DateTime::parse_from_rfc3339(&input.date).is_ok_and(|date| {
			chrono::DateTime::parse_from_rfc3339(&row.date).is_ok_and(|saved| saved == date)
		}) && row.description.as_deref() == Some(input.description.as_str())
		&& view.transfer_peer.is_none()
		&& row
			.kind
			.is_none_or(|kind| kind == openbudget_api::TransactionKind::Standard)
		&& input
			.payee_id
			.as_ref()
			.is_none_or(|id| row.payee_id.as_ref() == Some(id))
		&& input.memo == row.memo
		&& if input.lines.is_empty() {
			view.lines.is_empty()
				|| (view.lines.len() == 1
					&& view.lines[0].amount_minor == Some(input.amount_minor)
					&& view.lines[0].envelope_id.is_none())
		} else {
			view.lines.len() == input.lines.len()
				&& view.lines.iter().zip(&input.lines).all(|(saved, line)| {
					saved.amount_minor == Some(line.amount_minor)
						&& saved.envelope_id == line.envelope_id
				})
		}
}

#[cfg(test)]
mod transaction_create {
	use serde_json::json;

	use super::*;

	#[test]
	fn a_decodable_success_must_match_the_submitted_row_and_lines() {
		let input = TransactionInput::new(
			"bank".into(),
			"2026-12-02T00:00:00.000Z".into(),
			-123,
			"Tea".into(),
			vec![openbudget_api::TransactionLineInput::new(
				-123,
				Some("food".into()),
			)],
		);
		let mut response = json!({
			"transaction":{"id":"recorded","accountId":"bank","amountMinor":-123,
				"description":"Tea","date":"2026-12-02T00:00:00+00:00"},
			"accountCurrencyCode":"GBP","accountName":"Everyday"
		});
		let missing_lines = serde_json::from_value(response.clone()).unwrap();
		assert!(!matches_input(&missing_lines, &input, "GBP"));
		response["lines"] = json!([{"amountMinor":-123,"envelopeId":"food"}]);
		let mut view: TransactionView = serde_json::from_value(response).unwrap();
		assert!(matches_input(&view, &input, "GBP"));
		assert!(!matches_input(&view, &input, "EUR"));
		view.transaction.account_id = "different".into();
		assert!(!matches_input(&view, &input, "GBP"));
		view.transaction.account_id = input.account_id.clone();
		view.lines[0].amount_minor = Some(123);
		assert!(!matches_input(&view, &input, "GBP"));
		view.lines[0].amount_minor = Some(-123);
		view.lines[0].envelope_id = Some("travel".into());
		assert!(!matches_input(&view, &input, "GBP"));
		view.lines[0].envelope_id = Some("food".into());
		view.transaction.id = None;
		assert!(!matches_input(&view, &input, "GBP"));
	}
}
