//! Exact conversions between raw token quantities, decimal unit prices and
//! fiat minor units, and the FIFO P&L estimate. A port of `wallet_math.dart`.
//!
//! Nothing here uses floating point. The single rounding step is half up,
//! matching the ledger helpers.

use std::collections::HashMap;
use std::collections::HashSet;

use chrono::DateTime;
use chrono::Utc;
use num_bigint::BigInt;
use num_bigint::Sign;
use openbudget_money::MAX_SAFE_MINOR;

use super::decimal::ExactDecimal;
use super::decimal::round_half_up;
use super::decimal::ten_pow;

/// A value that cannot be represented safely in minor units.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct WalletValueError(pub &'static str);

/// The minor-unit exponent of a supported currency.
pub fn exponent_for_currency(code: &str) -> Option<u32> {
	openbudget_money::currency_for_code(code).map(|currency| u32::from(currency.decimals))
}

fn require_quantity(quantity_raw: &BigInt) -> Result<(), WalletValueError> {
	if quantity_raw.sign() == Sign::Minus {
		return Err(WalletValueError("Token quantities cannot be negative."));
	}
	Ok(())
}

fn require_decimals(decimals: i64) -> Result<u32, WalletValueError> {
	if !(0..=36).contains(&decimals) {
		return Err(WalletValueError("Token decimals must be between 0 and 36."));
	}
	Ok(decimals as u32)
}

fn safe_minor(value: BigInt) -> Result<i64, WalletValueError> {
	if value > BigInt::from(MAX_SAFE_MINOR) {
		return Err(WalletValueError(
			"Wallet value exceeds the web-safe minor range.",
		));
	}
	Ok(i64::try_from(value).expect("bounded by MAX_SAFE_MINOR"))
}

/// Values `quantity_raw` base units at `unit_price` in `currency_code` minor
/// units, rounding half up once. `None` when the currency is unknown.
pub fn value_minor(
	quantity_raw: &BigInt,
	decimals: i64,
	unit_price: &ExactDecimal,
	currency_code: &str,
) -> Result<Option<i64>, WalletValueError> {
	require_quantity(quantity_raw)?;
	let decimals = require_decimals(decimals)?;
	let Some(exponent) = exponent_for_currency(currency_code) else {
		return Ok(None);
	};
	let numerator = quantity_raw * &unit_price.numerator * ten_pow(exponent);
	let denominator = ten_pow(decimals) * &unit_price.denominator;
	safe_minor(round_half_up(&numerator, &denominator)).map(Some)
}

/// A provider total, in whole currency units, as minor units.
pub fn total_value_minor(
	total_price: &ExactDecimal,
	currency_code: &str,
) -> Result<Option<i64>, WalletValueError> {
	let Some(exponent) = exponent_for_currency(currency_code) else {
		return Ok(None);
	};
	let numerator = &total_price.numerator * ten_pow(exponent);
	safe_minor(round_half_up(&numerator, &total_price.denominator)).map(Some)
}

/// The display unit price behind a provider total, to 18 significant digits.
pub fn unit_price_from_total(
	total_price: &ExactDecimal,
	quantity_raw: &BigInt,
	decimals: i64,
) -> Result<Option<String>, WalletValueError> {
	require_quantity(quantity_raw)?;
	let decimals = require_decimals(decimals)?;
	if quantity_raw.sign() == Sign::NoSign {
		return Ok(None);
	}
	let price = ExactDecimal::new(
		&total_price.numerator * ten_pow(decimals),
		&total_price.denominator * quantity_raw,
	)
	.divide(&ExactDecimal::one(), 18);
	Ok(Some(price.to_string()))
}

/// One token movement used to rebuild an asset's FIFO lots.
#[derive(Clone, Debug)]
pub struct TokenMovement {
	pub mint: String,
	pub from_account: String,
	pub to_account: String,
	pub amount_raw: BigInt,
}

/// A transaction shaped for the FIFO estimator.
#[derive(Clone, Debug)]
pub struct PnlTransaction {
	pub signature: String,
	pub slot: i64,
	pub occurred_at: Option<DateTime<Utc>>,
	pub movements: Vec<TokenMovement>,
}

/// A current holding shaped for the FIFO estimator.
#[derive(Clone, Debug)]
pub struct PnlHolding {
	pub asset_id: String,
	pub quantity_raw: BigInt,
	pub decimals: u32,
	pub unit_price: ExactDecimal,
	pub currency_code: String,
}

/// Estimated minor amounts for one transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransactionPnl {
	pub cost_basis_minor: i64,
	pub proceeds_minor: i64,
	pub realized_pnl_minor: i64,
	pub currency_code: String,
}

/// Estimated minor amounts for one current holding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoldingPnl {
	pub cost_basis_minor: Option<i64>,
	pub realized_pnl_minor: Option<i64>,
	pub currency_code: String,
}

