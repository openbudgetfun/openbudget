use leptoskit::reactive::GetUntracked;

use super::*;

#[derive(Clone)]
pub(super) struct SavedLogin {
	id: String,
	store: Store,
}

#[derive(Clone)]
pub(super) struct Credentials {
	pub(super) token: Secret,
	pub(super) auth_user_id: String,
	refresh: Option<Secret>,
	expires_at: Option<i64>,
	/// Whether the server that signed this in lets people delete their own
	/// account. Learned from each sign-in and refresh; a token restored
	/// without one says no until its next refresh.
	pub(super) self_serve_deletion: bool,
}

impl From<AuthSuccess> for Credentials {
	fn from(auth: AuthSuccess) -> Self {
		Self {
			self_serve_deletion: auth.allows_self_serve_deletion(),
			token: Secret::new(auth.token),
			auth_user_id: auth.auth_user_id,
			refresh: auth.refresh_token.map(Secret::new),
			expires_at: auth
				.token_expires_at
				.as_deref()
				.and_then(|expiry| chrono::DateTime::parse_from_rfc3339(expiry).ok())
				.map(|expiry| expiry.timestamp_millis()),
		}
	}
}

impl Credentials {
	fn record(&self, login: &SavedLogin, signed_in_at: Option<i64>) -> Option<Record> {
		let refresh = self.refresh.clone()?;
		let access = if login.store.native_access() {
			self.expires_at
				.filter(|expiry| *expiry > 0)
				.map(|expires_at| {
					NativeAccess {
						token: self.token.clone(),
						account: self.auth_user_id.clone(),
						expires_at,
					}
				})
		} else {
			None
		};
		Some(Record {
			binding: login.id.clone(),
			refresh: Some(refresh),
			access,
			signed_in_at,
		})
	}
}

impl SavedLogin {
	/// Keeps the [`hint`](super::hint) cookie in step with whether this
	/// browser holds a saved sign-in. Only web pages have a server render
	/// that reads it.
	pub(super) fn note(_login: Option<&Self>) {
		#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
		super::hint::record(
			_login.is_some_and(|login| login.store.web()),
			_login.is_some_and(|login| login.store.shared_browser()),
		);
	}
}

pub(super) fn now_ms() -> i64 {
	crate::services::current_unix_ms().unwrap_or_default()
}

#[cfg(any(
	test,
	all(target_arch = "wasm32", any(feature = "web", feature = "native"))
))]
pub(crate) enum Restoration {
	Absent,
	Restored,
	Rejected,
	/// The server could not be reached or could not answer. The sign-in is
	/// still saved, so trying again can restore it.
	Unreachable,
}

impl Session {
	pub(crate) fn restoring(&self) -> bool {
		self.restoring.get()
	}

	/// Whether a saved sign-in could not be restored because the server did
	/// not answer.
	pub(crate) fn unreachable(&self) -> bool {
		self.unreachable.get()
	}

