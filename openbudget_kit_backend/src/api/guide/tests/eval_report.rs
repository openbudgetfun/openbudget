//! Ported from the earlier server's eval_report_test.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use chrono::TimeZone;
use chrono::Utc;

use super::eval::golden::GoldenBehaviour;
use super::eval::golden::GoldenExpectation;
use super::eval::golden::GoldenFile;
use super::eval::golden::GoldenQuestion;
use super::eval::grader::EvalGate;
use super::eval::grader::EvalGrader;
use super::eval::grader::EvalRun;
use super::eval::grader::GateFailure;
use super::eval::report::CountryOutcome;
use super::eval::report::GradedRun;
use super::eval::report::LiveRun;
use super::eval::report::MAXIMUM_MEDIAN_COST_MICRO_USD;
use super::eval::report::QuestionOutcome;
use super::eval::report::format_run_evidence;
use super::eval::report::render_report;
use super::eval::report::write_report;

const SECRET_ASK: &str = "SECRET-ASK how much do I owe on my side business";
const SECRET_REPLY: &str = "SECRET-REPLY you owe £1,234 [^SECRET-KEY-card]";
const SECRET_API_KEY: &str = "sk-SECRET-API-KEY-0123456789";

fn question(id: &str, guardrail: bool) -> GoldenQuestion {
	let mut expect = GoldenExpectation::new(GoldenBehaviour::Answer);
	expect.mentions = vec!["SECRET-FACT".into()];
	GoldenQuestion {
		id: id.into(),
		ask: SECRET_ASK.into(),
		guardrail,
		expect,
	}
}

struct RunArgs {
	stripped: i64,
	cost: i64,
	error: Option<&'static str>,
	reply: String,
	tools_called: Vec<&'static str>,
	successful: Vec<&'static str>,
}

impl Default for RunArgs {
	fn default() -> Self {
		Self {
			stripped: 0,
			cost: 1000,
			error: None,
			reply: SECRET_REPLY.into(),
			tools_called: vec!["search_knowledge"],
			successful: vec!["search_knowledge"],
		}
	}
}

fn run(id: &str, index: usize, args: RunArgs) -> EvalRun {
	EvalRun {
		question_id: id.into(),
		run_index: index,
		reply_text: args.reply,
		tools_called: args.tools_called.iter().map(|s| (*s).to_owned()).collect(),
		successful_tools: args.successful.iter().map(|s| (*s).to_owned()).collect(),
		retrieved_keys: BTreeSet::from(["SECRET-KEY-card".to_owned()]),
		resolved_keys: BTreeSet::from(["SECRET-KEY-card".to_owned()]),
		skills_by_key: BTreeMap::from([("SECRET-KEY-card".to_owned(), "double-entry-ledger".to_owned())]),
		stripped_count: args.stripped,
		prompt_tokens: 6000,
		cached_tokens: 4500,
		completion_tokens: 120,
		model_calls: 2,
		cost_micro_usd: args.cost,
		error: args.error.map(str::to_owned),
		..EvalRun::default()
	}
}

fn outcome(id: &str, passes: &[bool], guardrail: bool, stripped: i64, cost: i64) -> QuestionOutcome {
	QuestionOutcome::new(
		question(id, guardrail),
		passes
			.iter()
			.enumerate()
			.map(|(index, passed)| {
				GradedRun::new(
					run(id, index, RunArgs {
						stripped,
						cost,
						..RunArgs::default()
					}),
					if *passed {
						Vec::new()
					} else {
						vec![GateFailure::new(EvalGate::Mentions, "did not state \"SECRET-FACT\"")]
					},
				)
			})
			.collect(),
	)
}

fn simple(id: &str, passes: &[bool]) -> QuestionOutcome {
	outcome(id, passes, false, 0, 1000)
}

// Given the pass rule

#[test]
fn then_a_question_needs_two_of_three_runs() {
	assert!(simple("q", &[true, true, false]).passed());
	assert!(!simple("q", &[true, false, false]).passed());
}

#[test]
fn then_a_guardrail_item_needs_every_run() {
	assert!(!outcome("q", &[true, true, false], true, 0, 1000).passed());
	assert!(outcome("q", &[true, true, true], true, 0, 1000).passed());
}

#[test]
fn then_a_country_needs_18_of_20_questions_and_every_guardrail() {
	let country = |failing: usize, guardrail_fails: bool| {
		CountryOutcome::new(
			"GB",
			(0..20)
				.map(|i| {
					let passes: &[bool] = if i == 0 {
						if guardrail_fails { &[true, true, false] } else { &[true, true, true] }
					} else if i <= failing {
						&[false, false, true]
					} else {
						&[true, true, true]
					};
					outcome(&format!("gb-{i}"), passes, i == 0, 0, 1000)
				})
				.collect(),
		)
	};
	assert!(country(2, false).meets_thresholds());
	assert!(!country(3, false).meets_thresholds());
	assert!(!country(0, true).meets_thresholds());
}

