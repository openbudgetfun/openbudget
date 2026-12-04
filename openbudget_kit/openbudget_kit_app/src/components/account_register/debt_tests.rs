use super::*;

fn day(text: &str) -> NaiveDate {
	NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn account(id: &str, kind: &str, balance: i64, currency: &str) -> Account {
	Account {
		id: Some(id.into()),
		entity_id: "home".into(),
		name: id.into(),
		kind: kind.into(),
		currency_code: currency.into(),
		balance_source: "transactions".into(),
		balance_minor: balance,
		on_budget: false,
		closed_at: None,
	}
}

fn labels(facts: &[Fact]) -> Vec<(&str, &str, bool)> {
	facts
		.iter()
		.map(|fact| (fact.label.as_str(), fact.value.as_str(), fact.warn))
		.collect()
}

const TODAY: &str = "2026-12-04";

#[test]
fn every_product_has_one_place_in_the_picker_and_a_matching_kind() {
	let mut listed: Vec<_> = GROUPS
		.iter()
		.flat_map(|(_, products)| products.iter())
		.collect();
	assert_eq!(listed.len(), Product::ALL.len());
	listed.dedup();
	assert_eq!(listed.len(), Product::ALL.len());
	for product in Product::ALL {
		let kind = account_kind(product);
		let wire = serde_json::to_value(kind).unwrap();
		assert_eq!(
			debt_kind(wire.as_str().unwrap()),
			Some(product.kind()),
			"{product:?}"
		);
		assert!(!name(product).is_empty() && !detail(product).is_empty());
	}
	assert_eq!(debt_kind("investment"), None);
	assert!(on_budget(Product::StoreCard));
	assert!(!on_budget(Product::PersonalContractPurchase));
}

#[test]
fn a_pcp_draft_parses_to_minor_units_basis_points_and_milli_minor() {
	let draft = TermsDraft {
		lender: "  Black Horse ".into(),
		rate: "9.9%".into(),
		monthly: "289".into(),
		principal: "18,500.00".into(),
		deposit: "2000".into(),
		term: "48".into(),
		first_payment: "2025-01-15".into(),
		final_payment: "7450".into(),
		annual: "8,000".into(),
		excess: "0.08".into(),
		distance_now: "21000".into(),
		// A card's figures are not a PCP's and are dropped.
		credit_limit: "5000".into(),
		..TermsDraft::default()
	};
	let terms = draft
		.parse(Product::PersonalContractPurchase, "GBP")
		.unwrap();
	assert_eq!(terms.lender.as_deref(), Some("Black Horse"));
	assert_eq!(terms.rate_bps, Some(990));
	assert_eq!(terms.scheduled_payment_minor, Some(28_900));
	assert_eq!(terms.principal_minor, Some(1_850_000));
	assert_eq!(terms.term_months, Some(48));
	assert_eq!(
		terms.first_payment_on.as_deref(),
		Some("2025-01-15T00:00:00.000Z")
	);
	assert_eq!(terms.final_payment_minor, Some(745_000));
	assert_eq!(terms.annual_distance, Some(8000));
	assert_eq!(terms.excess_distance_milli_minor, Some(8000));
	assert_eq!(terms.distance_unit, Some(DistanceUnit::Miles));
	assert_eq!(terms.credit_limit_minor, None);

	// Written back out, it reads the same.
	let again = TermsDraft::from_terms(&terms, "GBP");
	assert_eq!(again.rate, "9.9");
	assert_eq!(again.excess, "0.08");
	assert_eq!(again.principal, "18500.00");
	assert_eq!(
		again.parse(Product::PersonalContractPurchase, "GBP"),
		Ok(terms)
	);
}

#[test]
fn a_draft_names_the_figure_it_cannot_read() {
	let card = |draft: TermsDraft| draft.parse(Product::StoreCard, "USD");
	assert!(
		card(TermsDraft {
			rate: "twenty".into(),
			..TermsDraft::default()
		})
		.unwrap_err()
		.contains("interest rate")
	);
	assert!(
		card(TermsDraft {
			payment_day: "32".into(),
			..TermsDraft::default()
		})
		.unwrap_err()
		.contains("payment day")
	);
	assert!(
		card(TermsDraft {
			deferred: true,
			..TermsDraft::default()
		})
		.unwrap_err()
		.contains("promotional rate")
	);
	assert!(
		card(TermsDraft {
			promo_ends: "next spring".into(),
			promo_rate: "0".into(),
			..TermsDraft::default()
		})
		.unwrap_err()
		.contains("YYYY-MM-DD")
	);
	assert_eq!(card(TermsDraft::default()), Ok(Terms::default()));
}

#[test]
fn dates_count_whole_months_and_clamp_payment_days() {
	assert_eq!(months_between(day("2026-12-04"), day("2027-03-04")), 3);
	assert_eq!(months_between(day("2026-12-04"), day("2027-03-03")), 2);
	assert_eq!(next_on_day(day("2026-12-04"), 4), Some(day("2026-12-04")));
	assert_eq!(next_on_day(day("2026-12-04"), 1), Some(day("2027-01-01")));
	assert_eq!(next_on_day(day("2027-01-31"), 31), Some(day("2027-01-31")));
	assert_eq!(next_on_day(day("2027-02-01"), 31), Some(day("2027-02-28")));
	assert_eq!(next_on_day(day("2027-02-01"), 0), None);
}

#[test]
fn a_pcp_shows_its_payments_final_payment_and_mileage_pace() {
	let terms = Terms {
		rate_bps: Some(990),
		scheduled_payment_minor: Some(28_900),
		term_months: Some(48),
		first_payment_on: Some("2025-01-15T00:00:00.000Z".into()),
		final_payment_minor: Some(745_000),
		payment_day: Some(15),
		distance_unit: Some(DistanceUnit::Miles),
		annual_distance: Some(8000),
		excess_distance_milli_minor: Some(8000),
		distance_now: Some(21_000),
		distance_now_on: Some("2026-12-15T00:00:00.000Z".into()),
		..Terms::default()
	};
	let schedule = schedule(&terms, day(TODAY)).unwrap();
	// Jan 2025 to Nov 2026 is 23 payments; December's is still to come.
	assert_eq!((schedule.made, schedule.left), (23, 25));
	assert_eq!(schedule.last, day("2028-12-15"));
	assert_eq!(schedule.final_on, Some(day("2029-01-15")));

	let golf = account("golf", "loan", -1_400_000, "GBP");
	let facts = facts(&golf, Product::PersonalContractPurchase, &terms, day(TODAY));
	let facts = labels(&facts);
	assert!(facts.contains(&("Interest rate", "9.9% APR", false)));
	assert!(facts.contains(&("Monthly payment", "£289.00, next on 15 Dec 2026", false)));
	assert!(facts.contains(&("Payments left", "25 of 48, the last on 15 Dec 2028", false)));
	assert!(facts.contains(&("Optional final payment", "£7,450.00 on 15 Jan 2029", false)));
	assert!(facts.contains(&("Mileage allowance", "8,000 miles a year", false)));
	// 21,000 miles in 24 months is 42,000 by month 48: 10,000 over 32,000,
	// at 8p a mile.
	assert!(facts.contains(&(
		"Mileage pace",
		"On course for 10,000 miles over, about £800.00",
		true
	)));
	assert!(
		facts
			.iter()
			.any(|(label, ..)| *label == "Interest still to pay")
	);
}

#[test]
fn a_store_card_with_deferred_interest_warns_before_the_promotion_ends() {
	let terms = Terms {
		rate_bps: Some(2999),
		promo_rate_bps: Some(0),
		promo_ends_on: Some("2027-06-04T00:00:00.000Z".into()),
		deferred_interest: true,
		credit_limit_minor: Some(150_000),
		minimum_percent_bps: Some(300),
		minimum_floor_minor: Some(2500),
		payment_day: Some(20),
		..Terms::default()
	};
	let card = account("store", "creditCard", -120_000, "USD");
	let facts = facts(&card, Product::StoreCard, &terms, day(TODAY));
	let facts = labels(&facts);
	assert!(facts.contains(&("Available to spend", "$300.00", false)));
	assert!(facts.contains(&("Credit used", "80%", false)));
	assert!(facts.contains(&("Promotion", "0% until 4 Jun 2027", false)));
	assert!(facts.contains(&(
		"Deferred interest",
		"Clear $1,200.00 by 4 Jun 2027 or interest is charged from the start of the promotion",
		true
	)));
	assert!(facts.contains(&("Minimum payment", "about $36.00, due 20 Dec 2026", false)));
	assert!(
		facts
			.iter()
			.any(|(label, _, warn)| *label == "Charged back at the minimums" && *warn)
	);
}

#[test]
fn everyday_accounts_show_their_rate_and_overdraft() {
	let savings = account("pot", "savings", 1_000_000, "EUR");
	let facts = facts(
		&savings,
		Product::Savings,
		&Terms {
			rate_bps: Some(325),
			..Terms::default()
		},
		day(TODAY),
	);
	assert_eq!(
		labels(&facts),
		[
			("Interest rate", "3.25% AER", false),
			("A year’s interest at this balance", "about €325.00", false),
		]
	);
	let current = account("bank", "checking", -60_000, "GBP");
	let facts = facts_for(&current, Product::Current, 50_000);
	assert!(labels(&facts).contains(&("Past the overdraft limit by", "£100.00", true)));

	fn facts_for(account: &Account, product: Product, limit: i64) -> Vec<Fact> {
		super::facts(
			account,
			product,
			&Terms {
				credit_limit_minor: Some(limit),
				..Terms::default()
			},
			day(TODAY),
		)
	}
}

#[test]
fn a_payment_below_the_interest_is_called_out() {
	let loan = account("loan", "loan", -1_000_000, "GBP");
	let facts = facts(
		&loan,
		Product::PersonalLoan,
		&Terms {
			rate_bps: Some(2400),
			scheduled_payment_minor: Some(15_000),
			..Terms::default()
		},
		day(TODAY),
	);
	assert!(labels(&facts).contains(&(
		"Monthly payment",
		"Does not cover the interest, so the balance grows",
		true
	)));
}

#[test]
fn the_planner_groups_debts_by_currency_and_says_what_it_assumed() {
	let mut terms = HashMap::new();
	terms.insert(
		"card".to_owned(),
		AccountTerms {
			id: None,
			account_id: "card".into(),
			product: Product::CreditCard,
			terms: Terms {
				rate_bps: Some(2490),
				minimum_percent_bps: Some(100),
				minimum_plus_interest: true,
				minimum_floor_minor: Some(2500),
				..Terms::default()
			},
		},
	);
	let mut closed = account("old", "loan", -500, "GBP");
	closed.closed_at = Some("2026-01-01".into());
	let accounts = [
		account("card", "creditCard", -250_000, "GBP"),
		account("loan", "loan", -900_000, "GBP"),
		account("bank", "checking", -5_000, "GBP"),
		account("paid", "creditCard", 0, "GBP"),
		account("dollar", "creditCard", -10_000, "USD"),
		closed,
	];
	let groups = groups(&accounts, &terms, day(TODAY));
	assert_eq!(
		groups
			.iter()
			.map(|group| (group.currency.as_str(), group.debts.len()))
			.collect::<Vec<_>>(),
		[("GBP", 2), ("USD", 1)]
	);
	let gbp = &groups[0];
	assert_eq!(
		gbp.missing,
		[
			("loan".to_owned(), Missing::Rate),
			("loan".to_owned(), Missing::Repayment),
		]
	);
	// 1% of £2,500 plus a month's interest at 24.9%: £25 + £51.88.
	assert_eq!(gbp.required(), 7688);
	let [minimums, avalanche, snowball] = debt::plan::compare(&gbp.debts, 50_000);
	assert_eq!(strategy_name(&minimums.strategy), "Only the minimums");
	assert!(avalanche.interest_minor <= snowball.interest_minor);
}
