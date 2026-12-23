//! The keys a conversation's tool results make citable, and the pass that
//! resolves a reply against them.
//!
//! A key resolves only when a tool result in the conversation carried it: a
//! knowledge card's `citeAs`, or the top-level `citeAs` of a tax tool result
//! such as `report-2026`. A real card id the model never retrieved is
//! unknown, exactly like a key it invented.
//!
//! The catalogue is pure. The caller feeds it every stored tool result and
//! each new one as it arrives, so resolution reads what was stored and does
//! not depend on how the prompt was compacted.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use serde_json::Map;
use serde_json::Value;
use url::Url;

/// One source behind a citation key, as it is stored with the message and
/// shown in the app's sources sheet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CitationSource {
	/// The key the model wrote as `[^key]`.
	pub key: String,
	pub title: String,
	pub url: String,
	/// The host that publishes the source, without a leading `www.`.
	pub authority: String,
	/// When the source was last checked, `YYYY-MM-DD`.
	pub verified_on: Option<String>,
	/// `primary`, `secondary` or `inferred`.
	pub grade: String,
	/// True when the source describes a rule that is not yet law.
	pub announced: bool,
}

/// The outcome of resolving the citation keys in one reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CitationResolution {
	/// The reply with every key that could not be resolved removed.
	pub text: String,
	/// The sources of the resolved keys, in order of first appearance.
	pub sources: Vec<CitationSource>,
	/// How many unresolved keys were removed. Log the count, never the keys.
	pub stripped_count: usize,
	/// Whether a resolved key makes the country's disclaimer apply.
	pub touches_tax_or_investment: bool,
}

#[derive(Clone, Debug)]
struct CitableKey {
	sources: Vec<CitationSource>,
	touches_tax_or_investment: bool,
}

static MARKER: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(r"[ \t]*\[\^([A-Za-z0-9][A-Za-z0-9_-]*)\]").expect("marker"));

/// A footnote's own line, `[^key]: Title`. The app lists the sources of a
/// reply itself, and without its marker the line would be a stray title.
static FOOTNOTE: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(r"(?m)^[ \t]*\[\^[^\]\r\n]+\]:[^\n]*(?:\n|\z)").expect("footnote"));

/// The citable keys of one conversation.
#[derive(Clone, Debug, Default)]
pub struct CitationCatalogue {
	keys: HashMap<String, CitableKey>,
	/// Keys in the order they were first registered.
	order: Vec<String>,
}

impl CitationCatalogue {
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	/// The keys that can currently be cited, in the order they were first
	/// registered.
	#[must_use]
	pub fn keys(&self) -> Vec<String> {
		self.order.clone()
	}

	fn insert(&mut self, key: &str, citable: CitableKey) {
		if !self.keys.contains_key(key) {
			self.order.push(key.to_owned());
		}
		self.keys.insert(key.to_owned(), citable);
	}

	/// Registers the keys that `tool_output`, a tool result's JSON, carries.
	///
	/// Only the top level counts, so text a user typed into a memo can never
	/// mint a key. Output that is not a JSON object registers nothing.
	pub fn add_tool_result(&mut self, tool_output: &str) {
		let Ok(Value::Object(decoded)) = serde_json::from_str::<Value>(tool_output) else {
			return;
		};
		if let Some(cards) = decoded.get("cards").and_then(Value::as_array) {
			for card in cards {
				if let Some(card) = card.as_object() {
					self.add_card(card);
				}
			}
		}
		self.add_report(&decoded);
	}

	/// The keys `tool_output` makes citable, in the order the catalogue
	/// would register them, without mutating `self`.
	#[must_use]
	pub fn keys_of(tool_output: &str) -> Vec<String> {
		let mut catalogue = Self::new();
		catalogue.add_tool_result(tool_output);
		catalogue.keys()
	}

	/// Removes footnotes and every key of `text` that is not in the
	/// catalogue, and returns the sources of the keys that remain.
	#[must_use]
	pub fn resolve(&self, text: &str) -> CitationResolution {
		let without = FOOTNOTE.replace_all(text, "");
		let text = if without.len() < text.len() { without.trim_end() } else { text };
		let mut resolved: Vec<String> = Vec::new();
		let mut stripped = 0;
		let mut out = String::with_capacity(text.len());
		let mut last = 0;
		for caps in MARKER.captures_iter(text) {
			let whole = caps.get(0).expect("match");
			let key = &caps[1];
			out.push_str(&text[last..whole.start()]);
			if self.keys.contains_key(key) {
				if !resolved.iter().any(|k| k == key) {
					resolved.push(key.to_owned());
				}
				out.push_str(whole.as_str());
			} else {
				stripped += 1;
				out.push_str(gap_after_stripped_marker(text, whole.as_str(), whole.end()));
			}
			last = whole.end();
		}
		out.push_str(&text[last..]);
		CitationResolution {
			text: out,
			sources: resolved
				.iter()
				.flat_map(|k| self.keys[k].sources.iter().cloned())
				.collect(),
			stripped_count: stripped,
			touches_tax_or_investment: resolved
				.iter()
				.any(|k| self.keys[k].touches_tax_or_investment),
		}
	}

