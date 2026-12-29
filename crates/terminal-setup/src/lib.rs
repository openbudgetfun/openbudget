//! The `openbudget` command comes inside each desktop app. This turns the
//! place a desktop runner reports into the one line a person pastes to use
//! the command from any terminal.
//!
//! The app never runs the line itself: it changes the person's own setup, and
//! on a Mac it asks for their password.

/// The plugin a desktop runner answers with a [`Place`]. No phone, browser or
/// terminal host registers it.
pub const PLUGIN: &str = "openbudget-terminal";
/// The plugin's one method: an empty request, answered with [`Place::encode`]
/// or, when no command came with the app, with nothing.
pub const PLACE: u32 = 0;

/// The desktop system the app runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
	MacOs,
	Linux,
	Windows,
}

/// Where the person's home folder and the app's own command are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
	home: String,
	command: String,
}

/// What the person can do from here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setup {
	/// Paste this line once.
	Line(String),
	/// The Mac app runs from its disk image, Downloads or the hidden copy
	/// macOS makes of a new download. A link to it would soon lead nowhere.
	MoveToApplications,
}

impl Place {
	/// A place whose paths hold no control character. A line break in a path
	/// would end the pasted line early and run the rest as another command.
	#[must_use]
	pub fn new(home: &str, command: &str) -> Option<Self> {
		let clean = |path: &str| !path.is_empty() && !path.chars().any(char::is_control);
		(clean(home) && clean(command)).then(|| Self {
			home: home.to_owned(),
			command: command.to_owned(),
		})
	}

	/// The plugin's reply: the two paths, one to a line.
	#[must_use]
	pub fn encode(&self) -> String {
		format!("{}\n{}", self.home, self.command)
	}

	/// Reads the plugin's reply. An empty one means there is no command.
	#[must_use]
	pub fn decode(reply: &str) -> Option<Self> {
		let (home, command) = reply.split_once('\n')?;
		Self::new(home, command)
	}

	/// The setup to offer, or nothing when the command needs none.
	#[must_use]
	pub fn setup(&self, system: System) -> Option<Setup> {
		// Nix already puts the command on the person's path, and its own
		// paths change with every update.
		if self.command.starts_with("/nix/store/") {
			return None;
		}
		match system {
			System::MacOs => Some(self.mac()),
			System::Linux => self.linux(),
			System::Windows => self.windows(),
		}
	}

	fn mac(&self) -> Setup {
		let own = format!("{}/Applications/", self.home.trim_end_matches('/'));
		if !self.command.starts_with("/Applications/") && !self.command.starts_with(&own) {
			return Setup::MoveToApplications;
		}
		// A new Apple silicon Mac has no /usr/local/bin.
		Setup::Line(format!(
			"sudo mkdir -p /usr/local/bin && sudo ln -sf {} /usr/local/bin/openbudget",
			shell(&self.command)
		))
	}

	fn linux(&self) -> Option<Setup> {
		let own = format!("{}/.local/bin/openbudget", self.home.trim_end_matches('/'));
		// Unpacked into a folder terminals already search.
		if [
			own.as_str(),
			"/usr/local/bin/openbudget",
			"/usr/bin/openbudget",
		]
		.contains(&self.command.as_str())
		{
			return None;
		}
		Some(Setup::Line(format!(
			"mkdir -p ~/.local/bin && ln -sf {} ~/.local/bin/openbudget",
			shell(&self.command)
		)))
	}

	/// Adds the app's folder to the person's own `Path`. The value is read
	/// and kept unexpanded, so entries such as `%USERPROFILE%\bin` survive,
	/// and a second paste adds nothing. Clearing a variable that was never set
	/// is how .NET tells open programs that the environment has changed.
	/// `$e` keeps every word short enough to wrap in the card.
	fn windows(&self) -> Option<Setup> {
		let (folder, _) = self.command.rsplit_once('\\')?;
		// `Path` is split at semicolons and has no way to escape one.
		if folder.contains(';') {
			return None;
		}
		Some(Setup::Line(format!(
			"$d={}; $k='HKCU:\\Environment'; \
			 $p=@((Get-Item $k).GetValue('Path','','DoNotExpandEnvironmentNames') -split ';' -ne ''); \
			 if ($p -notcontains $d) {{ \
			 Set-ItemProperty $k Path (($p+$d) -join ';') -Type ExpandString; \
			 $e=[Environment]; $e::SetEnvironmentVariable('OPENBUDGET_SETUP', $null, 'User') }}",
			powershell(folder)
		)))
	}
}

