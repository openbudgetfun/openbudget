//! A reply split into running text and numbered citations, ready to draw.
//!
//! The server leaves a `[^key]` marker where a reply cites a source and
//! sends the sources the keys resolved to. Keys are numbered from 1 in the
//! order they first appear; a key cited again keeps its number.

use chrono::NaiveDate;
use openbudget_api::GuideCitation;

/// One source behind a citation. A key can resolve to several: a knowledge
/// card lists each of its sources, a tax report the pages it used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Source {
	/// The key the reply cites it by, as in `[^key]`.
	pub key: String,
	pub title: String,
	/// Where it lives, when the server sent an address.
	pub url: Option<String>,
	/// Who publishes it: the site without `www.`.
	pub authority: String,
	/// `secondary`, `inferred` or `background`; `primary` and grades this
	/// app does not know carry no badge.
	pub grade: Option<String>,
	/// A rule announced but not yet law.
	pub announced: bool,
	/// When the source was last checked.
	pub verified_on: Option<NaiveDate>,
}

impl From<GuideCitation> for Source {
	fn from(citation: GuideCitation) -> Self {
		let url = citation
			.url
			.filter(|url| url.starts_with("https://") || url.starts_with("http://"));
		let authority = citation
			.authority
			.filter(|authority| !authority.trim().is_empty())
			.or_else(|| url.as_deref().and_then(host))
			.unwrap_or_default();
		Self {
			title: citation
				.title
				.filter(|title| !title.trim().is_empty())
				.unwrap_or_else(|| citation.key.clone()),
			key: citation.key,
			url,
			authority,
			grade: citation
				.grade
				.filter(|grade| ["secondary", "inferred", "background"].contains(&grade.as_str())),
			announced: citation.announced,
			verified_on: citation
				.verified_on
				.as_deref()
				.and_then(|day| NaiveDate::parse_from_str(day.get(..10).unwrap_or(day), "%Y-%m-%d").ok()),
		}
	}
}

/// The site a URL points at, without `www.`.
fn host(url: &str) -> Option<String> {
	let rest = url.split_once("://")?.1;
	let host = rest.split(['/', '?', '#']).next()?;
	let host = host.strip_prefix("www.").unwrap_or(host);
	(!host.is_empty()).then(|| host.to_owned())
}

/// One run of a reply: words, or a citation drawn as its number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Segment {
	Text(String),
	Citation {
		number: usize,
		key: String,
		/// The title of the key's first source, for the spoken name.
		title: String,
	},
}

/// A source with the number its key was given in the reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Numbered {
	pub number: usize,
	pub source: Source,
}

/// A reply ready to draw.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Cited {
	pub segments: Vec<Segment>,
	pub sources: Vec<Numbered>,
}

impl Cited {
	/// How many sources the sheet lists. One number can cover several
	/// sources, so this can exceed the numbers in the text.
	pub(crate) fn source_count(&self) -> usize {
		self.sources.len()
	}

	/// Each number cited, once, in order, with the first source's title.
	pub(crate) fn numbers(&self) -> Vec<(usize, String)> {
		let mut seen = Vec::new();
		for source in &self.sources {
			if !seen.iter().any(|(number, _)| *number == source.number) {
				seen.push((source.number, source.source.title.clone()));
			}
		}
		seen
	}

	/// The reply as one line of text, each citation written as `[n]`.
	pub(crate) fn plain(&self) -> String {
		let mut plain = String::new();
		for segment in &self.segments {
			match segment {
				Segment::Text(text) => plain.push_str(text),
				Segment::Citation { number, .. } => {
					plain.truncate(plain.trim_end().len());
					plain.push_str(&format!(" [{number}]"));
				}
			}
		}
		plain
	}
}

