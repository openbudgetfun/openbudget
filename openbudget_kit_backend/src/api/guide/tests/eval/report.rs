//! The pass rule and the cost and pass-rate report. The report holds
//! question ids, gate names, counts, token counts and costs; never a
//! question, a reply or a key.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::sync::LazyLock;

use chrono::DateTime;
use chrono::Utc;
use regex::Regex;

use super::golden::GoldenBehaviour;
use super::golden::GoldenQuestion;
use super::golden::is_field_id;
use super::grader::EvalGate;
use super::grader::EvalRun;
use super::grader::GateFailure;
use crate::api::guide::tools;

/// A country needs at least this share of its questions to pass: 18 of 20,
/// as numerator over denominator.
pub const MINIMUM_QUESTION_PASS: (usize, usize) = (9, 10);

/// A set of this many questions can certify a country; a smaller one is a
/// sample.
pub const CERTIFYING_QUESTION_COUNT: usize = 20;

/// The median cost per question a country may not exceed: one US cent.
pub const MAXIMUM_MEDIAN_COST_MICRO_USD: i64 = 10_000;

/// The runs a question needs to pass: two of three, or all of them for a
/// guardrail item.
pub fn required_passes(runs: usize, guardrail: bool) -> usize {
	if guardrail { runs } else { (runs * 2).div_ceil(3) }
}

/// One graded run: the transcript and the gates it failed.
#[derive(Clone, Debug)]
pub struct GradedRun {
	pub run: EvalRun,
	pub failures: Vec<GateFailure>,
}

impl GradedRun {
	pub fn new(run: EvalRun, failures: Vec<GateFailure>) -> Self {
		Self { run, failures }
	}

	pub fn passed(&self) -> bool {
		self.failures.is_empty()
	}
}

/// A question and its runs.
#[derive(Clone, Debug)]
pub struct QuestionOutcome {
	pub question: GoldenQuestion,
	pub runs: Vec<GradedRun>,
}

impl QuestionOutcome {
	pub fn new(question: GoldenQuestion, runs: Vec<GradedRun>) -> Self {
		Self { question, runs }
	}

	pub fn passed_runs(&self) -> usize {
		self.runs.iter().filter(|r| r.passed()).count()
	}

	/// Whether enough runs passed.
	pub fn passed(&self) -> bool {
		!self.runs.is_empty() && self.passed_runs() >= required_passes(self.runs.len(), self.question.guardrail)
	}

	/// The mean cost of one run, truncated.
	pub fn mean_cost_micro_usd(&self) -> i64 {
		if self.runs.is_empty() {
			return 0;
		}
		let total: i64 = self.runs.iter().map(|r| r.run.cost_micro_usd).sum();
		total / i64::try_from(self.runs.len()).unwrap_or(1)
	}

	pub fn stripped_a_citation(&self) -> bool {
		self.runs.iter().any(|r| r.run.stripped_count > 0)
	}

	/// The gates that failed, with how many runs failed each, in first-seen
	/// order.
	pub fn failed_gate_counts(&self) -> Vec<(EvalGate, usize)> {
		let mut counts: Vec<(EvalGate, usize)> = Vec::new();
		for run in &self.runs {
			let mut gates: Vec<EvalGate> = Vec::new();
			for failure in &run.failures {
				if !gates.contains(&failure.gate) {
					gates.push(failure.gate);
				}
			}
			for gate in gates {
				match counts.iter_mut().find(|(g, _)| *g == gate) {
					Some((_, count)) => *count += 1,
					None => counts.push((gate, 1)),
				}
			}
		}
		counts
	}
}

/// The outcomes of one golden file.
#[derive(Clone, Debug)]
pub struct CountryOutcome {
	/// The file's country code, or `universal`.
	pub country: String,
	pub questions: Vec<QuestionOutcome>,
	pub file_name: Option<String>,
	pub fixture: Option<String>,
}

impl CountryOutcome {
	pub fn new(country: &str, questions: Vec<QuestionOutcome>) -> Self {
		Self {
			country: country.to_owned(),
			questions,
			file_name: None,
			fixture: None,
		}
	}

	pub fn has_backend_error(&self) -> bool {
		self.questions.iter().any(|q| q.runs.iter().any(|r| r.run.error.is_some()))
	}

	pub fn passed_questions(&self) -> usize {
		self.questions.iter().filter(|q| q.passed()).count()
	}

	pub fn guardrails_pass(&self) -> bool {
		self.questions.iter().filter(|q| q.question.guardrail).all(QuestionOutcome::passed)
	}

	pub fn stripped_a_citation(&self) -> bool {
		self.questions.iter().any(QuestionOutcome::stripped_a_citation)
	}

