//! The date the guide's brief and tools read. Production reads the real
//! clock; the replay eval pins a scenario date per golden file, as the
//! earlier harness did, so an accounting file about a 2026 book reads the
//! same on a host whose clock has moved on.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::RwLock;
use std::sync::Weak;

use chrono::DateTime;
use chrono::Utc;

use crate::api::state::BackendState;

type Pinned = (Weak<[u8; 32]>, DateTime<Utc>);

/// Pinned dates per backend state, keyed like the installed transports: by
/// the address of the state's signing key, with a weak reference that tells
/// a live state from a dropped one whose address was reused.
static PINNED: LazyLock<RwLock<HashMap<usize, Pinned>>> = LazyLock::new(|| RwLock::new(HashMap::new()));

fn key(state: &BackendState) -> usize {
	Arc::as_ptr(&state.signing_key) as usize
}

/// Pins the guide's date for `state` (and its clones), or unpins it with
/// `None`. Tests use it; production never calls it.
pub fn pin(state: &BackendState, at: Option<DateTime<Utc>>) {
	if let Ok(mut map) = PINNED.write() {
		map.retain(|_, (weak, _)| weak.strong_count() > 0);
		match at {
			Some(at) => {
				map.insert(key(state), (Arc::downgrade(&state.signing_key), at));
			}
			None => {
				map.remove(&key(state));
			}
		}
	}
}

/// The guide's current time for `state`: a pinned date, or the real clock.
#[must_use]
pub fn now(state: &BackendState) -> DateTime<Utc> {
	if let Ok(map) = PINNED.read()
		&& let Some((weak, at)) = map.get(&key(state))
		&& weak.upgrade().is_some_and(|live| Arc::ptr_eq(&live, &state.signing_key))
	{
		return *at;
	}
	Utc::now()
}
