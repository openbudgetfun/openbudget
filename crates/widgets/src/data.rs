//! The figures a widget may read: a fixed list of sources, each with typed
//! options and a fixed set of fields.
//!
//! A query cannot name a row of a budget. It points at a [`Setting`] by name,
//! written `$pot`, and the server puts in what the person chose.
//!
//! [`Setting`]: crate::Setting

use serde::Deserialize;
use serde::Serialize;

use crate::SettingKind;

const fn six() -> u32 {
	6
}
const fn three() -> u32 {
	3
}
const fn twelve() -> u32 {
	12
}
const fn thirty() -> u32 {
	30
}
const fn twenty() -> u32 {
	20
}

/// One thing a widget reads, resolved by the server from the person's own
/// budget each time the widget opens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "camelCase", deny_unknown_fields)]
pub enum Query {
	/// The month's totals, as one record.
	Budget {
		/// How many months back, 0 for this month.
		#[serde(default)]
		back: u32,
	},
	/// The month's envelopes.
	Envelopes {
		#[serde(default)]
		back: u32,
		#[serde(default)]
		show: WhichEnvelopes,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		envelope: Option<String>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		group: Option<String>,
	},
	/// The month's envelopes added up by group.
	Groups {
		#[serde(default)]
		back: u32,
	},
	Accounts {
		#[serde(default)]
		show: WhichAccounts,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		account: Option<String>,
	},
	/// Spending added up over recent months, largest first.
	Spending {
		by: SpendingBy,
		#[serde(default = "three")]
		months: u32,
		#[serde(default = "twenty")]
		limit: u32,
	},
	/// Spending on each of the last days, oldest first.
	DailySpending {
		#[serde(default = "thirty")]
		days: u32,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		envelope: Option<String>,
	},
	/// Money in and out in each of the last months, oldest first.
	Months {
		#[serde(default = "six")]
		months: u32,
	},
	/// What one envelope was given and spent in each of the last months.
	EnvelopeMonths {
		envelope: String,
		#[serde(default = "six")]
		months: u32,
	},
	/// What the person owns less what they owe, at the end of each month.
	NetWorth {
		#[serde(default = "twelve")]
		months: u32,
	},
	/// Recent transactions, newest first unless `order` says otherwise.
	Transactions {
		#[serde(default = "thirty")]
		days: u32,
		#[serde(default = "twenty")]
		limit: u32,
		#[serde(default)]
		show: MovementKind,
		#[serde(default)]
		order: MovementOrder,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		envelope: Option<String>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		account: Option<String>,
	},
	/// Bills and income expected soon, soonest first.
	Upcoming {
		#[serde(default = "thirty")]
		days: u32,
	},
}

/// Which envelopes [`Query::Envelopes`] lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WhichEnvelopes {
	#[default]
	All,
	Overspent,
	/// Those whose goal still needs money this month.
	NeedsMoney,
	/// Those with a goal.
	WithGoal,
	/// Those with money left.
	WithMoney,
}

/// Which accounts [`Query::Accounts`] lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WhichAccounts {
	#[default]
	All,
	OnBudget,
	OffBudget,
}

/// What [`Query::Spending`] adds up by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SpendingBy {
	Envelope,
	Group,
	Payee,
}

/// Which transactions [`Query::Transactions`] lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MovementKind {
	#[default]
	All,
	Spending,
	Income,
	/// Those no envelope holds yet.
	Uncategorised,
}

/// How [`Query::Transactions`] is ordered before it is cut to its limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MovementOrder {
	#[default]
	Newest,
	/// By size, whichever way the money went.
	Largest,
}

/// What a field of a row holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
	/// Names the row in an action's value. Never shown.
	Id,
	Text,
	/// In the budget's currency.
	Money,
	Number,
	/// A share of a whole, 0.5 for half.
	Share,
	/// `2027-03-09`.
	Date,
	Flag,
}

/// One field of a source's rows.
#[derive(Clone, Copy, Debug)]
pub struct Field {
	pub name: &'static str,
	pub kind: FieldKind,
	pub summary: &'static str,
	/// Whether it can be `null`.
	pub maybe: bool,
}