/// Splits `text` at its `[^key]` markers and numbers the keys.
///
/// A marker whose key has no source is dropped: the server strips
/// unresolved keys, so this only guards an older or partial reply. A source
/// whose key never appears in the text is still listed, numbered after the
/// cited ones, so no source the server sent goes missing.
pub(crate) fn parse(text: &str, sources: &[Source]) -> Cited {
	let mut keys: Vec<&str> = Vec::new();
	for source in sources {
		if !keys.contains(&source.key.as_str()) {
			keys.push(&source.key);
		}
	}
	let first_title = |key: &str| {
		sources
			.iter()
			.find(|source| source.key == key)
			.map(|source| source.title.clone())
	};
	let mut numbers: Vec<String> = Vec::new();
	let mut segments = Vec::new();
	let mut pending = String::new();
	let mut rest = text;
	while let Some(open) = rest.find("[^") {
		let after = &rest[open + 2..];
		let Some(close) = after.find(']') else {
			break;
		};
		let key = &after[..close];
		if key.is_empty() || key.contains(char::is_whitespace) {
			pending.push_str(&rest[..open + 2]);
			rest = after;
			continue;
		}
		pending.push_str(&rest[..open]);
		rest = &after[close + 1..];
		let Some(title) = first_title(key) else {
			continue;
		};
		if !pending.is_empty() {
			segments.push(Segment::Text(std::mem::take(&mut pending)));
		}
		let number = match numbers.iter().position(|known| known == key) {
			Some(index) => index + 1,
			None => {
				numbers.push(key.to_owned());
				numbers.len()
			}
		};
		segments.push(Segment::Citation {
			number,
			key: key.to_owned(),
			title,
		});
	}
	pending.push_str(rest);
	if !pending.is_empty() {
		segments.push(Segment::Text(pending));
	}
	for key in &keys {
		if !numbers.iter().any(|known| known == key) {
			numbers.push((*key).to_owned());
		}
	}
	let sources = numbers
		.iter()
		.enumerate()
		.flat_map(|(index, key)| {
			sources
				.iter()
				.filter(move |source| &source.key == key)
				.map(move |source| Numbered {
					number: index + 1,
					source: source.clone(),
				})
		})
		.collect();
	Cited { segments, sources }
}

#[cfg(test)]
pub(crate) fn citation(key: &str) -> GuideCitation {
	serde_json::from_value(serde_json::json!({
		"key": key,
		"title": format!("Title of {key}"),
		"url": format!("https://www.gov.uk/{key}"),
		"authority": "gov.uk",
		"verifiedOn": "2026-11-02",
		"grade": "primary",
		"announced": false,
	}))
	.unwrap()
}

/// Ported from the earlier app's `assistant_cited_reply_test.dart`.
#[cfg(test)]
mod tests {
	use super::*;

	fn source(key: &str) -> Source {
		citation(key).into()
	}

	fn shape(reply: &Cited) -> Vec<String> {
		reply
			.segments
			.iter()
			.map(|segment| match segment {
				Segment::Text(text) => text.clone(),
				Segment::Citation { number, .. } => number.to_string(),
			})
			.collect()
	}

	fn numbered(reply: &Cited) -> Vec<(usize, String)> {
		reply
			.sources
			.iter()
			.map(|entry| (entry.number, entry.source.key.clone()))
			.collect()
	}

	#[test]
	fn numbers_keys_in_order_of_first_appearance() {
		let reply = parse(
			"The allowance is £3,000[^b]. The rate is 18%[^a].",
			&[source("a"), source("b")],
		);
		assert_eq!(shape(&reply), ["The allowance is £3,000", "1", ". The rate is 18%", "2", "."]);
		let keys: Vec<_> = reply
			.segments
			.iter()
			.filter_map(|segment| match segment {
				Segment::Citation { key, .. } => Some(key.as_str()),
				Segment::Text(_) => None,
			})
			.collect();
		assert_eq!(keys, ["b", "a"]);
		assert_eq!(numbered(&reply), [(1, "b".to_owned()), (2, "a".to_owned())]);
		assert_eq!(reply.source_count(), 2);
	}

