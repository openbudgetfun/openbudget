//! Both clients complete the SDK's bound browser flow into the normal
//! rotating OpenBudget session. Only the web tab leaves the application.

use openbudget_messages::En;
use openbudget_messages::Messages;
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
	async fn finish(self, session: &Session, query: &str) -> Result<LoginStep, Error> {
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
	}
}

fn message(error: Error) -> String {
	match error {
		Error::Server { status: 409, .. } => En.auth_provider_conflict().into(),
		_ => failed(),
	}
}

fn failed() -> String {
	En.auth_provider_failed().into()
}

#[derive(Clone)]
struct Form {
	entry: Entry,
	options: RwSignal<Vec<String>>,
}

#[cfg(target_arch = "wasm32")]
pub(super) fn buttons(entry: &Entry) -> Option<Element> {
	let key = (entry.route == Route::Login, entry.generation);
	let form = Form {
		entry: entry.clone(),
		options: remember_keyed(&key, Vec::new),
	};
	let _started = remember_keyed(&key, {
		let form = form.clone();
		move || {
			tasks::spawn(async move {
				#[cfg(feature = "web")]
				if form.entry.navigation.current() == Route::Login
					&& let Some(reply) = platform::take_return()
				{
					form.clone().run(Action::Return(reply));
				}
				if let Ok(return_to) = platform::available().await
					&& form.entry.same_screen()
					&& let Ok(ids) = form
						.entry
						.session
						.client()
						.call::<_, Vec<String>>(
							"auth",
							"providerOptions",
							&json!({"returnTo": return_to}),
							None,
						)
						.await && form.entry.same_screen()
				{
					form.options.try_set(ids);
				}
			});
			true
		}
	});
	controls(&form.options.get(), entry.busy.get().is_some(), move |id| {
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

enum Action {
	Start(&'static str),
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	Return(Result<(Pending, String, bool), String>),
}

impl Form {
	fn offered(&self, provider: &str) -> bool {
		self.options
			.try_with_untracked(|ids| choices(ids).any(|id| id == provider))
			== Some(true)
	}

	fn run(self, action: Action) {
		let Some(mut interaction) = self.entry.start() else {
			return;
		};
		tasks::spawn(async move {
			let session = &self.entry.session;
			let result = async {
				let (pending, query, keep) = match action {
					#[cfg(all(target_arch = "wasm32", feature = "web"))]
					Action::Return(reply) => reply?,
					Action::Start(provider) => {
						if !self.offered(provider)
							|| !interaction.admit(self.entry.route == Route::Register).await
						{
							return Ok(());
						}
						if !self.offered(provider) {
							interaction.finish();
							return Ok(());
						}
						let launch = platform::prepare()
							.await
							.inspect_err(|_| interaction.finish())?;
						if !interaction.current() || !self.offered(provider) {
							interaction.finish();
							return Ok(());
						}
						let start: Value = session
							.client()
							.call(
								"auth",
								"startProvider",
								&json!({"provider": provider, "returnTo": launch.return_to}),
								None,
							)
							.await
							.map_err(|error| {
								interaction.failed(&error);
								failed()
							})?;
						if !interaction.current() || !self.offered(provider) {
							interaction.finish();
							return Ok(());
						}
						let pending = Pending {
							provider: provider.into(),
							token: start["token"].as_str().ok_or_else(failed)?.to_owned(),
						};
						let url = start["url"].as_str().ok_or_else(failed)?;
						let keep = session.keep_signed_in.get_untracked();
						let Some(reply) =
							platform::open(launch, url, pending, keep, &self, &mut interaction)
								.await?
						else {
							interaction.finish();
							return Ok(());
						};
						reply
					}
				};
				if !interaction.current() {
					interaction.finish();
					return Ok(());
				}
				let credentials = pending.finish(session, &query).await.map_err(|error| {
					interaction.failed(&error);
					message(error)
				})?;
				if !interaction.current() {
					interaction.finish();
					return Ok(());
				}
				session.keep_signed_in.set(keep);
				let credentials = match credentials {
					LoginStep::SignedIn(login) => login,
					LoginStep::Verify(step) => {
						interaction.pending(step, None);
						return Ok(());
					}
				};
				if interaction
					.save(credentials)
					.await
					.map_err(|_| En.auth_provider_save_failed().to_owned())?
				{
					self.entry.navigation.replace(Home);
				}
				Ok::<_, String>(())
			}
			.await;
			if let Err(message) = result
				&& interaction.current()
			{
				self.entry.problem.set(Some((Part::Form, message)));
			}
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
		_: &Form,
		_: &mut Interaction,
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
		form: &Form,
		interaction: &mut Interaction,
	) -> Result<Option<(Pending, String, bool)>, String> {
		let browser = WebAuth::new().map_err(|_| {
			interaction.finish();
			failed()
		})?;
		match browser.authenticate(&launch, url).await {
			Ok(address) => {
				let (_, query) = address.split_once('?').ok_or_else(failed)?;
				Ok(Some((pending, query.to_owned(), keep)))
			}
			Err(leptoskit_bridge::Error::Cancelled) => Ok(None),
			Err(leptoskit_bridge::Error::Unavailable) => {
				if interaction.current() {
					form.options.try_set(Vec::new());
				}
				Err(failed())
			}
			Err(_) => Err(failed()),
		}
	}
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod platform {
	use tokio::sync::oneshot;

	use super::*;

	pub(super) struct Launch {
		pub return_to: &'static str,
	}

	thread_local! {
		static SHEET: std::cell::RefCell<Option<(oneshot::Sender<()>, oneshot::Receiver<Option<String>>)>> = const { std::cell::RefCell::new(None) };
	}

	pub(super) fn sheet() -> (oneshot::Receiver<()>, oneshot::Sender<Option<String>>) {
		let (started, opened) = oneshot::channel();
		let (send, reply) = oneshot::channel();
		assert!(SHEET.replace(Some((started, reply))).is_none());
		(opened, send)
	}

	pub(super) async fn prepare() -> Result<Launch, String> {
		Ok(Launch {
			return_to: "fixture:/return",
		})
	}

	pub(super) async fn open(
		_: Launch,
		url: &str,
		pending: Pending,
		keep: bool,
		_: &Form,
		_: &mut Interaction,
	) -> Result<Option<(Pending, String, bool)>, String> {
		assert_eq!(url, "https://provider.test/start");
		let (started, reply) = SHEET.take().expect("unexpected sheet");
		started.send(()).unwrap();
		Ok(reply
			.await
			.map_err(|_| failed())?
			.map(|query| (pending, query, keep)))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_api::Fixture;
	use crate::test_api::auth;

	#[cfg(not(target_arch = "wasm32"))]
	#[tokio::test]
	async fn provider_hold_spans_one_sheet_redirect_and_save_or_explicit_cancellation() {
		use std::cell::Cell;
		use std::rc::Rc;

		use leptoskit::reactive::Owner;
		use tokio::task::LocalSet;
		use tokio::time::timeout;

		use super::super::tests::grant;
		use super::super::tests::settled;
		use crate::test_api::WAIT;
		use crate::test_api::credentials;

		LocalSet::new()
			.run_until(async {
				for outcome in [
					"success", "cancel", "route", "account", "lost", "conflict", "late",
				] {
					let mut api = Fixture::signed_out().await;
					let navigation = Navigation::new(Route::Login);
					let owner = Owner::new();
					let form = owner.with(|| Form {
						entry: Entry::new(
							&api.session,
							&navigation,
							RwSignal::new(None),
							RwSignal::new(None),
							Verification::new_for_test(),
						),
						options: RwSignal::new(vec!["apple".into()]),
					});
					let (opened, callback) = platform::sheet();
					let count = Rc::new(Cell::new(0));
					let permit = grant(&count);
					admission::next(async move { Ok(permit) });
					form.clone().run(Action::Start("apple"));
					form.clone().run(Action::Start("apple"));
					api.expect(
						"auth/startProvider",
						None,
						json!({"provider":"apple","returnTo":"fixture:/return"}),
					)
					.await
					.reply(json!({"token":"binding","url":"https://provider.test/start"}));
					assert_eq!(admission::LAST_SENSITIVE.get(), Some(false));
					timeout(WAIT, opened).await.unwrap().unwrap();
					assert_eq!(count.get(), 0);
					form.clone().run(Action::Start("apple"));
					let query = "state=fixture&code=example";
					match outcome {
						"cancel" => callback.send(None).unwrap(),
						"lost" => drop(callback),
						"route" => {
							navigation.navigate(crate::routes::ResetPassword);
							callback.send(Some(query.into())).unwrap();
						}
						"account" => {
							let mut replacement = credentials("replacement");
							replacement.auth_user_id = "other".into();
							api.session.sign_in(replacement);
							callback.send(Some(query.into())).unwrap();
						}
						_ => {
							callback.send(Some(query.into())).unwrap();
							let response = api
								.expect(
									"auth/finishProvider",
									None,
									json!({
										"provider":"apple","token":"binding","query":query
									}),
								)
								.await;
							assert_eq!(count.get(), 0);
							if outcome == "late" {
								navigation.navigate(crate::routes::ResetPassword);
							}
							if outcome == "conflict" {
								response.fail(409, json!({}));
							} else {
								response.reply(auth("access"));
							}
						}
					}
					settled(&count, u32::from(outcome != "lost")).await;
					assert!(form.entry.busy.get_untracked().is_none());
					if outcome == "account" {
						assert!(api.session.is_account("other"));
					}
					assert_eq!(
						api.session.is_signed_in(),
						matches!(outcome, "account" | "success")
					);
					assert_eq!(
						navigation.current(),
						match outcome {
							"success" => Route::Home,
							"route" | "late" => Route::ResetPassword,
							_ => Route::Login,
						}
					);
					api.quiet().await;
				}
			})
			.await;
	}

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
				assert_eq!(message(result.unwrap_err()), En.auth_provider_conflict());
				assert!(!session.is_signed_in());
			} else {
				let LoginStep::SignedIn(login) = result.unwrap() else {
					panic!("expected a complete login");
				};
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
