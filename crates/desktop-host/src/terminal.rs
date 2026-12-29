//! Tells the guest where the `openbudget` command that came with this app
//! is, so it can show the line that makes the command work in any terminal.
//! The guest learns two paths and can change nothing. A Mac answers the same
//! plugin from `macos/App.swift`.

use std::path::Path;
use std::path::PathBuf;

use leptoskit_bridge::Bytes;
use leptoskit_bridge::Error;
use leptoskit_bridge::MethodId;
use leptoskit_bridge::Plugin;
use openbudget_terminal_setup::PLACE;
use openbudget_terminal_setup::PLUGIN;
use openbudget_terminal_setup::Place;

const METHODS: &[MethodId] = &[MethodId(PLACE)];

/// Answers `openbudget-terminal`.
pub struct Terminal {
	place: Option<Place>,
}

impl Terminal {
	/// Looks for the command where `tools/desktop/package.sh` puts it.
	#[must_use]
	pub fn new() -> Self {
		let place = std::env::current_exe()
			.ok()
			.and_then(|app| beside(&app))
			.zip(std::env::home_dir())
			.and_then(|(command, home)| Place::new(home.to_str()?, command.to_str()?));
		Self { place }
	}
}

impl Default for Terminal {
	fn default() -> Self {
		Self::new()
	}
}

/// The command packaged with the app at `app`: in the same folder on
/// Windows, and in `bin` for an app in `lib/openbudget` on Linux. A build
/// that has not been packaged has none.
fn beside(app: &Path) -> Option<PathBuf> {
	let folder = app.parent()?;
	let command = if cfg!(target_os = "windows") {
		folder.join("openbudget.exe")
	} else {
		folder.parent()?.parent()?.join("bin/openbudget")
	};
	command.is_file().then_some(command)
}

impl Plugin for Terminal {
	fn name(&self) -> &'static str {
		PLUGIN
	}

	fn methods(&self) -> &'static [MethodId] {
		METHODS
	}

	fn invoke(&mut self, method: MethodId, payload: Bytes) -> Result<Bytes, Error> {
		if method != MethodId(PLACE) {
			return Err(Error::Unavailable);
		}
		if !payload.is_empty() {
			return Err(Error::InvalidArgument);
		}
		Ok(self
			.place
			.as_ref()
			.map(|place| Bytes::from(place.encode()))
			.unwrap_or_default())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_a_packaged_app_has_a_command() {
		let root = std::env::temp_dir().join(format!("openbudget-terminal-{}", std::process::id()));
		let (app, command) = if cfg!(target_os = "windows") {
			(root.join("OpenBudgetApp.exe"), root.join("openbudget.exe"))
		} else {
			(
				root.join("lib/openbudget/openbudget-app"),
				root.join("bin/openbudget"),
			)
		};
		std::fs::create_dir_all(command.parent().unwrap()).unwrap();
		assert_eq!(beside(&app), None);
		std::fs::write(&command, "").unwrap();
		assert_eq!(beside(&app), Some(command));
		std::fs::remove_dir_all(&root).unwrap();
	}

	#[test]
	fn the_guest_gets_the_place_or_nothing_and_no_other_method() {
		let place = Place::new("/home/sam", "/opt/openbudget/bin/openbudget").unwrap();
		let mut terminal = Terminal {
			place: Some(place.clone()),
		};
		let reply = terminal.invoke(MethodId(PLACE), Bytes::new()).unwrap();
		let reply = std::str::from_utf8(&reply).unwrap();
		assert_eq!(Place::decode(reply), Some(place));
		assert_eq!(
			terminal.invoke(MethodId(PLACE), Bytes::from_static(b"x")),
			Err(Error::InvalidArgument)
		);
		assert_eq!(
			terminal.invoke(MethodId(1), Bytes::new()),
			Err(Error::Unavailable)
		);
		let mut none = Terminal { place: None };
		assert!(
			none.invoke(MethodId(PLACE), Bytes::new())
				.unwrap()
				.is_empty()
		);
	}
}
