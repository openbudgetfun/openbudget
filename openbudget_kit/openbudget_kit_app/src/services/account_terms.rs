//! The products and agreed terms of a budget's accounts, read once for the
//! accounts screen: the account panels, the debts list and the payoff
//! planner share them.

use std::collections::HashMap;

use leptoskit::prelude::*;
use openbudget_serverpod_client::AccountTerms;

use crate::services::session::Session;
use crate::services::tasks;

#[derive(Clone, Default)]
pub(crate) enum TermsState {
	#[default]
	Initial,
	Loading,
	/// Each account's terms, by account id. An account without terms is
	/// missing.
	Ready(HashMap<String, AccountTerms>),
	Failed,
}

#[derive(Clone, Copy)]
pub(crate) struct BudgetTerms(RwSignal<TermsState>);

#[cfg(test)]
thread_local! {
	static READS_IN_TESTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Lets this thread's screen tests read terms. The screens' older tests
/// answer every request they expect, so terms are read only where a test
/// asks for them.
#[cfg(test)]
pub(crate) fn read_in_tests() {
	READS_IN_TESTS.with(|reads| reads.set(true));
}

pub(crate) fn reads() -> bool {
	#[cfg(test)]
	{
		READS_IN_TESTS.with(std::cell::Cell::get)
	}
	#[cfg(not(test))]
	{
		true
	}
}

impl BudgetTerms {
	pub(crate) fn for_budget(session: &Session, entity_id: &str) -> Self {
		Self(remember_keyed(
			&(session.generation(), entity_id, "terms"),
			TermsState::default,
		))
	}

	pub(crate) fn state(self) -> TermsState {
		self.0.get()
	}

	/// The stored terms of one account, once they have arrived.
	pub(crate) fn get(self, account_id: &str) -> Option<AccountTerms> {
		self.0.with(|state| match state {
			TermsState::Ready(terms) => terms.get(account_id).cloned(),
			_ => None,
		})
	}

	pub(crate) fn ready(self) -> HashMap<String, AccountTerms> {
		self.0.with(|state| match state {
			TermsState::Ready(terms) => terms.clone(),
			_ => HashMap::new(),
		})
	}

	pub(crate) fn ensure(self, session: &Session, entity_id: &str) {
		if reads()
			&& self
				.0
				.with_untracked(|state| matches!(state, TermsState::Initial))
		{
			self.load(session, entity_id);
		}
	}

	pub(crate) fn load(self, session: &Session, entity_id: &str) {
		self.0.set(TermsState::Loading);
		let session = session.clone();
		let generation = session.generation();
		let entity_id = entity_id.to_owned();
		tasks::spawn(async move {
			let result = session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move { client.list_account_terms(&token, &entity_id).await }
				})
				.await;
			if session.generation() != generation {
				return;
			}
			let _ = self.0.try_set(match result {
				Ok(list) => TermsState::Ready(
					list.into_iter()
						.map(|terms| (terms.account_id.clone(), terms))
						.collect(),
				),
				Err(_) => TermsState::Failed,
			});
		});
	}

	/// Keeps what a save returned, or forgets cleared terms.
	pub(crate) fn put(self, account_id: &str, terms: Option<AccountTerms>) {
		self.0.update(|state| {
			if !matches!(state, TermsState::Ready(_)) {
				*state = TermsState::Ready(HashMap::new());
			}
			if let TermsState::Ready(map) = state {
				match terms {
					Some(terms) => {
						map.insert(account_id.to_owned(), terms);
					}
					None => {
						map.remove(account_id);
					}
				}
			}
		});
	}
}