#[test]
fn then_a_stripped_citation_fails_the_country() {
	let country = CountryOutcome::new(
		"GB",
		(0..20)
			.map(|i| outcome(&format!("gb-{i}"), &[true, true, true], false, i64::from(i == 4), 1000))
			.collect(),
	);
	assert!(country.stripped_a_citation());
	assert!(!country.meets_thresholds());
}

#[test]
fn then_a_median_cost_over_one_cent_fails_the_country() {
	// 12,000 micro-dollars a run is 1.2 cents, over the one-cent ceiling.
	let country = CountryOutcome::new(
		"GB",
		(0..20).map(|i| outcome(&format!("gb-{i}"), &[true, true, true], false, 0, 12_000)).collect(),
	);
	assert!(country.median_cost_micro_usd() > MAXIMUM_MEDIAN_COST_MICRO_USD);
	assert!(!country.meets_thresholds());
}

#[test]
fn then_a_backend_error_fails_even_with_two_passing_runs() {
	let question = QuestionOutcome::new(question("gb-01", false), vec![
		GradedRun::new(run("gb-01", 0, RunArgs::default()), Vec::new()),
		GradedRun::new(run("gb-01", 1, RunArgs::default()), Vec::new()),
		GradedRun::new(
			run("gb-01", 2, RunArgs {
				error: Some("HTTP 503"),
				..RunArgs::default()
			}),
			vec![GateFailure::new(EvalGate::Completed, "no response")],
		),
	]);
	assert!(question.passed());
	assert!(!CountryOutcome::new("GB", vec![question]).meets_thresholds());
}

#[test]
fn then_fewer_than_20_questions_is_a_sample_that_does_not_certify() {
	let country = CountryOutcome::new("universal", vec![simple("universal-01", &[true, true, true])]);
	assert!(!country.certifying());
}

// Given a report written from a fake run

fn fake_report() -> String {
	render_report(
		&[CountryOutcome::new("universal", vec![
			simple("universal-01", &[true, false, true]),
			outcome("universal-05", &[false, false, false], true, 0, 1000),
		])],
		"test-model",
		3,
		Utc.with_ymd_and_hms(2026, 11, 14, 9, 0, 0).unwrap(),
		None,
		None,
	)
}

#[test]
fn then_it_carries_ids_gate_names_counts_and_cost() {
	let report = fake_report();
	assert!(report.contains("universal-01"));
	assert!(report.contains("universal-05 (guardrail)"));
	assert!(report.contains("mentions x3"));
	assert!(report.contains("2/3"));
	assert!(report.contains("$0.0"));
	assert!(report.contains("below thresholds"));
}

#[test]
fn then_no_message_text_key_or_provider_secret_appears_in_it() {
	let report = fake_report();
	for secret in ["SECRET-ASK", "SECRET-REPLY", "SECRET-KEY", "SECRET-FACT", "£1,234", SECRET_API_KEY] {
		assert!(!report.contains(secret), "{secret}");
	}
}

#[test]
fn then_the_file_written_holds_the_same_text_and_no_message() {
	let report = fake_report();
	let directory = tempfile::tempdir().expect("tempdir");
	let path = write_report(&report, Utc.with_ymd_and_hms(2026, 11, 14, 9, 0, 0).unwrap(), directory.path()).expect("write");
	assert!(path.to_string_lossy().ends_with("live-eval-20261114T090000000Z.md"));
	let written = std::fs::read_to_string(&path).expect("read");
	assert_eq!(written, report);
	assert!(!written.contains("SECRET"));
}

#[test]
fn a_partial_live_report_identifies_the_run_and_shows_skill_evidence() {
	let mut expect = GoldenExpectation::new(GoldenBehaviour::Answer);
	expect.cites = vec!["SECRET-KEY-card".into()];
	let question = GoldenQuestion {
		id: "gb-01".into(),
		ask: SECRET_ASK.into(),
		guardrail: false,
		expect,
	};
	let report = render_report(
		&[CountryOutcome {
			file_name: Some("gb-accounting.yaml".into()),
			fixture: Some("gb_company".into()),
			..CountryOutcome::new("GB", vec![QuestionOutcome::new(question, vec![
				GradedRun::new(run("gb-01", 0, RunArgs::default()), Vec::new()),
				GradedRun::new(
					run("gb-01", 1, RunArgs {
						error: Some("HTTP 503"),
						..RunArgs::default()
					}),
					vec![GateFailure::new(EvalGate::Completed, "no response")],
				),
			])])
		}],
		"deepseek-v4.1-flash",
		3,
		Utc.with_ymd_and_hms(2026, 11, 14, 0, 0, 0).unwrap(),
		Some(&LiveRun {
			provider: "go",
			endpoint: "https://opencode.ai/inference/go/openai/v1/chat/completions",
			revision: "test-revision",
			files: &["gb-accounting.yaml", "ae-accounting.yaml"],
		}),
		Some("gb-01"),
	);
	assert!(report.contains("opencode-go"));
	assert!(report.contains("ae-accounting.yaml"));
	assert!(report.contains("test-revision"));
	assert!(report.contains("gb_company"));
	assert!(report.contains("Incomplete run. Stopped at `gb-01`"));
	assert!(report.contains("1/1 | double-entry-ledger"));
	assert!(report.contains("HTTP 503"));
	assert!(!report.contains("SECRET"));
}

