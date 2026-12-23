//! The money word in the welcome headline: "Give your GBP a job." A cursor
//! deletes the code and types the next, picked at random but weighted toward
//! the visitor's own currency and the currency this instance of the app is
//! run in, then settles on the visitor's own and the cursor goes.

use leptoskit::native::animation::{Keyframe, Keyframes};
use leptoskit::prelude::*;

/// The currency this instance of the app counts in, set when the app is
/// built. Server and first render show it, so hydration sees what the
/// server sent.
pub(crate) const INSTANCE_CURRENCY: &str = match option_env!("OPENBUDGET_INSTANCE_CURRENCY") {
	Some(code) => code,
	None => "GBP",
};

#[cfg(any(test, all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
/// Codes shown alongside the visitor's and the instance's, with how often
/// each is drawn. The visitor's and the instance's own weigh most.
const OTHERS: [(&str, u32); 9] = [
	("USD", 3),
	("EUR", 3),
	("BTC", 2),
	("ETH", 2),
	("SOL", 2),
	("NGN", 1),
	("JPY", 1),
	("USDC", 1),
	("GBP", 1),
];
#[cfg(any(test, all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
const VISITOR_WEIGHT: u32 = 6;
#[cfg(any(test, all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
const INSTANCE_WEIGHT: u32 = 4;

/// How many codes are shown before the word settles on the visitor's own,
/// so the headline does not move for long.
#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
const CHANGES: u32 = 7;
/// How long each code stays, and the pace of typing and deleting, in
/// milliseconds.
#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
const HOLD_MS: u64 = 1_700;
#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
const TYPE_MS: u64 = 110;
#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
const DELETE_MS: u64 = 55;

#[cfg(any(test, all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
/// The codes to draw from and their weights, without repeats: the visitor's
/// own first.
pub(crate) fn deck(visitor: &str, instance: &str) -> Vec<(&'static str, u32)> {
	let mut deck: Vec<(&'static str, u32)> = Vec::new();
	let mut add = |code: &'static str, weight: u32| match deck.iter_mut().find(|(c, _)| *c == code) {
		Some((_, w)) => *w += weight,
		None => deck.push((code, weight)),
	};
	if let Some(code) = known(visitor) {
		add(code, VISITOR_WEIGHT);
	}
	if let Some(code) = known(instance) {
		add(code, INSTANCE_WEIGHT);
	}
	for (code, weight) in OTHERS {
		add(code, weight);
	}
	deck
}

#[cfg(any(test, all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
/// The `'static` spelling of a code the deck can hold.
fn known(code: &str) -> Option<&'static str> {
	let upper = code.to_ascii_uppercase();
	let codes = [
		"GBP", "USD", "EUR", "NGN", "JPY", "CAD", "AUD", "NZD", "CHF", "SEK", "NOK", "DKK", "PLN",
		"CNY", "HKD", "SGD", "KRW", "INR", "AED", "ZAR", "KES", "GHS", "BRL", "MXN", "BTC", "ETH",
		"SOL", "USDC",
	];
	codes.into_iter().find(|known| *known == upper)
}

