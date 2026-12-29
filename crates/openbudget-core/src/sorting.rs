//! Which envelope a payment goes in, judged by where the person put the
//! payee's earlier ones.
//!
//! Filing changes someone's money records without asking, so the bar is high
//! and there is one way over it besides a rule: the person filed this payee on
//! [`DAYS`] different days, always in the same envelope, and never took one
//! back. One exception, however old, shows that a payee sells two kinds of
//! things, and from then on it is only ever a suggestion. So is anything that
//! rests on the bank's category or on another payee's name.

use chrono::NaiveDate;

/// On how many different days the person must have filed a payee before the
/// next payment is filed for them. Several payments on one day are one
/// decision, not several.
pub const DAYS: u32 = 3;

/// A payment is filed by itself only up to this many times the largest one the
/// person filed: the same shop at ten times the price is often another kind of
/// purchase, and a large mistake costs the most.
pub const STRETCH: i64 = 2;

/// How a payee's earlier payments were filed. Payments OpenBudget or a
/// connected app filed are left out: only the person's own choices count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past<E> {
	/// Whether there is a payee at all. Payments that share only a description
	/// are never filed by themselves.
	pub payee: bool,
	pub rule: Option<Rule<E>>,
	/// One entry for each envelope the person can still see.
	pub filed: Vec<Filed<E>>,
	/// Payments the person split, or whose envelope is hidden or gone.
	pub elsewhere: u32,
	/// Payments that were filed automatically and the person took out again.
	pub taken_back: u32,
	/// A payee with a similar name, and where its payments go.
	pub similar: Option<(String, E)>,
	/// The bank's category, and the envelope that fits it.
	pub bank: Option<(String, E)>,
}

impl<E> Default for Past<E> {
	fn default() -> Self {
		Self {
			payee: false,
			rule: None,
			filed: Vec::new(),
			elsewhere: 0,
			taken_back: 0,
			similar: None,
			bank: None,
		}
	}
}

/// The payee's own rule. One that is off says the person does not want this
/// payee filed for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule<E> {
	/// None when the envelope is hidden or gone: money must not go where the
	/// person cannot see it.
	pub envelope: Option<E>,
	pub enabled: bool,
}

/// What the person filed in one envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filed<E> {
	pub envelope: E,
	pub times: u32,
	/// On how many different days.
	pub days: u32,
	pub last: NaiveDate,
	/// The largest, as a positive amount in the budget's currency.
	pub largest_minor: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision<E> {
	/// Safe to file without asking, up to an amount.
	File {
		envelope: E,
		why: Why,
		/// The largest payment this covers, as a positive amount in the
		/// budget's currency.
		up_to_minor: i64,
	},
	/// Worth offering, for the person to decide.
	Suggest { envelope: E, why: Why },
	/// Nothing to go on.
	Unsure,
}

/// What a decision rests on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
	/// The payee's rule.
	Rule,
	/// The payee has a rule, turned off.
	RuleOff,
	/// The person put `times` of `of` earlier payments there.
	Filed { times: u32, of: u32 },
	/// A payee with a similar name goes there.
	Similar { payee: String },
	/// The bank's category fits it.
	Bank { category: String },
}

/// Where the next payment to a payee with this `past` goes.
#[must_use]
pub fn decide<E: Copy>(past: &Past<E>) -> Decision<E> {
	if let Some(Rule {
		envelope: Some(envelope),
		enabled: true,
	}) = past.rule
	{
		return Decision::File {
			envelope,
			why: Why::Rule,
			up_to_minor: i64::MAX,
		};
	}
	if let Some(most) = past.filed.iter().max_by_key(|f| (f.times, f.last)) {
		let envelope = most.envelope;
		let of = past.filed.iter().map(|f| f.times).sum::<u32>() + past.elsewhere;
		let why = Why::Filed {
			times: most.times,
			of,
		};
		let sure = past.payee
			&& past.rule.is_none()
			&& past.taken_back == 0
			&& most.times == of
			&& most.days >= DAYS;
		return if sure {
			Decision::File {
				envelope,
				why,
				up_to_minor: most.largest_minor.saturating_mul(STRETCH),
			}
		} else {
			Decision::Suggest { envelope, why }
		};
	}
	let suggested = past
		.rule
		.and_then(|rule| Some((rule.envelope?, Why::RuleOff)))
		.or_else(|| {
			let (payee, envelope) = past.similar.clone()?;
			Some((envelope, Why::Similar { payee }))
		})
		.or_else(|| {
			let (category, envelope) = past.bank.clone()?;
			Some((envelope, Why::Bank { category }))
		});
	match suggested {
		Some((envelope, why)) => Decision::Suggest { envelope, why },
		None => Decision::Unsure,
	}
}

/// Whether `times` of `of` is most of them: four in five, as a suggested rule
/// needs too.
#[must_use]
pub fn mostly(times: u32, of: u32) -> bool {
	u64::from(times) * 5 >= u64::from(of) * 4
}

/// Words that say nothing about who was paid.
const FILLER: [&str; 11] = [
	"the", "ltd", "limited", "plc", "llc", "inc", "gmbh", "co", "uk", "com", "www",
];

/// The words of a name that say who it is: no branch numbers, no company
/// suffixes, in lower case.
#[must_use]
pub fn stem(name: &str) -> Vec<String> {
	name.to_lowercase()
		.replace(['\'', '’'], "")
		.split(|c: char| !c.is_alphanumeric())
		.filter(|word| {
			!word.is_empty() && !word.chars().any(|c| c.is_ascii_digit()) && !FILLER.contains(word)
		})
		.map(str::to_owned)
		.collect()
}

