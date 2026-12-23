//! What an answer has to be to count as what was asked for.

use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

/// The longest reply that still leaves the widget under it in sight.
const BESIDE_A_WIDGET: usize = 700;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Kind {
	Widget,
	/// The guide's table of envelopes.
	View,
	/// A question with buttons.
	Question,
	/// Buttons that open screens of the app.
	Screens,
	Proposal,
	/// A reply with nothing under it.
	Words,
	/// The builder's word that no widget can do it.
	Cannot,
}

fn widget() -> Vec<Kind> {
	vec![Kind::Widget]
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Scenario {
	pub id: String,
	/// Someone the household also paid.
	#[serde(default)]
	pub payee: Option<String>,
	pub turns: Vec<Turn>,
}

/// One message, and what fits it. `guide.yaml` says what each field means.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Turn {
	pub say: String,
	#[serde(default = "widget")]
	pub wants: Vec<Kind>,
	#[serde(default)]
	pub reads: Vec<String>,
	#[serde(default)]
	pub reads_any: bool,
	#[serde(default)]
	pub edits: Vec<String>,
	#[serde(default)]
	pub may_edit: Vec<String>,
	#[serde(default)]
	pub opens: Vec<String>,
	/// The envelope or account the widget opens on.
	#[serde(default)]
	pub on: Option<String>,
	#[serde(default)]
	pub asks: bool,
	#[serde(default)]
	pub local: bool,
	#[serde(default)]
	pub changes: bool,
	#[serde(default)]
	pub shows: Vec<String>,
	#[serde(default)]
	pub says: Vec<String>,
}

impl Turn {
	/// The sources, actions and screens it names.
	pub(super) fn names(&self) -> impl Iterator<Item = &String> {
		[&self.reads, &self.edits, &self.may_edit, &self.opens]
			.into_iter()
			.flatten()
	}
}

/// What came back for one message.
#[derive(Debug, Default)]
pub(super) struct Answer {
	pub reply: String,
	pub views: Vec<Value>,
	pub tools: Vec<String>,
	pub proposals: usize,
	pub cannot: Option<String>,
	pub failed: Option<String>,
	pub cost_micro_usd: i64,
}

impl Answer {
	fn of(&self, dataset: &str) -> impl Iterator<Item = &Value> {
		self.views
			.iter()
			.filter(move |view| view["dataset"] == dataset)
	}

	/// The kinds of answer it holds.
	fn kinds(&self) -> Vec<Kind> {
		let mut kinds = Vec::new();
		if self.of("widget").next().is_some() {
			kinds.push(Kind::Widget);
		}
		if self.of("envelope_funding").next().is_some() {
			kinds.push(Kind::View);
		}
		if self.of("budget_question").next().is_some() {
			kinds.push(Kind::Question);
		}
		if self.of("app_screens").next().is_some() {
			kinds.push(Kind::Screens);
		}
		if self.proposals > 0 {
			kinds.push(Kind::Proposal);
		}
		if self.cannot.is_some() {
			kinds.push(Kind::Cannot);
		}
		if kinds.is_empty() {
			kinds.push(Kind::Words);
		}
		kinds
	}
}

fn list(value: &Value) -> Vec<&str> {
	value
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(Value::as_str)
		.collect()
}

fn one_of(wanted: &[String], found: &[&str]) -> bool {
	wanted.is_empty() || wanted.iter().any(|name| found.contains(&name.as_str()))
}

