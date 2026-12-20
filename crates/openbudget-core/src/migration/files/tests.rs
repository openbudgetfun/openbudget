use serde_json::json;

use super::super::xero;
use super::*;
fn one<T>(s: &[T]) -> &T {
	assert_eq!(s.len(), 1);
	&s[0]
}
fn codes(b: &Bundle) -> Vec<&str> {
	b.notes
		.iter()
		.map(|n| n["code"].as_str().unwrap())
		.collect()
}
fn table(s: &str) -> Table {
	Table::parse("test.csv".into(), s).unwrap()
}
fn csv(source: &str, s: &str) -> Bundle {
	read_files(source, vec![("t.csv".into(), s.into())], "USD", false).unwrap()
}
fn values(b: &Bundle) -> Vec<i64> {
	b.transactions.iter().map(|t| t.amount).collect()
}
fn bank<'a>(b: &'a Bundle, name: &str) -> &'a Bank {
	b.accounts.iter().find(|a| a.name == name).unwrap()
}
fn row(b: &Bundle, n: i64) -> &Entry {
	b.transactions.iter().find(|t| t.amount == n).unwrap()
}
#[test]
fn symbols_grouping_and_signs() {
	for (s, n) in [
		("$84.23", 8423),
		("-$1,234.56", -123456),
		("-€197,44", -19744),
		("kr 30,00", 3000),
		("C$210.45", 21045),
		("(58.12)", -5812),
		("12.00-", -1200),
		("1.234,56", 123456),
		("1 234,56", 123456),
		("£0.00", 0),
		("2500", 250000),
	] {
		assert_eq!(amount(s, 2, false).unwrap(), n)
	}
	assert_eq!(amount("1,234", 0, false).unwrap(), 1234);
}
#[test]
fn specified_decimal_mark() {
	assert_eq!(amount("1,5", 2, true).unwrap(), 150);
	assert_eq!(amount("1.234", 2, true).unwrap(), 123400);
	assert_eq!(amount("1,234", 2, false).unwrap(), 123400);
}
#[test]
fn refuses_rounding_and_nonsense() {
	for x in ["1.005", "", "abc", "1.2.3,4", "--5", "1a2"] {
		assert!(amount(x, 2, false).is_err(), "{x}")
	}
	assert_eq!(amount("1.500", 2, false).unwrap(), 150);
}
#[test]
fn iso_slashes_dots_names() {
	for (s, d) in [
		("2026-08-01", false),
		("2026-08-01T10:15:00Z", false),
		("8/1/2026", false),
		("01.08.2026", true),
		("8/1/26", false),
	] {
		assert_eq!(date(s, d).unwrap().to_string(), "2026-08-01")
	}
	assert_eq!(date("22/06/2019", true).unwrap().to_string(), "2019-06-22");
	for s in ["25 Dec 2026", "Dec 25, 2026"] {
		assert_eq!(date(s, false).unwrap().to_string(), "2026-12-25")
	}
	for s in ["2026-02-30", "soon"] {
		assert!(date(s, false).is_err())
	}
}
#[test]
fn one_order_for_column() {
	assert!(table("date\n01/02/2026\n13/02/2026").order("date", false));
	assert!(!table("date\n01/02/2026\n02/13/2026").order("date", true));
	assert!(table("date\n01/02/2026").order("date", true));
}
#[test]
fn budget_months() {
	for s in ["Jun 2019", "June 2019", "2019-06", "06/2019"] {
		assert_eq!(month(s).unwrap(), 201906)
	}
	assert!(month("nope").is_err())
}
#[test]
fn bom_quotes_and_columns() {
	let t = table(
		"\u{feff}\"*Name\",\"Memo\"\r\n\"Ann\",\"line one\nline two\"\r\n,\r\n\"Bo\",\"say \"\"hi\"\"\"",
	);
	assert_eq!(t.headers, ["*Name", "Memo"]);
	assert_eq!(t.index("name"), Some(0));
	assert_eq!(t.rows.len(), 2);
	assert_eq!(t.rows[0].1[1], "line one\nline two");
	assert_eq!(t.rows[1].0, 5);
	assert_eq!(t.rows[1].1[1], "say \"hi\"");
}
#[test]
fn delimiter_from_header() {
	assert_eq!(one(&table("a\tb\n1,5\t2").rows).1, ["1,5", "2"]);
	assert_eq!(table("a;b\n1,5;2").delimiter, ';')
}
#[test]
fn no_table_without_header() {
	assert!(Table::parse("".into(), "  \n").is_err())
}
const REGISTER: &str = include_str!("../fixtures/register.csv");
#[test]
fn register_and_plan() {
	let b = read_files(
		"ynabExport",
		vec![
			(
				"YNAB Export - Home as of 2026-12-20 Register.csv".into(),
				REGISTER.into(),
			),
			(
				"YNAB Export - Home as of 2026-12-20 Plan.csv".into(),
				include_str!("../fixtures/plan.csv").into(),
			),
		],
		"USD",
		false,
	)
	.unwrap();
	for name in ["Checking", "Visa", "House"] {
		bank(&b, name);
	}
	assert_eq!(bank(&b, "Visa").kind, "creditCard");
	assert_eq!(
		b.envelopes
			.iter()
			.map(|x| x.name.as_str())
			.collect::<Vec<_>>(),
		["Groceries", "Music"]
	);
	assert_eq!(one(&b.allocations).amount, 30000);
	assert_eq!(one(&b.allocations).month, 202612);
	assert!(one(&row(&b, 250000).lines).envelope.is_none());
	assert_eq!(row(&b, 250000).status, "reconciled");
	assert_eq!(-one(&b.transfers).amount, 10000);
	let split = row(&b, -5000);
	assert_eq!(split.lines.len(), 2);
	assert!(
		split
			.lines
			.iter()
			.any(|l| l.memo.as_deref() == Some("Spotify"))
	);
	assert!(one(&row(&b, -500).lines).envelope.is_none());
	assert!(codes(&b).contains(&"unpairedTransfer"));
}
#[test]
fn tab_separated_decimal_commas() {
	let b = read_files(
		"ynabExport",
		vec![(
			"register.tsv".into(),
			include_str!("../fixtures/tsv.csv").into(),
		)],
		"EUR",
		false,
	)
	.unwrap();
	assert_eq!(one(&b.transactions).amount, -123450);
	assert_eq!(one(&b.transactions).date.to_string(), "2026-06-22");
}
#[test]
fn detects_ynab() {
	assert_eq!(table(REGISTER).detect(), "ynabExport");
	assert_eq!(csv("otherCsv", REGISTER).scope, "ynab")
}
#[test]
fn monarch_income_and_payments() {
	let s = include_str!("../fixtures/monarch.csv");
	let b = csv("monarch", s);
	assert_eq!(table(s).detect(), "monarch");
	let g = row(&b, -8423);
	assert_eq!(g.payee.as_deref(), Some("Whole Foods"));
	assert!(one(&g.lines).envelope.is_some());
	assert!(one(&row(&b, 250000).lines).envelope.is_none());
	assert_eq!(-one(&b.transfers).amount, 30000);
	assert_eq!(bank(&b, "Sapphire Card").kind, "creditCard");
	assert_eq!(one(&b.groups).name, "From Monarch");
}
#[test]
fn copilot_sign_and_transfer_by_type() {
	let b = csv("otherCsv", include_str!("../fixtures/copilot.csv"));
	assert_eq!(b.scope, "copilot");
	for (n, name) in [(-4510, "Trader Joes"), (500, "Refund"), (300000, "Payroll")] {
		assert_eq!(row(&b, n).payee.as_deref(), Some(name))
	}
	assert_eq!(row(&b, 500).status, "uncleared");
	assert!(b.groups.iter().any(|g| g.name == "Food"));
	assert!(one(&row(&b, 300000).lines).envelope.is_none());
	assert_eq!(one(&b.transfers).account, "account:checking");
	assert_eq!(one(&b.transfers).to.as_deref(), Some("account:amex gold"))
}
#[test]
fn mint_transaction_type() {
	let b = csv("mint", include_str!("../fixtures/mint.csv"));
	assert_eq!(values(&b), [-450, 150000]);
	assert!(one(&b.transactions[1].lines).envelope.is_none())
}
#[test]
fn rocket_money_account_type() {
	let b = csv("rocketMoney", include_str!("../fixtures/rocket.csv"));
	assert_eq!(values(&b), [-2599, 123]);
	assert_eq!(b.transactions[0].payee.as_deref(), Some("Amazon"));
	assert_eq!(bank(&b, "Freedom").kind, "creditCard");
	assert!(!codes(&b).contains(&"accountKindGuessed"))
}
#[test]
fn lunch_money_per_row_currency() {
	let b = csv("lunchMoney", include_str!("../fixtures/lunch.csv"));
	assert_eq!(values(&b), [-1200, -1250]);
	assert_eq!(bank(&b, "Travel Card").currency, "JPY")
}
#[test]
fn goodbudget_details_without_fills() {
	let b = csv("goodbudget", include_str!("../fixtures/good.csv"));
	assert_eq!(b.transactions.len(), 2);
	assert_eq!(b.transactions[0].payee.as_deref(), Some("Costco"));
	assert_eq!(
		b.transactions[0]
			.lines
			.iter()
			.map(|l| l.amount)
			.collect::<Vec<_>>(),
		[-10000, -2000]
	);
	assert_eq!(b.transactions[1].payee.as_deref(), Some("Salary"));
	assert!(one(&b.transactions[1].lines).envelope.is_none());
	assert!(codes(&b).contains(&"envelopeFills"))
}
#[test]
fn money_in_and_out() {
	let b = read_files(
		"otherCsv",
		vec![(
			"emma.csv".into(),
			include_str!("../fixtures/other.csv").into(),
		)],
		"GBP",
		true,
	)
	.unwrap();
	assert_eq!(values(&b), [-1234, 100000]);
	assert_eq!(b.transactions[0].date.to_string(), "2026-12-01");
	assert!(one(&b.transactions[1].lines).envelope.is_none())
}
#[test]
fn positive_spending() {
	let b = csv("otherCsv", include_str!("../fixtures/positive.csv"));
	assert_eq!(values(&b), [-320, -200]);
	assert!(codes(&b).contains(&"signsUnknown"));
	assert_eq!(one(&b.accounts).name, "Imported from another app")
}
#[test]
fn identical_rows_have_stable_ids() {
	let ids = || {
		csv("monarch", include_str!("../fixtures/same.csv"))
			.transactions
			.into_iter()
			.map(|r| r.id)
			.collect::<Vec<_>>()
	};
	let a = ids();
	assert_eq!(a.iter().collect::<HashSet<_>>().len(), 2);
	assert_eq!(ids(), a)
}
#[test]
fn missing_amount_column() {
	assert!(
		read_files(
			"monarch",
			vec![("a.csv".into(), "Date,Merchant\n2026-12-01,Bus\n".into())],
			"USD",
			false
		)
		.unwrap_err()
		.contains("It has: Date, Merchant")
	)
}
#[test]
fn xero_contacts_sales_credits_and_bills() {
	let b = xero::read(
		vec![
			table(include_str!("../fixtures/contacts.csv")),
			table(include_str!("../fixtures/invoices.csv")),
			Table::parse("Bills.csv".into(), include_str!("../fixtures/bills.csv")).unwrap(),
		],
		"GBP",
		true,
	)
	.unwrap();
	let a = &b.contacts[0];
	assert_eq!(a["name"], "Acme Ltd");
	assert_eq!(a["email"], "accounts@acme.example");
	assert_eq!(a["addressLines"], json!(["1 High Street"]));
	assert_eq!(a["postalCode"], "EC1A 1AA");
	assert_eq!(a["taxNumber"], "GB123456789");
	assert_eq!(a["isCustomer"], true);
	assert_eq!(b.contacts[1]["name"], "Paper Co");
	assert_eq!(b.contacts[1]["isSupplier"], true);
	let find = |n: &str| b.invoices.iter().find(|i| i["number"] == n).unwrap();
	let i = find("INV-0041");
	assert_eq!(i["kind"], "sales");
	assert_eq!(i["status"], "paid");
	assert_eq!(i["taxInclusive"], false);
	assert_eq!(i["subtotalMinor"], 10000);
	assert_eq!(i["taxMinor"], 2000);
	assert_eq!(i["totalMinor"], 12000);
	assert_eq!(i["issueDate"], "2026-11-01");
	assert_eq!(i["reference"], "PO-9");
	let line = one(i["lines"].as_array().unwrap());
	assert_eq!(line["quantity"], "2");
	assert_eq!(line["unitAmount"], "50.00");
	let i = find("INV-0042");
	assert_eq!(i["taxInclusive"], true);
	assert_eq!(i["subtotalMinor"], 5000);
	assert_eq!(i["dueMinor"], 6000);
	let c = find("CN-0001");
	assert_eq!(c["kind"], "salesCredit");
	assert_eq!(one(c["lines"].as_array().unwrap())["lineAmountMinor"], 1000);
	let bill = find("B-77");
	assert_eq!(bill["kind"], "bill");
	let line = one(bill["lines"].as_array().unwrap());
	assert_eq!(line["lineAmountMinor"], 400);
	assert_eq!(line["unitAmount"], "1.333");
	assert!(codes(&b).contains(&"invoiceTaxAssumed"));
}
#[test]
fn detects_xero() {
	assert_eq!(
		table(include_str!("../fixtures/contacts.csv")).detect(),
		"xero"
	)
}

#[test]
fn rejects_ambiguous_amounts_and_inconsistent_payments() {
	assert!(Table::parse("t".into(), "Date,Amount,AMOUNT\n2026-01-10,1,3").is_err());
	for s in ["bad12", "12foo", "1e8", "1,00,00.01"] {
		assert!(amount(s, 2, false).is_err());
	}
	let invoices = include_str!("../fixtures/invoices.csv")
		.replace("120.00,0.00,,Design", "120.00,5.00,,Design");
	let result = read_files("xero", vec![("invoice.csv".into(), invoices)], "GBP", true);
	assert!(result.unwrap_err().contains("payments"));
}
