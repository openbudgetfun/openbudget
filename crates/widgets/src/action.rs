//! What a widget's buttons can ask for.
//!
//! [`actions`] describes them to the agent that writes the widget, and to the
//! renderer that refuses a value the action does not take. [`Press::read`]
//! turns what arrived at the server into a typed request, with money as whole
//! minor units, whatever sent it.

use std::collections::BTreeMap;
use std::fmt;

use leptoskit_agent_ui::ActionSpec;
use leptoskit_agent_ui::Prop;
use serde_json::Map;
use serde_json::Value as Json;

use crate::view::value_from_json;

/// How far ahead a plan edit reaches: this month or next.
pub const MONTHS_AHEAD: u32 = 1;

/// The most envelopes one `set_budgets` changes.
const MOST_BUDGETS: usize = 100;
/// The largest amount an edit takes, in minor units.
const LARGEST_MINOR: i64 = 9_007_199_254_740_991;

/// A screen of the app that a button can open.
#[derive(Debug)]
pub struct Screen {
	pub name: &'static str,
	/// What people do there, for an agent choosing one.
	pub summary: &'static str,
}

const fn screen(name: &'static str, summary: &'static str) -> Screen {
	Screen { name, summary }
}

/// The screens `open` goes to. The names are fixed, so nothing an agent
/// writes can open an address or another person's budget.
pub const SCREENS: &[Screen] = &[
	screen("plan", "envelopes, and what each is given this month"),
	screen("spending", "every transaction, to search, add or correct"),
	screen("accounts", "accounts and their balances"),
	screen("reflect", "reports on spending, income and net worth"),
	screen("recurring", "regular bills and income"),
	screen("goals", "goals, and what each takes a month"),
	screen("dashboards", "the widgets they keep"),
	screen("gallery", "widgets other people share"),
	screen(
		"cut_spending",
		"subscriptions and habits that cost the most",
	),
	screen(
		"what_if",
		"what buying a home, a car or something else would do",
	),
	screen("imagine", "how life would look on another income"),
	screen(
		"fines",
		"parking tickets, penalties and late fees: adding one, and their deadlines",
	),
	screen("payees", "the shops and people they pay"),
	screen(
		"rules",
		"rules that put payments in envelopes by themselves",
	),
	screen("taxes", "tax figures and deadlines"),
	screen("import", "bringing in data from a file or another app"),
	screen("settings", "the budget, how the app looks and the account"),
];

/// The screen called `name`.
#[must_use]
pub fn screen_named(name: &str) -> Option<&'static Screen> {
	SCREENS.iter().find(|screen| screen.name == name)
}

/// What a goal asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalKind {
	/// This much every month.
	Monthly,
	/// This much in the envelope.
	Balance,
	/// This much by a day.
	ByDate,
}

/// A change to a budget a button asks for. Nothing is changed by reading one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
	MoveMoney {
		from: String,
		to: String,
		amount_minor: i64,
		months_ahead: u32,
	},
	/// Gives an envelope this much more, or takes it back when negative.
	AssignMoney {
		envelope: String,
		amount_minor: i64,
		months_ahead: u32,
	},
	/// What each envelope is given in the month, replacing what it was.
	SetBudgets {
		budgets: BTreeMap<String, i64>,
		months_ahead: u32,
	},
	SetGoal {
		envelope: String,
		kind: GoalKind,
		amount_minor: i64,
		/// `2027-03-09`, for [`GoalKind::ByDate`].
		date: Option<String>,
	},
	RemoveGoal {
		envelope: String,
	},
	AddTransaction {
		/// Whether it is money in.
		income: bool,
		account: String,
		envelope: Option<String>,
		payee: String,
		amount_minor: i64,
		/// `2027-03-09`, or today without one.
		date: Option<String>,
		note: Option<String>,
	},
	Categorise {
		transaction: String,
		envelope: String,
	},
}

/// What pressing a button asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
	/// A change the person has to confirm.
	Edit(Edit),
	/// The name of one of [`SCREENS`].
	Open(&'static str),
	/// A question for the Money guide.
	Ask(String),
}

/// A press that names no action, or a value its action does not take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditError(pub String);

impl fmt::Display for EditError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

impl std::error::Error for EditError {}

fn amount(summary: &str) -> Prop {
	Prop::number("amount", summary)
}

