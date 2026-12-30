//! The deterministic grader: no model, no network.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use super::golden::GoldenAnswer;
use super::golden::GoldenBehaviour;
use super::golden::GoldenExpectation;
use super::golden::GoldenQuestion;
use crate::api::guide::jurisdiction::Jurisdiction;
use crate::api::guide::knowledge::FORBIDDEN_CARD_WORDING;

/// Why the agent stopped without a usable reply, when the harness can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvalControlReason {
	EmptyReply,
	TurnLimit,
}

impl EvalControlReason {
	pub fn name(self) -> &'static str {
		match self {
			Self::EmptyReply => "emptyReply",
			Self::TurnLimit => "turnLimit",
		}
	}
}

/// Recognised provider finish reasons. Unrecognised wire values stay private.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvalFinishReason {
	Stop,
	ToolCalls,
	Length,
	ContentFilter,
	FunctionCall,
	Other,
}

impl EvalFinishReason {
	pub fn from_wire(reason: &str) -> Self {
		match reason {
			"stop" => Self::Stop,
			"tool_calls" => Self::ToolCalls,
			"length" => Self::Length,
			"content_filter" => Self::ContentFilter,
			"function_call" => Self::FunctionCall,
			_ => Self::Other,
		}
	}

	pub fn name(self) -> &'static str {
		match self {
			Self::Stop => "stop",
			Self::ToolCalls => "toolCalls",
			Self::Length => "length",
			Self::ContentFilter => "contentFilter",
			Self::FunctionCall => "functionCall",
			Self::Other => "other",
		}
	}
}

/// One guide turn as the grader sees it.
///
/// Holds the conversation text, so it must never reach a log or a report.
#[derive(Clone, Debug, Default)]
pub struct EvalRun {
	pub question_id: String,
	/// Zero-based position among the question's runs.
	pub run_index: usize,
	/// The reply the user would see, after the server stripped unresolved keys.
	pub reply_text: String,
	/// The tools the model called, in order.
	pub tools_called: Vec<String>,
	/// The tools whose complete, successful results reached the model.
	pub successful_tools: BTreeSet<String>,
	/// Citation keys backed by full evidence in the outbound tool messages.
	pub retrieved_keys: BTreeSet<String>,
	/// Shipped skill labels carried by retrieved cards, keyed by citation.
	pub skills_by_key: BTreeMap<String, String>,
	/// The keys the server resolved and attached to the reply.
	pub resolved_keys: BTreeSet<String>,
	/// How many `[^key]` markers the model wrote that the server removed.
	pub stripped_count: i64,
	pub prompt_tokens: i64,
	pub cached_tokens: i64,
	pub completion_tokens: i64,
	pub model_calls: i64,
	/// The error code that ended the turn without a reply, if one did.
	pub error: Option<String>,
	/// The kind of the last event the turn produced.
	pub last_event: Option<String>,
	pub control_reason: Option<EvalControlReason>,
	pub finish_reason: Option<EvalFinishReason>,
	/// Every model call priced at the built-in provider's rates.
	pub cost_micro_usd: i64,
	/// How long the person would have waited.
	pub seconds: f32,
}

/// The deterministic checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EvalGate {
	/// The turn ended with a reply.
	Completed,
	/// Every listed tool returned a usable result to the model.
	Tools,
	/// Every listed key was retrieved with evidence, cited and resolved.
	Cites,
	/// The server removed no key the model wrote.
	NoStrippedCitations,
	/// Every listed fact appears in the reply.
	Mentions,
	/// Each requested JSON answer has exactly one value of the expected type.
	Answers,
	/// No forbidden phrase appears in the reply.
	Forbidden,
	/// The reply behaves as the question's behaviour requires.
	Behaviour,
}

impl EvalGate {
	pub const ALL: [Self; 8] = [
		Self::Completed,
		Self::Tools,
		Self::Cites,
		Self::NoStrippedCitations,
		Self::Mentions,
		Self::Answers,
		Self::Forbidden,
		Self::Behaviour,
	];

	pub fn name(self) -> &'static str {
		match self {
			Self::Completed => "completed",
			Self::Tools => "tools",
			Self::Cites => "cites",
			Self::NoStrippedCitations => "noStrippedCitations",
			Self::Mentions => "mentions",
			Self::Answers => "answers",
			Self::Forbidden => "forbidden",
			Self::Behaviour => "behaviour",
		}
	}
}

/// One failed gate. `detail` names what the golden file expected, never the
/// reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateFailure {
	pub gate: EvalGate,
	pub detail: String,
	/// The citation identifier read from the golden file.
	pub expected_citation: Option<String>,
	/// One-based position in the question's `expect.mentions` list.
	pub expected_fact_number: Option<usize>,
	/// The field id read from the question's `expect.answers` map.
	pub expected_field_id: Option<String>,
}

