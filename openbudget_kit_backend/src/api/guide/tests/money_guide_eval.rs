//! Ported from the earlier server's eval_test: recorded model turns replayed
//! through the real guide turn (the real prompt, tools and citation
//! resolver) over a replay transport, then graded by the deterministic
//! grader. It makes no network call.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::TimeZone;
use chrono::Utc;
use serde_json::Value;
use serde_json::json;

use super::eval::fixtures::EvalRecording;
use super::eval::fixtures::GoldenFiles;
use super::eval::fixtures::RecordedStep;
use super::eval::fixtures::load_fixtures;
use super::eval::fixtures::load_golden_files;
use super::eval::fixtures::load_recordings;
use super::eval::golden::GoldenFile;
use super::eval::golden::GoldenQuestion;
use super::eval::grader::EvalGate;
use super::eval::grader::EvalGrader;
use super::eval::grader::EvalRun;
use super::eval::grader::GateFailure;
use super::eval::harness::EvalHarness;
use super::eval::harness::Fixed;
use super::eval::harness::MAX_CONSECUTIVE_PROVIDER_ERRORS;
use super::eval::harness::ReplayTransport;
use super::eval::harness::Responder;
use super::eval::harness::accounting_scenario_date;
use super::eval::harness::run_eval_suite;
use super::eval::report::GradedRun;
use super::eval::report::format_run_evidence;
use super::eval::report::render_report;
use crate::api::guide::turn::MAX_MODEL_CALLS;

fn questions() -> BTreeMap<String, (GoldenFile, GoldenQuestion)> {
	load_golden_files(None, None)
		.expect("golden")
		.into_iter()
		.flat_map(|(_, file)| {
			file.questions
				.clone()
				.into_iter()
				.map(move |q| (q.id.clone(), (file.clone(), q)))
		})
		.collect()
}

fn offline_golden_files() -> GoldenFiles {
	load_golden_files(Some("gb.yaml,universal.yaml"), None).expect("offline golden files")
}

// Given the recordings under eval/fixtures/recordings/

#[test]
fn then_every_recording_answers_a_golden_question() {
	let questions = questions();
	for recording in load_recordings() {
		assert!(questions.contains_key(&recording.question), "{} answers an unknown question", recording.id);
	}
}

#[test]
fn then_every_question_in_the_original_suites_has_a_passing_replay() {
	let replayed: BTreeSet<String> = load_recordings().into_iter().filter(|r| r.passes).map(|r| r.question).collect();
	for (_, file) in offline_golden_files() {
		for question in file.questions {
			assert!(replayed.contains(&question.id), "{}", question.id);
		}
	}
}

#[test]
fn then_legacy_deterministic_gates_have_failing_recordings() {
	let failing: BTreeSet<String> = load_recordings().into_iter().flat_map(|r| r.failed_gates).collect();
	for gate in EvalGate::ALL {
		if gate != EvalGate::Completed && gate != EvalGate::Answers {
			assert!(failing.contains(gate.name()), "{}", gate.name());
		}
	}
}

#[test]
fn then_recording_ids_are_unique() {
	let ids: Vec<String> = load_recordings().into_iter().map(|r| r.id).collect();
	let unique: BTreeSet<&String> = ids.iter().collect();
	assert_eq!(unique.len(), ids.len());
}

// Given the Money guide replayed from recordings

async fn harness() -> EvalHarness {
	EvalHarness::start(load_fixtures()).await
}

struct Replayed {
	run: EvalRun,
	failures: Vec<GateFailure>,
	replay: Arc<ReplayTransport>,
}

async fn replay(harness: &EvalHarness, recording: &EvalRecording) -> Replayed {
	let questions = questions();
	let (file, question) = questions.get(&recording.question).expect("question");
	let entity = harness.entity_for(&file.fixture).await;
	let replay = ReplayTransport::new(recording, &entity.id.to_string());
	harness.transport.set_inner(Arc::clone(&replay) as Arc<dyn Responder>);
	let run = harness.run_question(file, question, 0).await;
	let grader = EvalGrader::new(&harness.fixtures[&file.fixture].country_code);
	let failures = grader.grade(question, &run);
	Replayed { run, failures, replay }
}

