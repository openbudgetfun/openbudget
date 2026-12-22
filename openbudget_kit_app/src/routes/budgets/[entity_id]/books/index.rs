//! Books: the trial balance and the chart of accounts of a business budget.
//!
//! A report, read like one. On a wide window the trial balance is a real
//! debit and credit table with its totals and a statement under them,
//! "Balanced" or "Out by £X", worked out from the figures on the screen so
//! it can never disagree with them. Beside it (or under it, when the window
//! is narrower) the chart of accounts, grouped as assets, liabilities,
//! equity, income and expenses, with each group's balance on the same date.
//! Choosing an account opens its details beside the page.
//!
//! The view, the date and the chosen account live in the address, so a
//! reload, a shared link and the back button all land on the same report.
use std::collections::HashMap;
use std::sync::Arc;

use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use openbudget_messages::En;
use openbudget_messages::Messages;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::Account;
use openbudget_api::Client;
use openbudget_api::Error;
use openbudget_api::ledger::LedgerAccount;
use openbudget_api::ledger::TrialBalance;
use openbudget_api::ledger::TrialBalanceRow;

use crate::components::books_chrome;
use crate::components::books_chrome::Segment;
use crate::components::budget_navigation::books_available;
use crate::components::calendar::DatePicker;
use crate::components::calm::Rule;
use crate::components::calm::{self};
use crate::components::calm_ledger;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::{self};
use crate::components::sketch::HandButton;
use crate::components::widths;
use crate::navigation;
use crate::routes::Journals;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::books::stored_date;
use crate::services::budget_accounts::AccountsState;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::books::wire_date;
use crate::services::entity_today;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

#[derive(Route, Clone, Debug, Default, PartialEq)]
pub struct Books {
	pub entity_id: String,
	/// `chart` for the chart of accounts; the trial balance when absent.
	pub view: Option<String>,
	/// The date the report is drawn up to, as `YYYY-MM-DD`; the budget's
	/// today when absent.
	pub date: Option<String>,
	/// The ledger account whose details are open.
	pub account: Option<String>,
}

impl Books {
	/// The trial balance of `entity_id` as of today, with nothing open.
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
			..Self::default()
		}
	}

	fn segment(&self) -> Segment {
		match self.view.as_deref() {
			Some("chart") => Segment::Chart,
			_ => Segment::TrialBalance,
		}
	}

	fn day(&self) -> Option<NaiveDate> {
		self.date
			.as_deref()
			.and_then(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d").ok())
	}
}

fn amount(minor: i64, currency: &str) -> String {
	openbudget_money::format_minor_for_code(minor, currency)
}

/// A figure for one side of the table, blank when there is nothing on it.
fn side(minor: i64, currency: &str) -> String {
	if minor == 0 {
		String::new()
	} else {
		amount(minor, currency)
	}
}

/// An account's balance as a trial balance shows it: the net, on the side
/// it falls, so no row carries both a debit and a credit.
fn net(debit: i64, credit: i64) -> (i64, i64) {
	if debit >= credit {
		(debit.saturating_sub(credit), 0)
	} else {
		(0, credit.saturating_sub(debit))
	}
}

/// What the net rows on the screen add up to, debit then credit. They
/// balance exactly when the gross movements do.
fn net_totals(report: &TrialBalance) -> (i64, i64) {
	report.rows.iter().fold((0, 0), |(debit, credit), row| {
		let (d, c) = net(row.debit_minor, row.credit_minor);
		(debit.saturating_add(d), credit.saturating_add(c))
	})
}

/// What the rows' gross movements add up to, debit then credit, which is
/// what the books send as their totals.
fn shown_totals(report: &TrialBalance) -> (i64, i64) {
	report.rows.iter().fold((0, 0), |(debit, credit), row| {
		(
			debit.saturating_add(row.debit_minor),
			credit.saturating_add(row.credit_minor),
		)
	})
}

/// Whether the trial balance holds together, judged only from what the
/// table shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
	Balanced,
	/// Debits and credits differ by this much.
	OutBy(i64),
	/// The rows agree with each other but not with the totals the books sent.
	TotalsDisagree,
}

fn verdict(report: &TrialBalance) -> Verdict {
	let (debit, credit) = shown_totals(report);
	if debit != credit {
		Verdict::OutBy(debit.saturating_sub(credit).saturating_abs())
	} else if report.total_debit_minor != debit || report.total_credit_minor != credit {
		Verdict::TotalsDisagree
	} else {
		Verdict::Balanced
	}
}

/// "Balanced", or what is wrong, set under the totals. An unbalanced trial
/// balance is an error in the books, never a line to make up the difference.
fn statement(report: &TrialBalance) -> Element {
	let currency = &report.currency_code;
	match verdict(report) {
		Verdict::Balanced => {
			let (debit, _) = net_totals(report);
			View()
				.role(Role::Status)
				.test_id("books-balanced")
				.aria_label(format!(
					"Balanced: debits and credits are both {}",
					calm::spoken_amount(&amount(debit, currency))
				))
				.class("min-h-9 flex-row items-center gap-1.5")
				.child(Icon::Check.draw("size-5", FUNDED_PEN))
				.child(
					Text("Balanced")
						.class(BODY)
						.class("text-base font-bold")
						.class(TEXT_FUNDED_PEN),
				)
		}
		Verdict::OutBy(out) => View()
			.class("gap-1")
			.child(Text(En.books_unbalanced()).class("font-bold"))
			.child(problem(En.books_out_by(&amount(out, currency)))),
		Verdict::TotalsDisagree => problem(
			En.books_totals_disagree().into(),
		),
	}
}

fn problem(message: String) -> Element {
	View()
		.test_id("books-unbalanced")
		.class("flex-row items-start gap-1.5")
		.child(Icon::Alert.draw("size-5 shrink-0", OVERSPENT_PEN))
		.child(
			Alert(message)
				.class("min-w-0 shrink text-base font-semibold")
				.class(TEXT_OVERSPENT_PEN),
		)
}

/// The order of the chart's groups, with the heading of each.
const GROUPS: [(&str, &str); 5] = [
	("asset", "Assets"),
	("liability", "Liabilities"),
	("equity", "Equity"),
	("income", "Income"),
	("expense", "Expenses"),
];

/// An account's balance on its normal side: what an asset or an expense
/// holds in debit, and a liability, equity or income in credit. A negative
/// figure is a balance on the other side, such as an overdrawn bank.
fn normal_balance(kind: &str, row: &TrialBalanceRow) -> i64 {
	match kind {
		"asset" | "expense" => row.debit_minor - row.credit_minor,
		_ => row.credit_minor - row.debit_minor,
	}
}

struct ReportIndex<'a> {
	rows_by_id: HashMap<&'a str, &'a TrialBalanceRow>,
}

impl<'a> ReportIndex<'a> {
	fn new(report: &'a TrialBalance) -> Self {
		let rows_by_id = report
			.rows
			.iter()
			.map(|row| (row.ledger_account_id.as_str(), row))
			.collect();
		Self { rows_by_id }
	}

	fn row_by_id(&self, id: &str) -> Option<&'a TrialBalanceRow> {
		self.rows_by_id.get(id).copied()
	}

	fn row_of(&self, account: &LedgerAccount) -> Option<&'a TrialBalanceRow> {
		account
			.id
			.as_deref()
			.and_then(|id| self.row_by_id(id))
	}

	fn is_unused(&self, account: &LedgerAccount) -> bool {
		self.row_of(account)
			.is_none_or(|row| normal_balance(&account.account_type, row) == 0)
	}
}

struct Group<'a> {
	heading: &'static str,
	kind: &'a str,
	accounts: Vec<&'a LedgerAccount>,
	/// The group's balance from the trial balance, when any of its accounts
	/// has a row there.
	balance: Option<i64>,
}

