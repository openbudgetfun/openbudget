//! What stays on this computer: the settings, and each server's sign-in.
//!
//! A sign-in goes to the operating system's keychain (Keychain, the Secret
//! Service or the Credential Manager). Where there is none it goes to
//! `credentials.json`, which only the owner can read. The settings remember
//! which one holds it, and hold no secret themselves.
//!
//! Everything that writes holds the [`Lock`], so two commands at once cannot
//! lose each other's changes or spend one refresh token twice.

use std::collections::BTreeMap;
use std::fs;
use std::fs::File;
use std::io;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::Error;
use crate::error::Result;
use crate::http::Server;

/// Set to `file` to keep sign-ins out of the keychain.
const STORE_SETTING: &str = "OPENBUDGET_CREDENTIAL_STORE";
const KEYCHAIN_SERVICE: &str = "fun.openbudget.cli";

/// What a sign-in may do. Each level includes the ones before it.
#[derive(
	Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum Level {
	/// Read budgets, accounts and transactions
	Read,
	/// Also make suggestions that wait for you in OpenBudget
	Propose,
	/// Also change data directly, which `openbudget add` needs
	Write,
}

impl Level {
	pub fn name(self) -> &'static str {
		match self {
			Self::Read => "read",
			Self::Propose => "propose",
			Self::Write => "write",
		}
	}

	/// The name on OpenBudget's connect screen.
	pub fn title(self) -> &'static str {
		match self {
			Self::Read => "Read only",
			Self::Propose => "Suggest changes",
			Self::Write => "Full control",
		}
	}
}

/// One server's sign-in. It has no `Debug`, so it cannot end up in a message.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Credential {
	/// A browser sign-in.
	OAuth {
		client_id: String,
		/// Removes this computer's entry from the connected apps on sign-out.
		registration_token: Option<String>,
		access_token: String,
		refresh_token: String,
		/// Seconds since the epoch.
		expires_at: i64,
		level: Level,
		email: Option<String>,
	},
	/// An access token made in OpenBudget.
	Token { token: String, level: Level },
}

impl Credential {
	pub fn bearer(&self) -> &str {
		match self {
			Self::OAuth { access_token, .. } => access_token,
			Self::Token { token, .. } => token,
		}
	}

	pub fn level(&self) -> Level {
		match self {
			Self::OAuth { level, .. } | Self::Token { level, .. } => *level,
		}
	}

	pub fn email(&self) -> Option<&str> {
		match self {
			Self::OAuth { email, .. } => email.as_deref(),
			Self::Token { .. } => None,
		}
	}
}

/// Where a sign-in is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
	Keychain,
	File,
}

/// A budget to use when a command names none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Budget {
	pub id: String,
	pub name: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerSettings {
	pub place: Option<Place>,
	pub budget: Option<Budget>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
	/// The server last signed in to by name.
	pub server: Option<String>,
	pub servers: BTreeMap<String, ServerSettings>,
}

/// The folders everything above lives in.
#[derive(Clone)]
pub struct Store {
	folder: PathBuf,
	/// Where `credentials.json` goes. The same folder, except on Windows.
	secrets: PathBuf,
}

/// Held while anything in the folder changes; released when dropped.
pub struct Lock {
	_file: File,
}

impl Store {
	/// `~/.config/openbudget`, or `%APPDATA%\openbudget` on Windows. Some
	/// networks copy that Windows folder to a server, so sign-ins go in
	/// `%LOCALAPPDATA%\openbudget`, which stays on the computer.
	pub fn open() -> Result<Self> {
		let folders = if cfg!(windows) {
			absolute("APPDATA").zip(absolute("LOCALAPPDATA"))
		} else {
			absolute("XDG_CONFIG_HOME")
				.or_else(|| std::env::home_dir().map(|home| home.join(".config")))
				.map(|base| (base.clone(), base))
		};
		folders
			.map(|(settings, secrets)| Self {
				folder: settings.join("openbudget"),
				secrets: secrets.join("openbudget"),
			})
			.ok_or_else(|| {
				Error::failed("Could not find the folder for your settings.").next(
					if cfg!(windows) {
						"Set APPDATA and LOCALAPPDATA and try again."
					} else {
						"Set HOME and try again."
					},
				)
			})
	}

	pub fn credentials_file(&self) -> PathBuf {
		self.secrets.join("credentials.json")
	}

	fn settings_file(&self) -> PathBuf {
		self.folder.join("config.json")
	}

	/// Waits for any other `openbudget` command that is changing something.
	pub fn lock(&self) -> Result<Lock> {
		let failed = |error| unusable(&self.folder, &error);
		create_private_folder(&self.folder).map_err(failed)?;
		create_private_folder(&self.secrets).map_err(|error| unusable(&self.secrets, &error))?;
		let file = File::options()
			.create(true)
			.truncate(false)
			.write(true)
			.open(self.folder.join("lock"))
			.map_err(failed)?;
		file.lock().map_err(failed)?;
		Ok(Lock { _file: file })
	}

