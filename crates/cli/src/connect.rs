//! Adding OpenBudget to the AI app someone already uses.
//!
//! An app with a command of its own for this is asked to do it, since it
//! knows its own settings best. For the others the settings file is edited in
//! place, keeping comments, order and every other setting. Both are shown
//! first, and the file is copied before anything changes.
//!
//! Only the server's address is written. Each app signs in for itself, so no
//! token ever goes into another app's settings.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::io::BufRead;
use std::io::IsTerminal;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;

use jsonc_parser::ParseOptions;
use jsonc_parser::cst::CstInputValue;
use jsonc_parser::cst::CstRootNode;
use serde_json::Value;
use serde_json::json;

use crate::error::Error;
use crate::error::Result;
use crate::http::Server;
use crate::store::replace;
use crate::ui::Align;
use crate::ui::Table;
use crate::ui::bold;

/// The name the server has in every app.
const NAME: &str = "openbudget";

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum App {
	ClaudeCode,
	Codex,
	#[value(name = "opencode")]
	OpenCode,
	Gemini,
	Cursor,
	#[value(name = "vscode")]
	VsCode,
	/// Claude on the web, desktop and phone
	Claude,
	/// ChatGPT on the web, desktop and phone
	Chatgpt,
}

/// The apps on this computer, in the order they are listed.
const LOCAL: [App; 6] = [
	App::ClaudeCode,
	App::Codex,
	App::OpenCode,
	App::Gemini,
	App::Cursor,
	App::VsCode,
];

impl App {
	/// The name typed after `openbudget connect`.
	fn id(self) -> &'static str {
		match self {
			Self::ClaudeCode => "claude-code",
			Self::Codex => "codex",
			Self::OpenCode => "opencode",
			Self::Gemini => "gemini",
			Self::Cursor => "cursor",
			Self::VsCode => "vscode",
			Self::Claude => "claude",
			Self::Chatgpt => "chatgpt",
		}
	}

	fn title(self) -> &'static str {
		match self {
			Self::ClaudeCode => "Claude Code",
			Self::Codex => "Codex",
			Self::OpenCode => "OpenCode",
			Self::Gemini => "Gemini CLI",
			Self::Cursor => "Cursor",
			Self::VsCode => "VS Code",
			Self::Claude => "Claude",
			Self::Chatgpt => "ChatGPT",
		}
	}

	/// The app's own command, for those that can add a server with it.
	fn command(self) -> Option<&'static str> {
		match self {
			Self::ClaudeCode => Some("claude"),
			Self::Codex => Some("codex"),
			Self::OpenCode => Some("opencode"),
			Self::Gemini => Some("gemini"),
			_ => None,
		}
	}

	/// What signs the app in once it knows the address.
	fn sign_in(self) -> &'static str {
		match self {
			Self::ClaudeCode => "In Claude Code, type /mcp and choose openbudget to sign in.",
			Self::Codex => {
				"If Codex did not open your browser, run `codex mcp login openbudget` to sign in."
			}
			Self::OpenCode => "Run `opencode mcp auth openbudget` to sign in.",
			Self::Gemini => "In Gemini CLI, type /mcp auth openbudget to sign in.",
			Self::Cursor => "In Cursor, open Settings, then MCP, and sign in to openbudget.",
			Self::VsCode => {
				"In VS Code, run \"MCP: List Servers\" from the command palette and start openbudget to sign in."
			}
			Self::Claude | Self::Chatgpt => "",
		}
	}
}

/// Where this computer's apps keep their settings and commands.
struct Computer {
	home: PathBuf,
	/// The parent of most apps' own folders on this system.
	app_data: PathBuf,
	config: PathBuf,
	codex: PathBuf,
	claude: PathBuf,
	path: Vec<PathBuf>,
}

