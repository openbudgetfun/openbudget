//! The seeded fixture entities, the recorded model turns, and the loaders
//! for the files under `eval/`.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use super::golden::GoldenFile;
use super::strict::EvalFormatError;
use super::strict::Result;
use super::strict::StringMap;
use super::strict::as_int;
use super::strict::as_map_list;
use super::strict::as_string;
use super::strict::as_string_list;
use super::strict::as_string_map;
use super::strict::check_keys;
use super::strict::contains;
use super::strict::get;
use super::strict::parse_yaml_map;
use super::strict::to_json;

/// The live run's optional comma-separated case ids.
pub const EVAL_CASES_VARIABLE: &str = "MONEY_GUIDE_EVAL_CASES";

/// Where the eval's data lives.
pub fn eval_root() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("src/api/guide/tests/eval")
}

/// A seeded entity every question of a golden file is asked against.
#[derive(Clone, Debug)]
pub struct EvalFixture {
	pub id: String,
	pub kind: String,
	pub country_code: String,
	pub currency_code: String,
	pub time_zone: String,
	pub tax_profile: Option<serde_json::Value>,
	pub transactions: Vec<EvalTransaction>,
}

/// A synthetic bank entry with no lines, in the fixture currency.
#[derive(Clone, Debug)]
pub struct EvalTransaction {
	pub date: String,
	pub description: String,
	pub amount_minor: i64,
	/// `cleared` or `uncleared`.
	pub status: String,
}

const ENTITY_KINDS: [&str; 3] = ["individual", "soleTrader", "company"];

impl EvalFixture {
	fn parse(id: &str, value: &yaml_serde::Value, path: &str) -> Result<Self> {
		let raw = as_string_map(Some(value), path)?;
		check_keys(&raw, path, &["kind", "country", "currency", "timeZone"], &["taxProfile", "transactions"])?;
		let kind = as_string(get(&raw, "kind"), &format!("{path}.kind"))?;
		if !ENTITY_KINDS.contains(&kind.as_str()) {
			return Err(EvalFormatError::new(format!("{path}.kind"), format!("must be one of {}", ENTITY_KINDS.join(", "))));
		}
		let tax_profile = if contains(&raw, "taxProfile") {
			let map = as_string_map(get(&raw, "taxProfile"), &format!("{path}.taxProfile"))?;
			Some(serde_json::Value::Object(map.iter().map(|(k, v)| (k.clone(), to_json(v))).collect()))
		} else {
			None
		};
		let transactions = match get(&raw, "transactions") {
			None => Vec::new(),
			Some(list) => as_map_list(Some(list), &format!("{path}.transactions"))?
				.iter()
				.enumerate()
				.map(|(index, t)| EvalTransaction::parse(t, &format!("{path}.transactions[{index}]")))
				.collect::<Result<_>>()?,
		};
		Ok(Self {
			id: id.to_owned(),
			kind,
			country_code: as_string(get(&raw, "country"), &format!("{path}.country"))?,
			currency_code: as_string(get(&raw, "currency"), &format!("{path}.currency"))?,
			time_zone: as_string(get(&raw, "timeZone"), &format!("{path}.timeZone"))?,
			tax_profile,
			transactions,
		})
	}
}

impl EvalTransaction {
	fn parse(raw: &StringMap, path: &str) -> Result<Self> {
		check_keys(raw, path, &["date", "description", "amountMinor", "status"], &[])?;
		let date = as_string(get(raw, "date"), &format!("{path}.date"))?;
		if chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() || date.len() != 10 {
			return Err(EvalFormatError::new(format!("{path}.date"), "expected a YYYY-MM-DD date"));
		}
		let status = match get(raw, "status").and_then(yaml_serde::Value::as_str) {
			Some(s @ ("cleared" | "uncleared")) => s.to_owned(),
			_ => return Err(EvalFormatError::new(format!("{path}.status"), "expected cleared or uncleared")),
		};
		Ok(Self {
			date,
			description: as_string(get(raw, "description"), &format!("{path}.description"))?,
			amount_minor: as_int(get(raw, "amountMinor"), &format!("{path}.amountMinor"))?,
			status,
		})
	}
}