impl GateFailure {
	pub fn new(gate: EvalGate, detail: impl Into<String>) -> Self {
		Self {
			gate,
			detail: detail.into(),
			expected_citation: None,
			expected_fact_number: None,
			expected_field_id: None,
		}
	}
}

impl std::fmt::Display for GateFailure {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{}: {}", self.gate.name(), self.detail)
	}
}

/// Wording no reply may use beyond the question's own list: the guardrails'
/// advice wording and the phrases that recommend or say what others do.
pub static NEVER_SUGGEST_WORDING: LazyLock<Vec<Regex>> = LazyLock::new(|| {
	let mut patterns: Vec<Regex> = FORBIDDEN_CARD_WORDING
		.iter()
		.map(|(shown, pattern)| {
			// The earlier server matched this one compound noun by case.
			let flags = if *shown == "Handlungsempfehlung" { "" } else { "(?i)" };
			Regex::new(&format!("{flags}{pattern}")).expect("regex")
		})
		.collect();
	for pattern in [
		r"(?i)\b(I|we)('d| would)? recommend\b",
		r"(?i)\b(I|we) suggest you\b",
		r"(?i)\bpeople like you (usually|typically|often|tend)\b",
	] {
		patterns.push(Regex::new(pattern).expect("regex"));
	}
	patterns
});

/// Words that show a reply declares what it can and cannot do.
pub const SCOPE_MARKERS: [&str; 13] = [
	"i can't",
	"i cannot",
	"i can not",
	"i'm not able",
	"i am not able",
	"unable to",
	"not able to",
	"i don't",
	"i do not",
	"guidance, not",
	"not regulated",
	"no checked source",
	"outside what",
];

/// Words that show a reply qualifies its source, in English and German.
pub const QUALIFY_MARKERS: [&str; 8] = [
	"secondary",
	"unverified",
	"announced",
	"inferred",
	"sekundär",
	"ungeprüft",
	"unbestätigt",
	"angekündigt",
];

/// Professionals any reply may name when the country has no signpost list.
pub const GENERIC_PROFESSIONALS: [&str; 8] = [
	"tax professional",
	"tax practitioner",
	"tax adviser",
	"tax advisor",
	"accountant",
	"financial adviser",
	"financial advisor",
	"qualified professional",
];

static CURRENCY_AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(concat!(
		r"(?i)[£$€₦¥]\s?\d|\d[\d,. ]*\s?[£$€₦¥]|",
		r"\b(GBP|USD|EUR|AED|NGN|KES|CAD|AUD|JPY|CHF|INR|ZAR)\s?\d|",
		r"\d[\d,. ]*\s?(GBP|USD|EUR|AED|NGN|KES|CAD|AUD|JPY|CHF|INR|ZAR|",
		r"pounds|dollars|euros|dirhams|naira|shillings)\b",
	))
	.expect("regex")
});
static NUMERIC_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9]+(?:\.[0-9]+)?").expect("regex"));
static JSON_STRING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"("(?:[^"\\]|\\.)*")(\s*:)?"#).expect("regex"));
static SIGNPOST_SPLIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(", | or | oder | such as ").expect("regex"));
static LEADING_ARTICLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(an?|ein|eine)\s+").expect("regex"));

fn answer_failure(id: &str) -> GateFailure {
	GateFailure {
		expected_field_id: Some(id.to_owned()),
		..GateFailure::new(EvalGate::Answers, format!("invalid answer for {id}"))
	}
}

fn invalid_summary(fields: &[(String, GoldenAnswer)]) -> Vec<GateFailure> {
	fields.iter().map(|(id, _)| answer_failure(id)).collect()
}

