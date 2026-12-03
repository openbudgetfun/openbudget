//! Storage boundaries for the app's rotating credentials.

use std::fmt;
use std::future::Future;
use std::sync::Arc;

use serde_json::Value;

const VERSION: u64 = 1;
const MAX_RECORD_BYTES: usize = 2048;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(super) const KEY: &str = "openbudget.session";
#[cfg(all(target_arch = "wasm32", feature = "extension"))]
pub(super) const POPUP_ROUTE: &str = "openbudget.popup-route";

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Secret(String);

impl Secret {
	pub(super) fn new(value: String) -> Self {
		Self(value)
	}

	/// Only expose a credential at the wire or storage boundary.
	pub(super) fn expose(&self) -> &str {
		&self.0
	}

	pub(super) fn into_wire(self) -> String {
		self.0
	}
}

impl fmt::Debug for Secret {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("[REDACTED]")
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(super) enum StoreError {
	#[error("session storage is unavailable")]
	#[cfg(any(test, target_arch = "wasm32"))]
	Unavailable,
	#[error("the saved session is invalid")]
	Invalid,
}

pub(super) struct NativeAccess {
	pub(super) token: Secret,
	pub(super) expires_at: i64,
	pub(super) account: String,
}

pub(super) struct Record {
	pub(super) binding: String,
	pub(super) refresh: Option<Secret>,
	pub(super) access: Option<NativeAccess>,
}

impl Record {
	fn encode(&self, api: &str) -> Result<Secret, StoreError> {
		let mut value = serde_json::json!({
			"v": VERSION, "api": api, "session": self.binding,
		});
		if let Some(refresh) = &self.refresh {
			value["refresh"] = Value::from(refresh.expose());
		}
		if let Some(access) = &self.access {
			value["access"] = Value::from(access.token.expose());
			value["expiresAt"] = Value::from(access.expires_at);
			value["account"] = Value::from(access.account.as_str());
		}
		let encoded = value.to_string();
		if encoded.len() > MAX_RECORD_BYTES {
			return Err(StoreError::Invalid);
		}
		Ok(Secret::new(encoded))
	}

	pub(super) fn decode(raw: &Secret, api: &str, native: bool) -> Result<Self, StoreError> {
		if raw.expose().len() > MAX_RECORD_BYTES {
			return Err(StoreError::Invalid);
		}
		let value: Value = serde_json::from_str(raw.expose()).map_err(|_| StoreError::Invalid)?;
		let object = value.as_object().ok_or(StoreError::Invalid)?;
		let string = |key| nonempty(object.get(key).and_then(Value::as_str));
		if object.get("v").and_then(Value::as_u64) != Some(VERSION) || string("api") != Some(api) {
			return Err(StoreError::Invalid);
		}
		let binding = string("session").ok_or(StoreError::Invalid)?.to_owned();
		let refresh = string("refresh").map(|token| Secret::new(token.to_owned()));
		let access = if native && refresh.is_some() && object.len() == 7 {
			Some(NativeAccess {
				token: Secret::new(string("access").ok_or(StoreError::Invalid)?.to_owned()),
				expires_at: object
					.get("expiresAt")
					.and_then(Value::as_i64)
					.filter(|expiry| *expiry > 0)
					.ok_or(StoreError::Invalid)?,
				account: string("account").ok_or(StoreError::Invalid)?.to_owned(),
			})
		} else if object.len() == 3 + usize::from(refresh.is_some()) {
			None
		} else {
			return Err(StoreError::Invalid);
		};
		Ok(Self {
			binding,
			refresh,
			access,
		})
	}
}

fn nonempty(input: Option<&str>) -> Option<&str> {
	input.filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
}

#[derive(Clone)]
pub(super) enum SessionStore {
	Memory,
	#[cfg(test)]
	Test(Arc<TestStore>),
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	Native(leptoskit_plugin_secure_store::guest::SecureStore),
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	Web,
	#[cfg(all(target_arch = "wasm32", feature = "extension"))]
	Extension,
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct TestStore {
	lock: futures::lock::Mutex<()>,
	value: std::sync::Mutex<Option<Secret>>,
	native: bool,
	fail_ready_write: std::sync::atomic::AtomicBool,
}

#[derive(Clone)]
pub(super) struct Store {
	backend: SessionStore,
	api: Arc<str>,
}

impl Store {
	pub(super) fn memory() -> Self {
		Self {
			backend: SessionStore::Memory,
			api: Arc::from(""),
		}
	}