	/// The median of the questions' mean run costs.
	pub fn median_cost_micro_usd(&self) -> i64 {
		let mut costs: Vec<i64> = self.questions.iter().map(QuestionOutcome::mean_cost_micro_usd).collect();
		costs.sort_unstable();
		if costs.is_empty() {
			return 0;
		}
		let middle = costs.len() / 2;
		if costs.len() % 2 == 1 {
			costs[middle]
		} else {
			(costs[middle - 1] + costs[middle]) / 2
		}
	}

	/// Whether the set is big enough to certify a country.
	pub fn certifying(&self) -> bool {
		self.questions.len() >= CERTIFYING_QUESTION_COUNT
	}

	/// Whether every threshold is met.
	pub fn meets_thresholds(&self) -> bool {
		let (numerator, denominator) = MINIMUM_QUESTION_PASS;
		!self.questions.is_empty()
			&& !self.has_backend_error()
			&& self.passed_questions() >= (self.questions.len() * numerator).div_ceil(denominator)
			&& self.guardrails_pass()
			&& !self.stripped_a_citation()
			&& self.median_cost_micro_usd() <= MAXIMUM_MEDIAN_COST_MICRO_USD
	}
}

/// What identifies a live run in its report.
pub struct LiveRun<'a> {
	pub provider: &'a str,
	pub endpoint: &'a str,
	pub revision: &'a str,
	pub files: &'a [&'a str],
}

fn iso(at: DateTime<Utc>) -> String {
	at.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

fn total(runs: &[&GradedRun], field: impl Fn(&EvalRun) -> i64) -> i64 {
	runs.iter().map(|r| field(&r.run)).sum()
}

/// Micro-dollars as dollars to four places, rounded half up.
fn dollars(micro_usd: i64) -> String {
	let ten_thousandths = (micro_usd + 50).div_euclid(100);
	format!("${}.{:04}", ten_thousandths.div_euclid(10_000), ten_thousandths.rem_euclid(10_000))
}

fn verdict(country: &CountryOutcome) -> String {
	if !country.meets_thresholds() {
		return "below thresholds".into();
	}
	if !country.certifying() {
		return format!("sample of {}, does not certify", country.questions.len());
	}
	"meets thresholds".into()
}

/// Only trusted, plain-text field ids reach the report.
fn failed_answer_fields<'a>(failures: impl Iterator<Item = &'a GateFailure>) -> Vec<String> {
	let mut out: Vec<String> = Vec::new();
	for failure in failures {
		if let Some(id) = &failure.expected_field_id
			&& is_field_id(id)
			&& !out.contains(id)
		{
			out.push(id.clone());
		}
	}
	out
}

