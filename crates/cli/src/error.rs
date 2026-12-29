//! What can go wrong, and the exit code each kind ends with.

use std::fmt;

/// The exit codes, documented in `docs/cli.md`. Clap uses 2 for bad usage too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
	/// The command could not be done, or the server refused it.
	Failed = 1,
	/// The command was written wrong.
	Usage = 2,
	/// Nobody is signed in, or the sign-in has ended.
	SignIn = 3,
	/// The sign-in may not do this.
	Level = 4,
	/// The server could not be reached, or its answer was lost.
	Unreachable = 5,
}

/// A failure as the person reads it: what happened, then what to do next.
#[derive(Debug)]
pub struct Error {
	pub kind: Kind,
	pub message: String,
	pub next: Option<String>,
	/// The request may have arrived, and only the answer is missing.
	pub lost: bool,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
	pub fn new(kind: Kind, message: impl Into<String>) -> Self {
		Self {
			kind,
			message: message.into(),
			next: None,
			lost: false,
		}
	}

	pub fn failed(message: impl Into<String>) -> Self {
		Self::new(Kind::Failed, message)
	}

	pub fn usage(message: impl Into<String>) -> Self {
		Self::new(Kind::Usage, message)
	}

	pub fn sign_in(message: impl Into<String>) -> Self {
		Self::new(Kind::SignIn, message).next("Run `openbudget login` to sign in.")
	}

	/// Marks whether the server may have done what was asked.
	pub fn lost(mut self, lost: bool) -> Self {
		self.lost = lost;
		self
	}

	/// For a request that changes data: when the answer is lost, says what may
	/// have happened and how to look, because trying again could do it twice.
	pub fn if_lost(mut self, happened: &str, look: &str) -> Self {
		if self.lost {
			self.kind = Kind::Unreachable;
			self.message = format!("{} {happened}", self.message);
			self.next = Some(look.to_owned());
		}
		self
	}

	/// Says what to do about it.
	pub fn next(mut self, next: impl Into<String>) -> Self {
		self.next = Some(next.into());
		self
	}
}

impl fmt::Display for Error {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.message)
	}
}

impl std::error::Error for Error {}
