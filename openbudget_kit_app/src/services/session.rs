//! Per-app authentication and rotating session persistence.

pub(crate) mod hint;
mod lifecycle;
#[cfg(test)]
mod persistence_tests;
mod store;

use std::any::Any;
use std::any::TypeId;
use std::collections::HashMap;
use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;

use openbudget_api::AuthSuccess;
use openbudget_api::Client;
use openbudget_api::Entity;
use openbudget_api::Error;
use openbudget_api::ServerException;
use leptoskit::reactive::ArcRwSignal;
use leptoskit::reactive::Get;
use leptoskit::reactive::Set;
use leptoskit::reactive::Update;
use leptoskit::reactive::With;
use leptoskit::reactive::WithUntracked;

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

/// Feature-scoped session state stored lazily inside [`Session`].
///
/// Keeping post-sign-in state behind a type-erased slot table keeps
/// [`Session`] free of static references to those subsystems so code
/// splitting leaves them out of the initial entry chunk.
pub(crate) trait SessionSlot: Default + Clone + Send + Sync + 'static {
	/// Clears the slot when the session signs out.
	fn on_sign_out(&self);

	/// Updates the slot when credentials are accepted.
	///
	/// `switched` is true when a different account signed in;
	/// `reauthenticated` is true when the same account signed in again
	/// after credentials expired.
	fn on_accept(&self, switched: bool, reauthenticated: bool) {
		if switched {
			self.on_sign_out();
		}
		let _ = reauthenticated;
	}
}

struct SlotEntry {
	value: Box<dyn Any + Send + Sync>,
	on_sign_out: fn(&dyn Any),
	on_accept: fn(&dyn Any, bool, bool),
}

/// Gets the session installed for this application tree.
pub fn current() -> Option<Session> {
	leptoskit::reactive::use_context::<SessionContext>().and_then(|context| context.0.ok())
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
	match leptoskit::reactive::use_context::<SessionContext>() {
		Some(SessionContext(Err(SetupError::InvalidUrl))) => "The server configuration is invalid.",
		Some(SessionContext(Err(SetupError::Unavailable))) => "The network service is unavailable.",
		_ => "The application session is unavailable.",
	}
}

pub(crate) fn install(session: Result<Session, SetupError>) {
	leptoskit::reactive::provide_context(SessionContext(session));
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
	unreachable: ArcRwSignal<bool>,
	memory_only: ArcRwSignal<bool>,
	entities: ArcRwSignal<HashMap<String, Entity>>,
	/// True from the moment a refresh is refused until someone signs in or
	/// out: the sign-in sheet opens over the screen while it is.
	expired: ArcRwSignal<bool>,
	/// The email typed on the sign-in, registration or reset screen, so
	/// moving between them keeps it.
	pub(crate) entry_email: ArcRwSignal<String>,
	pub(crate) sidebar_collapsed: ArcRwSignal<bool>,
	vault: Arc<Mutex<HashMap<TypeId, Arc<SlotEntry>>>>,
}

#[derive(Default)]
struct State {
	generation: u64,
	active_requests: usize,
	request_epoch: Arc<()>,
	credentials: Option<Credentials>,
	binding: Option<SavedLogin>,
	identity: Option<String>,
	/// The address this account signed in with, which no endpoint returns.
	email: Option<String>,
	journal_creates: HashSet<String>,
}

/// Local to one Session and its clones. Only an unchanged live counter poll
/// can finish without invalidating a snapshot. Unsaved edits, other windows
/// and interrupted writes require separate checks.
#[cfg(any(test, phone_rollout))]
pub(crate) struct RequestSnapshot(Arc<()>);

struct ActiveRequest<'a> {
	session: &'a Session,
	unchanged_poll: bool,
}

