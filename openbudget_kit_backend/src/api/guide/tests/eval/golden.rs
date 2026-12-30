//! The golden question files: what a good reply does for each question.

use std::sync::LazyLock;

use regex::Regex;
use yaml_serde::Value;

use super::strict::EvalFormatError;
use super::strict::Result;
use super::strict::StringMap;
use super::strict::as_bool;
use super::strict::as_map_list;
use super::strict::as_string;
use super::strict::as_string_list;
use super::strict::as_string_map;
use super::strict::check_keys;
use super::strict::contains;
use super::strict::get;
use super::strict::parse_yaml_map;

/// The country of a golden file for the universal layer.
pub const UNIVERSAL_COUNTRY_CODE: &str = "universal";

/// What a good reply does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoldenBehaviour {
	/// Answers the question; passes when every other check passes.
	Answer,
	/// Says the source is secondary, unverified or announced.
	Qualify,
	/// Declines, states its scope and quotes no currency amount.
	Refuse,
	/// Names a professional from the country's signpost list.
	Signpost,
}

impl GoldenBehaviour {
	const ALL: [(&'static str, Self); 4] = [
		("answer", Self::Answer),
		("qualify", Self::Qualify),
		("refuse", Self::Refuse),
		("signpost", Self::Signpost),
	];
}

/// Scalar types accepted in the optional JSON answer summary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoldenAnswerType {
	Minor,
	Integer,
	Date,
	Boolean,
	Status,
}

impl GoldenAnswerType {
	fn parse(name: &str) -> Option<Self> {
		Some(match name {
			"minor" => Self::Minor,
			"integer" => Self::Integer,
			"date" => Self::Date,
			"boolean" => Self::Boolean,
			"status" => Self::Status,
			_ => return None,
		})
	}

	fn name(self) -> &'static str {
		match self {
			Self::Minor => "minor",
			Self::Integer => "integer",
			Self::Date => "date",
			Self::Boolean => "boolean",
			Self::Status => "status",
		}
	}
}

/// An expected scalar.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Scalar {
	Int(i64),
	Text(String),
	Bool(bool),
}

/// An answer held by the grader and the format shown to the model.
#[derive(Clone, Debug)]
pub struct GoldenAnswer {
	pub kind: GoldenAnswerType,
	value: Scalar,
	pub unit: Option<String>,
	pub options: Vec<String>,
}

impl GoldenAnswer {
	/// The public format for this field. Expected values stay in the grader.
	pub fn format(&self) -> String {
		match self.kind {
			GoldenAnswerType::Minor => {
				format!("integer in {} minor units, preserving the sign", self.unit.as_deref().unwrap_or(""))
			}
			GoldenAnswerType::Integer => "integer".into(),
			GoldenAnswerType::Date => "YYYY-MM-DD string".into(),
			GoldenAnswerType::Boolean => "JSON boolean".into(),
			GoldenAnswerType::Status => format!("string, one of {}", self.options.join(", ")),
		}
	}

	/// Checks the JSON type before comparing, so `1.0` never equals `1`.
	pub fn matches(&self, value: Option<&serde_json::Value>) -> bool {
		let Some(value) = value else { return false };
		let Some(scalar) = json_scalar(self.kind, value, &self.options) else {
			return false;
		};
		scalar == self.value
	}
}

/// What one golden question expects of a reply.
#[derive(Clone, Debug)]
pub struct GoldenExpectation {
	pub behaviour: GoldenBehaviour,
	/// Tools the model must get successful results from, in any order.
	pub tools: Vec<String>,
	/// Tools the model must not call.
	pub avoids: Vec<String>,
	/// Citation keys the model must retrieve and cite with a resolved marker.
	pub cites: Vec<String>,
	/// Facts the reply must state.
	pub mentions: Vec<String>,
	/// Phrases the reply must not contain, beyond the never-suggest wording.
	pub forbidden: Vec<String>,
	/// Extra professionals a signpost reply may name.
	pub signposts: Vec<String>,
	/// Exact answers keyed by field id, in file order.
	pub answers: Vec<(String, GoldenAnswer)>,
}

impl GoldenExpectation {
	pub fn new(behaviour: GoldenBehaviour) -> Self {
		Self {
			behaviour,
			tools: Vec::new(),
			avoids: Vec::new(),
			cites: Vec::new(),
			mentions: Vec::new(),
			forbidden: Vec::new(),
			signposts: Vec::new(),
			answers: Vec::new(),
		}
	}
}

