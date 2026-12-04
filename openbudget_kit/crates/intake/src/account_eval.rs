//! Deterministic scoring for the account-understanding eval.
//!
//! Each fixture in `fixtures/accounts.jsonl` is a sentence someone might
//! type or say, the budget's accounts, and what a correct reading proposes:
//! which change, which product (and so which screen), which terms with
//! their exact values, which charge, and whether a question is needed. The
//! scorer compares a reading with that expectation. It never calls a model.

use openbudget_debt::Product;
use serde::Deserialize;
use serde_json::Map;
use serde_json::Value;

use crate::AccountProduct;
use crate::Change;
use crate::Intake;
use crate::Terms;

/// The fixtures, as committed.
pub const FIXTURES: &str = include_str!("../fixtures/accounts.jsonl");

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
	pub id: String,
	pub input: String,
	pub currency: String,
	#[serde(default)]
	pub accounts: Vec<Account>,
	pub expect: Expect,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Account {
	pub name: String,
	pub product: Product,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
	/// The change a correct reading proposes, by its schema name.
	pub change: String,
	/// Other changes that are also acceptable.
	#[serde(default)]
	pub allow_change: Vec<String>,
	/// Acceptable products, the likeliest first.
	#[serde(default)]
	pub product: Vec<AccountProduct>,
	/// Words the label must contain, case ignored.
	#[serde(default)]
	pub label_contains: Vec<String>,
	/// Terms by their schema names. Amounts are minor units in `currency`.
	#[serde(default)]
	pub terms: Map<String, Value>,
	/// Terms that must not appear: values nobody stated.
	#[serde(default)]
	pub forbid: Vec<String>,
	/// The currency of every amount, when not the budget's.
	pub currency: Option<String>,
	#[serde(default)]
	pub charge: Vec<String>,
	pub amount: Option<i64>,
	/// The account a change applies to. `null` expects no hint.
	#[serde(default, deserialize_with = "present")]
	pub account_hint: Option<Option<String>>,
	pub date: Option<String>,
	/// `true` when a question is needed, `false` when one is wrong, or
	/// `"optional"`.
	pub question: Value,
	#[serde(default)]
	pub allow_extra_actions: bool,
}

fn present<'de, D: serde::Deserializer<'de>>(
	deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
	Option::<String>::deserialize(deserializer).map(Some)
}

pub fn fixtures() -> Vec<Fixture> {
	FIXTURES
		.lines()
		.filter(|line| !line.trim().is_empty())
		.map(|line| serde_json::from_str(line).expect("account fixture"))
		.collect()
}

/// One reading's marks. A `None` check did not apply to the fixture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Score {
	/// The reply was valid JSON that passed the schema and its checks.
	pub valid: bool,
	pub change: bool,
	pub product: Option<bool>,
	/// The product leads to the same screen as an expected one: the same
	/// family and the same terms asked.
	pub screen: Option<bool>,
	pub label: Option<bool>,
	/// Expected terms found with the exact value.
	pub terms_right: usize,
	pub terms_expected: usize,
	/// Terms given that the fixture did not expect. Some follow from the
	/// input; this measures restraint, not correctness.
	pub terms_extra: usize,
	/// Forbidden terms that appeared: invented values.
	pub invented: Vec<String>,
	pub currency: Option<bool>,
	pub charge: Option<bool>,
	pub amount: Option<bool>,
	pub hint: Option<bool>,
	pub date: Option<bool>,
	pub question: Option<bool>,
	pub extra_actions: bool,
	/// Every check that applied passed.
	pub pass: bool,
	/// What failed, for the report.
	pub misses: Vec<String>,
}

/// The product's screen: its family and the terms its setup asks for.
pub fn screen(product: Product) -> (openbudget_debt::Family, &'static [openbudget_debt::Field]) {
	(product.family(), product.fields())
}

/// The schema name of a change.
pub fn change_name(change: &Change) -> &'static str {
	match change {
		Change::AddTransactions { .. } => "add_transactions",
		Change::CreateRecurringBill { .. } => "create_recurring_bill",
		Change::AddTaxDeadlineReminder { .. } => "add_tax_deadline_reminder",
		Change::AddAccountOrWallet { .. } => "add_account_or_wallet",
		Change::SetUpAccount { .. } => "set_up_account",
		Change::UpdateAccount { .. } => "update_account",
		Change::AddCharge { .. } => "add_charge",
		Change::Nothing {} => "nothing",
	}
}