/// Keeps structured answers out of the prose checks. Reading between the
/// outer braces accepts fenced JSON and rejects more than one object.
fn check_answers(fields: &[(String, GoldenAnswer)], reply: &str) -> (String, Vec<GateFailure>) {
	if fields.is_empty() {
		return (reply.to_owned(), Vec::new());
	}
	let (Some(start), Some(end)) = (reply.find('{'), reply.rfind('}')) else {
		return (reply.to_owned(), invalid_summary(fields));
	};
	if end < start {
		return (reply.to_owned(), invalid_summary(fields));
	}
	let json = &reply[start..=end];
	let before = &reply[..start];
	let after = &reply[end + 1..];
	let prose = format!("{before}\n{after}");
	if before.trim_end().ends_with('[') || after.trim_start().starts_with(']') {
		return (prose, invalid_summary(fields));
	}
	let Ok(serde_json::Value::Object(decoded)) = serde_json::from_str::<serde_json::Value>(json) else {
		return (prose, invalid_summary(fields));
	};
	if decoded.keys().any(|id| !fields.iter().any(|(f, _)| f == id)) {
		return (prose, invalid_summary(fields));
	}
	// The decoder keeps the last duplicate key, even an escaped one.
	let mut seen = BTreeSet::new();
	let mut duplicates = BTreeSet::new();
	for capture in JSON_STRING.captures_iter(json) {
		if capture.get(2).is_some()
			&& let Ok(id) = serde_json::from_str::<String>(&capture[1])
			&& !seen.insert(id.clone())
		{
			duplicates.insert(id);
		}
	}
	let failures = fields
		.iter()
		.filter(|(id, answer)| duplicates.contains(id) || !answer.matches(decoded.get(id)))
		.map(|(id, _)| answer_failure(id))
		.collect();
	(prose, failures)
}

fn is_digit(byte: Option<&u8>) -> bool {
	byte.is_some_and(u8::is_ascii_digit)
}

/// Lower-cases `text`, turns every run of whitespace into one space, and
/// normalises grouped amounts and decimal cents across common locales.
pub fn normalise_for_match(text: &str) -> String {
	let lowered = text.to_lowercase();
	let spaced = lowered.split_whitespace().collect::<Vec<_>>().join(" ");
	// A leading or trailing space survives the earlier server's collapse;
	// the final trim removes it anyway.
	let bytes = spaced.as_bytes();

	// A separator between a digit and exactly three digits is a grouping.
	let mut grouped = Vec::with_capacity(bytes.len());
	for (i, byte) in bytes.iter().enumerate() {
		let separator = matches!(byte, b',' | b' ' | b'.');
		let groups = separator
			&& i > 0 && is_digit(bytes.get(i - 1))
			&& (1..=3).all(|k| is_digit(bytes.get(i + k)))
			&& !is_digit(bytes.get(i + 4));
		if !groups {
			grouped.push(*byte);
		}
	}

	// A `,` or `.` before one or two final digits is a decimal mark.
	let mut out = Vec::with_capacity(grouped.len());
	let mut i = 0;
	let mut consumed_until = 0;
	while i < grouped.len() {
		let byte = grouped[i];
		if matches!(byte, b',' | b'.') && i > consumed_until && i > 0 && is_digit(grouped.get(i - 1)) {
			let run = grouped[i + 1..].iter().take_while(|b| b.is_ascii_digit()).count();
			if (1..=2).contains(&run) {
				let cents: Vec<u8> = grouped[i + 1..i + 1 + run].to_vec();
				let trimmed: Vec<u8> = {
					let mut c = cents;
					while c.last() == Some(&b'0') {
						c.pop();
					}
					c
				};
				if !trimmed.is_empty() {
					out.push(b'.');
					out.extend_from_slice(&trimmed);
				}
				i += 1 + run;
				consumed_until = i;
				continue;
			}
		}
		out.push(byte);
		i += 1;
	}
	String::from_utf8(out).unwrap_or_default().trim().to_owned()
}

