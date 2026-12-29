//! Asks the real model the golden questions, on the seeded fixtures.
//!
//! ```bash
//! OPENCODE_ZEN_API_KEY=… cargo test -p openbudget_kit_backend --lib \
//!   api::guide::tests::eval::live -- --ignored --nocapture
//! ```
//!
//! `OPENBUDGET_EVAL_ONLY=gb-fines-01,universal-05` asks those questions
//! alone, `OPENBUDGET_EVAL_RUNS=3` asks each three times, and
//! `OPENBUDGET_EVAL_MAX_USD=1` stops at a dollar (two unless it is set). What
//! came back is written to `target/guide-live/`: the report, which holds no
//! conversation, and every question with its reply, to read.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use super::fixtures::GoldenFiles;
use super::fixtures::load_fixtures;
use super::fixtures::load_golden_files;
use super::harness::Budget;
use super::harness::EvalHarness;
use super::harness::MAX_CONSECUTIVE_PROVIDER_ERRORS;
use super::report;
use super::report::CountryOutcome;
use super::report::GradedRun;
use super::report::LiveRun;
use super::report::QuestionOutcome;
use crate::api::access_tests::big_stack;
use crate::api::guide::pricing;
use crate::api::guide::provider;
use crate::api::guide::testing::REAL_PROVIDER;

/// How many questions are asked at once.
const AT_ONCE: usize = 6;

fn setting(name: &str) -> Option<String> {
	std::env::var(name).ok().filter(|value| !value.trim().is_empty())
}

/// Every question of `files`, `runs` times over, as positions in them.
fn asks(files: &GoldenFiles, runs: usize) -> Vec<(usize, usize, usize)> {
	(0..runs)
		.flat_map(|run| {
			files
				.iter()
				.enumerate()
				.flat_map(move |(file, (_, golden))| (0..golden.questions.len()).map(move |question| (file, question, run)))
		})
		.collect()
}

/// Asks every question, a few at a time. Each worker has a server, a person
/// and budgets of its own, so one answer never sees another's changes.
fn ask_all(key: &str, files: &GoldenFiles, runs: usize, budget: &std::sync::Arc<Budget>) -> (Vec<CountryOutcome>, Option<String>) {
	REAL_PROVIDER.store(true, Ordering::Relaxed);
	let asks = asks(files, runs);
	let next = AtomicUsize::new(0);
	let failing = AtomicUsize::new(0);
	let stop = AtomicBool::new(false);
	let stopped_at = Mutex::new(None);
	let graded = Mutex::new(Vec::new());
	std::thread::scope(|scope| {
		for _ in 0..AT_ONCE {
			scope.spawn(|| {
				big_stack(async || {
					let harness = EvalHarness::asking(key, load_fixtures(), std::sync::Arc::clone(budget)).await;
					while !stop.load(Ordering::Relaxed) {
						let Some(&(file, question, run)) = asks.get(next.fetch_add(1, Ordering::Relaxed)) else {
							break;
						};
						let (name, golden) = &files[file];
						let asked = &golden.questions[question];
						let grader = harness.open(name, golden);
						let turn = harness.run_question(golden, asked, run).await;
						let failures = grader.grade(asked, &turn);
						let failed = if turn.error.is_none() {
							failing.store(0, Ordering::Relaxed);
							0
						} else {
							failing.fetch_add(1, Ordering::Relaxed) + 1
						};
						if failed >= MAX_CONSECUTIVE_PROVIDER_ERRORS || budget.stopped().is_some() {
							stop.store(true, Ordering::Relaxed);
							stopped_at.lock().unwrap().get_or_insert_with(|| asked.id.clone());
						}
						let turn = GradedRun::new(turn, failures);
						eprintln!("{}", line(&asked.id, &turn));
						graded.lock().unwrap().push(((file, question, run), turn));
					}
				});
			});
		}
	});
	let mut graded = graded.into_inner().unwrap();
	graded.sort_by_key(|(at, _)| *at);
	let mut outcomes: Vec<CountryOutcome> = files
		.iter()
		.map(|(name, golden)| CountryOutcome {
			file_name: Some(name.clone()),
			fixture: Some(golden.fixture.clone()),
			..CountryOutcome::new(
				&golden.country,
				golden.questions.iter().map(|asked| QuestionOutcome::new(asked.clone(), Vec::new())).collect(),
			)
		})
		.collect();
	for ((file, question, _), turn) in graded {
		outcomes[file].questions[question].runs.push(turn);
	}
	(outcomes, stopped_at.into_inner().unwrap())
}

