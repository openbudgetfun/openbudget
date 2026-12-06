use anyhow::Context;
use anyhow::Result;
use anyhow::ensure;
use openbudget_intake::Intake;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
	pub id: String,
	pub locale: String,
	pub text: String,
	pub expected: Intake,
	#[serde(default)]
	pub stress: bool,
	#[serde(default)]
	pub injection: bool,
}

pub fn load() -> Result<Vec<Fixture>> {
	let mut fixtures: Vec<Fixture> = Vec::new();

	for source in [
		include_str!("../../../fixtures/abstention.jsonl"),
		include_str!("../../../fixtures/invoices-bills.jsonl"),
		include_str!("../../../fixtures/notices.jsonl"),
		include_str!("../../../fixtures/payroll-payments.jsonl"),
		include_str!("../../../fixtures/receipts.jsonl"),
		include_str!("../../../fixtures/statements.jsonl"),
		include_str!("../../../fixtures/wallet-tax.jsonl"),
	] {
		for line in source.lines() {
			fixtures.push(serde_json::from_str(line).context("invalid fixture JSONL row")?);
		}
	}
	fixtures.push(serde_json::from_str(include_str!(
		"../../../fixtures/long-statement.json"
	))?);

	for (index, fixture) in fixtures.iter().enumerate() {
		ensure!(
			!fixture.id.is_empty()
				&& fixture
					.id
					.bytes()
					.all(|c| c == b'-' || c.is_ascii_lowercase() || c.is_ascii_digit()),
			"invalid fixture ID"
		);
		ensure!(
			!fixtures[..index]
				.iter()
				.any(|previous| previous.id == fixture.id),
			"duplicate fixture ID {}",
			fixture.id
		);
		fixture
			.expected
			.validate()
			.map_err(anyhow::Error::msg)
			.with_context(|| fixture.id.clone())?;
	}

	Ok(fixtures)
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeSet;

	use openbudget_intake::score::compare;

	use super::*;

	#[test]
	fn frozen_answers_cover_every_kind_and_reconcile() -> Result<()> {
		let fixtures = load()?;
		assert_eq!(
			fixtures
				.iter()
				.map(|fixture| fixture.expected.kind)
				.collect::<BTreeSet<_>>()
				.len(),
			11
		);
		assert!(fixtures.len() >= 40);
		assert!(
			fixtures
				.iter()
				.any(|fixture| fixture.expected.rows.len() >= 150)
		);

		for fixture in fixtures {
			let score = compare(
				&fixture.expected,
				Some(&fixture.expected),
				fixture.injection,
			);
			assert_eq!(
				score.reconciliation.correct, score.reconciliation.total,
				"{}",
				fixture.id
			);
		}

		Ok(())
	}
}
