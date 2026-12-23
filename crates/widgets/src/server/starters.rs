//! Widgets that ship with OpenBudget: a gallery that is not empty on day one,
//! and examples for the agent that writes new ones.

use serde_json::Map;
use serde_json::Value as Json;
use serde_json::json;

use crate::WidgetSpec;
use crate::limits;

/// A widget that ships with OpenBudget.
pub struct Starter {
	/// Names it in links and requests, and never changes.
	pub slug: &'static str,
	/// Whether the guide shows it to an agent as an example.
	pub taught: bool,
	/// The inputs and settings that can start on something else than what the
	/// widget says, each with what it is, so that a person's words can fill it
	/// in.
	pub fills: &'static [(&'static str, &'static str)],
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

	/// The widget with some of its [`fills`](Self::fills) starting on
	/// `values`. A value for anything else, or that is neither a plain number
	/// nor a short text like the one it replaces, is left out.
	#[must_use]
	pub fn filled(&self, values: &Map<String, Json>) -> WidgetSpec {
		let mut spec = self.spec();
		for (name, _) in self.fills {
			let Some(value) = values.get(*name) else {
				continue;
			};
			if let Some(setting) = spec
				.settings
				.iter_mut()
				.find(|setting| setting.name == *name)
			{
				if value.as_f64().is_some_and(|n| n > 0.0 && n <= 1e12) {
					setting.default = Some(value.clone());
				}
				continue;
			}
			let opening = format!("<Var name=\"{name}\" value={{");
			let Some(start) = spec.source.find(&opening).map(|at| at + opening.len()) else {
				continue;
			};
			let Some(length) = spec.source[start..].find("} />") else {
				continue;
			};
			let texts = spec.source[start..].starts_with('"');
			let written = match value {
				Json::Number(number) if !texts => number
					.as_f64()
					.filter(|n| n.is_finite() && n.abs() <= 1e12)
					.map(|n| n.to_string()),
				Json::String(text) if texts && text.chars().count() <= limits::SETTING_TEXT => {
					// Nothing that could end the text or the document's tag.
					let plain: String = text
						.chars()
						.filter(|c| {
							!c.is_control() && !matches!(c, '"' | '\\' | '{' | '}' | '<' | '>')
						})
						.collect();
					Some(format!("\"{}\"", plain.trim()))
				}
				_ => None,
			};
			if let Some(written) = written {
				spec.source.replace_range(start..start + length, &written);
			}
		}
		spec
	}