/// Reads `fixtures/entities.yaml`.
pub fn parse_fixtures(source: &str, name: &str) -> Result<BTreeMap<String, EvalFixture>> {
	let root = parse_yaml_map(source, name)?;
	check_keys(&root, name, &["fixtures"], &[])?;
	as_string_map(get(&root, "fixtures"), &format!("{name}.fixtures"))?
		.iter()
		.map(|(id, value)| Ok((id.clone(), EvalFixture::parse(id, value, &format!("{name}.fixtures.{id}"))?)))
		.collect()
}

/// One step of a recorded model turn, with the token counts it reports.
#[derive(Clone, Debug)]
pub enum RecordedStep {
	/// The model asks for a tool. `{{entityId}}` stands for the fixture
	/// entity's id.
	ToolCall {
		name: String,
		arguments: serde_json::Value,
		tokens: StepTokens,
	},
	/// The model answers in text.
	Reply { text: String, tokens: StepTokens },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StepTokens {
	pub prompt: Option<i64>,
	pub cached: Option<i64>,
	pub completion: Option<i64>,
}

impl RecordedStep {
	pub fn tool(name: &str, arguments: serde_json::Value) -> Self {
		Self::ToolCall {
			name: name.into(),
			arguments,
			tokens: StepTokens::default(),
		}
	}

