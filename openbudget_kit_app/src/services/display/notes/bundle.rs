//! Cuts `docs/release-notes/<version>.json` down to what the app shows.
//! `build.rs` and the app's tests both include this file, so the build and
//! the tests agree on what a readable file is.
use serde_json::Value;
use serde_json::json;

/// The sections and entries people care about, without the release's link
/// title, its summary or where each entry came from. `Ok(None)` when nothing
/// in the file is for people, and `Err` when the file is not release notes.
pub(crate) fn slim(source: &str) -> Result<Option<String>, String> {
	let data: Value = serde_json::from_str(source).map_err(|error| error.to_string())?;
	if !data.is_object() {
		return Err("it is not an object".into());
	}
	let mut sections = Vec::new();
	for section in list(&data["sections"], "sections")? {
		let title = text(&section["title"], "a section's title")?;
		let mut entries = Vec::new();
		for entry in list(&section["entries"], "a section's entries")? {
			let summary = text(&entry["summary"], "an entry's summary")?;
			let details = optional(&entry["details_markdown"], "details_markdown")?;
			// The user stream's types all begin with `user_`.
			if optional(&entry["change_type"], "change_type")?
				.is_none_or(|kind| kind.starts_with("user_"))
			{
				entries.push(json!({"summary": summary, "details_markdown": details}));
			}
		}
		if !entries.is_empty() {
			sections.push(json!({"title": title, "entries": entries}));
		}
	}
	Ok((!sections.is_empty()).then(|| Value::Array(sections).to_string()))
}

fn list<'a>(value: &'a Value, name: &str) -> Result<&'a [Value], String> {
	match value {
		Value::Null => Ok(&[]),
		Value::Array(items) => Ok(items),
		_ => Err(format!("{name} is not a list")),
	}
}

fn text<'a>(value: &'a Value, name: &str) -> Result<&'a str, String> {
	value.as_str().ok_or_else(|| format!("{name} is not text"))
}

fn optional<'a>(value: &'a Value, name: &str) -> Result<Option<&'a str>, String> {
	if value.is_null() {
		return Ok(None);
	}
	text(value, name).map(Some)
}
