pub(super) use super::super::reports::fx::Rates;
pub(super) use super::super::reports::fx::convert;
pub(super) use super::super::reports::fx::require_rate;

#[cfg(test)]
fn cross_rate(from: &str, to: &str) -> Option<String> {
	use super::super::reports::fx::{cross, stored_decimal};
	Some(cross(&stored_decimal(from)?, &stored_decimal(to)?))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn cross_rate_rounds_once_to_twelve_significant_digits() {
		assert_eq!(cross_rate("1", "0.8").as_deref(), Some("0.8"));
		assert_eq!(cross_rate("1.1", "0.8").as_deref(), Some("0.727272727273"));
		assert_eq!(cross_rate("0.8", "1.1").as_deref(), Some("1.375"));
		assert_eq!(cross_rate("3", "2").as_deref(), Some("0.666666666667"));
		assert_eq!(cross_rate("1", "1500").as_deref(), Some("1500"));
		assert_eq!(
			cross_rate("1500", "1").as_deref(),
			Some("0.000666666666667")
		);
		assert_eq!(cross_rate("0.999999999999", "1").as_deref(), Some("1"));
		assert_eq!(cross_rate("0", "1"), None);
		assert_eq!(cross_rate("x", "1"), None);
	}

	#[test]
	fn convert_rounds_half_up_on_the_magnitude() {
		assert_eq!(convert(-1000, "0.8", "USD", "GBP").unwrap(), -800);
		assert_eq!(convert(5, "0.5", "USD", "GBP").unwrap(), 3);
		assert_eq!(convert(-5, "0.5", "USD", "GBP").unwrap(), -3);
		assert_eq!(convert(100, "150", "USD", "JPY").unwrap(), 150);
	}
}
