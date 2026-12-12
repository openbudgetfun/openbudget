//! Per-app authentication and rotating session persistence.

pub(crate) mod hint;
mod lifecycle;
#[cfg(test)]
mod persistence_tests;
mod store;

use std::collections::HashMap;
use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::sync::Mutex;

use openbudget_serverpod_client::AuthSuccess;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::ServerException;
use leptoskit::reactive::signal::ArcRwSignal;
use leptoskit::reactive::traits::Get;
use leptoskit::reactive::traits::Set;
use leptoskit::reactive::traits::Update;
use leptoskit::reactive::traits::With;
use leptoskit::reactive::traits::WithUntracked;

use self::lifecycle::Credentials;
#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
pub(crate) use self::lifecycle::Restoration;
use self::lifecycle::SavedLogin;
use self::lifecycle::now_ms;
use self::store::NativeAccess;
use self::store::Record;
use self::store::Secret;
use self::store::Store;
use self::store::StoreError;

/// Gets the session installed for this application tree.
pub fn current() -> Option<Session> {
	leptoskit::reactive::owner::use_context::<SessionContext>().and_then(|context| context.0.ok())
}

#[derive(Clone)]
struct SessionContext(Result<Session, SetupError>);

#[derive(Clone, Copy)]
pub(crate) enum SetupError {
	InvalidUrl,
	Unavailable,
}

pub(crate) fn create(restoring: bool) -> Result<Session, SetupError> {
	super::client()
		.map(|client| {
			if restoring {
				Session::with_store(client, Store::host(), true)
			} else {
				Session::new(client)
			}
		})
		.map_err(|error| {
			match error {
				Error::InvalidUrl => SetupError::InvalidUrl,
				_ => SetupError::Unavailable,
			}
		})
}

/// Describes why the session cannot be used without exposing configuration details.
pub fn unavailable_message() -> &'static str {
	match leptoskit::reactive::owner::use_context::<SessionContext>() {
		Some(SessionContext(Err(SetupError::InvalidUrl))) => "The server configuration is invalid.",
		Some(SessionContext(Err(SetupError::Unavailable))) => "The network service is unavailable.",
		_ => "The application session is unavailable.",
	}
}

pub(crate) fn install(session: Result<Session, SetupError>) {
	leptoskit::reactive::owner::provide_context(SessionContext(session));
}

#[derive(Clone)]
pub struct Session {
	client: Client,
	state: Arc<Mutex<State>>,
	refresh: Arc<futures::lock::Mutex<()>>,
	store: Store,
	pub(crate) keep_signed_in: ArcRwSignal<bool>,
	logout_notice: ArcRwSignal<Option<&'static str>>,
	restoring: ArcRwSignal<bool>,
	memory_only: ArcRwSignal<bool>,
	entities: ArcRwSignal<HashMap<String, Entity>>,
	/// True from the moment a refresh is refused until someone signs in or
	/// out: the sign-in sheet opens over the screen while it is.
	expired: ArcRwSignal<bool>,
	/// The email typed on the sign-in, registration or reset screen, so
	/// moving between them keeps it.
	pub(crate) entry_email: ArcRwSignal<String>,
	pub(crate) sidebar_collapsed: ArcRwSignal<bool>,
	pub(crate) register_memory: crate::components::account_register::RegisterMemory,
	pub(crate) books_memory: crate::services::books::BooksMemory,
	pub(crate) plan_history: crate::components::plan_money::SessionHistory,
	/// The answers to an unfinished budget setup, and the welcome sketch.
	pub(crate) setup: crate::services::setup::SetupMemory,
	/// The file door: a file held over the window, and what it offers.
	pub(crate) door: crate::components::intake::Door,
	/// Jot: what is written on its line, and what it last did.
	pub(crate) jot: crate::components::jot::Jot,
}

