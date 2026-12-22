//! The view of `imagine_future`: take-home pay and the year-by-year path
//! beside today's, the month's budget both ways, and when a big cost could
//! be met.
//!
//! Labels the person or the model wrote travel in the view's data, never in
//! the document's text, so no label can change what the document does.

use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_money::currency_symbol_for_code;
use serde_json::Value;
use serde_json::json;

use super::Call;
use super::clip;
use super::what_if::whole_units;

const DISCLAIMER: &str =
	"Tax is an estimate for one tax year, not a payslip. This is guidance, not financial advice.";

/// Adds a saved view and its link to an imagined future. The figures matter
/// more than the picture, so a view that cannot be saved leaves them as they
/// are.
pub(super) async fn decorate(call: &Call<'_>, entity: Option<Id<Entity>>, out: &mut Value) {
	let title = clip(out["title"].as_str().filter(|t| !t.trim().is_empty()).unwrap_or("An imagined future"));
	let (document, data) = view(out, &title);
	if let Err(error) = call.show(out, entity, &title, document, data).await {
		eprintln!("could not save a view of an imagined future: {}", error.message);
	}
}

/// When a cost could be met, in words.
fn when(month: &Value) -> String {
	let Some(month) = month.as_i64() else {
		return "Not within 100 years".to_owned();
	};
	match (month, month / 12, month % 12) {
		(..=0, ..) => "Now".to_owned(),
		(1, ..) => "In a month".to_owned(),
		(2..=23, ..) => format!("In {month} months"),
		(_, years, 0) => format!("In {years} years"),
		(_, years, rest) => format!("In {years} years, {rest} months"),
	}
}

fn view(future: &Value, title: &str) -> (String, Value) {
	let currency = future["currencyCode"].as_str().unwrap_or_default();
	let units = |minor: &Value| whole_units(minor.as_i64().unwrap_or(0), currency);
	let rows = |key: &str| future[key].as_array().map(Vec::as_slice).unwrap_or_default();
	let years = rows("years");
	let series = |key: &str| years.iter().map(|year| units(&year[key])).collect::<Vec<_>>();
	let last = years.last().cloned().unwrap_or_default();
	let count = last["year"].as_i64().unwrap_or(0);
	let worth_label = if count == 1 {
		"Net worth after a year, imagined".to_owned()
	} else {
		format!("Net worth after {count} years, imagined")
	};
	let notes: Vec<&str> = rows("notes").iter().filter_map(Value::as_str).chain([DISCLAIMER]).collect();
	let data = json!({
		"title": title,
		"currency": currency,
		"yearCount": count,
		"labels": years
			.iter()
			.map(|year| match year["year"].as_i64() {
				Some(0) | None => "Now".to_owned(),
				Some(n) => format!("Year {n}"),
			})
			.collect::<Vec<_>>(),
		"todayWorth": series("todayNetWorthMinor"),
		"imaginedWorth": series("imaginedNetWorthMinor"),
		"todayCash": series("todayCashMinor"),
		"imaginedCash": series("imaginedCashMinor"),
		"takeHomeToday": units(&future["takeHomeToday"]["netMonthlyMinor"]),
		"takeHomeImagined": units(&future["takeHomeImagined"]["netMonthlyMinor"]),
		"worthLabel": worth_label,
		"worthToday": units(&last["todayNetWorthMinor"]),
		"worthImagined": units(&last["imaginedNetWorthMinor"]),
		"budget": rows("budget")
			.iter()
			.map(|line| json!({
				"label": line["label"],
				"today": units(&line["todayMinor"]),
				"imagined": units(&line["imaginedMinor"]),
			}))
			.collect::<Vec<_>>(),
		"costs": rows("bigCosts")
			.iter()
			.map(|cost| json!({
				"label": cost["label"],
				"amount": units(&cost["amountMinor"]),
				"today": when(&cost["monthOnTodaysPath"]),
				"imagined": when(&cost["monthOnImaginedPath"]),
				"saving": units(&cost["monthlySavingNeededMinor"]),
			}))
			.collect::<Vec<_>>(),
		"runsOut": future["firstMonthCashBelowZero"].as_i64().unwrap_or(0),
		"notes": notes.join("\n\n"),
	});
	let symbol = currency_symbol_for_code(currency);
	// Content on lines of its own is Markdown, which wraps.
	let document = format!(
		r#"# {{title}}

Your imagined future beside carrying on as you are. Amounts in {{currency}}.

<Row equal>

<Stat label="Take-home a month, imagined" value={{takeHomeImagined}} delta={{takeHomeImagined - takeHomeToday}} format="money" symbol="{symbol}" />
<Stat label={{worthLabel}} value={{worthImagined}} delta={{worthImagined - worthToday}} format="money" symbol="{symbol}" />

</Row>

<Show when={{yearCount > 0}}>

<Chart type="line" title="Net worth" labels={{labels}} format="money" symbol="{symbol}">
  <Series name="As you are" values={{todayWorth}} />
  <Series name="Imagined" values={{imaginedWorth}} />
</Chart>

<Chart type="line" title="Cash" labels={{labels}} format="money" symbol="{symbol}">
  <Series name="As you are" values={{todayCash}} />
  <Series name="Imagined" values={{imaginedCash}} />
</Chart>

</Show>

<Show when={{len(budget) > 0}}>

## A month of your budget

<DataTable rows={{budget}} columns={{["label", "today", "imagined"]}} headers={{["", "Today", "Imagined"]}} money={{["today", "imagined"]}} symbol="{symbol}" />

</Show>

<Show when={{len(costs) > 0}}>

## Big costs

<DataTable rows={{costs}} columns={{["label", "amount", "today", "imagined", "saving"]}} headers={{["", "Cost", "As you are", "Imagined", "Saving a month to meet it"]}} money={{["amount", "saving"]}} symbol="{symbol}" />

</Show>

<Show when={{runsOut > 0}}>

<Callout kind="warning">

In this future, cash runs out in month {{runsOut}}.

</Callout>

</Show>

<Callout kind="note" title="How this is worked out">

{{notes}}

</Callout>
"#
	);
	(document, data)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_costs_date_reads_as_words() {
		assert_eq!(when(&Value::Null), "Not within 100 years");
		assert_eq!(when(&json!(0)), "Now");
		assert_eq!(when(&json!(1)), "In a month");
		assert_eq!(when(&json!(23)), "In 23 months");
		assert_eq!(when(&json!(24)), "In 2 years");
		assert_eq!(when(&json!(30)), "In 2 years, 6 months");
	}
}