	/// What it is for, in a sentence.
	#[must_use]
	pub fn summary(&self) -> &'static str {
		self.summary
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
		fills: &[],
		title: "Left for each day",
		summary: "What the rest of the month comes to per day, after the bills still to come.",
		source: r#"
<Let name="bills" value={-sum(pluck(where(where(due, "amount", "<", 0), "daysAway", "<", month.daysLeft), "amount"))} />
<Let name="left" value={max(month.available - bills, 0)} />
<Let name="daily" value={month.daysLeft > 0 ? left / month.daysLeft : 0} />

<Stat label="For each day" value={daily} format="money" caption={month.daysLeft + (month.daysLeft == 1 ? " day left" : " days left") + " this month"} />

<Progress label="Spent of income" value={month.spent} max={max(month.income, month.spent, 1)} format="money" />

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
		fills: &[],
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
		fills: &[("target", "the amount to reach, when they said one")],
		title: "Goal tracker",
		summary: "How far one envelope is towards an amount, how it got there, and when it could arrive.",
		source: r#"
<Let name="pot" value={rows[0]} />
<Var name="aim" value={null} />
<Let name="own" value={pot.goal != null && pot.goalKind != "monthly" ? pot.goal : aim} />
<Let name="target" value={settings.target > 0 ? settings.target : own} />
<Let name="to_go" value={target > 0 ? max(target - pot.available, 0) : 0} />
<Var name="monthly" value={50} />

<Show when={!(settings.target > 0) && (pot.goal == null || pot.goalKind == "monthly")}>
<NumberField bind="aim" label={"How much would you like in " + pot.name + "?"} format="money" min={0} />
<Text class="text-sm text-muted">Set the amount in this widget's settings to keep it.</Text>
</Show>

<Show when={target > 0}>
<Gauge label={pot.name} value={max(pot.available, 0)} max={max(target, 1)} format="money" tone={to_go == 0 ? "positive" : "accent"} />
</Show>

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
				{"name": "pot", "label": "Which envelope?", "kind": "envelope", "default": "goal"},
				{"name": "target", "label": "How much? Leave it empty for the envelope's own goal", "kind": "amount"},
			])
		},
	},
	Starter {
		slug: "plan-the-month",
		taught: false,
		fills: &[],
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
		fills: &[],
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
		fills: &[],
		title: "Spending calendar",
		summary: "Six weeks of days, stronger in colour where more was spent, with the quiet days counted.",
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
		fills: &[("price", "how much, a number"), ("shop", "where")],
		title: "Quick add",
		summary: "Record something you buy often in two taps, from the same account and envelope each time.",
		source: r#"
<Var name="price" value={0} />
<Var name="shop" value={""} />

<NumberField bind="price" label="How much" format="money" min={0} />
<TextField bind="shop" label="Where" max={60} />

<Each items={take(recent, 4)} as="last" wrap>
<Button set="shop" to={last.name} variant="secondary">{last.name}</Button>
</Each>

<Button action="add_spending" value={{account: settings.account.id, envelope: settings.pot.id, amount: price, payee: shop == "" ? settings.pot.name : shop}}>Add to {settings.pot.name}</Button>
"#,
		queries: || json!({"recent": {"from": "spending", "by": "payee", "months": 1, "limit": 4}}),
		settings: || {
			json!([
				{"name": "account", "label": "Paid from", "kind": "account", "default": "current, checking, everyday, bank, card"},
				{"name": "pot", "label": "Which envelope?", "kind": "envelope"},
			])
		},
	},
	Starter {
		slug: "in-and-out",
		taught: false,
		fills: &[],
		title: "In and out",
		summary: "Income beside spending for six months, and what was kept.",
		source: r#"
<Let name="kept" value={sum(pluck(rows, "kept"))} />

<Chart type="bar" labels={date(pluck(rows, "month"), "month-short")} height={160} format="money">
<Series name="In" values={pluck(rows, "income")} />
<Series name="Out" values={pluck(rows, "spent")} />
</Chart>

<Stat label={kept < 0 ? "Spent beyond income" : "Kept in this time"} value={abs(kept)} format="money" trend={cumsum(pluck(rows, "kept"))} />

<Button action="open" value="reflect" variant="secondary">See every month</Button>
"#,
		queries: || json!({"rows": {"from": "months", "months": 6}}),
		settings: none,
	},
	Starter {
		slug: "coming-up",
		taught: false,
		fills: &[],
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
		settings: || json!([{"name": "account", "label": "Which account?", "kind": "account", "default": "current, checking"}]),
	},
	Starter {
		slug: "sort-transactions",
		taught: true,
		fills: &[],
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
		fills: &[],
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
		settings: || json!([{"name": "pot", "label": "Which envelope?", "kind": "envelope", "default": "eating out, takeaway, shopping, fun"}]),
	},
	Starter {
		slug: "net-worth",
		taught: false,
		fills: &[],
		title: "Net worth",
		summary: "What is owned less what is owed over a year, for this budget's accounts.",
		source: r#"
<Let name="now" value={reverse(rows)[0]} />

<Stat label="Now" value={now.net} format="money" delta={now.net - rows[0].net} caption={"Since " + date(rows[0].month, "month")} />

<Chart type="area" labels={date(pluck(rows, "month"), "month-short")} values={pluck(rows, "net")} format="money" height={140} />

<Row equal align="stretch">
<Stat label="Owned" value={now.assets} format="money" />
<Stat label="Owed" value={now.debts} format="money" />
</Row>
"#,
		queries: || json!({"rows": {"from": "netWorth", "months": 12}}),
		settings: none,
	},
	Starter {
		slug: "accounts",
		taught: false,
		fills: &[],
		title: "What is where",
		summary: "Every account with its balance, and what they hold and owe together.",
		source: r#"
<Row equal align="stretch">
<Stat label="Held" value={sum(pluck(where(rows, "owed", false), "balance"))} format="money" />
<Stat label="Owed" value={abs(sum(pluck(where(rows, "owed", true), "balance")))} format="money" />
</Row>

<Each items={rows} as="account" limit={10} empty="No accounts yet.">
<Item title={account.name} caption={account.kind} value={account.balanceText} />
</Each>

<Button action="open" value="accounts" variant="secondary">Open accounts</Button>
"#,
		queries: || json!({"rows": {"from": "accounts"}}),
		settings: none,
	},
	Starter {
		slug: "plan-so-far",
		taught: false,
		fills: &[],
		title: "The plan so far",
		summary: "How much of each envelope is used this month, the fullest first.",
		source: r#"
<Let name="used" value={sort_by(where(pots, "spent", ">", 0), "available")} />

<Row equal align="stretch">
<Stat label="Spent" value={month.spent} format="money" caption={money(month.assigned) + " in the plan"} />
<Stat label="Left in envelopes" value={month.available} format="money" caption={month.daysLeft + (month.daysLeft == 1 ? " day to go" : " days to go")} />
</Row>

<Each items={used} as="pot" limit={8} empty="Nothing spent yet this month.">
<Item title={pot.name} caption={pot.available < 0 ? money(-pot.available) + " over" : money(pot.available) + " left"} value={pot.spent} max={max(pot.spent + pot.available, 1)} format="money" tone={pot.available < 0 ? "negative" : "accent"} />
</Each>

<Button action="open" value="plan" variant="secondary">Open the plan</Button>
"#,
		queries: || json!({"month": {"from": "budget"}, "pots": {"from": "envelopes"}}),
		settings: none,
	},
	Starter {
		slug: "envelope-history",
		taught: false,
		fills: &[],
		title: "Month by month",
		summary: "What one envelope spent in each of the last six months, next to a usual month.",
		source: r#"
<Let name="before" value={slice(rows, 0, len(rows) - 1)} />
<Let name="now" value={reverse(rows)[0]} />
<Let name="usual" value={len(before) > 0 ? avg(pluck(before, "spent")) : 0} />

<Row equal align="stretch">
<Stat label="This month so far" value={now.spent} format="money" caption={settings.pot.name} />
<Stat label="A usual month" value={usual} format="money" caption="on average" />
</Row>

<Chart type="bar" labels={date(pluck(rows, "month"), "month-short")} values={pluck(rows, "spent")} target={usual} targetLabel="Usual" title={"Spent from " + settings.pot.name} format="money" height={160} />
"#,
		queries: || json!({"rows": {"from": "envelopeMonths", "envelope": "$pot", "months": 6}}),
		settings: || json!([{"name": "pot", "label": "Which envelope?", "kind": "envelope", "default": "groceries, food"}]),
	},
	Starter {
		slug: "latest-payments",
		taught: false,
		fills: &[],
		title: "Latest payments",
		summary: "The newest payments and income, each with its envelope.",
		source: r#"
<Each items={rows} as="item" limit={10} empty="Nothing in the last month.">
<Item title={item.name} caption={date(item.date, "weekday") + ", " + (item.envelope == null ? "no envelope" : item.envelope)} value={item.amount} format="money" />
</Each>

<Button action="open" value="spending" variant="secondary">See every payment</Button>
"#,
		queries: || json!({"rows": {"from": "transactions", "days": 31, "limit": 10}}),
		settings: none,
	},
	Starter {
		slug: "biggest-payments",
		taught: false,
		fills: &[],
		title: "Biggest payments",
		summary: "The ten largest payments of this month, and how much of the spending they are.",
		source: r#"
<Let name="mine" value={where(rows, "date", ">=", month.month)} />
<Let name="together" value={-sum(pluck(mine, "amount"))} />

<Stat label="These together" value={together} format="money" caption={month.spent > 0 ? percent(min(together / month.spent, 1)) + " of this month's spending" : "Nothing spent yet"} />

<Each items={mine} as="item" limit={10} empty="Nothing paid yet this month.">
<Item title={item.name} caption={date(item.date, "short") + ", " + (item.envelope == null ? "no envelope" : item.envelope)} value={-item.amount} max={-mine[0].amount} format="money" />
</Each>
"#,
		queries: || {
			json!({
				"rows": {"from": "transactions", "show": "spending", "order": "largest", "days": 31, "limit": 10},
				"month": {"from": "budget"},
			})
		},
		settings: none,
	},
	Starter {
		slug: "when-saved",
		taught: false,
		fills: &[
			("target", "what they are saving, a number"),
			("saved", "what they have already, a number"),
			("monthly", "what they put away a month, a number"),
		],
		title: "When it would be saved",
		summary: "How long an amount takes to save at what you put away each month.",
		source: r#"
<Var name="target" value={1000} />
<Var name="saved" value={0} />
<Var name="monthly" value={100} />
<Let name="to_go" value={max((target == null ? 0 : target) - (saved == null ? 0 : saved), 0)} />
<Let name="months" value={ceil(to_go / monthly)} />

<Stat label="Saved in" value={months == 0 ? "Now" : months + (months == 1 ? " month" : " months")} caption={months > 12 ? "about " + format(months / 12, 1) + " years" : money(to_go) + " to go"} />

<Slider bind="monthly" min={10} max={2000} step={10} label="Put away each month" format="money" />

<Row equal align="start">
<NumberField bind="target" label="To save" format="money" min={0} />
<NumberField bind="saved" label="Saved already" format="money" min={0} />
</Row>
"#,
		queries: || json!({}),
		settings: none,
	},
	Starter {
		slug: "savings-growth",
		taught: false,
		fills: &[
			("start", "what they start with, a number"),
			("monthly", "what they add a month, a number"),
			("years", "for how many years, 1 to 40"),
			("rate", "a yearly rate as a fraction, 0.04 for 4%"),
		],
		title: "Savings over the years",
		summary: "What savings come to at a steady rate, next to what was put in.",
		source: r#"
<Var name="start" value={1000} />
<Var name="monthly" value={100} />
<Var name="years" value={10} />
<Var name="rate" value={0.04} />
<Let name="first" value={start == null ? 0 : start} />
<Let name="ages" value={range(1, years + 1)} />
<Let name="paid" value={ages * (monthly * 12) + first} />
<Let name="worth" value={growth(first * (1 + rate), rate, years) + cumsum(growth(1, rate, years)) * (monthly * 12)} />

<Row equal align="stretch">
<Stat label={"After " + years + (years == 1 ? " year" : " years")} value={reverse(worth)[0]} format="money" />
<Stat label="Interest" value={reverse(worth)[0] - reverse(paid)[0]} format="money" />
</Row>

<Chart type="area" labels={ages} format="money" height={160}>
<Series name="With interest" values={worth} />
<Series name="Put in" values={paid} />
</Chart>

<NumberField bind="start" label="To start with" format="money" min={0} />
<Slider bind="monthly" min={0} max={2000} step={10} label="Added each month" format="money" />
<Slider bind="years" min={1} max={40} step={1} label="Years" />
<Slider bind="rate" min={0} max={0.12} step={0.005} label="Yearly rate" format="percent" />

<Text class="text-sm text-muted">An illustration at one steady rate, before tax. Real rates move.</Text>
"#,
		queries: || json!({}),
		settings: none,
	},
	Starter {
		slug: "split-a-bill",
		taught: false,
		fills: &[
			("bill", "what the bill comes to, a number"),
			("people", "how many share it, 1 to 20"),
		],
		title: "Split a bill",
		summary: "What each person pays, with a tip if you add one.",
		source: r#"
<Var name="bill" value={60} />
<Var name="people" value={2} />
<Var name="tip" value={0.1} />
<Let name="before" value={bill == null ? 0 : bill} />

<Stat label="Each pays" value={before * (1 + tip) / people} format="money" caption={money(before * (1 + tip)) + " in all, " + money(before * tip) + " of it the tip"} />

<NumberField bind="bill" label="The bill" format="money" min={0} />
<Choice bind="tip" options={[0, 0.1, 0.125, 0.15]} labels={["No tip", "10%", "12.5%", "15%"]} label="Tip" />
<Stepper bind="people" min={1} max={20} step={1} label="People" />
"#,
		queries: || json!({}),
		settings: none,
	},
];

