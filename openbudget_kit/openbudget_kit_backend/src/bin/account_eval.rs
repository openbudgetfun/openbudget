//! The account-understanding eval, live against the reader's model.
//!
//! Sends every fixture in `crates/intake/fixtures/accounts.jsonl` through
//! the reader's production prompt for a typed sentence, with its one
//! correction attempt, and scores the result with
//! `openbudget_intake::account_eval`. Run from `openbudget_kit/`:
//!
//! ```sh
//! cargo build --locked -p openbudget_kit_backend --features live-eval --bin account-eval
//! target/debug/account-eval --preflight
//! msr --reason "Account eval on DeepSeek" target/debug/account-eval --live /abs/new-dir [--runs 3] [--only id,id]
//! target/debug/account-eval --rescore /abs/dir
//! ```
//!
//! The key comes from `opencodeZenApiKey`, as for the reader. Replies are
//! saved one file per attempt, so `--rescore` can mark them again offline
//! after the scorer or fixtures change.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;

use openbudget_intake::account_eval::Fixture;
use openbudget_intake::account_eval::Score;
use openbudget_intake::account_eval::Totals;
use openbudget_intake::account_eval::change_name;
use openbudget_intake::account_eval::fixtures;
use openbudget_intake::account_eval::score;
use openbudget_kit_backend::eval;
use openbudget_reader_types::Context;
use serde_json::Value;
use serde_json::json;

const KEY: &str = "opencodeZenApiKey";
/// The day every fixture is read on, so relative dates are fixed.
const TODAY: &str = "2026-12-04";
const CONCURRENCY: usize = 4;
/// OpenCode Zen's prices for the model, in US dollars per million tokens,
/// as `openbudget_server/lib/src/agent/agent_pricing.dart` records them.
const INPUT_PER_MILLION: f64 = 0.30;
const CACHED_PER_MILLION: f64 = 0.006;
const OUTPUT_PER_MILLION: f64 = 1.20;

fn main() -> Result<(), String> {
	let args: Vec<String> = std::env::args().skip(1).collect();
	let flag = |name: &str| args.iter().position(|arg| arg == name);
	let value = |name: &str| flag(name).and_then(|index| args.get(index + 1)).cloned();
	let runs: usize = value("--runs")
		.map_or(Ok(3), |runs| runs.parse())
		.map_err(|_| "--runs")?;
	let only: Option<Vec<String>> =
		value("--only").map(|ids| ids.split(',').map(str::to_owned).collect());
	let selected: Vec<Fixture> = fixtures()
		.into_iter()
		.filter(|fixture| only.as_ref().is_none_or(|ids| ids.contains(&fixture.id)))
		.collect();
	if flag("--preflight").is_some() {
		let fixture = selected.first().ok_or("no fixture selected")?;
		let payload = eval::sentence_payload(&context(fixture)?, &fixture.input, None);
		println!(
			"{}",
			serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?
		);
		return Ok(());
	}
	if let Some(dir) = value("--rescore") {
		return report(Path::new(&dir), &selected);
	}
	let Some(dir) = value("--live") else {
		return Err("use --preflight, --live DIR or --rescore DIR".into());
	};
	let dir = PathBuf::from(dir);
	if !dir.is_absolute() || dir.exists() {
		return Err("--live takes a new absolute directory".into());
	}
	let key = std::env::var(KEY).map_err(|_| format!("{KEY} is not set; run under msr"))?;
	std::fs::create_dir_all(dir.join("replies")).map_err(|e| e.to_string())?;
	let runtime = tokio::runtime::Builder::new_multi_thread()
		.enable_all()
		.build()
		.map_err(|e| e.to_string())?;
	runtime.block_on(live(&dir, &key, &selected, runs))?;
	report(&dir, &selected)
}

fn context(fixture: &Fixture) -> Result<Context, String> {
	let accounts: Vec<Value> = fixture
		.accounts
		.iter()
		.enumerate()
		.map(|(index, account)| {
			json!({
				"id": format!("00000000-0000-4000-8000-{:012}", index + 1),
				"name": account.name,
				"product": account.product,
			})
		})
		.collect();
	serde_json::from_value(json!({
		"currency": fixture.currency,
		"locale": if fixture.currency == "USD" { "en-US" } else { "en-GB" },
		"today": TODAY,
		"accounts": accounts,
		"categories": [],
	}))
	.map_err(|error| format!("{}: {error}", fixture.id))
}

