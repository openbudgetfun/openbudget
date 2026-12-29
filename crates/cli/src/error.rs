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
	/// The server did not answer.
	Unreachable = 5,
}

/// A failure as the person reads it: what happened, then what to do next.
#[derive(Debug)]
pub struct Error {
	pub kind: Kind,
	pub message: String,
	pub next: Option<String>,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
	pub fn new(kind: Kind, message: impl Into<String>) -> Self {
		Self {
			kind,
			message: message.into(),
			next: None,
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