#[cfg(test)]
mod tests {
	use std::collections::BTreeSet;

	use super::*;
	use crate::Permissions;
	use crate::SettingKind;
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
	fn what_is_filled_in_starts_there_and_can_do_no_more() {
		let values = |json: Json| json.as_object().unwrap().clone();
		let add = Starter::find("quick-add").unwrap();
		let filled = add.filled(&values(
			json!({"price": 12.4, "shop": "Joe's \"Café\" <b>{x}"}),
		));
		assert!(
			filled
				.source
				.contains("<Var name=\"price\" value={12.4} />")
		);
		assert!(
			filled
				.source
				.contains("<Var name=\"shop\" value={\"Joe's Café bx\"} />")
		);
		assert_eq!(check(&filled, None).problems, Vec::<String>::new());
		assert_eq!(
			check(&filled, None).permissions,
			check(&add.spec(), None).permissions
		);
		let goal = Starter::find("goal-tracker").unwrap();
		let towards = goal.filled(&values(json!({"target": 2000})));
		assert_eq!(towards.settings[1].default, Some(json!(2000)));
		assert_eq!(towards.source, goal.spec().source);
		assert_eq!(goal.filled(&values(json!({"target": "all"}))), goal.spec());
		// A name it does not have, and values of another kind.
		let wrong = values(json!({"price": "lots", "shop": 3, "account": "x", "nope": 1}));
		assert_eq!(add.filled(&wrong), add.spec());
	}

	#[test]
	fn every_input_that_can_be_filled_is_there() {
		for starter in STARTERS {
			for (name, _) in starter.fills {
				let opening = format!("<Var name=\"{name}\" value={{");
				let settings = starter.spec().settings;
				assert!(
					starter.source.contains(&opening)
						|| settings
							.iter()
							.any(|setting| setting.name == *name
								&& setting.kind == SettingKind::Amount),
					"{}: {name}",
					starter.slug
				);
			}
		}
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