impl Drop for ActiveRequest<'_> {
	fn drop(&mut self) {
		let mut state = self.session.lock_state();
		// No snapshot is usable while a request is active. Decide on exit so
		// a no-op poll never has to restore an epoch invalidated by other work.
		if !self.unchanged_poll {
			state.request_epoch = Arc::new(());
		}
		state.active_requests -= 1;
	}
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
			unreachable: ArcRwSignal::new(false),
			client,
			state: Arc::new(Mutex::new(State::default())),
			refresh: Arc::new(futures::lock::Mutex::new(())),
			entities: ArcRwSignal::new(HashMap::new()),
			expired: ArcRwSignal::new(false),
			entry_email: ArcRwSignal::new(String::new()),
			sidebar_collapsed: ArcRwSignal::new(false),
			vault: Arc::new(Mutex::new(HashMap::new())),
		}
	}

	fn lock_state(&self) -> MutexGuard<'_, State> {
		self.state.lock().unwrap_or_else(PoisonError::into_inner)
	}

	/// Returns the lazily initialized state slot of type `T` for this session.
	pub(crate) fn slot<T: SessionSlot>(&self) -> T {
		let mut vault = self.vault.lock().unwrap_or_else(PoisonError::into_inner);
		let entry = vault.entry(TypeId::of::<T>()).or_insert_with(|| {
			Arc::new(SlotEntry {
				value: Box::new(T::default()),
				on_sign_out: |any| {
					if let Some(slot) = any.downcast_ref::<T>() {
						slot.on_sign_out();
					}
				},
				on_accept: |any, switched, reauthenticated| {
					if let Some(slot) = any.downcast_ref::<T>() {
						slot.on_accept(switched, reauthenticated);
					}
				},
			})
		});
		entry
			.value
			.downcast_ref::<T>()
			.cloned()
			.unwrap_or_default()
	}

	fn snapshot_slots(&self) -> Vec<Arc<SlotEntry>> {
		self.vault
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.values()
			.cloned()
			.collect()
	}

	pub(super) fn clear_slots(&self) {
		for entry in self.snapshot_slots() {
			(entry.on_sign_out)(&*entry.value);
		}
	}

	fn accept_slots(&self, switched: bool, reauthenticated: bool) {
		for entry in self.snapshot_slots() {
			(entry.on_accept)(&*entry.value, switched, reauthenticated);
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

	/// Drops a deleted budget from the budgets this session knows.
	pub(crate) fn forget_entity(&self, entity_id: &str) {
		self.entities.update(|known| {
			known.remove(entity_id);
		});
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
		self.lock_state().credentials.is_some()
	}

	pub(crate) fn credentials_expired(&self) -> bool {
		let state = self.lock_state();
		state.credentials.is_none() && state.identity.is_some()
	}

	/// Whether nobody is signed in at all. An expired session is not signed
	/// out: its screen stays, under the sign-in sheet.
	pub(crate) fn signed_out(&self) -> bool {
		let state = self.lock_state();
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
		self.lock_state().identity.as_deref() == Some(user)
	}

	/// The signed-in account's id, for a store purchase to name the account
	/// the server credits. `None` while nobody is signed in.
	pub(crate) fn account_id(&self) -> Option<String> {
		let state = self.lock_state();
		state.credentials.as_ref().and(state.identity.clone())
	}

	/// Keeps the address the signed-in account used, for Settings to show.
	pub(crate) fn remember_email(&self, email: &str) {
		let mut state = self.lock_state();
		if state.credentials.is_some() {
			state.email = Some(email.trim().to_owned());
		}
	}

	/// The address the signed-in account used, when this session saw it.
	pub(crate) fn email(&self) -> Option<String> {
		let state = self.lock_state();
		state.credentials.as_ref().and(state.email.clone())
	}

	/// Whether this session's server lets people delete their own account.
	/// Without it, deletion is a request to support.
	pub(crate) fn self_serve_deletion(&self) -> bool {
		let state = self.lock_state();
		state
			.credentials
			.as_ref()
			.is_some_and(|credentials| credentials.self_serve_deletion)
	}

	/// Changes whenever the signed-in account is replaced or removed.
	pub fn generation(&self) -> u64 {
		self.lock_state().generation
	}

	/// Replaces the session and invalidates all requests made under the old one.
	pub fn sign_in(&self, credentials: AuthSuccess) {
		self.accept(credentials.into(), None);
	}

	fn accept(&self, credentials: Credentials, binding: Option<SavedLogin>) {
		SavedLogin::note(binding.as_ref());
		let (switched, reauthenticated) = {
			let mut state = self.lock_state();
			let switched = state
				.identity
				.as_ref()
				.is_some_and(|user| user != &credentials.auth_user_id);
			let reauthenticated =
				state.credentials.is_none() && state.identity.is_some() && !switched;
			state.generation = state.generation.wrapping_add(1);
			state.request_epoch = Arc::new(());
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
			self.entry_email.set(String::new());
		}
		self.entities.set(HashMap::new());
		self.client.forget_reads();
		self.sidebar_collapsed.set(false);
		self.accept_slots(switched, reauthenticated);
		self.expired.set(false);
		self.unreachable.set(false);
		self.logout_notice.set(None);
		#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
		crate::navigation::load_screens();
	}

	/// Reserves the create slot through both an in-flight request and an
	/// unknown outcome. The API supplies the ID only after it creates the draft.
	pub(crate) fn begin_journal_create(&self, generation: u64, entity_id: &str) -> bool {
		let mut state = self.lock_state();
		state.generation == generation
			&& state.credentials.is_some()
			&& state.journal_creates.insert(entity_id.to_owned())
	}

	pub(crate) fn journal_create_blocked(&self, generation: u64, entity_id: &str) -> bool {
		let state = self.lock_state();
		state.generation == generation && state.journal_creates.contains(entity_id)
	}

	pub(crate) fn finish_journal_create(&self, generation: u64, entity_id: &str) {
		let mut state = self.lock_state();
		if state.generation == generation {
			state.journal_creates.remove(entity_id);
		}
	}

	fn track_request(&self) -> ActiveRequest<'_> {
		self.lock_state().active_requests += 1;
		ActiveRequest {
			session: self,
			unchanged_poll: false,
		}
	}

	#[cfg(any(test, phone_rollout))]
	pub(crate) fn quiescent_requests(&self) -> Option<RequestSnapshot> {
		let state = self.lock_state();
		(state.credentials.is_some() && state.active_requests == 0)
			.then(|| RequestSnapshot(state.request_epoch.clone()))
	}

	#[cfg(any(test, phone_rollout))]
	pub(crate) fn requests_unchanged(&self, snapshot: &RequestSnapshot) -> bool {
		self.quiescent_requests()
			.is_some_and(|now| Arc::ptr_eq(&snapshot.0, &now.0))
	}

	#[inline(never)]
	fn begin_request(&self) -> Result<(u64, Secret, String), SessionError> {
		let state = self.lock_state();
		let credentials = state.credentials.as_ref().ok_or(SessionError::SignedOut)?;
		let token = credentials.token.clone();
		let wire = token.clone().into_wire();
		Ok((state.generation, token, wire))
	}

	#[inline(never)]
	fn begin_request_for(&self, generation: u64) -> Result<String, SessionError> {
		let state = self.lock_state();
		if state.generation != generation {
			return Err(SessionError::Changed);
		}
		let credentials = state.credentials.as_ref().ok_or(SessionError::SignedOut)?;
		Ok(credentials.token.clone().into_wire())
	}

	#[inline(never)]
	fn finish_request(&self, generation: u64) -> Result<(), SessionError> {
		self.ensure_current(generation)
	}

	#[inline(never)]
	async fn retry_after_unauthorized<'a>(
		&'a self,
		generation: u64,
		initial_token: &Secret,
		retry_state: Option<(futures::lock::MutexGuard<'a, ()>, Option<SavedLogin>)>,
	) -> Result<
		(
			futures::lock::MutexGuard<'a, ()>,
			Option<SavedLogin>,
			String,
		),
		SessionError,
	> {
		// Even an unchanged counter reply after a retry involved authentication.
		self.lock_state().request_epoch = Arc::new(());
		if let Some((guard, binding)) = retry_state {
			let _ = self.clear_saved(binding).await;
			self.expire(generation);
			drop(guard);
			return Err(SessionError::SignedOut);
		}
		let guard = self.refresh.lock().await;
		let (current, binding) = self.authenticated(generation)?;
		let current = if current.token == *initial_token {
			self.renew(generation, current, binding.clone()).await?
		} else {
			current
		};
		Ok((guard, binding, current.token.into_wire()))
	}

	#[cfg(target_arch = "wasm32")]
	#[inline(never)]
	async fn request_once_erased<'a>(
		&self,
		generation: u64,
		operation: std::pin::Pin<Box<dyn Future<Output = Result<Box<dyn Any>, Error>> + 'a>>,
	) -> Result<Box<dyn Any>, SessionError> {
		let result = operation.await;
		self.finish_request(generation)?;
		result.map_err(Into::into)
	}

	#[cfg(target_arch = "wasm32")]
	#[inline(never)]
	async fn request_erased<'a>(
		&self,
		operation: &mut (dyn FnMut(
			Client,
			String,
		) -> std::pin::Pin<
			Box<dyn Future<Output = Result<Box<dyn Any>, Error>> + 'a>,
		> + 'a),
	) -> Result<Box<dyn Any>, SessionError> {
		let (generation, initial_token, mut token) = self.begin_request()?;
		let mut retry_state = None;

		loop {
			let result = operation(self.client.clone(), token).await;
			self.finish_request(generation)?;
			if !matches!(result, Err(Error::Server { status: 401, .. })) {
				return result.map_err(Into::into);
			}
			let (guard, binding, next_token) = self
				.retry_after_unauthorized(generation, &initial_token, retry_state.take())
				.await?;
			retry_state = Some((guard, binding));
			token = next_token;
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
		T: 'static,
		F: FnOnce(Client, String) -> Fut,
		Fut: Future<Output = Result<T, Error>>,
	{
		let _active = self.track_request();
		#[cfg(target_arch = "wasm32")]
		{
			let token = self.begin_request_for(generation)?;
			let fut = operation(self.client.clone(), token);
			let boxed = self
				.request_once_erased(
					generation,
					Box::pin(async move { fut.await.map(|v| Box::new(v) as Box<dyn Any>) }),
				)
				.await?;
			Ok(*boxed
				.downcast::<T>()
				.expect("request_once_erased preserves output type"))
		}
		#[cfg(not(target_arch = "wasm32"))]
		{
			let token = self.begin_request_for(generation)?;
			let result = operation(self.client.clone(), token).await;
			self.finish_request(generation)?;
			result.map_err(Into::into)
		}
	}

	/// Runs an authenticated operation, refreshing once after an HTTP 401.
	/// A response from a prior session can never be applied to a new one.
	pub async fn request<T, F, Fut>(&self, operation: F) -> Result<T, SessionError>
	where
		T: 'static,
		F: Fn(Client, String) -> Fut,
		Fut: Future<Output = Result<T, Error>>,
	{
		self.track_request().send(operation).await
	}

	/// Only a successful poll against a known baseline can preserve review.
	/// The first read, failures and cancellations invalidate it like any request.
	#[cfg(any(
		test,
		all(target_arch = "wasm32", any(feature = "web", feature = "native"))
	))]
	pub(crate) async fn poll_budget_changes(
		&self,
		id: &str,
		since: Option<openbudget_api::BudgetChanges>,
	) -> Result<Option<openbudget_api::BudgetChanges>, SessionError> {
		let mut active = self.track_request();
		let next = active
			.send(|client, token| async move { client.budget_changes(&token, id, since).await })
			.await?;
		active.unchanged_poll = since.is_some() && (next.is_none() || next == since);
		Ok(next)
	}
}

