//! Writing to one AI app: the few steps it needs, and a postmark that lands
//! once it has been here.
//!
//! The page asks the server now and then whether the app has arrived. It
//! never asks for a key: the app signs in on the connect screen, and an
//! access token is made here and copied out, not typed in.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::AgentConnection;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::AiApp;
use super::PAGE;
use super::address;
use super::introduced;
use super::mail;
use super::read;
use crate::components::access_tokens;
use crate::components::calm;
use crate::components::sketch;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::remember_keyed;
use crate::routes::Navigation;
use crate::routes::YourAi;
use crate::services::reader;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

/// How long to wait between looks.
const LOOK_EVERY_MS: u32 = 5_000;
/// How many times to look before asking the person to: ten minutes' worth.
const LOOKS: u32 = 120;

/// One thing to do.
enum Step {
	/// Something to copy, with the words before it.
	Copy(&'static str, String),
	/// A page to open, by the button's words and its address.
	Open(&'static str, &'static str, &'static str),
	Say(String),
}

/// What the app needs, in order.
fn steps(app: AiApp) -> Vec<Step> {
	let address = address();
	let sign = Step::Say(En.your_ai_step_sign(app.name()));
	let terminal = |command: String| {
		vec![
			Step::Copy(En.your_ai_step_terminal(), command),
			Step::Say(En.your_ai_step_browser().to_owned()),
		]
	};
	match app {
		AiApp::Claude => vec![
			Step::Copy(En.your_ai_step_address(), address),
			Step::Open(
				En.your_ai_step_claude(),
				En.your_ai_open_claude(),
				"https://claude.ai/customize/connectors",
			),
			sign,
		],
		AiApp::ChatGpt => vec![
			Step::Copy(En.your_ai_step_address(), address),
			Step::Open(
				En.your_ai_step_chatgpt(),
				En.your_ai_open_chatgpt(),
				"https://chatgpt.com/",
			),
			sign,
		],
		AiApp::Gemini => vec![
			Step::Copy(En.your_ai_step_address(), address),
			Step::Open(
				En.your_ai_step_gemini(),
				En.your_ai_open_gemini(),
				"https://gemini.google.com/",
			),
			sign,
		],
		AiApp::ClaudeCode => terminal(format!(
			"claude mcp add --scope user --transport http openbudget {address} && claude mcp login openbudget"
		)),
		// Adding a server that signs in with OAuth starts the sign-in itself.
		AiApp::Codex => terminal(format!("codex mcp add openbudget --url {address}")),
		AiApp::OpenCode => terminal(format!(
			"opencode mcp add openbudget --global --url {address} && opencode mcp auth openbudget"
		)),
		AiApp::Cursor => vec![
			Step::Copy(
				En.your_ai_step_cursor_copy(),
				// The spaces let a narrow screen wrap it.
				format!("{{ \"mcpServers\": {{ \"openbudget\": {{ \"url\": \"{address}\" }} }} }}"),
			),
			Step::Say(En.your_ai_step_cursor_paste().to_owned()),
			sign,
		],
		AiApp::Other => vec![
			Step::Copy(En.your_ai_step_address(), address),
			Step::Say(En.your_ai_step_other().to_owned()),
			Step::Say(En.your_ai_step_other_sign().to_owned()),
		],
	}
}

/// What limits who can connect the app, or what to do when a step stalls.
fn notes(app: AiApp) -> &'static [fn() -> &'static str] {
	match app {
		AiApp::Claude => &[|| En.your_ai_note_claude_free(), || En.your_ai_note_claude_phone()],
		AiApp::ChatGpt => &[|| En.your_ai_note_chatgpt()],
		AiApp::Gemini => &[|| En.your_ai_note_gemini(), || En.your_ai_note_gemini_phone()],
		AiApp::Codex => &[|| En.your_ai_note_codex()],
		AiApp::ClaudeCode | AiApp::OpenCode | AiApp::Cursor | AiApp::Other => &[],
	}
}

/// Whether the app has turned up since the page opened.
#[derive(Clone, Debug, PartialEq)]
enum Arrival {
	Waiting,
	/// Nothing came for a while, so the page stopped looking.
	Paused,
	/// This connection is new and has not asked for anything yet.
	Signed(AgentConnection),
	/// This connection asked for something.
	Here(AgentConnection),
}

/// The connection that turned up between two looks at the list: a new one, or
/// one that looks like `app` and has been used since.
fn arrived(app: AiApp, before: &[AgentConnection], now: &[AgentConnection]) -> Option<Arrival> {
	let mut signed = None;
	for connection in now {
		let used = match before.iter().find(|old| old.id == connection.id) {
			None if connection.last_used_at.is_none() => {
				signed.get_or_insert_with(|| Arrival::Signed(connection.clone()));
				false
			}
			None => true,
			Some(old) => {
				AiApp::looks_like(&connection.name) == app
					&& app != AiApp::Other
					&& connection.last_used_at != old.last_used_at
			}
		};
		if used {
			return Some(Arrival::Here(connection.clone()));
		}
	}
	signed
}

/// What the page knows about the app it waits for.
#[derive(Clone)]
struct Watch {
	session: Session,
	app: AiApp,
	/// The connections when the page opened.
	before: RwSignal<Option<Vec<AgentConnection>>>,
	arrival: RwSignal<Arrival>,
}

impl Watch {
	/// Looks every few seconds until the app has asked for something, the
	/// page is left, or it has been long enough. A look that fails is only
	/// a look missed.
	fn start(self) {
		tasks::spawn(async move {
			for _ in 0..LOOKS {
				let now = read(&self.session).await;
				if self.arrival.try_get_untracked().is_none() {
					return;
				}
				if let Some(now) = now {
					match self.before.get_untracked() {
						None => self.before.set(Some(now)),
						Some(before) => {
							if let Some(arrival) = arrived(self.app, &before, &now) {
								let done = matches!(arrival, Arrival::Here(_));
								if self.arrival.get_untracked() != arrival {
									self.arrival.set(arrival);
								}
								if done {
									return;
								}
							}
						}
					}
				}
				reader::wait(LOOK_EVERY_MS).await;
				if self.arrival.try_get_untracked().is_none() {
					return;
				}
			}
			if self.arrival.get_untracked() == Arrival::Waiting {
				self.arrival.set(Arrival::Paused);
			}
		});
	}