const fn field(name: &'static str, kind: FieldKind, summary: &'static str) -> Field {
	Field {
		name,
		kind,
		summary,
		maybe: false,
	}
}

const fn maybe(name: &'static str, kind: FieldKind, summary: &'static str) -> Field {
	Field {
		name,
		kind,
		summary,
		maybe: true,
	}
}

/// A source of figures: what a [`Query`] names in `from`.
#[derive(Debug)]
pub struct Source {
	pub name: &'static str,
	pub summary: &'static str,
	/// Each option, written as it is in a spec, with what it does.
	pub options: &'static [(&'static str, &'static str)],
	/// Whether it is a list of rows or one record.
	pub list: bool,
	pub fields: &'static [Field],
}

const BACK: (&str, &str) = ("back", "months back, 0 to 23; 0, this month, when left out");
const ID: Field = field("id", FieldKind::Id, "for an action's value");
const NAME: Field = field("name", FieldKind::Text, "its name");

/// Every source, in the order the guide lists them.
pub const SOURCES: &[Source] = &[
	Source {
		name: "budget",
		summary: "One month's totals.",
		options: &[BACK],
		list: false,
		fields: &[
			field("month", FieldKind::Date, "the first day of the month"),
			field("today", FieldKind::Date, "today"),
			field(
				"daysLeft",
				FieldKind::Number,
				"days left in the month, today included; 0 for a past month",
			),
			field("days", FieldKind::Number, "days in the whole month"),
			field(
				"readyToAssign",
				FieldKind::Money,
				"money not given to an envelope yet; negative when too much was given",
			),
			field("income", FieldKind::Money, "money in"),
			field("spent", FieldKind::Money, "money out, as a positive amount"),
			field("assigned", FieldKind::Money, "money given to envelopes"),
			field(
				"available",
				FieldKind::Money,
				"left in every envelope together",
			),
			field(
				"overspent",
				FieldKind::Money,
				"how far overspent envelopes are below zero, as a positive amount",
			),
		],
	},
	Source {
		name: "envelopes",
		summary: "The month's envelopes, in the order of the plan. Hidden ones are left out.",
		options: &[
			BACK,
			(
				"show",
				"`all`, `overspent`, `needsMoney`, `withGoal` or `withMoney`",
			),
			("envelope", "one envelope, from a setting: `$pot`"),
			("group", "one group's envelopes, from a setting: `$group`"),
		],
		list: true,
		fields: &[
			ID,
			NAME,
			field("group", FieldKind::Text, "the group it is in"),
			field("assigned", FieldKind::Money, "given to it this month"),
			field(
				"spent",
				FieldKind::Money,
				"spent from it this month, as a positive amount",
			),
			field(
				"available",
				FieldKind::Money,
				"left in it; negative when overspent",
			),
			field("carried", FieldKind::Money, "left over from last month"),
			maybe("goal", FieldKind::Money, "its goal"),
			maybe(
				"goalKind",
				FieldKind::Text,
				"`monthly`, `balance` or `byDate`",
			),
			maybe("goalDate", FieldKind::Date, "when a `byDate` goal is due"),
			field(
				"needed",
				FieldKind::Money,
				"what its goal still needs this month; 0 without one",
			),
		],
	},
	Source {
		name: "groups",
		summary: "The month's envelopes added up by group.",
		options: &[BACK],
		list: true,
		fields: &[
			ID,
			NAME,
			field("assigned", FieldKind::Money, "given to its envelopes"),
			field(
				"spent",
				FieldKind::Money,
				"spent from them, as a positive amount",
			),
			field("available", FieldKind::Money, "left in them"),
			field("envelopes", FieldKind::Number, "how many envelopes it has"),
		],
	},
	Source {
		name: "accounts",
		summary: "Open accounts. `balance` is `null` for an account in another currency, so balances can be added up; show `balanceText` instead.",
		options: &[
			("show", "`all`, `onBudget` or `offBudget`"),
			("account", "one account, from a setting: `$account`"),
		],
		list: true,
		fields: &[
			ID,
			NAME,
			field("kind", FieldKind::Text, "such as `Current account`"),
			maybe(
				"balance",
				FieldKind::Money,
				"what is in it; negative when owed",
			),
			field(
				"balanceText",
				FieldKind::Text,
				"the balance written out in its own currency",
			),
			field(
				"onBudget",
				FieldKind::Flag,
				"whether its money is in the plan",
			),
			field("owed", FieldKind::Flag, "whether it is a card or a loan"),
		],
	},
	Source {
		name: "spending",
		summary: "Spending added up over recent months, this one included, largest first.",
		options: &[
			("by", "`envelope`, `group` or `payee`; required"),
			("months", "1 to 12; 3 when left out"),
			("limit", "1 to 50 rows; 20 when left out"),
		],
		list: true,
		fields: &[
			NAME,
			field("spent", FieldKind::Money, "spent over those months"),
			field(
				"monthly",
				FieldKind::Money,
				"spent in a full month on average, so not counting this one",
			),
			field(
				"share",
				FieldKind::Share,
				"of all spending over those months",
			),
			field("transactions", FieldKind::Number, "how many transactions"),
		],
	},
	Source {
		name: "dailySpending",
		summary: "Spending on each of the last days, oldest first. Every day has a row.",
		options: &[
			("days", "7 to 366; 30 when left out"),
			("envelope", "one envelope, from a setting: `$pot`"),
		],
		list: true,
		fields: &[
			field("date", FieldKind::Date, "the day"),
			field("weekday", FieldKind::Number, "0 for Monday to 6 for Sunday"),
			field("spent", FieldKind::Money, "spent that day"),
		],
	},
	Source {
		name: "months",
		summary: "Money in and out in each of the last months, oldest first, from when the budget began. The last row is this month so far.",
		options: &[("months", "1 to 24; 6 when left out")],
		list: true,
		fields: &[
			field("month", FieldKind::Date, "the first day of the month"),
			field("income", FieldKind::Money, "money in"),
			field("spent", FieldKind::Money, "money out, as a positive amount"),
			field("kept", FieldKind::Money, "income less spending"),
			field("assigned", FieldKind::Money, "given to envelopes"),
		],
	},
	Source {
		name: "envelopeMonths",
		summary: "One envelope in each of the last months, oldest first, from when the budget began. The last row is this month so far.",
		options: &[
			("envelope", "the envelope, from a setting: `$pot`; required"),
			("months", "1 to 12; 6 when left out"),
		],
		list: true,
		fields: &[
			field("month", FieldKind::Date, "the first day of the month"),
			field("assigned", FieldKind::Money, "given to it"),
			field(
				"spent",
				FieldKind::Money,
				"spent from it, as a positive amount",
			),
			field("available", FieldKind::Money, "left at the end"),
		],
	},
	Source {
		name: "netWorth",
		summary: "What this budget's accounts hold less what they owe, at the end of each month, oldest first, from when the budget began.",
		options: &[("months", "2 to 24; 12 when left out")],
		list: true,
		fields: &[
			field("month", FieldKind::Date, "the first day of the month"),
			field("assets", FieldKind::Money, "what is owned"),
			field(
				"debts",
				FieldKind::Money,
				"what is owed, as a positive amount",
			),
			field("net", FieldKind::Money, "assets less debts"),
		],
	},
	Source {
		name: "transactions",
		summary: "Recent transactions, newest first.",
		options: &[
			("days", "1 to 366; 30 when left out"),
			("limit", "1 to 50; 20 when left out"),
			("show", "`all`, `spending`, `income` or `uncategorised`"),
			(
				"order",
				"`newest`, or `largest` for the biggest of those days",
			),
			("envelope", "one envelope, from a setting: `$pot`"),
			("account", "one account, from a setting: `$account`"),
		],
		list: true,
		fields: &[
			ID,
			field("date", FieldKind::Date, "when"),
			NAME,
			maybe("envelope", FieldKind::Text, "the envelope it is in"),
			field("account", FieldKind::Text, "the account it is in"),
			field(
				"amount",
				FieldKind::Money,
				"money in, or out as a negative amount",
			),
		],
	},
	Source {
		name: "upcoming",
		summary: "Bills and income expected soon, soonest first. `amount` is `null` in an account in another currency, so amounts can be added up; show `amountText` instead.",
		options: &[("days", "1 to 92; 30 when left out")],
		list: true,
		fields: &[
			ID,
			field("date", FieldKind::Date, "when"),
			field("daysAway", FieldKind::Number, "days from today"),
			NAME,
			field("account", FieldKind::Text, "the account"),
			maybe(
				"amount",
				FieldKind::Money,
				"money in, or out as a negative amount",
			),
			field(
				"amountText",
				FieldKind::Text,
				"the amount written out in its own currency",
			),
			field("repeats", FieldKind::Text, "such as `monthly`"),
		],
	},
];

