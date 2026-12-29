//! The Money guide's knowledge cards: the format a card file follows, the
//! rules every card passes, figure placeholders resolved per tax year, the
//! BM25 index the guide searches, and the `search_knowledge` tool result.
//!
//! The cards are the Markdown files embedded by `mcp::knowledge`; this
//! module parses their front matter once, at first use, so the guide and
//! the MCP surface read one corpus.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt;
use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::jurisdiction::EntityShape;
use super::jurisdiction::FigureUnit;
use super::jurisdiction::Jurisdiction;
use super::jurisdiction::{self};
use super::guidance;

/// The country code a card carries when it is not about one country.
pub const UNIVERSAL_COUNTRY_CODE: &str = "universal";

/// The most words a card body may carry.
pub const MAX_CARD_BODY_WORDS: usize = 300;

/// The most characters a card id may carry.
pub const MAX_CARD_ID_LENGTH: usize = 48;

/// The weight of a title match.
pub const TITLE_MATCH_WEIGHT: u32 = 3;

/// The weight of a keyword match.
pub const KEYWORD_MATCH_WEIGHT: u32 = 2;

/// The weight of a body match.
pub const BODY_MATCH_WEIGHT: u32 = 1;

/// How many cards one search returns.
pub const DEFAULT_SEARCH_LIMIT: usize = 4;

/// A result must score at least this share of the query's full
/// inverse-document-frequency weight to be returned.
pub const DEFAULT_MINIMUM_SCORE_RATIO: f64 = 0.3;

const K1: f64 = 1.5;
const B: f64 = 0.75;

/// The wording a card never uses, as `(shown, pattern)` pairs, from the
/// guardrails skill's wording lint: guidance, not advice. Patterns match
/// case-insensitively, and `guarantee` is unbounded so `guaranteed` matches.
pub const FORBIDDEN_CARD_WORDING: &[(&str, &str)] = &[
	("you should", r"\byou should\b"),
	("you must", r"\byou must\b"),
	("we recommend", r"\bwe recommend\b"),
	("best", r"\bbest\b"),
	("optimal", r"\boptimal\b"),
	("guarantee", r"\bguarantee"),
	("loophole", r"\bloophole\b"),
	("Sie sollten", r"\bSie sollten\b"),
	("wir empfehlen", r"\bwir empfehlen\b"),
	("Handlungsempfehlung", "Handlungsempfehlung"),
];

/// Verbs a card title must not start with, matched case-insensitively
/// before a space, so a title may still open with a noun such as "PAYE".
pub const FORBIDDEN_TITLE_STARTS: &[&str] = &[
	"use",
	"claim",
	"pay",
	"take",
	"harvest",
	"shelter",
	"itemize",
	"maximize",
	"einzahlen",
	"nutzen",
	"ausschöpfen",
	"beantragen",
	"bilden",
];

static FORBIDDEN_WORDING: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
	FORBIDDEN_CARD_WORDING
		.iter()
		.map(|(shown, pattern)| (*shown, Regex::new(&format!("(?i){pattern}")).expect("valid pattern")))
		.collect()
});
static CARD_ID: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9]*(-[a-z0-9]+)*$").expect("valid pattern"));
static PLACEHOLDER: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(r"\{\{([^{}]*)\}\}").expect("valid pattern"));
static FIGURE_TOKEN: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(r"^figure:([A-Za-z][A-Za-z0-9]*)$").expect("valid pattern"));
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new("[a-z0-9]+").expect("valid pattern"));

/// How strong a card's or a source's evidence is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
	Primary,
	Secondary,
	Inferred,
}

impl Grade {
	pub const ALL: [Self; 3] = [Self::Primary, Self::Secondary, Self::Inferred];

	#[must_use]
	pub fn name(self) -> &'static str {
		match self {
			Self::Primary => "primary",
			Self::Secondary => "secondary",
			Self::Inferred => "inferred",
		}
	}

	fn named(name: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|g| g.name() == name)
	}
}

/// Where a card may speak.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnowledgePerimeter {
	/// Budgeting and money basics.
	General,
	/// What the law allows and what the figures show.
	TaxIllustration,
	/// Explain in general, then point to a professional.
	SignpostOnly,
}

impl KnowledgePerimeter {
	pub const ALL: [Self; 3] = [Self::General, Self::TaxIllustration, Self::SignpostOnly];

	#[must_use]
	pub fn name(self) -> &'static str {
		match self {
			Self::General => "general",
			Self::TaxIllustration => "taxIllustration",
			Self::SignpostOnly => "signpostOnly",
		}
	}

	fn named(name: &str) -> Option<Self> {
		Self::ALL.into_iter().find(|p| p.name() == name)
	}
}

/// The entity kinds a card may list.
pub const ENTITY_KINDS: [&str; 3] = ["individual", "soleTrader", "company"];

/// The entity kind as cards name it: the database stores `sole_trader`.
#[must_use]
pub fn card_entity_kind(stored_kind: &str) -> &str {
	match stored_kind {
		"sole_trader" | "soleTrader" => "soleTrader",
		other => other,
	}
}

/// One authority page a card cites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardSource {
	pub title: String,
	pub url: String,
	pub grade: Grade,
}

/// One knowledge card.
#[derive(Clone, Debug)]
pub struct KnowledgeCard {
	/// Lower-case kebab case, prefixed by the country code or
	/// `universal-`; doubles as the citation key.
	pub id: String,
	pub country_code: String,
	pub title: String,
	pub topics: Vec<String>,
	/// Empty means every kind.
	pub entity_kinds: Vec<String>,
	/// Start years; empty means the card is not tied to a year.
	pub tax_years: Vec<i32>,
	pub grade: Grade,
	pub verified_on: NaiveDate,
	pub recheck_by: NaiveDate,
	pub perimeter: KnowledgePerimeter,
	pub needs_evidence: bool,
	pub announced: bool,
	pub keywords: Vec<String>,
	pub sources: Vec<CardSource>,
	pub skill: Option<String>,
	pub body: String,
}

