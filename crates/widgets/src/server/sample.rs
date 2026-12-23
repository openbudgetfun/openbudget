//! Made-up figures in the shape of each source, to try a widget with before
//! anyone's own budget is read.

use serde_json::Map;
use serde_json::Value as Json;
use serde_json::json;

use crate::FieldKind;
use crate::MovementKind;
use crate::Query;
use crate::SettingKind;
use crate::WidgetSpec;

/// How much there is to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
	/// A handful of rows.
	Few,
	/// As many rows as the source gives.
	Full,
	/// A budget with nothing in it yet.
	Empty,
}

const ENVELOPES: [&str; 8] = [
	"Rent",
	"Groceries",
	"Eating out",
	"Transport",
	"Utilities",
	"Holiday",
	"Clothes",
	"Gifts",
];
const GROUPS: [&str; 4] = ["Bills", "Everyday", "Savings", "Fun"];
/// Each is paid from the envelope in the same place.
const PAYEES: [&str; 8] = [
	"Landlord",
	"Corner shop",
	"The bakery",
	"City buses",
	"Power company",
	"Seaside hotel",
	"Shoe shop",
	"Florist",
];

fn pick(names: &[&str], at: usize) -> String {
	let name = names[at % names.len()];
	if at < names.len() {
		name.to_owned()
	} else {
		format!("{name} {}", at / names.len() + 1)
	}
}

/// The first day of the month `at` months after January 2026.
fn month(at: usize) -> String {
	format!("{}-{:02}-01", 2026 + at / 12, at % 12 + 1)
}

fn day(at: usize) -> String {
	format!(
		"{}-{:02}-{:02}",
		2026 + at / 336,
		at / 28 % 12 + 1,
		at % 28 + 1
	)
}

fn rows_of(query: &Query, size: Sample) -> usize {
	let most = match query {
		Query::Budget { .. }
		| Query::Envelopes {
			envelope: Some(_), ..
		}
		| Query::Accounts {
			account: Some(_), ..
		} => return 1,
		// Every day and every month has a row, even in an empty budget.
		Query::DailySpending { days, .. } => return *days as usize,
		Query::Months { months }
		| Query::EnvelopeMonths { months, .. }
		| Query::NetWorth { months } => return *months as usize,
		Query::Envelopes { .. } => 40,
		Query::Groups { .. } => 10,
		Query::Accounts { .. } => 12,
		Query::Spending { limit, .. } | Query::Transactions { limit, .. } => *limit as usize,
		Query::Upcoming { .. } => 20,
	};
	match size {
		Sample::Few => most.min(5),
		Sample::Full => most,
		Sample::Empty => 0,
	}
}

/// Figures that follow from the row before: net worth that grows as a loan
/// shrinks, and payments from the largest down.
fn steady(query: &Query, field: &str, at: usize) -> Option<f64> {
	let at = f64::from(u32::try_from(at).unwrap_or(u32::MAX));
	match query {
		Query::NetWorth { .. } => {
			let assets = 6_240.0 + 315.5 * at + 90.0 * (at % 3.0);
			let debts = (1_480.0 - 85.0 * at).max(0.0);
			match field {
				"assets" => Some(assets),
				"debts" => Some(debts),
				"net" => Some(assets - debts),
				_ => None,
			}
		}
		Query::Transactions {
			show: MovementKind::Spending,
			..
		} if field == "amount" => Some(-(1_824.0 / (at + 1.0)).round() / 10.0),
		_ => None,
	}
}

