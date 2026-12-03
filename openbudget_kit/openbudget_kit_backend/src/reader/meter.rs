use async_trait::async_trait;
use openbudget_reader_client::ProblemCode;
use uuid::Uuid;

#[derive(Clone, Copy)]
pub(super) struct Attempt {
	pub(super) owner: Uuid,
	pub(super) id: Uuid,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Usage {
	pub(super) prompt_tokens: u32,
	pub(super) cached_tokens: u32,
	pub(super) completion_tokens: u32,
}

impl Usage {
	pub(super) fn checked(self) -> Option<Self> {
		(self.cached_tokens <= self.prompt_tokens
			&& self.prompt_tokens > 0
			&& self.prompt_tokens <= 1_000_000
			&& self.completion_tokens <= 1_000_000)
			.then_some(self)
	}

	/// Mirrors Dart AgentPricing for the in-memory test implementation.
	#[cfg(test)]
	fn cost(self) -> u64 {
		let cached = u64::from(self.cached_tokens);
		let uncached = u64::from(self.prompt_tokens) - cached;
		let output = u64::from(self.completion_tokens);
		(300_000 * uncached + 6_000 * cached + 1_200_000 * output).div_ceil(1_000_000)
	}
}

/// Outcome of one reserved attempt. Missing usage after acceptance needs reconciliation.
#[derive(Clone, Copy, Debug)]
pub(super) enum Settlement {
	Released,
	Charged(Usage),
	UnreportedUsage,
}

#[async_trait]
pub(super) trait Meter: Send + Sync {
	async fn check_allowance(&self, owner: Uuid) -> Result<(), ProblemCode>;

	async fn reserve(&self, attempt: Attempt) -> Result<(), ProblemCode>;

	/// Idempotently record trusted usage, a release, or an unresolved metering anomaly.
	async fn settle(&self, attempt: Attempt, settlement: Settlement) -> Result<(), ProblemCode>;
}

pub(super) struct NoAllowanceSource;

#[async_trait]
impl Meter for NoAllowanceSource {
	async fn check_allowance(&self, _: Uuid) -> Result<(), ProblemCode> {
		Err(ProblemCode::MeteringUnavailable)
	}

	async fn reserve(&self, attempt: Attempt) -> Result<(), ProblemCode> {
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
		async fn check_allowance(&self, owner: Uuid) -> Result<(), ProblemCode> {
			let accounts = self
				.accounts
				.lock()
				.map_err(|_| ProblemCode::MeteringUnavailable)?;
			if accounts.get(&owner).map_or(0, |account| account.spend) >= self.allowance {
				return Err(ProblemCode::AllowanceExhausted);
			}
			Ok(())
		}

		async fn reserve(&self, attempt: Attempt) -> Result<(), ProblemCode> {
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
			Ok(())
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
					Settlement::UnreportedUsage => account.anomalies += 1,
				}
				account.active = None;
			}
			Ok(())
		}
	}
}
