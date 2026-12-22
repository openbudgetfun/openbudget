//! Widgets that ship with OpenBudget: a gallery that is not empty on day one,
//! and examples for the agent that writes new ones.

use serde_json::Value as Json;
use serde_json::json;

use crate::WidgetSpec;

/// A widget that ships with OpenBudget.
pub struct Starter {
	/// Names it in links and requests, and never changes.
	pub slug: &'static str,
	/// Whether the guide shows it to an agent as an example.
	pub taught: bool,
	title: &'static str,
	summary: &'static str,
	source: &'static str,
	queries: fn() -> Json,
	settings: fn() -> Json,
}

impl Starter {
	/// The widget.
	///
	/// # Panics
	///
	/// Never: a test builds every one of them.
	#[must_use]
	pub fn spec(&self) -> WidgetSpec {
		serde_json::from_value(json!({
			"title": self.title,
			"summary": self.summary,
			"source": self.source.trim(),
			"queries": (self.queries)(),
			"settings": (self.settings)(),
		}))
		.expect("a starter is a widget")
	}

	/// The starter called `slug`.
	#[must_use]
	pub fn find(slug: &str) -> Option<&'static Self> {
		STARTERS.iter().find(|starter| starter.slug == slug)
	}
}

fn none() -> Json {
	json!([])
}

