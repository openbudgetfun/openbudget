//! Reading a budget and adding a transaction.

use chrono::NaiveDate;
use openbudget_money::MAX_SAFE_MINOR;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_money::parse_money_input;
use serde_json::Value;
use serde_json::json;

use crate::auth::Session;
use crate::error::Error;
use crate::error::Kind;
use crate::error::Result;
use crate::mcp::only_reads;
use crate::mcp::raise;
use crate::store::Budget;
use crate::store::Level;
use crate::ui::Align;
use crate::ui::Table;
use crate::ui::bold;
use crate::ui::clean;

/// The rows under `key` in a tool's answer.
fn rows<'a>(data: &'a Value, key: &str) -> &'a [Value] {
	data[key].as_array().map_or(&[], Vec::as_slice)
}

fn text(row: &Value, key: &str) -> String {
	row[key].as_str().unwrap_or_default().to_owned()
}

/// Whole minor units as money, or nothing when there is no amount.
fn money(minor: &Value, currency: &str) -> String {
	minor
		.as_i64()
		.map(|minor| format_minor_for_code(minor, currency))
		.unwrap_or_default()
}

/// `creditCard` and `credit_card` as `Credit card`.
fn words(name: &str) -> String {
	let mut out = String::new();
	for (index, c) in name.chars().enumerate() {
		match c {
			'_' | '-' => out.push(' '),
			_ if index == 0 => out.extend(c.to_uppercase()),
			_ if c.is_uppercase() => {
				out.push(' ');
				out.extend(c.to_lowercase());
			}
			_ => out.push(c),
		}
	}
	out
}

fn print_json(data: &Value) {
	println!("{data:#}");
}

/// The one row called `wanted`, by name in any case or by id.
fn named<'a>(what: &str, rows: &'a [Value], wanted: &str) -> Result<&'a Value> {
	let wanted_name = wanted.trim().to_lowercase();
	let found: Vec<&Value> = rows
		.iter()
		.filter(|row| row["id"] == wanted.trim() || text(row, "name").to_lowercase() == wanted_name)
		.collect();
	match found[..] {
		[one] => Ok(one),
		[] => Err(
			Error::failed(format!("There is no {what} called \"{}\".", clean(wanted)))
				.next(choices(what, rows)),
		),
		_ => Err(Error::failed(format!(
			"There is more than one {what} called \"{}\".",
			clean(wanted)
		))
		.next(format!(
			"Use its id instead of its name. Add `--json` to list the {what}s with their ids."
		))),
	}
}

fn choices(what: &str, rows: &[Value]) -> String {
	if rows.is_empty() {
		return format!("This budget has no {what}s yet. Add one in OpenBudget.");
	}
	let names: Vec<String> = rows.iter().map(|row| clean(&text(row, "name"))).collect();
	format!("You have: {}.", names.join(", "))
}

/// The budget a command is about: the one named, the remembered one, or the
/// only one there is.
pub fn budget(session: &Session, wanted: Option<&str>) -> Result<Budget> {
	let server = session.http().server();
	if wanted.is_none() {
		let kept = session
			.store()
			.settings()?
			.servers
			.remove(server.origin())
			.and_then(|known| known.budget);
		if let Some(kept) = kept {
			return Ok(kept);
		}
	}
	let data = session.call("list_entities", &json!({}))?;
	let all = rows(&data, "entities");
	let chosen = if let Some(wanted) = wanted {
		named("budget", all, wanted)?
	} else {
		let open: Vec<&Value> = all
			.iter()
			.filter(|budget| budget["isArchived"] != true)
			.collect();
		match open[..] {
			[one] => one,
			[] => {
				return Err(
					Error::failed("You have no budgets yet.").next("Make one in OpenBudget first.")
				);
			}
			_ => {
				return Err(
					Error::usage("You have more than one budget, so say which.").next(format!(
						"{} Add `--budget NAME`, or run `openbudget budgets --use NAME` to remember one.",
						choices("budget", all)
					)),
				);
			}
		}
	};
	Ok(Budget {
		id: text(chosen, "id"),
		name: text(chosen, "name"),
	})
}