	/// Tries again to restore the saved sign-in, showing the opening status
	/// meanwhile, then leaves the sign-in page if it worked.
	pub(crate) fn restore_again(&self, navigation: crate::routes::Navigation) {
		if self.restoring.get_untracked() || !self.unreachable.get_untracked() {
			return;
		}
		self.restoring.set(true);
		#[cfg(any(
			test,
			all(target_arch = "wasm32", any(feature = "web", feature = "native"))
		))]
		{
			let session = self.clone();
			crate::services::tasks::spawn(async move {
				session
					.restore(|outcome| {
						if matches!(outcome, Restoration::Restored)
							&& navigation.current() == crate::routes::Route::Login
						{
							navigation.replace(crate::routes::Home);
						}
						std::future::ready(())
					})
					.await;
			});
		}
		#[cfg(not(any(
			test,
			all(target_arch = "wasm32", any(feature = "web", feature = "native"))
		)))]
		{
			let _ = navigation;
			self.restoring.set(false);
		}
	}

	pub(crate) fn memory_only(&self) -> bool {
		self.memory_only.get()
	}

	#[cfg(any(
		test,
		all(target_arch = "wasm32", any(feature = "web", feature = "native"))
	))]
	pub(crate) async fn restore<F: Future<Output = ()>>(
		&self,
		before_render: impl FnOnce(Restoration) -> F,
	) {
		let session = self.clone();
		let restored = self
			.store
			.exclusive(async move {
				if session.store.web() && session.store.use_tab_scope()? {
					return session
						.restore_saved(session.store.browser_choice(false))
						.await;
				}
				session.restore_saved(session.store.clone()).await
			})
			.await;
		let restored = restored
			.ok()
			.and_then(Result::ok)
			.unwrap_or(Restoration::Rejected);
		let unreachable = matches!(restored, Restoration::Unreachable);
		if !unreachable && !matches!(restored, Restoration::Restored) {
			SavedLogin::note(None);
		}
		self.unreachable.set(unreachable);
		before_render(restored).await;
		self.restoring.set(false);
	}

	#[cfg(any(
		test,
		all(target_arch = "wasm32", any(feature = "web", feature = "native"))
	))]
	async fn restore_saved(&self, store: Store) -> Result<Restoration, StoreError> {
		let initial = store.clone();
		let record = store
			.mutate(async move {
				if !initial.prepare_install().await? || initial.retry_cleanup().await? {
					return Ok(Err(Restoration::Rejected));
				}
				match initial.read().await {
					Ok(Some(record)) if record.refresh.is_some() => Ok(Ok(record)),
					Ok(None) => Ok(Err(Restoration::Absent)),
					Ok(Some(_)) | Err(StoreError::Invalid) => {
						initial.clear().await?;
						Ok(Err(Restoration::Rejected))
					}
					#[cfg(any(test, target_arch = "wasm32"))]
					Err(error) => Err(error),
				}
			})
			.await??;
		let record = match record {
			Ok(record) => record,
			Err(outcome) => return Ok(outcome),
		};
		let Some(refresh) = record.refresh else {
			store.clear().await?;
			return Ok(Restoration::Rejected);
		};
		let login = SavedLogin {
			id: record.binding,
			store,
		};
		let generation = self.generation();
		let credentials = match record.access {
			Some(access) if now_ms() > 0 && access.expires_at > now_ms() => {
				Credentials {
					token: access.token,
					auth_user_id: access.account,
					refresh: Some(refresh),
					expires_at: Some(access.expires_at),
					self_serve_deletion: false,
				}
			}
			access => {
				match self
					.exchange(
						&login,
						generation,
						access.as_ref().map(|a| a.account.as_str()),
					)
					.await
				{
					Ok(credentials) => credentials,
					Err(_) => {
						let kept = login
							.current()
							.await?
							.is_some_and(|record| record.refresh.is_some());
						return Ok(if kept {
							Restoration::Unreachable
						} else {
							Restoration::Rejected
						});
					}
				}
			}
		};
		let session = self.clone();
		login
			.store
			.clone()
			.mutate(async move {
				if session.generation() != generation || login.current().await?.is_none() {
					return Ok(Restoration::Rejected);
				}
				if login.store.web() {
					session.keep_signed_in.set(login.store.shared_browser());
				}
				session.accept(credentials, Some(login));
				Ok(Restoration::Restored)
			})
			.await?
	}

	/// Publishes a login after storing it in the chosen browser scope or native store.
	pub(crate) async fn sign_in_persisted(
		&self,
		auth: AuthSuccess,
		generation: u64,
	) -> Result<(), SessionError> {
		let shared = self.keep_signed_in.get_untracked();
		let store = self.store.browser_choice(shared);
		if !store.persistent() {
			if self.generation() != generation {
				return Err(SessionError::Changed);
			}
			self.sign_in(auth);
			return Ok(());
		}
		let session = self.clone();
		let credentials = Credentials::from(auth);
		store
			.clone()
			.mutate(async move {
				if session.generation() != generation {
					return Err(SessionError::Changed);
				}
				store.prepare_install().await?;
				store.retry_cleanup().await?;
				let login = SavedLogin {
					id: store.binding(&credentials.auth_user_id)?,
					store,
				};
				let stamp = login.store.web().then(now_ms);
				let prior = session.saved_login();
				if let Some(prior) = prior.filter(|old| !old.store.same_scope(&login.store)) {
					prior.remove().await?;
				}
				login.store.select_browser_scope(&login.id)?;
				let saved = if let Some(record) = credentials.record(&login, stamp) {
					match login.store.write(&record).await {
						Ok(()) => Some(login),
						Err(_) => {
							login.store.clear().await?;
							None
						}
					}
				} else {
					login.store.clear().await?;
					None
				};
				if session.generation() != generation {
					if let Some(saved) = saved {
						saved.remove().await?;
					}
					return Err(SessionError::Changed);
				}
				session.memory_only.set(saved.is_none());
				session.accept(credentials, saved);
				Ok(())
			})
			.await?
	}

	pub(crate) fn logout_notice(&self) -> Option<&'static str> {
		self.logout_notice.get()
	}

	/// Clears the screen immediately. Storage cleanup and revocation then run in the background.
	pub(crate) async fn logout_to_login(&self, navigation: crate::routes::Navigation) {
		self.logout_with(|| navigation.replace(crate::routes::Login))
			.await
			.ok();
	}

	/// Ends this device's session as an expired one: the screen stays under
	/// the sign-in sheet, and a fresh sign-in returns to it. For an action
	/// the server allows only shortly after signing in.
	pub(crate) fn ask_to_sign_in_again(&self) {
		self.expire(self.generation());
	}

	/// Signs this device out once the account is deleted. The server ended
	/// every session with the account, so nothing is revoked: only what
	/// this device saved is cleared.
	pub(crate) async fn forget_deleted_account(&self, navigation: crate::routes::Navigation) {
		let (_, saved) = self.clear_local();
		navigation.replace(crate::routes::Login);
		self.clear_saved(saved).await.ok();
	}

	pub async fn logout(&self) -> Result<(), Error> {
		self.logout_with(|| {}).await
	}

	async fn logout_with(&self, local_done: impl FnOnce()) -> Result<(), Error> {
		let (credentials, saved) = self.clear_local();
		let generation = self.generation();
		local_done();
		let (refresh, cleared) = if let Some(saved) = saved {
			saved
				.store
				.clone()
				.mutate(async move { saved.take_for_logout().await })
				.await
				.unwrap_or((None, Err(StoreError::Invalid)))
		} else {
			(
				credentials
					.as_ref()
					.and_then(|credentials| credentials.refresh.clone()),
				Ok(()),
			)
		};
		let revoked = match credentials {
			Some(credentials) => self.revoke(credentials, refresh).await,
			None => Ok(()),
		};
		let notice = match (cleared.is_err(), revoked.is_err()) {
			(true, true) => {
				Some(
					"Signed out here. OpenBudget could not clear the saved sign-in or confirm the server session ended. When you’re online, sign in and choose Account settings → Sign out other devices.",
				)
			}
			(true, false) => {
				Some(
					"Signed out here. OpenBudget could not clear the saved sign-in. Sign in and sign out again to retry.",
				)
			}
			(false, true) => {
				Some(
					"Signed out here. OpenBudget could not confirm the server session ended. When you’re online, sign in and choose Account settings → Sign out other devices.",
				)
			}
			(false, false) => None,
		};
		if self.generation() == generation {
			self.logout_notice.set(notice);
		}
		cleared.map_err(|_| Error::Transport).and(revoked)
	}

	async fn revoke(&self, credentials: Credentials, refresh: Option<Secret>) -> Result<(), Error> {
		let now = now_ms();
		// Another tab can rotate both tokens without changing the binding.
		// Signing out its predecessor succeeds even though it ends nothing.
		let same_pair = refresh.is_none() || refresh == credentials.refresh;
		let usable = same_pair
			&& now > 0
			&& credentials
				.expires_at
				.is_some_and(|expiry| expiry > now.saturating_add(30_000));
		let token = if usable {
			credentials.token
		} else if let Some(refresh) = refresh {
			let fresh = Credentials::from(self.client.refresh(refresh.expose()).await?);
			if fresh.auth_user_id != credentials.auth_user_id {
				return Err(Error::InvalidPayload);
			}
			fresh.token
		} else {
			// A login without a usable refresh still gets a best-effort revocation.
			// A 200 for an unverifiable JWT cannot confirm it.
			self.client.logout(credentials.token.expose()).await?;
			return Err(Error::Transport);
		};
		self.client.logout(token.expose()).await
	}

	fn clear_local(&self) -> (Option<Credentials>, Option<SavedLogin>) {
		let previous = {
			let mut state = self.lock_state();
			let generation = state.generation.wrapping_add(1);
			// Detached requests can outlive sign-out and still own their guards.
			let active_requests = state.active_requests;
			let previous = std::mem::replace(
				&mut *state,
				State {
					generation,
					active_requests,
					..State::default()
				},
			);
			(previous.credentials, previous.binding)
		};
		SavedLogin::note(None);
		self.entities.set(HashMap::new());
		self.sidebar_collapsed.set(false);
		self.clear_slots();
		self.client.forget_reads();
		self.expired.set(false);
		self.unreachable.set(false);
		self.entry_email.set(String::new());
		previous
	}

	pub(super) async fn clear_saved(
		&self,
		binding: Option<SavedLogin>,
	) -> Result<(), SessionError> {
		if let Some(saved) = binding {
			saved
				.store
				.clone()
				.mutate(async move { saved.remove().await })
				.await??;
		}
		Ok(())
	}

	pub(super) fn saved_login(&self) -> Option<SavedLogin> {
		self.lock_state().binding.clone()
	}

	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	pub(crate) fn watch_sign_out(&self, navigation: crate::routes::Navigation) {
		use wasm_bindgen::JsCast;

		let session = self.clone();
		leptoskit::web::window_event_listener("storage", move |event| {
			let Some(event) = event.dyn_ref::<web_sys::StorageEvent>() else {
				return;
			};
			if event.key().is_some_and(|key| key != store::KEY)
				|| session
					.saved_login()
					.is_none_or(|login| !login.store.shared_browser())
			{
				return;
			}
			let current = session.store.web_binding();
			if session.forget_other_login(current.as_deref()) {
				navigation.replace(crate::routes::Login);
			}
		});
	}

	#[cfg(any(test, all(target_arch = "wasm32", feature = "web")))]
	pub(crate) fn forget_other_login(&self, current: Option<&str>) -> bool {
		let changed = self
			.binding()
			.is_some_and(|id| Some(id.as_str()) != current);
		if changed {
			self.clear_local();
		}
		changed
	}

	#[cfg(any(test, all(target_arch = "wasm32", feature = "web")))]
	pub(crate) fn binding(&self) -> Option<String> {
		self.saved_login().map(|login| login.id)
	}

	pub(super) fn authenticated(
		&self,
		generation: u64,
	) -> Result<(Credentials, Option<SavedLogin>), SessionError> {
		let state = self.lock_state();
		if state.generation != generation {
			return Err(SessionError::Changed);
		}
		let credentials = state.credentials.clone().ok_or(SessionError::SignedOut)?;
		Ok((credentials, state.binding.clone()))
	}

	pub(super) async fn renew(
		&self,
		generation: u64,
		credentials: Credentials,
		binding: Option<SavedLogin>,
	) -> Result<Credentials, SessionError> {
		let session = self.clone();
		let managed = binding.is_some();
		let store = binding
			.as_ref()
			.map_or_else(|| self.store.clone(), |saved| saved.store.clone());
		let refreshed = store
			.exclusive(async move {
				session.ensure_current(generation)?;
				if let Some(binding) = binding {
					session
						.exchange(&binding, generation, Some(&credentials.auth_user_id))
						.await
				} else {
					let refresh = credentials.refresh.ok_or(SessionError::SignedOut)?;
					let next = Credentials::from(session.client.refresh(refresh.expose()).await?);
					if next.auth_user_id != credentials.auth_user_id {
						return Err(SessionError::SignedOut);
					}
					Ok(next)
				}
			})
			.await?;
		let refreshed = match refreshed {
			Ok(refreshed) => refreshed,
			Err(SessionError::Changed) if managed => {
				if self.ensure_current(generation).is_ok() {
					self.clear_local();
				}
				return Err(SessionError::SignedOut);
			}
			Err(error) if refresh_refused(&error) => {
				self.expire(generation);
				return Err(SessionError::SignedOut);
			}
			Err(error) => return Err(error),
		};
		let mut state = self.lock_state();
		if state.generation != generation || state.credentials.is_none() {
			return Err(SessionError::Changed);
		}
		state.credentials = Some(refreshed.clone());
		Ok(refreshed)
	}

	/// Trades the saved refresh token for a new login and saves that.
	///
	/// The old token stays saved until the new one replaces it. The server
	/// takes a traded token once more for a few seconds, so a page closed or
	/// a connection lost mid-trade still restores; later than that it ends
	/// the session, which asks for a sign-in as a missing token would. Only
	/// a refusal clears what is saved.
	async fn exchange(
		&self,
		saved: &SavedLogin,
		generation: u64,
		account: Option<&str>,
	) -> Result<Credentials, SessionError> {
		let login = saved.clone();
		let begin = self.clone();
		let (refresh, signed_in_at) = saved
			.store
			.mutate(async move {
				let record = login.current().await?.ok_or(SessionError::Changed)?;
				let refresh = record.refresh.ok_or(SessionError::Changed)?;
				if begin.generation() != generation {
					return Err(SessionError::Changed);
				}
				Ok((refresh, record.signed_in_at))
			})
			.await??;

		let next = match self.client.refresh(refresh.expose()).await {
			Ok(auth) => {
				Some(Credentials::from(auth))
					.filter(|next| account.is_none_or(|id| id == next.auth_user_id))
			}
			Err(error) => {
				let error = SessionError::Request(error);
				if !refresh_refused(&error) {
					return Err(error);
				}
				None
			}
		};
		let login = saved.clone();
		let finish = self.clone();
		let next_for_write = next.clone();
		let installed = saved
			.store
			.mutate(async move {
				if finish.generation() != generation
					|| !login
						.current()
						.await?
						.is_some_and(|record| record.refresh.as_ref() == Some(&refresh))
				{
					return Ok(false);
				}
				if let Some(record) =
					next_for_write.and_then(|next| next.record(&login, signed_in_at))
				{
					login.store.write(&record).await?;
					return Ok(true);
				}
				login.store.clear().await?;
				Err(SessionError::SignedOut)
			})
			.await??;

		if !installed {
			// Logout can clear the record during the RPC. The response may
			// revoke that family, but must never recreate the local session.
			if let Some(credentials) = next {
				let _ = self.client.logout(credentials.token.expose()).await;
			}
			return Err(SessionError::Changed);
		}
		next.ok_or(SessionError::SignedOut)
	}
}