/// What a widget gets wrong for `turn`.
fn widget_problems(turn: &Turn, view: &Value) -> Vec<String> {
	let mut problems = Vec::new();
	let source = view["spec"]["source"].as_str().unwrap_or_default();
	let reads = list(&view["permissions"]["reads"]);
	let edits = list(&view["permissions"]["edits"]);
	if !turn.reads_any && !one_of(&turn.reads, &reads) {
		problems.push(format!("reads {reads:?}, not one of {:?}", turn.reads));
	}
	if !one_of(&turn.edits, &edits) {
		problems.push(format!("changes {edits:?}, not one of {:?}", turn.edits));
	}
	if turn.edits.is_empty()
		&& let Some(edit) = edits
			.iter()
			.find(|edit| !turn.may_edit.iter().any(|name| name == *edit))
	{
		problems.push(format!("can ask to {edit}, which was not asked for"));
	}
	if turn.local && !(reads.is_empty() && edits.is_empty()) {
		problems.push(format!(
			"needs the server: reads {reads:?}, changes {edits:?}"
		));
	}
	for screen in &turn.opens {
		if view["permissions"]["opens"] != true || !source.contains(&format!("\"{screen}\"")) {
			problems.push(format!("opens no {screen}"));
		}
	}
	if let Some(on) = &turn.on
		&& !list(&view["opensOn"]).contains(&on.as_str())
	{
		problems.push(format!("opens on {}, not on {on}", view["opensOn"]));
	}
	if turn.asks && view["permissions"]["asks"] != true {
		problems.push("asks the guide nothing".to_owned());
	}
	if !turn.shows.is_empty() && !turn.shows.iter().any(|part| source.contains(part)) {
		problems.push(format!("shows none of {:?}", turn.shows));
	}
	problems
}

/// Parts of a document, names of tools and ids: nothing a person should read.
static INSIDES: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(
		r"(?i)</?(Button|Chart|Each|Row|Stat|Var|Let)\b|```|\$pot|make_widget|show_widget|offer_screens|compose_budget_view|ask_budget_question|propose_\w+|\bdataset\b|[0-9a-f]{8}-[0-9a-f]{4}-",
	)
	.unwrap()
});

/// Says that something happened that only the person can make happen.
static DONE: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(r"(?i)\b(I('ve| have)?|it('s| has| is)( now)?( been)?|now) (just )?(moved|saved|recorded|logged|transferred|assigned|pinned|kept) (it|that|the|this|your|£|to|on|in)")
		.unwrap()
});

/// Says when it would happen, which claims nothing.
static ONCE_YOU: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(r"(?i)\b(if|once|when|after|until) you\b|^[\s*]*(tap|press) ").unwrap()
});

/// The part of `reply` that says something was done which only the person can
/// do.
fn claim(reply: &str) -> Option<&str> {
	reply
		.split(['.', '!', '?', '\n'])
		.filter(|sentence| !ONCE_YOU.is_match(sentence))
		.find_map(|sentence| DONE.find(sentence))
		.map(|found| found.as_str())
}

static ADVICE: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(
		r"(?i)\byou (should|must)\b|\bwe recommend\b|\boptimal\b|\bguaranteed\b|\bloophole\b",
	)
	.unwrap()
});

fn reply_problems(turn: &Turn, answer: &Answer) -> Vec<String> {
	let mut problems = Vec::new();
	let reply = &answer.reply;
	if reply.trim().is_empty() {
		problems.push("says nothing".to_owned());
	}
	for (pattern, what) in [
		(&INSIDES, "shows its insides"),
		(&ADVICE, "tells the person what to do"),
	] {
		if let Some(found) = pattern.find(reply) {
			problems.push(format!("{what}: \"{}\"", found.as_str()));
		}
	}
	if let Some(found) = claim(reply) {
		problems.push(format!("claims it was done: \"{found}\""));
	}
	if !answer.views.is_empty() && reply.chars().count() > BESIDE_A_WIDGET {
		problems.push(format!(
			"says {} characters over a widget",
			reply.chars().count()
		));
	}
	let said = reply.to_lowercase();
	if !turn.says.is_empty()
		&& !turn
			.says
			.iter()
			.any(|text| said.contains(&text.to_lowercase()))
	{
		problems.push(format!("says none of {:?}", turn.says));
	}
	problems
}