#[derive(Default)]
struct State {
	generation: u64,
	credentials: Option<Credentials>,
	binding: Option<SavedLogin>,
	identity: Option<String>,
	/// The address this account signed in with, which no endpoint returns.
	email: Option<String>,
	journal_creates: HashSet<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
	#[error("sign in to continue")]
	SignedOut,
	#[error("session changed while the request was running")]
	Changed,
	#[error(transparent)]
	Request(#[from] Error),
}

impl Session {
	pub fn new(client: Client) -> Self {
		Self::with_store(client, Store::memory(), false)
	}

	fn with_store(client: Client, store: Store, restoring: bool) -> Self {
		Self {
			memory_only: ArcRwSignal::new(!store.persistent()),
			store,
			keep_signed_in: ArcRwSignal::new(true),
			logout_notice: ArcRwSignal::new(None),
			restoring: ArcRwSignal::new(restoring),
			client,
			state: Arc::new(Mutex::new(State::default())),
			refresh: Arc::new(futures::lock::Mutex::new(())),
			entities: ArcRwSignal::new(HashMap::new()),
			expired: ArcRwSignal::new(false),
			entry_email: ArcRwSignal::new(String::new()),
			sidebar_collapsed: ArcRwSignal::new(false),
			plan_history: crate::components::plan_money::SessionHistory::default(),
			register_memory: crate::components::account_register::RegisterMemory::default(),
			books_memory: crate::services::books::BooksMemory::default(),
			setup: crate::services::setup::SetupMemory::default(),
			door: crate::components::intake::Door::default(),
			jot: crate::components::jot::Jot::default(),
		}
	}

	/// The unauthenticated client, for login and registration only.
	pub fn client(&self) -> &Client {
		&self.client
	}

	/// The latest metadata received through the existing budget reads.
	pub(crate) fn budget_entity(&self, entity_id: &str) -> Option<Entity> {
		self.entities
			.with(|entities| entities.get(entity_id).cloned())
	}

	/// The IDs of the budgets read so far in this session.
	pub(crate) fn remembered_entity_ids(&self) -> Vec<String> {
		self.entities
			.with_untracked(|entities| entities.keys().cloned().collect())
	}

	pub(crate) fn remember_entities(&self, entities: impl IntoIterator<Item = Entity>) {
		self.entities.update(|known| {
			known.extend(
				entities
					.into_iter()
					.filter_map(|entity| Some((entity.id.clone()?, entity))),
			);
		});
	}

	pub fn is_signed_in(&self) -> bool {
		self.state
			.lock()
			.expect("session lock poisoned")
			.credentials
			.is_some()
	}

	pub(crate) fn credentials_expired(&self) -> bool {
		let state = self.state.lock().expect("session lock poisoned");
		state.credentials.is_none() && state.identity.is_some()
	}

	/// Whether nobody is signed in at all. An expired session is not signed
	/// out: its screen stays, under the sign-in sheet.
	pub(crate) fn signed_out(&self) -> bool {
		let state = self.state.lock().expect("session lock poisoned");
		state.credentials.is_none() && state.identity.is_none()
	}

	/// Whether the session has ended without anyone signing out, read as a
	/// signal so the sign-in sheet can open over whatever is on screen.
	pub(crate) fn expired(&self) -> bool {
		self.expired.get()
	}

	/// Whether `user` is the account this session last belonged to, so an
	/// expired session resumes only for the same person.
	pub(crate) fn is_account(&self, user: &str) -> bool {
		self.state
			.lock()
			.expect("session lock poisoned")
			.identity
			.as_deref()
			== Some(user)
	}

	/// Keeps the address the signed-in account used, for Settings to show.
	pub(crate) fn remember_email(&self, email: &str) {
		let mut state = self.state.lock().expect("session lock poisoned");
		if state.credentials.is_some() {
			state.email = Some(email.trim().to_owned());
		}
	}

	/// The address the signed-in account used, when this session saw it.
	pub(crate) fn email(&self) -> Option<String> {
		let state = self.state.lock().expect("session lock poisoned");
		state.credentials.as_ref().and(state.email.clone())
	}

