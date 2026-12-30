//! Your AI: each AI app this person let in is a letter they can tear up, and
//! a blank one is waiting for the next.
//!
//! Tearing a letter up is immediate: the app's sign-in stops working at once,
//! and an access token stops working at its next request.

pub(crate) mod mail;
mod writing;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::AgentAccessLevel;
use openbudget_api::AgentConnection;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::account_register::ago;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::people;
use crate::components::sketch;
use crate::components::terminal_command;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::YourAi;
use crate::services::session;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;
use mail::Doodle;

/// An AI app the page knows the steps for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AiApp {
	Claude,
	ChatGpt,
	Gemini,
	ClaudeCode,
	Codex,
	OpenCode,
	Cursor,
	/// Any other app that takes the address of an MCP server.
	Other,
}

impl AiApp {
	const ALL: [Self; 8] = [
		Self::Claude,
		Self::ChatGpt,
		Self::Gemini,
		Self::ClaudeCode,
		Self::Codex,
		Self::OpenCode,
		Self::Cursor,
		Self::Other,
	];

	/// Its name in this page's address.
	const fn slug(self) -> &'static str {
		match self {
			Self::Claude => "claude",
			Self::ChatGpt => "chatgpt",
			Self::Gemini => "gemini",
			Self::ClaudeCode => "claude-code",
			Self::Codex => "codex",
			Self::OpenCode => "opencode",
			Self::Cursor => "cursor",
			Self::Other => "another-app",
		}
	}

	/// The app this page's address names. An unknown one still gets the
	/// steps that work anywhere.
	fn from_slug(slug: &str) -> Self {
		Self::ALL
			.into_iter()
			.find(|app| app.slug() == slug)
			.unwrap_or(Self::Other)
	}

	/// What it is called: the same in every language, but for `Other`.
	fn name(self) -> &'static str {
		match self {
			Self::Claude => "Claude",
			Self::ChatGpt => "ChatGPT",
			Self::Gemini => "Gemini",
			Self::ClaudeCode => "Claude Code",
			Self::Codex => "Codex",
			Self::OpenCode => "OpenCode",
			Self::Cursor => "Cursor",
			Self::Other => En.your_ai_another_app(),
		}
	}

	const fn stamp(self) -> (Hue, Doodle) {
		match self {
			Self::Claude => (ORANGE, Doodle::Chat),
			Self::ChatGpt => (TEAL, Doodle::Chat),
			Self::Gemini => (SKY, Doodle::Chat),
			Self::ClaudeCode => (GRAPE, Doodle::Terminal),
			Self::Codex => (INDIGO, Doodle::Terminal),
			Self::OpenCode => (SLATE, Doodle::Terminal),
			Self::Cursor => (MAGENTA, Doodle::Pointer),
			Self::Other => (MINT, Doodle::Chat),
		}
	}

	/// The app a connection looks like it is, by the name it registered with.
	/// Any app may use any name, so this chooses a stamp and nothing else.
	fn looks_like(name: &str) -> Self {
		let name = name.to_lowercase();
		[
			("claude code", Self::ClaudeCode),
			("claude", Self::Claude),
			("chatgpt", Self::ChatGpt),
			("codex", Self::Codex),
			("gemini", Self::Gemini),
			("opencode", Self::OpenCode),
			("cursor", Self::Cursor),
		]
		.into_iter()
		.find_map(|(word, app)| name.contains(word).then_some(app))
		.unwrap_or(Self::Other)
	}
}

/// Whose word the connection's name is, and when it connected. An app picks its
/// own name, so one could call itself Claude, or OpenBudget: this goes
/// wherever that name is shown.
fn introduced(connection: &AgentConnection, now_ms: i64) -> String {
	let when = connection
		.created_at
		.as_deref()
		.and_then(|at| ago(at, now_ms))
		.unwrap_or_else(|| En.your_ai_some_time().to_owned());
	if connection.kind == "token" {
		En.your_ai_token_named(&connection.name, &when)
	} else {
		En.your_ai_calls_itself(&connection.name, &when)
	}
}