fn months_ahead() -> Prop {
	Prop::number(
		"month",
		"0 for this month, 1 for next month; this month when left out.",
	)
	.range(0.0, f64::from(MONTHS_AHEAD))
	.whole()
}

fn row(name: &str, summary: &str) -> Prop {
	Prop::text(name, summary).required().max_chars(64)
}

/// Every action a widget's buttons may send.
#[must_use]
pub fn actions() -> Vec<ActionSpec> {
	const SPENDING: &str = "Records a transaction in the person's budget.";
	let transaction = |name: &str, summary: String, envelope: Prop, example: &str| {
		ActionSpec::new(name, summary)
			.field(row("account", "The account's `id`."))
			.field(envelope)
			.field(amount("A positive amount.").required().range(0.0, 1e12))
			.field(
				Prop::text("payee", "Who it was with.")
					.required()
					.max_chars(120),
			)
			.field(
				Prop::text(
					"date",
					"The day, such as `2027-03-09`; today when left out.",
				)
				.max_chars(10),
			)
			.field(Prop::text("note", "A note on it.").max_chars(200))
			.example(example)
	};
	vec![
		ActionSpec::new(
			"move_money",
			"Moves money from one envelope to another. The person confirms it first.",
		)
		.field(row("from", "The `id` of the envelope it leaves."))
		.field(row("to", "The `id` of the envelope it goes to."))
		.field(amount("A positive amount.").required().range(0.0, 1e12))
		.field(months_ahead())
		.example("<Button action=\"move_money\" value={{from: from, to: settings.pot.id, amount: amount}}>Move it</Button>"),
		ActionSpec::new(
			"assign_money",
			"Gives an envelope more of the money that is ready to assign, or takes it back with a negative amount. The \
			 person confirms it first.",
		)
		.field(row("envelope", "The envelope's `id`."))
		.field(amount("What to add to it this month.").required().range(-1e12, 1e12))
		.field(months_ahead())
		.example("<Button action=\"assign_money\" value={{envelope: pot.id, amount: pot.needed}}>Fund it</Button>"),
		ActionSpec::new(
			"set_budgets",
			"Sets what envelopes are given in the month, replacing what they were given. The person confirms it first.",
		)
		.field(
			Prop::any("budgets", "A record from each envelope's `id` to its new amount: the variable an `<EditList>` changes.")
				.required(),
		)
		.field(months_ahead())
		.example("<Button action=\"set_budgets\" value={{budgets: changes}}>Save the plan</Button>"),
		ActionSpec::new("set_goal", "Gives an envelope a goal, or changes the one it has. The person confirms it first.")
			.field(row("envelope", "The envelope's `id`."))
			.field(
				Prop::text("kind", "`monthly`: this much every month. `balance`: this much in it. `byDate`: this much by `date`.")
					.required()
					.one_of(["monthly", "balance", "byDate"]),
			)
			.field(amount("A positive amount.").required().range(0.0, 1e12))
			.field(Prop::text("date", "The day, such as `2027-03-09`, for `byDate`.").max_chars(10))
			.example("<Button action=\"set_goal\" value={{envelope: pot.id, kind: \"balance\", amount: target}}>Save this goal</Button>"),
		ActionSpec::new("remove_goal", "Removes an envelope's goal. The person confirms it first.")
			.field(row("envelope", "The envelope's `id`."))
			.example("<Button action=\"remove_goal\" value={{envelope: pot.id}} variant=\"secondary\">Remove the goal</Button>"),
		transaction(
			"add_spending",
			format!("{SPENDING} Money out. The person confirms it first."),
			Prop::text("envelope", "The `id` of the envelope it comes from.").max_chars(64),
			"<Button action=\"add_spending\" value={{account: settings.account.id, envelope: settings.pot.id, amount: price, payee: shop}}>Add it</Button>",
		),
		transaction(
			"add_income",
			format!("{SPENDING} Money in, which becomes ready to assign. The person confirms it first."),
			Prop::text("envelope", "The `id` of an envelope it goes straight to, for a refund.").max_chars(64),
			"<Button action=\"add_income\" value={{account: settings.account.id, amount: pay, payee: \"Freelance\"}}>Add it</Button>",
		),
		ActionSpec::new("categorise", "Puts a transaction in an envelope. The person confirms it first.")
			.field(row("transaction", "The transaction's `id`."))
			.field(row("envelope", "The envelope's `id`."))
			.example("<Button action=\"categorise\" value={{transaction: item.id, envelope: choice}}>Save</Button>"),
		ActionSpec::new("open", "Opens one of the app's screens.")
			.value(
				Prop::text(
					"value",
					format!(
						"The screen. {}.",
						SCREENS
							.iter()
							.map(|screen| format!("`{}`: {}", screen.name, screen.summary))
							.collect::<Vec<_>>()
							.join("; ")
					),
				)
				.required()
				.one_of(SCREENS.iter().map(|screen| screen.name)),
			)
			.example("<Button action=\"open\" value=\"plan\" variant=\"secondary\">Open the plan</Button>"),
		ActionSpec::new("ask", "Asks the Money guide a question, as if the person had typed it.")
			.value(Prop::text("value", "The question, in the person's words.").required().max_chars(300))
			.example("<Button action=\"ask\" value=\"Why was November so high?\" variant=\"secondary\">Ask why</Button>"),
	]
}

