use openbudget_money::Problem;
use openbudget_money::Sign;
use openbudget_money::evaluate_input;
use openbudget_money::format_minor_units;
use openbudget_money::is_calculation;
use openbudget_money::parse_money_input;

fn pounds(text: &str) -> Result<i64, Problem> {
	evaluate_input(text, 2, Sign::Unsigned, 0)
}

fn signed(text: &str) -> Result<i64, Problem> {
	evaluate_input(text, 2, Sign::Signed, 0)
}

#[test]
fn multiplying_and_dividing_go_before_adding_and_taking_away() {
	for (text, expected) in [
		("1+2*3", 700),
		("10-4/2", 800),
		("2*3+4*5", 2600),
		("100-20-30", 5000),
		("100/4/5", 500),
		("8/2*4", 1600),
		("1+2-3+4", 400),
		("100 - 10 * 2 / 4", 9500),
	] {
		assert_eq!(pounds(text), Ok(expected), "{text}");
	}
}

#[test]
fn every_step_is_exact_and_rounds_once_at_the_end() {
	for (text, expected) in [
		("10/3", 333),
		("100*1.175", 11750),
		("0.1+0.2", 30),
		("1/3*3", 100),
		("1/3+1/3+1/3", 100),
		("2/3", 67),
		("1/3", 33),
		("0.005+0", 1),
		("0.0049+0", 0),
		("0.125*1", 13),
		("0.135*1", 14),
		("1.115*1", 112),
		("1.005*1", 101),
		("1000*1.0000001", 100000),
	] {
		assert_eq!(pounds(text), Ok(expected), "{text}");
	}
	for (text, expected) in [
		("-10/3", -333),
		("-2/3", -67),
		("-0.005+0", -1),
		("-0.0049+0", 0),
		("-0.125*1", -13),
		("0-1.115", -112),
	] {
		assert_eq!(signed(text), Ok(expected), "{text}");
	}
}

#[test]
fn currencies_without_minor_units_or_with_three_round_to_their_own_digits() {
	let yen = |text| evaluate_input(text, 0, Sign::Signed, 0);
	assert_eq!(yen("10/3"), Ok(3));
	assert_eq!(yen("1000*1.08"), Ok(1080));
	assert_eq!(yen("5/2"), Ok(3));
	assert_eq!(yen("-5/2"), Ok(-3));
	assert_eq!(yen("7/2-0.5"), Ok(3));
	assert_eq!(yen("2.5"), Err(Problem::TooPrecise));
	assert_eq!(evaluate_input("+500", 0, Sign::Unsigned, 1000), Ok(1500));

	let dinar = |text| evaluate_input(text, 3, Sign::Unsigned, 0);
	assert_eq!(dinar("10/3"), Ok(3333));
	assert_eq!(dinar("1.2345+0"), Ok(1235));
	assert_eq!(dinar("1.2344+0"), Ok(1234));
	assert_eq!(dinar("1.234"), Ok(1234));
	assert_eq!(dinar("1.2345"), Err(Problem::TooPrecise));
	assert_eq!(evaluate_input("+0.5", 3, Sign::Unsigned, 1500), Ok(2000));
}

#[test]
fn steps_and_results_too_large_to_hold_are_refused() {
	for text in [
		"92233720368547758.07+0.01",
		"99999999999999999999999999999999999999999+1",
		"9223372036854775807*9223372036854775807*9223372036854775807",
		"170141183460469231731687303715884105727*10",
		"1/0.0000000000000000000000000000000000000001",
	] {
		assert_eq!(signed(text), Err(Problem::TooLarge), "{text}");
	}
	assert_eq!(signed("92233720368547758.06+0.01"), Ok(i64::MAX));
	assert_eq!(signed("-92233720368547758.07-0.01"), Ok(i64::MIN));
	assert_eq!(signed("999999999999999999999"), Err(Problem::TooLarge));
	assert_eq!(
		evaluate_input("+0.01", 2, Sign::Signed, i64::MAX),
		Err(Problem::TooLarge)
	);
}

