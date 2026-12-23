//! Widgets on screen: drawing one in OpenBudget's own style, hearing its
//! buttons, and asking the person before anything changes.
//!
//! A widget's document is somebody else's words: an AI wrote it, and one
//! from the gallery came from a person nobody here knows. So everything
//! around it is the app's: the frame and its title bar, the sheet that says
//! in the server's words what a button would change, and the button that
//! makes it happen. A document can draw neither.

mod canvas;
mod desk;
mod inline;
mod screens;
pub(crate) mod settings;
pub(crate) mod share;
pub(crate) mod words;

use std::cell::Cell;
use std::thread::LocalKey;

use openbudget_api::DeserializeOwned;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::Figures;
use openbudget_widgets::Permissions;
use openbudget_widgets::WidgetSpec;
use serde_json::Value;

pub(crate) use self::canvas::Choose;
pub(crate) use self::canvas::canvas;
pub(crate) use self::canvas::picture;
pub(crate) use self::desk::Desk;
pub(crate) use self::desk::Subject;
pub(crate) use self::inline::Inline;
pub(crate) use self::inline::inline;
pub(crate) use self::screens::Offer;
pub(crate) use self::screens::offer;
use crate::components::guide::failure::Failure;
use crate::services::session::Session;
use crate::services::session::SessionError;

/// Why the server did not do something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
	/// The server's own sentence about this request, written for the person.
	Said(String),
	/// Why it could not be asked, or why the AI could not answer.
	Failed(Failure),
	/// The person signed out, or someone else signed in. The screen is on
	/// its way out, so there is nothing to say.
	Gone,
}

impl Refusal {
	/// What to tell the person, for a request that no AI answers.
	pub(crate) fn words(&self) -> String {
		match self {
			Self::Said(sentence) => sentence.clone(),
			Self::Failed(Failure::Network) => En.widgets_offline().to_owned(),
			Self::Failed(_) | Self::Gone => En.widgets_failed().to_owned(),
		}
	}
}

/// Asks the server something about widgets.
pub(crate) async fn call<T: DeserializeOwned + 'static>(
	session: &Session,
	endpoint: &'static str,
	method: &'static str,
	args: Value,
) -> Result<T, Refusal> {
	let answer = ask(session, endpoint, method, args).await?;
	T::deserialize(answer).map_err(|_| Refusal::Failed(Failure::Unknown))
}

/// The request itself, compiled once for every kind of answer: a copy for
/// each would be a good part of what the browser downloads for widgets.
async fn ask(
	session: &Session,
	endpoint: &'static str,
	method: &'static str,
	args: Value,
) -> Result<Value, Refusal> {
	let answer = session
		.request(move |client, token| {
			let args = args.clone();
			async move { client.call_or_reason(endpoint, method, &args, &token).await }
		})
		.await;
	match answer {
		Ok(Ok(answer)) => Ok(answer),
		Ok(Err(sentence)) => Err(Refusal::Said(sentence)),
		Err(SessionError::SignedOut | SessionError::Changed) => Err(Refusal::Gone),
		Err(error) => Err(Refusal::Failed(Failure::from(&error))),
	}
}

/// Something one screen leaves for the next, with the budget it is about.
type Left<T> = Cell<Option<(String, T)>>;

thread_local! {
	/// A question a widget's button left for the Money guide.
	static QUESTION: Left<String> = const { Cell::new(None) };
	/// A widget the Money guide made, for the screen that changes it.
	static DRAFT: Left<Draft> = const { Cell::new(None) };
	/// A widget just put on a dashboard, for that dashboard to show.
	static PLACED: Left<String> = const { Cell::new(None) };
	static WORD: Left<String> = const { Cell::new(None) };
}

fn leave<T>(slot: &'static LocalKey<Left<T>>, entity_id: &str, value: T) {
	slot.set(Some((entity_id.to_owned(), value)));
}

/// What was left for this budget, once.
fn take<T>(slot: &'static LocalKey<Left<T>>, entity_id: &str) -> Option<T> {
	let (budget, value) = slot.take()?;
	(budget == entity_id).then_some(value)
}

/// Leaves `question` for the Money guide's message box.
pub(crate) fn leave_question(entity_id: &str, question: String) {
	leave(&QUESTION, entity_id, question);
}

/// The question left for this budget's Money guide, once. The guide types it
/// into its message box; only the person sends it.
pub(crate) fn take_question(entity_id: &str) -> Option<String> {
	take(&QUESTION, entity_id)
}

/// A widget the Money guide made, on its way to the screen that changes it.
#[derive(Clone, Debug)]
pub(crate) struct Draft {
	pub(crate) spec: WidgetSpec,
	pub(crate) permissions: Permissions,
	pub(crate) figures: Figures,
}

/// Leaves `draft` for the Make a widget screen.
pub(crate) fn leave_draft(entity_id: &str, draft: Draft) {
	leave(&DRAFT, entity_id, draft);
}

/// The widget left to change in this budget, once.
pub(crate) fn take_draft(entity_id: &str) -> Option<Draft> {
	take(&DRAFT, entity_id)
}

/// Says that `widget` was just put on a dashboard in this budget, so opening
/// that dashboard goes to it.
pub(crate) fn leave_placed(entity_id: &str, widget: impl Into<String>) {
	leave(&PLACED, entity_id, widget.into());
}

/// Leaves a sentence for this budget's dashboards to say when they open.
pub(crate) fn leave_word(entity_id: &str, word: String) {
	leave(&WORD, entity_id, word);
}

/// The sentence left for this budget's dashboards, once.
pub(crate) fn take_word(entity_id: &str) -> Option<String> {
	take(&WORD, entity_id)
}

/// The widget to go to in this budget's dashboards, once.
pub(crate) fn take_placed(entity_id: &str) -> Option<String> {
	take(&PLACED, entity_id)
}