/// Marks the page for the web's stylesheet, which breaks a word too long for
/// its line, as the native hosts do. An app's name can be one long word.
const PAGE: &str = "your-ai";

/// The stamp on the letter behind `connection`.
fn stamp_for(connection: &AgentConnection) -> Element {
	let (hue, doodle) = AiApp::looks_like(&connection.name).stamp();
	mail::stamp(hue, doodle)
}

#[derive(Clone, Debug, PartialEq)]
enum Letters {
	Loading,
	Failed,
	Ready(Vec<AgentConnection>),
}

/// The apps still connected, or `None` when the server could not say.
async fn read(session: &Session) -> Option<Vec<AgentConnection>> {
	let apps = session
		.request(|client, token| async move { client.agent_connections(&token).await })
		.await
		.ok()?;
	Some(
		apps.into_iter()
			.filter(|app| app.revoked_at.is_none())
			.collect(),
	)
}

fn load(session: Session, letters: RwSignal<Letters>) {
	letters.set(Letters::Loading);
	tasks::spawn(async move {
		let result = read(&session).await;
		letters.try_set(result.map_or(Letters::Failed, Letters::Ready));
	});
}

/// The page this route shows.
pub(crate) fn page(route: &YourAi, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let content = match route.to.as_deref() {
		Some(app) => writing::page(&session, navigation, route, AiApp::from_slug(app)),
		None => desk(&session, navigation, route),
	};
	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(BG_PAPER)
		.child(ScrollView().class("h-full w-full shrink-0").child(content))
}

/// What the letters page keeps between builds.
#[derive(Clone)]
struct Desk {
	session: Session,
	letters: RwSignal<Letters>,
	/// The connection being torn up.
	tearing: RwSignal<Option<String>>,
	/// The name on the last letter torn up here.
	torn: RwSignal<Option<String>>,
	problem: RwSignal<Option<String>>,
}

impl Desk {
	fn tear_up(&self, app: AgentConnection) {
		if self.tearing.get_untracked().is_some() {
			return;
		}
		self.tearing.set(Some(app.id.clone()));
		self.problem.set(None);
		self.torn.set(None);
		let desk = self.clone();
		tasks::spawn(async move {
			let result = desk
				.session
				.request(|client, token| {
					let (kind, id) = (app.kind.clone(), app.id.clone());
					async move { client.agent_disconnect(&token, &kind, &id).await }
				})
				.await;
			if desk.tearing.try_get_untracked().is_none() {
				return;
			}
			desk.tearing.set(None);
			match result {
				Ok(()) => {
					desk.letters.update(|letters| {
						if let Letters::Ready(list) = letters {
							list.retain(|other| other.id != app.id);
						}
					});
					desk.torn.set(Some(app.name));
				}
				Err(_) => desk.problem.set(Some(En.your_ai_tear_failed(&app.name))),
			}
		});
	}

