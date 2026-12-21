//! The person's own OpenAI-compatible provider for the Money Guide: save a
//! base URL, model and key, change them, or remove them.
//!
//! The key is write-only. The server never returns it, only its last four
//! characters; the screen never shows it again, never logs it, and wipes it
//! from the field and from memory once it is saved or the sheet closes.

use leptoskit::native::Keyboard;
use leptoskit::prelude::*;
use leptoskit::reactive::batch;
use openbudget_api::Error;
use openbudget_api::GuideProblem;
use openbudget_api::GuideProviderSettings;
use openbudget_api::ServerException;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm;
use crate::components::entry_form;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::remember_keyed;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::DISPLAY;

/// Which field a refusal belongs beside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
	BaseUrl,
	Model,
	Key,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Load {
	#[default]
	Loading,
	Failed,
	Ready(Option<GuideProviderSettings>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
	Saving,
	Removing,
}

#[derive(Clone, Debug, Default)]
struct State {
	load: Load,
	editing: bool,
	base_url: String,
	model: String,
	field: Option<(Field, &'static str)>,
	problem: Option<&'static str>,
	notice: Option<&'static str>,
	busy: Option<Busy>,
	confirm_remove: bool,
	/// Bumped when the fields are set for the reader, so they show it.
	version: u64,
}

/// The sheet's state, kept while it is open.
#[derive(Clone, Copy)]
pub(crate) struct Sheet {
	state: RwSignal<State>,
	/// The key being typed. Never cloned into `State`, never shown back.
	key: RwSignal<String>,
}

/// Overwrites the typed key and empties the field. The text control and
/// the request body are outside this screen's reach; this clears the copy
/// the screen holds.
fn wipe(key: RwSignal<String>) {
	key.try_update(|key| {
		let mut bytes = std::mem::take(key).into_bytes();
		bytes.fill(0);
		std::hint::black_box(&bytes);
	});
}

/// The problem a client-side check finds before anything is sent.
pub(crate) fn check(base_url: &str, model: &str, key: &str) -> Option<(Field, &'static str)> {
	let base_url = base_url.trim();
	if base_url.is_empty() {
		return Some((Field::BaseUrl, En.guide_provider_url_required()));
	}
	let authority = base_url
		.strip_prefix("https://")
		.map(|rest| rest.split(['/', '?', '#']).next().unwrap_or_default());
	if authority.is_none_or(|authority| authority.is_empty() || authority.contains('@')) {
		return Some((Field::BaseUrl, En.guide_provider_url_invalid()));
	}
	if model.trim().is_empty() {
		return Some((Field::Model, En.guide_provider_model_required()));
	}
	if key.trim().is_empty() {
		return Some((Field::Key, En.guide_provider_key_required()));
	}
	None
}

/// Where a refusal of a save belongs, and its words.
pub(crate) fn refusal(error: &SessionError) -> (Option<Field>, &'static str) {
	let SessionError::Request(Error::Server {
		exception: Some(ServerException::Guide(problem)),
		..
	}) = error
	else {
		return (None, En.guide_provider_save_error());
	};
	match problem {
		GuideProblem::BaseUrlInvalid => (Some(Field::BaseUrl), En.guide_provider_url_invalid()),
		GuideProblem::BaseUrlNotPublic => (Some(Field::BaseUrl), En.guide_provider_url_not_public()),
		GuideProblem::ModelMissing => (Some(Field::Model), En.guide_provider_model_required()),
		GuideProblem::KeyMissing => (Some(Field::Key), En.guide_provider_key_required()),
		GuideProblem::KeyStorageUnavailable | GuideProblem::ProviderUnavailable => {
			(None, En.guide_provider_key_storage())
		}
		_ => (None, En.guide_provider_save_error()),
	}
}

impl Sheet {
	/// The sheet's state for this account, read again when it opens.
	pub(crate) fn remember(session: &Session) -> Self {
		let generation = session.generation();
		Self {
			state: remember_keyed(&(generation, "guide-provider"), State::default),
			key: remember_keyed(&(generation, "guide-provider-key"), String::new),
		}
	}

	/// Reads the saved provider.
	pub(crate) fn load(self, session: &Session) {
		let session = session.clone();
		self.state.update(|state| {
			*state = State {
				version: state.version + 1,
				..State::default()
			};
		});
		wipe(self.key);
		tasks::spawn(async move {
			let result = session
				.request(|client, token| async move { client.guide_provider_settings(&token).await })
				.await;
			self.state.try_update(|state| {
				state.load = match result {
					Ok(saved) => Load::Ready(saved),
					Err(_) => Load::Failed,
				};
			});
		});
	}

	/// Puts the typed key away when the sheet closes.
	pub(crate) fn close(self) {
		wipe(self.key);
		self.state.try_update(|state| {
			state.editing = false;
			state.confirm_remove = false;
		});
	}

	fn save(self, session: &Session, changed: impl Fn() + Send + Sync + 'static) {
		let Some((base_url, model, busy)) = self
			.state
			.try_with_untracked(|state| (state.base_url.trim().to_owned(), state.model.trim().to_owned(), state.busy))
		else {
			return;
		};
		if busy.is_some() {
			return;
		}
		let problem = self
			.key
			.try_with_untracked(|key| check(&base_url, &model, key))
			.flatten();
		if let Some(problem) = problem {
			self.state.update(|state| {
				state.field = Some(problem);
				state.problem = None;
			});
			return;
		}
		self.state.update(|state| {
			state.busy = Some(Busy::Saving);
			state.field = None;
			state.problem = None;
			state.notice = None;
		});
		let session = session.clone();
		let key = self.key;
		tasks::spawn(async move {
			let result = session
				.request(move |client, token| {
					let (base_url, model) = (base_url.clone(), model.clone());
					let api_key = key.try_with_untracked(|key| key.trim().to_owned()).unwrap_or_default();
					async move {
						client
							.save_guide_provider_settings(&token, &base_url, &model, &api_key)
							.await
					}
				})
				.await;
			batch(|| match result {
				Ok(saved) => {
					wipe(key);
					self.state.try_update(|state| {
						state.busy = None;
						state.editing = false;
						state.load = Load::Ready(Some(saved));
						state.notice = Some(En.guide_provider_saved());
						state.version += 1;
					});
					changed();
				}
				Err(error) => {
					let (field, words) = refusal(&error);
					self.state.try_update(|state| {
						state.busy = None;
						match field {
							Some(field) => state.field = Some((field, words)),
							None => state.problem = Some(words),
						}
					});
				}
			});
		});
	}

	fn remove(self, session: &Session, changed: impl Fn() + Send + Sync + 'static) {
		if self.state.with_untracked(|state| state.busy.is_some()) {
			return;
		}
		self.state.update(|state| {
			state.busy = Some(Busy::Removing);
			state.problem = None;
			state.notice = None;
		});
		let session = session.clone();
		tasks::spawn(async move {
			let result = session
				.request(|client, token| async move { client.clear_guide_provider_settings(&token).await })
				.await;
			self.state.try_update(|state| {
				state.busy = None;
				state.confirm_remove = false;
				match result {
					Ok(()) => {
						state.load = Load::Ready(None);
						state.editing = false;
						state.base_url.clear();
						state.model.clear();
						state.notice = Some(En.guide_provider_removed());
						state.version += 1;
					}
					Err(_) => state.problem = Some(En.guide_provider_remove_error()),
				}
			});
			if result.is_ok() {
				changed();
			}
		});
	}

	fn edit(self, saved: Option<&GuideProviderSettings>) {
		let (base_url, model) = saved.map_or_else(Default::default, |saved| (saved.base_url.clone(), saved.model.clone()));
		wipe(self.key);
		self.state.update(|state| {
			state.editing = true;
			state.base_url = base_url;
			state.model = model;
			state.field = None;
			state.problem = None;
			state.notice = None;
			state.version += 1;
		});
	}
}

fn error_for(state: &State, field: Field) -> Option<String> {
	state
		.field
		.filter(|(at, _)| *at == field)
		.map(|(_, words)| words.to_owned())
}

fn form(sheet: Sheet, state: &State, saved: bool, session: &Session, changed: impl Fn() + Clone + Send + Sync + 'static) -> Element {
	let busy = state.busy;
	let base = {
		let input = TextInput()
			.keyboard(Keyboard::Url)
			.autocomplete("url")
			.placeholder(En.guide_provider_base_url_hint())
			.value(state.base_url.clone())
			.on_change(move |text| {
				let text = text.to_owned();
				sheet.state.update(|state| {
					state.base_url = text;
					if state.field.is_some_and(|(at, _)| at == Field::BaseUrl) {
						state.field = None;
					}
				});
			});
		entry_form::field(En.guide_provider_base_url(), input, error_for(state, Field::BaseUrl), 61)
	};
	let model = {
		let input = TextInput()
			.keyboard(Keyboard::Text)
			.autocomplete("off")
			.placeholder(En.guide_provider_model_hint())
			.value(state.model.clone())
			.on_change(move |text| {
				let text = text.to_owned();
				sheet.state.update(|state| {
					state.model = text;
					if state.field.is_some_and(|(at, _)| at == Field::Model) {
						state.field = None;
					}
				});
			});
		entry_form::field(En.guide_provider_model(), input, error_for(state, Field::Model), 62)
	};
	let key = {
		// The value is set only to empty it: once typed, the key lives in the
		// control and in `Sheet::key`, never in anything drawn back.
		let input = PasswordInput()
			.autocomplete("off")
			.placeholder(En.guide_provider_api_key_hint())
			.value(sheet.key.with_untracked(|key| key.clone()))
			.on_change(move |text| {
				let text = text.to_owned();
				sheet.key.set(text);
				sheet.state.update(|state| {
					if state.field.is_some_and(|(at, _)| at == Field::Key) {
						state.field = None;
					}
				});
			});
		entry_form::field(En.guide_provider_api_key(), input, error_for(state, Field::Key), 63)
	};
	let save = {
		let session = session.clone();
		let changed = changed.clone();
		entry_form::primary(
			En.guide_provider_save(),
			En.guide_provider_saving(),
			busy == Some(Busy::Saving),
			move || sheet.save(&session, changed.clone()),
		)
	};
	View()
		.class("w-full gap-3")
		.child(Text(En.guide_provider_intro()).class("w-full text-base"))
		.child(base)
		.child(model)
		.child(key)
		.children(saved.then(|| {
			Text(En.guide_provider_enter_key_again())
				.class("w-full text-sm")
				.class(crate::theme::TEXT_INK_2)
		}))
		.child(
			Text(En.guide_provider_privacy())
				.class("w-full text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(
			View()
				.class("w-full flex-row flex-wrap items-center gap-3")
				.child(save)
				.children(saved.then(|| {
					calm::action(En.guide_provider_cancel()).on_press(move || {
						wipe(sheet.key);
						sheet.state.update(|state| {
							state.editing = false;
							state.field = None;
						});
					})
				})),
		)
}

fn connected(sheet: Sheet, state: &State, saved: &GuideProviderSettings, session: &Session, changed: impl Fn() + Clone + Send + Sync + 'static) -> Element {
	let busy = state.busy;
	let label = |text: &str| {
		Text(text.to_owned())
			.class("w-full text-[0.8125rem] font-semibold")
			.class(crate::theme::TEXT_INK_2)
	};
	let replace_saved = saved.clone();
	let actions = if state.confirm_remove {
		let session = session.clone();
		View()
			.role(leptoskit::native::Role::Group)
			.aria_label(En.guide_provider_remove_title())
			.class("w-full gap-2")
			.child(Heading(3, En.guide_provider_remove_title()).class("text-base font-semibold"))
			.child(Text(En.guide_provider_remove_message()).class("w-full text-sm"))
			.child(
				View()
					.class("w-full flex-row flex-wrap items-center gap-3")
					.child(
						SketchPrimary(if busy == Some(Busy::Removing) {
							En.guide_provider_removing()
						} else {
							En.guide_provider_remove()
						})
						.class("w-auto px-4")
						.enabled(busy.is_none())
						.on_press(move || sheet.remove(&session, changed.clone())),
					)
					.child(calm::action(En.guide_provider_cancel()).on_press(move || {
						sheet.state.update(|state| state.confirm_remove = false);
					})),
			)
	} else {
		View()
			.class("w-full flex-row flex-wrap items-center gap-3")
			.child(calm::action(En.guide_provider_replace()).on_press(move || sheet.edit(Some(&replace_saved))))
			.child(calm::action(En.guide_provider_remove()).on_press(move || {
				sheet.state.update(|state| state.confirm_remove = true);
			}))
	};
	View()
		.class("w-full gap-3")
		.child(
			View()
				.class("w-full gap-1 rounded-lg border-2 px-3.5 py-3")
				.class(crate::theme::BORDER_RULE)
				.child(Heading(3, En.guide_provider_saved_title()).class("text-base font-semibold"))
				.child(label(En.guide_provider_base_url()))
				.child(Text(saved.base_url.clone()).class("w-full text-base"))
				.child(label(En.guide_provider_model()))
				.child(Text(saved.model.clone()).class("w-full text-base"))
				.child(label(En.guide_provider_api_key()))
				.child(
					Text(En.guide_provider_key_stored(&saved.key_hint))
						.aria_label(En.guide_provider_key_stored_label(&saved.key_hint))
						.class("w-full text-base"),
				)
				.child(
					Text(En.guide_provider_privacy())
						.class("w-full pt-1 text-sm")
						.class(crate::theme::TEXT_INK_2),
				),
		)
		.child(actions)
}

/// The sheet over the guide. `changed` runs after a save or a removal, so
/// the usage line can say who answers now.
pub(crate) fn sheet(
	sheet: Sheet,
	session: &Session,
	close: impl Fn() + Clone + Send + Sync + 'static,
	changed: impl Fn() + Clone + Send + Sync + 'static,
) -> Element {
	let state = sheet.state.get();
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(Heading(2, En.guide_provider_title()).class(DISPLAY).class("text-xl"))
		.child(ledger_layout::icon_button(En.guide_provider_close(), Icon::Close).on_press(close.clone()));
	let content = match &state.load {
		Load::Loading => calm::status(En.guide_provider_loading()),
		Load::Failed => {
			let session = session.clone();
			calm::error_retry(En.guide_provider_load_error(), move || sheet.load(&session))
		}
		Load::Ready(saved) if state.editing || saved.is_none() => {
			form(sheet, &state, saved.is_some(), session, changed)
		}
		Load::Ready(Some(saved)) => connected(sheet, &state, saved, session, changed),
		Load::Ready(None) => View(),
	};
	let body = View()
		.test_id("guide-provider")
		.class("w-full gap-3")
		.children(state.notice.map(|notice| Status(notice.to_owned()).class("w-full text-sm")))
		.children(state.problem.map(|problem| entry_form::error_text(problem.to_owned())))
		.child(content);
	ledger_layout::sheet(
		En.guide_provider_title(),
		"guide-provider-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		move || close(),
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Ported from "rejects a non-HTTPS base URL before calling the server".
	#[test]
	fn checks_the_fields_before_anything_is_sent() {
		assert_eq!(check("", "m", "k"), Some((Field::BaseUrl, En.guide_provider_url_required())));
		assert_eq!(
			check("http://api.example.com/v1", "m", "k"),
			Some((Field::BaseUrl, En.guide_provider_url_invalid()))
		);
		assert_eq!(
			check("https://user:secret@api.example.com/v1", "m", "k"),
			Some((Field::BaseUrl, En.guide_provider_url_invalid()))
		);
		assert_eq!(check("https://", "m", "k"), Some((Field::BaseUrl, En.guide_provider_url_invalid())));
		assert_eq!(
			check("https://api.example.com/v1", " ", "k"),
			Some((Field::Model, En.guide_provider_model_required()))
		);
		assert_eq!(
			check("https://api.example.com/v1", "m", ""),
			Some((Field::Key, En.guide_provider_key_required()))
		);
		assert_eq!(check("https://api.example.com/v1", "model-a", "sk-test-abcd"), None);
	}

	/// Ported from "shows the server validation message when saving fails":
	/// the refusal sits beside the field it is about, in the app's words.
	#[test]
	fn a_refused_save_is_said_beside_its_field() {
		let refused = |problem| {
			refusal(&SessionError::Request(Error::Server {
				status: 400,
				exception: Some(ServerException::Guide(problem)),
			}))
		};
		assert_eq!(refused(GuideProblem::BaseUrlNotPublic), (Some(Field::BaseUrl), En.guide_provider_url_not_public()));
		assert_eq!(refused(GuideProblem::BaseUrlInvalid).0, Some(Field::BaseUrl));
		assert_eq!(refused(GuideProblem::ModelMissing).0, Some(Field::Model));
		assert_eq!(refused(GuideProblem::KeyMissing).0, Some(Field::Key));
		assert_eq!(refused(GuideProblem::KeyStorageUnavailable), (None, En.guide_provider_key_storage()));
		assert_eq!(
			refusal(&SessionError::Request(Error::Transport)),
			(None, En.guide_provider_save_error())
		);
	}
}