/// Every starter, in the order the gallery shows them.
pub const STARTERS: &[Starter] = &[
	Starter {
		slug: "left-each-day",
		taught: true,
		title: "Left for each day",
		summary: "What the rest of the month comes to per day, after the bills still to come.",
		source: r#"
<Let name="bills" value={-sum(pluck(where(where(due, "amount", "<", 0), "daysAway", "<", month.daysLeft), "amount"))} />
<Let name="left" value={max(month.available - bills, 0)} />
<Let name="daily" value={month.daysLeft > 0 ? left / month.daysLeft : 0} />

<Stat label="For each day" value={daily} format="money" caption={month.daysLeft + (month.daysLeft == 1 ? " day left" : " days left") + " this month"} />

<Progress label="Spent of what came in" value={month.spent} max={max(month.income, month.spent, 1)} format="money" />

<Details title="How this is worked out">

{money(month.available)} left in envelopes, less {money(bills)} of bills expected before the month ends, shared over the days left.

</Details>
"#,
		queries: || json!({"month": {"from": "budget"}, "due": {"from": "upcoming", "days": 31}}),
		settings: none,
	},
	Starter {
		slug: "cover-overspending",
		taught: true,
		title: "Cover overspending",
		summary: "Envelopes that went below zero, and a button to cover each from one you pick.",
		source: r#"
<Var name="from" value={null} />

<Show when={len(over) == 0}>

<Callout kind="tip" title="Nothing overspent">Every envelope is at zero or above.</Callout>

</Show>
<Show when={len(over) > 0}>
<Stack gap="3">
<Select bind="from" label="Take it from" placeholder="Choose an envelope" options={pluck(sort_by(spare, "available", true), "id")} labels={pluck(sort_by(spare, "available", true), "name")} />
<Show when={from != null}>
<Text class="text-sm text-muted">{find(spare, "id", from).name} has {money(find(spare, "id", from).available)}.</Text>
</Show>
<Each items={over} as="pot" limit={8}>
<Item title={pot.name} value={pot.available} format="money" tone="negative">
<Button action="move_money" value={{from: from, to: pot.id, amount: -pot.available}}>Cover</Button>
</Item>
</Each>
</Stack>
</Show>
"#,
		queries: || json!({"over": {"from": "envelopes", "show": "overspent"}, "spare": {"from": "envelopes", "show": "withMoney"}}),
		settings: none,
	},
	Starter {
		slug: "goal-tracker",
		taught: true,
		title: "Goal tracker",
		summary: "How far one envelope is towards an amount, how it got there, and when it could arrive.",
		source: r#"
<Let name="pot" value={rows[0]} />
<Let name="to_go" value={max(settings.target - pot.available, 0)} />
<Var name="monthly" value={50} />

<Gauge label={pot.name} value={pot.available} max={max(settings.target, 1)} format="money" tone={to_go == 0 ? "positive" : "accent"} />

<Show when={to_go > 0}>
<Stack gap="3">
<Slider bind="monthly" min={5} max={1000} step={5} label="Add each month" format="money" />
<Text>{money(to_go)} to go: {ceil(to_go / monthly)} {ceil(to_go / monthly) == 1 ? "month" : "months"} at {money(monthly)} a month.</Text>
<Button action="assign_money" value={{envelope: pot.id, amount: min(monthly, to_go)}}>Add {money(min(monthly, to_go))} now</Button>
</Stack>
</Show>

<Details title="Month by month">

<Chart type="bar" labels={date(pluck(past, "month"), "month-short")} values={pluck(past, "available")} title="In it at the end of each month" format="money" height={120} />

</Details>
"#,
		queries: || {
			json!({
				"rows": {"from": "envelopes", "envelope": "$pot"},
				"past": {"from": "envelopeMonths", "envelope": "$pot", "months": 6},
			})
		},
		settings: || {
			json!([
				{"name": "pot", "label": "Which envelope?", "kind": "envelope"},
				{"name": "target", "label": "How much are you saving?", "kind": "amount", "default": 1000},
			])
		},
	},
	Starter {
		slug: "plan-the-month",
		taught: false,
		title: "Plan the month",
		summary: "Every envelope's amount in one list to edit, all saved in one go.",
		source: r#"
<Var name="changes" value={{}} />

<Row equal align="stretch">
<Stat label="Ready to assign" value={month.readyToAssign} format="money" caption={len(keys(changes)) == 0 ? "this month" : "before these changes"} />
<Stat label="Changed" value={len(keys(changes))} caption={len(keys(changes)) == 1 ? "envelope" : "envelopes"} />
</Row>

<EditList items={slice(pots, 0, 40)} value="assigned" bind="changes" caption="group" format="money" min={0} />

<Show when={len(keys(changes)) > 0}>
<Button action="set_budgets" value={{budgets: changes}}>Save these amounts</Button>
</Show>
"#,
		queries: || json!({"month": {"from": "budget"}, "pots": {"from": "envelopes"}}),
		settings: none,
	},
	Starter {
		slug: "where-it-went",
		taught: true,
		title: "Where it went",
		summary: "The biggest places money went over three months, by envelope or by shop.",
		source: r#"
<Tabs>
<Tab label="Envelopes">

<Show when={len(pots) > 0}>
<Chart type="rows" labels={pluck(take(pots, 8), "name")} values={pluck(take(pots, 8), "monthly")} title="A month, on average" format="money" />
</Show>
<Show when={len(pots) == 0}>
<Text class="text-muted">Nothing spent yet.</Text>
</Show>

</Tab>
<Tab label="Shops">

<Each items={shops} as="shop" limit={8} empty="Nothing spent yet.">
<Item title={shop.name} caption={shop.transactions + (shop.transactions == 1 ? " time" : " times")} value={shop.spent} format="money" />
</Each>

</Tab>
</Tabs>
"#,
		queries: || {
			json!({
				"pots": {"from": "spending", "by": "envelope", "months": 3, "limit": 8},
				"shops": {"from": "spending", "by": "payee", "months": 3, "limit": 8},
			})
		},
		settings: none,
	},
	Starter {
		slug: "spending-calendar",
		taught: false,
		title: "Spending calendar",
		summary: "Six weeks of days, darker where more was spent, with the quiet days counted.",
		source: r#"
<Let name="quiet" value={len(where(days, "spent", 0))} />
<Let name="most" value={sort_by(days, "spent", true)[0]} />

<Heatmap values={pluck(days, "spent")} skip={days[0].weekday} headers={["M", "T", "W", "T", "F", "S", "S"]} label="Spent each day" format="money" />

<Row equal align="stretch">
<Stat label="Days with nothing spent" value={quiet} />
<Stat label="Biggest day" value={most.spent} format="money" caption={date(most.date, "weekday")} />
</Row>
"#,
		queries: || json!({"days": {"from": "dailySpending", "days": 42}}),
		settings: none,
	},
	Starter {
		slug: "quick-add",
		taught: false,
		title: "Quick add",
		summary: "Record something you buy often in two taps, from the same account and envelope each time.",
		source: r#"
<Var name="price" value={0} />
<Var name="shop" value="" />

<NumberField bind="price" label="How much" format="money" min={0} />
<TextField bind="shop" label="Where" placeholder={settings.usual} max={60} />

<Row>
<Each items={take(recent, 4)} as="last" wrap>
<Button set="shop" to={last.name} variant="secondary">{last.name}</Button>
</Each>
</Row>

<Button action="add_spending" value={{account: settings.account.id, envelope: settings.pot.id, amount: price, payee: shop == "" ? settings.usual : shop}}>Add to {settings.pot.name}</Button>
"#,
		queries: || json!({"recent": {"from": "spending", "by": "payee", "months": 1, "limit": 4}}),
		settings: || {
			json!([
				{"name": "account", "label": "Paid from", "kind": "account"},
				{"name": "pot", "label": "Which envelope?", "kind": "envelope"},
				{"name": "usual", "label": "Where, when left empty", "kind": "text", "default": "Coffee"},
			])
		},
	},
	Starter {
		slug: "in-and-out",
		taught: false,
		title: "In and out",
		summary: "Income beside spending for six months, and what was kept.",
		source: r#"
<Let name="kept" value={sum(pluck(rows, "kept"))} />

<Chart type="bar" labels={date(pluck(rows, "month"), "month-short")} height={160} format="money">
<Series name="In" values={pluck(rows, "income")} />
<Series name="Out" values={pluck(rows, "spent")} />
</Chart>

<Stat label={kept < 0 ? "Spent beyond income" : "Kept over six months"} value={abs(kept)} format="money" trend={cumsum(pluck(rows, "kept"))} />

<Button action="open" value="reflect" variant="secondary">See every month</Button>
"#,
		queries: || json!({"rows": {"from": "months", "months": 6}}),
		settings: none,
	},
	Starter {
		slug: "coming-up",
		taught: false,
		title: "Coming up",
		summary: "Bills and income in the next weeks, and what one account comes to after them.",
		source: r#"
<Var name="within" value={14} />
<Let name="soon" value={where(due, "daysAway", "<=", within)} />
<Let name="holds" value={bank[0].balance} />

<Choice bind="within" options={[7, 14, 31]} labels={["A week", "Two weeks", "A month"]} label="Show" />

<Each items={soon} as="bill" limit={8} empty="Nothing expected in this time.">
<Item title={bill.name} caption={date(bill.date, "weekday")} value={bill.amount} format="money" tone={bill.amount < 0 ? "muted" : "positive"} />
</Each>

<Show when={holds != null}>
<Stat label={bank[0].name + " after these"} value={holds + sum(pluck(soon, "amount"))} format="money" caption={"Now " + money(holds)} />
</Show>
"#,
		queries: || json!({"due": {"from": "upcoming", "days": 31}, "bank": {"from": "accounts", "account": "$account"}}),
		settings: || json!([{"name": "account", "label": "Which account?", "kind": "account"}]),
	},
	Starter {
		slug: "sort-transactions",
		taught: true,
		title: "Sort transactions",
		summary: "Transactions in no envelope yet, each with a button to put it in the one you pick.",
		source: r#"
<Var name="pot" value={null} />

<Show when={len(loose) == 0}>

<Callout kind="tip" title="All sorted">Every recent transaction is in an envelope.</Callout>

</Show>
<Show when={len(loose) > 0}>
<Stack gap="3">
<Select bind="pot" label="Put them in" placeholder="Choose an envelope" options={pluck(pots, "id")} labels={pluck(pots, "name")} />
<Each items={loose} as="item" limit={8}>
<Item title={item.name} caption={date(item.date, "short")} value={item.amount} format="money">
<Button action="categorise" value={{transaction: item.id, envelope: pot}} variant="secondary">Sort</Button>
</Item>
</Each>
</Stack>
</Show>
"#,
		queries: || {
			json!({
				"loose": {"from": "transactions", "show": "uncategorised", "days": 90, "limit": 8},
				"pots": {"from": "envelopes"},
			})
		},
		settings: none,
	},
	Starter {
		slug: "no-spend-streak",
		taught: false,
		title: "No-spend streak",
		summary: "How long since anything left one envelope, and which days it did.",
		source: r#"
<Let name="spent_on" value={where(days, "spent", ">", 0)} />
<Let name="last" value={len(spent_on) > 0 ? reverse(spent_on)[0] : null} />
<Let name="streak" value={last == null ? len(days) : days_between(last.date, month.today)} />

<Stat label={"Days since " + settings.pot.name} value={streak} caption={last == null ? "Nothing in four weeks" : "Last on " + date(last.date, "weekday")} />

<Heatmap values={pluck(days, "spent")} skip={days[0].weekday} headers={["M", "T", "W", "T", "F", "S", "S"]} label={"Spent from " + settings.pot.name} format="money" />
"#,
		queries: || {
			json!({
				"days": {"from": "dailySpending", "days": 28, "envelope": "$pot"},
				"month": {"from": "budget"},
			})
		},
		settings: || json!([{"name": "pot", "label": "Which envelope?", "kind": "envelope"}]),
	},
	Starter {
		slug: "net-worth",
		taught: false,
		title: "Net worth",
		summary: "What is owned less what is owed over a year, for this budget's accounts.",
		source: r#"
<Let name="now" value={reverse(rows)[0]} />

<Stat label="Now" value={now.net} format="money" delta={now.net - rows[0].net} caption="Compared with a year ago" />

<Chart type="area" labels={date(pluck(rows, "month"), "month-short")} values={pluck(rows, "net")} format="money" height={140} />

<Row equal align="stretch">
<Stat label="Owned" value={now.assets} format="money" />
<Stat label="Owed" value={now.debts} format="money" />
</Row>
"#,
		queries: || json!({"rows": {"from": "netWorth", "months": 12}}),
		settings: none,
	},
];

