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
	Ready { title: String, made_by: String },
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
		return page(navigation, Shown::Problem(ViewProblem::Missing), None);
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
	page(navigation, shown.get(), Some(view))
}

fn text(drawn: &serde_json::Value, key: &str) -> Option<String> {
	drawn
		.get(key)
		.and_then(serde_json::Value::as_str)
		.filter(|text| !text.trim().is_empty())
		.map(str::to_owned)
}

fn page(navigation: &Navigation, shown: Shown, view: Option<Uuid>) -> Element {
	let heading = match &shown {
		Shown::Ready { title, .. } => title.clone(),
		_ => "View".to_owned(),
	};
	let body = match shown {
		Shown::Loading => calm::status("Drawing the view…"),
		Shown::Ready { made_by, .. } => View()
			.class("gap-3")
			.child(
				Text(format!(
					"Made for you by {made_by}. It shows your numbers as they were when it was \
					 made. This is guidance, not financial advice."
				))
				.class("text-sm")
				.class(tone_class("text", INK_2)),
			)
			.child(frame(view)),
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

/// Where the widget's frame goes, once the first drawing is in.
fn frame(view: Option<Uuid>) -> Element {
	let id = view.map_or_else(String::new, |view| format!("openbudget-view-{view}"));
	View().id(id).class("w-full min-h-48")
}
