use std::collections::HashMap;
use std::collections::HashSet;

use chrono::Datelike;
use chrono::NaiveDate;
use sha2::Digest;
use sha2::Sha256;

use super::bundle::*;

pub(super) fn amount(raw: &str, d: u8, comma: bool) -> Result<i64, String> {
	let bad = "Invalid or inexact amount";
	let t = raw.trim();
	let par = t.starts_with('(') && t.ends_with(')');
	let t = if par { &t[1..t.len() - 1] } else { t };
	let t = t.replace('−', "-");
	let neg = par || t.contains('-');
	let digits = t.trim_matches(|c: char| {
		c.is_whitespace()
			|| matches!(
				c,
				'$' | '£' | '¥' | '¢' | '\u{20a0}'..='\u{20cf}' | '+' | '-'
			)
			|| c.is_ascii_alphabetic()
	});
	if t.matches(['+', '-']).count() + usize::from(par) > 1
		|| !digits.contains(|c: char| c.is_ascii_digit())
	{
		return Err(bad.into());
	}
	let symbol = t
		.chars()
		.filter(char::is_ascii_alphabetic)
		.collect::<String>()
		.to_ascii_uppercase();
	if !symbol.is_empty()
		&& !matches!(
			symbol.as_str(),
			"KR" | "C" | "A" | "R" | "US" | "CA" | "AU" | "HK" | "NZ"
		)
		&& openbudget_money::currency_for_code(&symbol).is_none()
	{
		return Err(bad.into());
	}
	let n = digits.replace([' ', '\u{a0}', '\u{202f}', '\''], "");
	let sep = match (n.rfind('.'), n.rfind(',')) {
		_ if comma => ',',
		(Some(a), Some(b)) if a > b => '.',
		(Some(_), Some(_)) => ',',
		(None, Some(i)) if n.len() - i != 4 && n.matches(',').count() == 1 => ',',
		(Some(_), None) if n.matches('.').count() > 1 => ',',
		_ => '.',
	};
	let (w, f) = n.split_once(sep).unwrap_or((&n, ""));
	let mut groups = w.split(if sep == '.' { ',' } else { '.' });
	let first = groups.next().unwrap_or("");
	if groups.clone().next().is_some()
		&& (!(1..=3).contains(&first.len()) || groups.any(|g| g.len() != 3))
	{
		return Err(bad.into());
	}
	let w = w.replace([',', '.'], "");
	if !w.bytes().chain(f.bytes()).all(|c| c.is_ascii_digit())
		|| f.bytes().skip(d as usize).any(|c| c != b'0')
	{
		return Err(bad.into());
	}
	let mut num = w;
	num.extend(f.chars().chain(std::iter::repeat('0')).take(d as usize));
	let n = num.parse::<i64>().map_err(|_| bad)?;
	if n > 9007199254740991 {
		return Err(bad.into());
	}
	Ok(if neg { -n } else { n })
}
pub(super) fn date(raw: &str, day: bool) -> Result<NaiveDate, String> {
	let t = raw
		.split('T')
		.next()
		.unwrap_or("")
		.replace('.', "/")
		.replace(',', "");
	let t = if t.contains(':') {
		t.split_whitespace().next().unwrap_or("")
	} else {
		&t
	};
	let mut fmts = vec![
		"%Y-%m-%d", "%Y/%m/%d", "%d %b %Y", "%d %B %Y", "%B %d %Y", "%b %d %Y", "%d-%b-%Y",
	];
	if day {
		fmts.extend(["%d/%m/%Y", "%d-%m-%Y"])
	} else {
		fmts.extend(["%m/%d/%Y", "%m-%d-%Y"])
	}
	for fmt in fmts {
		if fmt.starts_with("%Y") && !matches!(t.as_bytes().get(4), Some(b'-' | b'/')) {
			continue;
		}
		if let Ok(x) = NaiveDate::parse_from_str(t, fmt) {
			let x = if x.year() < 100 {
				x.with_year(2000 + x.year()).ok_or("Invalid date")?
			} else {
				x
			};
			if x.year() >= 1900 {
				return Ok(x);
			}
		}
	}
	Err("Invalid date".into())
}
pub(super) fn month(t: &str) -> Result<i32, String> {
	let d = date(&format!("1 {t}"), false)
		.or_else(|_| date(&format!("{t}-01"), false))
		.or_else(|_| date(&format!("1/{t}"), true))
		.or_else(|_| date(t, false))?;
	Ok(d.year() * 100 + d.month() as i32)
}
pub(super) struct Table {
	pub name: String,
	pub headers: Vec<String>,
	columns: HashMap<String, usize>,
	pub rows: Vec<(usize, Vec<String>)>,
	pub delimiter: char,
}
impl Table {
	pub fn parse(name: String, body: &str) -> Result<Self, String> {
		let body = body
			.trim_start_matches('\u{feff}')
			.replace("\r\n", "\n")
			.replace('\r', "\n");
		let header = body
			.lines()
			.find(|l| !l.trim().is_empty())
			.ok_or("Empty file")?;
		let delimiter = [';', ',', '\t']
			.into_iter()
			.max_by_key(|c| {
				header
					.split('"')
					.step_by(2)
					.map(|s| s.matches(*c).count())
					.sum::<usize>()
			})
			.unwrap_or(',');
		let mut rows = vec![];
		let mut cells = 0;
		let (mut line, mut start, mut quote, mut field, mut row) =
			(1, 1, false, String::new(), vec![]);
		let mut chars = body.chars().chain(['\n']).peekable();
		while let Some(c) = chars.next() {
			if c == '\n' {
				line += 1
			}
			if quote {
				if c != '"' {
					field.push(c)
				} else if chars.peek() == Some(&'"') {
					chars.next();
					field.push('"')
				} else {
					quote = false
				}
			} else if c == '"' && field.trim().is_empty() {
				field.clear();
				quote = true
			} else if c == delimiter || c == '\n' {
				row.push(field.trim().to_owned());
				field.clear();
				cells += 1;
				if row.len() > 512 || rows.len() > 250000 || cells > 3_000_000 {
					return Err("Too many rows or columns".into());
				}
				if c == '\n' {
					if row.iter().any(|s| !s.is_empty()) {
						rows.push((start, std::mem::take(&mut row)))
					}
					row.clear();
					start = line;
				}
			} else {
				field.push(c)
			}
		}
		if quote || rows.is_empty() {
			return Err("Incomplete CSV".into());
		}
		let headers = rows.remove(0).1;
		if headers.iter().map(String::len).sum::<usize>() > 16384 {
			return Err("CSV header is too long".into());
		}
		let mut columns = HashMap::new();
		for (i, h) in headers.iter().enumerate() {
			let key = h.trim_start_matches('*').trim().to_ascii_lowercase();
			if !key.is_empty() && columns.insert(key, i).is_some() {
				return Err("Duplicate CSV column name".into());
			}
		}
		Ok(Self {
			columns,
			name,
			headers,
			rows,
			delimiter,
		})
	}