/// Whether two [`stem`]s could be one payee: the same words, or one name that
/// starts with the whole of the other, such as "Tesco" and "Tesco Stores".
#[must_use]
pub fn alike(a: &[String], b: &[String]) -> bool {
	let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
	short.iter().map(|word| word.chars().count()).sum::<usize>() >= 3 && long.starts_with(short)
}

#[cfg(test)]
mod tests {
	use super::*;

	const FOOD: u8 = 1;
	const FUN: u8 = 2;

	fn filed(envelope: u8, times: u32, days: u32) -> Filed<u8> {
		Filed {
			envelope,
			times,
			days,
			last: NaiveDate::from_ymd_opt(2026, 3, times.min(28)).unwrap(),
			largest_minor: 4_000,
		}
	}

	fn past(filed: Vec<Filed<u8>>) -> Past<u8> {
		Past {
			payee: true,
			filed,
			..Past::default()
		}
	}

	#[test]
	fn three_days_in_one_envelope_files_the_next_up_to_twice_the_largest() {
		assert_eq!(
			decide(&past(vec![filed(FOOD, 3, 3)])),
			Decision::File {
				envelope: FOOD,
				why: Why::Filed { times: 3, of: 3 },
				up_to_minor: 8_000
			}
		);
	}

	#[test]
	fn too_few_days_is_only_a_suggestion() {
		for (times, days) in [(1, 1), (2, 2), (9, 1), (9, 2)] {
			assert_eq!(
				decide(&past(vec![filed(FOOD, times, days)])),
				Decision::Suggest {
					envelope: FOOD,
					why: Why::Filed { times, of: times }
				}
			);
		}
	}

	#[test]
	fn one_exception_in_a_hundred_is_only_a_suggestion() {
		let mixed = past(vec![filed(FUN, 1, 1), filed(FOOD, 99, 90)]);
		let split = Past {
			elsewhere: 1,
			..past(vec![filed(FOOD, 99, 90)])
		};
		for past in [mixed, split] {
			assert_eq!(
				decide(&past),
				Decision::Suggest {
					envelope: FOOD,
					why: Why::Filed { times: 99, of: 100 }
				}
			);
		}
	}

	#[test]
	fn an_even_split_suggests_the_latest() {
		let mut newer = filed(FUN, 3, 3);
		newer.last = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
		assert!(matches!(
			decide(&past(vec![newer, filed(FOOD, 3, 3)])),
			Decision::Suggest { envelope: FUN, .. }
		));
	}

	#[test]
	fn taking_one_back_or_turning_the_rule_off_stops_filing() {
		let sure = past(vec![filed(FOOD, 9, 9)]);
		let taken_back = Past {
			taken_back: 1,
			..sure.clone()
		};
		let off = Past {
			rule: Some(Rule {
				envelope: Some(FUN),
				enabled: false,
			}),
			..sure.clone()
		};
		let nameless = Past {
			payee: false,
			..sure
		};
		for past in [taken_back, off, nameless] {
			assert!(matches!(
				decide(&past),
				Decision::Suggest {
					envelope: FOOD,
					why: Why::Filed { times: 9, of: 9 }
				}
			));
		}
	}

	#[test]
	fn a_rule_that_is_on_always_wins() {
		let past = Past {
			rule: Some(Rule {
				envelope: Some(FUN),
				enabled: true,
			}),
			taken_back: 4,
			elsewhere: 2,
			..past(vec![filed(FOOD, 9, 9)])
		};
		assert_eq!(
			decide(&past),
			Decision::File {
				envelope: FUN,
				why: Why::Rule,
				up_to_minor: i64::MAX
			}
		);
	}

	#[test]
	fn a_rule_for_an_envelope_out_of_sight_files_nothing() {
		let hidden = |enabled| {
			Some(Rule {
				envelope: None,
				enabled,
			})
		};
		for enabled in [true, false] {
			let alone = Past {
				rule: hidden(enabled),
				..past(Vec::new())
			};
			assert_eq!(decide(&alone), Decision::Unsure);
			// What the person can see is still worth offering, never sure.
			let elsewhere = Past {
				rule: hidden(enabled),
				..past(vec![filed(FOOD, 5, 5)])
			};
			assert_eq!(
				decide(&elsewhere),
				Decision::Suggest {
					envelope: FOOD,
					why: Why::Filed { times: 5, of: 5 }
				}
			);
		}
	}

	#[test]
	fn a_similar_name_and_the_bank_only_ever_suggest() {
		let mut past = Past {
			similar: Some(("Tesco".into(), FOOD)),
			bank: Some(("entertainment".into(), FUN)),
			..past(Vec::new())
		};
		assert_eq!(
			decide(&past),
			Decision::Suggest {
				envelope: FOOD,
				why: Why::Similar {
					payee: "Tesco".into()
				}
			}
		);
		past.similar = None;
		assert_eq!(
			decide(&past),
			Decision::Suggest {
				envelope: FUN,
				why: Why::Bank {
					category: "entertainment".into()
				}
			}
		);
		past.bank = None;
		assert_eq!(decide(&past), Decision::Unsure);
	}

	#[test]
	fn names_are_alike_when_one_starts_with_the_other() {
		let alike = |a: &str, b: &str| alike(&stem(a), &stem(b));
		assert!(alike("TESCO STORES 3412", "Tesco"));
		assert!(alike("Sainsbury's", "SAINSBURYS LTD"));
		assert!(alike("eating_out", "Eating out"));
		assert!(!alike("Tesco", "Texaco"));
		assert!(!alike("John Lewis", "John Smith"));
		assert!(!alike("4412", "Tesco"));
		assert!(!alike("The Co", ""));
	}
}
