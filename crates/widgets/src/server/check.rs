//! What a widget has to pass before anyone sees it, and what it may do.

use std::collections::BTreeSet;
use std::str::FromStr;

use leptoskit_agent_ui::Capabilities;
use leptoskit_agent_ui::Inspection;
use leptoskit_native::reactive::Owner;
use serde_json::Map;
use serde_json::Value as Json;

use super::sample::Sample;
use super::sample::sample;
use super::words;
use crate::Permissions;
use crate::Setting;
use crate::SettingKind;
use crate::WidgetSpec;
use crate::is_edit;
use crate::limits;
use crate::minor_units;
use crate::view::renderer;
use crate::view::value_from_json;

/// The most problems one check reports, so a hopeless widget stays readable.
const MOST_PROBLEMS: usize = 24;

/// What [`check`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
	/// What has to change before it can be used, for whoever wrote it.
	pub problems: Vec<String>,
	pub permissions: Permissions,
}

impl Checked {
	/// Whether the widget can be used.
	#[must_use]
	pub fn passes(&self) -> bool {
		self.problems.is_empty()
	}
}

fn is_name(name: &str) -> bool {
	name.len() <= 32
		&& name.starts_with(|c: char| c.is_ascii_alphabetic())
		&& name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn inspect(spec: &WidgetSpec, client: Option<&Capabilities>) -> Inspection {
	let mut ui = renderer("GBP");
	if let Some(client) = client {
		ui = ui.narrowed(client);
	}
	for (name, json) in sample(spec, Sample::Few) {
		ui = ui.data(
			&name,
			value_from_json(&json).unwrap_or(leptoskit_agent_ui::Value::Null),
		);
	}
	ui.inspect(&spec.source)
}

fn permissions(spec: &WidgetSpec, found: &Inspection) -> Permissions {
	Permissions {
		reads: spec
			.queries
			.values()
			.map(|query| query.from().to_owned())
			.collect(),
		edits: found
			.actions
			.iter()
			.filter(|action| is_edit(action))
			.cloned()
			.collect(),
		opens: found.actions.contains("open"),
		asks: found.actions.contains("ask"),
	}
}

/// Everything a reader of the widget could see: its title, summary, the words
/// of its settings, and every text in its document, showing or not.
fn said<'a>(spec: &'a WidgetSpec, found: &'a Inspection) -> Vec<&'a str> {
	let settings = spec.settings.iter().flat_map(|setting| {
		std::iter::once(setting.label.as_str())
			.chain(setting.choices.iter().map(String::as_str))
			.chain(setting.default.as_ref().and_then(Json::as_str))
	});
	[spec.title.as_str(), spec.summary.as_str()]
		.into_iter()
		.chain(settings)
		.chain(found.text.iter().map(String::as_str))
		.collect()
}

fn setting_problem(setting: &Setting) -> Option<String> {
	let name = &setting.name;
	let label = setting.label.trim().chars().count();
	let longest = limits::SETTING_TEXT;
	if !is_name(name) {
		return Some(format!(
			"The setting name `{name}` must be letters, digits and underscores, starting with a letter."
		));
	}
	if label == 0 || label > longest {
		return Some(format!(
			"The setting `{name}` needs a `label` of at most {longest} characters."
		));
	}
	let is_choice = setting.kind == SettingKind::Choice;
	if is_choice && !(2..=limits::CHOICES).contains(&setting.choices.len()) {
		return Some(format!(
			"The setting `{name}` needs 2 to {} `choices`.",
			limits::CHOICES
		));
	}
	if !is_choice && !setting.choices.is_empty() {
		return Some(format!(
			"The setting `{name}` is not a `choice`, so it takes no `choices`."
		));
	}
	if setting
		.choices
		.iter()
		.any(|choice| choice.trim().is_empty() || choice.chars().count() > longest)
	{
		return Some(format!(
			"Each choice of `{name}` is 1 to {longest} characters."
		));
	}
	let default = setting.default.as_ref()?;
	let fits = match setting.kind {
		SettingKind::Envelope | SettingKind::Group | SettingKind::Account => default
			.as_str()
			.is_some_and(|words| !words.trim().is_empty() && words.chars().count() <= longest),
		SettingKind::Amount => default
			.as_f64()
			.and_then(|amount| minor_units(amount, 2))
			.is_some(),
		SettingKind::Number => default.as_f64().is_some_and(f64::is_finite),
		SettingKind::Text => default
			.as_str()
			.is_some_and(|text| text.chars().count() <= longest),
		SettingKind::Choice => default
			.as_str()
			.is_some_and(|text| setting.choices.iter().any(|choice| choice == text)),
	};
	(!fits).then(|| format!("The `default` of `{name}` is not a value of its kind."))
}

fn shape_problems(spec: &WidgetSpec) -> Vec<String> {
	let mut problems = Vec::new();
	let title = spec.title.trim().chars().count();
	if title == 0 || title > limits::TITLE {
		problems.push(format!("The `title` is 1 to {} characters.", limits::TITLE));
	}
	if spec.summary.chars().count() > limits::SUMMARY {
		problems.push(format!(
			"The `summary` is at most {} characters.",
			limits::SUMMARY
		));
	}
	if spec.source.trim().is_empty() {
		problems.push("The `source` is empty.".to_owned());
	}
	if spec.source.len() > limits::SOURCE {
		problems.push(format!("The `source` is at most {} bytes.", limits::SOURCE));
	}
	if spec.queries.len() > limits::QUERIES {
		problems.push(format!(
			"A widget has at most {} `queries`.",
			limits::QUERIES
		));
	}
	if spec.settings.len() > limits::SETTINGS {
		problems.push(format!(
			"A widget has at most {} `settings`.",
			limits::SETTINGS
		));
	}
	let mut names = BTreeSet::new();
	for setting in &spec.settings {
		problems.extend(setting_problem(setting));
		if !names.insert(setting.name.as_str()) {
			problems.push(format!("Two settings are called `{}`.", setting.name));
		}
	}
	for (name, query) in &spec.queries {
		if !is_name(name) || name == "settings" {
			problems.push(format!(
				"The query name `{name}` must be letters, digits and underscores, starting with a letter, and not `settings`."
			));
		}
		if let Err(problem) = query.check_range() {
			problems.push(format!("The query `{name}`: {problem}."));
		}
		for (reference, kind) in query.references() {
			let Some(setting) = reference
				.strip_prefix('$')
				.and_then(|reference| spec.setting(reference))
			else {
				problems.push(format!(
					"The query `{name}` has `{reference}` for its {0}. Name a setting of the kind `{0}`, such as `$pot`.",
					kind.name()
				));
				continue;
			};
			if setting.kind != kind {
				problems.push(format!(
					"The query `{name}` needs a setting of the kind `{}`; `{reference}` is `{}`.",
					kind.name(),
					setting.kind.name()
				));
			}
		}
	}
	problems
}

/// Draws the widget with `data` and lists what goes wrong.
fn drawing_problems(
	spec: &WidgetSpec,
	client: Option<&Capabilities>,
	data: &Map<String, Json>,
	currency: &str,
) -> Vec<String> {
	Owner::new().with(|| {
		let mut ui = renderer(currency);
		if let Some(client) = client {
			ui = ui.narrowed(client);
		}
		for (name, json) in data {
			ui = ui.data(
				name,
				value_from_json(json).unwrap_or(leptoskit_agent_ui::Value::Null),
			);
		}
		ui.check(&spec.source)
			.into_iter()
			.map(|problem| {
				format!(
					"Line {}, column {}: {}.",
					problem.line, problem.column, problem.message
				)
			})
			.collect()
	})
}

/// Whether the client that sent `capabilities` can draw the widget.
#[must_use]
pub fn understood_by(spec: &WidgetSpec, capabilities: &str) -> bool {
	let Ok(client) = Capabilities::from_str(capabilities) else {
		return false;
	};
	inspect(spec, Some(&client)).diagnostics.is_empty()
}

/// What a widget reads and can ask to change.
#[must_use]
pub fn permissions_of(spec: &WidgetSpec) -> Permissions {
	permissions(spec, &inspect(spec, None))
}

/// Attributes in quotes with a formula in them, which would be shown as it is
/// written: `caption="From {money(start)}"`.
fn quoted_formulas(source: &str) -> Vec<String> {
	let mut found = Vec::new();
	let mut rest = source;
	while let Some(at) = rest.find("=\"") {
		let (before, after) = (&rest[..at], &rest[at + 2..]);
		let Some(end) = after.find('"') else { break };
		let value = &after[..end];
		rest = &after[end + 1..];
		let name = before
			.rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '.'))
			.next()
			.unwrap_or_default();
		let formula = value.split_once('{').is_some_and(|(_, inside)| {
			inside.contains('}') && inside.starts_with(|c: char| c.is_ascii_alphabetic())
		});
		if formula && !name.is_empty() {
			found.push(format!(
				"`{name}=\"{value}\"` would show its braces as they are. Write a formula that joins the words: \
				 `{name}={{\"From \" + money(start)}}`."
			));
		}
	}
	found
}

