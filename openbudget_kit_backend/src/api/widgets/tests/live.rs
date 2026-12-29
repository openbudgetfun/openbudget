//! Asks the real model, to see whether it knows what it can use: whether the
//! Money guide answers with a fitting widget, question or words, and whether
//! the builder can write what people describe.
//!
//! ```bash
//! OPENCODE_ZEN_API_KEY=… cargo test -p openbudget_kit_backend --lib \
//!   api::widgets::tests::live -- --ignored --nocapture
//! ```
//!
//! The scenarios are in `live/guide.yaml` and `live/builder.yaml`. Each asks
//! on a made-up household, a few at a time, and the whole set costs well
//! under a dollar. What came back is written to `target/widgets-live/`: a
//! report to read, and every widget as JSON for `tools/widgets/look.mjs`.
//!
//! `OPENBUDGET_EVAL_ONLY=bills,coffee` asks those scenarios alone, and
//! `OPENBUDGET_EVAL_RUNS=3` asks everything three times.

mod grade;
mod household;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Instant;

use grade::Answer;
use grade::Scenario;
use grade::Turn;
use openbudget_db::AgentUsageRecord;

use super::*;

const GUIDE: &str = include_str!("live/guide.yaml");
const BUILDER: &str = include_str!("live/builder.yaml");

/// How many scenarios are asked at once.
const AT_ONCE: usize = 6;

/// What one turn came to.
struct Outcome {
	/// Such as `bills.1`.
	name: String,
	say: String,
	seconds: f32,
	tokens: Tokens,
	answer: Answer,
	problems: Vec<String>,
}

/// What the model calls behind one or more answers used.
#[derive(Clone, Copy, Default)]
struct Tokens {
	calls: i64,
	input: i64,
	cached: i64,
	output: i64,
}

impl Tokens {
	/// Everything the household has used so far, as the app records it.
	async fn of(home: &Home) -> Self {
		let owner = home.world.owner.1;
		let mut tokens = Self::default();
		for call in AgentUsageRecord::query()
			.filter(|row| row.user_id.eq(owner))
			.all(&home.world.state.db)
			.await
			.unwrap()
		{
			tokens.calls += 1;
			tokens.input += call.prompt_tokens;
			tokens.cached += call.cached_tokens;
			tokens.output += call.completion_tokens;
		}
		tokens
	}

	fn since(self, before: Self) -> Self {
		Self {
			calls: self.calls - before.calls,
			input: self.input - before.input,
			cached: self.cached - before.cached,
			output: self.output - before.output,
		}
	}
}

fn scenarios(source: &str) -> Vec<Scenario> {
	yaml_serde::from_str(source).unwrap()
}

/// CI runs ignored tests too and has no key, so without one nothing is asked.
fn key() -> Option<String> {
	let key = crate::api::guide::provider::ZEN_KEY_SETTINGS
		.iter()
		.find_map(|name| std::env::var(name).ok())
		.filter(|key| !key.trim().is_empty());
	if key.is_none() {
		eprintln!("Nothing asked: set OPENCODE_ZEN_API_KEY to ask the real model.");
	}
	key
}

/// Asks the guide, as the app's conversation does.
async fn chat(home: &Home, turn: &Turn, conversation: &mut Value) -> Answer {
	let args =
		json!({"entityId": home.budget(), "conversationId": conversation, "message": turn.say});
	let (status, events) = home.call("/agent/chat", args).await;
	if status != StatusCode::OK {
		return Answer {
			failed: Some(format!("{status} {events}")),
			..Answer::default()
		};
	}
	let events = events.as_array().cloned().unwrap_or_default();
	let of = |kind: &'static str| events.iter().filter(move |event| event["kind"] == kind);
	if let Some(id) = events
		.iter()
		.find_map(|event| event["conversationId"].as_str())
	{
		*conversation = json!(id);
	}
	let reply = of("textDelta").last();
	let mut views: Vec<Value> = reply
		.and_then(|event| event["viewsJson"].as_str())
		.and_then(|views| serde_json::from_str(views).ok())
		.unwrap_or_default();
	for view in &mut views {
		// The names of what it opens on, which a report can show. The app
		// reads them the same way.
		let args = json!({"entityId": home.budget(), "spec": view["spec"], "settings": view["settings"]});
		let (_, figures) = home.call("/widget/getFigures", args).await;
		let on: Vec<&str> = figures["settings"]
			.as_object()
			.into_iter()
			.flat_map(|settings| settings.values())
			.filter_map(|value| {
				let (name, _) = home.ids.iter().find(|(_, id)| value == id.as_str())?;
				Some(*name)
			})
			.collect();
		view["opensOn"] = json!(on);
	}
	Answer {
		reply: reply
			.and_then(|event| event["text"].as_str())
			.unwrap_or_default()
			.to_owned(),
		views,
		tools: of("toolCall")
			.filter_map(|event| event["toolName"].as_str().map(str::to_owned))
			.collect(),
		proposals: of("proposal").count(),
		cost_micro_usd: of("usage")
			.filter_map(|event| event["costMicroUsd"].as_i64())
			.sum(),
		..Answer::default()
	}
}

