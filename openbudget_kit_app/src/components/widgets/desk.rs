//! What pressing a widget's button does.
//!
//! A button names an action and hands over a value. Opening a screen happens
//! at once. A question is typed into the Money guide and waits there. A
//! change goes to the server, which answers with what it would do in its own
//! words; this shows that on a sheet, and only the person's yes makes it
//! happen.

use std::sync::Arc;

use leptoskit::native::Live;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::EditPreview;
use openbudget_widgets::Press;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::is_edit;
use serde_json::Value;
use serde_json::json;

use super::Refusal;
use super::call;
use crate::components::calm;
use crate::components::calm::Unavailable as _;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::Form;
use crate::components::ledger_layout::Parts;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::notice;
use crate::components::ledger_layout::pane;
use crate::components::ledger_layout::sheet;
use crate::components::sketch::SketchPrimary;
use crate::remember_keyed;
use crate::routes;
use crate::routes::Navigation;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

/// Which widget a button belongs to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Subject {
	/// One the person keeps, by id. The server reads its document itself.
	Kept(String),
	/// One being written.
	Draft(Arc<WidgetSpec>),
	/// One in the gallery the person is only looking at. Its buttons do
	/// nothing until it is added.
	Look,
}

/// The one confirmation a screen has open, and the last thing it did.
#[derive(Clone, Default)]
struct Confirm {
	/// Counts presses, so the answer to an earlier one is dropped.
	turn: u64,
	/// The widget whose button was pressed.
	key: String,
	preview: Option<EditPreview>,
	/// Waiting for what a press would do, or for the change to be made.
	busy: bool,
	problem: Option<String>,
	/// Said once, beside the widgets: what was done, or why nothing was.
	notice: Option<String>,
	/// The notice says a change was made. It goes away by itself, where one
	/// that says why nothing happened stays until it is closed.
	passing: bool,
	/// Counts the notices, so each takes its own time to go.
	said: u64,
	/// Counts the changes made. Figures read before the last are old.
	made: u64,
}

impl Confirm {
	fn say_briefly(&mut self, message: String) {
		self.notice = Some(message);
		self.passing = true;
		self.said += 1;
	}
}

/// What a widget needs around it: whose budget it is in, and the
/// confirmation its buttons open.
#[derive(Clone)]
pub(crate) struct Desk {
	pub(crate) session: Session,
	pub(crate) navigation: Navigation,
	pub(crate) entity_id: String,
	/// Where a question goes on a screen that has its own message box.
	ask: Option<Arc<dyn Fn(String) + Send + Sync>>,
	state: RwSignal<Confirm>,
}

impl Desk {
	/// The screen's desk. Call it once in each screen that draws widgets.
	#[track_caller]
	pub(crate) fn remember(session: &Session, navigation: &Navigation, entity_id: &str) -> Self {
		Self {
			session: session.clone(),
			navigation: navigation.clone(),
			entity_id: entity_id.to_owned(),
			ask: None,
			state: remember_keyed(&(entity_id, session.generation()), Confirm::default),
		}
	}

	/// Hands a widget's question to `ask`, which types it into the message
	/// box on this screen instead of opening the Money guide.
	pub(crate) fn on_ask(mut self, ask: impl Fn(String) + Send + Sync + 'static) -> Self {
		self.ask = Some(Arc::new(ask));
		self
	}

	/// The widget last changed something with, and how many changes this
	/// screen has made. Read figures again when it grows.
	pub(crate) fn made(&self) -> (String, u64) {
		self.state.with(|state| (state.key.clone(), state.made))
	}

	/// Says `message` beside the widgets.
	pub(crate) fn say(&self, message: impl Into<String>) {
		let message = message.into();
		self.state.try_update(|state| {
			state.notice = Some(message);
			state.passing = false;
			state.said += 1;
		});
	}

	/// Says `message` until it has had time to be read.
	pub(crate) fn mention(&self, message: impl Into<String>) {
		let message = message.into();
		self.state.try_update(|state| state.say_briefly(message));
		self.let_go();
	}

	/// Takes a passing notice away once there was time to read it. The web
	/// does that in `theme.rs`, where it waits while someone points at it.
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	fn let_go(&self) {
		let state = self.state;
		let said = state.try_with_untracked(|state| state.passing.then_some(state.said));
		let Some(Some(said)) = said else {
			return;
		};
		tasks::spawn(async move {
			if leptoskit::query::try_sleep(std::time::Duration::from_secs(9))
				.await
				.is_ok()
			{
				state.try_update(|state| {
					if state.said == said {
						state.notice = None;
					}
				});
			}
		});
	}

