//! Independent request budgets for upload and poll, keyed before and after authentication.

use std::collections::HashMap;
use std::hash::Hash;
use std::net::IpAddr;
use std::net::Ipv6Addr;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use openbudget_reader_types::ProblemCode;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::Semaphore;
use tokio::sync::SemaphorePermit;
use tokio::time::Instant;
use uuid::Uuid;

const WINDOW: Duration = Duration::from_secs(60);
const MAX_KEYS: usize = 4096;

pub(super) struct Lane {
	capacity: Semaphore,
	by_peer: Quota<IpAddr>,
	by_owner: Quota<Uuid>,
}

impl Lane {
	pub(super) fn upload() -> Self {
		Self {
			capacity: Semaphore::new(16),
			by_peer: Quota::new(2, 64),
			by_owner: Quota::new(2, 32),
		}
	}

	/// Spoken notes: one person speaks one note at a time, a few a minute.
	pub(super) fn speech() -> Self {
		Self {
			capacity: Semaphore::new(16),
			by_peer: Quota::new(2, 30),
			by_owner: Quota::new(2, 20),
		}
	}

	pub(super) fn poll() -> Self {
		Self {
			capacity: Semaphore::new(32),
			by_peer: Quota::new(4, 240),
			by_owner: Quota::new(4, 120),
		}
	}

	pub(super) fn peer(
		&self,
		peer: IpAddr,
	) -> Result<(OwnedSemaphorePermit, SemaphorePermit<'_>), ProblemCode> {
		let peer = match peer {
			IpAddr::V6(ip) => {
				ip.to_ipv4_mapped().map_or_else(
					|| IpAddr::V6(Ipv6Addr::from(u128::from(ip) & (u128::MAX << 64))),
					IpAddr::V4,
				)
			}
			ip => ip,
		};
		let peer_slot = self.by_peer.enter(peer)?;
		let global_slot = self.capacity.try_acquire().map_err(|_| ProblemCode::Busy)?;
		Ok((peer_slot, global_slot))
	}

	pub(super) fn owner(&self, owner: Uuid) -> Result<OwnedSemaphorePermit, ProblemCode> {
		self.by_owner.enter(owner)
	}
}

struct Quota<K> {
	keys: Mutex<HashMap<K, Bucket>>,
	concurrent: usize,
	per_window: usize,
}

struct Bucket {
	slots: Arc<Semaphore>,
	window_start: Instant,
	requests: usize,
}

impl<K: Eq + Hash> Quota<K> {
	fn new(concurrent: usize, per_window: usize) -> Self {
		Self {
			keys: Mutex::new(HashMap::new()),
			concurrent,
			per_window,
		}
	}

	fn enter(&self, key: K) -> Result<OwnedSemaphorePermit, ProblemCode> {
		let mut keys = self
			.keys
			.lock()
			.map_err(|_| ProblemCode::ServiceUnavailable)?;
		let now = Instant::now();
		if keys.len() == MAX_KEYS && !keys.contains_key(&key) {
			keys.retain(|_, bucket| {
				now - bucket.window_start < WINDOW
					|| bucket.slots.available_permits() < self.concurrent
			});
			if keys.len() == MAX_KEYS {
				return Err(ProblemCode::Busy);
			}
		}
		let bucket = keys.entry(key).or_insert_with(|| {
			Bucket {
				slots: Arc::new(Semaphore::new(self.concurrent)),
				window_start: now,
				requests: 0,
			}
		});
		if now - bucket.window_start >= WINDOW {
			bucket.window_start = now;
			bucket.requests = 0;
		}
		if bucket.requests == self.per_window {
			return Err(ProblemCode::Busy);
		}
		let slot = Arc::clone(&bucket.slots)
			.try_acquire_owned()
			.map_err(|_| ProblemCode::Busy)?;
		bucket.requests += 1;
		Ok(slot)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[tokio::test(start_paused = true)]
	async fn quota_bounds_concurrency_and_rate_and_replenishes() {
		let quota = Quota::new(1, 2);
		let permit = quota.enter(1).unwrap();
		assert!(matches!(quota.enter(1), Err(ProblemCode::Busy)));
		drop(quota.enter(2).unwrap());
		drop(permit);
		drop(quota.enter(1).unwrap());
		assert!(matches!(quota.enter(1), Err(ProblemCode::Busy)));
		tokio::time::advance(WINDOW).await;
		assert!(quota.enter(1).is_ok());
	}
	#[test]
	fn the_global_upload_limit_does_not_consume_poll_capacity() {
		let uploads = Lane::upload();
		let polls = Lane::poll();
		let running = (1..=16)
			.map(|ip| uploads.peer(IpAddr::from([127, 0, 0, ip])).unwrap())
			.collect::<Vec<_>>();
		assert!(matches!(
			uploads.peer(IpAddr::from([127, 0, 0, 17])),
			Err(ProblemCode::Busy)
		));
		assert!(polls.peer(IpAddr::from([127, 0, 0, 17])).is_ok());
		drop(running);
		assert!(uploads.peer(IpAddr::from([127, 0, 0, 17])).is_ok());
	}
	#[test]
	fn rotating_ipv6_addresses_share_admission_within_the_same_prefix() {
		let lane = Lane::upload();
		let _first = lane.peer("2001:db8:1::1".parse().unwrap()).unwrap();
		let _second = lane.peer("2001:db8:1::2".parse().unwrap()).unwrap();
		assert!(matches!(
			lane.peer("2001:db8:1::3".parse().unwrap()),
			Err(ProblemCode::Busy)
		));
		assert!(lane.peer("2001:db8:2::1".parse().unwrap()).is_ok());
	}
}