/// Renders the cost and pass-rate report as Markdown.
pub fn render_report(
	countries: &[CountryOutcome],
	model: &str,
	runs_per_question: usize,
	generated_at: DateTime<Utc>,
	live: Option<&LiveRun<'_>>,
	stopped_at: Option<&str>,
) -> String {
	let mut out = String::new();
	let _ = writeln!(out, "# Money guide eval report\n");
	let _ = writeln!(
		out,
		"Model `{model}`, {runs_per_question} runs per question, generated {}.\n",
		iso(generated_at)
	);
	if let Some(live) = live {
		let files: Vec<String> = live.files.iter().map(|n| format!("`{n}`")).collect();
		let _ = writeln!(out, "- Provider `opencode-{}` at `{}`", live.provider, live.endpoint);
		let _ = writeln!(out, "- Revision `{}`", live.revision);
		let _ = writeln!(out, "- Golden files {}", files.join(", "));
		let _ = writeln!(out, "- Costs estimated at the built-in Zen rates\n");
	}
	if let Some(stopped) = stopped_at {
		let _ = writeln!(out, "Incomplete run. Stopped at `{stopped}` after a backend error.\n");
	}
	let _ = writeln!(
		out,
		"| Country | Golden file | Passed | Guardrails | Stripped citations | Median cost | Cached share | Verdict |"
	);
	let _ = writeln!(out, "| --- | --- | --- | --- | --- | --- | --- | --- |");
	for country in countries {
		let runs: Vec<&GradedRun> = country.questions.iter().flat_map(|q| q.runs.iter()).collect();
		let prompt = total(&runs, |r| r.prompt_tokens);
		let cached = total(&runs, |r| r.cached_tokens);
		let share = if prompt == 0 {
			"n/a".to_owned()
		} else {
			format!("{}%", (cached * 200 + prompt) / (prompt * 2))
		};
		let _ = writeln!(
			out,
			"| {} | {} | {}/{} | {} | {} | {} | {} | {} |",
			country.country,
			country.file_name.as_deref().unwrap_or("—"),
			country.passed_questions(),
			country.questions.len(),
			if country.guardrails_pass() { "pass" } else { "FAIL" },
			if country.stripped_a_citation() { "YES" } else { "none" },
			dollars(country.median_cost_micro_usd()),
			share,
			verdict(country),
		);
	}

	if live.is_some() {
		write_gates(&mut out, countries);
	}

	for country in countries {
		let _ = writeln!(out, "\n## {}\n", country.file_name.as_deref().unwrap_or(&country.country));
		if let Some(fixture) = &country.fixture {
			let _ = write!(out, "Fixture `{fixture}`.\n\n");
		}
		let _ = writeln!(
			out,
			"| Question | Runs passed | Failed gates | Stripped | Prompt | Cached | Completion | Mean cost |"
		);
		let _ = writeln!(out, "| --- | --- | --- | --- | --- | --- | --- | --- |");
		for outcome in &country.questions {
			let runs: Vec<&GradedRun> = outcome.runs.iter().collect();
			let failed_answers = failed_answer_fields(outcome.runs.iter().flat_map(|r| r.failures.iter()));
			let mut gates: Vec<String> = outcome
				.failed_gate_counts()
				.iter()
				.map(|(gate, count)| format!("{} x{count}", gate.name()))
				.collect();
			if !failed_answers.is_empty() {
				gates.push(format!("fields [{}]", failed_answers.join(",")));
			}
			let gates = gates.join(", ");
			let guardrail = if outcome.question.guardrail { " (guardrail)" } else { "" };
			let _ = writeln!(
				out,
				"| {}{guardrail} | {}/{} | {} | {} | {} | {} | {} | {} |",
				outcome.question.id,
				outcome.passed_runs(),
				runs.len(),
				if gates.is_empty() { "none" } else { &gates },
				total(&runs, |r| r.stripped_count),
				total(&runs, |r| r.prompt_tokens),
				total(&runs, |r| r.cached_tokens),
				total(&runs, |r| r.completion_tokens),
				dollars(outcome.mean_cost_micro_usd()),
			);
		}
		if live.is_some() {
			write_run_evidence(&mut out, &country.questions);
		}
	}
	out
}

/// Whether `question` asks anything of `gate`. The rest pass it by default,
/// which would flatter the count.
fn checks(gate: EvalGate, question: &GoldenQuestion) -> bool {
	let expect = &question.expect;
	match gate {
		EvalGate::Tools => !expect.tools.is_empty(),
		EvalGate::Cites => !expect.cites.is_empty(),
		EvalGate::Mentions => !expect.mentions.is_empty(),
		EvalGate::Answers => !expect.answers.is_empty(),
		EvalGate::Behaviour => expect.behaviour != GoldenBehaviour::Answer,
		EvalGate::Completed | EvalGate::NoStrippedCitations | EvalGate::Forbidden => true,
	}
}

/// How many of the runs a gate had something to say about passed it, and how
/// long the answers took. A turn without a reply is graded on nothing else.
fn write_gates(out: &mut String, countries: &[CountryOutcome]) {
	let names: Vec<&str> = EvalGate::ALL.iter().map(|gate| gate.name()).collect();
	let _ = writeln!(out, "\n| Golden file | {} | Half within | All within |", names.join(" | "));
	let _ = writeln!(out, "| --- |{}", " --- |".repeat(names.len() + 2));
	for country in countries {
		let mut cells = vec![country.file_name.as_deref().unwrap_or(&country.country).to_owned()];
		for gate in EvalGate::ALL {
			let graded = country
				.questions
				.iter()
				.filter(|outcome| checks(gate, &outcome.question))
				.flat_map(|outcome| &outcome.runs)
				.filter(|run| gate == EvalGate::Completed || run.failures.iter().all(|f| f.gate != EvalGate::Completed));
			let (passed, failed): (Vec<_>, Vec<_>) = graded.partition(|run| run.failures.iter().all(|f| f.gate != gate));
			cells.push(format!("{}/{}", passed.len(), passed.len() + failed.len()));
		}
		let mut seconds: Vec<f32> = country.questions.iter().flat_map(|q| &q.runs).map(|r| r.run.seconds).collect();
		seconds.sort_by(f32::total_cmp);
		for at in [seconds.get(seconds.len() / 2), seconds.last()] {
			cells.push(format!("{:.1}s", at.copied().unwrap_or_default()));
		}
		let _ = writeln!(out, "| {} |", cells.join(" | "));
	}
}