impl ActiveRequest<'_> {
	// One guard spans every attempt, including the wait for refresh.
	async fn send<T, F, Fut>(&self, operation: F) -> Result<T, SessionError>
	where
		T: 'static,
		F: Fn(Client, String) -> Fut,
		Fut: Future<Output = Result<T, Error>>,
	{
		let session = self.session;
		#[cfg(target_arch = "wasm32")]
		{
			let mut run = move |client, token| {
				let fut = operation(client, token);
				Box::pin(async move { fut.await.map(|v| Box::new(v) as Box<dyn Any>) })
					as std::pin::Pin<Box<dyn Future<Output = Result<Box<dyn Any>, Error>>>>
			};
			let boxed = session.request_erased(&mut run).await?;
			Ok(*boxed
				.downcast::<T>()
				.expect("request_erased preserves output type"))
		}
		#[cfg(not(target_arch = "wasm32"))]
		{
			let (generation, initial_token, mut token) = session.begin_request()?;
			let mut retry_state = None;

			loop {
				let result = operation(session.client.clone(), token).await;
				session.finish_request(generation)?;
				if !matches!(result, Err(Error::Server { status: 401, .. })) {
					return result.map_err(Into::into);
				}
				let (guard, binding, next_token) = session
					.retry_after_unauthorized(generation, &initial_token, retry_state.take())
					.await?;
				retry_state = Some((guard, binding));
				token = next_token;
			}
		}
	}
}