impl SavedLogin {
	async fn current(&self) -> Result<Option<Record>, StoreError> {
		Ok(self
			.store
			.read()
			.await?
			.filter(|record| record.binding == self.id))
	}

	async fn matching_record(&self, credentials: &Credentials) -> Result<Record, SessionError> {
		self.current()
			.await?
			.filter(|record| record.refresh == credentials.refresh)
			.ok_or(SessionError::Changed)
	}

	async fn remove(&self) -> Result<(), StoreError> {
		self.take_for_logout().await.1
	}

	async fn take_for_logout(&self) -> (Option<Secret>, Result<(), StoreError>) {
		let (refresh, stamp) = match self.current().await {
			Ok(Some(record)) => (record.refresh, record.signed_in_at),
			Ok(None) => return (None, Ok(())),
			Err(StoreError::Invalid) => (None, self.store.web().then(now_ms)),
			#[cfg(any(test, target_arch = "wasm32"))]
			Err(error) => {
				let _ = self.store.note_cleanup(true).await;
				return (None, Err(error));
			}
		};
		// Overwrite the credential before removal so a failed deletion leaves
		// only a tombstone that a later launch rejects and tries to clean up.
		let _ = self.store.note_cleanup(true).await;
		let _ = self
			.store
			.write(&Record {
				binding: "signed-out".into(),
				refresh: None,
				access: None,
				signed_in_at: stamp,
			})
			.await;
		let removed = self.store.clear().await;
		if removed.is_ok() {
			return (refresh, self.store.note_cleanup(false).await);
		}
		(refresh, removed)
	}
}