impl Computer {
	fn this() -> Result<Self> {
		let full = |name: &str| {
			std::env::var_os(name)
				.map(PathBuf::from)
				.filter(|path| path.is_absolute())
		};
		let home = std::env::home_dir()
			.filter(|home| home.is_absolute())
			.ok_or_else(|| {
				Error::failed("Could not find your home folder.").next("Set HOME and try again.")
			})?;
		let config = full("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
		let app_data = if cfg!(target_os = "macos") {
			home.join("Library/Application Support")
		} else if cfg!(windows) {
			full("APPDATA").unwrap_or_else(|| home.join("AppData/Roaming"))
		} else {
			config.clone()
		};
		let mut path: Vec<PathBuf> = std::env::var_os("PATH")
			.map(|path| {
				std::env::split_paths(&path)
					.filter(|folder| folder.is_absolute())
					.collect()
			})
			.unwrap_or_default();
		// Where the apps' own installers put them, for a shell that has not
		// been restarted since.
		path.extend(
			[".local/bin", ".claude/local", ".opencode/bin"].map(|folder| home.join(folder)),
		);
		Ok(Self {
			codex: full("CODEX_HOME").unwrap_or_else(|| home.join(".codex")),
			claude: full("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home.clone()),
			app_data,
			config,
			path,
			home,
		})
	}

	/// The program behind a command name.
	fn find(&self, name: &str) -> Option<PathBuf> {
		let names: Vec<String> = if cfg!(windows) {
			["exe", "cmd", "bat"]
				.iter()
				.map(|kind| format!("{name}.{kind}"))
				.collect()
		} else {
			vec![name.to_owned()]
		};
		self.path
			.iter()
			.flat_map(|folder| names.iter().map(move |name| folder.join(name)))
			.find(|candidate| runnable(candidate))
	}

	/// The file the app keeps its servers in. It may not exist yet.
	fn file(&self, app: App) -> Option<PathBuf> {
		Some(match app {
			App::ClaudeCode => self.claude.join(".claude.json"),
			App::Codex => self.codex.join("config.toml"),
			App::OpenCode => {
				let folder = self.config.join("opencode");
				["opencode.jsonc", "opencode.json", "config.json"]
					.map(|name| folder.join(name))
					.into_iter()
					.find(|file| file.is_file())
					.unwrap_or_else(|| folder.join("opencode.json"))
			}
			App::Gemini => self.home.join(".gemini/settings.json"),
			App::Cursor => self.home.join(".cursor/mcp.json"),
			App::VsCode => self.app_data.join("Code/User/mcp.json"),
			App::Claude | App::Chatgpt => return None,
		})
	}

	fn has(&self, app: App) -> bool {
		app.command()
			.is_some_and(|command| self.find(command).is_some())
			|| (edits(app).is_some()
				&& self
					.file(app)
					.and_then(|file| file.parent().map(Path::is_dir))
					.unwrap_or(false))
	}
}

#[cfg(unix)]
fn runnable(path: &Path) -> bool {
	use std::os::unix::fs::PermissionsExt;
	fs::metadata(path).is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn runnable(path: &Path) -> bool {
	path.is_file()
}

/// How to edit an app's file by hand, for the apps where that is dependable.
#[derive(Clone, Copy)]
enum Edit {
	/// Under this key, in JSON that may have comments.
	Json(&'static str),
	/// Under `mcp_servers`, in TOML.
	Toml,
}

fn edits(app: App) -> Option<Edit> {
	match app {
		App::Cursor => Some(Edit::Json("mcpServers")),
		App::VsCode => Some(Edit::Json("servers")),
		// The Codex app and editor extension bring no command with them.
		App::Codex => Some(Edit::Toml),
		_ => None,
	}
}

/// What will be done, before it is.
enum Plan {
	/// The app's own commands, run in order. The first may find nothing.
	Run(Vec<(PathBuf, Vec<String>)>),
	/// The new text of the app's file, and the part of it that is new.
	Write {
		before: Option<String>,
		after: String,
		part: String,
	},
}

/// The address OpenBudget has in the app's settings now, if any.
fn current(app: App, text: &str) -> Option<String> {
	let settings: Value = if app == App::Codex {
		let table: toml_edit::DocumentMut = text.parse().ok()?;
		return Some(
			table
				.get("mcp_servers")?
				.get(NAME)?
				.get("url")?
				.as_str()?
				.to_owned(),
		);
	} else {
		jsonc_parser::parse_to_serde_value(text, &ParseOptions::default()).ok()?
	};
	let entry = match app {
		App::OpenCode => {
			let servers = &settings["mcp"]["servers"][NAME];
			if servers.is_object() {
				servers
			} else {
				&settings["mcp"][NAME]
			}
		}
		App::VsCode => &settings["servers"][NAME],
		_ => &settings["mcpServers"][NAME],
	};
	entry["url"]
		.as_str()
		.or(entry["httpUrl"].as_str())
		.map(str::to_owned)
}

/// The commands that make the app add the server itself.
fn commands(
	app: App,
	program: &Path,
	address: &str,
	replacing: bool,
) -> Vec<(PathBuf, Vec<String>)> {
	let run = |arguments: &[&str]| {
		(
			program.to_owned(),
			arguments.iter().map(|&a| a.to_owned()).collect(),
		)
	};
	match app {
		App::ClaudeCode => {
			let add = run(&[
				"mcp",
				"add",
				"--scope",
				"user",
				"--transport",
				"http",
				NAME,
				address,
			]);
			if replacing {
				// It refuses a name it already has.
				vec![run(&["mcp", "remove", "--scope", "user", NAME]), add]
			} else {
				vec![add]
			}
		}
		App::Codex => vec![run(&["mcp", "add", NAME, "--url", address])],
		App::OpenCode => vec![run(&["mcp", "add", NAME, "--global", "--url", address])],
		App::Gemini => vec![run(&[
			"mcp",
			"add",
			"--scope",
			"user",
			"--transport",
			"http",
			NAME,
			address,
		])],
		_ => Vec::new(),
	}
}

/// `text` with the server added, and the part that is new.
fn edited(edit: Edit, app: App, text: &str, address: &str) -> Option<(String, String)> {
	match edit {
		Edit::Json(key) => {
			let entry = if app == App::VsCode {
				json!({"type": "http", "url": address})
			} else {
				json!({ "url": address })
			};
			let value = CstInputValue::Object(
				entry
					.as_object()?
					.iter()
					.map(|(name, value)| {
						Some((
							name.clone(),
							CstInputValue::String(value.as_str()?.to_owned()),
						))
					})
					.collect::<Option<_>>()?,
			);
			let text = if text.trim().is_empty() { "{}\n" } else { text };
			let root = CstRootNode::parse(text, &ParseOptions::default()).ok()?;
			let servers = root.object_value()?.object_value_or_create(key)?;
			match servers.get(NAME) {
				Some(existing) => existing.set_value(value),
				None => {
					servers.append(NAME, value);
				}
			}
			Some((
				root.to_string(),
				format!("{:#}", json!({ key: { NAME: entry } })),
			))
		}
		Edit::Toml => {
			let mut settings: toml_edit::DocumentMut = text.parse().ok()?;
			let servers = settings
				.entry("mcp_servers")
				.or_insert_with(|| {
					let mut table = toml_edit::Table::new();
					table.set_implicit(true);
					toml_edit::Item::Table(table)
				})
				.as_table_like_mut()?;
			match servers.get_mut(NAME) {
				Some(entry) => {
					entry
						.as_table_like_mut()?
						.insert("url", toml_edit::value(address));
				}
				None => {
					let mut entry = toml_edit::Table::new();
					entry.insert("url", toml_edit::value(address));
					servers.insert(NAME, toml_edit::Item::Table(entry));
				}
			}
			let mut part = toml_edit::Table::new();
			part.insert("url", toml_edit::value(address));
			Some((
				settings.to_string(),
				format!("[mcp_servers.{NAME}]\n{part}")
					.trim_end()
					.to_owned(),
			))
		}
	}
}

fn read(file: &Path) -> Result<Option<String>> {
	match fs::read_to_string(file) {
		Ok(text) => Ok(Some(text)),
		Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
		Err(error) => Err(Error::failed(format!(
			"Could not read {}: {error}.",
			file.display()
		))),
	}
}

fn plan(
	computer: &Computer,
	app: App,
	file: &Path,
	before: Option<String>,
	address: &str,
) -> Result<Plan> {
	if let Some(name) = app.command() {
		if let Some(program) = computer.find(name) {
			let replacing = before
				.as_deref()
				.is_some_and(|text| current(app, text).is_some());
			return Ok(Plan::Run(commands(app, &program, address, replacing)));
		}
		if edits(app).is_none() {
			return Err(Error::failed(format!("Could not find the `{name}` command.")).next(format!(
				"Install {} first, or run this in a terminal where `{name}` works. `--print` shows the change.",
				app.title()
			)));
		}
	}
	let (after, part) = edits(app)
		.and_then(|edit| edited(edit, app, before.as_deref().unwrap_or_default(), address))
		.ok_or_else(|| {
			Error::failed(format!(
				"{} is not in a form this command can change safely.",
				file.display()
			))
			.next(format!(
				"Run `openbudget connect {} --print` and add it by hand.",
				app.id()
			))
		})?;
	Ok(Plan::Write {
		before,
		after,
		part,
	})
}

/// A command as it could be typed. Every argument is one of ours or an
/// address without spaces.
fn typed(name: &str, arguments: &[String]) -> String {
	std::iter::once(name)
		.chain(arguments.iter().map(String::as_str))
		.collect::<Vec<_>>()
		.join(" ")
}

fn short_name(program: &Path) -> String {
	program
		.file_stem()
		.unwrap_or(OsStr::new(""))
		.to_string_lossy()
		.into_owned()
}

/// Lists the apps found here, and what to type for each.
pub fn list(server: &Server, as_json: bool) -> Result<()> {
	let computer = Computer::this()?;
	let mut found = Vec::new();
	for app in LOCAL {
		if computer.has(app) {
			let address = computer
				.file(app)
				.and_then(|file| fs::read_to_string(file).ok())
				.and_then(|text| current(app, &text));
			found.push((app, address));
		}
	}
	if as_json {
		let apps: Vec<Value> = found
			.iter()
			.map(|(app, address)| json!({"app": app.id(), "name": app.title(), "address": address}))
			.collect();
		println!("{:#}", json!({"server": server.mcp_url(), "apps": apps}));
		return Ok(());
	}
	if found.is_empty() {
		println!("No AI app this command can set up was found on this computer.");
	} else {
		let mut table = Table::new(&[
			("APP", Align::Left),
			("OPENBUDGET", Align::Left),
			("TO ADD IT", Align::Left),
		]);
		for (app, address) in &found {
			let (state, command) = match address {
				Some(address) if *address == server.mcp_url() => ("added", String::new()),
				Some(_) => (
					"another address",
					format!("openbudget connect {}", app.id()),
				),
				None => ("not added", format!("openbudget connect {}", app.id())),
			};
			table.row([app.title().to_owned(), state.to_owned(), command]);
		}
		table.print();
	}
	println!(
		"\nFor Claude or ChatGPT on the web, run `openbudget connect claude` or `openbudget connect chatgpt`."
	);
	Ok(())
}

/// The steps for an app that is set up on the web.
fn web_steps(app: App, server: &Server) -> String {
	let steps: &[&str] = if app == App::Claude {
		&[
			"Open https://claude.ai/settings/connectors",
			"Choose Add custom connector, and paste the address.",
			"Choose Connect, then sign in to OpenBudget and pick what Claude may do.",
		]
	} else {
		&[
			"Open https://chatgpt.com and go to Settings, then Apps.",
			"Turn on developer mode if Create is not there, then choose Create.",
			"Paste the address, choose OAuth, then sign in to OpenBudget and pick what ChatGPT may do.",
		]
	};
	let mut text = format!(
		"{} connects with this address:\n\n  {}\n",
		app.title(),
		server.mcp_url()
	);
	for (index, step) in steps.iter().enumerate() {
		text.push_str(&format!("\n{}. {step}", index + 1));
	}
	text
}

pub fn connect(app: App, server: &Server, print: bool, yes: bool) -> Result<()> {
	let address = server.mcp_url();
	let computer = Computer::this()?;
	let Some(file) = computer.file(app) else {
		println!("{}", web_steps(app, server));
		return Ok(());
	};
	let before = read(&file)?;

	if print {
		// The change itself, whether or not the app is here.
		if let Some(name) = app.command() {
			let replacing = before
				.as_deref()
				.is_some_and(|text| current(app, text).is_some());
			for (program, arguments) in commands(app, Path::new(name), &address, replacing) {
				println!("{}", typed(&program.to_string_lossy(), &arguments));
			}
		} else if let Some((_, part)) = edits(app).and_then(|edit| edited(edit, app, "", &address))
		{
			eprintln!("Add this to {}:\n", file.display());
			println!("{part}");
		}
		return Ok(());
	}

	if before
		.as_deref()
		.and_then(|text| current(app, text))
		.as_deref()
		== Some(&address)
	{
		println!("{} already has OpenBudget. {}", app.title(), app.sign_in());
		return Ok(());
	}
	if !computer.has(app) {
		return Err(
			Error::failed(format!("Could not find {} on this computer.", app.title())).next(
				format!(
					"Install it first, or run `openbudget connect {} --print` to see the change.",
					app.id()
				),
			),
		);
	}
	let plan = plan(&computer, app, &file, before, &address)?;
	match &plan {
		Plan::Run(commands) => {
			println!(
				"This runs {}'s own command, which changes {}:\n",
				app.title(),
				file.display()
			);
			for (program, arguments) in commands {
				println!("  {}", bold(&typed(&short_name(program), arguments)));
			}
		}
		Plan::Write { part, .. } => {
			println!(
				"This adds OpenBudget to {} and keeps everything else:\n",
				file.display()
			);
			for line in part.lines() {
				println!("  {}", bold(line));
			}
		}
	}
	println!();
	if !yes && !agreed()? {
		println!("Nothing changed.");
		return Ok(());
	}

	let backup = back_up(&file)?;
	match plan {
		Plan::Run(commands) => run(app, &file, &commands, &address)?,
		Plan::Write { before, after, .. } => write(&file, before.as_deref(), &after)?,
	}
	println!("{} now has OpenBudget. {}", app.title(), app.sign_in());
	if let Some(backup) = backup {
		println!("Your earlier settings are in {}.", backup.display());
	}
	Ok(())
}

fn agreed() -> Result<bool> {
	if !io::stdin().is_terminal() {
		return Err(Error::usage("There is no terminal to ask you on.")
			.next("Add `--yes` to go ahead without asking."));
	}
	eprint!("Go ahead? [y/N] ");
	let mut answer = String::new();
	io::stdin()
		.lock()
		.read_line(&mut answer)
		.map_err(|error| Error::failed(format!("Could not read your answer: {error}.")))?;
	Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}

/// Copies the file beside itself, with the same permissions.
fn back_up(file: &Path) -> Result<Option<PathBuf>> {
	if !file.exists() {
		return Ok(None);
	}
	let failed = |error: io::Error| {
		Error::failed(format!(
			"Could not copy {} first, so nothing changed: {error}.",
			file.display()
		))
	};
	let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
	let name = file
		.file_name()
		.unwrap_or_default()
		.to_string_lossy()
		.into_owned();
	for attempt in 0..100 {
		let suffix = if attempt == 0 {
			String::new()
		} else {
			format!("-{attempt}")
		};
		let backup = file.with_file_name(format!("{name}.before-openbudget-{stamp}{suffix}"));
		if !backup.exists() {
			fs::copy(file, &backup).map_err(failed)?;
			return Ok(Some(backup));
		}
	}
	Err(failed(io::ErrorKind::AlreadyExists.into()))
}

fn run(app: App, file: &Path, commands: &[(PathBuf, Vec<String>)], address: &str) -> Result<()> {
	let by_hand = || {
		format!(
			"`openbudget connect {} --print` shows the command to run yourself.",
			app.id()
		)
	};
	for (program, arguments) in commands {
		let status = Command::new(program)
			.args(arguments)
			.stdin(Stdio::null())
			.status()
			.map_err(|error| {
				Error::failed(format!("Could not run `{}`: {error}.", short_name(program)))
					.next(by_hand())
			})?;
		if !status.success() {
			return Err(
				Error::failed(format!("{} did not add OpenBudget.", app.title())).next(by_hand()),
			);
		}
	}
	// Some versions end well without doing anything.
	if read(file)?.and_then(|text| current(app, &text)).as_deref() != Some(address) {
		return Err(Error::failed(format!(
			"{} finished, but {} does not show OpenBudget.",
			app.title(),
			file.display()
		))
		.next(by_hand()));
	}
	Ok(())
}

fn write(file: &Path, before: Option<&str>, after: &str) -> Result<()> {
	let failed = |error: io::Error| {
		Error::failed(format!("Could not change {}: {error}.", file.display()))
			.next("If another program manages this file, add the change there. `--print` shows it.")
	};
	if read(file)?.as_deref() != before {
		return Err(Error::failed(format!(
			"{} changed while you were deciding, so it was left alone.",
			file.display()
		))
		.next("Run the command again."));
	}
	// Through a link, so a file kept in a dotfiles folder stays there.
	let target = if before.is_some() {
		fs::canonicalize(file).map_err(failed)?
	} else {
		file.to_owned()
	};
	let permissions = fs::metadata(&target).ok().map(|about| about.permissions());
	replace(&target, after.as_bytes(), permissions).map_err(failed)
}

#[cfg(test)]
mod tests {
	use super::*;

	const ADDRESS: &str = "https://openbudget.fun/mcp";

	#[test]
	fn json_keeps_comments_order_and_other_servers() {
		let text = "{\n  // my servers\n  \"mcpServers\": {\n    \"other\": { \"command\": \"x\", \"env\": { \"KEY\": \"secret\" } }, // keep\n  },\n  \"last\": 1\n}\n";
		let (after, part) = edited(Edit::Json("mcpServers"), App::Cursor, text, ADDRESS).unwrap();
		for kept in [
			"// my servers",
			"// keep",
			"\"KEY\": \"secret\"",
			"\"last\": 1",
		] {
			assert!(after.contains(kept), "{kept} in {after}");
		}
		assert_eq!(current(App::Cursor, &after).as_deref(), Some(ADDRESS));
		assert!(!part.contains("secret"));
		assert_eq!(current(App::Cursor, &part).as_deref(), Some(ADDRESS));
		// Again, with a new address, changes only that.
		let (again, _) = edited(
			Edit::Json("mcpServers"),
			App::Cursor,
			&after,
			"https://example.org/mcp",
		)
		.unwrap();
		assert_eq!(again, after.replace(ADDRESS, "https://example.org/mcp"));
	}

	#[test]
	fn an_empty_or_new_file_works_and_a_broken_one_is_left_alone() {
		for text in ["", "{}", "\n"] {
			let (after, _) = edited(Edit::Json("servers"), App::VsCode, text, ADDRESS).unwrap();
			let value: Value = serde_json::from_str(&after).unwrap();
			assert_eq!(
				value,
				json!({"servers": {"openbudget": {"type": "http", "url": ADDRESS}}})
			);
		}
		for text in ["{", "[]", "{\"servers\": []}"] {
			assert!(
				edited(Edit::Json("servers"), App::VsCode, text, ADDRESS).is_none(),
				"{text}"
			);
		}
		assert!(edited(Edit::Toml, App::Codex, "a = ", ADDRESS).is_none());
		assert!(edited(Edit::Toml, App::Codex, "mcp_servers = 1", ADDRESS).is_none());
	}

	#[test]
	fn toml_keeps_comments_and_other_servers() {
		let text = "# mine\nmodel = \"x\"\n\n[mcp_servers.other]\ncommand = \"y\" # keep\n";
		let (after, part) = edited(Edit::Toml, App::Codex, text, ADDRESS).unwrap();
		assert_eq!(
			after,
			format!("{text}\n[mcp_servers.openbudget]\nurl = \"{ADDRESS}\"\n")
		);
		assert_eq!(
			part,
			format!("[mcp_servers.openbudget]\nurl = \"{ADDRESS}\"")
		);
		assert_eq!(current(App::Codex, &after).as_deref(), Some(ADDRESS));
		let (again, _) = edited(Edit::Toml, App::Codex, &after, "https://example.org/mcp").unwrap();
		assert_eq!(again, after.replace(ADDRESS, "https://example.org/mcp"));
	}

	#[test]
	fn each_app_s_own_format_is_read() {
		for (app, text) in [
			(
				App::ClaudeCode,
				r#"{"mcpServers":{"openbudget":{"type":"http","url":"U"}}}"#,
			),
			(
				App::Gemini,
				r#"{"mcpServers":{"openbudget":{"httpUrl":"U"}}}"#,
			),
			(
				App::Gemini,
				r#"{"mcpServers":{"openbudget":{"url":"U","type":"http"}}}"#,
			),
			(
				App::OpenCode,
				r#"{"mcp":{"openbudget":{"type":"remote","url":"U"}}}"#,
			),
			(
				App::OpenCode,
				r#"{"mcp":{"servers":{"openbudget":{"type":"remote","url":"U"}}}}"#,
			),
			(App::VsCode, r#"{"servers":{"openbudget":{"url":"U"}}}"#),
			(App::Codex, "[mcp_servers.openbudget]\nurl = \"U\""),
		] {
			assert_eq!(current(app, text).as_deref(), Some("U"), "{text}");
		}
		assert_eq!(
			current(App::Cursor, r#"{"mcpServers":{"other":{"url":"U"}}}"#),
			None
		);
	}
}
