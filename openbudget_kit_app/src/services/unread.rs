//! How many notifications the person has not read, for the bell.
//!
//! It is read when a signed-in screen is drawn, at most every five minutes,
//! and again when the person comes back to the app. Nothing runs in the
//! background for it, and a read that fails leaves the count as it was.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;

use leptoskit::prelude::*;
use leptoskit::reactive::ArcRwSignal;

use super::foreground;
use super::session::Session;
use super::session::SessionSlot;

const KEPT_MS: i64 = 5 * 60 * 1000;

#[cfg(test)]
thread_local! {
	/// Tests opt in to the count: the fakes of other screens' tests answer
	/// each request in turn.
	pub(crate) static COUNTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn counts() -> bool {
	#[cfg(test)]
	{
		COUNTS.get()
	}
	#[cfg(not(test))]
	{
		true
	}
}

/// When the count was last asked for: the sign-in, the return to the app,
/// and the time.
type Asked = (u64, u64, i64);

#[derive(Clone, Default)]
pub(crate) struct Unread {
	count: ArcRwSignal<u32>,
	asked: Arc<Mutex<Option<Asked>>>,
}

impl SessionSlot for Unread {
	fn on_sign_out(&self) {
		*self.asked.lock().unwrap_or_else(PoisonError::into_inner) = None;
		self.set(0);
	}
}

impl Unread {
	pub(crate) fn get(&self) -> u32 {
		self.count.get()
	}

	pub(crate) fn set(&self, count: u32) {
		if self.count.get_untracked() != count {
			self.count.set(count);
		}
	}

	/// Whether the count is due to be read again. Asking counts as reading.
	fn due(&self, session: &Session) -> bool {
		let now = super::current_unix_ms().unwrap_or_default();
		let (sign_in, returns) = (session.generation(), foreground::returns_seen());
		let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
		let fresh = asked.is_some_and(|(by, after, at)| {
			by == sign_in && after == returns && (0..KEPT_MS).contains(&(now - at))
		});
		if !fresh {
			*asked = Some((sign_in, returns, now));
		}
		!fresh
	}
}

/// Reads the count again when it is due. Call it while drawing a screen.
pub(crate) fn keep_up(session: &Session) {
	if counts() && session.slot::<Unread>().due(session) {
		let session = session.clone();
		super::tasks::spawn(async move {
			read(&session).await;
		});
	}
}

/// Whether anything waits for someone who has no budget to open.
pub(crate) async fn waits(session: &Session) -> bool {
	counts() && read(session).await.is_some_and(|count| count > 0)
}

async fn read(session: &Session) -> Option<u32> {
	let sign_in = session.generation();
	let count = session
		.request(|client, token| async move { client.unread_notifications(&token).await })
		.await
		.ok()?;
	if session.generation() != sign_in {
		return None;
	}
	session.slot::<Unread>().set(count);
	Some(count)
}