/// Scores one reply: the reading, or why it could not be read.
pub fn score(fixture: &Fixture, reading: Result<&Intake, &str>) -> Score {
	let expect = &fixture.expect;
	let mut score = Score::default();
	let intake = match reading {
		Ok(intake) => intake,
		Err(error) => {
			score.misses.push(format!("invalid: {error}"));
			return score;
		}
	};
	score.valid = true;
	let accepted: Vec<&str> = std::iter::once(expect.change.as_str())
		.chain(expect.allow_change.iter().map(String::as_str))
		.collect();
	let found = intake
		.actions
		.iter()
		.find(|action| change_name(&action.change) == expect.change)
		.or_else(|| {
			intake
				.actions
				.iter()
				.find(|action| accepted.contains(&change_name(&action.change)))
		});
	score.extra_actions = intake.actions.len() > 1;
	if score.extra_actions && !expect.allow_extra_actions {
		score
			.misses
			.push(format!("{} actions", intake.actions.len()));
	}
	score.change = found.is_some();
	if !score.change {
		score.misses.push(format!(
			"change {:?}, expected {}",
			intake
				.actions
				.iter()
				.map(|action| change_name(&action.change))
				.collect::<Vec<_>>(),
			expect.change
		));
	}
	let currency = expect.currency.as_deref().unwrap_or(&fixture.currency);
	match found.map(|action| &action.change) {
		Some(Change::SetUpAccount {
			label,
			product,
			terms,
		}) => {
			products(&mut score, expect, Some(*product));
			if !expect.label_contains.is_empty() {
				let label = label.to_lowercase();
				let ok = expect
					.label_contains
					.iter()
					.all(|word| label.contains(&word.to_lowercase()));
				score.label = Some(ok);
				if !ok {
					score.misses.push(format!("label {label:?}"));
				}
			}
			compare_terms(&mut score, expect, terms, currency);
		}
		Some(Change::UpdateAccount {
			account_hint,
			product,
			terms,
		}) => {
			if !expect.product.is_empty() {
				products(&mut score, expect, *product);
			}
			hint(&mut score, expect, account_hint.as_deref());
			compare_terms(&mut score, expect, terms, currency);
		}
		Some(Change::AddCharge {
			account_hint,
			charge,
			amount,
			date,
		}) => {
			let name = serde_json::to_value(charge)
				.ok()
				.and_then(|value| value.as_str().map(str::to_owned))
				.unwrap_or_default();
			let ok = expect.charge.contains(&name);
			score.charge = Some(ok);
			if !ok {
				score.misses.push(format!("charge {name}"));
			}
			if let Some(expected) = expect.amount {
				let ok = amount.minor == expected && amount.currency.as_str() == currency;
				score.amount = Some(ok);
				if !ok {
					score.misses.push(format!(
						"amount {} {}",
						amount.minor,
						amount.currency.as_str()
					));
				}
			}
			hint(&mut score, expect, account_hint.as_deref());
			if let Some(expected) = &expect.date {
				let ok = date.is_some_and(|date| date.naive().to_string() == *expected);
				score.date = Some(ok);
				if !ok {
					score.misses.push(format!("date {date:?}"));
				}
			}
		}
		_ => {}
	}
	score.question = match &expect.question {
		Value::Bool(needed) => Some(intake.question.is_some() == *needed),
		_ => None,
	};
	if score.question == Some(false) {
		score.misses.push(
			if intake.question.is_some() {
				"asked a question"
			} else {
				"asked no question"
			}
			.into(),
		);
	}
	score.pass = score.valid
		&& score.change
		&& (!score.extra_actions || expect.allow_extra_actions)
		&& score.invented.is_empty()
		&& score.terms_right == score.terms_expected
		&& [
			score.product,
			score.screen,
			score.label,
			score.currency,
			score.charge,
			score.amount,
			score.hint,
			score.date,
			score.question,
		]
		.into_iter()
		.all(|check| check != Some(false));
	score
}

fn products(score: &mut Score, expect: &Expect, product: Option<AccountProduct>) {
	let Some(product) = product else {
		score.product = Some(false);
		score.screen = Some(false);
		score.misses.push("no product".into());
		return;
	};
	score.product = Some(expect.product.contains(&product));
	let shown = screen(product.into());
	score.screen = Some(
		expect
			.product
			.iter()
			.any(|expected| screen((*expected).into()) == shown),
	);
	if score.product == Some(false) {
		score.misses.push(format!("product {product:?}"));
	}
}

fn hint(score: &mut Score, expect: &Expect, hint: Option<&str>) {
	if let Some(expected) = &expect.account_hint {
		let ok = hint == expected.as_deref();
		score.hint = Some(ok);
		if !ok {
			score.misses.push(format!("account {hint:?}"));
		}
	}
}