	/// One app's letter.
	fn letter(&self, app: AgentConnection, seed: i64) -> Element {
		let now = crate::services::current_unix_ms().unwrap_or(0);
		let visit = app
			.last_used_at
			.as_deref()
			.and_then(|at| Some((postmarked(at, now)?, ago(at, now)?)));
		let says = match app.access_level {
			AgentAccessLevel::Read => En.your_ai_may_read(),
			AgentAccessLevel::Propose => En.your_ai_may_propose(),
			AgentAccessLevel::Write => En.your_ai_may_write(),
		};
		let (stamped, when) = visit.unzip();
		// The postmark is left of the stamp and its waves run over it.
		let corner = View()
			.class("relative ml-auto shrink-0")
			.class(if stamped.is_some() {
				"h-[6.625rem] w-[9.5rem]"
			} else {
				"h-[5.5rem] w-[4.625rem]"
			})
			.child(
				View()
					.class("absolute right-0 top-0 rotate-[3deg]")
					.child(stamp_for(&app)),
			)
			.children(stamped.map(|when| {
				mail::postmark(Some(&when), INK)
					.class("absolute left-0 top-[1.25rem] -rotate-[8deg]")
			}));
		let name = app.name.clone();
		let waiting = self.tearing.get().map(|_| En.your_ai_tearing());
		let desk = self.clone();
		let content = View()
			.class("h-full gap-3 px-5 pb-2 pt-5 min-[600px]:px-6")
			.child(
				View()
					// Large text leaves no room beside the stamp, so it wraps.
					.class("flex-row flex-wrap items-start justify-between gap-2")
					.child(
						Heading(2, En.your_ai_dear(&name))
							.class(DISPLAY)
							.class("min-w-[7.5rem] flex-1 text-2xl")
							.class(LARGE_LEADING),
					)
					.child(corner),
			)
			.child(
				Text(introduced(&app, now))
					.class("text-sm")
					.class(TEXT_INK_2),
			)
			.child(Text(says).class("text-lg").class(LARGE_LEADING))
			.child(
				View()
					.class("relative mt-auto min-h-11 flex-row flex-wrap items-center justify-between gap-x-4 pt-1")
					.child(calm::rule(Rule::Light).class("absolute left-0 top-0"))
					.child(
						calm::action(En.your_ai_tear_up())
							.aria_label(En.your_ai_tear_up_name(&name))
							.unavailable(waiting)
							.on_press(move || desk.tear_up(app.clone())),
					)
					.children(when.map(|when| {
						Text(En.your_ai_last_here(&when))
							.class("text-sm")
							.class(TEXT_INK_2)
					})),
			);
		View()
			.role(Role::ListItem)
			.class("min-w-0")
			.class(if seed % 2 == 0 {
				"min-[900px]:-rotate-[0.6deg]"
			} else {
				"min-[900px]:rotate-[0.5deg]"
			})
			.child(sketch::paper(90 + seed, content))
	}
}

/// The few words on a postmark for `at`: how long ago within a week, then the
/// day. The line below the letter says it in full. `None` for a time that
/// can't be read.
fn postmarked(at: &str, now_ms: i64) -> Option<String> {
	let at = chrono::DateTime::parse_from_rfc3339(at)
		.ok()?
		.with_timezone(&chrono::Utc);
	let minutes = (now_ms - at.timestamp_millis()) / 60_000;
	Some(match minutes {
		..1 => En.your_ai_stamp_now().to_owned(),
		1..60 => En.your_ai_stamp_minutes(minutes),
		60..1_440 => En.your_ai_stamp_hours(minutes / 60),
		1_440..10_080 => En.your_ai_stamp_days(minutes / 1_440),
		_ => at.format("%-d %b").to_string().to_uppercase(),
	})
}

/// The letters, and the blank one.
fn desk(session: &Session, navigation: &Navigation, route: &YourAi) -> Element {
	let key = session.generation();
	let desk = Desk {
		session: session.clone(),
		letters: remember_keyed(&(key, "your-ai"), || Letters::Loading),
		tearing: remember_keyed(&(key, "your-ai-tearing"), || None),
		torn: remember_keyed(&(key, "your-ai-torn"), || None),
		problem: remember_keyed(&(key, "your-ai-problem"), || None),
	};
	{
		let desk = desk.clone();
		remember_keyed(&(key, "your-ai-load"), move || {
			load(desk.session, desk.letters);
			true
		});
	}
	let letters = match desk.letters.get() {
		Letters::Loading => Some(calm::status(En.your_ai_reading())),
		Letters::Failed => {
			let desk = desk.clone();
			Some(calm::error_retry(En.your_ai_read_failed(), move || {
				load(desk.session.clone(), desk.letters);
			}))
		}
		Letters::Ready(list) if list.is_empty() => None,
		Letters::Ready(list) => Some(
			View()
				.role(Role::List)
				.aria_label(En.your_ai_letters())
				.class("grid w-full grid-cols-1 gap-6 min-[1024px]:grid-cols-2 min-[1024px]:gap-8")
				.children(
					(0..)
						.zip(list)
						.map(|(seed, app)| {
							let id = app.id.clone();
							desk.letter(app, seed).key(id)
						}),
				),
		),
	};
	// On a phone the letters are a long way down, so the blank one is first.
	let wide = crate::navigation::table_width();
	let blank = blank(navigation, &route.entity_id, wide);
	let (first, second) = if wide {
		(letters, Some(blank))
	} else {
		(Some(blank), letters)
	};
	calm::column("max-w-[60rem]")
		.test_id(PAGE)
		.class("gap-6")
		.child(calm::page_head(None, calm::title_in(En.your_ai_title(), MAGENTA)))
		.child(
			Text(En.your_ai_lead())
				.class("max-w-2xl text-base min-[600px]:text-lg")
				.class(LARGE_LEADING)
				.class(TEXT_INK_2),
		)
		.children(desk.problem.get().map(|message| {
			Alert(message)
				.class("text-base")
				.class(TEXT_OVERSPENT_PEN)
		}))
		.children(
			desk.torn
				.get()
				.map(|name| Status(En.your_ai_torn_up(&name)).class("text-base")),
		)
		.children(first)
		.children(second)
		.children(terminal_command::section())
}