/// What is wrong with the shape of a widget, without drawing it: enough to
/// read its figures by.
#[must_use]
pub fn shape(spec: &WidgetSpec) -> Vec<String> {
	shape_problems(spec)
}

/// Checks a widget someone, or something, wrote: its shape, its queries, its
/// whole document whether showing or not, and how it draws with a few rows,
/// with as many as there can be, and with none.
///
/// With `client`, the capabilities the person's app sent, anything their app
/// cannot draw is a problem too.
#[must_use]
pub fn check(spec: &WidgetSpec, client: Option<&str>) -> Checked {
	let client = match client.map(Capabilities::from_str).transpose() {
		Ok(client) => client,
		Err(_) => {
			return Checked {
				problems: vec!["The app did not say what it can show.".to_owned()],
				permissions: Permissions::default(),
			};
		}
	};
	let mut problems = shape_problems(spec);
	if spec.source.len() > limits::SOURCE || !problems.is_empty() {
		problems.truncate(MOST_PROBLEMS);
		return Checked {
			problems,
			permissions: Permissions::default(),
		};
	}
	let found = inspect(spec, client.as_ref());
	let permissions = permissions(spec, &found);
	problems.extend(found.diagnostics.iter().map(|problem| {
		format!(
			"Line {}, column {}: {}.",
			problem.line, problem.column, problem.message
		)
	}));
	problems.extend(quoted_formulas(&spec.source));
	if found.partial {
		problems.push("The end of the document does not parse.".to_owned());
	}
	if found.computed_actions {
		problems.push("A button's `action` is a formula. Write the action's name.".to_owned());
	}
	if !found.links.is_empty() || !found.images.is_empty() {
		problems.push("A widget has no links and no images.".to_owned());
	}
	let said = said(spec, &found);
	if said.iter().any(|text| words::has_hidden(text)) {
		problems.push("The widget has characters a reader cannot see.".to_owned());
	}
	if said.iter().any(|text| words::has_id(text)) {
		problems.push(
			"The widget has the id of something in a budget. Use a setting instead.".to_owned(),
		);
	}
	if problems.is_empty() {
		for size in [Sample::Few, Sample::Full, Sample::Empty] {
			for problem in drawing_problems(spec, client.as_ref(), &sample(spec, size), "GBP") {
				let problem = match size {
					Sample::Few => problem,
					Sample::Full => format!("With a full budget: {problem}"),
					Sample::Empty => format!("With an empty budget: {problem}"),
				};
				if !problems.contains(&problem) {
					problems.push(problem);
				}
			}
		}
	}
	problems.truncate(MOST_PROBLEMS);
	Checked {
		problems,
		permissions,
	}
}

