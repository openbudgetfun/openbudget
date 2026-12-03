use super::*;

#[derive(Clone)]
pub(super) struct Credentials {
	pub(super) token: Secret,
	pub(super) auth_user_id: String,
	refresh: Option<Secret>,
	expires_at: Option<i64>,
}

impl From<AuthSuccess> for Credentials {
	fn from(auth: AuthSuccess) -> Self {
		Self {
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
	fn record(&self, store: &Store, binding: String) -> Option<Record> {
		let refresh = self.refresh.clone()?;
		let access = if store.native_access() {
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
			binding,
			refresh: Some(refresh),
			access,
		})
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
}

impl Session {
	pub(crate) fn restoring(&self) -> bool {
		self.restoring.get()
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
			.exclusive(async move { session.restore_saved().await })
			.await;
		let restored = restored
			.ok()
			.and_then(Result::ok)
			.unwrap_or(Restoration::Rejected);
		before_render(restored).await;
		self.restoring.set(false);
	}

	#[cfg(any(
		test,
		all(target_arch = "wasm32", any(feature = "web", feature = "native"))
	))]
	async fn restore_saved(&self) -> Result<Restoration, StoreError> {
		let record = match self.store.read().await {
			Ok(Some(record)) => record,
			Ok(None) => return Ok(Restoration::Absent),
			Err(StoreError::Invalid) => {
				self.store.clear().await?;
				return Ok(Restoration::Rejected);
			}
			Err(error) => return Err(error),
		};
		let Some(refresh) = record.refresh else {
			// The last process may have spent the credential without saving its successor.
			self.store.clear().await?;
			return Ok(Restoration::Rejected);
		};
		let binding = record.binding;
		let credentials = match record.access {
			Some(access) if now_ms() > 0 && access.expires_at > now_ms() => {
				Credentials {
					token: access.token,
					auth_user_id: access.account,
					refresh: Some(refresh),
					expires_at: Some(access.expires_at),
				}
			}
			access => {
				match self
					.exchange(
						&binding,
						refresh,
						access.as_ref().map(|access| access.account.as_str()),
					)
					.await
				{
					Ok(credentials) => credentials,
					Err(SessionError::Request(Error::Transport)) => {
						return Err(StoreError::Unavailable);
					}
					Err(_) => return Ok(Restoration::Rejected),
				}
			}
		};
		self.accept(credentials, Some(binding));
		Ok(Restoration::Restored)
	}

	/// Publishes the login after replacing the saved credential for this browser or device.
	pub(crate) async fn sign_in_persisted(
		&self,
		auth: AuthSuccess,
		generation: u64,
	) -> Result<(), SessionError> {
		if !self.store.persistent() {
			if self.generation() != generation {
				return Err(SessionError::Changed);
			}
			self.sign_in(auth);
			return Ok(());
		}
		let _guard = self.refresh.lock().await;
		let session = self.clone();
		let credentials = Credentials::from(auth);
		self.store
			.exclusive(async move {
				if session.generation() != generation {
					return Err(SessionError::Changed);
				}
				let binding = session.store.binding(&credentials.auth_user_id)?;
				let record = credentials.record(&session.store, binding.clone());
				let saved = if let Some(record) = record {
					match session.store.write(&record).await {
						Ok(()) => Some(binding),
						Err(_) => {
							session.store.clear().await?;
							None
						}
					}
				} else {
					session.store.clear().await?;
					None
				};
				session.memory_only.set(saved.is_none());
				session.accept(credentials, saved);
				Ok(())
			})
			.await?
	}

	/// Clears local session and drafts before a best-effort server revocation.
	pub async fn logout(&self) -> Result<(), Error> {
		let (credentials, cleared) = {
			let _guard = self.refresh.lock().await;
			let (credentials, binding) = self.clear_local();
			(credentials, self.clear_saved(binding).await)
		};
		if let Some(credentials) = credentials {
			self.client.logout(credentials.token.expose()).await?;
		}
		cleared.map_err(|_| Error::Transport)
	}

	fn clear_local(&self) -> (Option<Credentials>, Option<String>) {
		let previous = {
			let mut state = self.state.lock().expect("session lock poisoned");
			let generation = state.generation.wrapping_add(1);
			let previous = std::mem::replace(
				&mut *state,
				State {
					generation,
					..State::default()
				},
			);
			(previous.credentials, previous.binding)
		};
		self.entities.set(HashMap::new());
		self.sidebar_collapsed.set(false);
		self.plan_history.clear();
		self.register_memory.clear();
		self.setup.clear();
		self.expired.set(false);
		self.entry_email.set(String::new());
		previous
	}

	pub(super) async fn clear_saved(&self, binding: Option<String>) -> Result<(), SessionError> {
		let Some(binding) = binding else {
			return Ok(());
		};
		let store = self.store.clone();
		self.store
			.exclusive(async move {
				match store.read().await {
					Ok(Some(record)) if record.binding != binding => Ok(()),
					Ok(None) => Ok(()),
					Ok(Some(_)) | Err(StoreError::Invalid) => store.clear().await,
					#[cfg(any(test, target_arch = "wasm32"))]
					Err(error) => Err(error),
				}
			})
			.await??;
		Ok(())
	}

	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	pub(crate) fn watch_sign_out(&self, navigation: crate::routes::Navigation) {
		use leptos::leptos_dom::helpers::window_event_listener_untyped;
		use reactive_graph::owner::on_cleanup;
		use wasm_bindgen::JsCast;

		let session = self.clone();
		let listener = window_event_listener_untyped("storage", move |event| {
			let Some(event) = event.dyn_ref::<web_sys::StorageEvent>() else {
				return;
			};
			if event.key().is_some_and(|key| key != store::KEY) {
				return;
			}
			let current = session.store.web_binding();
			if session.forget_other_login(current.as_deref()) {
				navigation.replace(crate::routes::Login);
			}
		});
		on_cleanup(move || listener.remove());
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
		self.state
			.lock()
			.expect("session lock poisoned")
			.binding
			.clone()
	}

	pub(super) fn authenticated(
		&self,
		generation: u64,
	) -> Result<(Credentials, Option<String>), SessionError> {
		let state = self.state.lock().expect("session lock poisoned");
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
		binding: Option<String>,
	) -> Result<Credentials, SessionError> {
		let session = self.clone();
		let managed = binding.is_some();
		let refreshed = self
			.store
			.exclusive(async move {
				session.ensure_current(generation)?;
				if let Some(binding) = binding {
					let saved = session
						.store
						.read()
						.await?
						.filter(|record| record.binding == binding);
					let refresh = saved
						.and_then(|record| record.refresh)
						.ok_or(SessionError::Changed)?;
					session
						.exchange(&binding, refresh, Some(&credentials.auth_user_id))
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
		let mut state = self.state.lock().expect("session lock poisoned");
		if state.generation != generation || state.credentials.is_none() {
			return Err(SessionError::Changed);
		}
		state.credentials = Some(refreshed.clone());
		Ok(refreshed)
	}

	async fn exchange(
		&self,
		binding: &str,
		refresh: Secret,
		account: Option<&str>,
	) -> Result<Credentials, SessionError> {
		// Serverpod revokes the entire family on reuse. Record the intent durably
		// before spending the credential, so a crash never replays a stale secret.
		let pending = Record {
			binding: binding.to_owned(),
			refresh: None,
			access: None,
		};
		self.store.write(&pending).await?;
		let response = self.client.refresh(refresh.expose()).await;
		if let Ok(auth) = response {
			let credentials = Credentials::from(auth);
			if account.is_none_or(|id| id == credentials.auth_user_id)
				&& let Some(next) = credentials.record(&self.store, pending.binding)
			{
				self.store.write(&next).await?;
				return Ok(credentials);
			}
		}
		// Even a transport failure can have committed on the server.
		self.store.clear().await?;
		Err(SessionError::SignedOut)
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