	#[cfg(not(all(target_arch = "wasm32", feature = "native", not(feature = "web"))))]
	fn let_go(&self) {}

	/// Takes the last message away, because the person has moved on.
	pub(crate) fn hush(&self) {
		self.state.try_update(|state| state.notice = None);
	}

	/// Handles the press of a button in the widget `key` stands for.
	pub(crate) fn press(
		&self,
		key: &str,
		subject: &Subject,
		can_edit: bool,
		decimals: u8,
		action: String,
		value: Value,
	) {
		// The same reading the server gives it, so nothing that makes no
		// sense is sent, opened or typed anywhere.
		let press = match Press::read(&action, &value, decimals) {
			Ok(press) => press,
			Err(_) => return self.say(En.widgets_press_incomplete()),
		};
		if *subject == Subject::Look {
			return self.say(En.widgets_press_look());
		}
		match press {
			Press::Open(screen) => {
				if let Some(route) = super::screens::route(screen, &self.entity_id) {
					self.navigation.navigate(route);
				}
			}
			Press::Ask(question) => {
				if let Some(ask) = &self.ask {
					return ask(question);
				}
				super::leave_question(&self.entity_id, question);
				self.navigation.navigate(routes::Assistant {
					entity_id: self.entity_id.clone(),
				});
			}
			Press::Edit(_) if !can_edit => self.say(En.widgets_press_view_only()),
			Press::Edit(_) => {
				debug_assert!(is_edit(&action));
				self.preview(key, subject, action, value);
			}
		}
	}

	fn preview(&self, key: &str, subject: &Subject, action: String, value: Value) {
		if self.state.with_untracked(|state| state.busy) {
			return;
		}
		let mut args = json!({"action": action, "value": value});
		match subject {
			Subject::Kept(id) => args["widgetId"] = json!(id),
			Subject::Draft(spec) => {
				args["entityId"] = json!(self.entity_id);
				args["spec"] = json!(**spec);
			}
			Subject::Look => return,
		}
		let turn = self.state.with_untracked(|state| state.turn + 1);
		self.state.update(|state| {
			state.turn = turn;
			key.clone_into(&mut state.key);
			state.busy = true;
			state.preview = None;
			state.problem = None;
			state.notice = None;
		});
		let desk = self.clone();
		tasks::spawn(async move {
			let answer = call::<EditPreview>(&desk.session, "widget", "previewEdit", args).await;
			desk.state.try_update(|state| {
				if state.turn != turn {
					return;
				}
				state.busy = false;
				match answer {
					Ok(preview) => state.preview = Some(preview),
					Err(Refusal::Gone) => {}
					Err(refusal) => {
						state.notice = Some(refusal.words());
						state.passing = false;
					}
				}
			});
		});
	}

	fn confirm(&self) {
		let Some((turn, id)) = self.state.with_untracked(|state| {
			let preview = state.preview.as_ref()?;
			(!state.busy).then(|| (state.turn, preview.id.clone()))
		}) else {
			return;
		};
		self.state.update(|state| {
			state.busy = true;
			state.problem = None;
		});
		let desk = self.clone();
		tasks::spawn(async move {
			let answer = call::<String>(
				&desk.session,
				"widget",
				"confirmEdit",
				json!({"editId": id}),
			)
			.await;
			desk.state.try_update(|state| {
				if state.turn != turn {
					return;
				}
				state.busy = false;
				match answer {
					Ok(done) => {
						state.preview = None;
						state.say_briefly(En.widgets_made(&done));
						state.made += 1;
					}
					Err(Refusal::Gone) => state.preview = None,
					Err(refusal) => state.problem = Some(refusal.words()),
				}
			});
			desk.let_go();
		});
	}

	fn dismiss(&self) {
		// While the change is being made it can no longer be taken back, so
		// the sheet stays to say how it went.
		self.state.try_update(|state| {
			if state.preview.is_some() && !state.busy {
				state.preview = None;
				state.problem = None;
			}
		});
	}