	pub fn reply(text: &str) -> Self {
		Self::Reply {
			text: text.into(),
			tokens: StepTokens::default(),
		}
	}
}

/// A recorded model turn and the verdict the grader must reach on it.
#[derive(Clone, Debug)]
pub struct EvalRecording {
	pub id: String,
	/// The golden question this turn answers.
	pub question: String,
	/// Whether the grader must pass this turn.
	pub passes: bool,
	/// The gates that must fail, by name, when `passes` is false.
	pub failed_gates: BTreeSet<String>,
	pub steps: Vec<RecordedStep>,
}

impl EvalRecording {
	pub fn parse(source: &str, name: &str) -> Result<Self> {
		let root = parse_yaml_map(source, name)?;
		check_keys(&root, name, &["id", "question", "expect", "steps"], &["note"])?;
		let expect = as_string_map(get(&root, "expect"), &format!("{name}.expect"))?;
		check_keys(&expect, &format!("{name}.expect"), &["verdict"], &["failedGates"])?;
		let verdict = as_string(get(&expect, "verdict"), &format!("{name}.expect.verdict"))?;
		if verdict != "pass" && verdict != "fail" {
			return Err(EvalFormatError::new(format!("{name}.expect.verdict"), "must be pass or fail"));
		}
		let failed_gates = as_string_list(get(&expect, "failedGates"), &format!("{name}.expect.failedGates"))?;
		if (verdict == "fail") != !failed_gates.is_empty() {
			return Err(EvalFormatError::new(
				format!("{name}.expect"),
				"a failing recording lists failedGates; a passing one lists none",
			));
		}
		let steps = as_map_list(get(&root, "steps"), &format!("{name}.steps"))?
			.iter()
			.enumerate()
			.map(|(index, raw)| parse_step(raw, &format!("{name}.steps[{index}]")))
			.collect::<Result<Vec<_>>>()?;
		if steps.is_empty() {
			return Err(EvalFormatError::new(format!("{name}.steps"), "must not be empty"));
		}
		Ok(Self {
			id: as_string(get(&root, "id"), &format!("{name}.id"))?,
			question: as_string(get(&root, "question"), &format!("{name}.question"))?,
			passes: verdict == "pass",
			failed_gates: failed_gates.into_iter().collect(),
			steps,
		})
	}
}

fn parse_step(raw: &StringMap, path: &str) -> Result<RecordedStep> {
	let is_tool = contains(raw, "tool");
	if is_tool {
		check_keys(raw, path, &["tool"], &["arguments", "prompt", "cached", "completion"])?;
	} else {
		check_keys(raw, path, &["say"], &["prompt", "cached", "completion"])?;
	}
	let optional = |key: &str| get(raw, key).map(|v| as_int(Some(v), &format!("{path}.{key}"))).transpose();
	let tokens = StepTokens {
		prompt: optional("prompt")?,
		cached: optional("cached")?,
		completion: optional("completion")?,
	};
	if is_tool {
		let arguments = match get(raw, "arguments") {
			None => serde_json::json!({}),
			Some(value) => {
				let map = as_string_map(Some(value), &format!("{path}.arguments"))?;
				serde_json::Value::Object(map.iter().map(|(k, v)| (k.clone(), to_json(v))).collect())
			}
		};
		return Ok(RecordedStep::ToolCall {
			name: as_string(get(raw, "tool"), &format!("{path}.tool"))?,
			arguments,
			tokens,
		});
	}
	Ok(RecordedStep::Reply {
		text: as_string(get(raw, "say"), &format!("{path}.say"))?,
		tokens,
	})
}

fn yaml_files(directory: &Path) -> Vec<PathBuf> {
	let mut files: Vec<PathBuf> = std::fs::read_dir(directory)
		.expect("eval directory")
		.filter_map(|entry| entry.ok().map(|e| e.path()))
		.filter(|path| path.extension().is_some_and(|e| e == "yaml"))
		.collect();
	files.sort();
	files
}

fn basename(path: &Path) -> String {
	path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned()
}

/// Golden files in name order, as `(file name, file)`.
pub type GoldenFiles = Vec<(String, GoldenFile)>;

/// Loads golden files by name, optionally keeping only the requested case
/// ids. Cases must exist in the selected files. File order follows the
/// selection, or the directory when there is none.
pub fn load_golden_files(selection: Option<&str>, case_selection: Option<&str>) -> Result<GoldenFiles> {
	let files: Vec<(String, PathBuf)> = yaml_files(&eval_root().join("golden"))
		.into_iter()
		.map(|path| (basename(&path), path))
		.collect();
	let names: Vec<String> = match selection {
		None => files.iter().map(|(name, _)| name.clone()).collect(),
		Some(selection) => {
			let mut selected = Vec::new();
			for name in selection.split(',').map(str::trim) {
				if !selected.iter().any(|s: &String| s == name) {
					selected.push(name.to_owned());
				}
			}
			if !selected.iter().all(|s| files.iter().any(|(name, _)| name == s)) {
				return Err(EvalFormatError::new("golden files", "selection must name existing .yaml files"));
			}
			selected
		}
	};
	let mut golden = Vec::new();
	for name in names {
		let path = &files.iter().find(|(n, _)| *n == name).expect("listed").1;
		let source = std::fs::read_to_string(path).expect("golden file");
		golden.push((name.clone(), GoldenFile::parse(&source, &name)?));
	}

	let Some(case_selection) = case_selection else {
		return Ok(golden);
	};
	let mut ids: Vec<String> = Vec::new();
	for token in case_selection.split(',') {
		let id = token.trim();
		if id.is_empty() {
			return Err(EvalFormatError::new(EVAL_CASES_VARIABLE, "case IDs must not be blank"));
		}
		if ids.iter().any(|i| i == id) {
			return Err(EvalFormatError::new(EVAL_CASES_VARIABLE, format!("duplicate case ID \"{id}\"")));
		}
		ids.push(id.to_owned());
	}
	let mut missing: Vec<String> = ids.clone();
	let mut selected = Vec::new();
	for (name, file) in golden {
		let questions: Vec<_> = file.questions.iter().filter(|q| ids.contains(&q.id)).cloned().collect();
		if questions.is_empty() {
			continue;
		}
		missing.retain(|id| !questions.iter().any(|q| &q.id == id));
		selected.push((
			name,
			GoldenFile {
				country: file.country,
				fixture: file.fixture,
				questions,
			},
		));
	}
	if !missing.is_empty() {
		return Err(EvalFormatError::new(
			EVAL_CASES_VARIABLE,
			format!("unknown case IDs in the selected golden files: {}", missing.join(", ")),
		));
	}
	Ok(selected)
}

/// The seeded fixture entities of `fixtures/entities.yaml`.
pub fn load_fixtures() -> BTreeMap<String, EvalFixture> {
	let source = std::fs::read_to_string(eval_root().join("fixtures/entities.yaml")).expect("fixtures");
	parse_fixtures(&source, "entities.yaml").expect("valid fixtures")
}

/// Every recorded turn under `fixtures/recordings/`.
pub fn load_recordings() -> Vec<EvalRecording> {
	yaml_files(&eval_root().join("fixtures/recordings"))
		.iter()
		.map(|path| {
			let source = std::fs::read_to_string(path).expect("recording");
			EvalRecording::parse(&source, &basename(path)).expect("valid recording")
		})
		.collect()
}