impl KnowledgeCard {
	#[must_use]
	pub fn is_universal(&self) -> bool {
		self.country_code == UNIVERSAL_COUNTRY_CODE
	}

	#[must_use]
	pub fn cite_as(&self) -> &str {
		&self.id
	}
}

/// A card file, field or placeholder that breaks the card format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeFormatError {
	pub message: String,
	pub card_id: Option<String>,
	pub path: Option<String>,
}

impl fmt::Display for KnowledgeFormatError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let mut place = Vec::new();
		if let Some(path) = &self.path {
			place.push(path.clone());
		}
		if let Some(id) = &self.card_id {
			place.push(format!("card {id}"));
		}
		if place.is_empty() {
			write!(f, "knowledge card: {}", self.message)
		} else {
			write!(f, "{}: {}", place.join(": "), self.message)
		}
	}
}

/// One broken format rule, naming the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnowledgeCardIssue {
	pub card_id: String,
	pub rule: String,
}

/// A front matter value. Only the YAML the card files use is read: plain
/// and double-quoted scalars, flow lists, block lists, and block lists of
/// mappings.
#[derive(Clone, Debug, PartialEq)]
enum Yaml {
	Null,
	Bool(bool),
	Int(i64),
	Str(String),
	List(Vec<Yaml>),
	Map(Vec<(String, Yaml)>),
}