#[cfg(any(test, all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
/// A weighted pick from `deck` for the roll `roll` (any number), never
/// `last` when anything else is left.
pub(crate) fn pick(deck: &[(&'static str, u32)], last: &str, roll: u32) -> &'static str {
	let open: Vec<_> = deck.iter().filter(|(code, _)| *code != last).collect();
	let total: u32 = open.iter().map(|(_, weight)| weight).sum();
	if total == 0 {
		return deck.first().map_or("GBP", |(code, _)| code);
	}
	let mut at = roll % total;
	for (code, weight) in open {
		if at < *weight {
			return code;
		}
		at -= weight;
	}
	"GBP"
}

/// The next number of a small xorshift generator; enough to vary a word.
#[cfg(any(test, all(target_arch = "wasm32", any(feature = "web", feature = "native"))))]
fn next(state: &mut u32) -> u32 {
	let mut x = (*state).max(1);
	x ^= x << 13;
	x ^= x >> 17;
	x ^= x << 5;
	*state = x;
	x
}

/// The code, bold in the grape pen, and the blinking cursor that types it.
/// `class` sizes the words like the rest of the headline.
pub(crate) fn welcome_word(class: &str) -> Element {
	// What is typed so far, and whether the cursor still shows.
	let shown = remember(|| (INSTANCE_CURRENCY.to_owned(), true));
	#[cfg(all(target_arch = "wasm32", any(feature = "web", feature = "native")))]
	remember(move || {
		crate::services::tasks::spawn(async move {
			let visitor = known(visitor_currency()).unwrap_or(INSTANCE_CURRENCY);
			if reduce_motion() {
				let _ = shown.try_set((visitor.to_owned(), false));
				return;
			}
			let deck = deck(visitor, INSTANCE_CURRENCY);
			let mut seed = seed();
			let mut word: &str = INSTANCE_CURRENCY;
			for change in 1..=CHANGES {
				if !wait(HOLD_MS).await {
					return;
				}
				let code = if change == CHANGES { visitor } else { pick(&deck, word, next(&mut seed)) };
				if code == word {
					continue;
				}
				for length in (0..word.len()).rev() {
					if !wait(DELETE_MS).await || shown.try_set((word[..length].to_owned(), true)).is_some() {
						return;
					}
				}
				wait(TYPE_MS * 2).await;
				for length in 1..=code.len() {
					if !wait(TYPE_MS).await || shown.try_set((code[..length].to_owned(), true)).is_some() {
						return;
					}
				}
				word = code;
			}
			wait(HOLD_MS).await;
			let _ = shown.try_set((word.to_owned(), false));
		});
	});
	let (typed, cursor) = shown.get();
	View()
		.class("flex-row items-stretch")
		.aria_hidden(true)
		.test_id("welcome-word")
		.child(Text(typed).class(class).class("font-bold"))
		.children(cursor.then(|| {
			View()
				.class("my-2 ml-1 w-[3px] rounded-sm md:my-2.5 lg:my-3 lg:w-1 xl:my-4 xl:w-[5px]")
				.class(leptoskit_skribble::ink::tone_class("bg", crate::theme::GRAPE.pen))
				.keyframes(blink())
				.test_id("welcome-cursor")
		}))
}

/// On for most of a second, then briefly off, for as long as it shows.
fn blink() -> Keyframes {
	Keyframes::new(
		1_000.,
		[
			Keyframe::at(0.).opacity(1.),
			Keyframe::at(0.69).opacity(1.),
			Keyframe::at(0.7).opacity(0.),
			Keyframe::at(1.).opacity(0.),
		],
	)
	.forever()
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
fn visitor_currency() -> &'static str {
	crate::components::envelope_demo::currency_for_region(
		crate::components::envelope_demo::host_region().as_deref(),
	)
}

/// Native hosts expose no locale to the app yet, so they count in the
/// instance's currency.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
fn visitor_currency() -> &'static str {
	INSTANCE_CURRENCY
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
fn reduce_motion() -> bool {
	web_sys::window()
		.and_then(|window| window.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
		.is_some_and(|query| query.matches())
}

#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
fn reduce_motion() -> bool {
	false
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
fn seed() -> u32 {
	(js_sys::Math::random() * f64::from(u32::MAX)) as u32
}

#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
fn seed() -> u32 {
	use std::hash::{BuildHasher, RandomState};
	RandomState::new().hash_one(0_u8) as u32
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
async fn wait(milliseconds: u64) -> bool {
	let Some(window) = web_sys::window() else {
		return false;
	};
	let timer = js_sys::Promise::new(&mut |resolve, reject| {
		if let Err(error) = window
			.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, milliseconds as i32)
		{
			let _ = reject.call1(&wasm_bindgen::JsValue::NULL, &error);
		}
	});
	wasm_bindgen_futures::JsFuture::from(timer).await.is_ok()
}

#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
async fn wait(milliseconds: u64) -> bool {
	leptoskit::query::try_sleep(std::time::Duration::from_millis(milliseconds))
		.await
		.is_ok()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_visitor_and_the_instance_weigh_most() {
		let deck = deck("NGN", "GBP");
		assert_eq!(deck[0], ("NGN", 7));
		assert_eq!(deck[1], ("GBP", 5));
		assert!(deck.iter().all(|(_, weight)| *weight <= 7));
		let mut codes: Vec<_> = deck.iter().map(|(code, _)| *code).collect();
		codes.dedup();
		assert_eq!(codes.len(), deck.len());
	}

	#[test]
	fn an_unknown_visitor_currency_is_left_out() {
		let deck = deck("XYZ", "GBP");
		assert_eq!(deck[0], ("GBP", 5));
	}

	#[test]
	fn picks_never_repeat_and_follow_the_weights() {
		let deck = deck("USD", "GBP");
		let mut seed = 7;
		let mut last = "GBP";
		let mut counts = std::collections::HashMap::new();
		for _ in 0..4_000 {
			let code = pick(&deck, last, next(&mut seed));
			assert_ne!(code, last);
			*counts.entry(code).or_insert(0) += 1;
			last = code;
		}
		assert!(counts["USD"] > counts["BTC"]);
		assert!(counts["GBP"] > counts["JPY"]);
		assert!(counts.contains_key("SOL"));
	}
}