fn groups<'a>(accounts: &'a [LedgerAccount], index: &ReportIndex<'_>) -> Vec<Group<'a>> {
	let mut groups: Vec<Group<'a>> = GROUPS
		.iter()
		.map(|(kind, heading)| {
			Group {
				heading,
				kind,
				accounts: Vec::new(),
				balance: None,
			}
		})
		.collect();
	let mut other = Group {
		heading: "Other",
		kind: "",
		accounts: Vec::new(),
		balance: None,
	};
	for account in accounts {
		let group = groups
			.iter_mut()
			.find(|group| group.kind == account.account_type)
			.unwrap_or(&mut other);
		group.accounts.push(account);
		if let Some(row) = index.row_of(account) {
			let balance = normal_balance(&account.account_type, row);
			group.balance = Some(group.balance.unwrap_or(0) + balance);
		}
	}
	groups.push(other);
	groups.retain(|group| !group.accounts.is_empty());
	for group in &mut groups {
		group.accounts.sort_by(|a, b| a.code.cmp(&b.code));
	}
	groups
}

/// How much more the linked bank accounts hold than the books show for
/// them: bank lines nobody has booked yet. Only accounts in the books'
/// currency count, and only against today's trial balance, because a bank
/// balance is always today's. Zero when everything is booked.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn unbooked(bank: &[Account], report: &TrialBalance) -> i64 {
	unbooked_with_index(bank, report, &ReportIndex::new(report))
}

fn unbooked_with_index(bank: &[Account], report: &TrialBalance, index: &ReportIndex<'_>) -> i64 {
	bank.iter()
		.filter(|account| {
			account.closed_at.is_none() && account.currency_code == report.currency_code
		})
		.filter_map(|account| {
			let ledger = account.ledger_account_id.as_deref()?;
			let booked = index
				.row_by_id(ledger)
				.map_or(0, |row| row.debit_minor - row.credit_minor);
			Some(account.balance_minor - booked)
		})
		.sum()
}

/// Four figures above the books: what the business holds, what it owes,
/// what came in and what it kept after costs, each on its own sticker so the
/// page answers "how are we doing" before anyone reads a table.
fn summary(
	grouped: &[Group<'_>],
	report: &TrialBalance,
	wide: bool,
	gap: i64,
	book: Option<Element>,
) -> Element {
	let balance = |kind: &str| -> i64 {
		grouped
			.iter()
			.find(|group| group.kind == kind)
			.and_then(|group| group.balance)
			.unwrap_or(0)
	};
	let currency = report.currency_code.as_str();
	let (assets, owed, income, costs) = (
		balance("asset"),
		balance("liability"),
		balance("income"),
		balance("expense"),
	);
	let profit = income - costs;
	let cells = [
		(
			"Holds",
			MINT,
			amount(assets, currency),
			if gap > 0 {
				format!("Plus {} at the bank, not booked yet", amount(gap, currency))
			} else if gap < 0 {
				format!("Less {} at the bank, not booked yet", amount(-gap, currency))
			} else {
				"Everything the business owns".to_owned()
			},
		),
		// Owing nothing is good news, so it is not drawn in a warning hue.
		if owed == 0 {
			("Owes", LIME, amount(0, currency), "All paid up, nothing waiting".to_owned())
		} else {
			("Owes", ORANGE, amount(owed, currency), "Bills, tax and loans not paid yet".to_owned())
		},
		("Income", SKY, amount(income, currency), "Sales and other income".to_owned()),
		(
			if profit < 0 { "Loss" } else { "Profit" },
			SUN,
			amount(profit.abs(), currency),
			format!("After {} costs, before tax", amount(costs, currency)),
		),
	];
	let cards: Vec<Element> = cells
		.into_iter()
		.enumerate()
		.map(|(index, (label, hue, value, note))| {
			let content = View()
				.class("min-w-0 gap-1 px-3 py-3")
				.aria_label(format!("{label} {}. {note}", calm::spoken_amount(&value)))
				.child(
					Text(label.to_uppercase())
						.aria_hidden(true)
						.class("text-[0.8125rem] font-bold tracking-wider")
						.class(TEXT_INK),
				)
				.child(
					Text(value)
						.aria_hidden(true)
						.class(FIGURES)
						.class("text-lg min-[400px]:text-xl min-[600px]:text-2xl")
						.class(LARGE_LEADING),
				)
				// With money to book, the link says it in place of the
				// note, so the sticker stays as short as its neighbours.
				.children((index != 0 || book.is_none()).then(|| {
					Text(note)
						.aria_hidden(true)
						.class("text-sm")
						.class(TEXT_INK_2)
				}));
			let content = match (index, &book) {
				(0, Some(book)) => View()
					.class("min-w-0")
					.child(content.class("pb-0"))
					.child(View().class("items-start px-3 pb-2.5").child(book.clone())),
				_ => content,
			};
			crate::components::sketch::tall_sticker(hue, 91 + index as i64, content)
		})
		.collect();
	let grid = if wide {
		View()
			.class("w-full flex-row items-stretch gap-3")
			.children(
				cards
					.into_iter()
					.map(|card| View().class("relative min-w-0 flex-1").child(card)),
			)
	} else {
		let mut rows = View().class("w-full gap-3");
		let mut iter = cards.into_iter();
		while let Some(first) = iter.next() {
			let mut pair = View()
				.class("w-full flex-row items-stretch gap-3")
				.child(View().class("relative min-w-0 flex-1").child(first));
			if let Some(second) = iter.next() {
				pair = pair.child(View().class("relative min-w-0 flex-1").child(second));
			}
			rows = rows.child(pair);
		}
		rows
	};
	View()
		.role(Role::Group)
		.aria_label("Books at a glance")
		.test_id("books-summary")
		.class("w-full")
		.child(grid)
}

/// Where the costs went: each expense account's share of the costs, as one
/// hand-drawn bar with its key, so the biggest cost shows at a glance.
fn costs_chart(
	accounts: &[LedgerAccount],
	report: &TrialBalance,
	index: &ReportIndex<'_>,
) -> Option<Element> {
	let mut costs: Vec<(String, i64)> = accounts
		.iter()
		.filter(|account| account.account_type == "expense")
		.filter_map(|account| {
			let minor = normal_balance("expense", index.row_of(account)?);
			(minor > 0).then(|| (account.name.clone(), minor))
		})
		.collect();
	if costs.is_empty() {
		return None;
	}
	costs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
	let hues = crate::theme::category_hues(costs.iter().map(|(name, _)| name.as_str()));
	let shares = costs
		.into_iter()
		.map(|(name, minor)| {
			let hue = hues.get(&name).copied().unwrap_or_else(|| hue_for(&name));
			crate::components::charts::Share::new(name, minor, hue)
		})
		.collect();
	Some(
		View()
			.class("w-full gap-2")
			.child(calm::section_heading("Where the costs went"))
			.child(
				crate::components::charts::ShareBar::new(
					"books-costs",
					"Costs by account",
					report.currency_code.clone(),
					shares,
				)
				.render(),
			),
	)
}

#[cfg(test)]
thread_local! {
	/// Whether a test answers the twelve month-end reads behind the monthly
	/// chart. Off by default, so the many Books tests need not reply to them.
	pub(crate) static READS_MONTHS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn reads_months() -> bool {
	#[cfg(test)]
	return READS_MONTHS.get();
	#[cfg(not(test))]
	true
}

/// Whether Books reads the budget's bank accounts itself, for the money
/// still to book. Tests leave it to the sidebar's fake, which they answer.
fn reads_bank() -> bool {
	cfg!(not(test))
}

/// The last day of each of the twelve months up to `today`, oldest first,
/// with `today` as the last, and the month-end before the first: thirteen
/// dates whose trial balances differ by one month's income and costs.
fn month_ends(today: NaiveDate) -> Vec<NaiveDate> {
	use chrono::Datelike;
	let mut ends = vec![today];
	let mut month = today.with_day(1).unwrap_or(today);
	for _ in 0..12 {
		let end = month - chrono::Duration::days(1);
		ends.push(end);
		month = end.with_day(1).unwrap_or(end);
	}
	ends.reverse();
	ends
}

/// Income and costs in a trial balance, each by its normal balance.
fn income_and_costs(report: &TrialBalance) -> (i64, i64) {
	report.rows.iter().fold((0, 0), |(income, costs), row| {
		match row.account_type.as_str() {
			"income" => (income + normal_balance("income", row), costs),
			"expense" => (income, costs + normal_balance("expense", row)),
			_ => (income, costs),
		}
	})
}

/// Each month's income and costs from trial balances at consecutive
/// month-ends: a posted entry stays in the books, so one month's figures
/// are the difference between its end and the end before it.
fn monthly_figures(reports: &[TrialBalance]) -> Vec<(i64, i64)> {
	reports
		.windows(2)
		.map(|pair| {
			let (before, after) = (income_and_costs(&pair[0]), income_and_costs(&pair[1]));
			(after.0 - before.0, after.1 - before.1)
		})
		.collect()
}

/// Income against costs for each of the last twelve months, as paired bars
/// with a flag on any month that cost more than it brought in, so the books
/// show the business's rhythm and not only one date's totals. Read once per
/// sign-in, budget and day, on a desktop window.
fn monthly_chart(
	screen: &Screen,
	entity_id: &str,
	today: NaiveDate,
	currency: &str,
) -> Option<Element> {
	if !reads_months() {
		return None;
	}
	let session = screen.session.clone();
	let entity = entity_id.to_owned();
	let months = remember_keyed(
		&("books-months", session.generation(), &entity, today),
		|| None::<Vec<(i64, i64)>>,
	);
	let read_key = (
		"books-months-read",
		session.generation(),
		entity.clone(),
		today,
		live::stamp(entity_id, Area::Books),
	);
	remember_keyed(&read_key, move || {
		tasks::spawn(async move {
			let read = session
				.request(move |client, token| {
					let entity = entity.clone();
					async move {
						let reads = month_ends(today).into_iter().map(|date| {
							let (client, token, entity) = (client.clone(), token.clone(), entity.clone());
							async move { client.trial_balance(&token, &entity, &wire_date(date)).await }
						});
						futures::future::try_join_all(reads).await
					}
				})
				.await;
			if let Ok(reports) = read {
				let _ = months.try_set(Some(monthly_figures(&reports)));
			}
		});
		true
	});
	let all = months.get()?;
	// Months before the first entry are left out, rather than drawn as a
	// row of empty slots the business never had.
	let first = all
		.iter()
		.position(|(income, costs)| *income != 0 || *costs != 0)?;
	let figures = &all[first..];
	let ends = month_ends(today);
	let labels: Vec<String> = ends[1 + first..]
		.iter()
		.map(|date| {
			if *date == today {
				format!("{} so far", date.format("%b"))
			} else {
				date.format("%b").to_string()
			}
		})
		.collect();
	let income: i64 = figures.iter().map(|(income, _)| income).sum();
	let costs: i64 = figures.iter().map(|(_, costs)| costs).sum();
	let short = figures[..figures.len() - 1]
		.iter()
		.filter(|(income, costs)| costs > income)
		.count();
	let words = format!(
		"{} came in and {} went on costs {}.{}",
		amount(income, currency),
		amount(costs, currency),
		if first == 0 {
			"over the last twelve months".to_owned()
		} else {
			format!("since {}", labels[0])
		},
		match short {
			0 if figures[..figures.len() - 1].iter().all(|(income, costs)| income > costs) => {
				" Every full month made a profit.".to_owned()
			}
			0 => " No full month cost more than it brought in.".to_owned(),
			1 => " One full month cost more than it brought in.".to_owned(),
			count => format!(" {count} full months cost more than they brought in."),
		}
	);
	let last = figures.len() - 1;
	let labels_first = labels[0].clone();
	let chart = crate::components::charts::BarChart::new("books-months", words, currency.to_owned(), labels)
		.bars(crate::components::charts::Bars::new(
			"Income",
			figures.iter().map(|(income, _)| *income).collect(),
			MINT,
			leptoskit_skribble::FillStyle::Hachure,
		))
		.bars(crate::components::charts::Bars::new(
			"Costs",
			figures.iter().map(|(_, costs)| *costs).collect(),
			CORAL,
			leptoskit_skribble::FillStyle::CrossHatch,
		))
		.flag(
			figures[..last]
				.iter()
				.enumerate()
				.filter(|(_, (income, costs))| costs > income)
				.map(|(index, _)| index)
				.collect(),
			"Cost more than came in",
		)
		.now(last)
		.unfinished(last)
		// Each month's profit under its label: what the two bars mean
		// together, with no minus sign to misread.
		.notes("Profit", profit_notes(figures, currency));
	Some(
		View()
			.class("w-full gap-2")
			.test_id("books-months")
			.child(calm::section_heading(&if first == 0 {
				"Income and costs, last 12 months".to_owned()
			} else {
				format!("Income and costs since {}", labels_first)
			}))
			.child(chart.render()),
	)
}

/// Each month's profit as the chart writes it under the month: "+£2.1k" in
/// green, "£300 loss" in red, never a minus sign.
fn profit_notes(figures: &[(i64, i64)], currency: &str) -> Vec<Option<(String, leptoskit_skribble::Tone)>> {
	let short = |minor: i128| crate::components::charts::short_figure(minor, currency);
	figures
		.iter()
		.map(|(income, costs)| {
			let profit = i128::from(*income) - i128::from(*costs);
			Some(match profit.signum() {
				1 => (format!("+{}", short(profit)), FUNDED_PEN),
				-1 => (format!("{} loss", short(-profit)), OVERSPENT_PEN),
				_ => (short(0), INK_3),
			})
		})
		.collect()
}

/// The account's own currency, named only when it is not the books'.
fn foreign<'a>(account: &'a LedgerAccount, report: &TrialBalance) -> Option<&'a str> {
	account
		.currency_code
		.as_deref()
		.filter(|code| *code != report.currency_code)
}

