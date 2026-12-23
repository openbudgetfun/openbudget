//! What an agent reads before it writes a widget.

use std::fmt::Write as _;
use std::str::FromStr;

use leptoskit_agent_ui::Capabilities;

use super::starters::STARTERS;
use crate::FieldKind;
use crate::SOURCES;
use crate::SettingKind;
use crate::limits;
use crate::view::renderer;

/// What the language reference says when it is given no data, which a widget
/// gets from its queries instead.
const NO_DATA: &str = "- The application shares no data right now.";

const INTRO: &str = r#"# Writing an OpenBudget widget

A widget is a small, live piece of interface a person keeps: it shows their own budget, and its buttons can change it. The person describes what they want and you write it. You never see their figures, and never need them: the widget asks for them each time it opens.

Answer with one JSON object and nothing else:

- `title`: at most TITLE characters.
- `summary`: one line on what it shows, at most SUMMARY characters.
- `source`: the document, in the language below, at most SOURCE bytes.
- `queries`: an object from a name you choose to a query. The document reads each result by that name.
- `settings`: a list of what the person chooses, when the widget is about one envelope, account or amount of theirs.
"#;

const SETTINGS: &str = r#"## Settings

A setting is something the person picks from their own budget, so that the widget works in anyone's. Each has a `name`, a `label` to ask with, and a `kind`:

- `envelope`, `group` and `account` are picked from the budget. The document reads `settings.pot.name` to show it and `settings.pot.id` in an action's value. A query is narrowed to it with its name after a dollar sign: `{"from": "envelopes", "envelope": "$pot"}`. The person can change the pick at any time. Until they do, the widget opens on the first one there is and a second setting of the same kind on the next, so when the request says what it is for, say in `default` what to look for in the names, most fitting first: `"default": "groceries, food, supermarket"`. For a savings goal it is `"default": "goal"`, which opens on an envelope that has one. When a button changes the budget and none of the words fits, the person is asked before the widget opens, so go from the narrow to the wide: a coffee is `"default": "coffee, cafe, eating out, food"`, and the account it is paid from `"default": "current, checking"`.
- `amount`, `number` and `text` are typed. Each can have a `default`. An amount is in whole currency units, such as 250.
- `choice` is one of its `choices`, a list of texts, with one of them as its `default`.

Never write the name or id of someone's envelope, account or payee in the document: use a setting, or show every row of a query.
"#;

const RULES: &str = r#"## How a widget behaves

- Amounts from queries are in the budget's own currency: show them with `format="money"` or `money()`, and never write a currency symbol.
- A button that changes the budget sends one of the actions above. The app then shows the person what would change, in its own words, and does it only when they confirm. So a button's label says what it asks for, such as `Move it`, and never that it is done.
- Inputs on their own change nothing. Use them for a what-if, or to fill in what a button sends.
- A chart of names, such as envelopes or shops, takes `type="rows"`: names do not fit under upright bars on a phone. `bar`, `line` and `area` are for months and days.
- There may be no rows yet, so give `<Each>` its `empty` text and hide a chart of nothing with `<Show when={len(rows) > 0}>`.
- A row from `envelopes` with `$pot` is still a list of one: read it with `<Let name="pot" value={rows[0]} />`.
- It draws at most ELEMENTS elements, on a phone or a wide screen, among other widgets. Give `<Each>` a `limit` of 8 or so, and use `<Tabs>` or `<Details>` for the rest.
- Text in quotes is shown as it is, braces too. Join words and figures in a formula: `caption={"From " + money(start)}`.
- The app shows the title above the widget, so do not repeat it.
- Say what the figures are. Do not tell the person what they should do with their money, and do not promise a result: this is their own data, not advice.
- No links, no images, no contact details, and nothing that asks for a password or for card or bank details.
"#;