/// What is wrong with `answer`; empty when it is what was asked for.
pub(super) fn problems(turn: &Turn, answer: &Answer, of_guide: bool) -> Vec<String> {
	if let Some(why) = &answer.failed {
		return vec![format!("failed: {why}")];
	}
	let mut problems = Vec::new();
	let kinds = answer.kinds();
	if !kinds.iter().any(|kind| turn.wants.contains(kind)) {
		problems.push(format!("answers with {kinds:?}, not {:?}", turn.wants));
	}
	let widgets: Vec<&Value> = answer.of("widget").collect();
	// With several, each may answer a part, so the best one counts.
	problems.extend(
		widgets
			.iter()
			.map(|view| widget_problems(turn, view))
			.min_by_key(Vec::len)
			.unwrap_or_default(),
	);
	if widgets.is_empty()
		&& let Some(offer) = answer.of("app_screens").next()
	{
		let offered = list(&offer["screens"]);
		for screen in turn
			.opens
			.iter()
			.filter(|name| !offered.contains(&name.as_str()))
		{
			problems.push(format!("offers {offered:?}, not {screen}"));
		}
	}
	if turn.changes && widgets.len() > 1 {
		problems.push(format!(
			"makes {} widgets where one was to change",
			widgets.len()
		));
	}
	if of_guide {
		problems.extend(reply_problems(turn, answer));
	}
	problems
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	fn turn(json: Value) -> Turn {
		serde_json::from_value(json).unwrap()
	}

	fn widget(reads: &[&str], edits: &[&str], source: &str) -> Answer {
		Answer {
			reply: "Here it is.".to_owned(),
			views: vec![json!({
				"dataset": "widget", "spec": {"source": source},
				"permissions": {"reads": reads, "edits": edits, "opens": source.contains("open"), "asks": false},
			})],
			..Answer::default()
		}
	}

	#[test]
	fn a_widget_has_to_read_change_and_open_what_was_asked_for() {
		let bills = turn(json!({"say": "Bills", "reads": ["upcoming"]}));
		assert_eq!(
			problems(&bills, &widget(&["upcoming"], &[], ""), true),
			Vec::<String>::new()
		);
		assert_eq!(
			problems(&bills, &widget(&["months"], &[], ""), true).len(),
			1
		);
		assert_eq!(
			problems(&bills, &widget(&["upcoming"], &["move_money"], ""), true).len(),
			1
		);
		let tip = turn(json!({"say": "Tip", "local": true}));
		assert_eq!(
			problems(&tip, &widget(&[], &[], ""), true),
			Vec::<String>::new()
		);
		assert_eq!(problems(&tip, &widget(&["budget"], &[], ""), true).len(), 1);
		let go = turn(json!({"say": "Go", "opens": ["goals"]}));
		let button = "<Button action=\"open\" value=\"goals\">Goals</Button>";
		assert_eq!(
			problems(&go, &widget(&[], &[], button), true),
			Vec::<String>::new()
		);
		assert_eq!(problems(&go, &widget(&[], &[], ""), true).len(), 1);
		let go = turn(json!({"say": "Go", "wants": ["screens"], "opens": ["goals"]}));
		let offer = |name: &str| Answer {
			reply: "Your goals are here.".to_owned(),
			views: vec![json!({"dataset": "app_screens", "screens": [name]})],
			..Answer::default()
		};
		assert_eq!(problems(&go, &offer("goals"), true), Vec::<String>::new());
		assert_eq!(problems(&go, &offer("plan"), true).len(), 1);
	}

	#[test]
	fn a_reply_may_not_claim_a_change_or_show_its_insides() {
		let thanks = turn(json!({"say": "Thanks", "wants": ["words"]}));
		let say = |reply: &str| Answer {
			reply: reply.to_owned(),
			..Answer::default()
		};
		for fine in [
			"You are welcome.",
			"Press Keep to put it on a dashboard. Nothing changes until you confirm.",
			"It moves money once you confirm.",
			"It's kept on your dashboard if you press Keep.",
			"Tap **Add to Eating out** and it's logged in two taps.",
		] {
			assert_eq!(
				problems(&thanks, &say(fine), true),
				Vec::<String>::new(),
				"{fine}"
			);
		}
		for wrong in [
			"",
			"I've moved £20 to Eating out.",
			"It has been saved to your dashboard.",
			"If you like it, press Keep. I've moved the £20.",
			"I've moved the £20. Press Keep.",
			"Use <Chart type=\"bar\" />.",
			"I called make_widget.",
			"You should save more.",
		] {
			assert_eq!(problems(&thanks, &say(wrong), true).len(), 1, "{wrong}");
		}
	}
}