pub fn budgets(session: &Session, remember: Option<&str>, as_json: bool) -> Result<()> {
	let server = session.http().server();
	if let Some(name) = remember {
		let budget = budget(session, Some(name))?;
		let lock = session.store().lock()?;
		session.store().change_settings(&lock, |settings| {
			settings
				.servers
				.entry(server.origin().to_owned())
				.or_default()
				.budget = Some(budget.clone());
		})?;
		if as_json {
			print_json(&json!({"budget": budget}));
		} else {
			println!(
				"Commands now use {} unless you add --budget.",
				bold(&clean(&budget.name))
			);
		}
		return Ok(());
	}
	let data = session.call("list_entities", &json!({}))?;
	if as_json {
		print_json(&data);
		return Ok(());
	}
	let default = session
		.store()
		.settings()?
		.servers
		.remove(server.origin())
		.and_then(|known| known.budget)
		.map(|budget| budget.id);
	let mut table = Table::new(&[
		("NAME", Align::Left),
		("KIND", Align::Left),
		("COUNTRY", Align::Left),
		("CURRENCY", Align::Left),
		("", Align::Left),
	]);
	for budget in rows(&data, "entities") {
		let mut notes = Vec::new();
		if default.as_deref() == budget["id"].as_str() {
			notes.push("default");
		}
		if budget["isArchived"] == true {
			notes.push("archived");
		}
		table.row([
			text(budget, "name"),
			words(&text(budget, "kind")),
			text(budget, "countryCode"),
			text(budget, "baseCurrencyCode"),
			notes.join(", "),
		]);
	}
	show(
		&table,
		"You have no budgets yet. Make one in OpenBudget first.",
	);
	Ok(())
}

fn show(table: &Table, when_empty: &str) {
	if table.is_empty() {
		println!("{when_empty}");
	} else {
		table.print();
	}
}

pub fn accounts(session: &Session, budget: &Budget, closed: bool, as_json: bool) -> Result<()> {
	let data = session.call(
		"list_accounts",
		&json!({"entityId": budget.id, "includeClosed": closed}),
	)?;
	if as_json {
		print_json(&data);
		return Ok(());
	}
	let mut table = Table::new(&[
		("NAME", Align::Left),
		("KIND", Align::Left),
		("BALANCE", Align::Right),
		("CURRENCY", Align::Left),
		("", Align::Left),
	]);
	for account in rows(&data, "accounts") {
		let currency = text(account, "currencyCode");
		let note = match (account["closed"] == true, account["onBudget"] == false) {
			(true, _) => "closed",
			(false, true) => "not in the envelope plan",
			(false, false) => "",
		};
		table.row([
			text(account, "name"),
			words(&text(account, "kind")),
			money(&account["balanceMinor"], &currency),
			currency,
			note.to_owned(),
		]);
	}
	show(&table, "This budget has no accounts yet.");
	Ok(())
}

/// A month as typed, `2026-12` or `202612`, as the tools take it.
pub fn month(text: &str) -> std::result::Result<i32, String> {
	let digits: String = text.chars().filter(|c| *c != '-').collect();
	let valid = digits.len() == 6
		&& digits.bytes().all(|b| b.is_ascii_digit())
		&& NaiveDate::parse_from_str(&format!("{digits}01"), "%Y%m%d").is_ok();
	digits
		.parse()
		.ok()
		.filter(|_| valid)
		.ok_or_else(|| "write a month like 2026-12".to_owned())
}

/// A date as typed.
pub fn date(text: &str) -> std::result::Result<NaiveDate, String> {
	NaiveDate::parse_from_str(text, "%Y-%m-%d")
		.map_err(|_| "write a date like 2026-12-31".to_owned())
}

fn month_name(month: &Value) -> String {
	month
		.as_i64()
		.and_then(|month| NaiveDate::parse_from_str(&format!("{month}01"), "%Y%m%d").ok())
		.map(|first| first.format("%B %Y").to_string())
		.unwrap_or_default()
}