#[test]
fn dividing_by_zero_is_refused() {
	for text in ["100/0", "100/0.00", "5÷0", "1+2/0*3", "0/0"] {
		assert_eq!(pounds(text), Err(Problem::DivideByZero), "{text}");
	}
	assert_eq!(evaluate_input("/0", 2, Sign::Unsigned, 500), Err(Problem::DivideByZero));
}

#[test]
fn a_sum_still_being_typed_is_unfinished() {
	for text in ["100+", "100 * ", "+", "1,000 −", "-"] {
		assert_eq!(pounds(text), Err(Problem::Unfinished), "{text}");
	}
	assert_eq!(signed("-"), Err(Problem::Unfinished));
	assert_eq!(signed("- "), Err(Problem::Unfinished));
	assert_eq!(signed("-5+"), Err(Problem::Unfinished));
	assert_eq!(pounds(""), Err(Problem::Empty));
	assert_eq!(pounds("   "), Err(Problem::Empty));
}

#[test]
fn only_figures_and_the_four_signs_make_a_sum() {
	for text in [
		"1++2", "1+-2", "1*/2", "(1+2)", "10%", "10%+1", "2^3", "sqrt4", "1e3+1", "12x", "1..2+1",
		"1.2.3+1", "1+.", "1+,", "£5+1", "1\t+2",
	] {
		assert_eq!(pounds(text), Err(Problem::Invalid), "{text}");
	}
}

#[test]
fn typographic_signs_spaces_and_thousands_commas_are_read() {
	for (text, expected) in [
		("100×2", 20000),
		("100÷4", 2500),
		("100−1", 9900),
		("1,000 + 250", 125000),
		("1 000 − 250", 75000),
		(" 2 × 3 ÷ 4 ", 150),
		("1,000.50*2", 200100),
		(".5+.5", 100),
		("5.+1", 600),
	] {
		assert_eq!(pounds(text), Ok(expected), "{text}");
	}
}

#[test]
fn a_leading_sign_works_from_the_held_figure() {
	let held = 100_000;
	let unsigned = |text| evaluate_input(text, 2, Sign::Unsigned, held);
	assert_eq!(unsigned("+100"), Ok(110_000));
	assert_eq!(unsigned("1000+100"), Ok(110_000));
	assert_eq!(unsigned("+ 100"), Ok(110_000));
	assert_eq!(unsigned("-100"), Ok(90_000));
	assert_eq!(unsigned("−100"), Ok(90_000));
	assert_eq!(unsigned("*2"), Ok(200_000));
	assert_eq!(unsigned("×2"), Ok(200_000));
	assert_eq!(unsigned("/4"), Ok(25_000));
	assert_eq!(unsigned("÷4"), Ok(25_000));
	assert_eq!(unsigned("+100*2"), Ok(120_000));
	assert_eq!(unsigned("-2000"), Err(Problem::BelowZero));
	assert_eq!(unsigned("100-200"), Err(Problem::BelowZero));

	// With nothing held, a leading plus is the figure itself.
	assert_eq!(pounds("+100"), Ok(10_000));
	assert_eq!(pounds("-100"), Err(Problem::BelowZero));

	let signed_held = |text| evaluate_input(text, 2, Sign::Signed, held);
	assert_eq!(signed_held("-100"), Ok(-10_000));
	assert_eq!(signed_held("−100"), Ok(-10_000));
	assert_eq!(signed_held("-100+50"), Ok(-5_000));
	assert_eq!(signed_held("+100"), Ok(110_000));
	assert_eq!(signed_held("100-200"), Ok(-10_000));
	assert_eq!(
		evaluate_input("+100", 2, Sign::Signed, -5_000),
		Ok(5_000)
	);

	// A Plan's assigned amount takes away with a leading minus, and may end
	// below zero.
	let relative = |text| evaluate_input(text, 2, Sign::Relative, 200);
	assert_eq!(relative("-3"), Ok(-100));
	assert_eq!(relative("+3"), Ok(500));
	assert_eq!(relative("3"), Ok(300));
	assert_eq!(relative("-3.5"), Ok(-150));
	assert_eq!(evaluate_input("-3", 2, Sign::Relative, 0), Ok(-300));
	assert_eq!(relative("-3"), relative("2-3"));
}

