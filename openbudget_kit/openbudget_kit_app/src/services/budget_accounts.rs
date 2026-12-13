//! The account list shared by the budget sidebar and Accounts screen.

use leptoskit::prelude::*;
use openbudget_api_client::Account;

use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session::Session;
use crate::services::tasks;

#[derive(Clone, Default)]
pub(crate) enum AccountsState {
	#[default]
	Initial,
	Loading,
	Ready(Vec<Account>),
	Failed,
}

#[derive(Clone, Copy)]
pub(crate) struct BudgetAccounts(RwSignal<AccountsState>);

impl BudgetAccounts {
	pub(crate) fn for_budget(session: &Session, entity_id: &str) -> Self {
		Self(remember_keyed(
			&(session.generation(), entity_id),
			AccountsState::default,
		))
	}

	pub(crate) fn is_loading(self) -> bool {
		self.0.with(|state| matches!(state, AccountsState::Loading))
	}

	pub(crate) fn state(self) -> AccountsState {
		self.0.get()
	}

	pub(crate) fn ensure(self, session: &Session, navigation: &Navigation, entity_id: &str) {
		if self
			.0
			.with_untracked(|state| matches!(state, AccountsState::Initial))
		{
			self.load(session, navigation, entity_id);
		}
	}

	pub(crate) fn load(self, session: &Session, navigation: &Navigation, entity_id: &str) {
		if self
			.0
			.with_untracked(|state| matches!(state, AccountsState::Loading))
		{
			return;
		}
		self.0.set(AccountsState::Loading);
		let session = session.clone();
		let navigation = navigation.clone();
		let expected = navigation.current();
		let generation = session.generation();
		let entity_id = entity_id.to_owned();
		tasks::spawn(async move {
			let result = session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move { client.list_accounts(&token, &entity_id).await }
				})
				.await;
			if self.0.try_get_untracked().is_none() {
				return;
			}
			if !session.is_signed_in() && navigation.current() == expected {
				crate::navigation::session_ended(&navigation, &session, Login);
				return;
			}
			if session.generation() != generation {
				return;
			}
			self.0.set(match result {
				Ok(accounts) => AccountsState::Ready(accounts),
				Err(_) => AccountsState::Failed,
			});
		});
	}

	/// Reads the accounts again without showing them as loading: their
	/// balances changed behind a screen that already shows them.
	pub(crate) fn refresh(self, session: &Session, entity_id: &str) {
		let session = session.clone();
		let generation = session.generation();
		let entity_id = entity_id.to_owned();
		tasks::spawn(async move {
			let result = session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move { client.list_accounts(&token, &entity_id).await }
				})
				.await;
			if let Ok(accounts) = result
				&& session.generation() == generation
			{
				let _ = self.0.try_set(AccountsState::Ready(accounts));
			}
		});
	}

	/// Reuse the account snapshot a budget tool already fetched.
	pub(crate) fn publish(self, accounts: Vec<Account>) {
		self.0.set(AccountsState::Ready(accounts));
	}

	/// A register refresh may finish after a rename. Update only its working
	/// balance and leave the current account details alone.
	pub(crate) fn sync_balance(self, id: &str, minor: i64) {
		if self.0.try_with_untracked(|state| matches!(state, AccountsState::Ready(rows)
			if rows.iter().any(|row| row.id.as_deref() == Some(id) && row.balance_minor != minor))) != Some(true)
		{
			return;
		}
		let _ = self.0.try_update(|state| {
			if let AccountsState::Ready(rows) = state
				&& let Some(row) = rows.iter_mut().find(|row| row.id.as_deref() == Some(id))
			{
				row.balance_minor = minor;
			}
		});
	}

	pub(crate) fn update(self, account: Account) {
		self.0.update(|state| {
			if let AccountsState::Ready(accounts) = state
				&& let Some(existing) = accounts
					.iter_mut()
					.find(|existing| existing.id == account.id)
			{
				*existing = account;
			}
		});
	}

	pub(crate) fn add(self, account: Account) {
		self.0.update(|state| {
			if let AccountsState::Ready(accounts) = state {
				accounts.push(account);
			}
		});
	}
}