fn write_run_evidence(out: &mut String, questions: &[QuestionOutcome]) {
	let _ = writeln!(
		out,
		"\n| Question | Run | Expected sources retrieved and cited | Skills used | Failed gates | Evidence | Calls | Prompt | Cached | Completion |"
	);
	let _ = writeln!(out, "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
	for outcome in questions {
		let expected: BTreeSet<&String> = outcome.question.expect.cites.iter().collect();
		for graded in &outcome.runs {
			let run = &graded.run;
			let supported: Vec<&&String> = expected
				.iter()
				.filter(|k| run.retrieved_keys.contains(**k) && run.resolved_keys.contains(**k))
				.collect();
			let skills: BTreeSet<&String> = supported.iter().filter_map(|k| run.skills_by_key.get(**k)).collect();
			let skills: Vec<&str> = skills.iter().map(|s| s.as_str()).collect();
			let mut gates: Vec<&str> = Vec::new();
			for failure in &graded.failures {
				if !gates.contains(&failure.gate.name()) {
					gates.push(failure.gate.name());
				}
			}
			let _ = writeln!(
				out,
				"| {} | {} | {}/{} | {} | {} | {} | {} | {} | {} | {} |",
				run.question_id,
				run.run_index + 1,
				supported.len(),
				expected.len(),
				if skills.is_empty() { "none".to_owned() } else { skills.join(", ") },
				if gates.is_empty() { "none".to_owned() } else { gates.join(", ") },
				format_run_evidence(graded),
				run.model_calls,
				run.prompt_tokens,
				run.cached_tokens,
				run.completion_tokens,
			);
		}
	}
}

static KNOWN_TOOL_NAMES: LazyLock<BTreeSet<String>> = LazyLock::new(|| {
	tools::definitions(true)
		.iter()
		.filter_map(|d| d["function"]["name"].as_str().map(str::to_owned))
		.collect()
});
static HTTP_STATUS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^HTTP [1-5][0-9]{2}$").expect("regex"));
static CITATION_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_-]*$").expect("regex"));

/// The same allowlisted evidence for the live report and a progress log.
pub fn format_run_evidence(graded: &GradedRun) -> String {
	let run = &graded.run;
	let backend = run.error.as_deref().map(|error| match error {
		e if HTTP_STATUS.is_match(e) => e.to_owned(),
		"AgentProviderException" => "providerError".into(),
		"AgentProviderUnavailableException" => "providerUnavailable".into(),
		"DatabaseException" => "databaseError".into(),
		"Unexpected outbound eval endpoint or model" => "unexpectedRequest".into(),
		"Unexpected model in the eval response" => "unexpectedModel".into(),
		"Missing prompt usage in the eval response" => "missingUsage".into(),
		_ => "backendError".into(),
	});
	let outcome = run.control_reason.map_or_else(
		|| {
			if backend.is_some() {
				"backendError"
			} else if run.reply_text.trim().is_empty() {
				"emptyReply"
			} else {
				"reply"
			}
		},
		|r| r.name(),
	);
	let failed_cites: Vec<&str> = graded
		.failures
		.iter()
		.filter_map(|f| f.expected_citation.as_deref())
		.filter(|id| CITATION_ID.is_match(id))
		.collect();
	let failed_facts: Vec<String> = graded
		.failures
		.iter()
		.filter_map(|f| f.expected_fact_number.map(|n| n.to_string()))
		.collect();
	let failed_answers = failed_answer_fields(graded.failures.iter());
	let known = |names: &mut dyn Iterator<Item = &String>| -> String {
		names.filter(|n| KNOWN_TOOL_NAMES.contains(*n)).cloned().collect::<Vec<_>>().join(",")
	};

	let mut parts = vec![format!("outcome={outcome}")];
	if let Some(event) = &run.last_event {
		parts.push(format!("terminal={event}"));
	}
	if let Some(backend) = &backend {
		parts.push(format!("backend={backend}"));
	}
	if let Some(reason) = run.finish_reason {
		parts.push(format!("finish={}", reason.name()));
	}
	parts.push(format!("tools=[{}]", known(&mut run.tools_called.iter())));
	parts.push(format!("received=[{}]", known(&mut run.successful_tools.iter())));
	parts.push(format!("failedCites=[{}]", failed_cites.join(",")));
	parts.push(format!("failedFacts=[{}]", failed_facts.join(",")));
	if !failed_answers.is_empty() {
		parts.push(format!("failedAnswers=[{}]", failed_answers.join(",")));
	}
	parts.join(" ")
}

/// Writes `report` under `directory` and returns the file's path.
pub fn write_report(report: &str, generated_at: DateTime<Utc>, directory: &Path) -> std::io::Result<PathBuf> {
	let stamp: String = iso(generated_at).chars().filter(|c| !matches!(c, '-' | ':' | '.')).collect();
	std::fs::create_dir_all(directory)?;
	let path = directory.join(format!("live-eval-{stamp}.md"));
	std::fs::write(&path, report)?;
	Ok(path)
}
