//! How to use the `openbudget` command that comes inside the desktop apps
//! from any terminal: one line to copy. The app never runs the line, because
//! it changes the person's own setup and a Mac asks for their password.
//!
//! Only a desktop app that has the command shows this. The web, phones, the
//! Mac App Store app and a copy that Nix installed show nothing.

use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_terminal_setup::Place;
use openbudget_terminal_setup::Setup;
use openbudget_terminal_setup::System;

use crate::components::calm::{self};
use crate::remember_keyed;
use crate::services::tasks;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Copied {
	NotYet,
	Yes,
	Failed,
}

/// The section, once the host has said where the command is.
pub(crate) fn section() -> Option<Element> {
	let found = remember_keyed(&"terminal-command", || None::<(System, Place)>);
	let copied = remember_keyed(&"terminal-command-copied", || Copied::NotYet);
	remember_keyed(&"terminal-command-look", move || {
		tasks::spawn(async move {
			let place = host::place().await;
			found.try_set(place);
		});
		true
	});
	let (system, place) = found.get()?;
	let view = View()
		.class("gap-3")
		.child(calm::section_heading(En.terminal_command_title()))
		.child(quiet(En.terminal_command_about()));
	let line = match place.setup(system)? {
		Setup::Line(line) => line,
		Setup::MoveToApplications => {
			return Some(view.child(Text(En.terminal_command_move()).class("text-sm")));
		}
	};
	let said = match copied.get() {
		Copied::NotYet => None,
		Copied::Yes => Some(Status(En.terminal_command_copied()).class("text-sm")),
		Copied::Failed => Some(
			Alert(En.terminal_command_copy_failed())
				.class("text-sm")
				.class(crate::theme::TEXT_OVERSPENT_PEN),
		),
	};
	let copy = {
		let line = line.clone();
		move || {
			let line = line.clone();
			tasks::spawn(async move {
				let done = host::copy(line).await;
				copied.try_set(if done { Copied::Yes } else { Copied::Failed });
			});
		}
	};
	Some(
		view.child(quiet(match system {
			System::MacOs => En.terminal_command_paste_mac(),
			System::Linux => En.terminal_command_paste_linux(),
			System::Windows => En.terminal_command_paste_windows(),
		}))
		.child(
			// Tinted, so it is plain which words are copied.
			View()
				.class("w-full rounded-lg px-3 py-2")
				.class(crate::theme::BG_MIST)
				.child(
					Text(line)
						.class("min-w-0 text-sm")
						.test_id("terminal-command-line"),
				),
		)
		.child(
			calm::action(En.terminal_command_copy())
				.class("self-start")
				.on_press(copy),
		)
		.children(said),
	)
}

fn quiet(text: &'static str) -> Element {
	Text(text).class("text-sm").class(crate::theme::TEXT_INK_2)
}

/// The desktop runner, which knows where the app is and has a clipboard.
#[cfg(all(
	target_arch = "wasm32",
	any(feature = "macos", feature = "windows", feature = "linux"),
	not(feature = "web")
))]
mod host {
	use leptoskit_bridge::MethodId;
	use leptoskit_bridge::guest::Client;
	use openbudget_terminal_setup::PLACE;
	use openbudget_terminal_setup::PLUGIN;
	use openbudget_terminal_setup::Place;
	use openbudget_terminal_setup::System;

	const SYSTEM: System = if cfg!(feature = "macos") {
		System::MacOs
	} else if cfg!(feature = "windows") {
		System::Windows
	} else {
		System::Linux
	};

	pub(super) async fn place() -> Option<(System, Place)> {
		let call = Client::new(PLUGIN).ok()?.call(MethodId(PLACE), &[]).ok()?;
		let reply = call.await.ok()?;
		let place = Place::decode(std::str::from_utf8(&reply).ok()?)?;
		Some((SYSTEM, place))
	}

	/// Copies `line`, and says whether it was copied.
	pub(super) async fn copy(line: String) -> bool {
		/// `WRITE_TEXT` of LeptosKit's `clipboard` plugin.
		const WRITE_TEXT: MethodId = MethodId(1);
		let Ok(call) =
			Client::new("clipboard").and_then(|client| client.call(WRITE_TEXT, line.as_bytes()))
		else {
			return false;
		};
		call.await.is_ok()
	}
}

/// No command comes with the web app or a phone app.
#[cfg(not(any(
	test,
	all(
		target_arch = "wasm32",
		any(feature = "macos", feature = "windows", feature = "linux"),
		not(feature = "web")
	)
)))]
mod host {
	use openbudget_terminal_setup::Place;
	use openbudget_terminal_setup::System;

	pub(super) async fn place() -> Option<(System, Place)> {
		None
	}

	pub(super) async fn copy(_: String) -> bool {
		false
	}
}

/// A desktop runner for the tests in `settings_tests`.
#[cfg(test)]
pub(crate) mod host {
	use std::cell::RefCell;

	use openbudget_terminal_setup::Place;
	use openbudget_terminal_setup::System;

	thread_local! {
		pub(crate) static PLACE: RefCell<Option<(System, Place)>> = const { RefCell::new(None) };
		/// What was copied, or `None` for a clipboard that refuses.
		pub(crate) static CLIPBOARD: RefCell<Option<String>> = const { RefCell::new(None) };
	}

	pub(super) async fn place() -> Option<(System, Place)> {
		PLACE.with_borrow(Clone::clone)
	}

	pub(super) async fn copy(line: String) -> bool {
		CLIPBOARD.with_borrow_mut(|clipboard| clipboard.as_mut().map(|held| *held = line).is_some())
	}
}
