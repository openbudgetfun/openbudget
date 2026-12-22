//! Worked examples from the tax skills' `references/test-vectors.md`: figures
//! worked out by hand from the cited rates, not recorded from any engine.
//! Amounts here are whole currency units with two decimals, as the references
//! print them.

use openbudget_core::tax::model::TaxEntry;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_core::tax::pack::TaxInput;
use openbudget_core::tax::profile::TaxProfile;
use openbudget_core::tax::rules::pack_for;
use serde_json::Value;
use serde_json::json;

fn minor(amount: &str) -> i64 {
	openbudget_money::parse_money_input(amount, 2, true).unwrap_or_else(|| panic!("{amount}"))
}

/// Asserts the tax for `entries`, by liability name. Every tax the report
/// charges has to be listed, so an unexpected one fails too.
#[track_caller]
fn owes(
	country: &str,
	year: i32,
	profile: Value,
	entries: &[(&str, &str)],
	expected: &[(&str, &str)],
) {
	let jurisdiction = TaxJurisdiction::from_country_code(country).unwrap();
	let pack = pack_for(jurisdiction);
	let mut fields = json!({"jurisdiction": country});
	for (key, value) in profile.as_object().unwrap() {
		fields[key] = value.clone();
	}
	let year = pack.tax_year(year).unwrap();
	let input = TaxInput {
		profile: TaxProfile::from_json_for(jurisdiction, fields.as_object().unwrap()).unwrap(),
		entries: entries
			.iter()
			.map(|(code, amount)| TaxEntry::new(year.start, minor(amount), *code))
			.collect(),
		year,
		linked: Vec::new(),
	};
	let charged: Vec<_> = pack
		.report(&input)
		.unwrap()
		.liabilities
		.into_iter()
		.filter(|l| l.amount_minor != 0)
		.map(|l| (l.label, l.amount_minor))
		.collect();
	let expected: Vec<_> = expected
		.iter()
		.map(|(label, amount)| ((*label).to_owned(), minor(amount)))
		.collect();
	assert_eq!(charged, expected, "{country} {entries:?}");
}

const INCOME_TAX: &str = "Income Tax on non-savings income";
const DIVIDEND_TAX: &str = "Income Tax on dividend income";
const CLASS_4: &str = "Class 4 National Insurance";

/// TC1 to TC3, TC6, TC7, TC10 and TC11 of the UK personal tax skill. TC4 and
/// TC5 need the basic rate band widened by pension and Gift Aid payments,
/// which the report states it does not model.
#[test]
fn uk_personal_tax() {
	let person = || json!({"entityKind": "individual"});
	let work = "gb.ind.self_employment";
	owes(
		"GB",
		2025,
		person(),
		&[(work, "60000")],
		&[(INCOME_TAX, "11432.00"), (CLASS_4, "2456.60")],
	);
	for (year, dividends) in [(2025, "131.25"), (2026, "161.25")] {
		owes(
			"GB",
			year,
			person(),
			&[(work, "30000"), ("gb.ind.savings", "800"), ("gb.ind.dividends", "2000")],
			&[(INCOME_TAX, "3486.00"), (DIVIDEND_TAX, dividends), (CLASS_4, "1045.80")],
		);
	}
	// The personal allowance tapers away above 100,000.
	owes(
		"GB",
		2025,
		person(),
		&[(work, "110000")],
		&[(INCOME_TAX, "33432.00"), (CLASS_4, "3456.60")],
	);
	let scottish = || json!({"entityKind": "individual", "scottishTaxpayer": true});
	let scottish_tax = "Income Tax on non-savings income (Scottish rates)";
	owes(
		"GB",
		2026,
		scottish(),
		&[(work, "50000")],
		&[(scottish_tax, "8982.05"), (CLASS_4, "2245.80")],
	);
	owes(
		"GB",
		2025,
		scottish(),
		&[(work, "40000")],
		&[(scottish_tax, "5582.82"), (CLASS_4, "1645.80")],
	);
	for (year, dividends) in [(2025, "2763.74"), (2026, "2953.74")] {
		owes(
			"GB",
			year,
			person(),
			&[(work, "45000"), ("gb.ind.savings", "3000"), ("gb.ind.dividends", "10000")],
			&[
				(INCOME_TAX, "6486.00"),
				("Income Tax on savings income", "500.00"),
				(DIVIDEND_TAX, dividends),
				(CLASS_4, "1945.80"),
			],
		);
	}
	owes(
		"GB",
		2025,
		person(),
		&[
			("gb.ind.employment", "37570"),
			("gb.ind.capital_gains_proceeds", "30000"),
			("gb.ind.capital_gains_cost", "10000"),
		],
		&[(INCOME_TAX, "5000.00"), ("Capital Gains Tax", "3318.00")],
	);
	for (year, loan) in [(2025, "1487"), (2026, "1405")] {
		owes(
			"GB",
			year,
			json!({"entityKind": "individual", "studentLoanPlan": "plan2"}),
			&[(work, "45000")],
			&[
				(INCOME_TAX, "6486.00"),
				(CLASS_4, "1945.80"),
				("Student loan repayments (Plan 2)", loan),
			],
		);
	}
}

/// Rows 1 to 6 and 8 of the UK company tax skill.
#[test]
fn uk_corporation_tax() {
	for (profit, associates, tax) in [
		("30000", 0, "5700.00"),
		("50000", 0, "9500.00"),
		("100000", 0, "22750.00"),
		("150000", 0, "36000.00"),
		("250000", 0, "62500.00"),
		("300000", 0, "75000.00"),
		("60000", 1, "14025.00"),
	] {
		owes(
			"GB",
			2025,
			json!({"entityKind": "company", "associatedCompanies": associates}),
			&[("gb.co.turnover", profit)],
			&[("Corporation Tax", tax)],
		);
	}
}