/// Asks the builder, as the app's widget screen does.
async fn describe(home: &Home, turn: &Turn, current: &mut Value) -> Answer {
	let mut args =
		json!({"entityId": home.budget(), "request": turn.say, "capabilities": capabilities()});
	if current.is_object() {
		args["spec"] = current.clone();
	}
	let (status, answer) = home.call("/widget/compose", args).await;
	if let Some(why) = answer["cannot"].as_str() {
		return Answer {
			cannot: Some(why.to_owned()),
			..Answer::default()
		};
	}
	if status != StatusCode::OK || !answer["made"].is_object() {
		return Answer {
			failed: Some(format!("{status} {answer}")),
			..Answer::default()
		};
	}
	*current = answer["made"]["spec"].clone();
	Answer {
		views: vec![json!({
			"dataset": "widget", "spec": current, "permissions": answer["made"]["permissions"],
		})],
		..Answer::default()
	}
}

/// Asks every scenario of `source`, a few at a time and each in a household
/// of its own, and returns what came back in the order of the file.
fn ask_all(key: &str, source: &str, of_guide: bool) -> Vec<Outcome> {
	crate::api::guide::testing::REAL_PROVIDER.store(true, Ordering::Relaxed);
	let only: BTreeSet<String> = std::env::var("OPENBUDGET_EVAL_ONLY")
		.map(|names| {
			names
				.split(',')
				.map(|name| name.trim().to_owned())
				.collect()
		})
		.unwrap_or_default();
	let runs: usize = std::env::var("OPENBUDGET_EVAL_RUNS")
		.ok()
		.and_then(|runs| runs.parse().ok())
		.unwrap_or(1);
	let scenarios: Vec<Scenario> = scenarios(source)
		.into_iter()
		.filter(|scenario| only.is_empty() || only.contains(&scenario.id))
		.collect();
	let next = AtomicUsize::new(0);
	let outcomes = Mutex::new(Vec::new());
	std::thread::scope(|scope| {
		for _ in 0..AT_ONCE {
			scope.spawn(|| {
				big_stack(async || {
					loop {
						let index = next.fetch_add(1, Ordering::Relaxed);
						if index >= scenarios.len() * runs {
							break;
						}
						let scenario = &scenarios[index % scenarios.len()];
						let home = Home::asking(key)
							.await
							.lived_in(scenario.payee.as_deref())
							.await;
						compose::subscribe(&home).await;
						let mut so_far = Value::Null;
						let mut used = Tokens::default();
						for (number, turn) in scenario.turns.iter().enumerate() {
							let started = Instant::now();
							let answer = if of_guide {
								chat(&home, turn, &mut so_far).await
							} else {
								describe(&home, turn, &mut so_far).await
							};
							let seconds = started.elapsed().as_secs_f32();
							let problems = grade::problems(turn, &answer, of_guide);
							let now_used = Tokens::of(&home).await;
							let outcome = Outcome {
								name: format!("{}.{}", scenario.id, number + 1),
								say: turn.say.clone(),
								seconds,
								tokens: now_used.since(used),
								answer,
								problems,
							};
							used = now_used;
							eprintln!("{}", line(&outcome));
							outcomes.lock().unwrap().push((index, number, outcome));
						}
					}
				});
			});
		}
	});
	let mut outcomes = outcomes.into_inner().unwrap();
	outcomes.sort_by_key(|(index, number, _)| (*index, *number));
	outcomes
		.into_iter()
		.map(|(_, _, outcome)| outcome)
		.collect()
}

fn line(outcome: &Outcome) -> String {
	let mut line = format!(
		"{} {:5.1}s {:<18} {}",
		if outcome.problems.is_empty() {
			"ok   "
		} else {
			"WRONG"
		},
		outcome.seconds,
		outcome.name,
		outcome.say
	);
	for problem in &outcome.problems {
		let _ = write!(line, "\n             {problem}");
	}
	line
}