	/// Changes whenever the signed-in account is replaced or removed.
	pub fn generation(&self) -> u64 {
		self.state.lock().expect("session lock poisoned").generation
	}

	/// Replaces the session and invalidates all requests made under the old one.
	pub fn sign_in(&self, credentials: AuthSuccess) {
		self.accept(credentials.into(), None);
	}

	fn accept(&self, credentials: Credentials, binding: Option<SavedLogin>) {
		SavedLogin::note(binding.as_ref());
		let (switched, reauthenticated) = {
			let mut state = self.state.lock().expect("session lock poisoned");
			let switched = state
				.identity
				.as_ref()
				.is_some_and(|user| user != &credentials.auth_user_id);
			let reauthenticated =
				state.credentials.is_none() && state.identity.is_some() && !switched;
			state.generation = state.generation.wrapping_add(1);
			if switched {
				state.email = None;
			}
			state.identity = Some(credentials.auth_user_id.clone());
			state.credentials = Some(credentials);
			state.binding = binding;
			state.journal_creates.clear();
			(switched, reauthenticated)
		};
		if switched {
			self.books_memory.clear();
			self.register_memory.clear();
			self.setup.clear();
			self.entry_email.set(String::new());
		} else if reauthenticated {
			self.register_memory.keep_drafts_after_expiry();
		}
		self.entities.set(HashMap::new());
		self.door.clear();
		self.jot.clear();
		self.sidebar_collapsed.set(false);
		self.plan_history.clear();
		self.expired.set(false);
		self.logout_notice.set(None);
	}

	/// Reserves the create slot through both an in-flight request and an
	/// unknown outcome. The API supplies the ID only after it creates the draft.
	pub(crate) fn begin_journal_create(&self, generation: u64, entity_id: &str) -> bool {
		let mut state = self.state.lock().expect("session lock poisoned");
		state.generation == generation
			&& state.credentials.is_some()
			&& state.journal_creates.insert(entity_id.to_owned())
	}

	pub(crate) fn journal_create_blocked(&self, generation: u64, entity_id: &str) -> bool {
		let state = self.state.lock().expect("session lock poisoned");
		state.generation == generation && state.journal_creates.contains(entity_id)
	}

	pub(crate) fn finish_journal_create(&self, generation: u64, entity_id: &str) {
		let mut state = self.state.lock().expect("session lock poisoned");
		if state.generation == generation {
			state.journal_creates.remove(entity_id);
		}
	}

	/// Sends an operation once for the given session. A later read can refresh
	/// credentials without replaying a mutation whose outcome may be unknown.
	pub(crate) async fn request_once<T, F, Fut>(
		&self,
		generation: u64,
		operation: F,
	) -> Result<T, SessionError>
	where
		F: FnOnce(Client, String) -> Fut,
		Fut: Future<Output = Result<T, Error>>,
	{
		let token = {
			let state = self.state.lock().expect("session lock poisoned");
			if state.generation != generation {
				return Err(SessionError::Changed);
			}
			let credentials = state.credentials.as_ref().ok_or(SessionError::SignedOut)?;
			credentials.token.clone()
		};
		let result = operation(self.client.clone(), token.into_wire()).await;
		self.ensure_current(generation)?;
		result.map_err(Into::into)
	}