/// Render the same report for live and synthetic data, as a phone shows
/// it: the trial balance, then the chart of accounts.
#[component]
pub fn Overview(accounts: Vec<LedgerAccount>, report: TrialBalance) -> Element {
	let index = ReportIndex::new(&report);
	let grouped = groups(&accounts, &index);
	View().class("gap-6").child(trial_list(&report)).child(
		View()
			.class("gap-2")
			.child(calm::section_heading("Chart of accounts"))
			.child(chart_list(&accounts, &report, &index, &grouped, None)),
	)
}

/// The trial balance on a phone: account, debit and credit, each row read
/// as one phrase, with the totals and the statement under them.
fn trial_list(report: &TrialBalance) -> Element {
	let currency = &report.currency_code;
	let mut content = View().class("gap-1").child(calm_ledger::table_header());
	if report.rows.is_empty() {
		return content.child(calm::empty("No posted balances for this period.", None));
	}
	for row in &report.rows {
		content = content.child(calm_ledger::account_row(
			&row.account_code,
			&row.account_name,
			side(net(row.debit_minor, row.credit_minor).0, currency),
			side(net(row.debit_minor, row.credit_minor).1, currency),
		));
	}
	let (debit, credit) = net_totals(report);
	content
		.child(calm_ledger::table_row(
			"Totals".into(),
			amount(debit, currency),
			amount(credit, currency),
			true,
		))
		.child(statement(report))
}