fn value(
	query: &Query,
	field: &str,
	kind: FieldKind,
	maybe: bool,
	at: usize,
	size: Sample,
) -> Json {
	if size == Sample::Empty && maybe {
		return Json::Null;
	}
	// Spread out, positive, and not round, so a chart has a shape. Each
	// field starts somewhere else, so one row's figures differ.
	let salt = match field {
		"spent" => 1,
		"available" => 2,
		"assigned" => 3,
		"carried" => 4,
		"needed" => 5,
		_ => 0,
	};
	let amount = if size == Sample::Empty {
		0.0
	} else {
		f64::from(u32::try_from((at * 7919 + 1237 + salt * 2741) % 500).unwrap_or(0)) + 12.5
	};
	// One month of a whole budget hangs together: what came in covers what
	// was given to envelopes, and a little is still waiting for a job.
	if matches!(query, Query::Budget { .. }) && size != Sample::Empty {
		let month = match field {
			"income" => Some(2_450.0),
			"assigned" => Some(2_180.0),
			"readyToAssign" => Some(270.0),
			"spent" => Some(1_318.4),
			"available" => Some(861.6),
			"overspent" => Some(42.75),
			_ => None,
		};
		if let Some(month) = month {
			return json!(month);
		}
	}
	if let Some(amount) = steady(query, field, at).filter(|_| size != Sample::Empty) {
		return json!(amount);
	}
	match (field, kind) {
		("name", _) => json!(match query {
			Query::Groups { .. } => pick(&GROUPS, at),
			Query::Accounts { .. } => pick(&["Everyday account", "Savings", "Credit card"], at),
			Query::Spending {
				by: crate::SpendingBy::Payee,
				..
			}
			| Query::Transactions { .. }
			| Query::Upcoming { .. } => pick(&PAYEES, at),
			// One envelope followed on its own is saved towards, so it is
			// not the first list's overspent Rent.
			Query::Envelopes {
				envelope: Some(_), ..
			}
			| Query::EnvelopeMonths { .. } => "Holiday".to_owned(),
			_ => pick(&ENVELOPES, at),
		}),
		("group", _) => json!(pick(&GROUPS, at % GROUPS.len())),
		("envelope", _) if at % 5 == 4 => Json::Null,
		("envelope", _) => json!(pick(&ENVELOPES, at)),
		("account", _) => json!("Everyday account"),
		("kind", _) => json!("Current account"),
		("repeats", _) => json!("monthly"),
		("goalKind", _) => json!(["balance", "monthly", "byDate"][at % 3]),
		("goal", _) if at % 4 == 3 => Json::Null,
		("goal", _) => json!(amount + 200.0),
		("goalDate", _) if at % 3 != 2 => Json::Null,
		("balanceText", _) => json!("£1,250.00"),
		("amountText", _) => json!("-£42.00"),
		("balance", _) if at == 7 => Json::Null,
		("amount", _) if maybe && at == 6 => Json::Null,
		// The first day is a Thursday.
		("weekday", _) => json!((at + 3) % 7),
		// Four weeks of days end today.
		("today", _) => json!(day(27)),
		// Nothing is spent on some days, the last three among them.
		("spent", _)
			if matches!(query, Query::DailySpending { .. }) && (at % 3 == 1 || at % 28 > 24) =>
		{
			json!(0)
		}
		("daysLeft", _) => json!(12),
		("days", _) => json!(31),
		("available" | "readyToAssign" | "net" | "kept", _) if at % 6 == 5 => json!(-amount),
		("amount", _) if !at.is_multiple_of(4) => json!(-amount),
		("month", _) => json!(month(at)),
		(_, FieldKind::Id) => json!(format!("{field}-{at}")),
		(_, FieldKind::Text) => json!("Sample"),
		(_, FieldKind::Money) => json!(amount),
		(_, FieldKind::Number) => json!(at + 1),
		(_, FieldKind::Share) => json!(if size == Sample::Empty {
			0.0
		} else {
			0.5 / (at as f64 + 1.0)
		}),
		(_, FieldKind::Date) => json!(day(at)),
		(_, FieldKind::Flag) => json!(at.is_multiple_of(2)),
	}
}

/// Everything `spec`'s document reads, made up: each query's rows under its
/// name, and `settings`.
#[must_use]
pub fn sample(spec: &WidgetSpec, size: Sample) -> Map<String, Json> {
	let mut data = Map::new();
	for (name, query) in &spec.queries {
		let source = query.source();
		let row = |at: usize| -> Json {
			Json::Object(
				source
					.fields
					.iter()
					.map(|field| {
						(
							field.name.to_owned(),
							value(query, field.name, field.kind, field.maybe, at, size),
						)
					})
					.collect(),
			)
		};
		let rows = if source.list {
			Json::Array((0..rows_of(query, size)).map(row).collect())
		} else {
			row(0)
		};
		data.insert(name.clone(), rows);
	}
	let settings: Map<String, Json> = spec
		.settings
		.iter()
		.map(|setting| {
			let value = match setting.kind {
				SettingKind::Envelope => json!({"id": "id-0", "name": "Groceries"}),
				SettingKind::Group => json!({"id": "id-0", "name": "Everyday"}),
				SettingKind::Account => json!({"id": "id-0", "name": "Everyday account"}),
				SettingKind::Amount => setting.default.clone().unwrap_or_else(|| json!(250)),
				SettingKind::Number => setting.default.clone().unwrap_or_else(|| json!(3)),
				SettingKind::Text => setting.default.clone().unwrap_or_else(|| json!("Sample")),
				SettingKind::Choice => setting
					.default
					.clone()
					.or_else(|| setting.choices.first().map(|choice| json!(choice)))
					.unwrap_or(Json::Null),
			};
			(setting.name.clone(), value)
		})
		.collect();
	data.insert("settings".to_owned(), Json::Object(settings));
	data
}