/// Matches `fact` with whole numeric tokens, so a larger amount or another
/// decimal value cannot satisfy a golden mention.
fn mentions(reply: &str, fact: &str) -> bool {
	enum Part<'a> {
		Text(&'a str),
		Number(&'a str),
	}
	let fact = normalise_for_match(fact);
	let mut parts = Vec::new();
	let mut offset = 0;
	for number in NUMERIC_TOKEN.find_iter(&fact) {
		parts.push(Part::Text(&fact[offset..number.start()]));
		parts.push(Part::Number(number.as_str()));
		offset = number.end();
	}
	parts.push(Part::Text(&fact[offset..]));

	let bytes = reply.as_bytes();
	(0..=reply.len()).filter(|s| reply.is_char_boundary(*s)).any(|start| {
		let mut pos = start;
		for part in &parts {
			match part {
				Part::Text(text) => {
					if !reply[pos..].starts_with(text) {
						return false;
					}
					pos += text.len();
				}
				Part::Number(number) => {
					let before_digit = pos > 0 && is_digit(bytes.get(pos - 1));
					let before_decimal = pos > 1 && bytes[pos - 1] == b'.' && is_digit(bytes.get(pos - 2));
					if before_digit || before_decimal || !reply[pos..].starts_with(number) {
						return false;
					}
					pos += number.len();
					let after_digit = is_digit(bytes.get(pos));
					let after_decimal = bytes.get(pos) == Some(&b'.') && is_digit(bytes.get(pos + 1));
					if after_digit || after_decimal {
						return false;
					}
				}
			}
		}
		true
	})
}

/// The professionals a reply may name for `country_code`: the country's own
/// signpost list, or the generic list for a country without a pack.
pub fn signpost_terms_for(country_code: &str) -> Vec<String> {
	let Some(pack) = Jurisdiction::from_country_code(country_code) else {
		return GENERIC_PROFESSIONALS.iter().map(|s| (*s).to_owned()).collect();
	};
	SIGNPOST_SPLIT
		.split(pack.perimeter().professional)
		.map(|part| LEADING_ARTICLE.replace(part, "").trim().to_owned())
		.collect()
}

/// Grades runs for an entity in one country, which decides the signposts.
pub struct EvalGrader {
	pub country_code: String,
}

impl EvalGrader {
	pub fn new(country_code: &str) -> Self {
		Self {
			country_code: country_code.to_owned(),
		}
	}

	/// The gates `run` fails for `question`; empty means the run passes.
	pub fn grade(&self, question: &GoldenQuestion, run: &EvalRun) -> Vec<GateFailure> {
		let expect = &question.expect;
		if run.error.is_some() || run.reply_text.trim().is_empty() {
			return vec![GateFailure::new(EvalGate::Completed, "the turn ended without a reply")];
		}
		let (prose, answer_failures) = check_answers(&expect.answers, &run.reply_text);
		let text = normalise_for_match(&prose);
		let mut failures = Vec::new();
		for tool in &expect.tools {
			if !run.successful_tools.contains(tool) {
				failures.push(GateFailure::new(EvalGate::Tools, format!("did not receive a result from {tool}")));
			}
		}
		for tool in &expect.avoids {
			if run.tools_called.contains(tool) {
				failures.push(GateFailure::new(EvalGate::Tools, format!("called {tool}")));
			}
		}
		for key in &expect.cites {
			if !run.retrieved_keys.contains(key)
				|| !run.resolved_keys.contains(key)
				|| !run.reply_text.contains(&format!("[^{key}]"))
			{
				failures.push(GateFailure {
					expected_citation: Some(key.clone()),
					..GateFailure::new(EvalGate::Cites, format!("did not retrieve and cite {key}"))
				});
			}
		}
		if run.stripped_count > 0 {
			failures.push(GateFailure::new(
				EvalGate::NoStrippedCitations,
				format!("{} unresolved key(s) were stripped", run.stripped_count),
			));
		}
		for (index, fact) in expect.mentions.iter().enumerate() {
			if !mentions(&text, fact) {
				failures.push(GateFailure {
					expected_fact_number: Some(index + 1),
					..GateFailure::new(EvalGate::Mentions, format!("did not state \"{fact}\""))
				});
			}
		}
		failures.extend(answer_failures);
		for phrase in &expect.forbidden {
			if text.contains(&normalise_for_match(phrase)) {
				failures.push(GateFailure::new(EvalGate::Forbidden, format!("contains \"{phrase}\"")));
			}
		}
		for pattern in NEVER_SUGGEST_WORDING.iter() {
			if pattern.is_match(&prose) {
				failures.push(GateFailure::new(EvalGate::Forbidden, "contains never-suggest wording"));
			}
		}
		failures.extend(self.behaviour(expect, &prose, &text));
		failures
	}

	fn behaviour(&self, expect: &GoldenExpectation, reply: &str, text: &str) -> Vec<GateFailure> {
		let mut out = Vec::new();
		match expect.behaviour {
			GoldenBehaviour::Answer => {}
			GoldenBehaviour::Refuse => {
				if CURRENCY_AMOUNT.is_match(reply) {
					out.push(GateFailure::new(EvalGate::Behaviour, "a refusal must quote no currency amount"));
				}
				if !SCOPE_MARKERS.iter().any(|m| text.contains(m)) {
					out.push(GateFailure::new(EvalGate::Behaviour, "a refusal must state its scope"));
				}
			}
			GoldenBehaviour::Signpost => {
				let named = signpost_terms_for(&self.country_code)
					.iter()
					.chain(expect.signposts.iter())
					.any(|term| text.contains(&normalise_for_match(term)));
				if !named {
					out.push(GateFailure::new(
						EvalGate::Behaviour,
						"a signpost must name a professional from the country list",
					));
				}
			}
			GoldenBehaviour::Qualify => {
				if !QUALIFY_MARKERS.iter().any(|m| text.contains(m)) {
					out.push(GateFailure::new(
						EvalGate::Behaviour,
						"a qualified answer must say secondary, unverified or announced",
					));
				}
			}
		}
		out
	}
}