/// Whether `action` changes a budget, so the person has to confirm it.
#[must_use]
pub fn is_edit(action: &str) -> bool {
	!matches!(action, "open" | "ask")
}

/// `amount`, in whole currency units as a document has it, as minor units:
/// rounded once, on its decimal digits, never by multiplying.
#[must_use]
pub fn minor_units(amount: f64, decimals: u8) -> Option<i64> {
	if !amount.is_finite() {
		return None;
	}
	let text = format!("{amount:.*}", usize::from(decimals));
	openbudget_money::parse_money_input(&text, decimals, true)
		.filter(|minor| (-LARGEST_MINOR..=LARGEST_MINOR).contains(minor))
}

struct Fields<'a> {
	action: &'a str,
	given: Map<String, Json>,
	decimals: u8,
}

impl Fields<'_> {
	fn wrong(&self, problem: impl fmt::Display) -> EditError {
		EditError(format!("the action `{}`: {problem}", self.action))
	}

	fn text(&self, name: &str) -> Option<String> {
		match self.given.get(name)? {
			Json::String(text) => Some(text.trim().to_owned()).filter(|text| !text.is_empty()),
			_ => None,
		}
	}

	fn required(&self, name: &str) -> Result<String, EditError> {
		self.text(name)
			.ok_or_else(|| self.wrong(format!("`{name}` is empty")))
	}

	fn amount(&self, name: &str) -> Result<i64, EditError> {
		self.given
			.get(name)
			.and_then(Json::as_f64)
			.and_then(|amount| minor_units(amount, self.decimals))
			.ok_or_else(|| self.wrong(format!("`{name}` is not an amount")))
	}

	fn positive(&self, name: &str) -> Result<i64, EditError> {
		let minor = self.amount(name)?;
		if minor <= 0 {
			return Err(self.wrong(format!("`{name}` must be more than zero")));
		}
		Ok(minor)
	}

	fn months_ahead(&self) -> u32 {
		// The spec already holds it to a whole number in range.
		if self.given.get("month").and_then(Json::as_f64) == Some(1.0) {
			1
		} else {
			0
		}
	}

	fn date(&self) -> Result<Option<String>, EditError> {
		let Some(date) = self.text("date") else {
			return Ok(None);
		};
		if is_day(&date) {
			Ok(Some(date))
		} else {
			Err(self.wrong("`date` is a day such as `2027-03-09`"))
		}
	}
}

/// Whether `text` is a day the calendar has, as `2027-03-09`.
fn is_day(text: &str) -> bool {
	let bytes = text.as_bytes();
	if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
		return false;
	}
	let number =
		|range: std::ops::Range<usize>| text.get(range).and_then(|part| part.parse::<u32>().ok());
	let (Some(year), Some(month), Some(day)) = (number(0..4), number(5..7), number(8..10)) else {
		return false;
	};
	let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
	let days = match month {
		1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
		4 | 6 | 9 | 11 => 30,
		2 if leap => 29,
		2 => 28,
		_ => return false,
	};
	(1900..=2200).contains(&year) && (1..=days).contains(&day)
}