fn refresh_refused(error: &SessionError) -> bool {
	matches!(
		error,
		SessionError::SignedOut
			| SessionError::Request(Error::Server {
				status: 400 | 401 | 403,
				..
			})
			| SessionError::Request(Error::Server {
				exception: Some(
					ServerException::RefreshTokenExpired
						| ServerException::RefreshTokenNotFound
						| ServerException::RefreshTokenMalformed
						| ServerException::RefreshTokenInvalidSecret
				),
				..
			})
	)
}

impl From<StoreError> for SessionError {
	fn from(_: StoreError) -> Self {
		Self::Request(Error::Transport)
	}
}

#[cfg(all(target_arch = "wasm32", feature = "extension"))]
impl Session {
	pub(crate) fn watch_popup_sign_out(&self, navigation: crate::routes::Navigation) {
		use leptoskit::extension::Listener;
		use leptoskit::extension::storage;

		thread_local! {
			static LISTENER: std::cell::RefCell<Option<Listener>> = const { std::cell::RefCell::new(None) };
		}
		let session = self.clone();
		let listener = storage::on_changed(storage::SESSION, move |key, _| {
			if key != store::KEY {
				return;
			}
			let session = session.clone();
			let navigation = navigation.clone();
			crate::services::tasks::spawn(async move {
				let Ok(current) = session.store.read().await else {
					return;
				};
				if session
					.forget_other_login(current.as_ref().map(|record| record.binding.as_str()))
				{
					navigation.replace(crate::routes::Login);
				}
			});
		});
		LISTENER.replace(listener.ok());
	}