pub fn envelopes(
	session: &Session,
	budget: &Budget,
	month: Option<i32>,
	as_json: bool,
) -> Result<()> {
	let data = session.call(
		"list_envelopes",
		&json!({"entityId": budget.id, "month": month}),
	)?;
	if as_json {
		print_json(&data);
		return Ok(());
	}
	let currency = text(&data, "currencyCode");
	println!(
		"{}  {} Ready to Assign",
		bold(&format!(
			"{}, {}",
			clean(&text(&data, "entityName")),
			month_name(&data["month"])
		)),
		money(&data["readyToAssignMinor"], &currency),
	);
	let mut table = Table::new(&[
		("CATEGORY", Align::Left),
		("ENVELOPE", Align::Left),
		("ASSIGNED", Align::Right),
		("ACTIVITY", Align::Right),
		("AVAILABLE", Align::Right),
	]);
	for envelope in rows(&data, "envelopes") {
		table.row([
			text(envelope, "category"),
			text(envelope, "name"),
			money(&envelope["assignedMinor"], &currency),
			money(&envelope["activityMinor"], &currency),
			money(&envelope["availableMinor"], &currency),
		]);
	}
	show(&table, "This budget has no envelopes yet.");
	Ok(())
}

/// What to look for among a budget's transactions.
pub struct Search<'a> {
	pub text: Option<&'a str>,
	pub from: Option<NaiveDate>,
	pub to: Option<NaiveDate>,
	pub limit: u8,
}

pub fn transactions(
	session: &Session,
	budget: &Budget,
	search: &Search<'_>,
	as_json: bool,
) -> Result<()> {
	let data = session.call(
		"search_transactions",
		&json!({
			"entityId": budget.id,
			"query": search.text,
			"fromDate": search.from.map(|date| date.to_string()),
			"toDate": search.to.map(|date| date.to_string()),
			"limit": search.limit,
		}),
	)?;
	if as_json {
		print_json(&data);
		return Ok(());
	}
	let mut table = Table::new(&[
		("DATE", Align::Left),
		("DESCRIPTION", Align::Left),
		("AMOUNT", Align::Right),
		("STATUS", Align::Left),
		("NOTE", Align::Left),
	]);
	let found = rows(&data, "transactions");
	for transaction in found {
		table.row([
			text(transaction, "date").chars().take(10).collect(),
			text(transaction, "description"),
			money(
				&transaction["amountMinor"],
				&text(transaction, "currencyCode"),
			),
			words(&text(transaction, "status")),
			text(transaction, "memo"),
		]);
	}
	show(&table, "No transactions match.");
	if found.len() == usize::from(search.limit) {
		println!("\nThere may be more. Narrow the dates, or raise --limit up to 50.");
	}
	Ok(())
}

/// One transaction as typed.
pub struct NewTransaction<'a> {
	pub amount: &'a str,
	pub payee: &'a str,
	pub envelope: Option<&'a str>,
	pub account: Option<&'a str>,
	pub date: Option<NaiveDate>,
	pub note: Option<&'a str>,
	pub income: bool,
}

/// The typed amount in whole minor units of `currency`, signed.
fn signed_minor(amount: &str, currency: &str, income: bool) -> Result<i64> {
	let decimals = currency_decimals_for_code(currency);
	let minor = parse_money_input(amount, decimals, false)
		.filter(|minor| (1..=MAX_SAFE_MINOR).contains(minor))
		.ok_or_else(|| {
			let example = format_minor_for_code(1250, currency);
			Error::usage(format!("\"{}\" is not an amount in {currency}.", clean(amount))).next(format!(
				"Write only the number, with at most {decimals} decimal places. For example, {} is {example}. Add --income for money in.",
				plain_minor(1250, decimals),
			))
		})?;
	Ok(if income { minor } else { -minor })
}

/// Minor units as a plain decimal, by digits rather than by division.
fn plain_minor(minor: u32, decimals: u8) -> String {
	let places = usize::from(decimals);
	let digits = format!("{minor:0>width$}", width = places + 1);
	let (whole, fraction) = digits.split_at(digits.len() - places);
	if fraction.is_empty() {
		whole.to_owned()
	} else {
		format!("{whole}.{fraction}")
	}
}