/// How many problems the widget has with someone's own figures. Only a count
/// leaves here: the problems themselves could quote the figures.
#[must_use]
pub fn check_against(spec: &WidgetSpec, data: &Map<String, Json>, currency: &str) -> usize {
	drawing_problems(spec, None, data, currency).len()
}

/// What stops a widget being shared with other people, beside [`check`]. An
/// empty list means it can go in the gallery.
#[must_use]
pub fn sharing_problems(spec: &WidgetSpec) -> Vec<String> {
	let found = inspect(spec, None);
	let mut problems = words::problems_in(said(spec, &found));
	if found.actions.contains("ask") {
		problems.push(
			"A button asks the Money guide a question. A shared widget cannot write to an AI, so \
			 change the widget to take that button out first."
				.to_owned(),
		);
	}
	if spec.summary.trim().is_empty() {
		problems.push("Add a line on what the widget shows.".to_owned());
	}
	problems
}

/// Every text a shared widget would show, for [`mentions`](super::mentions).
#[must_use]
pub fn everything_said(spec: &WidgetSpec) -> Vec<String> {
	let found = inspect(spec, None);
	said(spec, &found).into_iter().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_formula_in_quotes_is_a_problem() {
		let found = quoted_formulas(
			r#"<Stat label="Left" value={left} caption="From {money(start)} on" />"#,
		);
		assert_eq!(found.len(), 1);
		assert!(
			found[0].starts_with("`caption=\"From {money(start)} on\"`"),
			"{found:?}"
		);
		for fine in [
			r#"<Text class="text-sm">From {money(start)}</Text>"#,
			r#"<Stat label={"From " + money(start)} value={a == "x" ? 1 : 2} />"#,
			r#"<Stat label="Sets {1, 2}" value={1} />"#,
		] {
			assert_eq!(quoted_formulas(fine), Vec::<String>::new(), "{fine}");
		}
	}
}