/// `path` as one word of a POSIX shell, quoted only when it has to be.
fn shell(path: &str) -> String {
	let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+@".contains(c);
	if path.chars().all(plain) {
		path.to_owned()
	} else {
		format!("'{}'", path.replace('\'', r"'\''"))
	}
}

/// `path` as a PowerShell string that expands nothing. PowerShell also ends
/// one at a curly quote, so those are doubled too.
fn powershell(path: &str) -> String {
	let mut quoted = String::from("'");
	for c in path.chars() {
		if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
			quoted.push(c);
		}
		quoted.push(c);
	}
	quoted.push('\'');
	quoted
}

#[cfg(test)]
mod tests {
	use super::*;

	const MAC: &str = "/Applications/OpenBudget.app/Contents/Helpers/openbudget";

	fn setup(system: System, home: &str, command: &str) -> Option<Setup> {
		Place::new(home, command).unwrap().setup(system)
	}

	fn line(system: System, home: &str, command: &str) -> String {
		match setup(system, home, command) {
			Some(Setup::Line(line)) => line,
			other => panic!("no line for {command}: {other:?}"),
		}
	}

	#[test]
	fn a_mac_app_in_applications_gets_a_line_with_its_real_path() {
		assert_eq!(
			line(System::MacOs, "/Users/sam", MAC),
			"sudo mkdir -p /usr/local/bin && sudo ln -sf \
			 /Applications/OpenBudget.app/Contents/Helpers/openbudget /usr/local/bin/openbudget"
		);
		assert!(
			line(
				System::MacOs,
				"/Users/sam",
				"/Users/sam/Applications/Open Budget.app/Contents/Helpers/openbudget"
			)
			.contains("-sf '/Users/sam/Applications/Open Budget.app/Contents/Helpers/openbudget' ")
		);
	}

	#[test]
	fn a_mac_app_anywhere_else_is_to_be_moved_first() {
		for command in [
			"/Volumes/OpenBudget/OpenBudget.app/Contents/Helpers/openbudget",
			"/private/var/folders/ab/T/AppTranslocation/1-2/d/OpenBudget.app/Contents/Helpers/openbudget",
			"/Users/sam/Downloads/OpenBudget.app/Contents/Helpers/openbudget",
			"/Users/kim/Applications/OpenBudget.app/Contents/Helpers/openbudget",
			"/Applications-old/OpenBudget.app/Contents/Helpers/openbudget",
		] {
			assert_eq!(
				setup(System::MacOs, "/Users/sam", command),
				Some(Setup::MoveToApplications),
				"{command}"
			);
		}
	}

	#[test]
	fn an_app_from_nix_needs_nothing() {
		for system in [System::MacOs, System::Linux] {
			assert_eq!(
				setup(
					system,
					"/home/sam",
					"/nix/store/abc-openbudget/bin/openbudget"
				),
				None
			);
		}
	}

	#[test]
	fn linux_links_the_command_unless_it_is_already_in_place() {
		assert_eq!(
			line(
				System::Linux,
				"/home/sam",
				"/home/sam/it's here/bin/openbudget"
			),
			r"mkdir -p ~/.local/bin && ln -sf '/home/sam/it'\''s here/bin/openbudget' ~/.local/bin/openbudget"
		);
		// Linking a file to itself would leave no command at all.
		for command in [
			"/home/sam/.local/bin/openbudget",
			"/usr/local/bin/openbudget",
		] {
			assert_eq!(setup(System::Linux, "/home/sam", command), None);
		}
	}

	#[test]
	fn windows_names_the_folder_and_never_an_administrator() {
		let line = line(
			System::Windows,
			r"C:\Users\sam",
			"C:\\Users\\sam\\Sam\u{2019}s apps\\openbudget.exe",
		);
		assert!(
			line.starts_with("$d='C:\\Users\\sam\\Sam\u{2019}\u{2019}s apps';"),
			"{line}"
		);
		assert!(line.contains("HKCU:") && !line.contains("HKLM:"));
		assert_eq!(
			setup(System::Windows, r"C:\Users\sam", r"C:\a;b\openbudget.exe"),
			None
		);
	}

	#[test]
	fn the_reply_round_trips_and_a_path_with_a_line_break_is_refused() {
		let place = Place::new("/Users/sam", MAC).unwrap();
		assert_eq!(Place::decode(&place.encode()), Some(place));
		assert_eq!(Place::decode(""), None);
		assert_eq!(Place::decode("/Users/sam"), None);
		assert_eq!(Place::decode("/Users/sam\n/Applications/a\nrm -rf b"), None);
		assert_eq!(Place::new("/Users/sam", "/Applications/a\rb"), None);
	}
}