	pub fn settings(&self) -> Result<Settings> {
		read_json(&self.settings_file())
	}

	pub fn change_settings(&self, _lock: &Lock, change: impl FnOnce(&mut Settings)) -> Result<()> {
		let mut settings = self.settings()?;
		change(&mut settings);
		write_private_json(&self.settings_file(), &settings)
	}

	/// The sign-in for `server`, and where it was.
	pub fn load(&self, server: &Server) -> Result<Option<(Credential, Place)>> {
		let settings = self.settings()?;
		let place = settings
			.servers
			.get(server.origin())
			.and_then(|known| known.place);
		let credential = match place {
			None => None,
			Some(Place::Keychain) => keychain::read(server.origin()).map_err(|error| {
				Error::failed(format!(
					"Could not read your sign-in from the {}: {error}.",
					keychain::NAME
				))
				.next(format!(
					"Unlock it and try again, or sign in again with {STORE_SETTING}=file to use a file instead."
				))
			})?,
			Some(Place::File) => self.file_credentials()?.remove(server.origin()),
		};
		Ok(credential.zip(place))
	}

	/// Keeps the sign-in for `server` and says where it went.
	pub fn save(&self, lock: &Lock, server: &Server, credential: &Credential) -> Result<Place> {
		let in_keychain = !file_only()? && keychain::write(server.origin(), credential).is_ok();
		let mut file = self.file_credentials()?;
		let place = if in_keychain {
			if file.remove(server.origin()).is_some() {
				self.write_file_credentials(&file)?;
			}
			Place::Keychain
		} else {
			let known = self.settings()?.servers.remove(server.origin());
			if known.and_then(|known| known.place) == Some(Place::Keychain) {
				// Replaced by the file, so a copy left behind is only stale.
				let _ = keychain::remove(server.origin());
			}
			file.insert(server.origin().to_owned(), credential.clone());
			self.write_file_credentials(&file)?;
			Place::File
		};
		self.change_settings(lock, |settings| {
			settings
				.servers
				.entry(server.origin().to_owned())
				.or_default()
				.place = Some(place);
		})?;
		Ok(place)
	}

	/// Forgets the sign-in and the remembered budget for `server`.
	pub fn forget(&self, lock: &Lock, server: &Server) -> Result<()> {
		let known = self.settings()?.servers.remove(server.origin());
		if known.and_then(|known| known.place) == Some(Place::Keychain) {
			keychain::remove(server.origin()).map_err(|error| {
				Error::failed(format!(
					"Could not remove your sign-in from the {}: {error}.",
					keychain::NAME
				))
				.next("Unlock it and try again.")
			})?;
		}
		let mut file = self.file_credentials()?;
		if file.remove(server.origin()).is_some() {
			self.write_file_credentials(&file)?;
		}
		self.change_settings(lock, |settings| {
			settings.servers.remove(server.origin());
			if settings.server.as_deref() == Some(server.origin()) {
				settings.server = None;
			}
		})
	}

	fn file_credentials(&self) -> Result<BTreeMap<String, Credential>> {
		let path = self.credentials_file();
		tighten(&path).map_err(|error| unusable(&path, &error))?;
		read_json(&path)
	}

	fn write_file_credentials(&self, credentials: &BTreeMap<String, Credential>) -> Result<()> {
		let path = self.credentials_file();
		if credentials.is_empty() {
			return match fs::remove_file(&path) {
				Err(error) if error.kind() != io::ErrorKind::NotFound => {
					Err(unusable(&path, &error))
				}
				_ => Ok(()),
			};
		}
		write_private_json(&path, credentials)
	}

	/// Where a sign-in is, in words.
	pub fn describe(&self, place: Place) -> String {
		match place {
			Place::Keychain => format!("the {}", keychain::NAME),
			Place::File => format!(
				"{}, which only you can read",
				self.credentials_file().display()
			),
		}
	}
}

/// A folder named by the environment, if it is a full path.
fn absolute(name: &str) -> Option<PathBuf> {
	std::env::var_os(name)
		.map(PathBuf::from)
		.filter(|path| path.is_absolute())
}

fn file_only() -> Result<bool> {
	match std::env::var(STORE_SETTING).as_deref() {
		Ok("file") => Ok(true),
		Err(_) | Ok("" | "keychain") => Ok(false),
		Ok(_) => Err(Error::usage(format!(
			"{STORE_SETTING} must be `keychain` or `file`."
		))),
	}
}

fn unusable(path: &Path, error: &io::Error) -> Error {
	Error::failed(format!("Could not use {}: {error}.", path.display()))
		.next("Check that you own it and that the disk has space.")
}