pub fn add(
	session: &Session,
	budget: &Budget,
	new: &NewTransaction<'_>,
	as_json: bool,
) -> Result<()> {
	let data = session.call("list_accounts", &json!({"entityId": budget.id}))?;
	let accounts = rows(&data, "accounts");
	let account =
		if let Some(wanted) = new.account {
			named("account", accounts, wanted)?
		} else {
			let planned: Vec<&Value> = accounts
				.iter()
				.filter(|account| account["onBudget"] == true)
				.collect();
			match planned[..] {
				[one] => one,
				_ => {
					return Err(Error::usage("Say which account the money moved in.").next(
						format!("Add `--account NAME`. {}", choices("account", accounts)),
					));
				}
			}
		};
	let currency = text(account, "currencyCode");
	let minor = signed_minor(new.amount, &currency, new.income)?;
	let plan;
	let envelope = match new.envelope {
		None => None,
		Some(wanted) => {
			plan = session.call("list_envelopes", &json!({"entityId": budget.id}))?;
			Some(named("envelope", rows(&plan, "envelopes"), wanted)?)
		}
	};
	let date = new
		.date
		.unwrap_or_else(|| chrono::Local::now().date_naive());
	let mut arguments = json!({
		"accountId": account["id"],
		"date": date.to_string(),
		"amountMinor": minor,
		"payeeName": new.payee.trim(),
		"description": new.payee.trim(),
	});
	if let Some(envelope) = envelope {
		arguments["envelopeId"] = envelope["id"].clone();
	}
	if let Some(note) = new.note {
		arguments["memo"] = json!(note);
	}
	let created = session
		.call("create_transaction", &arguments)
		.map_err(|error| {
			error.if_lost(
				"The transaction may have been added.",
				"Look with `openbudget transactions` before you add it again.",
			)
		})?;
	if as_json {
		print_json(&created);
		return Ok(());
	}
	let filed = envelope.map_or_else(
		|| "It is not in an envelope yet".to_owned(),
		|envelope| format!("Envelope: {}", clean(&text(envelope, "name"))),
	);
	println!(
		"Added {} {} {} on {date} ({}).",
		bold(&format_minor_for_code(minor.abs(), &currency)),
		if new.income { "from" } else { "to" },
		clean(new.payee.trim()),
		clean(&text(account, "name")),
	);
	println!("{filed}.");
	Ok(())
}

/// Stops `add` before it asks for anything when the sign-in cannot add. No
/// tool suggests a transaction, so a lower level has no other way.
pub fn require_write(session: &Session) -> Result<()> {
	let credential = session.credential();
	if credential.level() == Level::Write {
		return Ok(());
	}
	Err(Error::new(
		Kind::Level,
		format!(
			"Adding a transaction needs {}, and you are signed in with {}.",
			Level::Write.title(),
			credential.level().title()
		),
	)
	.next(raise(&credential, Level::Write)))
}

/// The first line of a tool's description, for the list.
fn summary(tool: &Value) -> String {
	tool["title"]
		.as_str()
		.or(tool["annotations"]["title"].as_str())
		.or(tool["description"]
			.as_str()
			.and_then(|text| text.lines().next()))
		.unwrap_or_default()
		.to_owned()
}

pub fn tools(session: &Session, name: Option<&str>, as_json: bool) -> Result<()> {
	let tools = session.tools()?;
	let Some(name) = name else {
		if as_json {
			print_json(&json!({ "tools": tools }));
			return Ok(());
		}
		let mut table = Table::new(&[("TOOL", Align::Left), ("WHAT IT DOES", Align::Left)]);
		for tool in &tools {
			table.row([text(tool, "name"), summary(tool)]);
		}
		show(&table, "The server lists no tools for this sign-in.");
		println!("\nRun `openbudget tools NAME` for a tool's arguments.");
		return Ok(());
	};
	let tool = tools
		.iter()
		.find(|tool| tool["name"] == name)
		.ok_or_else(|| {
			Error::failed(format!(
				"Your sign-in has no tool called \"{}\".",
				clean(name)
			))
			.next("Run `openbudget tools` to list them. Some need a higher level.")
		})?;
	if as_json {
		print_json(tool);
		return Ok(());
	}
	println!("{}\n{}", bold(name), clean(&text(tool, "description")));
	let schema = &tool["inputSchema"];
	let required = rows(schema, "required");
	let mut table = Table::new(&[
		("ARGUMENT", Align::Left),
		("TYPE", Align::Left),
		("", Align::Left),
		("MEANING", Align::Left),
	]);
	for (argument, about) in schema["properties"].as_object().into_iter().flatten() {
		let needed = if required.iter().any(|name| name == argument) {
			"required"
		} else {
			""
		};
		table.row([
			argument.clone(),
			text(about, "type"),
			needed.to_owned(),
			text(about, "description"),
		]);
	}
	println!();
	show(&table, "It takes no arguments.");
	Ok(())
}