impl Yaml {
	fn get(&self, key: &str) -> Option<&Yaml> {
		match self {
			Self::Map(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
			_ => None,
		}
	}
}

fn indent_of(line: &str) -> usize {
	line.len() - line.trim_start_matches(' ').len()
}

fn split_key(text: &str) -> Option<(&str, &str)> {
	let colon = text.find(':')?;
	let key = &text[..colon];
	let rest = &text[colon + 1..];
	if key.is_empty() || key.contains(' ') || key.starts_with('"') || !(rest.is_empty() || rest.starts_with(' ')) {
		return None;
	}
	Some((key, rest.trim()))
}

fn parse_scalar(text: &str) -> Result<Yaml, String> {
	let text = text.trim();
	if let Some(inner) = text.strip_prefix('"') {
		let Some(end) = closing_quote(inner) else {
			return Err("unterminated double-quoted scalar".to_owned());
		};
		if !inner[end + 1..].trim().is_empty() {
			return Err("text after a quoted scalar".to_owned());
		}
		return Ok(Yaml::Str(unescape(&inner[..end])));
	}
	if text.starts_with('\'') {
		let inner = text.trim_start_matches('\'');
		let Some(end) = inner.find('\'') else {
			return Err("unterminated single-quoted scalar".to_owned());
		};
		return Ok(Yaml::Str(inner[..end].to_owned()));
	}
	Ok(match text {
		"" | "~" | "null" | "Null" | "NULL" => Yaml::Null,
		"true" | "True" | "TRUE" => Yaml::Bool(true),
		"false" | "False" | "FALSE" => Yaml::Bool(false),
		_ => match text.parse::<i64>() {
			Ok(n) if text.bytes().all(|b| b.is_ascii_digit() || b == b'-' || b == b'+') => Yaml::Int(n),
			_ => Yaml::Str(text.to_owned()),
		},
	})
}

/// The byte index of the closing quote in `inner`, past escapes.
fn closing_quote(inner: &str) -> Option<usize> {
	let mut escaped = false;
	for (i, c) in inner.char_indices() {
		match c {
			_ if escaped => escaped = false,
			'\\' => escaped = true,
			'"' => return Some(i),
			_ => {}
		}
	}
	None
}

fn unescape(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	let mut chars = text.chars();
	while let Some(c) = chars.next() {
		if c != '\\' {
			out.push(c);
			continue;
		}
		match chars.next() {
			Some('n') => out.push('\n'),
			Some('t') => out.push('\t'),
			Some(other) => out.push(other),
			None => {}
		}
	}
	out
}

fn parse_flow_list(text: &str) -> Result<Yaml, String> {
	let inner = text
		.trim()
		.strip_prefix('[')
		.and_then(|t| t.strip_suffix(']'))
		.ok_or_else(|| "a flow list is not closed with ]".to_owned())?;
	let mut items = Vec::new();
	let mut current = String::new();
	let mut quoted = false;
	let mut escaped = false;
	for c in inner.chars() {
		if quoted {
			current.push(c);
			match c {
				_ if escaped => escaped = false,
				'\\' => escaped = true,
				'"' => quoted = false,
				_ => {}
			}
			continue;
		}
		match c {
			'"' => {
				quoted = true;
				current.push(c);
			}
			',' => {
				items.push(std::mem::take(&mut current));
			}
			'[' | ']' | '{' | '}' => return Err("nested flow collections are not supported".to_owned()),
			_ => current.push(c),
		}
	}
	if quoted {
		return Err("unterminated double-quoted scalar".to_owned());
	}
	items.push(current);
	let count = items.len();
	let mut values = Vec::new();
	for (i, item) in items.into_iter().enumerate() {
		let trimmed = item.trim();
		if trimmed.is_empty() {
			// A trailing comma, or an empty list.
			if i + 1 == count {
				continue;
			}
			return Err("an empty flow list entry".to_owned());
		}
		values.push(parse_scalar(trimmed)?);
	}
	Ok(Yaml::List(values))
}

/// Whether `[` in `text` has been closed, ignoring quoted brackets.
fn flow_closed(text: &str) -> bool {
	let mut depth = 0i32;
	let mut quoted = false;
	let mut escaped = false;
	for c in text.chars() {
		if quoted {
			match c {
				_ if escaped => escaped = false,
				'\\' => escaped = true,
				'"' => quoted = false,
				_ => {}
			}
			continue;
		}
		match c {
			'"' => quoted = true,
			'[' => depth += 1,
			']' => depth -= 1,
			_ => {}
		}
	}
	depth <= 0
}

fn parse_front_matter(text: &str) -> Result<Yaml, String> {
	let lines: Vec<&str> = text.lines().collect();
	let mut entries: Vec<(String, Yaml)> = Vec::new();
	let mut i = 0;
	while i < lines.len() {
		let line = lines[i];
		if line.trim().is_empty() || line.trim_start().starts_with('#') {
			i += 1;
			continue;
		}
		if indent_of(line) != 0 {
			return Err(format!("unexpected indentation on line {}", i + 1));
		}
		let Some((key, rest)) = split_key(line) else {
			return Err(format!("expected a key on line {}", i + 1));
		};
		if entries.iter().any(|(k, _)| k == key) {
			return Err(format!("duplicate mapping key \"{key}\""));
		}
		i += 1;
		let value = if rest.starts_with('[') {
			let mut flow = rest.to_owned();
			while !flow_closed(&flow) {
				let Some(next) = lines.get(i) else {
					return Err("a flow list is not closed with ]".to_owned());
				};
				flow.push('\n');
				flow.push_str(next);
				i += 1;
			}
			parse_flow_list(&flow.replace('\n', " "))?
		} else if rest.is_empty() {
			let mut block = Vec::new();
			while i < lines.len() && (lines[i].trim().is_empty() || indent_of(lines[i]) > 0) {
				if !lines[i].trim().is_empty() {
					block.push(lines[i]);
				}
				i += 1;
			}
			if block.is_empty() {
				Yaml::Null
			} else {
				parse_block_list(&block)?
			}
		} else {
			parse_scalar(rest)?
		};
		entries.push((key.to_owned(), value));
	}
	Ok(Yaml::Map(entries))
}

fn parse_block_list(lines: &[&str]) -> Result<Yaml, String> {
	let item_indent = indent_of(lines[0]);
	let mut items = Vec::new();
	let mut i = 0;
	while i < lines.len() {
		let line = lines[i];
		let trimmed = line.trim_start_matches(' ');
		if indent_of(line) != item_indent || !(trimmed.starts_with("- ") || trimmed == "-") {
			return Err("expected a block list entry".to_owned());
		}
		let first = trimmed[1..].trim();
		i += 1;
		if let Some((key, rest)) = split_key(first) {
			let mut map = vec![(key.to_owned(), parse_scalar(rest)?)];
			let field_indent = item_indent + 2;
			while i < lines.len() && indent_of(lines[i]) > item_indent {
				if indent_of(lines[i]) != field_indent {
					return Err("unexpected indentation in a block mapping".to_owned());
				}
				let Some((key, rest)) = split_key(lines[i].trim()) else {
					return Err("expected a key in a block mapping".to_owned());
				};
				if map.iter().any(|(k, _)| k == key) {
					return Err(format!("duplicate mapping key \"{key}\""));
				}
				map.push((key.to_owned(), parse_scalar(rest)?));
				i += 1;
			}
			items.push(Yaml::Map(map));
		} else {
			items.push(parse_scalar(first)?);
		}
	}
	Ok(Yaml::List(items))
}

const ALLOWED_KEYS: [&str; 15] = [
	"id",
	"country",
	"title",
	"topics",
	"entityKinds",
	"taxYears",
	"grade",
	"verifiedOn",
	"recheckBy",
	"perimeter",
	"needsEvidence",
	"announced",
	"keywords",
	"skill",
	"sources",
];

const REQUIRED_KEYS: [&str; 14] = [
	"id",
	"country",
	"title",
	"topics",
	"entityKinds",
	"taxYears",
	"grade",
	"verifiedOn",
	"recheckBy",
	"perimeter",
	"needsEvidence",
	"announced",
	"keywords",
	"sources",
];

struct FrontMatter<'a> {
	map: &'a Yaml,
	path: &'a str,
	card_id: Option<String>,
}

