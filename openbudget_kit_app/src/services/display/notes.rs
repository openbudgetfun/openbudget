//! Versioned, bundled notes. Only the fields used by the reader are required.
use super::*;

#[derive(Debug, PartialEq)]
pub(super) enum Notes {
	Missing,
	Invalid,
	Available(Value),
}

fn version(value: &str) -> &str {
	value
		.trim()
		.trim_start_matches('v')
		.split('+')
		.next()
		.unwrap_or_default()
}

fn valid(data: &Value) -> bool {
	fn list(value: &Value, check: impl Fn(&Value) -> bool) -> bool {
		value.is_null()
			|| value
				.as_array()
				.is_some_and(|items| items.iter().all(check))
	}
	data["title"].is_string()
		&& list(&data["summary"], Value::is_string)
		&& list(&data["sections"], |section| {
			section["title"].is_string()
				&& (section["collapsed"].is_null() || section["collapsed"].is_boolean())
				&& list(&section["entries"], |entry| {
					entry["summary"].is_string()
						&& ["details_markdown", "change_type"]
							.iter()
							.all(|k| entry[*k].is_null() || entry[*k].is_string())
				})
		})
}

fn load(request: &str, bundled: &str, source: &str) -> Notes {
	if version(request) != bundled {
		return Notes::Missing;
	}
	match serde_json::from_str(source) {
		Ok(value) if valid(&value) => Notes::Available(value),
		_ => Notes::Invalid,
	}
}

pub(super) fn current_available() -> bool {
	matches!(current(), Notes::Available(_))
}

pub(super) fn current() -> Notes {
	#[cfg(test)]
	if let Some((v, source)) = TEST_NOTES.get() {
		return source.map_or(Notes::Missing, |s| load(v, "2.4.0", s));
	}
	let data = json!({"title":En.whats_new_title(),"sections":[
		{"title":En.whats_new_new(),"entries":[{"summary":En.whats_new_display(),"details_markdown":En.whats_new_detail()}]},
		{"title":En.whats_new_improved(),"entries":[{"summary":En.whats_new_setup(),"details_markdown":En.whats_new_setup_detail()}]}
	]});
	load(release(), "0.1.0", &data.to_string())
}

fn paragraph(mut text: &str) -> Element {
	let mut row = View().class("flex-row flex-wrap");
	while let Some((before, rest)) = text.split_once("**") {
		let Some((bold, after)) = rest.split_once("**") else {
			break;
		};
		if !before.is_empty() {
			row = row.child(Text(before.to_owned()));
		}
		row = row.child(Text(bold.to_owned()).class("font-bold"));
		text = after;
	}
	row.children((!text.is_empty()).then(|| Text(text.to_owned())))
}

fn details(text: &str) -> Element {
	let mut blocks = View().class("gap-2");
	let mut lines = vec![];
	for line in text.lines().map(str::trim).chain([""]) {
		if line.is_empty() || line.starts_with("- ") {
			if !lines.is_empty() {
				blocks = blocks.child(paragraph(&lines.join(" ")));
				lines.clear();
			}
			if let Some(item) = line.strip_prefix("- ") {
				blocks = blocks.child(
					View()
						.class("flex-row gap-2")
						.child(Text("•"))
						.child(paragraph(item).class("flex-1")),
				);
			}
		} else {
			lines.push(line);
		}
	}
	blocks
}

fn body(notes: Notes, release: &str) -> Element {
	let mut body = View()
		.test_id("release-notes")
		.class("gap-3")
		.child(calm::section_heading(En.whats_new_title()))
		.child(Text(format!("{} {release}", En.prefs_version())));
	match notes {
		Notes::Missing => body.child(Text(En.whats_new_missing())),
		Notes::Invalid => body.child(Alert(En.whats_new_invalid())),
		Notes::Available(data) => {
			for section in data["sections"].as_array().into_iter().flatten() {
				body = body.child(calm::section_heading(section["title"].as_str().unwrap()));
				for entry in section["entries"].as_array().into_iter().flatten() {
					body = body
						.child(
							Text(entry["summary"].as_str().unwrap().to_owned())
								.class("font-semibold"),
						)
						.child(details(
							entry["details_markdown"].as_str().unwrap_or_default(),
						));
				}
			}
			body
		}
	}
}

pub(super) fn content(done: impl Fn() + Send + Sync + 'static) -> Element {
	body(current(), release()).child(calm::action(En.whats_new_done()).on_press(done))
}