	#[test]
	fn reuses_the_number_when_a_key_is_cited_again() {
		let reply = parse("One[^a] two[^b] three[^a].", &[source("a"), source("b")]);
		assert_eq!(shape(&reply), ["One", "1", " two", "2", " three", "1", "."]);
		let numbers: Vec<_> = reply.sources.iter().map(|entry| entry.number).collect();
		assert_eq!(numbers, [1, 2]);
	}

	#[test]
	fn gives_every_source_of_one_key_the_same_number() {
		let mut second = source("card");
		second.url = Some("https://www.legislation.gov.uk/two".into());
		let reply = parse("Cited[^card].", &[source("card"), second]);
		let numbers: Vec<_> = reply.sources.iter().map(|entry| entry.number).collect();
		assert_eq!(numbers, [1, 1]);
		assert_eq!(reply.source_count(), 2);
	}

	#[test]
	fn drops_a_marker_whose_key_has_no_source() {
		let reply = parse("Known[^a], unknown[^gone].", &[source("a")]);
		assert_eq!(shape(&reply), ["Known", "1", ", unknown."]);
	}

	#[test]
	fn lists_a_source_the_text_never_cites_after_the_cited_ones() {
		let reply = parse("Only[^a].", &[source("extra"), source("a")]);
		assert_eq!(numbered(&reply), [(1, "a".to_owned()), (2, "extra".to_owned())]);
	}

	#[test]
	fn leaves_a_reply_without_markers_as_one_run_of_text() {
		let reply = parse("Move £40 to Groceries.", &[]);
		assert_eq!(shape(&reply), ["Move £40 to Groceries."]);
		assert_eq!(reply.source_count(), 0);
	}

	#[test]
	fn carries_the_first_source_title_for_the_spoken_label() {
		let mut manual = source("a");
		manual.title = "HMRC manual".into();
		let reply = parse("Cited[^a].", &[manual]);
		assert!(matches!(
			&reply.segments[1],
			Segment::Citation { title, .. } if title == "HMRC manual"
		));
	}

	#[test]
	fn reads_the_stored_citations_with_their_grades() {
		let raw = serde_json::json!([
			{"key": "a", "title": "A", "url": "https://www.gov.uk/a", "authority": "gov.uk", "verifiedOn": "2026-11-02", "grade": "secondary", "announced": true},
			{"key": "b", "title": "B", "url": "https://www.gov.uk/b", "grade": "inferred"},
			{"key": "c", "title": "C", "url": "https://www.gov.uk/c", "grade": "something-new"},
		])
		.to_string();
		let sources: Vec<Source> = GuideCitation::list_from_json(Some(&raw))
			.unwrap()
			.into_iter()
			.map(Source::from)
			.collect();
		let grades: Vec<_> = sources.iter().map(|source| source.grade.as_deref()).collect();
		assert_eq!(grades, [Some("secondary"), Some("inferred"), None]);
		assert!(sources[0].announced);
		assert_eq!(sources[0].verified_on, NaiveDate::from_ymd_opt(2026, 11, 2));
		// Without an authority, the site the link points at stands in.
		assert_eq!(sources[1].authority, "gov.uk");
	}

	#[test]
	fn a_link_that_is_not_a_web_address_is_not_offered() {
		let mut citation = citation("a");
		citation.url = Some("javascript:alert(1)".into());
		assert_eq!(Source::from(citation).url, None);
	}

	#[test]
	fn plain_text_writes_each_citation_as_its_number() {
		let reply = parse("Rate 18%[^a].", &[source("a")]);
		assert_eq!(reply.plain(), "Rate 18% [1].");
		assert_eq!(reply.numbers(), [(1, "Title of a".to_owned())]);
		// A space before the marker is not doubled.
		assert_eq!(parse("Set each year [^a].", &[source("a")]).plain(), "Set each year [1].");
	}
}