/// Writes the report and the widgets, and holds the model to nine in ten.
fn settle(name: &str, outcomes: &[Outcome]) {
	let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/widgets-live");
	std::fs::create_dir_all(&folder).unwrap();
	let right = outcomes
		.iter()
		.filter(|outcome| outcome.problems.is_empty())
		.count();
	let cost: i64 = outcomes
		.iter()
		.map(|outcome| outcome.answer.cost_micro_usd)
		.sum();
	let mut slowest: Vec<f32> = outcomes.iter().map(|outcome| outcome.seconds).collect();
	slowest.sort_by(f32::total_cmp);
	let mut report = format!(
		"{right} of {} right. Half answered within {:.1}s, all within {:.1}s. ${:.3} recorded.\n\n",
		outcomes.len(),
		slowest.get(slowest.len() / 2).copied().unwrap_or_default(),
		slowest.last().copied().unwrap_or_default(),
		cost as f64 / 1e6,
	);
	let mut made = Vec::new();
	for outcome in outcomes {
		let _ = writeln!(report, "{}", line(outcome));
		let Tokens { calls, input, cached, output } = outcome.tokens;
		let _ = writeln!(report, "    used: {calls} calls, {input} in, {cached} cached, {output} out");
		let answer = &outcome.answer;
		if !answer.tools.is_empty() {
			let _ = writeln!(report, "    tools: {}", answer.tools.join(", "));
		}
		for (label, text) in [("cannot", &answer.cannot), ("failed", &answer.failed)] {
			if let Some(text) = text {
				let _ = writeln!(report, "    {label}: {text}");
			}
		}
		if !answer.reply.is_empty() {
			let _ = writeln!(report, "    > {}", answer.reply.replace('\n', "\n    > "));
		}
		for (number, view) in answer.views.iter().enumerate() {
			if view["dataset"] == "widget" {
				let _ = writeln!(
					report,
					"    [{}] reads {} edits {} settings {} on {}\n{}",
					view["spec"]["title"].as_str().unwrap_or_default(),
					view["permissions"]["reads"],
					view["permissions"]["edits"],
					view["spec"]["settings"],
					view["opensOn"],
					view["spec"]["source"].as_str().unwrap_or_default().trim(),
				);
				made.push(json!({"name": format!("{name}-{}-{number}", outcome.name), "say": outcome.say, "spec": view["spec"]}));
			} else {
				let _ = writeln!(
					report,
					"    ({}) {}{}",
					view["dataset"], view["document"], view["screens"]
				);
			}
		}
		report.push('\n');
	}
	std::fs::write(folder.join(format!("{name}.txt")), &report).unwrap();
	std::fs::write(folder.join(format!("{name}.json")), json!(made).to_string()).unwrap();
	eprintln!("{}", report.lines().next().unwrap_or_default());
	assert!(
		right * 10 >= outcomes.len() * 9,
		"fewer than nine in ten were what was asked for"
	);
}

#[test]
#[ignore = "asks a real model, with a key from the environment"]
fn the_guide_answers_with_what_fits() {
	if let Some(key) = key() {
		settle("guide", &ask_all(&key, GUIDE, true));
	}
}

#[test]
#[ignore = "asks a real model, with a key from the environment"]
fn the_builder_writes_what_people_describe() {
	if let Some(key) = key() {
		settle("builder", &ask_all(&key, BUILDER, false));
	}
}

/// The scenarios themselves, without a model: they ask for things that exist.
#[test]
fn what_is_wanted_is_in_the_guide() {
	let guide = openbudget_widgets::server::guide(None);
	for source in [GUIDE, BUILDER] {
		let mut ids = BTreeSet::new();
		for scenario in scenarios(source) {
			assert!(ids.insert(scenario.id.clone()), "{} twice", scenario.id);
			for turn in &scenario.turns {
				for name in turn.names() {
					assert!(
						guide.contains(&format!("`{name}`")),
						"{}: no {name}",
						scenario.id
					);
				}
			}
		}
	}
}

#[test]
fn the_household_has_something_to_show_everywhere() {
	big_stack(async || {
		let home = Home::empty().await.lived_in(None).await;
		for query in [
			json!({"from": "envelopes", "show": "overspent"}),
			json!({"from": "envelopes", "show": "withGoal"}),
			json!({"from": "transactions", "show": "uncategorised", "days": 90}),
			json!({"from": "netWorth"}),
			json!({"from": "months"}),
			json!({"from": "upcoming"}),
			json!({"from": "dailySpending", "days": 42}),
			json!({"from": "spending", "by": "group"}),
		] {
			let spec = json!({
				"title": "Rows", "summary": "Rows.", "source": "<Text>{len(rows)}</Text>", "queries": {"rows": query},
			});
			let args = json!({"entityId": home.budget(), "spec": spec, "settings": {}});
			let figures = home.ok("/widget/getFigures", args).await;
			let rows = figures["data"]["rows"].as_array().unwrap();
			assert!(!rows.is_empty(), "{query}: {figures}");
		}
	});
}
