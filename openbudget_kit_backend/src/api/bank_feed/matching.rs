//! Which of the person's own entries is each bank transaction.
//!
//! An entry matches a bank transaction of the same amount on a close day.
//! A match is made only when nothing else could be it: joining the wrong two
//! would hide a real payment, so a doubt is left for the person.

use std::collections::HashMap;
use std::collections::HashSet;

use chrono::NaiveDate;

/// The most days between an entry and the bank's date for one payment.
pub(super) const CLOSE: i64 = 3;
/// Up to this many days apart they might be one payment, which only the
/// person can say.
pub(super) const POSSIBLE: i64 = 7;

/// One side of a comparison: a bank transaction, or an entry of the
/// person's.
#[derive(Clone, Debug)]
pub(super) struct Item<K> {
	pub key: K,
	pub date: NaiveDate,
	pub amount_minor: i64,
	/// What it is called, from [`words`].
	pub words: HashSet<String>,
	/// Entries that share this are the same to the person, so either will do.
	pub same: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found<K> {
	/// The entry it is.
	Entry(K),
	/// It might be one of the entries near it.
	Unsure,
	/// It is none of them.
	New,
}

/// The words of a name that can tell two payments apart: four letters or
/// more, or a shorter name whole.
pub(super) fn words(names: &[&str]) -> HashSet<String> {
	let mut words = HashSet::new();
	for name in names {
		let lower = name.to_lowercase();
		let mut parts: Vec<&str> = lower
			.split(|c: char| !c.is_alphanumeric())
			.filter(|part| !part.is_empty())
			.collect();
		if parts.iter().any(|part| part.chars().count() >= 4) {
			parts.retain(|part| part.chars().count() >= 4);
		}
		words.extend(parts.into_iter().map(str::to_owned));
	}
	words
}

fn apart<A, B>(a: &Item<A>, b: &Item<B>) -> i64 {
	(a.date - b.date).num_days().abs()
}

/// The one of `options` that `item` is, when only one can be: the only one
/// close to it, the only one on its day, or the only one that shares its
/// name. Options that are the same as each other are one.
fn only<A, B>(item: &Item<A>, options: &[usize], others: &[Item<B>]) -> Option<usize> {
	let single = |some: Vec<usize>| {
		let first = *some.first()?;
		some.iter()
			.all(|i| others[*i].same == others[first].same && others[*i].date == others[first].date)
			.then_some(first)
	};
	let close: Vec<usize> = options
		.iter()
		.copied()
		.filter(|i| apart(item, &others[*i]) <= CLOSE)
		.collect();
	let on_the_day: Vec<usize> = close
		.iter()
		.copied()
		.filter(|i| apart(item, &others[*i]) == 0)
		.collect();
	let named = |some: &[usize]| -> Vec<usize> {
		some.iter()
			.copied()
			.filter(|i| !item.words.is_disjoint(&others[*i].words))
			.collect()
	};
	single(close.clone())
		.or_else(|| single(on_the_day.clone()))
		.or_else(|| single(named(&on_the_day)))
		.or_else(|| {
			on_the_day
				.is_empty()
				.then(|| single(named(&close)))
				.flatten()
		})
}

/// What each of `bank` is among `entries`, in the order of `bank`.
pub(super) fn pair<A: Copy, B: Copy>(bank: &[Item<A>], entries: &[Item<B>]) -> Vec<Found<B>> {
	let mut found = vec![Found::New; bank.len()];
	let mut amounts: HashMap<i64, (Vec<usize>, Vec<usize>)> = HashMap::new();
	for (i, item) in bank.iter().enumerate() {
		amounts.entry(item.amount_minor).or_default().0.push(i);
	}
	for (i, entry) in entries.iter().enumerate() {
		if let Some(group) = amounts.get_mut(&entry.amount_minor) {
			group.1.push(i);
		}
	}
	let (mut paired, mut taken) = (vec![false; bank.len()], vec![false; entries.len()]);
	for (group, options) in amounts.into_values() {
		// A pair that is certain can settle its neighbours, so go round
		// again until nothing more is.
		loop {
			let mut settled = false;
			for &b in &group {
				if paired[b] {
					continue;
				}
				let free: Vec<usize> = options.iter().copied().filter(|e| !taken[*e]).collect();
				let Some(e) = only(&bank[b], &free, entries) else {
					continue;
				};
				// The entry must see it the same way. Where several bank
				// transactions want entries that are the same as each other
				// and there are enough of them, which gets which is no
				// matter.
				let rivals: Vec<usize> = group
					.iter()
					.copied()
					.filter(|other| !paired[*other])
					.collect();
				let alike = free
					.iter()
					.filter(|other| {
						entries[**other].same == entries[e].same
							&& entries[**other].date == entries[e].date
					})
					.count();
				let near = rivals
					.iter()
					.filter(|other| apart(&entries[e], &bank[**other]) <= CLOSE)
					.count();
				if only(&entries[e], &rivals, bank) == Some(b) || near <= alike {
					found[b] = Found::Entry(entries[e].key);
					(paired[b], taken[e], settled) = (true, true, true);
				}
			}
			if !settled {
				break;
			}
		}
		for b in group {
			let near = |e: &usize| !taken[*e] && apart(&bank[b], &entries[*e]) <= POSSIBLE;
			if !paired[b] && options.iter().any(near) {
				found[b] = Found::Unsure;
			}
		}
	}
	found
}

#[cfg(test)]
mod tests {
	use super::*;