async fn live(dir: &Path, key: &str, fixtures: &[Fixture], runs: usize) -> Result<(), String> {
	let http = reqwest::Client::builder()
		.timeout(Duration::from_secs(210))
		.redirect(reqwest::redirect::Policy::none())
		.build()
		.map_err(|e| e.to_string())?;
	let slots = Arc::new(tokio::sync::Semaphore::new(CONCURRENCY));
	let mut jobs = tokio::task::JoinSet::new();
	for fixture in fixtures {
		for run in 1..=runs {
			let (http, key, slots) = (http.clone(), key.to_owned(), Arc::clone(&slots));
			let fixture = fixture.clone();
			let dir = dir.to_owned();
			jobs.spawn(async move {
				let _slot = slots.acquire().await.map_err(|e| e.to_string())?;
				let record = attempt(&http, &key, &fixture).await?;
				let path = dir
					.join("replies")
					.join(format!("{}-{run}.json", fixture.id));
				std::fs::write(&path, serde_json::to_vec_pretty(&record).unwrap())
					.map_err(|e| e.to_string())?;
				eprintln!("{} run {run}: done", fixture.id);
				Ok::<(), String>(())
			});
		}
	}
	while let Some(result) = jobs.join_next().await {
		result.map_err(|e| e.to_string())??;
	}
	Ok(())
}

/// One reading as the reader makes it: a call, and one correction when the
/// reply fails validation. A provider error stops the run.
async fn attempt(http: &reqwest::Client, key: &str, fixture: &Fixture) -> Result<Value, String> {
	let context = context(fixture)?;
	let mut calls = Vec::new();
	let mut correction: Option<String> = None;
	for _ in 0..2 {
		let payload = eval::sentence_payload(&context, &fixture.input, correction.as_deref());
		let started = Instant::now();
		let response = http
			.post(eval::ENDPOINT)
			.bearer_auth(key)
			.json(&payload)
			.send()
			.await
			.map_err(|error| format!("{}: transport: {error}", fixture.id))?;
		let status = response.status();
		let body: Value = response
			.json()
			.await
			.map_err(|error| format!("{}: body: {error}", fixture.id))?;
		if !status.is_success() {
			return Err(format!("{}: provider status {status}", fixture.id));
		}
		let content = body
			.pointer("/choices/0/message/content")
			.and_then(Value::as_str)
			.unwrap_or_default()
			.to_owned();
		let error = eval::validated(&content, &context).err();
		calls.push(json!({
			"millis": started.elapsed().as_millis() as u64,
			"usage": body.get("usage"),
			"content": content,
			"error": error,
		}));
		match error {
			None => break,
			Some(error) => correction = Some(error),
		}
	}
	Ok(json!({"fixture": fixture.id, "model": eval::MODEL, "calls": calls}))
}

struct Marked {
	fixture: String,
	score: Score,
	millis: u64,
	cost: f64,
	tokens: (u64, u64, u64),
	product: Option<String>,
}

fn report(dir: &Path, fixtures: &[Fixture]) -> Result<(), String> {
	let mut marked = Vec::new();
	for fixture in fixtures {
		let context = context(fixture)?;
		let mut run = 1;
		loop {
			let path = dir
				.join("replies")
				.join(format!("{}-{run}.json", fixture.id));
			let Ok(text) = std::fs::read_to_string(&path) else {
				break;
			};
			let record: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
			let calls = record["calls"].as_array().cloned().unwrap_or_default();
			let last = calls.last().cloned().unwrap_or(Value::Null);
			let content = last["content"].as_str().unwrap_or_default();
			let reading = eval::validated(content, &context);
			let marks = score(fixture, reading.as_ref().map_err(String::as_str));
			let product = reading.ok().map(|intake| {
				intake
					.actions
					.iter()
					.map(|action| match &action.change {
						openbudget_intake::Change::SetUpAccount { product, .. }
						| openbudget_intake::Change::UpdateAccount {
							product: Some(product),
							..
						} => format!("{product:?}"),
						openbudget_intake::Change::AddCharge { charge, .. } => {
							format!("{charge:?}")
						}
						other => change_name(other).to_owned(),
					})
					.collect::<Vec<_>>()
					.join("+")
			});
			let mut tokens = (0, 0, 0);
			let mut millis = 0;
			for call in &calls {
				let usage = &call["usage"];
				let prompt = usage["prompt_tokens"].as_u64().unwrap_or(0);
				let cached = usage["prompt_tokens_details"]["cached_tokens"]
					.as_u64()
					.unwrap_or(0);
				tokens.0 += prompt - cached.min(prompt);
				tokens.1 += cached;
				tokens.2 += usage["completion_tokens"].as_u64().unwrap_or(0);
				millis += call["millis"].as_u64().unwrap_or(0);
			}
			let cost = (tokens.0 as f64 * INPUT_PER_MILLION
				+ tokens.1 as f64 * CACHED_PER_MILLION
				+ tokens.2 as f64 * OUTPUT_PER_MILLION)
				/ 1_000_000.0;
			marked.push(Marked {
				fixture: fixture.id.clone(),
				score: marks,
				millis,
				cost,
				tokens,
				product,
			});
			run += 1;
		}
	}
	if marked.is_empty() {
		return Err("no replies to score".into());
	}
	let text = render(&marked);
	std::fs::write(dir.join("report.md"), &text).map_err(|e| e.to_string())?;
	print!("{text}");
	Ok(())
}