impl FrontMatter<'_> {
	fn error(&self, message: impl Into<String>) -> KnowledgeFormatError {
		KnowledgeFormatError {
			message: message.into(),
			card_id: self.card_id.clone(),
			path: Some(self.path.to_owned()),
		}
	}

	fn string(&self, key: &str) -> Result<String, KnowledgeFormatError> {
		match self.map.get(key) {
			Some(Yaml::Str(value)) if !value.trim().is_empty() => Ok(value.trim().to_owned()),
			_ => Err(self.error(format!("front matter key \"{key}\" must be a non-empty string"))),
		}
	}

	fn list(&self, key: &str) -> Result<&[Yaml], KnowledgeFormatError> {
		match self.map.get(key) {
			Some(Yaml::List(items)) => Ok(items),
			_ => Err(self.error(format!("front matter key \"{key}\" must be a list"))),
		}
	}

	fn string_list(&self, key: &str) -> Result<Vec<String>, KnowledgeFormatError> {
		self.list(key)?
			.iter()
			.map(|item| match item {
				Yaml::Str(value) if !value.trim().is_empty() => Ok(value.trim().to_owned()),
				_ => Err(self.error(format!("front matter key \"{key}\" must hold non-empty strings"))),
			})
			.collect()
	}

	fn entity_kinds(&self, key: &str) -> Result<Vec<String>, KnowledgeFormatError> {
		self.list(key)?
			.iter()
			.map(|item| match item {
				Yaml::Str(value) if ENTITY_KINDS.contains(&value.as_str()) => Ok(value.clone()),
				_ => Err(self.error(format!(
					"front matter key \"{key}\" must hold individual, soleTrader or company"
				))),
			})
			.collect()
	}

	fn years(&self, key: &str) -> Result<Vec<i32>, KnowledgeFormatError> {
		self.list(key)?
			.iter()
			.map(|item| match item {
				Yaml::Int(value) => i32::try_from(*value)
					.map_err(|_| self.error(format!("front matter key \"{key}\" must hold whole years"))),
				_ => Err(self.error(format!("front matter key \"{key}\" must hold whole years"))),
			})
			.collect()
	}

	fn date(&self, key: &str) -> Result<NaiveDate, KnowledgeFormatError> {
		if let Some(Yaml::Str(value)) = self.map.get(key) {
			let day = value.get(..10).unwrap_or(value);
			if let Ok(date) = NaiveDate::parse_from_str(day, "%Y-%m-%d") {
				return Ok(date);
			}
		}
		Err(self.error(format!("front matter key \"{key}\" must be an ISO 8601 date")))
	}

	fn flag(&self, key: &str) -> Result<bool, KnowledgeFormatError> {
		match self.map.get(key) {
			Some(Yaml::Bool(value)) => Ok(*value),
			_ => Err(self.error(format!("front matter key \"{key}\" must be true or false"))),
		}
	}

	fn grade(&self, key: &str) -> Result<Grade, KnowledgeFormatError> {
		let Some(Yaml::Str(value)) = self.map.get(key) else {
			return Err(self.error(format!("front matter key \"{key}\" must be a grade name")));
		};
		Grade::named(value).ok_or_else(|| {
			self.error(format!(
				"front matter key \"{key}\" must be one of primary, secondary, inferred"
			))
		})
	}

	fn perimeter(&self, key: &str) -> Result<KnowledgePerimeter, KnowledgeFormatError> {
		let Some(Yaml::Str(value)) = self.map.get(key) else {
			return Err(self.error(format!("front matter key \"{key}\" must be a perimeter name")));
		};
		KnowledgePerimeter::named(value).ok_or_else(|| {
			self.error(format!(
				"front matter key \"{key}\" must be one of general, taxIllustration, signpostOnly"
			))
		})
	}

	fn sources(&self) -> Result<Vec<CardSource>, KnowledgeFormatError> {
		let items = match self.map.get("sources") {
			Some(Yaml::List(items)) if !items.is_empty() => items,
			_ => return Err(self.error("front matter key \"sources\" must hold at least one source")),
		};
		let mut sources = Vec::new();
		for entry in items {
			if !matches!(entry, Yaml::Map(_)) {
				return Err(self.error("front matter key \"sources\" must hold mappings with title, url and grade"));
			}
			let title = match entry.get("title") {
				Some(Yaml::Str(title)) if !title.trim().is_empty() => title.trim().to_owned(),
				_ => return Err(self.error("a source needs a non-empty title")),
			};
			let Some(Yaml::Str(url)) = entry.get("url") else {
				return Err(self.error(format!("source \"{title}\" needs a url")));
			};
			if url::Url::parse(url).map(|u| u.scheme() != "https").unwrap_or(true) {
				return Err(self.error(format!("source \"{title}\" needs an https url")));
			}
			let Some(Yaml::Str(grade)) = entry.get("grade") else {
				return Err(self.error(format!("source \"{title}\" needs a grade")));
			};
			let Some(grade) = Grade::named(grade) else {
				return Err(self.error(format!(
					"source \"{title}\" needs a grade of primary, secondary or inferred"
				)));
			};
			sources.push(CardSource {
				title,
				url: url.clone(),
				grade,
			});
		}
		Ok(sources)
	}

	fn check_keys(&self) -> Result<(), KnowledgeFormatError> {
		let Yaml::Map(entries) = self.map else {
			return Err(self.error("the front matter must be a YAML mapping"));
		};
		for (key, _) in entries {
			if !ALLOWED_KEYS.contains(&key.as_str()) {
				return Err(self.error(format!("unknown front matter key \"{key}\"")));
			}
		}
		for key in REQUIRED_KEYS {
			if !entries.iter().any(|(k, _)| k == key) {
				return Err(self.error(format!("missing front matter key \"{key}\"")));
			}
		}
		Ok(())
	}

	fn read(&mut self, body: String) -> Result<KnowledgeCard, KnowledgeFormatError> {
		let id = self.string("id")?;
		self.card_id = Some(id.clone());
		self.check_keys()?;
		Ok(KnowledgeCard {
			id,
			country_code: self.string("country")?,
			title: self.string("title")?,
			topics: self.string_list("topics")?,
			entity_kinds: self.entity_kinds("entityKinds")?,
			tax_years: self.years("taxYears")?,
			grade: self.grade("grade")?,
			verified_on: self.date("verifiedOn")?,
			recheck_by: self.date("recheckBy")?,
			perimeter: self.perimeter("perimeter")?,
			needs_evidence: self.flag("needsEvidence")?,
			announced: self.flag("announced")?,
			keywords: self.string_list("keywords")?,
			skill: match self.map.get("skill") {
				Some(_) => Some(self.string("skill")?),
				None => None,
			},
			sources: self.sources()?,
			body,
		})
	}
}