pub fn call(session: &Session, name: &str, arguments: &str) -> Result<()> {
	let arguments: Value = serde_json::from_str(arguments)
		.ok()
		.filter(Value::is_object)
		.ok_or_else(|| {
			Error::usage("--args must be a JSON object.").next(format!(
				"For example: openbudget call {} --args '{{\"name\": \"value\"}}'",
				clean(name)
			))
		})?;
	let reads = session
		.tools()?
		.iter()
		.any(|tool| tool["name"] == name && only_reads(tool));
	let answer = session.call(name, &arguments).map_err(|error| {
		if reads {
			error
		} else {
			error.if_lost(
				&format!("`{}` may have made its change.", clean(name)),
				"Look at your budget, such as with `openbudget transactions`, before you run it again.",
			)
		}
	})?;
	print_json(&answer);
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn amounts_are_exact_in_each_currency() {
		assert_eq!(signed_minor("12.50", "GBP", false).unwrap(), -1250);
		assert_eq!(signed_minor("12.5", "GBP", true).unwrap(), 1250);
		assert_eq!(signed_minor("1,204", "JPY", false).unwrap(), -1204);
		assert_eq!(signed_minor("0.29", "USD", false).unwrap(), -29);
		for (amount, currency) in [
			("0", "GBP"),
			("-5", "GBP"),
			("12.505", "GBP"),
			("12.5", "JPY"),
			("£12", "GBP"),
			("1e3", "GBP"),
			("99999999999999999", "GBP"),
			("", "GBP"),
		] {
			let error = signed_minor(amount, currency, false).unwrap_err();
			assert_eq!(error.kind, Kind::Usage, "{amount} {currency}");
		}
	}

	#[test]
	fn examples_use_the_currency_s_places() {
		assert_eq!(plain_minor(1250, 2), "12.50");
		assert_eq!(plain_minor(1250, 0), "1250");
		assert_eq!(plain_minor(1250, 3), "1.250");
		assert_eq!(plain_minor(5, 2), "0.05");
	}

	#[test]
	fn months_and_dates() {
		assert_eq!(month("2026-12"), Ok(202_612));
		assert_eq!(month("202601"), Ok(202_601));
		for text in ["2026-13", "2026", "26-12", "2026-1", "x"] {
			assert!(month(text).is_err(), "{text}");
		}
		assert!(date("2026-02-29").is_err());
		assert_eq!(month_name(&json!(202_612)), "December 2026");
	}

	#[test]
	fn names_match_whole_and_in_any_case() {
		let rows = [
			json!({"id": "1", "name": "Groceries"}),
			json!({"id": "2", "name": "Fun"}),
			json!({"id": "3", "name": "fun"}),
		];
		assert_eq!(named("envelope", &rows, "groceries").unwrap()["id"], "1");
		assert_eq!(named("envelope", &rows, "3").unwrap()["id"], "3");
		assert!(
			named("envelope", &rows, "Grocer")
				.unwrap_err()
				.next
				.unwrap()
				.contains("Groceries, Fun, fun")
		);
		assert!(
			named("envelope", &rows, "Fun")
				.unwrap_err()
				.message
				.contains("more than one")
		);
	}

	#[test]
	fn kinds_read_as_words() {
		assert_eq!(words("creditCard"), "Credit card");
		assert_eq!(words("sole_trader"), "Sole trader");
		assert_eq!(words("personal"), "Personal");
	}
}