pub(super) fn sheet(done: impl Fn() + Send + Sync + 'static) -> Element {
	ScrollView()
		.class("h-screen w-full pt-safe")
		.child(content(done).class("p-6"))
}

#[cfg(test)]
mod tests {
	use super::*;
	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;

	const FIXTURE: &str = include_str!("2.4.0.json");

	#[test]
	fn title_sections_and_entries() {
		let Notes::Available(data) = load("2.4.0", "2.4.0", FIXTURE) else {
			panic!()
		};
		assert!(data["title"].as_str().unwrap().contains("2.4.0"));
		assert_eq!(data["summary"].as_array().unwrap().len(), 1);
		assert_eq!(data["sections"].as_array().unwrap().len(), 2);
		let section = &data["sections"][0];
		assert_eq!(section["title"], "New");
		assert_eq!(section["collapsed"], false);
		assert_eq!(section["entries"].as_array().unwrap().len(), 1);
		let entry = &section["entries"][0];
		assert_eq!(entry["summary"], "See what changed after each update");
		assert_eq!(entry["change_type"], "user_feat");
		let details = entry["details_markdown"].as_str().unwrap();
		assert!(
			details.contains("OpenBudget now opens") && details.contains("- **Every update.**")
		);
	}

	#[test]
	fn unknown_fields_are_ignored() {
		assert!(valid(
			&json!({"title":"2.4.0","summary":[],"sections":[{"title":"New","collapsed":false,"entries":[{"summary":"A change","details_markdown":"Words.","change_type":"user_feat","packages":[{"name":"openbudget_app"}],"provenance":{"source_path":".changeset/a.md"},"a_future_field":[1,2,3]}],"another_future_field":true}],"root_future_field":{"nested":true}})
		));
	}

	#[test]
	fn malformed_json() {
		assert_eq!(load("2.4.0", "2.4.0", "{not json"), Notes::Invalid);
	}
	#[test]
	fn wrong_type() {
		assert_eq!(
			load(
				"2.4.0",
				"2.4.0",
				r#"{"title": 4, "sections": [{"title": "New", "entries": []}]}"#
			),
			Notes::Invalid
		);
	}
	#[test]
	fn root_is_not_an_object() {
		assert_eq!(load("2.4.0", "2.4.0", r#"["a list"]"#), Notes::Invalid);
	}
	#[test]
	fn requested_version() {
		let Notes::Available(data) = load("2.4.0", "2.4.0", FIXTURE) else {
			panic!()
		};
		assert_eq!(data["sections"].as_array().unwrap().len(), 2);
	}
	#[test]
	fn missing_version() {
		assert_eq!(version("2.4.0"), "2.4.0");
		assert_eq!(load("2.4.0", "1.0.0", FIXTURE), Notes::Missing);
	}
	#[test]
	fn invalid_asset() {
		assert_eq!(load("2.4.0", "2.4.0", "{not json"), Notes::Invalid);
	}
	#[test]
	fn normalizes_build_and_prefix() {
		assert!(matches!(
			load("v2.4.0+42", "2.4.0", FIXTURE),
			Notes::Available(_)
		));
	}

	fn render(source: &'static str) -> WidgetTester {
		WidgetTester::new(move || details(source), 390., 844.).unwrap()
	}
	#[test]
	fn paragraphs_bullets_and_bold() {
		let t = render(
			"First paragraph.\n\n- **Every update.** Read what changed.\n- A second item.\n\nLast paragraph.",
		);
		for text in ["First paragraph.", "Last paragraph.", "A second item."] {
			t.find(&Finder::text(text)).unwrap();
		}
		assert_eq!(t.find_all(&Finder::text("•")).len(), 2);
		let bold = t.find(&Finder::text("Every update.")).unwrap();
		assert_eq!(
			bold.props.font_weight,
			Some(leptoskit::native::FontWeight::Bold)
		);
	}
	#[test]
	fn wraps_lines() {
		let t = render("One line\ncontinues here.\n\nNext.");
		for text in ["One line continues here.", "Next."] {
			t.find(&Finder::text(text)).unwrap();
		}
	}
	#[test]
	fn unmatched_bold() {
		render("Half **bold")
			.find(&Finder::text("Half **bold"))
			.unwrap();
	}
	#[test]
	fn empty_details() {
		assert!(details("   ").children.is_empty());
	}
}