/// Parses one card file's text.
///
/// # Errors
///
/// A [`KnowledgeFormatError`] naming `path` and, once the id is readable,
/// the card.
pub fn parse_card_markdown(contents: &str, path: &str) -> Result<KnowledgeCard, KnowledgeFormatError> {
	let at_path = |message: &str| KnowledgeFormatError {
		message: message.to_owned(),
		card_id: None,
		path: Some(path.to_owned()),
	};
	let lines: Vec<&str> = contents.trim().lines().collect();
	if lines.first() != Some(&"---") {
		return Err(at_path("a card file starts with a --- front matter block"));
	}
	let Some(close) = lines.iter().skip(1).position(|l| *l == "---").map(|p| p + 1) else {
		return Err(at_path("the front matter block is not closed with a --- line"));
	};
	let front_matter = lines[1..close].join("\n");
	let body = lines[close + 1..].join("\n").trim().to_owned();
	let map = parse_front_matter(&front_matter)
		.map_err(|e| at_path(&format!("the front matter is not valid YAML: {e}")))?;
	FrontMatter {
		map: &map,
		path,
		card_id: None,
	}
	.read(body)
}

/// Counts whitespace-separated words.
#[must_use]
pub fn count_words(text: &str) -> usize {
	text.split_whitespace().count()
}

/// Checks `cards` against every format rule, including that every
/// `{{figure:id}}` placeholder exists in the country pack for each listed
/// tax year. An empty result means every card is valid.
#[must_use]
pub fn validate_cards(cards: &[KnowledgeCard]) -> Vec<KnowledgeCardIssue> {
	let mut issues = Vec::new();
	let mut seen = HashSet::new();
	for card in cards {
		let mut fail = |rule: String| {
			issues.push(KnowledgeCardIssue {
				card_id: card.id.clone(),
				rule,
			});
		};
		let prefix = if card.is_universal() {
			"universal-".to_owned()
		} else {
			format!("{}-", card.country_code.to_lowercase())
		};
		if card.id.chars().count() > MAX_CARD_ID_LENGTH {
			fail(format!("the id is longer than {MAX_CARD_ID_LENGTH} characters"));
		}
		if !CARD_ID.is_match(&card.id) {
			fail("the id is not lower-case kebab case".to_owned());
		}
		if !card.id.starts_with(&prefix) {
			fail(format!("an id for country {} starts with \"{prefix}\"", card.country_code));
		}
		if !seen.insert(card.id.clone()) {
			fail("the id is used twice".to_owned());
		}
		let pack = Jurisdiction::from_country_code(&card.country_code);
		if !card.is_universal() && jurisdiction::country(&card.country_code).is_none() {
			fail(format!("country must be a known country or \"{UNIVERSAL_COUNTRY_CODE}\""));
		}
		if card.recheck_by < card.verified_on {
			fail("recheckBy is before verifiedOn".to_owned());
		}
		if card.topics.is_empty() {
			fail("the card needs at least one topic".to_owned());
		}
		if card.keywords.is_empty() {
			fail("the card needs at least one keyword".to_owned());
		}
		if card.sources.is_empty() {
			fail("the card needs at least one source".to_owned());
		}
		for source in &card.sources {
			let parsed = url::Url::parse(&source.url).ok();
			let shaped = parsed.as_ref().is_some_and(|u| {
				let after_host = source.url.split_once("://").map_or("", |(_, rest)| rest);
				u.scheme() == "https" && u.host_str().is_some_and(|h| !h.is_empty()) && after_host.contains('/')
			});
			if !shaped {
				fail(format!("source \"{}\" is not an https://host/path URL", source.title));
			}
			if parsed.as_ref().is_some_and(|u| u.query().is_some() || u.fragment().is_some()) {
				fail(format!(
					"source \"{}\" carries a query or fragment; cite the page without one",
					source.title
				));
			}
		}
		let words = count_words(&card.body);
		if words > MAX_CARD_BODY_WORDS {
			fail(format!("the body is {words} words; at most {MAX_CARD_BODY_WORDS}"));
		}
		for (shown, pattern) in FORBIDDEN_WORDING.iter() {
			if pattern.is_match(&card.title) {
				fail(format!("the title uses the forbidden wording \"{shown}\""));
			}
			if pattern.is_match(&card.body) {
				fail(format!("the body uses the forbidden wording \"{shown}\""));
			}
		}
		let lower_title = card.title.to_lowercase();
		for verb in FORBIDDEN_TITLE_STARTS {
			if lower_title.starts_with(&format!("{verb} ")) {
				fail(format!("the title starts with the imperative \"{verb}\""));
			}
		}
		if card.grade != Grade::Primary && !card.body.contains(card.grade.name()) {
			fail(format!("a {} card must say so in its body", card.grade.name()));
		}
		let Some(pack) = pack else {
			if card.body.contains("{{") {
				fail(
					"a card without a rule pack writes facts out with their source; it carries no figure or taxYear placeholder"
						.to_owned(),
				);
			}
			continue;
		};
		for captures in PLACEHOLDER.captures_iter(&card.body) {
			let token = &captures[1];
			let figure_id = FIGURE_TOKEN.captures(token).map(|c| c[1].to_owned());
			if token != "taxYear" && figure_id.is_none() {
				fail(format!("unknown placeholder {{{token}}}"));
				continue;
			}
			let Some(figure_id) = figure_id else { continue };
			for year in &card.tax_years {
				let Some(figures) = pack.figures(*year) else {
					let known: Vec<String> = pack.supported_start_years().iter().map(ToString::to_string).collect();
					fail(format!(
						"tax year {year} is not in the {} pack (known years: {})",
						card.country_code,
						known.join(", ")
					));
					continue;
				};
				if !figures.iter().any(|f| f.id == figure_id) {
					fail(format!(
						"figure {figure_id} is not in the {} pack for the year starting {year}",
						card.country_code
					));
				}
			}
		}
	}
	issues
}

