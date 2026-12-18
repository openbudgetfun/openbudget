//! Both clients complete the SDK's bound browser flow into the normal
//! rotating OpenBudget session. Only the web tab leaves the application.

use openbudget_messages::En;
use openbudget_messages::Messages;
#[cfg(target_arch = "wasm32")]
use serde_json::Value;
use serde_json::json;

use super::*;

const METHODS: [&str; 2] = ["apple", "google"];

fn choices(ids: &[String]) -> impl Iterator<Item = &'static str> + '_ {
	METHODS
		.into_iter()
		.filter(|id| ids.iter().any(|item| item == *id))
}

struct Pending {
	provider: String,
	token: String,
}

impl Pending {
	async fn finish(self, session: &Session, query: &str) -> Result<AuthSuccess, String> {
		session
			.client()
			.call(
				"auth",
				"finishProvider",
				&json!({
					"provider": self.provider, "token": self.token, "query": query,
				}),
				None,
			)
			.await
			.map_err(|error| {
				match error {
					Error::Server { status: 409, .. } => En.auth_provider_conflict().into(),
					_ => failed(),
				}
			})
	}
}

fn failed() -> String {
	En.auth_provider_failed().into()
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
struct Form {
	session: Session,
	navigation: Navigation,
	busy: RwSignal<bool>,
	problem: RwSignal<Problem>,
	options: RwSignal<Vec<String>>,
}

#[cfg(target_arch = "wasm32")]
pub(super) fn buttons(
	navigation: &Navigation,
	session: &Session,
	busy: RwSignal<bool>,
	problem: RwSignal<Problem>,
) -> Option<Element> {
	let key = (navigation.current() == Route::Login, session.generation());
	let form = Form {
		session: session.clone(),
		navigation: navigation.clone(),
		busy,
		problem,
		options: remember_keyed(&key, Vec::new),
	};
	let _started = remember_keyed(&key, {
		let form = form.clone();
		move || {
			tasks::spawn(async move {
				#[cfg(feature = "web")]
				if form.navigation.current() == Route::Login
					&& let Some(reply) = platform::take_return()
				{
					form.clone().run(Action::Return(reply));
				}
				if let Ok(return_to) = platform::available().await
					&& let Ok(ids) = form
						.session
						.client()
						.call::<_, Vec<String>>(
							"auth",
							"providerOptions",
							&json!({"returnTo": return_to}),
							None,
						)
						.await
				{
					form.options.try_set(ids);
				}
			});
			true
		}
	});
	controls(&form.options.get(), busy.get(), move |id| {
		form.clone().run(Action::Start(id))
	})
}

fn controls(
	ids: &[String],
	busy: bool,
	start: impl Fn(&'static str) + Clone + Send + Sync + 'static,
) -> Option<Element> {
	let mut buttons = choices(ids).peekable();
	buttons.peek()?;
	Some(View().class("gap-3").children(buttons.map(|id| {
		let start = start.clone();
		let label = if id == "apple" {
			En.auth_apple()
		} else {
			En.auth_google()
		};
		SketchButton(label)
			.enabled(!busy)
			.on_press(move || start(id))
	})))
}

#[cfg(target_arch = "wasm32")]
enum Action {
	Start(&'static str),
	#[cfg(feature = "web")]
	Return(Result<(Pending, String, bool), String>),
}

#[cfg(target_arch = "wasm32")]
impl Form {
	fn run(self, action: Action) {
		if self.busy.try_get_untracked() != Some(false) {
			return;
		}
		let route = self.navigation.current();
		let generation = self.session.generation();
		self.busy.set(true);
		self.problem.set(None);
		tasks::spawn(async move {
			let current = || {
				self.navigation.current() == route
					&& self.busy.try_get_untracked() == Some(true)
					&& self.session.generation() == generation
			};
			let result = async {
				let (pending, query, keep) = match action {
					#[cfg(feature = "web")]
					Action::Return(reply) => reply?,
					Action::Start(provider) => {
						let launch = platform::prepare().await?;
						let start: Value = self
							.session
							.client()
							.call(
								"auth",
								"startProvider",
								&json!({"provider": provider, "returnTo": launch.return_to}),
								None,
							)
							.await
							.map_err(|_| failed())?;
						if !current() {
							return Ok(());
						}
						let pending = Pending {
							provider: provider.into(),
							token: start["token"].as_str().ok_or_else(failed)?.to_owned(),
						};
						let url = start["url"].as_str().ok_or_else(failed)?;
						let keep = self.session.keep_signed_in.get_untracked();
						let Some(reply) =
							platform::open(launch, url, pending, keep, self.options).await?
						else {
							return Ok(());
						};
						reply
					}
				};
				if !current() {
					return Ok(());
				}
				let credentials = pending.finish(&self.session, &query).await?;
				if !current() {
					return Ok(());
				}
				self.session.keep_signed_in.set(keep);
				self.session
					.sign_in_persisted(credentials, generation)
					.await
					.map_err(|_| En.auth_provider_save_failed().to_owned())?;
				if self.navigation.current() == route {
					self.navigation.replace(Home);
				}
				Ok::<_, String>(())
			}
			.await;
			if let Err(message) = result
				&& current()
			{
				self.problem.set(Some((Part::Form, message)));
			}
			self.busy.try_set(false);
		});
	}
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod platform {
	use super::*;

	const KEY: &str = "openbudget.provider.pending";

	pub(super) struct Launch {
		pub return_to: String,
		storage: web_sys::Storage,
	}

	fn tab() -> Result<Launch, String> {
		let window = web_sys::window().ok_or_else(failed)?;
		let origin = window.location().origin().map_err(|_| failed())?;
		if crate::services::configured_api_url() != format!("{origin}/") {
			return Err(failed());
		}
		let storage = window.session_storage().ok().flatten().ok_or_else(failed)?;
		Ok(Launch {
			return_to: format!("{origin}/auth/native/return"),
			storage,
		})
	}

	pub(super) async fn prepare() -> Result<Launch, String> {
		tab()
	}

	pub(super) async fn available() -> Result<Option<String>, String> {
		Ok(Some(tab()?.return_to))
	}

	pub(super) async fn open(
		launch: Launch,
		url: &str,
		pending: Pending,
		keep: bool,
		_: RwSignal<Vec<String>>,
	) -> Result<Option<(Pending, String, bool)>, String> {
		let window = web_sys::window().ok_or_else(failed)?;
		if !url.starts_with("https://") {
			return Err(failed());
		}
		let record = json!([pending.provider, pending.token, keep]);
		launch
			.storage
			.set_item(KEY, &record.to_string())
			.map_err(|_| failed())?;
		if window.location().assign(url).is_err() {
			let _ = launch.storage.remove_item(KEY);
			return Err(failed());
		}
		Ok(None)
	}

	pub(super) fn take_return() -> Option<Result<(Pending, String, bool), String>> {
		let window = web_sys::window()?;
		let fragment = window.location().hash().ok()?;
		let query = fragment.strip_prefix("#provider-return=")?;
		Some((|| {
			let history = window.history().map_err(|_| failed())?;
			history
				.replace_state_with_url(&history.state().map_err(|_| failed())?, "", Some("/login"))
				.map_err(|_| failed())?;
			let storage = tab()?.storage;
			let record = storage.get_item(KEY).ok().flatten().ok_or_else(failed)?;
			storage.remove_item(KEY).map_err(|_| failed())?;
			let (provider, token, keep) = serde_json::from_str(&record).map_err(|_| failed())?;
			Ok((Pending { provider, token }, query.to_owned(), keep))
		})())
	}
}

#[cfg(all(target_arch = "wasm32", not(feature = "web")))]
mod platform {
	use leptoskit_plugin_web_auth::Session as Launch;
	use leptoskit_plugin_web_auth::guest::WebAuth;

	use super::*;

	pub(super) async fn available() -> Result<Option<String>, String> {
		WebAuth::new().map_err(|_| failed())?;
		#[cfg(feature = "android")]
		{
			let support = leptoskit_bridge::guest::Client::new("auth-tab-support")
				.and_then(|client| client.call(leptoskit_bridge::MethodId(0), &[]))
				.map_err(|_| failed())?
				.await
				.map_err(|_| failed())?;
			if &support[..] != [1] {
				return Err(failed());
			}
		}
		if cfg!(any(feature = "ios", feature = "android", feature = "macos")) {
			return Ok(Some(prepare().await?.return_to));
		}
		Ok(None)
	}

	pub(super) async fn prepare() -> Result<Launch, String> {
		WebAuth::new()
			.map_err(|_| failed())?
			.begin()
			.await
			.map_err(|_| failed())
	}

	pub(super) async fn open(
		launch: Launch,
		url: &str,
		pending: Pending,
		keep: bool,
		options: RwSignal<Vec<String>>,
	) -> Result<Option<(Pending, String, bool)>, String> {
		let browser = WebAuth::new().map_err(|_| failed())?;
		match browser.authenticate(&launch, url).await {
			Ok(address) => {
				let (_, query) = address.split_once('?').ok_or_else(failed)?;
				Ok(Some((pending, query.to_owned(), keep)))
			}
			Err(leptoskit_bridge::Error::Cancelled) => Ok(None),
			Err(leptoskit_bridge::Error::Unavailable) => {
				options.try_set(Vec::new());
				Err(failed())
			}
			Err(_) => Err(failed()),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_api::Fixture;
	use crate::test_api::auth;

	#[test]
	fn choices_are_limited_to_recognized_available_methods() {
		assert!(choices(&[]).next().is_none());
		let ids = ["unknown", "google", "google"].map(str::to_owned);
		assert_eq!(choices(&ids).collect::<Vec<_>>(), ["google"]);
		let ids = ["google", "apple"].map(str::to_owned);
		assert_eq!(choices(&ids).collect::<Vec<_>>(), METHODS);
	}

	#[test]
	fn only_the_available_button_can_launch_a_provider() {
		use std::sync::Mutex;

		use leptoskit_testing::WidgetTester;

		use crate::test_api::absent;
		use crate::test_api::button;

		let selected = Arc::new(Mutex::new(None));
		let clicked = selected.clone();
		let mut tester = WidgetTester::new(
			move || {
				let clicked = clicked.clone();
				controls(&["apple".into()], false, move |id| {
					*clicked.lock().unwrap() = Some(id);
				})
				.unwrap()
			},
			390.0,
			844.0,
		)
		.unwrap();
		absent(&tester, &button("Continue with Google"));
		tester.tap(&button("Continue with Apple")).unwrap();
		assert_eq!(*selected.lock().unwrap(), Some("apple"));
	}

	#[tokio::test]
	async fn finish_uses_the_original_binding_and_never_accepts_a_conflict() {
		let mut api = Fixture::signed_out().await;
		let session = api.session.clone();
		for conflict in [true, false] {
			let pending = Pending {
				provider: "apple".into(),
				token: "binding".into(),
			};
			let query = "state=first&code=example";
			let reply = async {
				let request = api
					.expect(
						"auth/finishProvider",
						None,
						json!({
							"provider":"apple", "token":"binding", "query":query
						}),
					)
					.await;
				if conflict {
					request.fail(409, json!({}));
				} else {
					request.reply(auth("access"));
				}
			};
			let (result, ()) = futures::join!(pending.finish(&session, query), reply);
			if conflict {
				assert_eq!(result.unwrap_err(), En.auth_provider_conflict());
				assert!(!session.is_signed_in());
			} else {
				let login = result.unwrap();
				assert_eq!(login.refresh_token.as_deref(), Some("refresh-token"));
				session
					.sign_in_persisted(login, session.generation())
					.await
					.unwrap();
				assert!(session.is_account("test-user"));
			}
		}
	}
}
