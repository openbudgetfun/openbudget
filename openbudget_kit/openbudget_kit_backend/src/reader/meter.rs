mod remote;

use async_trait::async_trait;
use chrono::DateTime;
use chrono::Utc;
use openbudget_reader_types::ProblemCode;
pub(super) use remote::HttpMeter;
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
pub(super) struct Attempt {
	pub(super) owner: Uuid,
	pub(super) id: Uuid,
	pub(super) purpose: Purpose,
}

/// What an attempt spends the allowance on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Purpose {
	/// Reading a sentence or a document.
	Reader,
	/// Writing a spoken note down.
	Speech,
}

impl Purpose {
	pub(super) fn wire(self) -> &'static str {
		match self {
			Self::Reader => "reader",
			Self::Speech => "speech",
		}
	}
}

/// The longest recording Dart settles, mirroring Dart AgentPricing.
pub(super) const MAX_REPORTED_SPEECH_SECONDS: u32 = 600;

#[derive(Clone, Copy, Debug)]
pub(super) struct Usage {
	pub(super) prompt_tokens: u32,
	pub(super) cached_tokens: u32,
	pub(super) completion_tokens: u32,
}

impl Usage {
	pub(super) fn checked(self) -> Option<Self> {
		(self.prompt_tokens <= 2_000_000
			&& self.cached_tokens <= 2_000_000
			&& self.completion_tokens <= 131_072)
			.then_some(self)
	}

	/// Mirrors Dart AgentPricing for the in-memory test implementation.
	#[cfg(test)]
	fn cost(self) -> u64 {
		let cached = u64::from(self.cached_tokens.min(self.prompt_tokens));
		let uncached = u64::from(self.prompt_tokens) - cached;
		let output = u64::from(self.completion_tokens);
		(300_000 * uncached + 6_000 * cached + 1_200_000 * output).div_ceil(1_000_000)
	}
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Reservation {
	pub(super) attempt: Attempt,
	pub(super) expires_at: DateTime<Utc>,
}

impl Reservation {
	pub(super) fn expired(self) -> bool {
		self.expires_at <= Utc::now()
	}
}

/// Outcome of one reserved attempt. Missing usage after acceptance needs reconciliation.
#[derive(Clone, Copy, Debug)]
pub(super) enum Settlement {
	Released,
	Charged(Usage),
	/// A transcription, charged by the seconds of audio it heard.
	Heard {
		seconds: u32,
	},
	UnreportedUsage,
}

impl Settlement {
	/// Whether the provider billed this attempt.
	pub(super) fn charged(self) -> bool {
		matches!(self, Self::Charged(_) | Self::Heard { .. })
	}
}

#[async_trait]
pub(super) trait Meter: Send + Sync {
	async fn reserve(&self, attempt: Attempt) -> Result<Reservation, ProblemCode>;

	/// Idempotently record trusted usage, a release, or an unresolved metering anomaly.
	async fn settle(&self, attempt: Attempt, settlement: Settlement) -> Result<(), ProblemCode>;
}

pub(super) struct NoAllowanceSource;

#[async_trait]
impl Meter for NoAllowanceSource {
	async fn reserve(&self, attempt: Attempt) -> Result<Reservation, ProblemCode> {
		let _ = (attempt.owner, attempt.id);
		Err(ProblemCode::MeteringUnavailable)
	}

	async fn settle(&self, _: Attempt, _: Settlement) -> Result<(), ProblemCode> {
		Err(ProblemCode::MeteringUnavailable)
	}
}

#[cfg(test)]
pub(super) mod memory {
	use std::collections::HashMap;
	use std::sync::Mutex;

	use super::*;

	/// An independent, test-only allowance source.
	pub(in crate::reader) struct MemoryMeter {
		allowance: u64,
		accounts: Mutex<HashMap<Uuid, Account>>,
	}

	#[derive(Default)]
	struct Account {
		spend: u64,
		anomalies: usize,
		active: Option<Uuid>,
	}

	impl MemoryMeter {
		pub(in crate::reader) fn new(allowance: u64) -> Self {
			Self {
				allowance,
				accounts: Mutex::new(HashMap::new()),
			}
		}

		pub(in crate::reader) fn spent(&self, owner: Uuid) -> u64 {
			self.accounts
				.lock()
				.unwrap()
				.get(&owner)
				.map_or(0, |account| account.spend)
		}

		pub(in crate::reader) fn anomalies(&self, owner: Uuid) -> usize {
			self.accounts
				.lock()
				.unwrap()
				.get(&owner)
				.map_or(0, |account| account.anomalies)
		}
	}

	#[async_trait]
	impl Meter for MemoryMeter {
		async fn reserve(&self, attempt: Attempt) -> Result<Reservation, ProblemCode> {
			let mut accounts = self
				.accounts
				.lock()
				.map_err(|_| ProblemCode::MeteringUnavailable)?;
			let account = accounts.entry(attempt.owner).or_default();
			if account.spend >= self.allowance {
				return Err(ProblemCode::AllowanceExhausted);
			}
			match account.active {
				None => account.active = Some(attempt.id),
				Some(id) if id == attempt.id => {}
				Some(_) => return Err(ProblemCode::Busy),
			}
			Ok(Reservation {
				attempt,
				expires_at: Utc::now() + chrono::TimeDelta::minutes(5),
			})
		}

		async fn settle(
			&self,
			attempt: Attempt,
			settlement: Settlement,
		) -> Result<(), ProblemCode> {
			let mut accounts = self
				.accounts
				.lock()
				.map_err(|_| ProblemCode::MeteringUnavailable)?;
			if let Some(account) = accounts.get_mut(&attempt.owner)
				&& account.active == Some(attempt.id)
			{
				match settlement {
					Settlement::Released => {}
					Settlement::Charged(usage) => account.spend += usage.cost(),
					// $0.0045 a minute is 75 micro-dollars a second.
					Settlement::Heard { seconds } => account.spend += 75 * u64::from(seconds),
					Settlement::UnreportedUsage => account.anomalies += 1,
				}
				account.active = None;
			}
			Ok(())
		}
	}
}
