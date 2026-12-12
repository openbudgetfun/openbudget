//! A view an AI app made for the person: charts, figures or a what-if it
//! wrote with their budget's numbers. Claude, ChatGPT, Gemini and Grok show
//! it in the chat and link here, so it can be opened again, on a bigger
//! screen, or from an app that cannot show it.
//!
//! The view is drawn by the app's server in the same widget those apps use,
//! inside a sandboxed frame. Only the person whose AI app made it can open
//! it.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use uuid::Uuid;

use crate::components::calm;
use crate::routes::Home;
use crate::routes::Navigation;
use crate::services::reader;
use crate::services::reader::ViewProblem;
use crate::services::session;
use crate::services::tasks;
use crate::theme::INK_2;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct SavedView {
	pub view_id: String,
}

#[derive(Clone, Debug, PartialEq)]
enum Shown {
	Loading,
	Ready {
		view: Uuid,
		title: String,
		made_by: String,
	},
	Problem(ViewProblem),
}

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	if !session.is_signed_in() {
		return crate::routes::login::in_place(navigation);
	}
	let view = match navigation.current() {
		crate::routes::Route::SavedView(SavedView { view_id }) => Uuid::parse_str(&view_id).ok(),
		_ => None,
	};
	let Some(view) = view else {
		return page(navigation, Shown::Problem(ViewProblem::Missing));
	};

	let key = format!("{}:{view}", session.generation());
	let shown = remember_keyed(&key, || Shown::Loading);
	let _started = {
		let session = session.clone();
		remember_keyed(&key, move || {
			tasks::spawn(async move {
				let first = reader::render_view(&session, view, serde_json::json!({})).await;
				if shown.try_get_untracked().is_none() {
					return;
				}
				shown.set(match &first {
					Ok(drawn) => Shown::Ready {
						view,
						title: text(drawn, "title").unwrap_or_else(|| "View".to_owned()),
						made_by: text(drawn, "appName").unwrap_or_else(|| "an AI app".to_owned()),
					},
					Err(problem) => Shown::Problem(*problem),
				});
				#[cfg(all(target_arch = "wasm32", feature = "web"))]
				if let Ok(drawn) = first {
					crate::components::view_host::mount(session.clone(), view, drawn);
				}
			});
			true
		})
	};
	page(navigation, shown.get())
}

fn text(drawn: &serde_json::Value, key: &str) -> Option<String> {
	drawn
		.get(key)
		.and_then(serde_json::Value::as_str)
		.filter(|text| !text.trim().is_empty())
		.map(str::to_owned)
}

fn page(navigation: &Navigation, shown: Shown) -> Element {
	let heading = match &shown {
		Shown::Ready { title, .. } => title.clone(),
		_ => "View".to_owned(),
	};
	let body = match shown {
		Shown::Loading => calm::status("Drawing the view…"),
		Shown::Ready { view, made_by, .. } => {
			let note = Text(format!(
				"Made for you by {made_by}. It shows your numbers as they were when it was \
				 made. This is guidance, not financial advice."
			))
			.class("text-sm")
			.class(tone_class("text", INK_2));
			#[cfg(any(
				test,
				all(target_arch = "wasm32", feature = "native", not(feature = "web"))
			))]
			return browser_page(navigation, view, &heading, note);
			#[cfg(not(any(
				test,
				all(target_arch = "wasm32", feature = "native", not(feature = "web"))
			)))]
			View().class("gap-3").child(note).child(
				View()
					.id(format!("openbudget-view-{view}"))
					.class("w-full min-h-48"),
			)
		}
		Shown::Problem(ViewProblem::Missing) => Alert(
			"This view is not yours, has expired or was deleted. Ask your AI app to make it again.",
		)
		.class("text-base"),
		Shown::Problem(ViewProblem::NotOn) => {
			Alert("Views open in OpenBudget on the web. Open this link in your browser.")
				.class("text-base")
		}
		Shown::Problem(ViewProblem::SignedOut) => {
			Alert("Sign in to open this view.").class("text-base")
		}
		Shown::Problem(ViewProblem::Failed) => {
			Alert("The view could not be drawn. Check your connection and open the link again.")
				.role(Role::Status)
				.class("text-base")
		}
	};
	View()
		.class("mx-auto w-full max-w-4xl gap-4 p-4 md:p-8")
		.child(calm::back(navigation, "Home", Home))
		.child(Heading(1, heading).class("text-2xl md:text-3xl font-bold"))
		.child(body)
}

/// The interactive widget needs a browser. Keep the saved view in place
/// while the browser opens, so dismissing it comes back to the same page.
#[cfg(any(
	test,
	all(target_arch = "wasm32", feature = "native", not(feature = "web"))
))]
fn browser_page(navigation: &Navigation, view: Uuid, title: &str, note: Element) -> Element {
	use crate::components::sketch::SketchPrimary;
	use crate::routes::index::brand_mark;
	use crate::routes::index::entry_page;
	use crate::routes::index::entry_title;

	#[derive(Clone, Copy, PartialEq)]
	enum Browser {
		Idle,
		Opening,
		Failed,
	}

	let state = remember_keyed(&view, || Browser::Idle);
	let browser = state.get();
	let intro = View()
		.class("gap-3 md:gap-4")
		.child(calm::back(navigation, "Home", Home))
		.child(
			View()
				.class("flex-row items-center gap-3")
				.child(brand_mark("size-9 md:size-12"))
				.child(
					entry_title(title)
						.class("min-w-0 flex-1 text-3xl md:text-4xl")
						.class(crate::theme::LARGE_LEADING),
				),
		)
		.child(note);
	let main = View()
		.class("gap-4")
		.child(
			Text(
				"This interactive view opens in your browser. If asked, sign in with the same \
				 OpenBudget account.",
			)
			.class("text-base md:text-lg"),
		)
		.child(
			SketchPrimary("Open in browser")
				.enabled(browser != Browser::Opening)
				.on_press(move || {
					if !matches!(
						state.try_get_untracked(),
						Some(Browser::Idle | Browser::Failed)
					) {
						return;
					}
					state.set(Browser::Opening);
					tasks::spawn(async move {
						let opened = match reader::saved_view_url(view) {
							Some(url) => crate::receipt_entry::open_link(&url).await.is_ok(),
							None => false,
						};
						let _ = state.try_set(if opened {
							Browser::Idle
						} else {
							Browser::Failed
						});
					});
				}),
		)
		.children(match browser {
			Browser::Idle => None,
			Browser::Opening => Some(calm::status("Opening browser…")),
			Browser::Failed => {
				Some(Alert("Could not open your browser. Try again.").class("text-base"))
			}
		});
	entry_page(intro, main, None)
}