/// Rows A and B and the corporation example of the US skill.
#[test]
fn us_federal_tax() {
	owes(
		"US",
		2025,
		json!({"entityKind": "individual", "filingStatus": "single"}),
		&[("us.ind.wages", "85000")],
		&[("Federal income tax", "10155.00")],
	);
	owes(
		"US",
		2025,
		json!({
			"entityKind": "individual",
			"filingStatus": "marriedFilingJointly",
			"dependents": [
				{"underSeventeen": true, "hasValidSsn": true},
				{"underSeventeen": true, "hasValidSsn": true},
			],
		}),
		&[("us.ind.wages", "150000")],
		&[
			("Federal income tax", "15898.00"),
			("Child tax credit and credit for other dependents", "-4400.00"),
		],
	);
	owes(
		"US",
		2025,
		json!({"entityKind": "company"}),
		&[("us.co.gross_receipts", "100000")],
		&[("Federal income tax (21%)", "21000.00")],
	);
}

/// The 2025 and 2026 tariff, solidarity surcharge and church tax tables of
/// the German skill. Wages carry the 1,230 and 36 euro standard allowances on
/// top of the taxable income the reference states.
#[test]
fn german_income_tax() {
	for (year, taxable, tax, surcharge, church) in [
		(2025, 12_096, "0", "0", "0"),
		(2025, 12_348, "35", "0", "3.15"),
		(2025, 17_443, "1015", "0", "91.35"),
		(2025, 30_000, "4303", "0", "387.27"),
		(2025, 50_000, "10691", "0", "962.19"),
		(2025, 68_480, "17849", "0", "1606.41"),
		(2025, 100_000, "31088", "1325.42", "2797.92"),
		(2025, 277_825, "105774", "5817.57", "9519.66"),
		(2025, 277_826, "105775", "5817.62", "9519.75"),
		(2025, 300_000, "115753", "6366.41", "10417.77"),
		(2026, 12_348, "0", "0", "0"),
		(2026, 12_349, "0", "0", "0"),
		(2026, 15_000, "435", "0", "39.15"),
		(2026, 17_799, "1034", "0", "93.06"),
		(2026, 17_800, "1035", "0", "93.15"),
		(2026, 30_000, "4217", "0", "379.53"),
		(2026, 50_000, "10548", "0", "949.32"),
		(2026, 69_878, "18213", "0", "1639.17"),
		(2026, 69_879, "18213", "0", "1639.17"),
		(2026, 100_000, "30864", "1251.16", "2777.76"),
		(2026, 277_825, "105550", "5805.25", "9499.50"),
		(2026, 277_826, "105551", "5805.30", "9499.59"),
		(2026, 300_000, "115529", "6354.09", "10397.61"),
	] {
		let wages = (taxable + 1230 + 36).to_string();
		let expected: Vec<_> = [
			("Einkommensteuer", tax),
			("Solidaritätszuschlag", surcharge),
			("Kirchensteuer", church),
		]
		.into_iter()
		.filter(|(_, amount)| *amount != "0")
		.collect();
		owes(
			"DE",
			year,
			json!({"entityKind": "individual", "churchTax": true, "churchTaxState": "berlin"}),
			&[("de.ind.arbeitslohn", &wages)],
			&expected,
		);
	}
	for (year, taxable, tax, surcharge) in [
		(2026, 24_696, "0", "0"),
		(2026, 30_000, "870", "0"),
		(2026, 60_000, "8434", "0"),
		(2026, 100_000, "21096", "0"),
		(2026, 200_000, "61728", "2502.33"),
		(2025, 100_000, "21382", "0"),
		(2025, 600_000, "231506", "12732.83"),
	] {
		let wages = (taxable + 1230 + 72).to_string();
		let expected: Vec<_> = [("Einkommensteuer", tax), ("Solidaritätszuschlag", surcharge)]
			.into_iter()
			.filter(|(_, amount)| *amount != "0")
			.collect();
		owes(
			"DE",
			year,
			json!({"entityKind": "individual", "jointAssessment": true}),
			&[("de.ind.arbeitslohn", &wages)],
			&expected,
		);
	}
}

/// T1 to T8, the employee example and the old-regime comparison of the
/// Nigerian skill.
#[test]
fn nigerian_tax() {
	let tax = "Personal income tax";
	let person = || json!({"entityKind": "individual"});
	for (income, amount) in [
		("800000", "0"),
		("800000.01", "0"),
		("1000000", "30000"),
		("3000000", "330000"),
		("5100000", "708000"),
		("5500000", "780000"),
		("12000000", "1950000"),
		("25000000", "4680000"),
		("50000000", "10430000"),
		("60000000", "12930000"),
	] {
		let expected = [(tax, amount)];
		owes(
			"NG",
			2026,
			person(),
			&[("ng.ind.employment.salary", income)],
			if amount == "0" { &[] } else { &expected },
		);
	}
	// Pension, NHF and the rent relief of a fifth of the rent, capped at 500,000.
	owes(
		"NG",
		2026,
		json!({"entityKind": "individual", "annualRentMinor": 200_000_000}),
		&[
			("ng.ind.employment.salary", "6000000"),
			("ng.ind.relief.pension", "400000"),
			("ng.ind.relief.nhf", "100000"),
		],
		&[(tax, "708000")],
	);
	owes(
		"NG",
		2025,
		person(),
		&[
			("ng.ind.employment.salary", "6000000"),
			("ng.ind.relief.pension", "400000"),
			("ng.ind.relief.nhf", "100000"),
		],
		&[(tax, "776000")],
	);
}