	pub(super) fn host() -> Self {
		let mut store = Self::memory();
		store.api = Arc::from(crate::services::configured_serverpod_api_url());

		#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
		if let Ok(secure_store) = leptoskit_plugin_secure_store::guest::SecureStore::new() {
			store.backend = SessionStore::Native(secure_store);
		}
		#[cfg(all(target_arch = "wasm32", feature = "web"))]
		if browser::locks().is_ok() {
			#[cfg(feature = "extension")]
			{
				store.backend = SessionStore::Extension;
			}
			#[cfg(not(feature = "extension"))]
			if browser::storage().is_ok() {
				store.backend = SessionStore::Web;
			}
		}
		store
	}

	#[cfg(test)]
	pub(super) fn test() -> Self {
		Self::test_backend(false)
	}

	#[cfg(test)]
	pub(super) fn test_backend(native: bool) -> Self {
		Self {
			backend: SessionStore::Test(Arc::new(TestStore {
				native,
				..TestStore::default()
			})),
			api: Arc::from("test"),
		}
	}

	#[cfg(test)]
	pub(super) fn fail_next_credential_write(&self) {
		if let SessionStore::Test(store) = &self.backend {
			store
				.fail_ready_write
				.store(true, std::sync::atomic::Ordering::Relaxed);
		}
	}

	pub(super) fn persistent(&self) -> bool {
		!matches!(self.backend, SessionStore::Memory)
	}

	pub(super) fn native_access(&self) -> bool {
		match &self.backend {
			#[cfg(test)]
			SessionStore::Test(store) => store.native,
			#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
			SessionStore::Native(_) => true,
			_ => false,
		}
	}

	/// A browser lock spans read, request and replacement across independent guests.
	pub(super) async fn exclusive<T: 'static>(
		&self,
		task: impl Future<Output = T> + 'static,
	) -> Result<T, StoreError> {
		match &self.backend {
			#[cfg(test)]
			SessionStore::Test(store) => {
				let _guard = store.lock.lock().await;
				Ok(task.await)
			}
			#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
			SessionStore::Web => browser::exclusive(task).await,
			#[cfg(all(target_arch = "wasm32", feature = "extension"))]
			SessionStore::Extension => browser::exclusive(task).await,
			_ => Ok(task.await),
		}
	}

	pub(super) fn binding(&self, account: &str) -> Result<String, StoreError> {
		#[cfg(all(target_arch = "wasm32", feature = "web"))]
		if self.persistent() {
			return web_sys::window()
				.ok_or(StoreError::Unavailable)?
				.crypto()
				.map(|crypto| crypto.random_uuid())
				.map_err(|_| StoreError::Unavailable);
		}
		Ok(format!("{account}-{}", super::now_ms()))
	}

	pub(super) async fn read(&self) -> Result<Option<Record>, StoreError> {
		let raw = match &self.backend {
			SessionStore::Memory => None,
			#[cfg(test)]
			SessionStore::Test(store) => store.value.lock().expect("store lock poisoned").clone(),
			#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
			SessionStore::Native(store) => {
				let bytes = store
					.get(native::key()?)
					.await
					.map_err(|_| StoreError::Unavailable)?;
				bytes
					.map(|bytes| {
						std::str::from_utf8(&bytes)
							.map(|value| Secret::new(value.to_owned()))
							.map_err(|_| StoreError::Invalid)
					})
					.transpose()?
			}
			#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
			SessionStore::Web => {
				browser::storage()?
					.get_item(KEY)
					.map_err(|_| StoreError::Unavailable)?
					.map(Secret::new)
			}
			#[cfg(all(target_arch = "wasm32", feature = "extension"))]
			SessionStore::Extension => {
				let value = leptoskit::extension::storage::SESSION
					.get::<Value>(KEY)
					.await
					.map_err(|_| StoreError::Unavailable)?;
				value
					.map(|value| {
						value
							.as_str()
							.map(|text| Secret::new(text.to_owned()))
							.ok_or(StoreError::Invalid)
					})
					.transpose()?
			}
		};
		raw.as_ref()
			.map(|raw| Record::decode(raw, &self.api, self.native_access()))
			.transpose()
	}

	pub(super) async fn write(&self, record: &Record) -> Result<(), StoreError> {
		#[cfg(test)]
		if let SessionStore::Test(store) = &self.backend
			&& record.refresh.is_some()
			&& store
				.fail_ready_write
				.swap(false, std::sync::atomic::Ordering::Relaxed)
		{
			return Err(StoreError::Unavailable);
		}
		self.replace(Some(record.encode(&self.api)?)).await
	}

