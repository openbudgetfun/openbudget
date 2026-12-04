//! Mileage allowances on PCP and lease agreements.
//!
//! Distances are whole miles or kilometres, as the agreement states them.
//! Excess rates are in thousandths of a minor unit per mile or kilometre,
//! so 7.2p a mile is 7200.

use serde::Deserialize;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DistanceUnit {
	Miles,
	Kilometres,
}

/// An agreement's allowance and what going over it costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowance {
	/// Distance allowed a year.
	pub per_year: u32,
	pub term_months: u32,
	/// Charge per unit over the allowance, in thousandths of a minor unit.
	pub excess_rate_milli_minor: i64,
}

/// Where a mileage allowance stands, and where it is heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Projection {
	/// The allowance for the whole agreement.
	pub allowed: u64,
	/// The distance allowed by now, pro rata.
	pub allowed_so_far: u64,
	/// The distance expected by the end at the pace so far.
	pub projected: u64,
	/// How far the projection goes over the allowance.
	pub over: u64,
	/// What that excess would cost at the agreement's rate.
	pub charge_minor: i64,
}

impl Allowance {
	pub fn allowed(&self) -> u64 {
		u64::from(self.per_year) * u64::from(self.term_months) / 12
	}

	/// The charge for going `over` the allowance, rounded half up.
	pub fn charge(&self, over: u64) -> i64 {
		let milli = i128::from(over) * i128::from(self.excess_rate_milli_minor.max(0));
		i64::try_from((milli + 500) / 1_000).unwrap_or(i64::MAX)
	}

	/// Projects `driven` so far, `months_in` months into the agreement, to
	/// its end at the same pace.
	pub fn project(&self, driven: u64, months_in: u32) -> Projection {
		let term = u64::from(self.term_months.max(1));
		let months_in = u64::from(months_in.clamp(1, self.term_months.max(1)));
		let projected = driven * term / months_in;
		let allowed = self.allowed();
		let over = projected.saturating_sub(allowed);
		Projection {
			allowed,
			allowed_so_far: allowed * months_in / term,
			projected,
			over,
			charge_minor: self.charge(over),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_pace_over_the_allowance_projects_a_charge() {
		// 10,000 miles a year over 3 years at 7.2p a mile; 18,000 driven in
		// 18 months is 36,000 by the end, 6,000 over: £432.
		let allowance = Allowance {
			per_year: 10_000,
			term_months: 36,
			excess_rate_milli_minor: 7_200,
		};
		let projection = allowance.project(18_000, 18);
		assert_eq!(projection.allowed, 30_000);
		assert_eq!(projection.allowed_so_far, 15_000);
		assert_eq!(projection.projected, 36_000);
		assert_eq!(projection.over, 6_000);
		assert_eq!(projection.charge_minor, 43_200);
	}

	#[test]
	fn a_pace_under_the_allowance_costs_nothing() {
		let allowance = Allowance {
			per_year: 8_000,
			term_months: 48,
			excess_rate_milli_minor: 10_000,
		};
		let projection = allowance.project(5_000, 12);
		assert_eq!(projection.over, 0);
		assert_eq!(projection.charge_minor, 0);
	}
}