	fn panel(&self, navigation: &Navigation, route: &YourAi) -> Element {
		let name = self.app.name();
		let not_yet = || mail::postmark(None, INK_3);
		let arrival = self.arrival.get();
		let now = crate::services::current_unix_ms().unwrap_or(0);
		let whose = match &arrival {
			Arrival::Signed(app) | Arrival::Here(app) => Some(introduced(app, now)),
			Arrival::Waiting | Arrival::Paused => None,
		};
		let inked = matches!(arrival, Arrival::Here(_));
		let (mark, title, body, action) = match arrival {
			Arrival::Waiting => (
				not_yet(),
				En.your_ai_waiting(name),
				En.your_ai_waiting_about(name),
				None,
			),
			Arrival::Paused => {
				let watch = self.clone();
				(
					not_yet(),
					En.your_ai_paused(name),
					En.your_ai_paused_about().to_owned(),
					Some(calm::action(En.your_ai_look_now()).on_press(move || {
						watch.arrival.set(Arrival::Waiting);
						watch.clone().start();
					})),
				)
			}
			Arrival::Signed(app) => (
				not_yet(),
				En.your_ai_signed(&app.name),
				En.your_ai_signed_about().to_owned(),
				None,
			),
			Arrival::Here(app) => {
				let (navigation, letters) = (navigation.clone(), YourAi::new(route.entity_id.clone()));
				(
					mail::postmark(Some(En.your_ai_stamp_hello()), MINT.pen),
					En.your_ai_here(&app.name),
					En.your_ai_here_about().to_owned(),
					Some(
						calm::action(En.your_ai_see_letter())
							.on_press(move || navigation.navigate(letters.clone())),
					),
				)
			}
		};
		View()
			.test_id("your-ai-arrival")
			.class("w-full items-center gap-2 min-[1024px]:w-[270px] min-[1024px]:shrink-0")
			.child(mark.class("relative min-[1024px]:mb-2").class(if inked {
				// The waves of an inked postmark sit on its right; a ring alone is centred.
				"-rotate-[8deg]"
			} else {
				"left-[2rem]"
			}))
			.child(
				Status(title)
					.class("text-center text-lg font-bold")
					.class(LARGE_LEADING),
			)
			.children(whose.map(|whose| {
				Text(whose)
					.class("max-w-xs text-center text-sm")
					.class(TEXT_INK_2)
			}))
			.child(
				Text(body)
					.class("max-w-xs text-center text-base")
					.class(TEXT_INK_2),
			)
			.children(action)
	}
}

pub(super) fn page(
	session: &Session,
	navigation: &Navigation,
	route: &YourAi,
	app: AiApp,
) -> Element {
	let key = (session.generation(), app.slug());
	let watch = Watch {
		session: session.clone(),
		app,
		before: remember_keyed(&(key, "your-ai-before"), || None),
		arrival: remember_keyed(&(key, "your-ai-arrival"), || Arrival::Waiting),
	};
	{
		let watch = watch.clone();
		remember_keyed(&(key, "your-ai-watch"), move || {
			watch.start();
			true
		});
	}
	let title = En.your_ai_dear(app.name());
	let (hue, doodle) = app.stamp();
	let stamp = mail::stamp(hue, doodle);
	let letter = View()
		.class("gap-5 px-5 pb-6 pt-5 min-[600px]:px-6")
		.child(
			View()
				.class("flex-row items-start justify-between gap-3")
				.child(
					View()
						.class("min-w-0 flex-1 gap-1")
						.child(
							Heading(1, title.clone())
								.class(DISPLAY)
								.class("text-3xl")
								.class(LARGE_LEADING)
								.focus_on(calm::on_arrival(&title, FocusRequest::new())),
						)
						.child(
							Text(En.your_ai_lives())
								.class("text-lg")
								.class(LARGE_LEADING)
								.class(TEXT_INK_2),
						),
				)
				.child(stamp.class("rotate-[3deg]")),
		)
		.child(
			View()
				.role(Role::List)
				.aria_label(En.your_ai_steps())
				.class("gap-5")
				.children(
					(1..)
						.zip(steps(app))
						.map(|(number, step)| step_row(&(key, "your-ai-copied", number), number, step)),
				),
		);
	calm::column("max-w-[60rem]")
		.test_id(PAGE)
		.class("gap-6")
		.child(calm::back(
			navigation,
			En.your_ai_title(),
			YourAi::new(route.entity_id.clone()),
		))
		.child(
			View()
				.class("w-full gap-8 min-[1024px]:flex-row min-[1024px]:items-center min-[1024px]:gap-8")
				.child(
					View()
						.class("min-w-0 min-[1024px]:flex-1")
						.child(sketch::paper(81, letter)),
				)
				.child(watch.panel(navigation, route)),
		)
		.children(notes(app).iter().map(|note| {
			Text(note())
				.class("max-w-2xl text-base")
				.class(TEXT_INK_2)
		}))
		.children((app == AiApp::Other).then(|| {
			// The watch above sees the new token by itself.
			View()
				.class("w-full max-w-2xl")
				.child(access_tokens::section(session, || {}))
		}))
}

fn step_row(key: &(impl std::hash::Hash + ?Sized), number: u8, step: Step) -> Element {
	let (says, then) = match step {
		Step::Copy(says, text) => (says.to_owned(), Some(copyable(key, text))),
		Step::Open(says, label, url) => (
			says.to_owned(),
			Some(
				View()
					.class("w-full min-[600px]:w-[300px]")
					.child(opens(SketchPrimary(label), url)),
			),
		),
		Step::Say(says) => (says, None),
	};
	View()
		.role(Role::ListItem)
		.class("flex-row items-start gap-3")
		.child(
			View()
				.class("size-7 shrink-0 items-center justify-center rounded-[10px] border-2")
				.class(BG_SELECT)
				.class(BORDER_BALLPOINT)
				.child(
					Text(number.to_string())
						.class("text-base font-bold leading-5")
						.class(TEXT_BALLPOINT),
				),
		)
		.child(
			View()
				.class("min-w-0 flex-1 gap-2")
				.child(Text(says).class("text-lg").class(LARGE_LEADING))
				.children(then),
		)
}

/// `button` as a link to `url`. A browser opens it in a new tab, so this page
/// is still there when the app sends the person back.
fn opens(button: Element, url: &'static str) -> Element {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	return button.href(url).target(leptoskit::native::LinkTarget::NewTab);
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	return button.role(Role::Link).on_press(move || {
		tasks::spawn(async move {
			let _ = crate::receipt_entry::open_link(url).await;
		});
	});
}

/// `text` in a field of its own, with Copy where the host gives the app a
/// clipboard.
fn copyable(key: &(impl std::hash::Hash + ?Sized), text: String) -> Element {
	let copied = remember_keyed(key, || false);
	let button = cfg!(any(test, all(target_arch = "wasm32", feature = "web"))).then(|| {
		let text = text.clone();
		View().class("w-full shrink-0 min-[600px]:w-[116px]").child(
			SketchButton(if copied.get() {
				En.your_ai_copied()
			} else {
				En.your_ai_copy()
			})
			.on_press(move || {
				copy(&text);
				copied.set(true);
			}),
		)
	});
	View()
		.class("w-full gap-3 rounded-xl border-2 p-3 min-[600px]:flex-row min-[600px]:items-center")
		.class(BORDER_CONTROL)
		.class(BG_MIST)
		.child(
			Text(text)
				.class("min-w-0 text-base font-bold min-[600px]:flex-1")
				.class(tone_class("text", INK))
				.test_id("your-ai-copyable"),
		)
		.children(button)
}

fn copy(text: &str) {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	crate::components::intake::copy_text(text);
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	let _ = text;
}

#[cfg(test)]
mod tests {
	use openbudget_api::AgentAccessLevel;