/// The chart of accounts on a phone: a heading per group with its balance,
/// then its accounts. `open` marks the account whose details are open.
fn chart_list(
	accounts: &[LedgerAccount],
	report: &TrialBalance,
	index: &ReportIndex<'_>,
	grouped: &[Group<'_>],
	open: Option<&Open>,
) -> Element {
	if accounts.is_empty() {
		return calm::empty("No accounts yet.", None);
	}
	let currency = &report.currency_code;
	View()
		.class("gap-5")
		.children(grouped.iter().map(|group| {
			let total = Some(amount(group.balance.unwrap_or(0), currency));
			let heading = View()
				.class("flex-row flex-wrap items-end justify-between gap-x-3")
				.child(Heading(3, group.heading).class("text-base font-bold"))
				.children(total.clone().map(|total| {
					Text(total)
						.class(FIGURES)
						.class("text-sm font-semibold")
						.class(TEXT_INK_2)
				}));
			let rows = group.accounts.iter().map(|&account| {
				let figure = index
					.row_of(account)
					.map(|row| amount(normal_balance(&account.account_type, row), currency));
				let mut phrase = format!("{} {}", account.code, account.name);
				if let Some(code) = foreign(account, report) {
					phrase.push_str(&format!(", in {code}"));
				}
				if let Some(figure) = &figure {
					phrase.push_str(&format!(", {}", calm::spoken_amount(figure)));
				}
				let content = View()
					.class("relative min-h-11 flex-row flex-wrap items-center gap-x-3 py-2")
					.child(calm::row_rule(Rule::Light))
					.child(
						View()
							.class("min-w-0 grow basis-[9rem] gap-0.5")
							.child(calm_ledger::account_name(
								&account.code,
								&account.name,
								"text-base",
							))
							.children(account.archived_at.is_some().then(|| {
								Text(En.books_account_archived()).class("text-sm font-bold")
							}))
							.children(foreign(account, report).map(|code| {
								Text(code.to_owned()).class("text-sm").class(TEXT_INK_3)
							})),
					)
					.child(match figure {
						Some(figure) => Text(figure)
							.class(FIGURES)
							.class("ml-auto text-base text-end"),
						None => Text(amount(0, currency))
							.class(FIGURES)
							.class("ml-auto text-base text-end")
							.class(TEXT_INK_3),
					});
				match (open, &account.id) {
					(Some(open), Some(id)) => {
						let selected = open.account.as_deref() == Some(id.as_str());
						let row = open
							.navigation
							.link_replace(
								Books {
									account: Some(id.clone()),
									..open.route.clone()
								},
								format!("{phrase}{}", if selected { ", open" } else { "" }),
							)
							.role(Role::Link)
							.class("rounded-lg px-1")
							.class(HOVER_BG_MIST)
							.child(content);
						if selected {
							row.class(BG_SELECT)
						} else {
							row
						}
					}
					_ => calm::spoken(content.role(Role::Group), phrase),
				}
			});
			let label = match &total {
				Some(total) => format!("{}, {}", group.heading, calm::spoken_amount(total)),
				None => group.heading.to_owned(),
			};
			View()
				.role(Role::Group)
				.aria_label(label)
				.class("gap-1")
				.child(heading)
				.children(rows)
		}))
}

/// What a row needs to open an account's details.
struct Open {
	navigation: Navigation,
	route: Books,
	account: Option<String>,
	/// Whether the chart of accounts lists the accounts at nothing too.
	unused: RwSignal<bool>,
}

fn cell(class: &str, right: bool, text: String, style: &str) -> Element {
	View()
		.role(Role::Cell)
		.class(class)
		.class(if right { "items-end pr-1" } else { "" })
		.child(Text(text).class(style))
}

/// The trial balance as a table: code, account, type, debit and credit,
/// then the totals and the statement.
fn trial_table(report: &TrialBalance, open: &Open) -> Element {
	let currency = &report.currency_code;
	let head = View()
		.role(Role::Row)
		.class("relative min-h-9 flex-row items-center gap-3 px-2")
		.class(BG_MIST)
		.child(ledger_layout::column("Code", "w-16", false))
		.child(ledger_layout::column("Account", "min-w-0 flex-1", false))
		.child(ledger_layout::column("Type", "w-24", false))
		.child(ledger_layout::column("Debit", "w-32", true))
		.child(ledger_layout::column("Credit", "w-32", true));
	let rows = report.rows.iter().map(|row| {
		let selected = open.account.as_deref() == Some(row.ledger_account_id.as_str());
		let name = open
			.navigation
			.link_replace(
				Books {
					account: Some(row.ledger_account_id.clone()),
					..open.route.clone()
				},
				format!(
					"{} {}{}",
					row.account_code,
					row.account_name,
					if selected { ", open" } else { "" }
				),
			)
			.role(Role::Link)
			.class("min-h-9 justify-center")
			.child(Text(row.account_name.clone()).class("text-sm"));
		let line = View()
			.role(Role::Row)
			.class("relative min-h-11 flex-row items-center gap-3 px-2")
			.class(HOVER_BG_MIST)
			.child(calm::row_rule(Rule::Light))
			.child(cell("w-16", false, row.account_code.clone(), FIGURES))
			.child(View().role(Role::Cell).class("min-w-0 flex-1").child(name))
			.child(cell(
				"w-24",
				false,
				calm_ledger::display_kind(&row.account_type).to_owned(),
				"text-sm",
			))
			.child(cell("w-32", true, side(net(row.debit_minor, row.credit_minor).0, currency), FIGURES))
			.child(cell(
				"w-32",
				true,
				side(net(row.debit_minor, row.credit_minor).1, currency),
				FIGURES,
			));
		if selected {
			line.class(BG_SELECT)
		} else {
			line
		}
	});
	let (debit, credit) = net_totals(report);
	let totals = View()
		.role(Role::Row)
		.class("relative min-h-11 flex-row items-center gap-3 px-2")
		.child(calm::rule(Rule::Strong).class("absolute top-0 left-0"))
		.child(View().role(Role::Cell).class("w-16"))
		.child(cell(
			"min-w-0 flex-1",
			false,
			"Totals".into(),
			"text-sm font-bold",
		))
		.child(View().role(Role::Cell).class("w-24"))
		.child(cell("w-32", true, amount(debit, currency), FIGURES).class("font-bold"))
		.child(cell("w-32", true, amount(credit, currency), FIGURES).class("font-bold"));
	let table = View()
		.role(Role::Table)
		.aria_label("Trial balance")
		.test_id("books-trial-balance")
		.class("w-full")
		.child(head);
	if report.rows.is_empty() {
		return View()
			.class("gap-3")
			.child(table)
			.child(calm::empty("No posted balances for this period.", None));
	}
	View()
		.class("gap-3")
		.child(table.children(rows).child(totals))
		.child(statement(report))
}

#[cfg(test)]
fn chart_table(accounts: &[LedgerAccount], report: &TrialBalance, open: &Open) -> Element {
	let index = ReportIndex::new(report);
	let grouped = groups(accounts, &index);
	chart_table_indexed(accounts, report, &index, &grouped, open)
}

/// The chart of accounts as a compact table, grouped, with each group's
/// balance on the report's date.
fn chart_table_indexed(
	accounts: &[LedgerAccount],
	report: &TrialBalance,
	index: &ReportIndex<'_>,
	grouped: &[Group<'_>],
	open: &Open,
) -> Element {
	if accounts.is_empty() {
		return calm::empty("No accounts yet.", None);
	}
	let currency = &report.currency_code;
	let head = View()
		.role(Role::Row)
		.class("relative min-h-9 flex-row items-center gap-3 px-2")
		.class(BG_MIST)
		.child(ledger_layout::column("Code", "w-16", false))
		.child(ledger_layout::column("Account", "min-w-0 flex-1", false))
		.child(ledger_layout::column("Balance", "w-32", true));
	let show_unused = open.unused.get();
	let hidden = accounts
		.iter()
		.filter(|account| account.id.is_some() && account.id != open.account)
		.filter(|account| index.is_unused(account))
		.count();
	let mut table = View()
		.role(Role::Table)
		.aria_label("Chart of accounts")
		.test_id("books-chart")
		.class("w-full")
		.child(head)
		.child(calm::rule(Rule::Light));
	let balance_of = |kind: &str| {
		grouped
			.iter()
			.find(|group| group.kind == kind)
			.and_then(|group| group.balance)
			.unwrap_or(0)
	};
	let (assets, owed, equity, profit) = (
		balance_of("asset"),
		balance_of("liability"),
		balance_of("equity"),
		balance_of("income") - balance_of("expense"),
	);
	for group in grouped {
		// Each kind of account on a band in its own colour, its total the
		// strongest figure in the group.
		let hue = match group.kind {
			"asset" => MINT,
			// Owing is normal for a business: amber, keeping red for a
			// problem.
			"liability" => ORANGE,
			"equity" => GRAPE,
			"income" => SKY,
			"expense" => SUN,
			_ => LIME,
		};
		table = table.child(
			View()
				.role(Role::Row)
				.class("relative mt-3 min-h-10 flex-row items-center gap-3 rounded-lg px-2 py-1.5")
				.class(tone_class("bg", hue.wash))
				.child(
					View()
						.role(Role::RowHeader)
						.class("min-w-0 flex-1")
						.child(
							Text(group.heading)
								.class("text-base font-bold")
								.class(tone_class("text", hue.pen)),
						),
				)
				.child({
					let total = group.balance.unwrap_or(0);
					// A zero total reads as quietly as a zero row.
					let style = if total == 0 {
						format!("{FIGURES} {TEXT_INK_3}")
					} else {
						format!("{FIGURES} font-bold")
					};
					cell("w-32", true, amount(total, currency), &style)
				}),
		);
		for &account in &group.accounts {
			let Some(id) = account.id.clone() else {
				continue;
			};
			let selected = open.account.as_deref() == Some(id.as_str());
			let balance = index
				.row_of(account)
				.map(|row| normal_balance(&account.account_type, row));
			if !show_unused && !selected && balance.is_none_or(|minor| minor == 0) {
				continue;
			}
			let name = open
				.navigation
				.link_replace(
					Books {
						account: Some(id),
						..open.route.clone()
					},
					format!(
						"{} {}{}",
						account.code,
						account.name,
						if selected { ", open" } else { "" }
					),
				)
				.role(Role::Link)
				.class("min-h-9 flex-row flex-wrap items-center gap-x-2")
				.child(Text(account.name.clone()).class("text-sm"))
				.children(
					account
						.archived_at
						.is_some()
						.then(|| Text(En.books_account_archived()).class("text-sm font-bold")),
				)
				.children(foreign(account, report).map(|code| {
					Text(code.to_owned())
						.class("text-[0.8125rem] font-semibold")
						.class(TEXT_INK_3)
				}));
			let line = View()
				.role(Role::Row)
				.class("relative min-h-11 flex-row items-center gap-3 px-2")
				.class(HOVER_BG_MIST)
				.child(calm::row_rule(Rule::Light))
				.child(cell("w-16", false, account.code.clone(), FIGURES))
				.child(View().role(Role::Cell).class("min-w-0 flex-1").child(name))
				.child(match balance {
					Some(minor) => cell("w-32", true, amount(minor, currency), FIGURES),
					// An account nothing has touched reads as a quiet zero,
					// not a gap.
					None => cell(
						"w-32",
						true,
						amount(0, currency),
						&format!("{FIGURES} {TEXT_INK_3}"),
					),
				});
			table = table.child(if selected {
				line.class(BG_SELECT)
			} else {
				line
			});
		}
	}
	// The balance sheet closes: what the business holds equals what it owes,
	// its equity and the profit not yet moved into equity.
	let claims = owed + equity + profit;
	let closing = |label: String, minor: i64, strong: bool| {
		View()
			.role(Role::Row)
			.class("relative min-h-10 flex-row items-center gap-3 px-2")
			.child(calm::row_rule(Rule::Light))
			.child(View().class("w-16"))
			.child(
				View()
					.role(Role::RowHeader)
					.class("min-w-0 flex-1")
					.child(Text(label).class(if strong { "text-sm font-bold" } else { "text-sm" })),
			)
			.child(cell(
				"w-32",
				true,
				amount(minor, currency),
				&if strong { format!("{FIGURES} font-bold") } else { FIGURES.to_owned() },
			))
	};
	table
		.child(closing(
			if profit < 0 { "Loss not yet in equity".into() } else { "Profit not yet in equity".into() },
			profit,
			false,
		))
		.child(closing(
			if claims == assets {
				"Owed, equity and profit · matches assets".into()
			} else {
				"Owed, equity and profit".into()
			},
			claims,
			true,
		))
		.children((hidden > 0).then(|| {
			let unused = open.unused;
			let label = match (show_unused, hidden) {
				(true, _) => "Hide accounts at nothing".to_owned(),
				(false, 1) => "Show 1 account at nothing".to_owned(),
				(false, count) => format!("Show {count} accounts at nothing"),
			};
			View()
				.class("items-start pt-1")
				.child(
					calm::action(label)
						.test_id("books-chart-unused")
						.class(TEXT_INK_2)
						.on_press(move || unused.update(|shown| *shown = !*shown)),
				)
		}))
}

/// An account nothing has moved by the report's date: no row, or a row
/// that nets to nothing.
#[cfg(test)]
fn unused(report: &TrialBalance, account: &LedgerAccount) -> bool {
	ReportIndex::new(report).is_unused(account)
}

/// One account's details: what it is and where it stood on the date.
fn account_detail(
	snapshot: &Snapshot,
	index: &ReportIndex<'_>,
	id: &str,
	route: &Books,
	navigation: &Navigation,
) -> Option<(Element, Element)> {
	let report = &snapshot.report;
	let account = snapshot
		.accounts
		.iter()
		.find(|account| account.id.as_deref() == Some(id));
	let row = index.row_by_id(id);
	let (code, name, kind) = match (account, row) {
		(Some(account), _) => (&account.code, &account.name, &account.account_type),
		(None, Some(row)) => (&row.account_code, &row.account_name, &row.account_type),
		(None, None) => return None,
	};
	let currency = &report.currency_code;
	let close = {
		let navigation = navigation.clone();
		let route = route.clone();
		move || {
			navigation.replace(Books {
				account: None,
				..route.clone()
			})
		}
	};
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(
			View()
				.class("min-w-0 shrink gap-0.5")
				.child(
					Text(code.clone())
						.class(FIGURES)
						.class("text-sm")
						.class(TEXT_INK_3),
				)
				.child(Heading(2, name.clone()).class(DISPLAY).class("text-xl")),
		)
		.child(ledger_layout::icon_button("Close account details", Icon::Close).on_press(close));
	let detail = |label: &str, value: String| {
		calm::spoken(
			View()
				.role(Role::Group)
				.class(
					"relative min-h-11 flex-row flex-wrap items-center justify-between gap-x-3 py-2",
				)
				.child(calm::row_rule(Rule::Light))
				.child(
					Text(label.to_owned())
						.class("text-sm")
						.class(TEXT_INK_2),
				)
				.child(Text(value.clone()).class("text-base")),
			format!("{label}: {value}"),
		)
	};
	let date = snapshot.date.format("%-d %b %Y").to_string();
	let mut body = View()
		.class("gap-1")
		.child(detail("Type", calm_ledger::display_kind(kind).to_owned()))
		.child(detail(
			"Currency",
			account
				.and_then(|account| account.currency_code.clone())
				.unwrap_or_else(|| currency.clone()),
		));
	if let Some(role) = account.and_then(|account| account.system_role.as_deref()) {
		let mut role = role.replace('_', " ");
		if let Some(first) = role.get(..1) {
			role = format!("{}{}", first.to_uppercase(), &role[1..]);
		}
		body = body.child(detail("Role", role));
	}
	body = match row {
		Some(row) => {
			let (minor, side) = if row.debit_minor >= row.credit_minor {
				(row.debit_minor - row.credit_minor, "debit")
			} else {
				(row.credit_minor - row.debit_minor, "credit")
			};
			body.child(detail(
				&format!("Balance on {date}"),
				if minor == 0 {
					amount(0, currency)
				} else {
					format!("{} {side}", amount(minor, currency))
				},
			))
		}
		None => {
			body.child(
				Text(format!("Nothing posted to this account by {date}."))
					.class("py-2 text-sm")
					.class(TEXT_INK_2),
			)
		}
	};
	let entries = {
		let navigation = navigation.clone();
		let target = Journals::new(route.entity_id.clone());
		ledger_layout::quiet_action("Open book entries", Icon::Right)
			.on_press(move || navigation.navigate(target.clone()))
	};
	body = body.child(
		View().class("pt-3 gap-1").child(entries).child(
			Text("Entries lists every account's entries together.")
				.class("text-sm")
				.class(TEXT_INK_3),
		),
	);
	Some((header, body))
}

struct Snapshot {
	chart_failed: bool,
	accounts: Arc<[LedgerAccount]>,
	report: TrialBalance,
	date: NaiveDate,
	/// The budget's today, so a bank balance (always today's) is compared
	/// only with a trial balance of the same day.
	today: NaiveDate,
}

#[derive(Clone, Copy)]
enum ReportRequest {
	Current,
	Loading,
	Failed(NaiveDate),
}

#[derive(Clone)]
enum State {
	Loading,
	Unavailable,
	NoReport(Arc<[LedgerAccount]>, NaiveDate, bool),
	Failed,
	Ready(Arc<Snapshot>, ReportRequest),
}

#[derive(Clone)]
struct Screen {
	route: Books,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
	calendar: DatePicker,
}

impl Screen {
	/// Whether this budget's books are still on screen: a change of view,
	/// date or account keeps the request that is under way.
	fn current(&self) -> bool {
		matches!(
			self.navigation.current(),
			crate::routes::Route::Books(route) if route.entity_id == self.route.entity_id
		) && self.state.try_get_untracked().is_some()
	}

	fn active(&self) -> bool {
		self.current() && self.session.generation() == self.generation
	}

	fn load(&self, change: Option<(Arc<Snapshot>, NaiveDate)>) {
		if !self.active() {
			return;
		}
		self.state.set(match &change {
			Some((previous, _)) => State::Ready(previous.clone(), ReportRequest::Loading),
			None => State::Loading,
		});
		let screen = self.clone();
		tasks::spawn(async move {
			if !screen.active() {
				return;
			}
			let result = screen
				.session
				.request(|client, token| screen.read(client, token, change.as_ref()))
				.await;
			if screen.current() && !screen.session.is_signed_in() {
				screen.navigation.replace(screen.route.clone());
			} else if screen.active() {
				screen.state.set(match (result, change) {
					(Ok(state), _) => state,
					(Err(_), Some((previous, date))) => {
						State::Ready(previous, ReportRequest::Failed(date))
					}
					(Err(_), None) => State::Failed,
				});
			}
		});
	}

	async fn read(
		&self,
		client: Client,
		token: String,
		change: Option<&(Arc<Snapshot>, NaiveDate)>,
	) -> Result<State, Error> {
		let id = &self.route.entity_id;
		let (accounts, date, today, chart_failed) = if let Some((previous, date)) = change {
			(
				previous.accounts.clone(),
				*date,
				previous.today,
				previous.chart_failed,
			)
		} else {
			let entity = client.entity(&token, id).await?;
			if entity.id.as_ref() != Some(id) {
				return Err(Error::InvalidPayload);
			}
			if !books_available(&entity) {
				return Ok(State::Unavailable);
			}
			let accounts = client.ledger_accounts_including_archived(&token, id).await;
			let chart_failed = accounts.is_err();
			let accounts = accounts.unwrap_or_default();
			if accounts.iter().any(|account| &account.entity_id != id) {
				return Err(Error::InvalidPayload);
			}
			let today = entity_today(&entity.time_zone).ok_or(Error::InvalidPayload)?;
			(
				accounts.into(),
				self.route.day().unwrap_or(today),
				today,
				chart_failed,
			)
		};
		let report = match client.trial_balance(&token, id, &wire_date(date)).await {
			Ok(report) => report,
			Err(_) if change.is_none() => {
				return Ok(State::NoReport(accounts, today, chart_failed));
			}
			Err(error) => return Err(error),
		};
		if &report.entity_id != id || stored_date(&report.as_of) != Some(date) {
			return Err(Error::InvalidPayload);
		}
		Ok(State::Ready(
			Arc::new(Snapshot {
				chart_failed,
				accounts,
				report,
				date,
				today,
			}),
			ReportRequest::Current,
		))
	}

	/// Draw the report up to `date`, keeping the accounts already read.
	fn fetch(&self, date: NaiveDate) {
		if let Some(State::Ready(previous, request)) = self.state.try_get_untracked()
			&& !matches!(request, ReportRequest::Loading)
			&& (previous.date != date || matches!(request, ReportRequest::Failed(_)))
		{
			self.load(Some((previous, date)));
		}
	}

	/// Put `date` in the address; the page then fetches it.
	fn change_date(&self, date: NaiveDate) {
		if let Some(State::Ready(previous, ReportRequest::Current | ReportRequest::Failed(_))) =
			self.state.try_get_untracked()
			&& previous.date != date
		{
			self.navigation.replace(Books {
				date: Some(date.format("%Y-%m-%d").to_string()),
				..self.route.clone()
			});
		}
	}
}

/// The as-of date and, while a new date loads or after it failed, what is
/// happening.
fn date_tools(screen: &Screen, snapshot: &Snapshot, request: ReportRequest) -> Element {
	let shown = crate::components::calm_forms::display_date(&snapshot.date.to_string());
	let calendar = screen.calendar;
	let date = snapshot.date;
	let picker = Pressable(format!("As of {shown}"))
		.aria_label(format!("As of {shown}"))
		.focus_on(calendar.focus())
		.enabled(!matches!(request, ReportRequest::Loading))
		.class(BODY)
		.class("min-h-11 min-[900px]:min-h-9 flex-row items-center gap-2 rounded-lg border px-3")
		.class(BORDER_CONTROL)
		.class(BG_PAPER)
		.class(HOVER_BG_MIST)
		.on_press(move || calendar.open(date))
		.child(
			Text("As of")
				.class("text-sm font-medium")
				.class(TEXT_INK_2),
		)
		.child(
			Text(shown)
				.class(FIGURES)
				.class("text-sm font-semibold")
				.class(TEXT_INK),
		)
		.child(calm::chevron());
	let mut tools = View()
		.class("flex-row flex-wrap items-center gap-x-3 gap-y-1")
		.child(picker);
	match request {
		ReportRequest::Current => {}
		ReportRequest::Loading => tools = tools.child(calm::status("Loading trial balance…")),
		ReportRequest::Failed(date) => {
			let retry = screen.clone();
			tools = tools
				.child(
					Alert("Could not load the trial balance for that date.".to_owned())
						.class("text-sm"),
				)
				.child(calm::action("Retry trial balance").on_press(move || retry.fetch(date)));
		}
	}
	tools
}

fn pencil() -> Element {
	ledger_layout::sketch(
		"books",
		"Loading books",
		"Still loading books…",
		ledger_layout::sketch_rows(6),
	)
}

#[component]
pub fn Page(route: &Books, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if session.signed_out() {
		let navigation = navigation.clone();
		return View()
			.class("gap-3 p-4")
			.child(calm::title_in("Books", crate::theme::TEAL))
			.child(Text("Sign in to see your books."))
			.child(
				HandButton::builder()
					.label("Sign in")
					.theme(OPENBUDGET)
					.variant(leptoskit_skribble::ButtonVariant::Primary)
					.class(format!("{BODY} min-h-11 px-3 py-2"))
					.on_press(move || navigation.replace(Login))
					.build(),
			);
	}
	let generation = session.generation();
	let key = (route.entity_id.clone(), generation);
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session,
		generation,
		state: remember_keyed(&key, || State::Loading),
		calendar: DatePicker::new(&key),
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load(None));
	if live::observe(
		&route.entity_id,
		&key,
		Area::Books,
		matches!(
			screen.state.get(),
			State::Loading | State::Ready(_, ReportRequest::Loading)
		),
	) == LiveUpdate::Refresh
	{
		let reader = screen.clone();
		tasks::spawn(async move {
			let result = reader
				.session
				.request(|client, token| reader.read(client, token, None))
				.await;
			if reader.active()
				&& reader.navigation.current() == crate::routes::Route::Books(reader.route.clone())
				&& let Ok(state) = result
			{
				reader.state.set(state);
			}
		});
	}
	if let Some(day) = route.day() {
		let follow = screen.clone();
		remember_keyed(&(key.clone(), day), move || follow.fetch(day));
	}
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	{
		let back = screen.clone();
		let navigation = navigation.clone();
		let route = route.clone();
		crate::navigation::on_system_back(move || {
			if !back.active() {
				return false;
			}
			if back.calendar.dismiss() {
				return true;
			}
			if route.account.is_none() {
				return false;
			}
			navigation.replace(Books {
				account: None,
				..route.clone()
			});
			true
		});
	}

	let segment = route.segment();
	let state = screen.state.get();
	let snapshot = match &state {
		State::Ready(snapshot, request) => Some((snapshot.clone(), *request)),
		_ => None,
	};
	let admin = match &state {
		State::Ready(s, _) => Some((s.accounts.as_ref(), s.today)),
		State::NoReport(accounts, today, _) => Some((accounts.as_ref(), *today)),
		_ => None,
	}
	.map(|(accounts, today)| {
		let refresh = screen.clone();
		crate::components::books_admin::controls(
			&screen.session,
			&route.entity_id,
			today,
			(segment == Segment::Chart).then_some(accounts),
			move || refresh.load(None),
		)
	});
	if let Some((snapshot, _)) = &snapshot {
		let change = screen.clone();
		if let Some(calendar) =
			screen
				.calendar
				.render_calm("Choose trial balance date", snapshot.date, move |date| {
					change.change_date(date)
				}) {
			return calendar;
		}
	}

	let wide = navigation::table_width();
	let open = Open {
		navigation: navigation.clone(),
		route: route.clone(),
		account: route.account.clone(),
		unused: remember_keyed(&(key.clone(), "unused"), || false),
	};
	let tools = snapshot
		.as_ref()
		.map(|(snapshot, request)| date_tools(&screen, snapshot, *request));
	let shown = (!matches!(state, State::Unavailable)).then_some(segment);
	let header = books_chrome::header(navigation, &route.entity_id, shown, tools);
	let mut detail = None;
	let body = match &state {
		State::Loading => pencil(),
		State::NoReport(accounts, _, chart_failed) => {
			let retry = screen.clone();
			let mut view = View()
				.class("gap-2")
				.child(calm::error_retry(En.books_trial_failed(), move || {
					retry.load(None)
				}));
			if *chart_failed {
				view = view.child(Alert(En.books_chart_failed()))
			}
			for account in accounts.iter() {
				view = view
					.child(calm_ledger::account_name(
						&account.code,
						&account.name,
						"text-base",
					))
					.children(
						account
							.archived_at
							.is_some()
							.then(|| Text(En.books_account_archived())),
					);
			}
			view
		}
		State::Unavailable => calm::empty("Books are unavailable for this budget.", None),
		State::Failed => {
			let retry = screen.clone();
			calm::error_retry("Could not load books.", move || {
				if matches!(retry.state.try_get_untracked(), Some(State::Failed)) {
					retry.load(None);
				}
			})
		}
		State::Ready(snapshot, _) => {
			let report = &snapshot.report;
			let accounts = &snapshot.accounts;
			let index = ReportIndex::new(report);
			let grouped = groups(accounts, &index);
			detail = route
				.account
				.as_deref()
				.and_then(|id| account_detail(snapshot, &index, id, route, navigation));
			let in_words = Text(format!("All figures in {}", report.currency_code))
				.class("text-sm")
				.class(TEXT_INK_2);
			// The four figures lead the overview on every width: two by two
			// on a phone, in a row on a desk. A desk repeats them over the
			// accounts; a phone goes straight to the accounts there.
			let glance = (!snapshot.chart_failed
				&& (segment == Segment::TrialBalance || (segment == Segment::Chart && wide)))
				.then(|| {
					// The sidebar has the bank accounts already; read them
					// rather than asking again.
					let bank = BudgetAccounts::for_budget(&screen.session, &route.entity_id);
					// A phone has no sidebar to read them, so ask here; the
					// read is shared, so a desk asks only once.
					if reads_bank() {
						bank.ensure(&screen.session, navigation, &route.entity_id);
					}
					let gap = match bank.state() {
						AccountsState::Ready(bank) if snapshot.date == snapshot.today => {
							unbooked_with_index(&bank, report, &index)
						}
						_ => 0,
					};
					let book = (gap != 0 && crate::services::books::access(&route.entity_id).is_ok()).then(|| {
						let navigation = navigation.clone();
						let entity_id = route.entity_id.clone();
						let currency = report.currency_code.as_str();
						let label = if gap > 0 {
							format!("{} to book", amount(gap, currency))
						} else {
							format!("{} over the bank", amount(-gap, currency))
						};
						Pressable(label.clone())
							.class(BODY)
							.class("min-h-8 min-w-11 flex-row items-center gap-1 rounded-md")
							.child(
								Text(label)
									.class("min-w-0 shrink text-sm font-semibold")
									.class(tone_class("text", MINT.pen)),
							)
							.child(
								Icon::Right
									.draw("size-3.5 shrink-0", MINT.pen)
									.test_id("plan-button-icon"),
							)
							.on_press(move || {
								navigation.navigate(crate::routes::JournalBank {
									entity_id: entity_id.clone(),
								})
							})
					});
					summary(&grouped, report, wide, gap, book)
				});
			let balanced = verdict(report) == Verdict::Balanced;
			let trial_heading = || {
				View()
					.class("min-h-8 flex-row flex-wrap items-center gap-2")
					.child(calm::section_heading("Trial balance"))
					.children(balanced.then(|| {
						View()
							.class("flex-row items-center gap-1 rounded-md border px-2 py-0.5")
							.class(tone_class("border", MINT.pen))
							.class(tone_class("bg", MINT.wash))
							.child(Icon::Check.draw("size-3.5 shrink-0", MINT.pen))
							.child(
								Text("Balanced")
									.class("text-[0.8125rem] font-semibold")
									.class(TEXT_INK),
							)
					}))
			};
			let chart_heading = || {
				let count = accounts.len();
				View()
					.class("min-h-8 flex-row flex-wrap items-center gap-2")
					.child(calm::section_heading("Chart of accounts"))
					.children((count > 0).then(|| {
						View()
							.class("rounded-md px-2 py-0.5")
							.class(BG_MIST_2)
							.child(
								Text(if count == 1 {
									"1 account".to_owned()
								} else {
									format!("{count} accounts")
								})
								.class("text-[0.8125rem] font-semibold")
								.class(TEXT_INK_2),
							)
					}))
			};
			let tables = match (segment, wide && !snapshot.chart_failed) {
				(Segment::Chart, _) if snapshot.chart_failed => View(),
				(Segment::TrialBalance, true) => {
					// Side by side once both tables have room: later while the
					// inspector takes its width beside the page.
					// The 3:2 shares apply only side by side. Stacked, a zero
					// basis lets the native hosts squeeze the trial balance
					// under its rows, so the chart drew over it on an iPad.
					let (beside, wider, narrower) = if detail.is_some() {
						(
							"min-[1800px]:flex-row",
							"min-[1800px]:flex-[3]",
							"min-[1800px]:flex-[2]",
						)
					} else {
						(
							"min-[1440px]:flex-row",
							"min-[1440px]:flex-[3]",
							"min-[1440px]:flex-[2]",
						)
					};
					View()
						.class("w-full gap-8 min-[1440px]:gap-10")
						.class(beside)
						.child(
							View()
								.class("min-w-0 gap-2")
								.class(wider)
								.child(trial_heading())
								.child(in_words)
								.child(trial_table(report, &open))
								.children(
									costs_chart(accounts, report, &index)
										.map(|chart| chart.class("pt-6")),
								),
						)
						.child(
							View()
								.class("min-w-0 gap-2")
								.class(narrower)
								.child(chart_heading())
								.child(
									Text("Balances on the same date")
										.class("text-sm")
										.class(TEXT_INK_2),
								)
								.child(chart_table_indexed(
									accounts, report, &index, &grouped, &open,
								)),
						)
				}
				(Segment::Chart, true) => {
					View()
						.class("w-full gap-2")
						.child(calm::section_heading("Chart of accounts"))
						.child(in_words)
						.child(chart_table_indexed(
							accounts, report, &index, &grouped, &open,
						))
				}
				(Segment::TrialBalance, false) => {
					View()
						.class("w-full gap-2")
						.child(trial_heading())
						.child(in_words)
						.child(trial_list(report))
				}
				(Segment::Chart, false) => {
					View()
						.class("w-full gap-2")
						.child(calm::section_heading("Chart of accounts"))
						.child(in_words)
						.child(chart_list(accounts, report, &index, &grouped, Some(&open)))
				}
				(Segment::Entries | Segment::Receipts, _) => View(),
			};
			let months = (wide && segment == Segment::TrialBalance && snapshot.date == snapshot.today)
				.then(|| monthly_chart(&screen, &route.entity_id, snapshot.today, &report.currency_code))
				.flatten();
			View()
				.class("w-full gap-4 min-[900px]:gap-6")
				.children(snapshot.chart_failed.then(|| {
					let retry = screen.clone();
					calm::error_retry(En.books_chart_failed(), move || retry.load(None))
				}))
				.children(glance)
				.children(months)
				.child(tables)
		}
	};

	let main = ScrollView().class("min-h-0 min-w-0 flex-1").child(
		View()
			.class("w-full gap-4 min-[900px]:gap-6 px-4 py-4 min-[600px]:px-5 min-[900px]:px-6 min-[900px]:py-6")
			.child(header)
			.children(admin)
			.child(body),
	);
	let mut docked = None;
	let mut sheet = None;
	if let Some((header, detail)) = detail {
		docked = Some(
			View()
				.role(Role::Complementary)
				.aria_label("Account details")
				.test_id("books-inspector")
				.class(widths::DOCKED)
				.class("relative w-[360px] shrink-0 min-[1600px]:w-[400px]")
				.child(
					View()
						.aria_hidden(true)
						.class("absolute top-0 bottom-0 left-0 w-px")
						.class(BG_RULE),
				)
				.child(ledger_layout::docked_header(header.clone()))
				.child(ledger_layout::pane(detail.clone()).class("grow")),
		);
		if !navigation::inspector_docks() {
			let navigation = navigation.clone();
			let route = route.clone();
			sheet = Some(
				ledger_layout::sheet(
					"Account details",
					"books-sheet",
					ledger_layout::Form::Fit,
					ledger_layout::Parts::new(ledger_layout::pane(detail)).header(header),
					move || {
						navigation.replace(Books {
							account: None,
							..route.clone()
						})
					},
				)
				.class(widths::UNDOCKED),
			);
		}
	}

	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(BG_PAPER)
		.child(
			View()
				.class("min-h-0 min-w-0 flex-1 flex-row")
				.child(main)
				.children(docked),
		)
		.children(books_chrome::foot(navigation, &route.entity_id, shown))
		.children(sheet)
}

#[cfg(test)]
mod tests {
	#[test]
	fn each_month_says_its_profit_without_a_minus() {
		let notes = super::profit_notes(&[(240_000, 30_000), (20_000, 50_000), (0, 0)], "GBP");
		let words: Vec<_> = notes.into_iter().map(|note| note.unwrap().0).collect();
		assert_eq!(words, ["+£2.1k", "£300 loss", "£0"]);
	}

	use super::*;

	fn report(rows: &[(i64, i64)], totals: (i64, i64)) -> TrialBalance {
		TrialBalance {
			entity_id: "e".into(),
			currency_code: "GBP".into(),
			as_of: "2026-11-30T00:00:00.000Z".into(),
			rows: rows
				.iter()
				.enumerate()
				.map(|(index, (debit, credit))| {
					TrialBalanceRow {
						ledger_account_id: index.to_string(),
						account_code: index.to_string(),
						account_name: format!("Account {index}"),
						account_type: "asset".into(),
						system_role: None,
						debit_minor: *debit,
						credit_minor: *credit,
						net_minor: debit - credit,
					}
				})
				.collect(),
			total_debit_minor: totals.0,
			total_credit_minor: totals.1,
		}
	}

	#[test]
	fn month_ends_run_a_year_up_to_today() {
		let today = NaiveDate::from_ymd_opt(2026, 3, 14).unwrap();
		let ends = month_ends(today);
		assert_eq!(ends.len(), 13);
		// The end of March 2025 opens April, the first of twelve months.
		assert_eq!(ends[0], NaiveDate::from_ymd_opt(2025, 3, 31).unwrap());
		assert_eq!(ends[1], NaiveDate::from_ymd_opt(2025, 4, 30).unwrap());
		assert_eq!(ends[11], NaiveDate::from_ymd_opt(2026, 2, 28).unwrap());
		assert_eq!(ends[12], today);
	}

	#[test]
	fn a_month_is_the_difference_between_two_month_ends() {
		let books = |sales: i64, rent: i64| {
			let mut report = report(&[(0, sales), (rent, 0)], (rent, sales));
			report.rows[0].account_type = "income".into();
			report.rows[1].account_type = "expense".into();
			report
		};
		let figures = monthly_figures(&[books(1_000, 200), books(2_500, 900), books(2_500, 1_400)]);
		assert_eq!(figures, vec![(1_500, 700), (0, 500)]);
	}

	#[test]
	fn the_statement_follows_the_rows_on_screen() {
		assert_eq!(
			verdict(&report(&[(500, 0), (0, 500)], (500, 500))),
			Verdict::Balanced
		);
		assert_eq!(
			verdict(&report(&[(500, 0), (0, 380)], (500, 380))),
			Verdict::OutBy(120)
		);
		assert_eq!(
			verdict(&report(&[(0, 380), (500, 0)], (500, 500))),
			Verdict::OutBy(120),
			"the rows decide, not the totals the server reports"
		);
		assert_eq!(
			verdict(&report(&[(500, 0), (0, 500)], (600, 600))),
			Verdict::TotalsDisagree
		);
		assert_eq!(verdict(&report(&[], (0, 0))), Verdict::Balanced);
	}

	fn ledger(id: &str, code: &str, name: &str, kind: &str) -> LedgerAccount {
		LedgerAccount {
			id: Some(id.into()),
			entity_id: "e".into(),
			code: code.into(),
			name: name.into(),
			account_type: kind.into(),
			system_role: None,
			currency_code: Some("GBP".into()),
			archived_at: None,
		}
	}

	#[test]
	fn the_chart_keeps_accounts_at_nothing_out_of_the_way_until_asked() {
		use leptoskit_testing::Finder;
		use leptoskit_testing::Queries;
		use leptoskit_testing::WidgetTester;
		let accounts = vec![
			ledger("0", "1000", "Bank", "asset"),
			ledger("1", "1100", "Petty cash", "asset"),
			ledger("2", "2200", "VAT", "liability"),
			ledger("3", "3000", "Capital", "equity"),
		];
		// Rows "0" and "3" carry the money; "1" nets to nothing and "2" has
		// no row at all.
		let mut books = report(&[(50_000, 0), (1_000, 1_000)], (51_000, 1_000));
		books.rows.push(TrialBalanceRow {
			ledger_account_id: "3".into(),
			account_code: "3000".into(),
			account_name: "Capital".into(),
			account_type: "equity".into(),
			system_role: None,
			debit_minor: 0,
			credit_minor: 50_000,
			net_minor: -50_000,
		});
		assert!(!unused(&books, &accounts[0]));
		assert!(unused(&books, &accounts[1]));
		assert!(unused(&books, &accounts[2]));
		let shown = RwSignal::new(false);
		let mut tester = WidgetTester::new(
			move || {
				let route = Books::new("e");
				let open = Open {
					navigation: Navigation::new(crate::routes::Route::Books(route.clone())),
					route,
					account: None,
					unused: shown,
				};
				chart_table(&accounts, &books, &open)
			},
			1200.0,
			1600.0,
		)
		.unwrap();
		tester.get_by_text("Bank").unwrap();
		tester.get_by_text("Capital").unwrap();
		assert!(tester.query_by_text("Petty cash").unwrap().is_none());
		assert!(tester.query_by_text("VAT").unwrap().is_none());
		// The Liabilities band stays, its zero as quiet as a zero row.
		tester.get_by_text("Liabilities").unwrap();
		tester.tap(&Finder::text("Show 2 accounts at nothing")).unwrap();
		tester.get_by_text("Petty cash").unwrap();
		tester.get_by_text("VAT").unwrap();
		tester.get_by_text("Hide accounts at nothing").unwrap();
	}

	fn bank(ledger: Option<&str>, balance: i64, currency: &str, closed: bool) -> Account {
		Account {
			id: Some(format!("bank-{balance}")),
			entity_id: "e".into(),
			name: "Bank".into(),
			kind: "checking".into(),
			currency_code: currency.into(),
			balance_source: "transactions".into(),
			balance_minor: balance,
			on_budget: true,
			closed_at: closed.then(|| "2026-11-01T00:00:00.000Z".into()),
			ledger_account_id: ledger.map(str::to_owned),
		}
	}

	#[test]
	fn unbooked_is_what_the_bank_holds_beyond_the_books() {
		// Row "0" is the bank's ledger account: 1,189,500 debit, 0 credit.
		let books = report(&[(1_189_500, 0), (0, 1_189_500)], (1_189_500, 1_189_500));
		assert_eq!(
			unbooked(&[bank(Some("0"), 1_273_000, "GBP", false)], &books),
			83_500
		);
		assert_eq!(
			unbooked(&[bank(Some("0"), 1_189_500, "GBP", false)], &books),
			0,
			"nothing to book once the books match the bank"
		);
		assert_eq!(
			unbooked(&[bank(Some("7"), 2_000, "GBP", false)], &books),
			2_000,
			"a linked account with nothing booked is all unbooked"
		);
		assert_eq!(
			unbooked(
				&[
					bank(None, 9_000, "GBP", false),
					bank(Some("0"), 5_000, "EUR", false),
					bank(Some("0"), 5_000, "GBP", true),
				],
				&books,
			),
			0,
			"unlinked, foreign and closed accounts are left out"
		);
	}
}