/// The whole guide: the shape of a widget, the language as the person's app
/// can draw it, the figures it can read, the changes its buttons can ask for,
/// and examples that pass every check.
///
/// `client` is the capabilities the app sent, when it sent any.
#[must_use]
pub fn guide(client: Option<&str>) -> String {
	let mut ui = renderer("GBP");
	if let Some(client) = client.and_then(|text| Capabilities::from_str(text).ok()) {
		ui = ui.narrowed(&client);
	}
	let mut out = INTRO
		.replace("TITLE", &limits::TITLE.to_string())
		.replace("SUMMARY", &limits::SUMMARY.to_string())
		.replace("SOURCE", &limits::SOURCE.to_string());
	out.push_str("\n## Queries\n\nA query is an object with `from` and the options of that source. A field marked `?` can be `null`.\n");
	for source in SOURCES {
		let shape = if source.list {
			"a list of records"
		} else {
			"one record"
		};
		let _ = write!(
			out,
			"\n### `{}`\n\n{} It gives {shape}.\n\n",
			source.name, source.summary
		);
		for (name, what) in source.options {
			let _ = writeln!(out, "- `{name}`: {what}.");
		}
		let fields: Vec<String> = source
			.fields
			.iter()
			.map(|field| {
				let kind = match field.kind {
					FieldKind::Id => "id",
					FieldKind::Text => "text",
					FieldKind::Money => "money",
					FieldKind::Number => "number",
					FieldKind::Share => "a fraction, for `percent`",
					FieldKind::Date => "a date, for `date()`",
					FieldKind::Flag => "true or false",
				};
				let maybe = if field.maybe { "?" } else { "" };
				format!("`{}`{maybe} ({kind}: {})", field.name, field.summary)
			})
			.collect();
		let _ = writeln!(out, "- Fields: {}.", fields.join("; "));
	}
	debug_assert_eq!(SettingKind::ALL.len(), 7);
	out.push('\n');
	out.push_str(SETTINGS);
	out.push('\n');
	out.push_str(&RULES.replace("ELEMENTS", &limits::ELEMENTS.to_string()));
	out.push_str("\n## Examples\n");
	for starter in STARTERS.iter().filter(|starter| starter.taught) {
		let spec = starter.spec();
		let _ = write!(
			out,
			"\n`{}`:\n\n```json\n{}\n```\n",
			spec.title,
			serde_json::to_string(&spec).unwrap_or_default()
		);
	}
	out.push_str("\n---\n\n");
	out.push_str(&ui.reference().replace(
		NO_DATA,
		"- The document reads each query's result by the query's name, and `settings`.",
	));
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::actions;
	use crate::capabilities;

	#[test]
	fn the_guide_teaches_every_source_setting_and_action() {
		let guide = guide(None);
		for source in SOURCES {
			assert!(
				guide.contains(&format!("### `{}`", source.name)),
				"{}",
				source.name
			);
		}
		for kind in SettingKind::ALL {
			assert!(
				guide.contains(&format!("`{}`", kind.name())),
				"{}",
				kind.name()
			);
		}
		for action in actions() {
			assert!(
				guide.contains(&format!("`{}`", action.name())),
				"{}",
				action.name()
			);
		}
		assert!(!guide.contains(NO_DATA));
		assert!(guide.contains("by the query's name, and `settings`"));
	}

	#[test]
	fn an_older_app_is_taught_only_what_it_draws() {
		let all = capabilities();
		assert_eq!(guide(Some(&all)), guide(None));
		// An app from before heat maps.
		let older = all
			.split(';')
			.map(|part| {
				part.split("),")
					.filter(|component| !component.starts_with("Heatmap"))
					.collect::<Vec<_>>()
					.join("),")
			})
			.collect::<Vec<_>>()
			.join(";");
		assert_ne!(older, all);
		let guide = guide(Some(&older));
		assert!(!guide.contains("### `<Heatmap>`"));
		assert!(guide.contains("### `<Chart>`"));
	}

	#[test]
	fn the_guide_never_tells_people_what_to_do_with_money() {
		// The rule that says so is the only place these appear.
		let own = format!("{INTRO}{SETTINGS}{RULES}").to_lowercase();
		for phrase in [
			"we recommend",
			"optimal",
			"guaranteed",
			"loophole",
			"you must",
		] {
			assert!(!own.contains(phrase), "{phrase}");
		}
	}
}