/// The letter nobody has written yet: a name on it opens that app's steps.
fn blank(navigation: &Navigation, entity_id: &str, wide: bool) -> Element {
	let names = AiApp::ALL.map(|app| {
		let to = YourAi {
			entity_id: entity_id.to_owned(),
			to: Some(app.slug().to_owned()),
		};
		View().role(Role::ListItem).child(
			navigation
				.link(to, En.your_ai_write_to(app.name()))
				.role(Role::Link)
				.class("min-h-11 min-w-11 justify-center rounded-lg")
				.class(HOVER_BG_MIST_2)
				.child(
					View()
						.child(Text(app.name()).class("text-lg").class(TEXT_INK))
						.child(mail::pen_line(BALLPOINT, 1.6)),
				),
		)
	});
	View()
		.class("relative w-full gap-2 px-5 py-5 min-[600px]:px-6")
		.child(mail::unwritten(wide))
		.child(
			View()
				.aria_hidden(true)
				.class("relative flex-row items-end gap-2")
				.child(Text(En.your_ai_blank_dear()).class(DISPLAY).class("text-2xl").class(LARGE_LEADING))
				.child(
					View()
						.class("min-w-0 flex-1 pb-1")
						.child(mail::pen_line(BALLPOINT, 2.4)),
				)
				.child(Text(",").class(DISPLAY).class("text-2xl").class(LARGE_LEADING)),
		)
		.child(
			Heading(2, En.your_ai_who())
				.class("relative pt-2 text-base font-normal")
				.class(TEXT_INK_2),
		)
		.child(
			View()
				.role(Role::List)
				.aria_label(En.your_ai_who())
				.class("relative flex-row flex-wrap gap-x-5")
				.children(names),
		)
}

/// The address an AI app connects to.
fn address() -> String {
	format!("{}/mcp", people::app_origin())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_postmark_says_when_in_one_short_line() {
		let now = chrono::DateTime::parse_from_rfc3339("2026-12-29T12:00:00Z")
			.unwrap()
			.timestamp_millis();
		for (at, says) in [
			("2026-12-29T11:59:30Z", "NOW"),
			// A clock a little ahead of this one.
			("2026-12-29T12:00:30Z", "NOW"),
			("2026-12-29T11:59:00Z", "1 MIN"),
			("2026-12-29T11:01:00Z", "59 MIN"),
			("2026-12-29T11:00:00Z", "1 HR"),
			("2026-12-28T12:01:00Z", "23 HR"),
			("2026-12-28T12:00:00Z", "1 DAY"),
			("2026-12-22T12:01:00Z", "6 DAYS"),
			("2026-12-22T12:00:00Z", "22 DEC"),
			("2026-12-03T12:00:00Z", "3 DEC"),
		] {
			assert_eq!(postmarked(at, now).as_deref(), Some(says), "{at}");
		}
		assert_eq!(postmarked("yesterday", now), None);
	}
}