	use super::*;

	fn connection(id: &str, name: &str, last_used_at: Option<&str>) -> AgentConnection {
		AgentConnection {
			id: id.into(),
			kind: "oauth".into(),
			name: name.into(),
			access_level: AgentAccessLevel::Read,
			created_at: None,
			last_used_at: last_used_at.map(Into::into),
			revoked_at: None,
		}
	}

	#[test]
	fn what_cursor_is_given_is_the_settings_it_reads() {
		let steps = steps(AiApp::Cursor);
		let Some(Step::Copy(_, text)) = steps.first() else {
			panic!("Cursor starts with something to copy");
		};
		assert_eq!(
			serde_json::from_str::<serde_json::Value>(text).unwrap(),
			serde_json::json!({"mcpServers": {"openbudget": {"url": address()}}})
		);
	}

	#[test]
	fn only_the_app_being_written_to_or_a_new_one_arrives() {
		let old = [connection("1", "Claude", Some("a")), connection("2", "Codex", None)];
		// Another app at work meanwhile is not the one being waited for.
		let busy = [connection("1", "Claude", Some("b")), connection("2", "Codex", None)];
		assert_eq!(arrived(AiApp::Gemini, &old, &busy), None);
		assert_eq!(arrived(AiApp::Claude, &old, &busy), Some(Arrival::Here(busy[0].clone())));
		// Claude Code is not Claude.
		assert_eq!(arrived(AiApp::ClaudeCode, &old, &busy), None);

		let mut signed = old.to_vec();
		signed.push(connection("3", "Google", None));
		assert_eq!(arrived(AiApp::Gemini, &old, &signed), Some(Arrival::Signed(signed[2].clone())));
		signed[2].last_used_at = Some("c".into());
		assert_eq!(arrived(AiApp::Gemini, &old, &signed), Some(Arrival::Here(signed[2].clone())));
	}
}
