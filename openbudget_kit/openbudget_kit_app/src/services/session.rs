//! Per-app authentication state. Credentials are kept in memory only.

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
use reactive_graph::signal::ArcRwSignal;
use reactive_graph::traits::Get;
use reactive_graph::traits::Set;
use reactive_graph::traits::Update;
use reactive_graph::traits::With;
use reactive_graph::traits::WithUntracked;

/// Gets the session installed for this application tree.
pub fn current() -> Option<Session> {
	reactive_graph::owner::use_context::<SessionContext>().and_then(|context| context.0.ok())
}

#[derive(Clone)]
struct SessionContext(Result<Session, SetupError>);

#[derive(Clone, Copy)]
pub(crate) enum SetupError {
	InvalidUrl,
	Unavailable,
}

pub(crate) fn create() -> Result<Session, SetupError> {
	super::client().map(Session::new).map_err(|error| {
		match error {
			Error::InvalidUrl => SetupError::InvalidUrl,
			_ => SetupError::Unavailable,
		}
	})
}

/// Describes why the session cannot be used without exposing configuration details.
pub fn unavailable_message() -> &'static str {
	match reactive_graph::owner::use_context::<SessionContext>() {
		Some(SessionContext(Err(SetupError::InvalidUrl))) => "The server configuration is invalid.",
		Some(SessionContext(Err(SetupError::Unavailable))) => "The network service is unavailable.",
		_ => "The application session is unavailable.",
	}
}

pub(crate) fn install(session: Result<Session, SetupError>) {
	reactive_graph::owner::provide_context(SessionContext(session));
}

#[derive(Clone)]
pub struct Session {
	client: Client,
	state: Arc<Mutex<State>>,
	refresh: Arc<futures::lock::Mutex<()>>,
	entities: ArcRwSignal<HashMap<String, Entity>>,
	/// True from the moment a refresh is refused until someone signs in or
	/// out: the sign-in sheet opens over the screen while it is.
	expired: ArcRwSignal<bool>,
	/// The email typed on the sign-in, registration or reset screen, so
	/// moving between them keeps it.
	pub(crate) entry_email: ArcRwSignal<String>,
	pub(crate) sidebar_collapsed: ArcRwSignal<bool>,
	pub(crate) register_memory: crate::components::account_register::RegisterMemory,
	pub(crate) plan_history: crate::components::plan_money::SessionHistory,
	/// The answers to an unfinished budget setup, and the welcome sketch.
	pub(crate) setup: crate::services::setup::SetupMemory,
}

#[derive(Default)]
struct State {
	generation: u64,
	credentials: Option<AuthSuccess>,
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
		Self {
			client,
			state: Arc::new(Mutex::new(State::default())),
			refresh: Arc::new(futures::lock::Mutex::new(())),
			entities: ArcRwSignal::new(HashMap::new()),
			expired: ArcRwSignal::new(false),
			entry_email: ArcRwSignal::new(String::new()),
			sidebar_collapsed: ArcRwSignal::new(false),
			plan_history: crate::components::plan_money::SessionHistory::default(),
			register_memory: crate::components::account_register::RegisterMemory::default(),
			setup: crate::services::setup::SetupMemory::default(),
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
			state.journal_creates.clear();
			(switched, reauthenticated)
		};
		if switched {
			self.register_memory.clear();
			self.setup.clear();
		} else if reauthenticated {
			self.register_memory.keep_drafts_after_expiry();
		}
		self.entities.set(HashMap::new());
		self.sidebar_collapsed.set(false);
		self.plan_history.clear();
		self.expired.set(false);
	}

	/// Removes credentials immediately, before attempting server-side logout.
	pub async fn logout(&self) -> Result<(), Error> {
		let credentials = {
			let mut state = self.state.lock().expect("session lock poisoned");
			state.generation = state.generation.wrapping_add(1);
			state.journal_creates.clear();
			state.identity = None;
			state.email = None;
			state.credentials.take()
		};
		self.entities.set(HashMap::new());
		self.sidebar_collapsed.set(false);
		self.plan_history.clear();
		self.register_memory.clear();
		self.setup.clear();
		self.expired.set(false);
		self.entry_email.set(String::new());
		if let Some(credentials) = credentials {
			self.client.logout(&credentials.token).await?;
		}
		Ok(())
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
		let result = operation(self.client.clone(), token).await;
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
		let result = operation(self.client.clone(), credentials.token.clone()).await;
		self.ensure_current(generation)?;
		let result = match result {
			Err(Error::Server { status: 401, .. }) => {
				let _refresh = self.refresh.lock().await;
				let current = {
					let state = self.state.lock().expect("session lock poisoned");
					if state.generation != generation {
						return Err(SessionError::Changed);
					}
					state.credentials.clone().ok_or(SessionError::Changed)?
				};
				if current.token != credentials.token {
					let result = operation(self.client.clone(), current.token).await;
					self.ensure_current(generation)?;
					if matches!(result, Err(Error::Server { status: 401, .. })) {
						self.expire(generation);
						return Err(SessionError::SignedOut);
					}
					return result.map_err(Into::into);
				}
				let Some(refresh_token) = credentials.refresh_token else {
					self.expire(generation);
					return Err(SessionError::SignedOut);
				};
				let refreshed = self.client.refresh(&refresh_token).await;
				self.ensure_current(generation)?;
				match refreshed {
					Ok(credentials) => {
						let token = credentials.token.clone();
						{
							let mut state = self.state.lock().expect("session lock poisoned");
							if state.generation != generation || state.credentials.is_none() {
								return Err(SessionError::Changed);
							}
							state.credentials = Some(credentials);
						}
						let result = operation(self.client.clone(), token).await;
						self.ensure_current(generation)?;
						if matches!(result, Err(Error::Server { status: 401, .. })) {
							self.expire(generation);
							return Err(SessionError::SignedOut);
						}
						result
					}
					Err(
						Error::Server {
							status: 400 | 401 | 403,
							..
						}
						| Error::Server {
							exception:
								Some(
									ServerException::RefreshTokenExpired
									| ServerException::RefreshTokenNotFound
									| ServerException::RefreshTokenMalformed
									| ServerException::RefreshTokenInvalidSecret,
								),
							..
						},
					) => {
						self.expire(generation);
						return Err(SessionError::SignedOut);
					}
					Err(error) => return Err(error.into()),
				}
			}
			result => result,
		};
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
	use reactive_graph::traits::GetUntracked;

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