impl Query {
	/// The `from` name.
	#[must_use]
	pub const fn from(&self) -> &'static str {
		match self {
			Self::Budget { .. } => "budget",
			Self::Envelopes { .. } => "envelopes",
			Self::Groups { .. } => "groups",
			Self::Accounts { .. } => "accounts",
			Self::Spending { .. } => "spending",
			Self::DailySpending { .. } => "dailySpending",
			Self::Months { .. } => "months",
			Self::EnvelopeMonths { .. } => "envelopeMonths",
			Self::NetWorth { .. } => "netWorth",
			Self::Transactions { .. } => "transactions",
			Self::Upcoming { .. } => "upcoming",
		}
	}

	/// What its source gives.
	#[must_use]
	pub fn source(&self) -> &'static Source {
		SOURCES
			.iter()
			.find(|source| source.name == self.from())
			.expect("every query has a source")
	}

	/// The settings it reads, each with the kind it needs. The names still
	/// carry their `$`.
	#[must_use]
	pub fn references(&self) -> Vec<(&str, SettingKind)> {
		let (envelope, group, account) = match self {
			Self::Envelopes {
				envelope, group, ..
			} => (envelope.as_deref(), group.as_deref(), None),
			Self::DailySpending { envelope, .. } => (envelope.as_deref(), None, None),
			Self::EnvelopeMonths { envelope, .. } => (Some(envelope.as_str()), None, None),
			Self::Accounts { account, .. } => (None, None, account.as_deref()),
			Self::Transactions {
				envelope, account, ..
			} => (envelope.as_deref(), None, account.as_deref()),
			_ => (None, None, None),
		};
		[
			(envelope, SettingKind::Envelope),
			(group, SettingKind::Group),
			(account, SettingKind::Account),
		]
		.into_iter()
		.filter_map(|(name, kind)| Some((name?, kind)))
		.collect()
	}

	/// Why its numbers are out of range, or `Ok`.
	///
	/// # Errors
	///
	/// A message naming the option and what it takes.
	pub fn check_range(&self) -> Result<(), String> {
		let within = |name: &str, value: u32, low: u32, high: u32| {
			if (low..=high).contains(&value) {
				Ok(())
			} else {
				Err(format!("`{name}` is {value}; it takes {low} to {high}"))
			}
		};
		match self {
			Self::Budget { back } | Self::Envelopes { back, .. } | Self::Groups { back } => {
				within("back", *back, 0, 23)
			}
			Self::Accounts { .. } => Ok(()),
			Self::Spending { months, limit, .. } => {
				within("months", *months, 1, 12)?;
				within("limit", *limit, 1, 50)
			}
			Self::DailySpending { days, .. } => within("days", *days, 7, 366),
			Self::Months { months } => within("months", *months, 1, 24),
			Self::EnvelopeMonths { months, .. } => within("months", *months, 1, 12),
			Self::NetWorth { months } => within("months", *months, 2, 24),
			Self::Transactions { days, limit, .. } => {
				within("days", *days, 1, 366)?;
				within("limit", *limit, 1, 50)
			}
			Self::Upcoming { days } => within("days", *days, 1, 92),
		}
	}
}
