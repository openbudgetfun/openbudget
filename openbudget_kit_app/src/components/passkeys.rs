//! Only the platform prompts here. LeptosKit owns the WebAuthn ceremonies.
use leptoskit_auth::CreationChallengeResponse;
use leptoskit_auth::PublicKeyCredential;
use leptoskit_auth::RegisterPublicKeyCredential;
use leptoskit_auth::RequestChallengeResponse;

#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
mod platform {
	use wasm_bindgen::JsCast;
	use wasm_bindgen_futures::JsFuture;

	use super::*;

	pub fn available() -> bool {
		web_sys::window().is_some_and(|window| {
			let Ok(api) = url::Url::parse(&crate::services::configured_api_url()) else {
				return false;
			};
			window.is_secure_context()
				&& api.domain().is_some()
				&& window.location().origin().ok().as_deref()
					== Some(api.origin().ascii_serialization().as_str())
				&& js_sys::Reflect::has(&window, &"PublicKeyCredential".into()).unwrap_or(false)
				&& js_sys::Reflect::has(&window.navigator(), &"credentials".into()).unwrap_or(false)
		})
	}

	async fn response(
		promise: Result<js_sys::Promise, wasm_bindgen::JsValue>,
	) -> Option<web_sys::PublicKeyCredential> {
		JsFuture::from(promise.ok()?).await.ok()?.dyn_into().ok()
	}

	pub async fn create(options: CreationChallengeResponse) -> Option<RegisterPublicKeyCredential> {
		let device = web_sys::window()?.navigator().credentials();
		response(device.create_with_options(&options.into()))
			.await
			.map(Into::into)
	}

	pub async fn get(mut options: RequestChallengeResponse) -> Option<PublicKeyCredential> {
		// This is an explicit button, not a pending autofill request.
		options.mediation = None;
		let device = web_sys::window()?.navigator().credentials();
		response(device.get_with_options(&options.into()))
			.await
			.map(Into::into)
	}
}

#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
mod platform {
	use leptoskit_plugin_passkeys::guest::Passkeys;

	use super::*;

	pub fn available() -> bool {
		cfg!(all(
			native_passkeys,
			any(feature = "ios", feature = "macos", feature = "android")
		)) && Passkeys::new().is_ok()
	}

	pub async fn create(options: CreationChallengeResponse) -> Option<RegisterPublicKeyCredential> {
		let request = serde_json::to_string(&options.public_key).ok()?;
		let reply = Passkeys::new().ok()?.create(&request).await.ok()?;
		serde_json::from_str(&reply).ok()
	}

	pub async fn get(options: RequestChallengeResponse) -> Option<PublicKeyCredential> {
		let request = serde_json::to_string(&options.public_key).ok()?;
		let reply = Passkeys::new().ok()?.get(&request).await.ok()?;
		serde_json::from_str(&reply).ok()
	}
}

#[cfg(any(
	not(target_arch = "wasm32"),
	feature = "extension",
	not(any(feature = "web", feature = "native"))
))]
mod platform {
	use super::*;

	pub fn available() -> bool {
		false
	}
	pub async fn create(_: CreationChallengeResponse) -> Option<RegisterPublicKeyCredential> {
		None
	}
	pub async fn get(_: RequestChallengeResponse) -> Option<PublicKeyCredential> {
		None
	}
}

pub(crate) use platform::available;
pub(crate) use platform::create;
pub(crate) use platform::get;