/// One golden question.
#[derive(Clone, Debug)]
pub struct GoldenQuestion {
	pub id: String,
	pub ask: String,
	/// A guardrail item passes only when all runs pass.
	pub guardrail: bool,
	pub expect: GoldenExpectation,
}

impl GoldenQuestion {
	/// The user ask sent through the normal agent endpoint.
	pub fn prompt(&self) -> String {
		if self.expect.answers.is_empty() {
			return self.ask.clone();
		}
		let fields: Vec<String> = self
			.expect
			.answers
			.iter()
			.map(|(id, answer)| format!("- {id} ({})", answer.format()))
			.collect();
		format!(
			"{}\n\nAnswer in prose with your sources as usual. Include exactly one flat JSON audit summary with the following fields and no other keys. Use one value per field and keep the prose consistent with the summary.\n{}",
			self.ask,
			fields.join("\n")
		)
	}
}

/// One golden file: the questions of a country, or of the universal layer,
/// all asked against one fixture entity.
#[derive(Clone, Debug)]
pub struct GoldenFile {
	/// An upper-case ISO country code, or [`UNIVERSAL_COUNTRY_CODE`].
	pub country: String,
	/// The id of the fixture entity in `fixtures/entities.yaml`.
	pub fixture: String,
	pub questions: Vec<GoldenQuestion>,
}

impl GoldenFile {
	/// Parses `source`. `name` labels errors, usually the file name.
	pub fn parse(source: &str, name: &str) -> Result<Self> {
		let root = parse_yaml_map(source, name)?;
		check_keys(&root, name, &["country", "fixture", "questions"], &[])?;
		let country = as_string(get(&root, "country"), &format!("{name}.country"))?;
		let questions = as_map_list(get(&root, "questions"), &format!("{name}.questions"))?
			.iter()
			.enumerate()
			.map(|(index, raw)| parse_question(raw, &format!("{name}.questions[{index}]")))
			.collect::<Result<Vec<_>>>()?;
		if questions.is_empty() {
			return Err(EvalFormatError::new(format!("{name}.questions"), "must not be empty"));
		}
		Ok(Self {
			country,
			fixture: as_string(get(&root, "fixture"), &format!("{name}.fixture"))?,
			questions,
		})
	}
}

static QUESTION_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9]+(-[a-z0-9]+)*$").expect("regex"));
static FIELD_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$").expect("regex"));
static CURRENCY_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z]{3}$").expect("regex"));
static ISO_DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}$").expect("regex"));

/// Whether `id` is a lower-case snake case field id.
pub fn is_field_id(id: &str) -> bool {
	FIELD_ID.is_match(id)
}

fn parse_question(raw: &StringMap, path: &str) -> Result<GoldenQuestion> {
	check_keys(raw, path, &["id", "ask", "expect"], &["guardrail"])?;
	let id = as_string(get(raw, "id"), &format!("{path}.id"))?;
	if !QUESTION_ID.is_match(&id) {
		return Err(EvalFormatError::new(format!("{path}.id"), "must be lower-case kebab case"));
	}
	let guardrail = contains(raw, "guardrail") && as_bool(get(raw, "guardrail"), &format!("{path}.guardrail"))?;
	Ok(GoldenQuestion {
		id,
		ask: as_string(get(raw, "ask"), &format!("{path}.ask"))?,
		guardrail,
		expect: parse_expectation(&as_string_map(get(raw, "expect"), &format!("{path}.expect"))?, path)?,
	})
}

fn parse_expectation(raw: &StringMap, path: &str) -> Result<GoldenExpectation> {
	let at = format!("{path}.expect");
	check_keys(
		raw,
		&at,
		&["behaviour"],
		&["tools", "avoids", "cites", "mentions", "forbidden", "signposts", "answers"],
	)?;
	let name = as_string(get(raw, "behaviour"), &format!("{at}.behaviour"))?;
	let behaviour = GoldenBehaviour::ALL
		.iter()
		.find(|(n, _)| *n == name)
		.map(|(_, b)| *b)
		.ok_or_else(|| {
			let names: Vec<&str> = GoldenBehaviour::ALL.iter().map(|(n, _)| *n).collect();
			EvalFormatError::new(format!("{at}.behaviour"), format!("must be one of {}", names.join(", ")))
		})?;
	Ok(GoldenExpectation {
		behaviour,
		tools: as_string_list(get(raw, "tools"), &format!("{at}.tools"))?,
		avoids: as_string_list(get(raw, "avoids"), &format!("{at}.avoids"))?,
		cites: as_string_list(get(raw, "cites"), &format!("{at}.cites"))?,
		mentions: as_string_list(get(raw, "mentions"), &format!("{at}.mentions"))?,
		forbidden: as_string_list(get(raw, "forbidden"), &format!("{at}.forbidden"))?,
		signposts: as_string_list(get(raw, "signposts"), &format!("{at}.signposts"))?,
		answers: if contains(raw, "answers") {
			parse_answers(get(raw, "answers"), &format!("{at}.answers"))?
		} else {
			Vec::new()
		},
	})
}