/// The P&L facts a sync writes, plus explicit warnings.
#[derive(Clone, Debug, Default)]
pub struct PnlEstimate {
	pub transactions: HashMap<String, TransactionPnl>,
	pub holdings: HashMap<String, HoldingPnl>,
	pub warnings: Vec<String>,
}

/// A signed rational kept exact until the one half-up rounding step.
#[derive(Clone, Debug)]
struct Rational {
	n: BigInt,
	d: BigInt,
}

impl Rational {
	fn zero() -> Self {
		Self {
			n: BigInt::from(0),
			d: BigInt::from(1),
		}
	}

	fn add(&self, other: &Self) -> Self {
		Self {
			n: &self.n * &other.d + &other.n * &self.d,
			d: &self.d * &other.d,
		}
	}

	fn sub(&self, other: &Self) -> Self {
		Self {
			n: &self.n * &other.d - &other.n * &self.d,
			d: &self.d * &other.d,
		}
	}

	fn scale(&self, numerator: &BigInt, denominator: &BigInt) -> Self {
		Self {
			n: &self.n * numerator,
			d: &self.d * denominator,
		}
	}

	fn max_zero(self) -> Self {
		if self.n.sign() == Sign::Minus {
			Self::zero()
		} else {
			self
		}
	}

	fn minor(&self, exponent: u32) -> Result<i64, WalletValueError> {
		let scaled_n = &self.n * ten_pow(exponent);
		let negative = scaled_n.sign() == Sign::Minus;
		let rounded = round_half_up(&scaled_n.magnitude().clone().into(), &self.d);
		if rounded > BigInt::from(MAX_SAFE_MINOR) {
			return Err(WalletValueError(
				"Wallet P&L exceeds the web-safe minor range.",
			));
		}
		let value = i64::try_from(rounded).expect("bounded by MAX_SAFE_MINOR");
		Ok(if negative { -value } else { value })
	}
}

fn quantity_value(quantity_raw: &BigInt, decimals: u32, unit_price: &ExactDecimal) -> Rational {
	Rational {
		n: quantity_raw * &unit_price.numerator,
		d: ten_pow(decimals) * &unit_price.denominator,
	}
}

struct Lot {
	quantity_raw: BigInt,
	decimals: u32,
	unit_price: ExactDecimal,
}

#[derive(Default)]
struct AssetFifo {
	lots: Vec<Lot>,
	realized: Option<Rational>,
}

impl AssetFifo {
	fn total_quantity(&self) -> BigInt {
		self.lots.iter().map(|lot| &lot.quantity_raw).sum()
	}

	fn total_cost(&self) -> Rational {
		self.lots.iter().fold(Rational::zero(), |sum, lot| {
			sum.add(&quantity_value(
				&lot.quantity_raw,
				lot.decimals,
				&lot.unit_price,
			))
		})
	}

	fn dispose(&mut self, quantity_raw: &BigInt) -> Rational {
		let zero = BigInt::from(0);
		let mut remaining = quantity_raw.clone();
		let mut removed = Rational::zero();
		while remaining > zero && !self.lots.is_empty() {
			let lot = &mut self.lots[0];
			let consumed = if remaining < lot.quantity_raw {
				remaining.clone()
			} else {
				lot.quantity_raw.clone()
			};
			removed = removed.add(&quantity_value(&consumed, lot.decimals, &lot.unit_price));
			lot.quantity_raw -= &consumed;
			remaining -= &consumed;
			if lot.quantity_raw == zero {
				self.lots.remove(0);
			}
		}
		removed
	}
}

fn warn(estimate: &mut PnlEstimate, seen: &mut HashSet<String>, warning: String) {
	if seen.insert(warning.clone()) {
		estimate.warnings.push(warning);
	}
}