	fn index(&self, keys: &str) -> Option<usize> {
		keys.split('|').find_map(|k| self.columns.get(k).copied())
	}

	pub fn has(&self, keys: &str) -> bool {
		self.index(keys).is_some()
	}

	pub fn cell<'r>(&self, r: &'r [String], keys: &str) -> &'r str {
		self.index(keys)
			.and_then(|i| r.get(i))
			.map(String::as_str)
			.unwrap_or("")
	}

	pub fn bad(&self) -> String {
		format!("Unrecognised columns. It has: {}.", self.headers.join(", "))
	}

	pub fn order(&self, key: &str, fallback: bool) -> bool {
		let (mut d, mut m) = (false, false);
		for (_, row) in &self.rows {
			let mut parts = self
				.cell(row, key)
				.split(['.', '/', '-'])
				.map(|x| x.parse::<u32>().unwrap_or(0));
			let a = parts.next().unwrap_or(0);
			let b = parts.next().unwrap_or(0);
			if a <= 31 {
				d |= a > 12;
				m |= b > 12;
			}
		}
		if d == m { fallback } else { d }
	}

	fn detect(&self) -> &'static str {
		for (name, keys) in [
			(
				"ynabExport",
				"account,date,payee,category group,category,memo,outflow,inflow",
			),
			(
				"ynabExport",
				"month,category group,category,assigned|budgeted",
			),
			(
				"xero",
				"contactname|contact name|name,emailaddress|poaddressline1|taxnumber|invoicenumber",
			),
			("monarch", "date,merchant,account,amount,original statement"),
			("copilot", "date,name,amount,parent category,account"),
			(
				"mint",
				"date,description,amount,transaction type,account name",
			),
			("rocketMoney", "date,account name,name,custom name,amount"),
			(
				"lunchMoney",
				"date,category group,payee,amount,currency,account name",
			),
			("goodbudget", "date,envelope,account,name,amount"),
		] {
			if keys.split(',').all(|k| self.has(k)) {
				return name;
			}
		}
		"otherCsv"
	}
}
fn kind(raw: &str) -> &'static str {
	let name = raw.to_lowercase();
	for (kind, keys) in [
		("mortgage", "mortgage"),
		("loan", "loan|finance agreement|student"),
		(
			"creditCard",
			"credit|card|visa|mastercard|amex|american express|discover",
		),
		("savings", "saving|isa|high yield|hysa|emergency fund"),
		("cash", "cash|wallet|petty"),
		(
			"investment",
			"invest|brokerage|401k|401(k)|ira|pension|sipp|stocks",
		),
	] {
		if keys.split('|').any(|k| name.contains(k)) {
			return kind;
		}
	}
	"checking"
}
#[derive(Default)]
struct Catalog {
	groups: HashSet<String>,
	envelopes: HashSet<String>,
	banks: HashMap<String, usize>,
}
impl Catalog {
	fn label(&mut self, b: &mut Bundle, group: &str, name: &str) -> Option<String> {
		if name.is_empty() {
			return None;
		}
		let hidden = group == "Hidden Categories";
		let group = if hidden { "Hidden" } else { group };
		let g = format!("group:{}", fold(group));
		if self.groups.insert(g.clone()) {
			b.groups.push(Label {
				id: g.clone(),
				name: group.into(),
				group: String::new(),
				note: None,
				hidden: false,
			})
		}
		let id = format!("envelope:{}/{}", fold(group), fold(name));
		if self.envelopes.insert(id.clone()) {
			b.envelopes.push(Label {
				id: id.clone(),
				group: g,
				name: name.into(),
				hidden,
				note: None,
			})
		}
		Some(id)
	}
}
const DATE: &str =
	"date|transaction date|posted date|posting date|booking date|value date|created|timestamp";