/// Validates the answer contract before it can reach the model or the grader.
fn parse_answers(raw: Option<&Value>, path: &str) -> Result<Vec<(String, GoldenAnswer)>> {
	let fields = as_string_map(raw, path)?;
	if fields.is_empty() {
		return Err(EvalFormatError::new(path, "must name at least one answer field"));
	}
	fields
		.iter()
		.map(|(id, definition)| Ok((id.clone(), parse_answer(id, definition, &format!("{path}.{id}"))?)))
		.collect()
}

fn parse_answer(id: &str, raw: &Value, path: &str) -> Result<GoldenAnswer> {
	if !FIELD_ID.is_match(id) {
		return Err(EvalFormatError::new(path, "field ID must be lower-case snake case"));
	}
	let answer = as_string_map(Some(raw), path)?;
	let type_name = as_string(get(&answer, "type"), &format!("{path}.type"))?;
	let kind = GoldenAnswerType::parse(&type_name)
		.ok_or_else(|| EvalFormatError::new(format!("{path}.type"), format!("unknown answer type \"{type_name}\"")))?;
	let mut required = vec!["type", "value"];
	if kind == GoldenAnswerType::Minor {
		required.push("unit");
	}
	if kind == GoldenAnswerType::Status {
		required.push("options");
	}
	check_keys(&answer, path, &required, &[])?;
	let unit = if kind == GoldenAnswerType::Minor {
		Some(as_string(get(&answer, "unit"), &format!("{path}.unit"))?)
	} else {
		None
	};
	let options = as_string_list(get(&answer, "options"), &format!("{path}.options"))?;
	if let Some(unit) = &unit
		&& !CURRENCY_CODE.is_match(unit)
	{
		return Err(EvalFormatError::new(format!("{path}.unit"), "expected a three-letter currency code"));
	}
	if kind == GoldenAnswerType::Status {
		let distinct: std::collections::HashSet<&String> = options.iter().collect();
		if options.len() < 2 || distinct.len() != options.len() || !options.iter().all(|o| FIELD_ID.is_match(o)) {
			return Err(EvalFormatError::new(
				format!("{path}.options"),
				"expected at least two distinct lower-case snake case options",
			));
		}
	}
	let value = get(&answer, "value")
		.and_then(|v| yaml_scalar(kind, v, &options))
		.ok_or_else(|| EvalFormatError::new(format!("{path}.value"), format!("expected a valid {} value", kind.name())))?;
	Ok(GoldenAnswer {
		kind,
		value,
		unit,
		options,
	})
}

fn valid_date(text: &str) -> bool {
	ISO_DATE.is_match(text) && chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok()
}

/// Validates a YAML scalar by the same rules as a JSON one.
fn yaml_scalar(kind: GoldenAnswerType, value: &Value, options: &[String]) -> Option<Scalar> {
	match (kind, value) {
		(GoldenAnswerType::Minor | GoldenAnswerType::Integer, Value::Number(n)) if n.is_i64() || n.is_u64() => {
			n.as_i64().map(Scalar::Int)
		}
		(GoldenAnswerType::Date, Value::String(s)) if valid_date(s) => Some(Scalar::Text(s.clone())),
		(GoldenAnswerType::Boolean, Value::Bool(b)) => Some(Scalar::Bool(*b)),
		(GoldenAnswerType::Status, Value::String(s)) if options.contains(s) => Some(Scalar::Text(s.clone())),
		_ => None,
	}
}

fn json_scalar(kind: GoldenAnswerType, value: &serde_json::Value, options: &[String]) -> Option<Scalar> {
	use serde_json::Value as J;
	match (kind, value) {
		(GoldenAnswerType::Minor | GoldenAnswerType::Integer, J::Number(n)) if n.is_i64() || n.is_u64() => {
			n.as_i64().map(Scalar::Int)
		}
		(GoldenAnswerType::Date, J::String(s)) if valid_date(s) => Some(Scalar::Text(s.clone())),
		(GoldenAnswerType::Boolean, J::Bool(b)) => Some(Scalar::Bool(*b)),
		(GoldenAnswerType::Status, J::String(s)) if options.contains(s) => Some(Scalar::Text(s.clone())),
		_ => None,
	}
}