	fn add_card(&mut self, card: &Map<String, Value>) {
		let Some(key) = card.get("citeAs").and_then(Value::as_str).filter(|k| !k.is_empty()) else {
			return;
		};
		let verified_on = parse_date(card.get("verifiedOn"));
		let announced = card.get("announced") == Some(&Value::Bool(true));
		let mut sources = Vec::new();
		for raw in card
			.get("sources")
			.and_then(Value::as_array)
			.into_iter()
			.flatten()
		{
			let Some(raw) = raw.as_object() else { continue };
			let Some(url) = raw.get("url").and_then(Value::as_str).filter(|u| !u.is_empty()) else {
				continue;
			};
			let title = raw
				.get("title")
				.and_then(Value::as_str)
				.filter(|t| !t.is_empty())
				.unwrap_or(url);
			sources.push(CitationSource {
				key: key.to_owned(),
				title: title.to_owned(),
				url: url.to_owned(),
				authority: authority_of(url),
				verified_on: verified_on.clone(),
				grade: grade_of(raw.get("grade"))
					.or_else(|| grade_of(card.get("grade")))
					.unwrap_or("primary")
					.to_owned(),
				announced,
			});
		}
		// A card with no source behind it has nothing to show, so it cannot
		// be cited.
		if sources.is_empty() {
			return;
		}
		let perimeter = card.get("perimeter").and_then(Value::as_str);
		self.insert(
			key,
			CitableKey {
				sources,
				touches_tax_or_investment: perimeter != Some("general"),
			},
		);
	}

	/// A tax report or summary names itself with `citeAs` and lists the
	/// authority pages it used in `sources`.
	fn add_report(&mut self, result: &Map<String, Value>) {
		let Some(key) = result.get("citeAs").and_then(Value::as_str).filter(|k| !k.is_empty()) else {
			return;
		};
		let Some(raw_sources) = result.get("sources").and_then(Value::as_array) else {
			return;
		};
		let verified_on = parse_date(result.get("rulesVerifiedOn"));
		let label = report_label(key, result);
		// Insertion order matters: sources keep the order they first appear.
		let mut order: Vec<String> = Vec::new();
		let mut by_url: BTreeMap<String, CitationSource> = BTreeMap::new();
		for raw in raw_sources {
			let Some(url) = raw.as_str().filter(|u| !u.is_empty()) else { continue };
			let authority = authority_of(url);
			if !by_url.contains_key(url) {
				order.push(url.to_owned());
			}
			by_url.insert(
				url.to_owned(),
				CitationSource {
					key: key.to_owned(),
					title: format!("{label}: {authority}"),
					url: url.to_owned(),
					authority,
					verified_on: verified_on.clone(),
					grade: "primary".to_owned(),
					announced: false,
				},
			);
		}
		// A figure the report quotes from a weaker source lowers the grade
		// of that page, so the sources sheet never shows a secondary figure
		// as primary.
		for raw in result
			.get("figures")
			.and_then(Value::as_array)
			.into_iter()
			.flatten()
		{
			let Some(raw) = raw.as_object() else { continue };
			let Some(url) = raw.get("source").and_then(Value::as_str).filter(|u| !u.is_empty()) else {
				continue;
			};
			let Some(grade) = grade_of(raw.get("grade")) else { continue };
			match by_url.get_mut(url) {
				None => {
					let authority = authority_of(url);
					order.push(url.to_owned());
					by_url.insert(
						url.to_owned(),
						CitationSource {
							key: key.to_owned(),
							title: format!("{label}: {authority}"),
							url: url.to_owned(),
							authority,
							verified_on: parse_date(raw.get("verifiedOn")).or_else(|| verified_on.clone()),
							grade: grade.to_owned(),
							announced: false,
						},
					);
				}
				Some(existing) if grade_rank(grade) > grade_rank(&existing.grade) => {
					existing.grade = grade.to_owned();
				}
				Some(_) => {}
			}
		}
		if by_url.is_empty() {
			return;
		}
		let sources = order.iter().filter_map(|u| by_url.remove(u)).collect();
		self.insert(
			key,
			CitableKey {
				sources,
				touches_tax_or_investment: true,
			},
		);
	}
}

/// What replaces a stripped marker and the spaces before it: nothing, so
/// `claim [^x].` becomes `claim.`, or one space when a word follows, so
/// `a [^x] b` does not become `ab`.
fn gap_after_stripped_marker(input: &str, matched: &str, end: usize) -> &'static str {
	let had_space_before = matched.starts_with([' ', '\t']);
	if !had_space_before {
		return "";
	}
	match input[end..].chars().next() {
		Some(c) if c.is_ascii_alphanumeric() || !c.is_ascii() => " ",
		_ => "",
	}
}

fn report_label(key: &str, result: &Map<String, Value>) -> String {
	let kind = match key.split('-').next().unwrap_or_default() {
		"report" => "Tax report",
		"summary" => "Tax summary",
		"crypto" => "Crypto tax summary",
		_ => "Tax figures",
	};
	match result.get("yearLabel").and_then(Value::as_str) {
		Some(year) if !year.is_empty() => format!("{kind} {year}"),
		_ => kind.to_owned(),
	}
}

fn authority_of(url: &str) -> String {
	let host = Url::parse(url)
		.ok()
		.and_then(|u| u.host_str().map(str::to_owned))
		.unwrap_or_default();
	if host.is_empty() {
		return url.to_owned();
	}
	host.strip_prefix("www.").map_or(host.clone(), str::to_owned)
}

fn parse_date(value: Option<&Value>) -> Option<String> {
	let raw = value?.as_str()?;
	let date = raw.get(..10)?;
	chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
		.ok()
		.map(|d| d.format("%Y-%m-%d").to_string())
}

fn grade_of(value: Option<&Value>) -> Option<&'static str> {
	match value?.as_str()? {
		"primary" => Some("primary"),
		"secondary" => Some("secondary"),
		"inferred" => Some("inferred"),
		_ => None,
	}
}

/// Higher is weaker.
fn grade_rank(grade: &str) -> u8 {
	match grade {
		"primary" => 0,
		"secondary" => 1,
		_ => 2,
	}
}
