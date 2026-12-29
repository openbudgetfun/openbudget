//! The links a desktop runner is started with. Windows (through the
//! protocol registration) and Linux (through a `.desktop` handler) start the
//! app with the link as an argument; the runner queues it for the guest,
//! which decides what, if anything, it opens.
//!
//! Only this app's own scheme is queued here: an argument that is a web
//! address, a file or anything else is not a link to this app. Nothing is
//! logged, because a link can carry an invite token.

use leptoskit_plugin_deep_link::DeepLinks;

/// The app's own scheme, as `openbudget_kit_app::services::deep_link` reads it.
pub const SCHEME: &str = "openbudget";

/// A queue holding the `openbudget:` links among `args` (the program name
/// first, as `std::env::args` gives it). Arguments that are not one are
/// skipped.
#[must_use]
pub fn from_args(args: impl IntoIterator<Item = String>) -> DeepLinks {
	let mut links = DeepLinks::new([SCHEME.to_owned()]).expect("the app's scheme is valid");
	for arg in args.into_iter().skip(1) {
		let candidate = arg.trim();
		let ours = candidate
			.get(..SCHEME.len() + 1)
			.is_some_and(|prefix| prefix.eq_ignore_ascii_case("openbudget:"));
		if ours {
			// The queue checks the scheme again and refuses controls and
			// oversized links; a refused one is simply not queued.
			let _ = links.push_url(candidate);
		}
	}
	links
}

#[cfg(test)]
mod tests {
	use leptoskit_bridge::Bytes;
	use leptoskit_bridge::Plugin;
	use leptoskit_plugin_deep_link::Activation;
	use leptoskit_plugin_deep_link::EVENTS;
	use leptoskit_plugin_deep_link::decode_events;

	use super::*;

	fn args(list: &[&str]) -> Vec<String> {
		std::iter::once("OpenBudget.exe")
			.chain(list.iter().copied())
			.map(str::to_owned)
			.collect()
	}

	#[test]
	fn only_the_apps_own_links_are_queued() {
		let mut links = from_args(args(&[
			"--flag",
			"openbudget://join?invite=abc",
			"https://openbudget.fun/join?invite=web",
			concat!("https://app.openbudget", ".app/join?invite=web"),
			"C:\\Users\\me\\statement.csv",
			"javascript:alert(1)",
			"openbudget://connect?request=req\u{0}",
			"",
		]));
		let reply = links.invoke(EVENTS, Bytes::new()).unwrap();
		let (lost, events) = decode_events(&reply).unwrap();
		assert_eq!(lost, 0);
		assert_eq!(
			events,
			vec![Activation::Url("openbudget://join?invite=abc".into())]
		);
		// Draining empties the queue.
		let reply = links.invoke(EVENTS, Bytes::new()).unwrap();
		assert!(decode_events(&reply).unwrap().1.is_empty());
	}

	#[test]
	fn the_program_name_is_never_a_link_and_an_oversized_link_is_dropped() {
		let mut links = from_args(vec!["openbudget://join?invite=abc".to_owned()]);
		assert!(links.drain().1.is_empty());
		let long = format!("openbudget://join?invite={}", "a".repeat(9000));
		let mut links = from_args(args(&[&long]));
		assert!(links.drain().1.is_empty());
	}
}