fn compare_terms(score: &mut Score, expect: &Expect, terms: &Terms, currency: &str) {
	let Ok(Value::Object(given)) = serde_json::to_value(terms) else {
		return;
	};
	score.terms_expected = expect.terms.len();
	let mut currencies_ok = true;
	for (key, value) in &given {
		if let Some(code) = value.get("currency").and_then(Value::as_str)
			&& code != currency
		{
			currencies_ok = false;
		}
		if expect.forbid.contains(key) {
			score.invented.push(key.clone());
			score.misses.push(format!("invented {key}"));
		} else if !expect.terms.contains_key(key) {
			score.terms_extra += 1;
		}
	}
	for (key, expected) in &expect.terms {
		let actual = given
			.get(key)
			.map(|value| value.get("minor").unwrap_or(value));
		if actual.is_some_and(|actual| same(actual, expected)) {
			score.terms_right += 1;
		} else {
			score
				.misses
				.push(format!("{key} {actual:?}, expected {expected}"));
		}
	}
	if given.values().any(|value| value.get("currency").is_some()) {
		score.currency = Some(currencies_ok);
		if !currencies_ok {
			score.misses.push("currency".into());
		}
	}
}

fn same(actual: &Value, expected: &Value) -> bool {
	match (actual, expected) {
		(Value::String(actual), Value::String(expected)) => {
			let actual = actual.to_lowercase();
			let expected = expected.to_lowercase();
			actual == expected || actual.contains(&expected)
		}
		_ => actual == expected,
	}
}

/// Totals over many scored replies.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
	pub replies: usize,
	pub valid: usize,
	pub pass: usize,
	pub change: usize,
	pub product: (usize, usize),
	pub screen: (usize, usize),
	pub terms: (usize, usize),
	pub terms_extra: usize,
	pub invented: usize,
	pub charge: (usize, usize),
	pub amount: (usize, usize),
	pub hint: (usize, usize),
	pub question: (usize, usize),
}

impl Totals {
	pub fn add(&mut self, score: &Score) {
		let tally = |pair: &mut (usize, usize), check: Option<bool>| {
			if let Some(ok) = check {
				pair.0 += usize::from(ok);
				pair.1 += 1;
			}
		};
		self.replies += 1;
		self.valid += usize::from(score.valid);
		self.pass += usize::from(score.pass);
		self.change += usize::from(score.change);
		tally(&mut self.product, score.product);
		tally(&mut self.screen, score.screen);
		self.terms.0 += score.terms_right;
		self.terms.1 += score.terms_expected;
		self.terms_extra += score.terms_extra;
		self.invented += score.invented.len();
		tally(&mut self.charge, score.charge);
		tally(&mut self.amount, score.amount);
		tally(&mut self.hint, score.hint);
		tally(&mut self.question, score.question);
	}
}

/// The reply a perfect reader would give for a fixture, built from its
/// expectation. Used to check that the fixtures and the scorer agree.
pub fn ideal(fixture: &Fixture) -> Value {
	let expect = &fixture.expect;
	let currency = expect.currency.as_deref().unwrap_or(&fixture.currency);
	let mut terms = Map::new();
	for (key, value) in &expect.terms {
		let money = matches!(
			key.as_str(),
			"balance"
				| "credit_limit"
				| "minimum_floor"
				| "monthly_payment"
				| "principal"
				| "deposit" | "final_payment"
		);
		terms.insert(
			key.clone(),
			if money {
				serde_json::json!({"minor": value, "currency": currency})
			} else {
				value.clone()
			},
		);
	}
	let hint = expect.account_hint.clone().flatten();
	let change = match expect.change.as_str() {
		"set_up_account" => {
			serde_json::json!({
				"type": "set_up_account",
				"label": expect.label_contains.first().cloned().unwrap_or_else(|| "Account".into()),
				"product": expect.product.first(),
				"terms": terms,
			})
		}
		"update_account" => {
			serde_json::json!({
				"type": "update_account",
				"account_hint": hint,
				"product": expect.product.first(),
				"terms": terms,
			})
		}
		"add_charge" => {
			serde_json::json!({
				"type": "add_charge",
				"account_hint": hint,
				"charge": expect.charge.first(),
				"amount": {"minor": expect.amount, "currency": currency},
				"date": expect.date,
			})
		}
		"add_transactions" => {
			serde_json::json!({"type": "add_transactions", "source": "document_total", "account_hint": null})
		}
		_ => serde_json::json!({"type": "nothing"}),
	};
	let mut reply = serde_json::json!({
		"kind": if expect.change == "add_transactions" { "payment_confirmation" } else if expect.change == "nothing" { "unsure" } else { "account_details" },
		"confidence": "high",
		"actions": [{"summary": "Proposed change", "change": change}],
	});
	if expect.change == "add_transactions" {
		reply["total"] = serde_json::json!({"minor": 450, "currency": currency});
	}
	if expect.question == Value::Bool(true) {
		reply["question"] = Value::from("Which account was it?");
	}
	reply
}
