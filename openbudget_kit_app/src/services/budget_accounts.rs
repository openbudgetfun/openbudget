//! The account list shared by the budget sidebar and Accounts screen.

use leptoskit::prelude::*;
use crate::remember_keyed;
use openbudget_api::Account;

use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::live;
use crate::services::live::Area;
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
pub(crate) struct BudgetAccounts {
	list: RwSignal<AccountsState>,
	/// How the budget stood when the list was last asked for, once the server
	/// has said how it stands.
	asked_at: RwSignal<Option<live::Stamp>>,
}

impl BudgetAccounts {
	pub(crate) fn for_budget(session: &Session, entity_id: &str) -> Self {
		let key = (session.generation(), entity_id);
		Self {
			list: remember_keyed(&key, AccountsState::default),
			asked_at: remember_keyed(&key, || None),
		}
	}

	pub(crate) fn is_loading(self) -> bool {
		self.list.with(|state| matches!(state, AccountsState::Loading))
	}

	pub(crate) fn state(self) -> AccountsState {
		self.list.get()
	}

	/// A deferred save must fail closed if its account list has been disposed.
	pub(crate) fn current_account(self, id: &str) -> Option<Account> {
		let AccountsState::Ready(accounts) = self.list.try_get_untracked()? else {
			return None;
		};
		accounts.into_iter().find(|a| a.id.as_deref() == Some(id))
	}

	pub(crate) fn ensure(self, session: &Session, navigation: &Navigation, entity_id: &str) {
		if self
			.list
			.with_untracked(|state| matches!(state, AccountsState::Initial))
		{
			self.load(session, navigation, entity_id);
		}
	}

	pub(crate) fn load(self, session: &Session, navigation: &Navigation, entity_id: &str) {
		if self
			.list
			.with_untracked(|state| matches!(state, AccountsState::Loading))
		{
			return;
		}
		self.list.set(AccountsState::Loading);
		self.asked_at.set(live::now(entity_id, Area::Accounts));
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
			if self.list.try_get_untracked().is_none() {
				return;
			}
			if !session.is_signed_in() && navigation.current() == expected {
				crate::navigation::session_ended(&navigation, &session, Login);
				return;
			}
			if session.generation() != generation {
				return;
			}
			self.list.set(match result {
				Ok(accounts) => AccountsState::Ready(accounts),
				Err(_) => AccountsState::Failed,
			});
		});
	}

	/// Reads the accounts again when the budget has changed since they were
	/// asked for, whichever screen was open then. The list outlives the
	/// screens that show it, so what a screen has seen says nothing about it.
	pub(crate) fn keep_up(self, session: &Session, entity_id: &str) {
		let now = live::now(entity_id, Area::Accounts);
		let read = self
			.list
			.with_untracked(|state| matches!(state, AccountsState::Ready(_)));
		if read && now.is_some() && now != self.asked_at.get_untracked() {
			self.refresh(session, entity_id);
		}
	}

	/// Reads the accounts again without showing them as loading: their
	/// balances changed behind a screen that already shows them.
	pub(crate) fn refresh(self, session: &Session, entity_id: &str) {
		self.asked_at.set(live::now(entity_id, Area::Accounts));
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
				let _ = self.list.try_set(AccountsState::Ready(accounts));
			}
		});
	}

	/// Reuse the account snapshot a budget tool already fetched.
	pub(crate) fn publish(self, accounts: Vec<Account>) {
		self.list.set(AccountsState::Ready(accounts));
	}

	pub(crate) fn update(self, account: Account) {
		self.list.update(|state| {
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
		self.list.update(|state| {
			if let AccountsState::Ready(accounts) = state {
				accounts.push(account);
			}
		});
	}
}