	pub(crate) async fn popup_path(&self, binding: &str) -> Option<String> {
		let (owner, path) = leptoskit::extension::storage::SESSION
			.get::<(String, String)>(store::POPUP_ROUTE)
			.await
			.ok()??;
		(self.binding().as_deref() == Some(binding) && owner == binding).then_some(path)
	}

	pub(crate) async fn save_popup_path(&self, binding: String, path: String) {
		let session = self.clone();
		let _ = self
			.store
			.exclusive(async move {
				let Ok(Some(record)) = session.store.read().await else {
					return;
				};
				if record.binding == binding && record.refresh.is_some() {
					let _ = leptoskit::extension::storage::SESSION
						.set(store::POPUP_ROUTE, &(binding, path))
						.await;
				}
			})
			.await;
	}
}

impl Session {
	/// Serialize security changes with refresh, including across browser tabs.
	/// Elevation replaces both credentials in the existing binding. Keeping
	/// its generation preserves the mounted view that receives backup codes.
	pub(crate) async fn verification(
		&self,
		generation: u64,
		action: openbudget_api::verification::Change,
	) -> Result<openbudget_api::verification::Changed, SessionError> {
		use openbudget_api::verification::Change;
		use openbudget_api::verification::Changed;

		self.ensure_current(generation)?;
		if matches!(action, Change::Status) {
			return self
				.request(|client, token| {
					async move { client.verification(&token, &Change::Status).await }
				})
				.await;
		}
		let _guard = self.refresh.lock().await;
		let (old, binding) = self.authenticated(generation)?;
		let store = binding
			.as_ref()
			.map_or_else(|| self.store.clone(), |login| login.store.clone());
		let session = self.clone();
		store
			.exclusive(async move {
				let _active = session.track_request();
				if let Some(saved) = &binding {
					saved.matching_record(&old).await?;
				}
				session.ensure_current(generation)?;
				// request_once discards late responses. A rotation must first
				// revoke the new bearer if this login can no longer accept it.
				let reply = session
					.client
					.verification(old.token.expose(), &action)
					.await;
				let Ok(Changed::Rotated { login, .. }) = &reply else {
					if let Some(saved) = &binding {
						saved.matching_record(&old).await?;
					}
					session.finish_request(generation)?;
					return reply.map_err(Into::into);
				};
				if login.auth_user_id != old.auth_user_id {
					session.expire(generation);
					return Err(SessionError::Changed);
				}
				if let Err(error) = session
					.install_verification(
						generation,
						old,
						binding,
						Credentials::from(login.clone()),
					)
					.await
				{
					session.expire(generation);
					// Never use Session::logout here. A different login may
					// already own both the app and the saved record.
					let _ = session.client.logout(&login.token).await;
					return Err(error);
				}
				reply.map_err(Into::into)
			})
			.await?
	}

	async fn install_verification(
		&self,
		generation: u64,
		old: Credentials,
		binding: Option<SavedLogin>,
		next: Credentials,
	) -> Result<(), SessionError> {
		if next.refresh.is_none() {
			return Err(SessionError::Changed);
		}
		if let Some(saved) = binding {
			let write = next.clone();
			let current = self.clone();
			saved
				.store
				.clone()
				.mutate(async move {
					let record = saved.matching_record(&old).await?;
					current.ensure_current(generation)?;
					let rotated = write
						.record(&saved, record.signed_in_at)
						.ok_or(SessionError::Changed)?;
					saved.store.write(&rotated).await?;
					Ok::<_, SessionError>(())
				})
				.await??;
		}
		let mut state = self.lock_state();
		if state.generation != generation || state.credentials.is_none() {
			return Err(SessionError::Changed);
		}
		state.credentials = Some(next);
		Ok(())
	}
}