fn line(id: &str, turn: &GradedRun) -> String {
	let mut line = format!(
		"{} {:5.1}s {id}",
		if turn.passed() { "ok   " } else { "WRONG" },
		turn.run.seconds
	);
	for failure in &turn.failures {
		let _ = write!(line, "\n             {failure}");
	}
	if let Some(error) = &turn.run.error {
		let _ = write!(line, "\n             {error}");
	}
	line
}

/// Every question with what the person would have read.
fn conversations(outcomes: &[CountryOutcome]) -> String {
	let mut out = String::new();
	for question in outcomes.iter().flat_map(|country| &country.questions) {
		for turn in &question.runs {
			let run = &turn.run;
			let _ = writeln!(out, "{}", line(&question.question.id, turn));
			let _ = writeln!(out, "    ? {}", question.question.ask);
			let _ = writeln!(
				out,
				"    used: {} calls, {} in, {} cached, {} out",
				run.model_calls, run.prompt_tokens, run.cached_tokens, run.completion_tokens
			);
			let _ = writeln!(out, "    tools: {}", run.tools_called.join(", "));
			let cards: Vec<&str> = run.retrieved_keys.iter().map(String::as_str).collect();
			let _ = writeln!(out, "    could cite: {}", cards.join(", "));
			let _ = writeln!(out, "    > {}\n", run.reply_text.replace('\n', "\n    > "));
		}
	}
	out
}

#[test]
#[ignore = "asks a real model, with a key from the environment"]
fn the_guide_answers_the_golden_questions() {
	// CI runs ignored tests too and has no key, so without one nothing is
	// asked.
	let Some(key) = provider::ZEN_KEY_SETTINGS.into_iter().find_map(setting) else {
		eprintln!("Nothing asked: set OPENCODE_ZEN_API_KEY to ask the real model.");
		return;
	};
	let files = load_golden_files(None, setting("OPENBUDGET_EVAL_ONLY").as_deref()).unwrap();
	let runs = setting("OPENBUDGET_EVAL_RUNS").map_or(1, |runs| runs.parse().unwrap());
	let limit: f64 = setting("OPENBUDGET_EVAL_MAX_USD").map_or(2.0, |usd| usd.parse().unwrap());
	let budget = Budget::new((limit * 1e6) as i64);
	let (outcomes, stopped_at) = ask_all(&key, &files, runs, &budget);

	let now = chrono::Utc::now();
	let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
	let live = LiveRun {
		provider: "zen",
		endpoint: provider::ZEN_ENDPOINT,
		revision: &setting("OPENBUDGET_EVAL_REVISION").unwrap_or_else(|| "not given".into()),
		files: &names,
	};
	let written = report::render_report(&outcomes, pricing::ZEN_MODEL, runs, now, Some(&live), stopped_at.as_deref());
	let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/guide-live");
	let path = report::write_report(&written, now, &folder).unwrap();
	std::fs::write(path.with_extension("txt"), conversations(&outcomes)).unwrap();
	eprintln!(
		"${:.4} spent. Written to {}",
		budget.spent_micro_usd() as f64 / 1e6,
		path.display()
	);
	assert!(stopped_at.is_none(), "stopped: {}", budget.stopped().unwrap_or("the provider kept failing"));
	let below: Vec<&str> = outcomes
		.iter()
		.filter(|country| !country.meets_thresholds())
		.filter_map(|country| country.file_name.as_deref())
		.collect();
	assert!(below.is_empty(), "below the thresholds: {}", below.join(", "));
}