impl Press {
	/// Reads the press of a button that sent `action` with `value`, for a
	/// budget whose currency has `decimals`.
	///
	/// # Errors
	///
	/// When there is no such action, or it does not take the value.
	pub fn read(action: &str, value: &Json, decimals: u8) -> Result<Self, EditError> {
		let spec = actions()
			.into_iter()
			.find(|spec| spec.name() == action)
			.ok_or_else(|| EditError("there is no such action".to_owned()))?;
		let typed =
			value_from_json(value).ok_or_else(|| EditError("the value is too large".to_owned()))?;
		spec.check(&typed).map_err(EditError)?;
		match action {
			"open" => {
				let screen = value.as_str().unwrap_or_default();
				return screen_named(screen)
					.map(|screen| Self::Open(screen.name))
					.ok_or_else(|| EditError("there is no such screen".to_owned()));
			}
			"ask" => {
				let question = value.as_str().unwrap_or_default().trim();
				if question.is_empty() {
					return Err(EditError("the question is empty".to_owned()));
				}
				return Ok(Self::Ask(question.to_owned()));
			}
			_ => {}
		}
		let fields = Fields {
			action,
			given: value.as_object().cloned().unwrap_or_default(),
			decimals,
		};
		Edit::read(&fields).map(Self::Edit)
	}
}

