use super::*;
use crate::plan::Repayment;

fn card(id: &str, owed: i64, rate_bps: u32) -> Debt {
	Debt {
		id: id.into(),
		owed_minor: owed,
		rate_bps,
		promo: None,
		// 1% plus interest, at least £25.
		repayment: Repayment::Minimum {
			percent_bps: 100,
			plus_interest: true,
			floor_minor: 2_500,
		},
		final_payment: None,
		accepts_extra: true,
	}
}

fn debts() -> Vec<Debt> {
	// £2,400 at 24% and £800 at 12%. Next month the lenders ask for
	// £24 + £48 = £72 and the £25 floor: £97.
	vec![card("big", 240_000, 2_400), card("small", 80_000, 1_200)]
}

fn month(assigned: i64, spent: i64) -> Month {
	Month {
		assigned_minor: assigned,
		spent_minor: spent,
	}
}

#[test]
fn an_even_month_keeps_the_plan() {
	let suggestion = suggest(&debts(), month(200_000, 200_000), Rule::halves(30_000));
	assert_eq!(suggestion.required_minor, 9_700);
	assert_eq!(suggestion.pay_minor, 30_000);
	assert_eq!(suggestion.why, Why::AsPlanned);
	assert_eq!(suggestion.change_minor(), 0);
}

#[test]
fn half_an_underspend_goes_to_debts() {
	// £151 left over: half, rounded down, is £75.50.
	let suggestion = suggest(&debts(), month(200_000, 184_900), Rule::halves(30_000));
	assert_eq!(suggestion.pay_minor, 37_550);
	assert_eq!(
		suggestion.why,
		Why::Underspent {
			by: 15_100,
			to_buffer: 0,
			added: 7_550,
		}
	);
}

#[test]
fn the_buffer_is_topped_up_before_debts_get_any_underspend() {
	let rule = Rule {
		buffer_minor: 40_000,
		buffer_target_minor: 50_000,
		..Rule::halves(30_000)
	};
	// £150 left: £100 fills the buffer, half of the other £50 is £25.
	let suggestion = suggest(&debts(), month(200_000, 185_000), rule);
	assert_eq!(
		suggestion.why,
		Why::Underspent {
			by: 15_000,
			to_buffer: 10_000,
			added: 2_500,
		}
	);
	assert_eq!(suggestion.pay_minor, 32_500);
	// A smaller underspend goes to the buffer alone.
	let suggestion = suggest(&debts(), month(200_000, 195_000), rule);
	assert_eq!(suggestion.pay_minor, 30_000);
	assert_eq!(
		suggestion.why,
		Why::Underspent {
			by: 5_000,
			to_buffer: 5_000,
			added: 0,
		}
	);
}

#[test]
fn an_overspend_takes_off_half_but_never_the_minimums() {
	// £100 over: half is £50.
	let suggestion = suggest(&debts(), month(200_000, 210_000), Rule::halves(30_000));
	assert_eq!(suggestion.pay_minor, 25_000);
	assert_eq!(
		suggestion.why,
		Why::Overspent {
			by: 10_000,
			taken: 5_000,
			held: 0,
		}
	);
	// £600 over would take £300 off a £300 plan; the £97 the lenders ask
	// for stays, so only £203 comes off.
	let suggestion = suggest(&debts(), month(200_000, 260_000), Rule::halves(30_000));
	assert_eq!(suggestion.pay_minor, 9_700);
	assert_eq!(
		suggestion.why,
		Why::Overspent {
			by: 60_000,
			taken: 20_300,
			held: 9_700,
		}
	);
}

#[test]
fn a_plan_below_the_minimums_is_raised_to_them() {
	let suggestion = suggest(&debts(), month(100, 100), Rule::halves(5_000));
	assert_eq!(suggestion.base_minor, 9_700);
	assert_eq!(suggestion.pay_minor, 9_700);
}

#[test]
fn never_more_than_is_owed() {
	let small = [card("small", 3_000, 1_200)];
	let suggestion = suggest(&small, month(500_000, 0), Rule::halves(2_500));
	assert_eq!(suggestion.pay_minor, 3_000);
}

#[test]
fn paying_more_this_month_shows_its_effect_on_each_strategy() {
	let debts = debts();
	let suggestion = suggest(&debts, month(200_000, 100_000), Rule::halves(30_000));
	assert_eq!(suggestion.pay_minor, 80_000);
	let shown = effects(&debts, &suggestion);
	assert_eq!(
		shown
			.iter()
			.map(|effect| effect.strategy.clone())
			.collect::<Vec<_>>(),
		[Strategy::Avalanche, Strategy::Snowball]
	);
	for effect in &shown {
		assert!(effect.interest_saved_minor() > 0, "{effect:?}");
		assert!(effect.months_after <= effect.months_before, "{effect:?}");
	}
	// The first month is the only one that changes.
	let unchanged = Suggestion {
		pay_minor: suggestion.base_minor,
		..suggestion
	};
	for effect in effects(&debts, &unchanged) {
		assert_eq!(effect.interest_saved_minor(), 0);
		assert_eq!(effect.months_after, effect.months_before);
	}
}