	pub(super) async fn clear(&self) -> Result<(), StoreError> {
		self.replace(None).await?;
		#[cfg(all(target_arch = "wasm32", feature = "extension"))]
		leptoskit::extension::storage::SESSION
			.remove(POPUP_ROUTE)
			.await
			.map_err(|_| StoreError::Unavailable)?;
		Ok(())
	}

	async fn replace(&self, _raw: Option<Secret>) -> Result<(), StoreError> {
		match &self.backend {
			SessionStore::Memory => Ok(()),
			#[cfg(test)]
			SessionStore::Test(store) => {
				*store.value.lock().expect("store lock poisoned") = _raw;
				Ok(())
			}
			#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
			SessionStore::Native(store) => {
				let key = native::key()?;
				match _raw {
					Some(raw) => store.set(key, raw.expose().as_bytes()).await,
					None => store.delete(key).await,
				}
				.map_err(|_| StoreError::Unavailable)
			}
			#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
			SessionStore::Web => {
				let storage = browser::storage()?;
				match _raw {
					Some(raw) => storage.set_item(KEY, raw.expose()),
					None => storage.remove_item(KEY),
				}
				.map_err(|_| StoreError::Unavailable)
			}
			#[cfg(all(target_arch = "wasm32", feature = "extension"))]
			SessionStore::Extension => {
				let store = leptoskit::extension::storage::SESSION;
				match _raw {
					Some(raw) => store.set(KEY, &raw.expose()).await,
					None => store.remove(KEY).await,
				}
				.map_err(|_| StoreError::Unavailable)
			}
		}
	}

	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	pub(super) fn web_binding(&self) -> Option<String> {
		let raw = browser::storage().ok()?.get_item(KEY).ok()??;
		Record::decode(&Secret::new(raw), &self.api, false)
			.ok()
			.map(|record| record.binding)
	}
}

#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
mod native {
	use leptoskit_plugin_secure_store::Key;

	use super::StoreError;

	pub(super) fn key() -> Result<Key<'static>, StoreError> {
		Key::new("openbudget", "session").map_err(|_| StoreError::Invalid)
	}
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod browser {
	use std::future::Future;

	use js_sys::Function;
	use js_sys::Promise;
	use js_sys::Reflect;
	use wasm_bindgen::JsCast;
	use wasm_bindgen::JsValue;
	use wasm_bindgen::closure::Closure;
	use wasm_bindgen_futures::JsFuture;
	use wasm_bindgen_futures::future_to_promise;

	use super::KEY;
	use super::StoreError;

	#[cfg(not(feature = "extension"))]
	pub(super) fn storage() -> Result<web_sys::Storage, StoreError> {
		web_sys::window()
			.ok_or(StoreError::Unavailable)?
			.local_storage()
			.map_err(|_| StoreError::Unavailable)?
			.ok_or(StoreError::Unavailable)
	}

	pub(super) fn locks() -> Result<(JsValue, Function), StoreError> {
		// web-sys gates LockManager on unstable APIs. Use the browser's stable API.
		let navigator = web_sys::window()
			.ok_or(StoreError::Unavailable)?
			.navigator();
		let manager = Reflect::get(&navigator, &JsValue::from_str("locks"))
			.map_err(|_| StoreError::Unavailable)?;
		let request = Reflect::get(&manager, &JsValue::from_str("request"))
			.and_then(JsCast::dyn_into::<Function>)
			.map_err(|_| StoreError::Unavailable)?;
		Ok((manager, request))
	}

	pub(super) async fn exclusive<T: 'static>(
		task: impl Future<Output = T> + 'static,
	) -> Result<T, StoreError> {
		let (manager, request) = locks()?;
		let (send, receive) = futures::channel::oneshot::channel();
		let callback = Closure::once_assert_unwind_safe(move |_: JsValue| {
			future_to_promise(async move {
				let _ = send.send(task.await);
				Ok(JsValue::UNDEFINED)
			})
		});
		let done = request
			.call2(&manager, &JsValue::from_str(KEY), callback.as_ref())
			.and_then(JsCast::dyn_into::<Promise>)
			.map_err(|_| StoreError::Unavailable)?;
		JsFuture::from(done)
			.await
			.map_err(|_| StoreError::Unavailable)?;
		receive.await.map_err(|_| StoreError::Unavailable)
	}
}