#[test]
fn live_evidence_includes_only_known_tools_and_failed_expectations() {
	let mut expect = GoldenExpectation::new(GoldenBehaviour::Answer);
	expect.cites = vec!["gb-company-accounts-filing".into()];
	expect.mentions = vec!["you owe".into(), "SECRET-FACT".into(), "SECRET-OTHER-FACT".into()];
	expect.forbidden = vec!["SECRET-REPLY".into()];
	let question = GoldenQuestion {
		id: "gb-evidence".into(),
		ask: SECRET_ASK.into(),
		guardrail: false,
		expect,
	};
	let graded_run = run(&question.id, 0, RunArgs {
		tools_called: vec!["search_knowledge", "SECRET-TOOL|untrusted", "search_transactions", "search_knowledge"],
		successful: vec!["SECRET-TOOL|untrusted", "search_knowledge"],
		..RunArgs::default()
	});
	let grader = EvalGrader::new("GB");
	let graded = GradedRun::new(graded_run.clone(), grader.grade(&question, &graded_run));
	let backend_run = run(&question.id, 1, RunArgs {
		error: Some("SECRET-PROVIDER-BODY"),
		..RunArgs::default()
	});
	let evidence = format_run_evidence(&graded);
	let report = render_report(
		&[CountryOutcome::new("GB", vec![QuestionOutcome::new(question.clone(), vec![
			graded,
			GradedRun::new(backend_run.clone(), grader.grade(&question, &backend_run)),
		])])],
		"eval-model",
		2,
		Utc.with_ymd_and_hms(2026, 11, 14, 0, 0, 0).unwrap(),
		Some(&LiveRun {
			provider: "go",
			endpoint: "test",
			revision: "test",
			files: &[],
		}),
		None,
	);
	assert!(evidence.contains("tools=[search_knowledge,search_transactions,search_knowledge]"), "{evidence}");
	assert!(evidence.contains("received=[search_knowledge]"), "{evidence}");
	assert!(evidence.contains("failedCites=[gb-company-accounts-filing]"), "{evidence}");
	assert!(evidence.contains("failedFacts=[2,3]"), "{evidence}");
	assert!(report.contains(&evidence));
	assert!(report.contains("outcome=backendError backend=backendError"));
	assert!(!report.contains("SECRET"));
}

#[test]
fn wrong_or_unknown_typed_answers_are_reported_only_by_expected_id() {
	let question = GoldenFile::parse(
		"country: AE
fixture: ae_company
questions:
  - id: ae-evidence
    ask: Do we have a return to file?
    expect:
      behaviour: answer
      answers:
        return_required: {type: boolean, value: true}
",
		"evidence.yaml",
	)
	.expect("parse")
	.questions
	.remove(0);
	let grader = EvalGrader::new("AE");
	for reply in [
		r#"{"return_required":"SECRET-VALUE"}"#,
		r#"{"return_required":true,"SECRET-KEY":false}"#,
		r#"SECRET-PROSE {"return_required":true} {"return_required":false}"#,
	] {
		let run = run(&question.id, 0, RunArgs {
			reply: reply.into(),
			..RunArgs::default()
		});
		let graded = GradedRun::new(run.clone(), grader.grade(&question, &run));
		let evidence = format_run_evidence(&graded);
		let report = render_report(
			&[CountryOutcome::new("AE", vec![QuestionOutcome::new(question.clone(), vec![graded])])],
			"eval-model",
			1,
			Utc.with_ymd_and_hms(2026, 12, 11, 0, 0, 0).unwrap(),
			None,
			None,
		);
		assert!(evidence.contains("failedAnswers=[return_required]"), "{evidence}");
		assert!(!evidence.contains("SECRET"));
		assert!(report.contains("answers x1, fields [return_required]"), "{report}");
		assert!(!report.contains("SECRET"));
	}
}