	fn item(key: u32, day: u32, amount_minor: i64, name: &str) -> Item<u32> {
		Item {
			key,
			date: NaiveDate::from_ymd_opt(2026, 3, day).unwrap(),
			amount_minor,
			words: words(&[name]),
			same: name.to_owned(),
		}
	}

	#[test]
	fn one_entry_of_the_amount_on_a_close_day_is_it_whatever_it_is_called() {
		let entries = [item(1, 10, -500, "Lunch")];
		assert_eq!(
			pair(&[item(9, 12, -500, "PRET A MANGER")], &entries),
			[Found::Entry(1)]
		);
		assert_eq!(
			pair(&[item(9, 13, -500, "PRET A MANGER")], &entries),
			[Found::Entry(1)]
		);
		assert_eq!(
			pair(&[item(9, 12, -501, "PRET A MANGER")], &entries),
			[Found::New]
		);
		assert_eq!(
			pair(&[item(9, 12, 500, "PRET A MANGER")], &entries),
			[Found::New]
		);
	}

	#[test]
	fn an_entry_further_off_is_a_question_and_a_distant_one_is_not() {
		let entries = [item(1, 10, -500, "Lunch")];
		assert_eq!(
			pair(&[item(9, 14, -500, "Pret")], &entries),
			[Found::Unsure]
		);
		assert_eq!(
			pair(&[item(9, 17, -500, "Pret")], &entries),
			[Found::Unsure]
		);
		assert_eq!(pair(&[item(9, 18, -500, "Pret")], &entries), [Found::New]);
	}

	#[test]
	fn two_entries_that_could_be_it_are_settled_by_the_day_or_the_name_or_not_at_all() {
		let entries = [item(1, 9, -500, "Coffee"), item(2, 11, -500, "Bus ticket")];
		assert_eq!(
			pair(&[item(9, 10, -500, "Pret")], &entries),
			[Found::Unsure]
		);
		assert_eq!(
			pair(&[item(9, 11, -500, "Pret")], &entries),
			[Found::Entry(2)]
		);
		assert_eq!(
			pair(&[item(9, 10, -500, "KALDI COFFEE LDN")], &entries),
			[Found::Entry(1)]
		);
	}

	#[test]
	fn a_certain_pair_settles_its_neighbour() {
		// The 11th is the bank's 11th, so the 9th is what is left for the 10th.
		let entries = [item(1, 9, -500, "Coffee"), item(2, 11, -500, "Bus")];
		let bank = [item(8, 10, -500, "Pret"), item(9, 11, -500, "TfL")];
		assert_eq!(pair(&bank, &entries), [Found::Entry(1), Found::Entry(2)]);
	}

	#[test]
	fn one_entry_two_payments_could_be_is_a_question() {
		let entries = [item(1, 10, -300, "Coffee")];
		let bank = [item(8, 10, -300, "Pret"), item(9, 10, -300, "Kaldi")];
		assert_eq!(pair(&bank, &entries), [Found::Unsure, Found::Unsure]);
		// A name settles it, and then the other is new.
		let bank = [item(8, 10, -300, "Pret"), item(9, 10, -300, "Kaldi Coffee")];
		assert_eq!(pair(&bank, &entries), [Found::New, Found::Entry(1)]);
	}

	#[test]
	fn entries_that_are_the_same_pair_in_any_order_and_a_spare_payment_is_a_question() {
		let entries = [item(1, 10, -300, "Coffee"), item(2, 10, -300, "Coffee")];
		let bank = [item(8, 10, -300, "Pret"), item(9, 10, -300, "Kaldi")];
		assert_eq!(pair(&bank, &entries), [Found::Entry(1), Found::Entry(2)]);
		let bank = [
			item(7, 10, -300, "Nero"),
			item(8, 10, -300, "Pret"),
			item(9, 10, -300, "Kaldi"),
		];
		assert_eq!(
			pair(&bank, &entries),
			[Found::Unsure, Found::Unsure, Found::Unsure]
		);
	}

	#[test]
	fn different_entries_of_one_day_are_told_apart_only_by_name() {
		let entries = [item(1, 10, -300, "Coffee"), item(2, 10, -300, "Bus")];
		let bank = [item(8, 10, -300, "Pret"), item(9, 10, -300, "TfL")];
		assert_eq!(pair(&bank, &entries), [Found::Unsure, Found::Unsure]);
		let bank = [item(8, 10, -300, "Coffee House"), item(9, 10, -300, "TfL")];
		assert_eq!(pair(&bank, &entries), [Found::Entry(1), Found::Entry(2)]);
	}

	#[test]
	fn a_daily_fare_entered_on_some_days_leaves_the_rest_new() {
		let entries = [
			item(1, 9, -280, "Bus"),
			item(2, 10, -280, "Bus"),
			item(3, 11, -280, "Bus"),
		];
		let bank: Vec<_> = (7..=14).map(|day| item(day, day, -280, "TfL")).collect();
		let found = pair(&bank, &entries);
		assert_eq!(
			found[2..5],
			[Found::Entry(1), Found::Entry(2), Found::Entry(3)]
		);
		assert!(
			found[..2]
				.iter()
				.chain(&found[5..])
				.all(|f| *f == Found::New)
		);
	}

	#[test]
	fn short_names_are_kept_whole_and_long_ones_drop_their_small_words() {
		assert_eq!(words(&["BP"]), HashSet::from(["bp".to_owned()]));
		assert_eq!(
			words(&["The Co-op Food"]),
			HashSet::from(["food".to_owned()])
		);
	}
}