#[test]
fn only_text_with_a_joining_sign_is_a_calculation() {
	assert!(!is_calculation("1,200.50", Sign::Unsigned));
	assert!(!is_calculation("-12", Sign::Signed));
	assert!(!is_calculation("  ", Sign::Signed));
	assert!(is_calculation("-12", Sign::Unsigned));
	assert!(is_calculation("-12", Sign::Relative));
	assert!(is_calculation("−12", Sign::Signed));
	assert!(is_calculation("+12", Sign::Signed));
	assert!(is_calculation("1×2", Sign::Unsigned));
	assert!(is_calculation("-1-2", Sign::Signed));
}

/// Every plain amount the strict parser's own tests cover reads the same
/// through the evaluator, whatever figure the field held.
#[test]
fn plain_amounts_read_exactly_as_the_strict_parser_reads_them() {
	let accepted = [
		("12.34", 2),
		("1,200.05", 2),
		(" 42.5 ", 2),
		(".5", 2),
		("7.", 0),
		("1.234", 3),
		("0.00000042", 8),
		("1.2345", 4),
	];
	let refused = [
		"", ".", "twelve", "1.2.3", "12.345", "1e3", "1\t2", "--12.34", "-",
	];
	let extremes = [
		"92233720368547758.07",
		"92233720368547758.08",
		"-92233720368547758.08",
		"-92233720368547758.09",
		"999999999999999999999999999999",
		"-12.34",
		"1.5",
	];
	for held in [0, 1, -250, i64::MAX] {
		for sign in [Sign::Unsigned, Sign::Signed, Sign::Relative] {
			let negative = sign == Sign::Signed;
			let cases = accepted
				.iter()
				.copied()
				.chain(refused.iter().map(|text| (*text, 2)))
				.chain(extremes.iter().map(|text| (*text, 2)))
				.chain([("1.5", 0), ("-25.2", 0)]);
			for (text, decimals) in cases {
				if is_calculation(text, sign) {
					continue;
				}
				assert_eq!(
					evaluate_input(text, decimals, sign, held).ok(),
					parse_money_input(text, decimals, negative)
						.filter(|minor| sign != Sign::Unsigned || *minor >= 0),
					"{text} with {decimals} decimals, {sign:?}, holding {held}"
				);
			}
		}
	}
	for decimals in [0, 2, 3, 4, 8] {
		for minor in [i64::MIN, -1250, -1, 0, 1, 123456789, i64::MAX] {
			let text = format_minor_units(minor, decimals);
			assert_eq!(
				evaluate_input(&text, decimals, Sign::Signed, 7),
				Ok(minor),
				"{text}"
			);
		}
	}
}

#[test]
fn a_plain_figure_says_why_it_cannot_be_read() {
	assert_eq!(pounds("12.345"), Err(Problem::TooPrecise));
	assert_eq!(pounds("92233720368547758.08"), Err(Problem::TooLarge));
	assert_eq!(pounds("twelve"), Err(Problem::Invalid));
	assert_eq!(pounds("1.2.3"), Err(Problem::Invalid));
	assert_eq!(signed("-12.345"), Err(Problem::TooPrecise));
	assert_eq!(signed("--1"), Err(Problem::Invalid));
	assert_eq!(evaluate_input("2.5", 0, Sign::Unsigned, 0), Err(Problem::TooPrecise));
}