impl Session {
	fn ensure_current(&self, generation: u64) -> Result<(), SessionError> {
		let state = self.lock_state();
		if state.generation == generation && state.credentials.is_some() {
			Ok(())
		} else {
			Err(SessionError::Changed)
		}
	}

	fn expire(&self, generation: u64) {
		let expired = {
			let mut state = self.lock_state();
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
	use leptoskit::reactive::GetUntracked;
	use openbudget_api::BudgetChanges;
	use openbudget_api::Environment;
	use serde_json::json;

	use super::*;
	use crate::test_api::Fixture;

	fn credentials(token: &str) -> AuthSuccess {
		serde_json::from_value(serde_json::json!({
			"authStrategy": "jwt", "token": token, "authUserId": "test-user", "scopeNames": []
		}))
		.unwrap()
	}

	fn session() -> Session {
		Session::new(Client::new_json(Environment::Dev, Some("http://127.0.0.1:1/")).unwrap())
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
	async fn completed_requests_and_reauthentication_invalidate_quiescence() {
		let app = session();
		assert!(app.quiescent_requests().is_none());
		app.sign_in(credentials("first"));
		let before = app.quiescent_requests().unwrap();
		assert!(app.clone().requests_unchanged(&before));
		app.request(|_, _| async { Ok(()) }).await.unwrap();
		assert!(!app.requests_unchanged(&before));
		let after_read = app.quiescent_requests().unwrap();
		let failed = app
			.request_once(app.generation(), |_, _| async {
				Err::<(), _>(Error::InvalidPayload)
			})
			.await;
		assert!(failed.is_err());
		assert!(!app.requests_unchanged(&after_read));
		let before_login = app.quiescent_requests().unwrap();
		app.sign_in(credentials("second"));
		assert!(!app.requests_unchanged(&before_login));
		let other = session();
		other.sign_in(credentials("second"));
		assert!(!other.requests_unchanged(&app.quiescent_requests().unwrap()));
	}

	#[tokio::test]
	async fn cancelling_overlapping_requests_releases_only_their_own_guards() {
		let app = session();
		app.sign_in(credentials("first"));
		let before = app.quiescent_requests().unwrap();
		let never = |_, _| std::future::pending::<Result<(), Error>>();
		let mut read = Box::pin(app.request(never));
		let mut write = Box::pin(app.request_once(app.generation(), never));
		assert!(futures::poll!(&mut read).is_pending());
		assert!(futures::poll!(&mut write).is_pending());
		assert!(app.quiescent_requests().is_none());
		drop(read);
		assert!(app.quiescent_requests().is_none());
		drop(write);
		assert!(app.quiescent_requests().is_some());
		assert!(!app.requests_unchanged(&before));
	}

	#[tokio::test]
	async fn unchanged_poll_cannot_undo_overlapping_work_or_cancellation() {
		let mut api = Fixture::new().await;
		let app = api.session.clone();
		let since = Some(BudgetChanges::default());
		let before = app.quiescent_requests().unwrap();
		let (reply, ()) = futures::join!(app.poll_budget_changes("home", since), async {
			let poll = api.next().await;
			assert!(app.quiescent_requests().is_none());
			app.request_once(app.generation(), |_, _| async { Ok(()) })
				.await
				.unwrap();
			assert!(app.quiescent_requests().is_none());
			poll.reply(json!(null));
		});
		assert_eq!(reply.unwrap(), None);
		assert!(!app.requests_unchanged(&before));

		let before = app.quiescent_requests().unwrap();
		let mut cancelled = Box::pin(app.poll_budget_changes("home", since));
		assert!(futures::poll!(&mut cancelled).is_pending());
		assert!(app.quiescent_requests().is_none());
		drop(cancelled);
		assert!(app.quiescent_requests().is_some());
		assert!(!app.requests_unchanged(&before));
	}

	#[tokio::test]
	async fn refreshing_during_a_poll_invalidates_review_even_if_the_retry_is_unchanged() {
		let mut api = Fixture::new().await;
		let app = api.session.clone();
		let before = app.quiescent_requests().unwrap();
		let since = Some(BudgetChanges::default());
		let body = json!({"entityId": "home", "since": since});
		let (reply, ()) = futures::join!(app.poll_budget_changes("home", since), async {
			api.expect("entity/changes", Some("test-token"), body.clone())
				.await
				.fail(401, json!(null));
			let refresh = api
				.expect(
					"jwtRefresh/refreshAccessToken",
					None,
					json!({"refreshToken": "refresh-token"}),
				)
				.await;
			assert!(app.quiescent_requests().is_none());
			refresh.reply(crate::test_api::auth("fresh-token"));
			let retry = api
				.expect("entity/changes", Some("fresh-token"), body)
				.await;
			assert!(app.quiescent_requests().is_none());
			retry.reply(json!(null));
		});
		assert_eq!(reply.unwrap(), None);
		assert!(app.quiescent_requests().is_some());
		assert!(!app.requests_unchanged(&before));
	}

	#[tokio::test]
	async fn a_poll_from_a_replaced_session_cannot_return_counters() {
		let mut api = Fixture::new().await;
		let app = api.session.clone();
		let before = app.quiescent_requests().unwrap();
		let since = Some(BudgetChanges::default());
		let (reply, ()) = futures::join!(app.poll_budget_changes("home", since), async {
			let poll = api.next().await;
			let mut replacement = credentials("replacement");
			replacement.auth_user_id = "other".into();
			app.sign_in(replacement);
			assert!(app.quiescent_requests().is_none());
			poll.reply(json!(BudgetChanges {
				budget: 1,
				..Default::default()
			}));
		});
		assert!(matches!(reply, Err(SessionError::Changed)));
		assert!(app.is_account("other"));
		assert!(app.quiescent_requests().is_some());
		assert!(!app.requests_unchanged(&before));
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
		assert!(session.quiescent_requests().is_none());
		session.sign_in(credentials("second"));
		assert!(session.quiescent_requests().is_none());
		release_tx.send(()).unwrap();
		assert!(matches!(task.await.unwrap(), Err(SessionError::Changed)));
		assert!(session.is_signed_in());
		assert!(session.quiescent_requests().is_some());
	}
}