fn read_json<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
	match fs::read_to_string(path) {
		// The parser's message can quote the file, which may hold a token.
		Ok(text) => serde_json::from_str(&text).map_err(|_| {
			Error::failed(format!("{} is damaged.", path.display()))
				.next("Move it away and run `openbudget login` again.")
		}),
		Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
		Err(error) => Err(unusable(path, &error)),
	}
}

fn write_private_json(path: &Path, value: &impl Serialize) -> Result<()> {
	let mut text = serde_json::to_string_pretty(value)
		.map_err(|_| Error::failed(format!("Could not write {}.", path.display())))?;
	text.push('\n');
	replace(path, text.as_bytes(), None).map_err(|error| unusable(path, &error))
}

/// Replaces `path` in one step, so a crash leaves the old file or the new one.
/// The new file is the owner's alone unless `permissions` says otherwise.
pub fn replace(path: &Path, bytes: &[u8], permissions: Option<fs::Permissions>) -> io::Result<()> {
	let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
	// Created with mode 0600, before anything is written to it.
	let mut file = tempfile::Builder::new()
		.prefix(".openbudget-")
		.tempfile_in(folder)?;
	file.write_all(bytes)?;
	if let Some(permissions) = permissions {
		file.as_file().set_permissions(permissions)?;
	}
	file.as_file().sync_all()?;
	file.persist(path)?;
	Ok(())
}

#[cfg(unix)]
fn create_private_folder(path: &Path) -> io::Result<()> {
	use std::os::unix::fs::DirBuilderExt;
	if let Some(parent) = path.parent() {
		fs::create_dir_all(parent)?;
	}
	match fs::DirBuilder::new().mode(0o700).create(path) {
		Err(error) if error.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => Ok(()),
		result => result,
	}
}

/// Both Windows folders are already the owner's alone.
#[cfg(not(unix))]
fn create_private_folder(path: &Path) -> io::Result<()> {
	fs::create_dir_all(path)
}

/// Takes back access someone else was given to the credentials file.
#[cfg(unix)]
fn tighten(path: &Path) -> io::Result<()> {
	use std::os::unix::fs::PermissionsExt;
	match fs::metadata(path) {
		Ok(about) if about.permissions().mode() & 0o077 != 0 => {
			fs::set_permissions(path, fs::Permissions::from_mode(0o600))
		}
		Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
		_ => Ok(()),
	}
}

#[cfg(not(unix))]
fn tighten(_path: &Path) -> io::Result<()> {
	Ok(())
}

mod keychain {
	//! One entry per server, holding the sign-in as JSON.

	use keyring::Entry;
	use keyring::Error;

	use super::Credential;
	use super::KEYCHAIN_SERVICE;

	pub const NAME: &str = if cfg!(target_os = "macos") {
		"macOS Keychain"
	} else if cfg!(windows) {
		"Windows Credential Manager"
	} else {
		"system keyring"
	};

	/// A failure in words. `keyring`'s own can carry the stored bytes.
	fn plain(error: &Error) -> &'static str {
		match error {
			Error::NoStorageAccess(_) => "it is locked or not available",
			Error::BadEncoding(_) => "the entry is damaged",
			Error::TooLong(..) => "the entry is too large",
			Error::Ambiguous(_) => "there is more than one entry",
			_ => "it did not answer",
		}
	}

	pub fn read(origin: &str) -> Result<Option<Credential>, &'static str> {
		let secret = Entry::new(KEYCHAIN_SERVICE, origin).and_then(|entry| entry.get_secret());
		match secret {
			Ok(secret) => serde_json::from_slice(&secret)
				.map(Some)
				.map_err(|_| "the entry is damaged"),
			Err(Error::NoEntry) => Ok(None),
			Err(error) => Err(plain(&error)),
		}
	}

	/// Writes the entry and reads it back, so a keychain that forgets is not
	/// trusted with a sign-in.
	pub fn write(origin: &str, credential: &Credential) -> Result<(), &'static str> {
		let secret = serde_json::to_vec(credential).map_err(|_| "the entry is damaged")?;
		let entry = Entry::new(KEYCHAIN_SERVICE, origin).map_err(|error| plain(&error))?;
		entry.set_secret(&secret).map_err(|error| plain(&error))?;
		match entry.get_secret() {
			Ok(kept) if kept == secret => Ok(()),
			_ => Err("it did not keep the entry"),
		}
	}

	pub fn remove(origin: &str) -> Result<(), &'static str> {
		match Entry::new(KEYCHAIN_SERVICE, origin).and_then(|entry| entry.delete_credential()) {
			Ok(()) | Err(Error::NoEntry) => Ok(()),
			Err(error) => Err(plain(&error)),
		}
	}
}