#[cfg(test)]
mod tests {
	use std::collections::BTreeSet;

	use super::*;
	use crate::Permissions;
	use crate::server::check;
	use crate::server::sharing_problems;

	#[test]
	fn every_starter_passes_the_checks_a_shared_widget_does() {
		for starter in STARTERS {
			let spec = starter.spec();
			let checked = check(&spec, Some(&crate::capabilities()));
			assert_eq!(checked.problems, Vec::<String>::new(), "{}", starter.slug);
			assert_eq!(
				sharing_problems(&spec),
				Vec::<String>::new(),
				"{}",
				starter.slug
			);
		}
	}

	#[test]
	fn starters_have_their_own_slugs_and_titles() {
		let slugs: BTreeSet<_> = STARTERS.iter().map(|starter| starter.slug).collect();
		let titles: BTreeSet<_> = STARTERS.iter().map(|starter| starter.title).collect();
		assert_eq!(
			(slugs.len(), titles.len()),
			(STARTERS.len(), STARTERS.len())
		);
		assert!(Starter::find("coming-up").is_some());
		assert!(Starter::find("nope").is_none());
	}

	#[test]
	fn permissions_come_from_the_widget_itself() {
		let of = |slug: &str| check(&Starter::find(slug).unwrap().spec(), None).permissions;
		let set = |names: &[&str]| {
			names
				.iter()
				.map(|name| (*name).to_owned())
				.collect::<BTreeSet<_>>()
		};
		assert_eq!(
			of("cover-overspending"),
			Permissions {
				reads: set(&["envelopes"]),
				edits: set(&["move_money"]),
				opens: false,
				asks: false,
			}
		);
		assert_eq!(
			of("in-and-out"),
			Permissions {
				reads: set(&["months"]),
				edits: set(&[]),
				opens: true,
				asks: false,
			}
		);
	}
}