const AMOUNT: &str = "amount|value|transaction amount|amount (gbp)|amount (usd)|amount (eur)";
const OUT: &str = "outflow|debit|money out|paid out|withdrawal|withdrawals|spent";
const IN: &str = "inflow|credit|money in|paid in|deposit|deposits|received";
pub fn read_files(
	source: &str,
	files: Vec<(String, String)>,
	currency: &str,
	day: bool,
) -> Result<Bundle, String> {
	let tables = files
		.into_iter()
		.filter(|(_, s)| !s.trim().is_empty())
		.map(|(n, s)| Table::parse(n, &s))
		.collect::<Result<Vec<_>, _>>()?;
	let first = tables
		.first()
		.ok_or("These files are empty. Export them again and add them here.")?;
	let source = if source == "otherCsv" || first.detect() == "ynabExport" {
		first.detect()
	} else {
		source
	};
	let places = decimals(currency)?;
	if source == "xero" {
		return super::xero::read(tables, currency, day);
	}
	let ynab = source == "ynabExport";
	let app = match source {
		"ynabExport" => "YNAB",
		"monarch" => "Monarch",
		"copilot" => "Copilot",
		"goodbudget" => "Goodbudget",
		"mint" => "Mint",
		"lunchMoney" => "Lunch Money",
		"rocketMoney" => "Rocket Money",
		"otherCsv" => "another app",
		_ => return Err("Choose an import source".into()),
	};
	let mut b = Bundle {
		scope: if ynab { "ynab" } else { source }.into(),
		currency: currency.into(),
		title: first.name.clone(),
		..Default::default()
	};
	let mut catalog = Catalog::default();
	let mut counts = HashMap::new();
	let mut transfers = vec![];
	let mut categorized = HashSet::new();
	let mut guessed = false;
	for t in tables {
		let comma = t.delimiter == ';' || ynab && t.delimiter == '\t';
		if ynab && t.detect() != "ynabExport" {
			return Err(t.bad());
		}
		if ynab && t.has("month") {
			for (line, r) in &t.rows {
				let group = t.cell(r, "category group");
				let name = t.cell(r, "category");
				if matches!(
					group,
					"Credit Card Payments" | "Internal Master Category" | "Inflow"
				) || matches!(name, "Ready to Assign" | "To be Budgeted")
				{
					continue;
				}
				if let Some(envelope) = catalog.label(&mut b, group, name) {
					let amount = amount(t.cell(r, "assigned|budgeted"), places, comma)
						.map_err(|e| format!("Row {line}: {e}"))?;
					if amount != 0 {
						b.allocations.push(Allocation {
							envelope,
							amount,
							month: month(t.cell(r, "month"))?,
						})
					}
				}
			}
			continue;
		}
		if !t.has(DATE)
			|| (!t.has(AMOUNT) && !t.has(OUT) && !t.has(IN))
			|| source == "mint" && !t.has("transaction type")
		{
			return Err(t.bad());
		}
		let day = t.order(DATE, day);
		let flip = source == "otherCsv"
			&& t.has(AMOUNT)
			&& !t.has("type|transaction type")
			&& !t.rows.is_empty()
			&& t.rows
				.iter()
				.all(|(_, r)| amount(t.cell(r, AMOUNT), places, comma).is_ok_and(|n| n >= 0));
		if flip {
			b.note(
				"signsUnknown",
				"Every amount was positive, so all were read as spending.",
			)
		}
		let mut split: Option<(Entry, usize)> = None;
		for (line, r) in &t.rows {
			let cell = |key: &str| t.cell(r, key);
			let code = opt(cell("currency"))
				.unwrap_or_else(|| currency.into())
				.to_uppercase();
			let d = decimals(&code)?;
			let money = |s: &str| amount(s, d, comma).map_err(|e| format!("Row {line}: {e}"));
			let date = date(cell(DATE), day).map_err(|e| format!("Row {line}: {e}"))?;
			let mut n = if t.has(AMOUNT) {
				money(cell(AMOUNT))?
			} else {
				let (out, inc) = (cell(OUT), cell(IN));
				if out.is_empty() && inc.is_empty() {
					return Err(format!("Row {line}: missing amount"));
				}
				let flow = |s: &str| {
					if s.is_empty() {
						Ok(0)
					} else {
						money(s).map(i64::abs)
					}
				};
				flow(inc)? - flow(out)?
			};
			if n == 0 {
				b.note("zeroAmount", "Zero transactions were left out.");
				continue;
			}
			let direction = fold(cell("transaction type|type"));
			if flip || matches!(source, "rocketMoney" | "copilot" | "lunchMoney") {
				n = -n
			}
			match direction.as_str() {
				"debit" => n = -n.abs(),
				"credit" => n = n.abs(),
				_ => {}
			}
			let raw = cell("account|account name");
			if source == "goodbudget" && raw.is_empty() {
				b.note("envelopeFills", "Envelope fills and moves were left out.");
				continue;
			}
			let name = opt(raw).unwrap_or_else(|| format!("Imported from {app}"));
			let account = format!("account:{}", fold(&name));
			let index = *catalog.banks.entry(account.clone()).or_insert_with(|| {
				let typ = cell("account type");
				guessed |= typ.is_empty();
				let k = kind(if typ.is_empty() { &name } else { typ });
				b.accounts.push(Bank {
					id: account.clone(),
					name: name.clone(),
					kind: k.into(),
					currency: code.clone(),
					on_budget: budgetable(k),
					closed: false,
					note: None,
					balance: None,
				});
				b.accounts.len() - 1
			});
			let bank = &b.accounts[index];
			if bank.currency != code {
				return Err("An account has more than one currency".into());
			}
			let on = bank.on_budget;
			let payee = opt(cell("custom name")).or_else(|| {
				opt(cell(
					"payee|merchant|merchant name|counterparty|name|description",
				))
			});
			let memo = opt(cell("notes|note|memo|reference"));
			let cat = cell("category|envelope|category name|sub category|subcategory");
			if !cat.is_empty() {
				categorized.insert(account.clone());
			}
			let group = cell("category group|parent category|master category|group");
			let counter = payee
				.as_deref()
				.and_then(|s| s.split_once(':'))
				.filter(|(k, _)| ynab && k.trim() == "Transfer")
				.map(|(_, v)| format!("account:{}", fold(v)));
			let transfer = counter.is_some()
				|| !ynab
					&& (matches!(direction.as_str(), "internal transfer" | "transfer")
						|| matches!(fold(group).as_str(), "transfer" | "transfers")
						|| matches!(
							fold(cat).as_str(),
							"transfer"
								| "transfers"
								| "internal transfer"
								| "internal transfers"
								| "credit card payment"
								| "credit card payments"
								| "transfer for cash spending"
								| "payment, transfer"
								| "balance adjustments"
						));
			let income = matches!(group, "Inflow")
				|| cat.starts_with("Inflow:")
				|| matches!(cat, "Ready to Assign" | "To be Budgeted")
				|| !ynab
					&& (direction == "income"
						|| fold(group) == "income"
						|| matches!(
							fold(cat).as_str(),
							"[available]"
								| "[unallocated]"
								| "income"
								| "paycheck"
								| "paychecks"
								| "salary"
								| "wages"
								| "interest"
								| "interest income"
								| "business income"
								| "other income"
								| "bonus"
								| "dividends"
								| "rental income"
						));
			let group = opt(group).unwrap_or_else(|| {
				if ynab {
					"Imported".into()
				} else {
					format!("From {app}")
				}
			});
			let status = match fold(cell("cleared|status")).as_str() {
				"reconciled" => "reconciled",
				"pending" | "uncleared" => "uncleared",
				"cleared" => "cleared",
				_ if ynab => "uncleared",
				_ => "cleared",
			};
			let mut row = Entry {
				id: cell("transaction number|transaction id|id").into(),
				account,
				date,
				amount: n,
				payee: if counter.is_some() { None } else { payee },
				memo,
				status: status.into(),
				lines: vec![],
				to: counter,
				to_status: None,
			};
			let details = cell("details");
			if source == "goodbudget" && details.contains('|') {
				for part in details.split("||") {
					let mut fields = part.split('|');
					let label = fields.next().unwrap_or("");
					let amount = money(fields.next().unwrap_or(""))?;
					let envelope = if on && !matches!(label, "[Available]" | "[Unallocated]") {
						catalog.label(&mut b, &group, label)
					} else {
						None
					};
					row.lines.push(Part {
						amount,
						envelope,
						memo: None,
					})
				}
				if row.lines.iter().map(|p| p.amount as i128).sum::<i128>() != n as i128 {
					return Err("Split amounts do not add up".into());
				}
			} else {
				let envelope = if on && !income && !transfer {
					catalog.label(&mut b, &group, cat)
				} else {
					None
				};
				row.lines.push(Part {
					amount: n,
					envelope,
					memo: None,
				});
			}
			if ynab
				&& let Some((marker, rest)) = row
					.memo
					.as_deref()
					.and_then(|x| x.strip_prefix("Split ("))
					.and_then(|x| x.split_once(')'))
			{
				let count = marker
					.split_once('/')
					.and_then(|(_, n)| n.parse::<usize>().ok())
					.ok_or("Invalid split")?;
				row.lines[0].memo = opt(rest);
				row.memo = None;
				if let Some((head, size)) = &mut split {
					if head.account != row.account
						|| head.payee != row.payee
						|| head.date != date
						|| count != *size
					{
						return Err("Incomplete split".into());
					}
					head.amount = head.amount.checked_add(n).ok_or("Split overflow")?;
					head.lines.extend(row.lines);
				} else {
					split = Some((row, count))
				}
				if split.as_ref().is_some_and(|(h, c)| h.lines.len() != *c) {
					continue;
				}
				row = split.take().ok_or("Incomplete split")?.0;
			} else if split.is_some() {
				return Err("Incomplete split".into());
			}
			if row.id.is_empty() {
				let key = format!(
					"{}|{}-{}-{}|{}|{}|{}",
					name,
					date.year(),
					date.month(),
					date.day(),
					row.amount,
					row.payee.as_deref().unwrap_or(""),
					row.memo.as_deref().unwrap_or("")
				);
				let hash = format!("{:x}", Sha256::digest(key));
				let count = counts.entry(hash.clone()).or_insert(0);
				*count += 1;
				row.id = format!("row:{}:{count}", &hash[..24]);
			}
			if transfer {
				transfers.push(row)
			} else {
				b.transactions.push(row)
			}
		}
		if split.is_some() {
			return Err("Incomplete split".into());
		}
	}
	if guessed {
		b.note(
			"accountKindGuessed",
			"Account types were inferred from their names.",
		)
	}
	if ynab {
		for a in &mut b.accounts {
			if !categorized.contains(&a.id) && !matches!(a.kind.as_str(), "checking" | "savings") {
				a.on_budget = false
			}
		}
	}
	let mut paired = HashSet::new();
	let mut pairs = HashMap::new();
	let mut incoming = HashMap::new();
	for (i, x) in transfers.iter().enumerate().filter(|(_, x)| x.amount > 0) {
		incoming
			.entry((x.amount, x.date))
			.or_insert_with(Vec::new)
			.push(i)
	}
	for gap in 0..=3 {
		for (i, x) in transfers.iter().enumerate().filter(|(_, x)| x.amount < 0) {
			if paired.contains(&i) {
				continue;
			}
			let Some(j) = [gap, -gap]
				.into_iter()
				.filter_map(|days| x.date.checked_add_signed(chrono::Duration::days(days)))
				.flat_map(|date| incoming.get(&(-x.amount, date)).into_iter().flatten())
				.copied()
				.find(|j| {
					let y = &transfers[*j];
					!paired.contains(j)
						&& x.account != y.account
						&& x.to.as_ref().is_none_or(|a| a == &y.account)
						&& y.to.as_ref().is_none_or(|a| a == &x.account)
						&& b.accounts[catalog.banks[&x.account]].currency
							== b.accounts[catalog.banks[&y.account]].currency
				})
			else {
				continue;
			};
			paired.extend([i, j]);
			pairs.insert(i, j);
		}
	}
	let mut transfers = transfers.into_iter().map(Some).collect::<Vec<_>>();
	for i in 0..transfers.len() {
		if let Some(&j) = pairs.get(&i) {
			let mut out = transfers[i].take().ok_or("Invalid transfer")?;
			let other = transfers[j].take().ok_or("Missing transfer leg")?;
			let mut ids = [out.id, other.id];
			ids.sort();
			out.id = format!("transfer:{}", ids.join("+"));
			out.to = Some(other.account);
			out.to_status = Some(other.status);
			out.memo = out.memo.or(other.memo);
			b.transfers.push(out);
		} else if !paired.contains(&i) {
			let mut row = transfers[i].take().ok_or("Invalid transfer")?;
			row.to = None;
			b.note(
				"unpairedTransfer",
				"Unpaired transfers became uncategorised transactions.",
			);
			b.transactions.push(row)
		}
	}
	b.finish()
}
#[cfg(test)]
mod tests;
