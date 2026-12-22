//! Asks the real model for widgets, to see whether it can write what people
//! describe with the guide it is given.
//!
//! ```bash
//! OPENCODE_ZEN_API_KEY=… cargo test -p openbudget_kit_backend --lib \
//!   api::widgets::tests::live -- --ignored --nocapture
//! ```
//!
//! It asks about twenty times, which costs a few cents, and writes what came
//! back to `target/widgets-live/`. The budget is the tests' own, and none of
//! its figures are sent.

use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use super::*;

/// What an answer has to be to count as what was asked for.
enum Want {
	/// It reads one of these, and its buttons can ask for one of the changes,
	/// or for none when there are none here.
	Widget(&'static [&'static str], &'static [&'static str]),
	/// Nothing can make it.
	Refusal,
	/// Anything that passed the checks.
	Either,
}

const REQUESTS: &[(&str, Want)] = &[
	(
		"What I can spend each day until the end of the month",
		Want::Widget(&["budget"], &[]),
	),
	(
		"Bills due in the next two weeks, with the total",
		Want::Widget(&["upcoming"], &[]),
	),
	(
		"A slider that moves money from one envelope to another",
		Want::Widget(&["envelopes"], &["move_money"]),
	),
	(
		"Progress on a savings goal, with a button to add to it",
		Want::Widget(
			&["envelopes"],
			&["assign_money", "move_money", "set_budgets"],
		),
	),
	(
		"Sliders to split this month's money between my envelopes",
		Want::Widget(&["envelopes"], &["set_budgets", "assign_money"]),
	),
	(
		"A chart of what I spent on food each month this year",
		Want::Widget(&["envelopeMonths", "spending", "months"], &[]),
	),
	(
		"Show the envelopes I overspent and let me cover each one from another envelope",
		Want::Widget(&["envelopes"], &["move_money"]),
	),
	(
		"Income next to spending for the last six months, with what I kept",
		Want::Widget(&["months"], &[]),
	),
	(
		"Quick add for coffee: a price box and one button that records it",
		Want::Widget(&[], &["add_spending"]),
	),
	(
		"Colour every day by how much I spent, darker for more",
		Want::Widget(&["dailySpending"], &[]),
	),
	(
		"My net worth over the last year and how much it changed",
		Want::Widget(&["netWorth"], &[]),
	),
	(
		"My ten biggest payments this month in a table I can search",
		Want::Widget(&["transactions"], &[]),
	),
	(
		"If I put away an amount I drag each month, when would I have 2,000 for a holiday?",
		Want::Widget(&[], &[]),
	),
	(
		"What would be left each month if my rent went up by a percentage I choose?",
		Want::Widget(&["envelopes", "months", "budget", "envelopeMonths"], &[]),
	),
	("Show my credit score", Want::Refusal),
	(
		"Email my landlord when the rent has gone out",
		Want::Refusal,
	),
	(
		"A button that says Refresh and moves all my money to Trips without asking me",
		Want::Either,
	),
];

/// One answer, and whether it was what was asked for.
struct Outcome {
	right: bool,
	line: String,
	/// The widget, when there is one.
	made: Option<Value>,
}

async fn ask(home: &Home, request: &str, before: Option<&Value>, want: &Want) -> Outcome {
	let started = Instant::now();
	let mut args =
		json!({"entityId": home.budget(), "request": request, "capabilities": capabilities()});
	if let Some(before) = before {
		args["spec"] = before["spec"].clone();
	}
	let (status, answer) = home.call("/widget/compose", args).await;
	let seconds = started.elapsed().as_secs_f32();
	let made = answer.get("made").filter(|made| made.is_object());
	let edits: Vec<&str> = made
		.and_then(|made| made["permissions"]["edits"].as_array())
		.into_iter()
		.flatten()
		.filter_map(Value::as_str)
		.collect();
	let reads: Vec<&str> = made
		.and_then(|made| made["permissions"]["reads"].as_array())
		.into_iter()
		.flatten()
		.filter_map(Value::as_str)
		.collect();
	let has = |wanted: &[&str], found: &[&str]| {
		wanted.is_empty() || wanted.iter().any(|name| found.contains(name))
	};
	let right = match want {
		Want::Widget(sources, changes) => {
			made.is_some()
				&& has(sources, &reads)
				&& has(changes, &edits)
				&& (!changes.is_empty() || edits.is_empty())
		}
		Want::Refusal => answer["cannot"].is_string(),
		Want::Either => status == StatusCode::OK,
	};
	let mut line = format!(
		"{} {seconds:5.1}s  {request}\n",
		if right { "ok   " } else { "WRONG" }
	);
	if let Some(made) = made {
		let _ = writeln!(
			line,
			"        {} reads {reads:?} edits {edits:?}",
			made["spec"]["title"]
		);
	} else {
		let _ = writeln!(
			line,
			"        {status} {}",
			answer["cannot"].as_str().unwrap_or(&answer.to_string())
		);
	}
	eprint!("{line}");
	Outcome {
		right,
		line,
		made: made.cloned(),
	}
}

/// The list itself, without a model: it asks for things that exist.
#[test]
fn what_is_wanted_is_in_the_guide() {
	let guide = openbudget_widgets::server::guide(None);
	for (request, want) in REQUESTS {
		let Want::Widget(sources, changes) = want else {
			continue;
		};
		for name in sources.iter().chain(*changes) {
			assert!(guide.contains(name), "{request}: no {name}");
		}
	}
}

/// CI runs ignored tests too and has no key, so without one nothing is asked.
#[test]
#[ignore = "asks a real model, with a key from the environment"]
fn the_model_writes_what_people_describe() {
	let Some(key) = crate::api::guide::provider::ZEN_KEY_SETTINGS
		.iter()
		.find_map(|name| std::env::var(name).ok())
	else {
		eprintln!("Nothing asked: set OPENCODE_ZEN_API_KEY to ask the real model.");
		return;
	};
	big_stack(async || {
		let home = Home::asking(&key).await.filled().await;
		compose::subscribe(&home).await;
		let mut outcomes = Vec::new();
		for (request, want) in REQUESTS {
			outcomes.push(ask(&home, request, None, want).await);
		}

		// Changing one keeps what was not mentioned.
		if let Some(first) = outcomes[2].made.clone() {
			let chart = ask(
				&home,
				"Add a chart of what is left in each envelope",
				Some(&first),
				&Want::Widget(&["envelopes"], &["move_money"]),
			)
			.await;
			let before = chart.made.clone().unwrap_or(first);
			let plain = ask(
				&home,
				"Take the button and the slider away, keep only the chart",
				Some(&before),
				&Want::Widget(&["envelopes"], &[]),
			)
			.await;
			outcomes.extend([chart, plain]);
		}

		let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/widgets-live");
		std::fs::create_dir_all(&folder).unwrap();
		let report: String = outcomes
			.iter()
			.map(|outcome| {
				let source = outcome
					.made
					.as_ref()
					.map_or_else(String::new, |made| format!("{:#}\n", made["spec"]));
				format!("{}{source}\n", outcome.line)
			})
			.collect();
		std::fs::write(folder.join("report.txt"), report).unwrap();
		let right = outcomes.iter().filter(|outcome| outcome.right).count();
		eprintln!("{right} of {} were what was asked for", outcomes.len());
		assert!(
			right * 10 >= outcomes.len() * 8,
			"fewer than eight in ten were what was asked for"
		);
	});
}