/// Rebuilds the FIFO estimate on exact raw quantities and minor units.
///
/// An acquisition lot costs the holding's current unit price, disposals
/// consume the oldest lot first, and a disposal larger than the tracked lots
/// is only a partial estimate. No tax law is inferred beyond that.
pub fn estimate_pnl(
	wallet_address: &str,
	transactions: &[PnlTransaction],
	holdings: &[PnlHolding],
) -> Result<PnlEstimate, WalletValueError> {
	let by_asset: HashMap<&str, &PnlHolding> = holdings
		.iter()
		.map(|holding| (holding.asset_id.as_str(), holding))
		.collect();
	let mut estimate = PnlEstimate::default();
	let mut seen = HashSet::new();
	let mut state: HashMap<String, AssetFifo> = HashMap::new();
	let mut ordered: Vec<&PnlTransaction> = transactions.iter().collect();
	let epoch = DateTime::<Utc>::UNIX_EPOCH;
	ordered.sort_by(|left, right| {
		left.occurred_at
			.unwrap_or(epoch)
			.cmp(&right.occurred_at.unwrap_or(epoch))
			.then(left.slot.cmp(&right.slot))
			.then(left.signature.cmp(&right.signature))
	});
	let zero = BigInt::from(0);
	for transaction in ordered {
		// Insertion order, like the Dart map the old estimator walked.
		let mut net: Vec<(String, BigInt)> = Vec::new();
		for movement in &transaction.movements {
			let mint = movement.mint.trim();
			if mint.is_empty() {
				continue;
			}
			let mut delta = BigInt::from(0);
			if movement.to_account.trim() == wallet_address {
				delta += &movement.amount_raw;
			}
			if movement.from_account.trim() == wallet_address {
				delta -= &movement.amount_raw;
			}
			if delta == zero {
				continue;
			}
			match net.iter_mut().find(|(key, _)| key == mint) {
				Some((_, sum)) => *sum += delta,
				None => net.push((mint.to_owned(), delta)),
			}
		}
		let mut cost = Rational::zero();
		let mut proceeds = Rational::zero();
		let mut currency: Option<String> = None;
		for (asset, delta) in net {
			let Some(holding) = by_asset.get(asset.as_str()) else {
				continue;
			};
			if exponent_for_currency(&holding.currency_code).is_none() {
				warn(
					&mut estimate,
					&mut seen,
					format!("Missing currency exponent for P&L asset {asset}"),
				);
				continue;
			}
			if delta.sign() == Sign::Minus {
				let disposed: BigInt = -delta;
				let fifo = state.entry(asset.clone()).or_default();
				let available = fifo.total_quantity();
				let consumed = fifo.dispose(&disposed);
				let disposal = quantity_value(&disposed, holding.decimals, &holding.unit_price);
				let realized = disposal.sub(&consumed);
				fifo.realized = Some(
					fifo.realized
						.take()
						.unwrap_or_else(Rational::zero)
						.add(&realized),
				);
				cost = cost.add(&consumed);
				proceeds = proceeds.add(&disposal);
				currency = Some(holding.currency_code.clone());
				if disposed > available {
					warn(
						&mut estimate,
						&mut seen,
						format!(
							"Partial P&L estimate for {asset}: disposal exceeded tracked basis quantity."
						),
					);
				}
			} else if delta > zero {
				state.entry(asset.clone()).or_default().lots.push(Lot {
					quantity_raw: delta,
					decimals: holding.decimals,
					unit_price: holding.unit_price.clone(),
				});
			}
		}
		let Some(currency) = currency else {
			continue;
		};
		let exponent = exponent_for_currency(&currency).expect("checked above");
		estimate.transactions.insert(
			transaction.signature.clone(),
			TransactionPnl {
				cost_basis_minor: cost.minor(exponent)?,
				proceeds_minor: proceeds.minor(exponent)?,
				realized_pnl_minor: proceeds.sub(&cost).minor(exponent)?,
				currency_code: currency,
			},
		);
	}
	for holding in holdings {
		let Some(exponent) = exponent_for_currency(&holding.currency_code) else {
			warn(
				&mut estimate,
				&mut seen,
				format!(
					"Missing currency exponent for P&L asset {}",
					holding.asset_id
				),
			);
			continue;
		};
		let fifo = state.get(&holding.asset_id);
		let basis = holding_cost_basis(holding, fifo, &mut estimate, &mut seen);
		let realized = fifo.and_then(|fifo| fifo.realized.as_ref());
		estimate.holdings.insert(
			holding.asset_id.clone(),
			HoldingPnl {
				cost_basis_minor: Some(basis.minor(exponent)?),
				realized_pnl_minor: realized.map(|value| value.minor(exponent)).transpose()?,
				currency_code: holding.currency_code.clone(),
			},
		);
	}
	Ok(estimate)
}

fn holding_cost_basis(
	holding: &PnlHolding,
	fifo: Option<&AssetFifo>,
	estimate: &mut PnlEstimate,
	seen: &mut HashSet<String>,
) -> Rational {
	let zero = BigInt::from(0);
	if holding.quantity_raw == zero {
		return Rational::zero();
	}
	let tracked = fifo.map(AssetFifo::total_quantity).unwrap_or_default();
	let Some(fifo) = fifo.filter(|_| tracked != zero) else {
		return quantity_value(&holding.quantity_raw, holding.decimals, &holding.unit_price);
	};
	let tracked_cost = fifo.total_cost();
	if holding.quantity_raw == tracked {
		return tracked_cost.max_zero();
	}
	if holding.quantity_raw < tracked {
		warn(
			estimate,
			seen,
			format!(
				"Estimated basis scaled down for {}: tracked lots exceed current balance.",
				holding.asset_id
			),
		);
		return tracked_cost
			.scale(&holding.quantity_raw, &tracked)
			.max_zero();
	}
	warn(
		estimate,
		seen,
		format!(
			"Estimated basis backfilled for {}: current balance exceeds tracked lot quantity.",
			holding.asset_id
		),
	);
	let extra = &holding.quantity_raw - &tracked;
	tracked_cost
		.add(&quantity_value(
			&extra,
			holding.decimals,
			&holding.unit_price,
		))
		.max_zero()
}
