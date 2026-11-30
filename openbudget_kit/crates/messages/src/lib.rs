//! Typed English messages generated from the Flutter application's canonical ARB.

// Message signatures follow the ARB, including messages with many placeholders.
#[allow(clippy::too_many_arguments)]
mod generated {
	include!(concat!(env!("OUT_DIR"), "/l10n.rs"));
}

pub use generated::*;

/// Formats a transaction date with Flutter intl's English `yMMMd` pattern.
///
/// The generated `Messages::transaction_date_full_label` takes an already
/// formatted string because LeptosKit does not yet support ARB DateTime fields.
pub fn transaction_date_full_label(messages: &dyn Messages, date: chrono::NaiveDate) -> String {
	use chrono::Datelike;
	const MONTHS: [&str; 12] = [
		"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
	];
	let formatted = format!(
		"{} {}, {}",
		MONTHS[date.month0() as usize],
		date.day(),
		date.year().unsigned_abs()
	);
	messages.transaction_date_full_label(&formatted)
}

#[cfg(test)]
mod tests {
	use leptoskit_l10n::Translations;

	use super::*;

	#[test]
	fn english_messages_match_flutter_forms() {
		let en = AppTranslations::messages(&leptoskit_l10n::__private::locale("en"));
		assert_eq!(en.account_add_button(), "Add Account");
		assert_eq!(
			en.budget_delete_confirm("Holiday"),
			"Delete \"Holiday\"? This will permanently remove the budget and all its data."
		);
		assert_eq!(en.reconcile_success(0), "No transactions to reconcile");
		assert_eq!(en.reconcile_success(1), "1 transaction reconciled");
		assert_eq!(en.reconcile_success(2), "2 transactions reconciled");
		assert_eq!(en.reconcile_success(-1), "-1 transactions reconciled");
		assert_eq!(
			en.tax_registration_threshold_period("annualTurnover"),
			"a year in turnover"
		);
		assert_eq!(
			en.tax_registration_threshold_period("unknown"),
			"in turnover"
		);
		assert_eq!(
			transaction_date_full_label(en, chrono::NaiveDate::from_ymd_opt(2024, 2, 29).unwrap()),
			"Feb 29, 2024"
		);
		assert_eq!(
			transaction_date_full_label(en, chrono::NaiveDate::from_ymd_opt(-42, 12, 1).unwrap()),
			"Dec 1, 42"
		);
	}
}
