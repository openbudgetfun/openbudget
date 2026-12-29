//! The AI apps connected to this account, under Settings. The list is read
//! only when its sheet opens, so Settings itself sends nothing more.
//!
//! Disconnecting is immediate: the app's sign-in stops working at once, and
//! an access token stops working at its next request.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use openbudget_api::AgentAccessLevel;
use openbudget_api::AgentConnection;

use crate::components::access_tokens;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm::{self};
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::{self};
use crate::components::terminal_command;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

#[derive(Clone, Debug, PartialEq)]
enum Apps {
	Loading,
	Failed,
	Ready(Vec<AgentConnection>),
}

/// What a level is called on the connect screen and here.
pub(crate) fn level_name(level: AgentAccessLevel) -> &'static str {
	match level {
		AgentAccessLevel::Read => "Read only",
		AgentAccessLevel::Propose => "Suggest changes",
		AgentAccessLevel::Write => "Full control",
	}
}

/// The Settings section that opens the sheet.
pub(crate) fn section(open: RwSignal<bool>) -> Element {
	View()
		.class("w-full gap-1")
		.child(calm::section_heading("AI apps"))
		.child(
			Text(
				"Use OpenBudget from Claude, ChatGPT, Gemini and other AI apps. Add OpenBudget as a \
				 connector in the app, then sign in here when it asks.",
			)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
		.child(
			Pressable("Connected AI apps")
				.class("relative min-h-11 flex-row items-center justify-between gap-2 py-2")
				.class(crate::theme::HOVER_BG_MIST)
				.child(calm::row_rule(Rule::Light))
				.child(Text("Connected AI apps").class("min-w-0 flex-1 text-base"))
				.child(Icon::Right.draw("size-4", INK_2))
				.on_press(move || open.set(true)),
		)
}

fn load(session: Session, apps: RwSignal<Apps>) {
	apps.set(Apps::Loading);
	tasks::spawn(async move {
		let result = session
			.request(|client, token| async move { client.agent_connections(&token).await })
			.await;
		if apps.try_get_untracked().is_none() {
			return;
		}
		apps.set(match result {
			Ok(list) => Apps::Ready(
				list.into_iter()
					.filter(|app| app.revoked_at.is_none())
					.collect(),
			),
			Err(_) => Apps::Failed,
		});
	});
}

fn disconnect(
	session: Session,
	app: AgentConnection,
	apps: RwSignal<Apps>,
	busy: RwSignal<Option<String>>,
	problem: RwSignal<Option<String>>,
) {
	if busy.get_untracked().is_some() {
		return;
	}
	busy.set(Some(app.id.clone()));
	problem.set(None);
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let (kind, id) = (app.kind.clone(), app.id.clone());
				async move { client.agent_disconnect(&token, &kind, &id).await }
			})
			.await;
		if busy.try_get_untracked().is_none() {
			return;
		}
		busy.set(None);
		match result {
			Ok(()) => {
				apps.update(|apps| {
					if let Apps::Ready(list) = apps {
						list.retain(|other| other.id != app.id);
					}
				});
			}
			Err(_) => {
				problem.set(Some(format!(
					"Could not disconnect {}. Check your connection and try again.",
					app.name
				)));
			}
		}
	});
}

fn row(
	session: &Session,
	app: AgentConnection,
	apps: RwSignal<Apps>,
	busy: RwSignal<Option<String>>,
	problem: RwSignal<Option<String>>,
) -> Element {
	let how = if app.kind == "token" {
		"access token"
	} else {
		"signed in"
	};
	let detail = format!("{}, {how}", level_name(app.access_level));
	let waiting = busy.get().map(|_| "Disconnecting another app…");
	let press = {
		let session = session.clone();
		let app = app.clone();
		move || disconnect(session.clone(), app.clone(), apps, busy, problem)
	};
	View()
		.role(Role::ListItem)
		.class("relative min-h-11 flex-row flex-wrap items-center justify-between gap-x-3 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(
			View()
				.class("min-w-0 shrink grow gap-0.5")
				.child(Text(app.name.clone()).class("text-base"))
				.child(
					Text(detail)
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				),
		)
		.child(
			calm::action("Disconnect")
				.aria_label(format!("Disconnect {}", app.name))
				.unavailable(waiting)
				.on_press(press),
		)
}

/// The sheet: every connected app with its level, and Disconnect.
pub(crate) fn sheet(session: &Session, open: RwSignal<bool>) -> Element {
	let generation = session.generation();
	let apps = remember_keyed(&(generation, "ai-apps"), || Apps::Loading);
	let busy = remember_keyed(&(generation, "ai-apps-busy"), || None::<String>);
	let problem = remember_keyed(&(generation, "ai-apps-problem"), || None::<String>);
	{
		let session = session.clone();
		remember_keyed(&(generation, "ai-apps-load"), move || {
			load(session, apps);
			true
		});
	}
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(
			Heading(2, "Connected AI apps")
				.class(DISPLAY)
				.class("text-xl"),
		)
		.child(
			icon_button("Close connected AI apps", Icon::Close).on_press(move || open.set(false)),
		);
	let list = match apps.get() {
		Apps::Loading => calm::status("Reading your connected apps…"),
		Apps::Failed => {
			let session = session.clone();
			calm::error_retry("Could not read your connected apps.", move || {
				load(session.clone(), apps)
			})
		}
		Apps::Ready(list) if list.is_empty() => calm::empty(
			"No AI apps are connected. Add OpenBudget as a connector in Claude, ChatGPT, \
				 Gemini or another AI app to use your budget there.",
			None,
		),
		Apps::Ready(list) => View()
			.role(Role::List)
			.aria_label("Connected AI apps")
			.class("gap-0")
			.children(
				list.into_iter()
					.map(|app| row(session, app, apps, busy, problem)),
			),
	};
	let body = View()
		.class("gap-4")
		.child(
			Text(
				"Each app can do only what you allowed when you connected it. Disconnecting \
				 stops it at once; connect it again from the app to choose again.",
			)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
		.children(problem.get().map(|message| {
			Alert(message)
				.class("text-sm")
				.class(crate::theme::TEXT_OVERSPENT_PEN)
		}))
		.child(list)
		.child(access_tokens::section(session, {
			let session = session.clone();
			move || load(session.clone(), apps)
		}))
		.children(terminal_command::section());
	ledger_layout::sheet(
		"Connected AI apps",
		"settings-ai-apps",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		move || open.set(false),
	)
}