	/// Runs an authenticated operation, refreshing once after an HTTP 401.
	/// A response from a prior session can never be applied to a new one.
	pub async fn request<T, F, Fut>(&self, operation: F) -> Result<T, SessionError>
	where
		F: Fn(Client, String) -> Fut,
		Fut: Future<Output = Result<T, Error>>,
	{
		let (generation, credentials) = {
			let state = self.state.lock().expect("session lock poisoned");
			(
				state.generation,
				state.credentials.clone().ok_or(SessionError::SignedOut)?,
			)
		};
		let result = operation(self.client.clone(), credentials.token.clone().into_wire()).await;
		self.ensure_current(generation)?;
		if !matches!(result, Err(Error::Server { status: 401, .. })) {
			return result.map_err(Into::into);
		}

		let _refresh = self.refresh.lock().await;
		let (current, binding) = self.authenticated(generation)?;
		let current = if current.token == credentials.token {
			self.renew(generation, current, binding.clone()).await?
		} else {
			current
		};
		let result = operation(self.client.clone(), current.token.into_wire()).await;
		self.ensure_current(generation)?;
		if matches!(result, Err(Error::Server { status: 401, .. })) {
			let _ = self.clear_saved(binding).await;
			self.expire(generation);
			return Err(SessionError::SignedOut);
		}
		result.map_err(Into::into)
	}

	fn ensure_current(&self, generation: u64) -> Result<(), SessionError> {
		let state = self.state.lock().expect("session lock poisoned");
		if state.generation == generation && state.credentials.is_some() {
			Ok(())
		} else {
			Err(SessionError::Changed)
		}
	}

	fn expire(&self, generation: u64) {
		let expired = {
			let mut state = self.state.lock().expect("session lock poisoned");
			let expired = state.generation == generation;
			if expired {
				state.generation = state.generation.wrapping_add(1);
				state.credentials = None;
				state.journal_creates.clear();
			}
			expired
		};
		if expired {
			self.expired.set(true);
		}
	}
}

#[cfg(test)]
mod tests {
	use openbudget_serverpod_client::Environment;
	use leptoskit::reactive::traits::GetUntracked;

	use super::*;

	fn credentials(token: &str) -> AuthSuccess {
		serde_json::from_value(serde_json::json!({
			"authStrategy": "jwt", "token": token, "authUserId": "test-user", "scopeNames": []
		}))
		.unwrap()
	}

	fn session() -> Session {
		Session::new(Client::new(Environment::Dev, Some("http://127.0.0.1:1/")).unwrap())
	}

	#[test]
	fn independent_sessions_do_not_share_credentials() {
		let first = session();
		let second = session();
		first.sign_in(credentials("first"));
		assert!(first.is_signed_in());
		assert!(!second.is_signed_in());
	}

	#[tokio::test]
	async fn expired_credentials_without_refresh_sign_out() {
		let session = session();
		session.sign_in(credentials("expired"));
		let result: Result<(), _> = session
			.request(|_, _| {
				async {
					Err(Error::Server {
						status: 401,
						exception: None,
					})
				}
			})
			.await;
		assert!(matches!(result, Err(SessionError::SignedOut)));
		assert!(!session.is_signed_in());
		assert!(session.expired.get_untracked());
		// Signing in again, or out, closes the sign-in sheet.
		session.sign_in(credentials("again"));
		assert!(!session.expired.get_untracked());
	}

	#[tokio::test]
	async fn old_response_is_rejected_after_user_switch() {
		let session = session();
		session.sign_in(credentials("first"));
		let (started_tx, started_rx) = tokio::sync::oneshot::channel();
		let (release_tx, release_rx) = tokio::sync::oneshot::channel();
		let pending = session.clone();
		let started_tx = std::sync::Mutex::new(Some(started_tx));
		let release = std::sync::Arc::new(futures::lock::Mutex::new(Some(release_rx)));
		let task = tokio::spawn(async move {
			pending
				.request(move |_, _| {
					let release = release.clone();
					if let Some(tx) = started_tx.lock().unwrap().take() {
						let _ = tx.send(());
					}
					async move {
						if let Some(rx) = release.lock().await.take() {
							let _ = rx.await;
						}
						Ok::<_, Error>("old data")
					}
				})
				.await
		});
		started_rx.await.unwrap();
		session.sign_in(credentials("second"));
		release_tx.send(()).unwrap();
		assert!(matches!(task.await.unwrap(), Err(SessionError::Changed)));
		assert!(session.is_signed_in());
	}
}