	/// What was done, or why nothing was, until it is dismissed.
	pub(crate) fn notice(&self) -> Option<Element> {
		let (message, reading, passing, said) = self.state.with(|state| {
			let reading = state.busy && state.preview.is_none();
			(state.notice.clone(), reading, state.passing, state.said)
		});
		if reading {
			return Some(
				View()
					.aria_live(Live::Polite)
					.child(calm::status(En.widgets_press_reading())),
			);
		}
		let state = self.state;
		message.map(|message| {
			let shown = notice(message, None, None, move || {
				state.update(|state| state.notice = None);
			})
			.test_id("widget-notice")
			// Each is said afresh, or the second would wear the first one's
			// time out.
			.key(("notice", said));
			if passing {
				shown.data("passing", "")
			} else {
				shown
			}
		})
	}

	/// The sheet that says what a button would change, while one is open.
	pub(crate) fn sheet(&self) -> Option<Element> {
		let (preview, busy, problem) = self
			.state
			.with(|state| (state.preview.clone(), state.busy, state.problem.clone()));
		let preview = preview?;
		let close = {
			let desk = self.clone();
			move || desk.dismiss()
		};
		let header = View()
			.class("w-full flex-row items-start justify-between gap-2 px-4 pt-3")
			.child(
				Heading(2, preview.title.clone())
					.class(DISPLAY)
					.class("min-w-0 flex-1 text-2xl leading-tight"),
			)
			.child(icon_button(En.widgets_not_now(), Icon::Close).on_press(close.clone()));
		let body = View()
			.class("w-full gap-3")
			.child(changes(&preview))
			.children(preview.warnings.iter().map(|warning| {
				View()
					.class("w-full flex-row items-start gap-2 rounded-lg border-2 px-3 py-2")
					.class(BG_SUN_WASH)
					.class(BORDER_SUN_PEN)
					.child(
						View()
							.class("pt-0.5")
							.aria_hidden(true)
							.child(Icon::Alert.draw("size-5 shrink-0", SUN.pen)),
					)
					.child(
						Text(warning.clone())
							.class("min-w-0 flex-1 text-base")
							.class(LARGE_LEADING),
					)
			}))
			.children(
				problem.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN)),
			);
		let yes = {
			let desk = self.clone();
			SketchPrimary(if busy {
				En.widgets_confirming()
			} else {
				En.widgets_confirm()
			})
			.test_id("widget-confirm-yes")
			.class("w-full")
			.unavailable(busy.then_some(En.widgets_confirming()))
			.on_press(move || desk.confirm())
		};
		let no = calm::action(En.widgets_not_now())
			.test_id("widget-confirm-no")
			.class("self-center")
			.unavailable(busy.then_some(En.widgets_confirming()))
			.on_press(close.clone());
		Some(sheet(
			&preview.title,
			"widget-confirm",
			Form::Dialog,
			Parts::new(pane(body)).header(header).footer(
				View()
					.class("w-full gap-1 px-4 pt-2 pb-4")
					.child(yes)
					.child(no),
			),
			close,
		))
	}
}

/// Each figure the change touches, before and after.
fn changes(preview: &EditPreview) -> Element {
	View()
		.role(Role::List)
		.aria_label(En.widgets_changes())
		.class("w-full")
		.children(preview.changes.iter().map(|change| {
			let name = match &change.before {
				Some(before) => En.widgets_change_row(&change.label, before, &change.after),
				None => format!("{}: {}", change.label, change.after),
			};
			View()
				.role(Role::ListItem)
				.aria_label(name)
				.class(
					"relative min-h-11 w-full flex-row flex-wrap items-center justify-between gap-x-3 py-2",
				)
				.child(calm::row_rule(calm::Rule::Light))
				.child(
					Text(change.label.clone())
						.aria_hidden(true)
						.class("min-w-0 text-base font-semibold"),
				)
				.child(
					View()
						.aria_hidden(true)
						.class("min-w-0 grow flex-row flex-wrap items-center justify-end gap-x-2")
						.children(
							change
								.before
								.clone()
								.map(|before| Text(before).class("text-base").class(TEXT_INK_2)),
						)
						.children(
							change
								.before
								.is_some()
								.then(|| Icon::ArrowRight.draw("size-4 shrink-0", INK_2)),
						)
						.child(Text(change.after.clone()).class(FIGURES).class("text-lg")),
				)
		}))
}