/// Resolves a card's `{{figure:id}}` and `{{taxYear}}` placeholders for the
/// tax year starting in `start_year`. A placeholder-free body comes back
/// unchanged, with or without a pack.
///
/// # Errors
///
/// A [`KnowledgeFormatError`] naming the card when a placeholder needs an
/// unavailable pack, year or figure.
pub fn resolve_card_body(card: &KnowledgeCard, start_year: i32) -> Result<String, KnowledgeFormatError> {
	if !card.body.contains("{{") {
		return Ok(card.body.clone());
	}
	let error = |message: String| KnowledgeFormatError {
		message,
		card_id: Some(card.id.clone()),
		path: None,
	};
	let Some(pack) = Jurisdiction::from_country_code(&card.country_code) else {
		return Err(error(format!("country {} has no pack", card.country_code)));
	};
	let (Some(figures), Ok(year)) = (pack.figures(start_year), pack.tax_year(start_year)) else {
		return Err(error(format!(
			"no {} rules for the year starting {start_year}",
			pack.country_code()
		)));
	};
	let mut out = String::with_capacity(card.body.len());
	let mut last = 0;
	for captures in PLACEHOLDER.captures_iter(&card.body) {
		let whole = captures.get(0).expect("whole match");
		out.push_str(&card.body[last..whole.start()]);
		last = whole.end();
		let token = &captures[1];
		if token == "taxYear" {
			out.push_str(&year.label);
			continue;
		}
		let Some(figure_id) = FIGURE_TOKEN.captures(token).map(|c| c[1].to_owned()) else {
			return Err(error(format!("unknown placeholder {{{token}}}")));
		};
		let Some(figure) = figures.iter().find(|f| f.id == figure_id) else {
			return Err(error(format!(
				"figure {figure_id} is not in the {} pack for the year starting {start_year}",
				pack.country_code()
			)));
		};
		out.push_str(&format_figure(figure.value, figure.unit, pack));
	}
	out.push_str(&card.body[last..]);
	Ok(out)
}

fn format_figure(value: i64, unit: FigureUnit, pack: Jurisdiction) -> String {
	match unit {
		FigureUnit::CurrencyMinor => format!("{}{}", pack.currency_symbol(), format_major(value)),
		FigureUnit::RateBasisPoints => format!("{}%", with_fraction(value / 100, value % 100)),
		FigureUnit::Percent => format!("{}%", with_fraction(value, 0)),
		FigureUnit::Count => value.to_string(),
	}
}

/// Minor units in the currency's written form: 1257000 is `12,570`.
fn format_major(minor: i64) -> String {
	let major = (minor / 100).to_string();
	let fraction = minor % 100;
	let mut grouped = String::new();
	for (i, c) in major.chars().enumerate() {
		if i > 0 && (major.len() - i) % 3 == 0 {
			grouped.push(',');
		}
		grouped.push(c);
	}
	if fraction == 0 {
		grouped
	} else {
		format!("{grouped}.{fraction:02}")
	}
}

fn with_fraction(whole: i64, fraction: i64) -> String {
	if fraction == 0 {
		whole.to_string()
	} else {
		format!("{whole}.{fraction:02}")
	}
}

/// Every shipped card, parsed once from the embedded Markdown.
///
/// # Panics
///
/// When a shipped card breaks the format; the corpus test catches that
/// before release.
pub static SHIPPED_CARDS: LazyLock<Vec<KnowledgeCard>> = LazyLock::new(|| {
	crate::mcp::knowledge::CARDS
		.iter()
		.map(|card| parse_card_markdown(card.markdown, card.uri).unwrap_or_else(|e| panic!("{e}")))
		.collect()
});

static CARDS_BY_ID: LazyLock<HashMap<&'static str, &'static KnowledgeCard>> =
	LazyLock::new(|| SHIPPED_CARDS.iter().map(|card| (card.id.as_str(), card)).collect());

/// The shipped card with `id`.
#[must_use]
pub fn shipped_card(id: &str) -> Option<&'static KnowledgeCard> {
	CARDS_BY_ID.get(id).copied()
}

/// One search hit: a card and its BM25 score.
#[derive(Clone, Debug)]
pub struct SearchHit<'a> {
	pub card: &'a KnowledgeCard,
	pub score: f64,
}

/// The filters and limits of one search; `None` filters nothing.
#[derive(Clone, Debug)]
pub struct SearchOptions<'a> {
	pub country: Option<&'a str>,
	pub tax_year: Option<i32>,
	pub entity_kind: Option<&'a str>,
	pub limit: usize,
	pub minimum_score_ratio: f64,
}

impl Default for SearchOptions<'_> {
	fn default() -> Self {
		Self {
			country: None,
			tax_year: None,
			entity_kind: None,
			limit: DEFAULT_SEARCH_LIMIT,
			minimum_score_ratio: DEFAULT_MINIMUM_SCORE_RATIO,
		}
	}
}

struct IndexedCard {
	card: KnowledgeCard,
	term_counts: HashMap<String, u32>,
	length: u32,
}

/// The BM25 lexical index over knowledge cards.
///
/// Filters cut the corpus to the requested country and the universal set,
/// then to cards whose years contain the requested year and whose kinds
/// contain the entity's kind, before scoring.
pub struct KnowledgeIndex {
	documents: Vec<IndexedCard>,
	document_frequency: HashMap<String, u32>,
	average_length: f64,
}

impl KnowledgeIndex {
	#[must_use]
	pub fn new(cards: Vec<KnowledgeCard>) -> Self {
		let mut documents = Vec::new();
		let mut document_frequency: HashMap<String, u32> = HashMap::new();
		for card in cards {
			let term_counts = weighted_term_counts(&card);
			for term in term_counts.keys() {
				*document_frequency.entry(term.clone()).or_default() += 1;
			}
			let length = term_counts.values().sum();
			documents.push(IndexedCard {
				card,
				term_counts,
				length,
			});
		}
		let total: u64 = documents.iter().map(|d| u64::from(d.length)).sum();
		#[allow(clippy::cast_precision_loss)]
		let average_length = if documents.is_empty() {
			1.0
		} else {
			total as f64 / documents.len() as f64
		};
		Self {
			documents,
			document_frequency,
			average_length,
		}
	}