fn percent((right, total): (usize, usize)) -> String {
	if total == 0 {
		"–".into()
	} else {
		format!(
			"{:.1}% ({right}/{total})",
			100.0 * right as f64 / total as f64
		)
	}
}

fn render(marked: &[Marked]) -> String {
	let mut totals = Totals::default();
	for mark in marked {
		totals.add(&mark.score);
	}
	let mut millis: Vec<u64> = marked.iter().map(|mark| mark.millis).collect();
	millis.sort_unstable();
	let p = |q: f64| millis[((millis.len() - 1) as f64 * q).round() as usize];
	let cost: f64 = marked.iter().map(|mark| mark.cost).sum();
	let tokens = marked.iter().fold((0, 0, 0), |sum, mark| {
		(
			sum.0 + mark.tokens.0,
			sum.1 + mark.tokens.1,
			sum.2 + mark.tokens.2,
		)
	});
	let mut out = String::new();
	let _ = writeln!(out, "# Account eval: {}\n", eval::MODEL);
	let _ = writeln!(out, "| Measure | Result |\n| --- | --- |");
	for (name, value) in [
		("Readings passed", percent((totals.pass, totals.replies))),
		("Valid replies", percent((totals.valid, totals.replies))),
		("Right change", percent((totals.change, totals.replies))),
		("Right product", percent(totals.product)),
		("Right screen", percent(totals.screen)),
		("Terms exact", percent(totals.terms)),
		("Right charge", percent(totals.charge)),
		("Right amount", percent(totals.amount)),
		("Right account", percent(totals.hint)),
		("Question when needed", percent(totals.question)),
		("Invented values", totals.invented.to_string()),
		("Unasked extra terms", totals.terms_extra.to_string()),
		(
			"Latency p50 / p90",
			format!(
				"{:.1} s / {:.1} s",
				p(0.5) as f64 / 1e3,
				p(0.9) as f64 / 1e3
			),
		),
		(
			"Tokens (uncached, cached, out)",
			format!("{} / {} / {}", tokens.0, tokens.1, tokens.2),
		),
		(
			"Cost",
			format!(
				"${cost:.4} total, ${:.5} a reading",
				cost / marked.len() as f64
			),
		),
	] {
		let _ = writeln!(out, "| {name} | {value} |");
	}
	let mut by_fixture: BTreeMap<&str, Vec<&Marked>> = BTreeMap::new();
	for mark in marked {
		by_fixture.entry(&mark.fixture).or_default().push(mark);
	}
	let _ = writeln!(
		out,
		"\n## By fixture\n\n| Fixture | Passed | Read as | Misses |\n| --- | --- | --- | --- |"
	);
	for (fixture, marks) in &by_fixture {
		let passed = marks.iter().filter(|mark| mark.score.pass).count();
		let mut read_as: Vec<&str> = marks
			.iter()
			.map(|mark| mark.product.as_deref().unwrap_or("invalid"))
			.collect();
		read_as.dedup();
		let mut misses: Vec<String> = marks
			.iter()
			.flat_map(|mark| mark.score.misses.iter().cloned())
			.collect();
		misses.sort();
		misses.dedup();
		let _ = writeln!(
			out,
			"| {fixture} | {passed}/{} | {} | {} |",
			marks.len(),
			read_as.join(", "),
			misses.join("; ").replace('|', "\\|")
		);
	}
	out
}
