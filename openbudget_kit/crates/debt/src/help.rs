//! Signs that debts may have become hard to manage, and where free,
//! independent debt advice is found.
//!
//! The app never picks a debt solution for anyone. In the UK, advice on how
//! a particular person should deal with their debts is regulated debt
//! counselling (RAO article 39E, FCA PERG 17), and Germany reserves it to
//! recognised debt advice centres (RDG §8). So when a sign shows, the app
//! says what it saw in the person's own figures and points to free advice
//! that covers every option, and recommends none of them.

/// What the app can see in a person's own figures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Situation {
	/// How much more the lenders require this month than the person has
	/// for debts.
	pub short_minor: i64,
	/// Debts whose payment does not cover the interest charged on them.
	pub below_interest: u32,
	/// Missed or late payment fees recorded in the last three months.
	pub missed_payments: u32,
	/// Months in a row spent over what was assigned, the last one included.
	pub months_overspent: u32,
}

/// One thing in the figures that free advice can help with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
	/// The lenders require more than the amount for debts.
	ShortOfMinimums,
	/// A payment does not cover the interest, so the balance grows.
	BelowInterest,
	/// Payments have been missed or made late.
	MissedPayments,
	/// Spending has gone over what was assigned two months or more in a row.
	KeepsOverspending,
}

impl Sign {
	/// What the app saw, in plain words.
	pub fn says(self) -> &'static str {
		match self {
			Self::ShortOfMinimums => "The lenders ask for more this month than you have for debts.",
			Self::BelowInterest => "A payment does not cover its interest, so that balance grows.",
			Self::MissedPayments => "A payment was missed or late in the last three months.",
			Self::KeepsOverspending => {
				"Spending has gone over what you assigned more than one month running."
			}
		}
	}
}

/// The signs in `situation`, most pressing first.
pub fn signs(situation: Situation) -> Vec<Sign> {
	let mut signs = Vec::new();
	if situation.missed_payments > 0 {
		signs.push(Sign::MissedPayments);
	}
	if situation.short_minor > 0 {
		signs.push(Sign::ShortOfMinimums);
	}
	if situation.below_interest > 0 {
		signs.push(Sign::BelowInterest);
	}
	if situation.months_overspent >= 2 {
		signs.push(Sign::KeepsOverspending);
	}
	signs
}

/// A free, independent source of debt advice. Only MoneyHelper's locator
/// address was fetched for this list (4 December 2026); the others are the
/// services' home pages, to check before release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adviser {
	pub name: &'static str,
	pub url: &'static str,
	pub offers: &'static str,
}

const GB: &[Adviser] = &[
	Adviser {
		name: "MoneyHelper",
		url: "https://www.moneyhelper.org.uk/en/money-troubles/dealing-with-debt/debt-advice-locator",
		offers: "The government-backed service. Finds free debt advice online, by phone or near you.",
	},
	Adviser {
		name: "StepChange",
		url: "https://www.stepchange.org",
		offers: "A debt charity with free advice on every option.",
	},
	Adviser {
		name: "National Debtline",
		url: "https://nationaldebtline.org",
		offers: "Free, independent debt advice by phone and online.",
	},
	Adviser {
		name: "Citizens Advice",
		url: "https://www.citizensadvice.org.uk",
		offers: "Free advice in person, by phone and online.",
	},
];

const IE: &[Adviser] = &[Adviser {
	name: "MABS",
	url: "https://www.mabs.ie",
	offers: "Ireland's free, confidential money advice and budgeting service.",
}];

const US: &[Adviser] = &[Adviser {
	name: "NFCC",
	url: "https://www.nfcc.org",
	offers: "Finds a non-profit credit counsellor accredited by the National Foundation for Credit Counseling.",
}];

const DE: &[Adviser] = &[Adviser {
	name: "Verbraucherzentrale",
	url: "https://www.verbraucherzentrale.de",
	offers: "Consumer advice centres, with or pointing to recognised free Schuldnerberatung.",
}];

const AU: &[Adviser] = &[Adviser {
	name: "National Debt Helpline",
	url: "https://ndh.org.au",
	offers: "Free, independent financial counselling.",
}];

/// Free debt advice for a budget in `country`, an ISO 3166 alpha-2 code.
/// Empty where none has been checked: the app then says to look for a
/// free, non-profit debt adviser.
pub fn free_advice(country: &str) -> &'static [Adviser] {
	match country.to_ascii_uppercase().as_str() {
		"GB" | "UK" => GB,
		"IE" => IE,
		"US" => US,
		"DE" => DE,
		"AU" => AU,
		_ => &[],
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn signs_come_most_pressing_first_and_one_overspend_is_not_a_sign() {
		assert!(signs(Situation::default()).is_empty());
		assert!(
			signs(Situation {
				months_overspent: 1,
				..Situation::default()
			})
			.is_empty()
		);
		assert_eq!(
			signs(Situation {
				short_minor: 1,
				below_interest: 1,
				missed_payments: 2,
				months_overspent: 3,
			}),
			[
				Sign::MissedPayments,
				Sign::ShortOfMinimums,
				Sign::BelowInterest,
				Sign::KeepsOverspending
			]
		);
	}

	#[test]
	fn advice_is_free_and_known_by_country() {
		assert_eq!(free_advice("gb")[0].name, "MoneyHelper");
		assert_eq!(free_advice("US")[0].name, "NFCC");
		assert!(free_advice("NG").is_empty());
		for country in ["GB", "IE", "US", "DE", "AU"] {
			for adviser in free_advice(country) {
				assert!(adviser.url.starts_with("https://"), "{}", adviser.name);
			}
		}
	}
}