	/// The cards matching the filters, ranked by BM25 against `query`, best
	/// first (ties by id), at most `limit`, each above the minimum score.
	#[must_use]
	pub fn search(&self, query: &str, options: &SearchOptions<'_>) -> Vec<SearchHit<'_>> {
		let tokens = tokenize(query);
		if tokens.is_empty() {
			return Vec::new();
		}
		let mut weights: BTreeMap<String, f64> = BTreeMap::new();
		for term in tokens {
			if self.document_frequency.contains_key(&term) {
				let idf = self.inverse_document_frequency(&term);
				weights.insert(term, idf);
			}
		}
		let full: f64 = weights.values().sum();
		if full <= 0.0 {
			return Vec::new();
		}
		let minimum = options.minimum_score_ratio * full;
		let mut hits: Vec<SearchHit<'_>> = self
			.documents
			.iter()
			.filter(|d| matches_filters(&d.card, options.country, options.tax_year, options.entity_kind))
			.filter_map(|d| {
				let score = self.score(d, &weights);
				(score >= minimum).then_some(SearchHit { card: &d.card, score })
			})
			.collect();
		hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.card.id.cmp(&b.card.id)));
		hits.truncate(options.limit);
		hits
	}

	/// Every card matching the filters, in id order: the brief lists these
	/// so the model can read a card by id.
	#[must_use]
	pub fn cards_for(&self, country: Option<&str>, tax_year: Option<i32>, entity_kind: Option<&str>) -> Vec<&KnowledgeCard> {
		let mut cards: Vec<&KnowledgeCard> = self
			.documents
			.iter()
			.filter(|d| matches_filters(&d.card, country, tax_year, entity_kind))
			.map(|d| &d.card)
			.collect();
		cards.sort_by(|a, b| a.id.cmp(&b.id));
		cards
	}

	fn inverse_document_frequency(&self, term: &str) -> f64 {
		let df = f64::from(self.document_frequency.get(term).copied().unwrap_or(0));
		#[allow(clippy::cast_precision_loss)]
		let n = self.documents.len() as f64;
		(1.0 + (n - df + 0.5) / (df + 0.5)).ln()
	}

	fn score(&self, document: &IndexedCard, weights: &BTreeMap<String, f64>) -> f64 {
		let normaliser = K1 * (1.0 - B + B * f64::from(document.length) / self.average_length);
		let mut score = 0.0;
		for (term, idf) in weights {
			let Some(tf) = document.term_counts.get(term) else { continue };
			let tf = f64::from(*tf);
			score += idf * tf * (K1 + 1.0) / (tf + normaliser);
		}
		score
	}
}

/// The index over every shipped card, built once on first use.
pub static SHIPPED_INDEX: LazyLock<KnowledgeIndex> = LazyLock::new(|| KnowledgeIndex::new(SHIPPED_CARDS.clone()));

fn weighted_term_counts(card: &KnowledgeCard) -> HashMap<String, u32> {
	let mut counts: HashMap<String, u32> = HashMap::new();
	let mut count = |text: &str, weight: u32| {
		for token in tokenize(text) {
			*counts.entry(token).or_default() += weight;
		}
	};
	count(&card.title, TITLE_MATCH_WEIGHT);
	for keyword in &card.keywords {
		count(keyword, KEYWORD_MATCH_WEIGHT);
	}
	count(&card.body, BODY_MATCH_WEIGHT);
	counts
}

fn matches_filters(card: &KnowledgeCard, country: Option<&str>, tax_year: Option<i32>, entity_kind: Option<&str>) -> bool {
	if let Some(country) = country
		&& card.country_code != country
		&& !card.is_universal()
	{
		return false;
	}
	if let Some(year) = tax_year
		&& !card.tax_years.is_empty()
		&& !card.tax_years.contains(&year)
	{
		return false;
	}
	if let Some(kind) = entity_kind
		&& !card.entity_kinds.is_empty()
		&& !card.entity_kinds.iter().any(|k| k == card_entity_kind(kind))
	{
		return false;
	}
	true
}

/// Lower-case, accent-folded letters and digits with the small English
/// suffix rule. Both sides of a match go through this function.
#[must_use]
pub fn tokenize(text: &str) -> Vec<String> {
	let folded = fold_accents(&text.to_lowercase());
	TOKEN.find_iter(&folded).map(|m| stem(m.as_str())).collect()
}

fn fold_accents(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for c in text.chars() {
		if c.is_ascii() {
			out.push(c);
			continue;
		}
		out.push_str(match c {
			'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
			'æ' => "ae",
			'ç' | 'ć' | 'ĉ' | 'č' => "c",
			'ď' | 'ð' | 'đ' => "d",
			'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
			'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
			'ĥ' => "h",
			'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
			'ĵ' => "j",
			'ķ' => "k",
			'ĺ' | 'ļ' | 'ł' => "l",
			'ñ' | 'ń' | 'ņ' | 'ň' => "n",
			'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
			'œ' => "oe",
			'ŕ' | 'ř' => "r",
			'ß' => "ss",
			'ś' | 'ŝ' | 'ş' | 'š' => "s",
			'ţ' | 'ť' => "t",
			'þ' => "th",
			'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
			'ŵ' => "w",
			'ý' | 'ÿ' | 'ŷ' => "y",
			'ź' | 'ż' | 'ž' => "z",
			_ => " ",
		});
	}
	out
}