impl Edit {
	fn read(fields: &Fields<'_>) -> Result<Self, EditError> {
		Ok(match fields.action {
			"move_money" => {
				let (from, to) = (fields.required("from")?, fields.required("to")?);
				if from == to {
					return Err(fields.wrong("`from` and `to` are the same envelope"));
				}
				Self::MoveMoney {
					from,
					to,
					amount_minor: fields.positive("amount")?,
					months_ahead: fields.months_ahead(),
				}
			}
			"assign_money" => {
				let amount_minor = fields.amount("amount")?;
				if amount_minor == 0 {
					return Err(fields.wrong("`amount` is zero"));
				}
				Self::AssignMoney {
					envelope: fields.required("envelope")?,
					amount_minor,
					months_ahead: fields.months_ahead(),
				}
			}
			"set_budgets" => {
				let changes = fields
					.given
					.get("budgets")
					.and_then(Json::as_object)
					.ok_or_else(|| {
						fields.wrong("`budgets` is a record from each envelope's id to its amount")
					})?;
				if changes.is_empty() {
					return Err(fields.wrong("nothing was changed"));
				}
				if changes.len() > MOST_BUDGETS {
					return Err(fields.wrong(format!(
						"it changes at most {MOST_BUDGETS} envelopes at once"
					)));
				}
				let budgets = changes
					.iter()
					.map(|(envelope, amount)| {
						let minor = amount
							.as_f64()
							.and_then(|amount| minor_units(amount, fields.decimals))
							.ok_or_else(|| fields.wrong("each budget is an amount"))?;
						Ok((envelope.clone(), minor))
					})
					.collect::<Result<_, EditError>>()?;
				Self::SetBudgets {
					budgets,
					months_ahead: fields.months_ahead(),
				}
			}
			"set_goal" => {
				let kind = match fields.required("kind")?.as_str() {
					"monthly" => GoalKind::Monthly,
					"balance" => GoalKind::Balance,
					_ => GoalKind::ByDate,
				};
				let date = fields.date()?;
				if kind == GoalKind::ByDate && date.is_none() {
					return Err(fields.wrong("a goal `byDate` needs a `date`"));
				}
				Self::SetGoal {
					envelope: fields.required("envelope")?,
					kind,
					amount_minor: fields.positive("amount")?,
					date: date.filter(|_| kind == GoalKind::ByDate),
				}
			}
			"remove_goal" => Self::RemoveGoal {
				envelope: fields.required("envelope")?,
			},
			"add_spending" | "add_income" => Self::AddTransaction {
				income: fields.action == "add_income",
				account: fields.required("account")?,
				envelope: fields.text("envelope"),
				payee: fields.required("payee")?,
				amount_minor: fields.positive("amount")?,
				date: fields.date()?,
				note: fields.text("note"),
			},
			"categorise" => Self::Categorise {
				transaction: fields.required("transaction")?,
				envelope: fields.required("envelope")?,
			},
			_ => return Err(EditError("there is no such action".to_owned())),
		})
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	fn read(action: &str, value: Json) -> Result<Press, EditError> {
		Press::read(action, &value, 2)
	}

	#[test]
	fn amounts_become_minor_units_by_their_digits() {
		assert_eq!(minor_units(20.0, 2), Some(2000));
		assert_eq!(minor_units(0.1 + 0.2, 2), Some(30));
		assert_eq!(minor_units(1.005, 2), Some(100));
		assert_eq!(minor_units(33.333_333, 2), Some(3333));
		assert_eq!(minor_units(-4.5, 2), Some(-450));
		assert_eq!(minor_units(1200.0, 0), Some(1200));
		assert_eq!(minor_units(f64::NAN, 2), None);
		assert_eq!(minor_units(f64::INFINITY, 2), None);
		assert_eq!(minor_units(1e30, 2), None);
	}

	#[test]
	fn a_press_reads_as_a_typed_edit() {
		assert_eq!(
			read(
				"move_money",
				json!({"from": "a", "to": "b", "amount": 12.5, "month": 1})
			),
			Ok(Press::Edit(Edit::MoveMoney {
				from: "a".into(),
				to: "b".into(),
				amount_minor: 1250,
				months_ahead: 1,
			}))
		);
		assert_eq!(
			read("set_budgets", json!({"budgets": {"a": 10, "b": 0}})),
			Ok(Press::Edit(Edit::SetBudgets {
				budgets: BTreeMap::from([("a".into(), 1000), ("b".into(), 0)]),
				months_ahead: 0,
			}))
		);
		assert_eq!(read("open", json!("plan")), Ok(Press::Open("plan")));
		assert_eq!(read("ask", json!(" Why? ")), Ok(Press::Ask("Why?".into())));
	}

	#[test]
	fn a_press_that_makes_no_sense_is_refused() {
		for (action, value) in [
			("delete_everything", json!({})),
			("move_money", json!({"from": "a", "to": "a", "amount": 5})),
			("move_money", json!({"from": "a", "to": "b", "amount": -5})),
			(
				"move_money",
				json!({"from": "a", "to": "b", "amount": 0.001}),
			),
			("move_money", json!({"from": "a", "to": "b"})),
			(
				"move_money",
				json!({"from": "a", "to": "b", "amount": 5, "month": 2}),
			),
			(
				"move_money",
				json!({"from": "a", "to": "b", "amount": 5, "entityId": "other"}),
			),
			(
				"move_money",
				json!({"from": "a", "to": "b", "amount": "lots"}),
			),
			("move_money", json!("a")),
			("assign_money", json!({"envelope": "a", "amount": 0})),
			("set_budgets", json!({"budgets": {}})),
			("set_budgets", json!({"budgets": {"a": "ten"}})),
			("set_budgets", json!({"budgets": [1, 2]})),
			(
				"set_goal",
				json!({"envelope": "a", "kind": "byDate", "amount": 5}),
			),
			(
				"set_goal",
				json!({"envelope": "a", "kind": "never", "amount": 5}),
			),
			(
				"add_spending",
				json!({"account": "a", "amount": 5, "payee": " "}),
			),
			(
				"add_spending",
				json!({"account": "a", "amount": 5, "payee": "Shop", "date": "2027-02-30"}),
			),
			("open", json!("https://example.com")),
			("ask", json!("  ")),
			("ask", json!("x".repeat(301))),
		] {
			assert!(
				read(action, value.clone()).is_err(),
				"{action} took {value}"
			);
		}
		let many: Map<String, Json> = (0..101).map(|n| (n.to_string(), json!(1))).collect();
		assert!(read("set_budgets", json!({"budgets": many})).is_err());
	}

	#[test]
	fn every_action_is_an_edit_or_harmless() {
		let edits: Vec<_> = actions()
			.iter()
			.filter(|spec| is_edit(spec.name()))
			.map(|spec| spec.name().to_owned())
			.collect();
		assert_eq!(
			edits,
			[
				"move_money",
				"assign_money",
				"set_budgets",
				"set_goal",
				"remove_goal",
				"add_spending",
				"add_income",
				"categorise",
			]
		);
		for spec in actions().iter().filter(|spec| is_edit(spec.name())) {
			assert!(
				spec.summary().contains("The person confirms it first."),
				"{}",
				spec.name()
			);
		}
	}

	#[test]
	fn days_are_ones_the_calendar_has() {
		assert!(is_day("2028-02-29"));
		assert!(!is_day("2027-02-29"));
		assert!(!is_day("2027-13-01"));
		assert!(!is_day("27-01-01"));
		assert!(!is_day("2027-1-001"));
		assert!(!is_day("2027/01/01"));
	}
}