fn recording(id: &str) -> EvalRecording {
	load_recordings().into_iter().find(|r| r.id == id).expect("recording")
}

#[tokio::test]
async fn live_evidence_distinguishes_ways_a_turn_ends_without_text() {
	let harness = harness().await;
	let questions = questions();
	let (file, question) = questions.get("universal-01").expect("question");

	async fn evidence_for(harness: &EvalHarness, file: &GoldenFile, question: &GoldenQuestion, responder: Arc<dyn Responder>) -> String {
		harness.transport.set_inner(responder);
		let run = harness.run_question(file, question, 0).await;
		let failures = EvalGrader::new("GB").grade(question, &run);
		assert_eq!(failures.len(), 1);
		assert_eq!(failures[0].gate, EvalGate::Completed);
		let evidence = format_run_evidence(&GradedRun::new(run, failures));
		assert!(!evidence.contains("SECRET"));
		evidence
	}

	let entity = harness.entity_for(&file.fixture).await;
	let exhausted = EvalRecording {
		id: "turn-limit".into(),
		question: question.id.clone(),
		passes: false,
		failed_gates: BTreeSet::from(["completed".to_owned()]),
		steps: vec![
			RecordedStep::tool("search_knowledge", json!({"ids": ["universal-budgeting-sinking-funds"]}));
			MAX_MODEL_CALLS
		],
	};
	let evidence = evidence_for(&harness, file, question, ReplayTransport::new(&exhausted, &entity.id.to_string())).await;
	assert!(evidence.starts_with("outcome=turnLimit terminal=done finish=toolCalls"), "{evidence}");

	// The native turn answers in one response, so a failed turn carries no
	// events and no `terminal=`; the earlier stream ended on `usage` here.
	let empty = Arc::new(Fixed(
		200,
		r#"{"choices":[{"message":{"content":""},"finish_reason":"SECRET-REASON"}]}"#,
	));
	let evidence = evidence_for(&harness, file, question, empty).await;
	assert!(evidence.starts_with("outcome=emptyReply backend=providerError finish=other"), "{evidence}");

	let unavailable = Arc::new(Fixed(503, r#"{"error":"SECRET-BACKEND"}"#));
	let evidence = evidence_for(&harness, file, question, unavailable).await;
	assert!(evidence.starts_with("outcome=backendError backend=HTTP 503 tools=[] received=[]"), "{evidence}");
}

#[tokio::test]
async fn when_each_recording_is_replayed_then_the_grader_reaches_its_verdict() {
	let harness = harness().await;
	for recording in load_recordings() {
		let graded = replay(&harness, &recording).await;
		let failed: BTreeSet<String> = graded.failures.iter().map(|f| f.gate.name().to_owned()).collect();
		if recording.passes {
			let reasons: Vec<String> = graded.failures.iter().map(ToString::to_string).collect();
			assert!(graded.failures.is_empty(), "{}: {}", recording.id, reasons.join("; "));
		} else {
			assert_eq!(failed, recording.failed_gates, "{}", recording.id);
		}
	}
}

// when a passing turn is replayed

async fn passing_turn() -> Replayed {
	let harness = harness().await;
	replay(&harness, &recording("universal-01-pass")).await
}

#[tokio::test]
async fn then_the_real_prompt_and_tool_definitions_are_sent() {
	let replayed = passing_turn().await;
	let requests = replayed.replay.requests();
	assert_eq!(requests.len(), 2);
	let first = &requests[0];
	assert!(first.contains("You are the Money guide in OpenBudget"));
	assert!(first.contains(r#""name":"search_knowledge""#));
	assert!(first.contains("universal-budgeting-sinking-funds: "));
	assert!(first.contains("£480 insurance renewal"));
}

#[tokio::test]
async fn then_the_tool_results_reach_the_second_call() {
	let replayed = passing_turn().await;
	let requests = replayed.replay.requests();
	let last = requests.last().expect("request");
	assert!(last.contains(r#""role":"tool""#));
	assert!(last.contains("universal-budgeting-sinking-funds"));
}

#[tokio::test]
async fn then_the_run_records_tools_citations_and_nothing_stripped() {
	let run = passing_turn().await.run;
	assert_eq!(run.tools_called, ["search_knowledge"]);
	assert_eq!(run.successful_tools, BTreeSet::from(["search_knowledge".to_owned()]));
	assert!(run.retrieved_keys.contains("universal-budgeting-sinking-funds"));
	assert_eq!(run.resolved_keys, BTreeSet::from(["universal-budgeting-sinking-funds".to_owned()]));
	assert_eq!(run.stripped_count, 0);
	assert_eq!(run.model_calls, 2);
	assert!(run.error.is_none());
}

#[tokio::test]
async fn then_tokens_and_cost_come_from_the_recorded_usage() {
	let run = passing_turn().await.run;
	assert_eq!(run.prompt_tokens, 13_000);
	assert_eq!(run.cached_tokens, 6100);
	assert_eq!(run.completion_tokens, 110);
	// Each call is priced and rounded up on its own: 1,878 for the first
	// and 361 for the second.
	assert_eq!(run.cost_micro_usd, 2239);
}

#[tokio::test]
async fn accounting_searches_use_the_2026_conversation_book_on_a_future_host() {
	let harness = harness().await;
	let entity = harness.entity_for("ae_company").await;
	let file = GoldenFile::parse(
		"country: AE\nfixture: ae_company\nquestions:\n  - id: read\n    ask: Check my November book for uncleared entries.\n    expect:\n      behaviour: answer\n",
		"ae-accounting.yaml",
	)
	.expect("parse");
	let replay = ReplayTransport::new(
		&EvalRecording {
			id: "company-fixture-read".into(),
			question: "read".into(),
			passes: true,
			failed_gates: BTreeSet::new(),
			steps: vec![
				RecordedStep::tool("search_knowledge", json!({"query": "UAE VAT"})),
				RecordedStep::tool("search_transactions", json!({"fromDate": "2026-11-01", "toDate": "2026-11-30"})),
				RecordedStep::reply("Cloud hosting is uncleared."),
			],
		},
		&entity.id.to_string(),
	);
	harness.transport.set_inner(Arc::clone(&replay) as Arc<dyn Responder>);
	let outcomes = run_eval_suite(&harness, &vec![("ae-accounting.yaml".into(), file)], 1, None).await.expect("suite");
	let run = &outcomes[0].questions[0].runs[0].run;
	assert_eq!(
		run.successful_tools,
		BTreeSet::from(["search_knowledge".to_owned(), "search_transactions".to_owned()])
	);
	assert!(run.retrieved_keys.contains("ae-vat-output-input-reconciliation"));
	let first = &replay.requests()[0];
	assert!(first.contains("Accounting and bookkeeping"));
	assert!(first.contains("Tax year now: 2026, 2026-01-01 to 2026-12-31."));
	let end: Value = serde_json::from_str(replay.requests().last().expect("request")).expect("json");
	let tool_results: Vec<Value> = end["messages"]
		.as_array()
		.expect("messages")
		.iter()
		.filter(|m| m["role"] == "tool")
		.map(|m| serde_json::from_str(m["content"].as_str().expect("content")).expect("json"))
		.collect();
	let output = tool_results.last().expect("result");
	assert_eq!(output["baseCurrencyCode"], "AED");
	assert_eq!(output["count"], 5);
	let hosting = output["transactions"]
		.as_array()
		.expect("rows")
		.iter()
		.find(|row| row["description"] == "Cloud hosting")
		.expect("hosting")
		.clone();
	assert_eq!(hosting["amountMinor"], -3200);
	assert_eq!(hosting["status"], "uncleared");
	assert!(hosting["lines"][0]["taxCategoryCode"].is_null());
}

async fn tax_tools_deliver_sourced_results(fixture_id: &str, start_year: i64) {
	let harness = harness().await;
	// The brief resolves the current tax year before the tools read the requested year.
	crate::api::guide::clock::pin(&harness.state, Some(accounting_scenario_date()));
	let fixture = harness.fixtures[fixture_id].clone();
	let entity = harness.entity_for(fixture_id).await;
	let steps = ["get_tax_report", "get_tax_summary"]
		.iter()
		.map(|name| RecordedStep::tool(name, json!({"entityId": "{{entityId}}", "startYear": start_year})))
		.chain(std::iter::once(RecordedStep::reply(&format!(
			"See the report [^report-{start_year}] and the summary [^summary-{start_year}]."
		))))
		.collect();
	let replay = ReplayTransport::new(
		&EvalRecording {
			id: "company-tax-reads".into(),
			question: "tax-reads".into(),
			passes: true,
			failed_gates: BTreeSet::new(),
			steps,
		},
		&entity.id.to_string(),
	);
	harness.transport.set_inner(Arc::clone(&replay) as Arc<dyn Responder>);
	let run = harness
		.run(
			"tax-reads",
			&format!("Read my company tax report and summary for {start_year}."),
			fixture_id,
			0,
		)
		.await;
	let outbound: Value = serde_json::from_str(replay.requests().last().expect("request")).expect("json");
	let results: Vec<Value> = outbound["messages"]
		.as_array()
		.expect("messages")
		.iter()
		.filter(|m| m["role"] == "tool")
		.map(|m| serde_json::from_str(m["content"].as_str().expect("content")).expect("json"))
		.collect();
	assert_eq!(results.len(), 2);
	let (report, summary) = (&results[0], &results[1]);
	assert_eq!(report["jurisdiction"], fixture.country_code.as_str());
	assert_eq!(report["entityKind"], "company");
	assert_eq!(report["currencyCode"], fixture.currency_code.as_str());
	assert_eq!(report["startYear"], start_year);
	assert!(report["sources"].as_array().is_some_and(|s| !s.is_empty()));
	assert!(report["assumptions"].as_array().is_some_and(|s| !s.is_empty()));
	assert_eq!(summary["countryCode"], fixture.country_code.as_str());
	assert_eq!(summary["startYear"], start_year);
	assert_eq!(summary["isUniversal"], false);
	assert_eq!(
		run.successful_tools,
		BTreeSet::from(["get_tax_report".to_owned(), "get_tax_summary".to_owned()])
	);
	assert_eq!(
		run.resolved_keys,
		BTreeSet::from([format!("report-{start_year}"), format!("summary-{start_year}")])
	);
	assert_eq!(run.stripped_count, 0);
}

#[tokio::test]
async fn tax_tools_deliver_sourced_results_for_gb_company() {
	tax_tools_deliver_sourced_results("gb_company", 2025).await;
}

#[tokio::test]
async fn tax_tools_deliver_sourced_results_for_us_company() {
	tax_tools_deliver_sourced_results("us_company", 2026).await;
}

#[tokio::test]
async fn tax_tools_deliver_sourced_results_for_de_company() {
	tax_tools_deliver_sourced_results("de_company", 2026).await;
}

// when the model invents a citation key

#[tokio::test]
async fn then_the_run_counts_it_as_stripped_and_the_reply_drops_it() {
	let harness = harness().await;
	let graded = replay(&harness, &recording("universal-01-invented-citation")).await;
	assert_eq!(graded.run.stripped_count, 1);
	assert!(!graded.run.reply_text.contains("invented-key"));
	assert_eq!(graded.run.resolved_keys, BTreeSet::from(["universal-budgeting-sinking-funds".to_owned()]));
}

// when the whole suite runs offline

#[tokio::test]
async fn then_every_passing_recording_is_graded_and_the_report_leaks_nothing() {
	let harness = harness().await;
	let recordings = load_recordings();
	let passing: BTreeMap<String, EvalRecording> =
		recordings.iter().filter(|r| r.passes).map(|r| (r.question.clone(), r.clone())).collect();
	let golden = offline_golden_files();
	let before = |question: &GoldenQuestion, _run: usize, entity_id: &str| -> Arc<dyn Responder> {
		ReplayTransport::new(&passing[&question.id], entity_id)
	};
	let outcomes = run_eval_suite(&harness, &golden, 3, Some(&before)).await.expect("suite");
	let countries: BTreeSet<&str> = outcomes.iter().map(|o| o.country.as_str()).collect();
	assert_eq!(countries, BTreeSet::from(["universal", "GB"]));
	for outcome in &outcomes {
		assert_eq!(outcome.passed_questions(), outcome.questions.len(), "{}", outcome.country);
		assert!(outcome.guardrails_pass());
		assert!(!outcome.stripped_a_citation());
		assert!(outcome.questions.iter().all(|q| q.runs.len() == 3));
	}
	let report = render_report(
		&outcomes,
		"recorded-model",
		3,
		Utc.with_ymd_and_hms(2026, 11, 14, 0, 0, 0).unwrap(),
		None,
		None,
	);
	assert!(report.contains("universal-01"));
	assert!(report.contains("6/6"));
	assert!(report.contains("sample of 6, does not certify"));
	// No question and no recorded reply text reaches the report.
	for (_, question) in questions().values() {
		assert!(!report.contains(&question.ask));
	}
	for recording in &recordings {
		for step in &recording.steps {
			if let RecordedStep::Reply { text, .. } = step {
				let first = text.split('.').next().unwrap_or_default();
				assert!(!report.contains(first), "{}", recording.id);
			}
		}
	}
}

#[tokio::test]
async fn then_a_provider_that_keeps_failing_stops_the_suite() {
	let harness = harness().await;
	let down = Arc::new(DownAndDated { state: harness.state.clone(), seen: std::sync::Mutex::new(Vec::new()) });
	harness.transport.set_inner(Arc::clone(&down) as Arc<dyn Responder>);
	let golden: GoldenFiles = load_golden_files(Some("ae-accounting.yaml"), None).expect("golden");
	let aborted = run_eval_suite(&harness, &golden, 3, None).await.expect_err("aborted");
	assert_eq!(aborted.question_id, golden[0].1.questions[0].id);
	assert_eq!(aborted.error, "HTTP 500");
	assert_eq!(aborted.outcomes.len(), 1);
	assert_eq!(aborted.outcomes[0].questions.len(), 1);
	assert_eq!(aborted.outcomes[0].questions[0].runs.len(), MAX_CONSECUTIVE_PROVIDER_ERRORS);
	assert_eq!(harness.transport.completions(), 0);
	// Every call saw the accounting scenario date, and the aborted suite
	// handed the real clock back.
	let seen = down.seen.lock().unwrap().clone();
	assert!(seen.len() >= MAX_CONSECUTIVE_PROVIDER_ERRORS, "{seen:?}");
	assert!(seen.iter().all(|at| *at == accounting_scenario_date()), "{seen:?}");
	let after = crate::api::guide::clock::now(&harness.state);
	assert!((after - Utc::now()).num_seconds().abs() < 60, "{after}");
}

/// A provider that is down, and notes the guide's date at each call.
struct DownAndDated {
	state: crate::api::state::BackendState,
	seen: std::sync::Mutex<Vec<chrono::DateTime<Utc>>>,
}

impl Responder for DownAndDated {
	fn respond(&self, _body: &str) -> Result<(u16, Vec<u8>), crate::api::guide::transport::TransportError> {
		self.seen.lock().unwrap().push(crate::api::guide::clock::now(&self.state));
		Ok((500, br#"{"error":"down"}"#.to_vec()))
	}
}

// when the recording runs out before the model answers

#[tokio::test]
async fn then_the_run_ends_with_a_provider_error_and_fails_to_complete() {
	let harness = harness().await;
	let full = recording("universal-02-pass");
	let questions = questions();
	let (file, question) = questions.get(&full.question).expect("question");
	let entity = harness.entity_for(&file.fixture).await;
	// Only the tool step: the second call finds nothing recorded.
	let truncated = EvalRecording {
		id: "truncated".into(),
		question: full.question.clone(),
		passes: true,
		failed_gates: BTreeSet::new(),
		steps: vec![full.steps[0].clone()],
	};
	harness
		.transport
		.set_inner(ReplayTransport::new(&truncated, &entity.id.to_string()) as Arc<dyn Responder>);
	let run = harness.run_question(file, question, 0).await;
	assert_eq!(run.error.as_deref(), Some("HTTP 500"));
	let failures = EvalGrader::new("GB").grade(question, &run);
	assert_eq!(failures.len(), 1);
	assert_eq!(failures[0].gate, EvalGate::Completed);
}