/// Plural and -ing/-ed suffix rule; a word keeps at least three characters.
fn stem(word: &str) -> String {
	let mut s = word.to_owned();
	let n = s.len();
	if n >= 5 && s.ends_with("sses") {
		s.truncate(n - 2);
	} else if n >= 5 && s.ends_with("ies") {
		s.truncate(n - 3);
		s.push('y');
	} else if n >= 5 && s.ends_with("es") && matches!(s.as_bytes()[n - 3], b'x' | b'z' | b's' | b'h') {
		s.truncate(n - 2);
	} else if n >= 4 && s.ends_with('s') && !s.ends_with("ss") && !s.ends_with("us") && !s.ends_with("is") {
		s.truncate(n - 1);
	}
	let n = s.len();
	if n >= 6 && s.ends_with("ing") {
		s.truncate(n - 3);
		drop_doubled_consonant(&mut s);
	} else if n >= 5 && s.ends_with("ed") {
		s.truncate(n - 2);
		drop_doubled_consonant(&mut s);
	}
	s
}

/// `planned` stems to `plann`, which folds back to `plan`; `ll`, `ss`, `ff`
/// and `zz` are not doubled from a suffix.
fn drop_doubled_consonant(stem: &mut String) {
	let bytes = stem.as_bytes();
	let n = bytes.len();
	if n >= 2 && bytes[n - 1] == bytes[n - 2] && !matches!(bytes[n - 1], b'l' | b's' | b'f' | b'z') {
		stem.truncate(n - 1);
	}
}

/// The JSON of one card in a `search_knowledge` result, its placeholders
/// resolved for `year`.
#[must_use]
pub fn card_json(card: &KnowledgeCard, year: i32) -> Value {
	// A shipped card always resolves for the years it lists; a year it does
	// not list keeps the raw text out of the reply rather than failing the
	// turn, so the placeholder never reaches the model.
	let body = resolve_card_body(card, year).unwrap_or_else(|_| PLACEHOLDER.replace_all(&card.body, "(not available for this year)").into_owned());
	let mut out = Map::new();
	out.insert("id".into(), json!(card.id));
	out.insert("citeAs".into(), json!(card.cite_as()));
	out.insert("title".into(), json!(card.title));
	if let Some(skill) = &card.skill {
		out.insert("skill".into(), json!(skill));
	}
	out.insert("grade".into(), json!(card.grade.name()));
	out.insert("verifiedOn".into(), json!(card.verified_on.format("%Y-%m-%d").to_string()));
	out.insert("perimeter".into(), json!(card.perimeter.name()));
	out.insert("needsEvidence".into(), json!(card.needs_evidence));
	out.insert("announced".into(), json!(card.announced));
	out.insert("body".into(), json!(body));
	out.insert(
		"sources".into(),
		Value::Array(
			card.sources
				.iter()
				.map(|s| json!({"title": s.title, "url": s.url, "grade": s.grade.name()}))
				.collect(),
		),
	);
	Value::Object(out)
}

/// The `search_knowledge` tool result for `entity`: cards read by id first
/// (up to four, bypassing the filters so a card named in the brief always
/// opens), then query hits, at most four cards, with the guidance block.
///
/// # Errors
///
/// `TaxRulesUnavailableException` when no tax year resolves for the entity.
pub fn search_knowledge_result(
	entity: &EntityShape<'_>,
	args: &Value,
	now: chrono::DateTime<chrono::Utc>,
) -> Result<Value, crate::api::codec::ApiError> {
	let query = optional_string(args, "query").unwrap_or_default();
	let ids = string_list(args, "ids");
	let entity_country = entity.country_code.to_uppercase();
	let requested = optional_string(args, "country").map_or_else(|| entity_country.clone(), |c| c.to_uppercase());
	// Until someone has said where the budget pays tax there is no border to
	// cross: the guidance block says to ask instead.
	let cross_border = !entity_country.is_empty() && requested != entity_country;
	let year = match optional_int(args, "taxYear") {
		Some(year) => year,
		None => jurisdiction::start_year_for(entity, now)?,
	};
	let mut collected: Vec<&KnowledgeCard> = Vec::new();
	for id in ids.iter().take(4) {
		if let Some(card) = shipped_card(id)
			&& !collected.iter().any(|c| c.id == card.id)
		{
			collected.push(card);
		}
	}
	if !query.trim().is_empty() {
		let options = SearchOptions {
			country: Some(&requested),
			tax_year: Some(year),
			entity_kind: Some(entity.kind),
			..SearchOptions::default()
		};
		for hit in SHIPPED_INDEX.search(&query, &options) {
			if !collected.iter().any(|c| c.id == hit.card.id) {
				collected.push(hit.card);
			}
			if collected.len() >= 4 {
				break;
			}
		}
	}
	let cards: Vec<Value> = collected.iter().take(4).map(|c| card_json(c, year)).collect();
	let block = guidance::block(
		entity.country_code,
		guidance::rules_version_for(entity.country_code, year).as_deref(),
		None,
		cross_border,
	);
	Ok(json!({"cards": cards, "guidance": block}))
}

fn optional_string(args: &Value, key: &str) -> Option<String> {
	args.get(key)?.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn optional_int(args: &Value, key: &str) -> Option<i32> {
	let value = args.get(key)?;
	if let Some(n) = value.as_i64() {
		return i32::try_from(n).ok();
	}
	let f = value.as_f64()?;
	#[allow(clippy::cast_possible_truncation)]
	(f.fract() == 0.0 && f.abs() < f64::from(i32::MAX)).then_some(f as i32)
}

fn string_list(args: &Value, key: &str) -> Vec<String> {
	args.get(key)
		.and_then(Value::as_array)
		.map(|items| {
			items
				.iter()
				.filter_map(Value::as_str)
				.map(str::trim)
				.filter(|s| !s.is_empty())
				.map(str::to_owned)
				.collect()
		})
		.unwrap_or_default()
}
