//! Parse and validate a bank statement before reviewing its transactions.

use chrono::DateTime;
use chrono::Datelike;
use chrono::NaiveDate;
use chrono::NaiveDateTime;
use chrono::Utc;
use openbudget_money::Currency;
use openbudget_money::parse_money_input;
use openbudget_api::ImportRow;

/// The most rows one import takes: more than two years of a busy account.
pub(crate) const MAX_ROWS: usize = 10_000;
/// The largest CSV file the import reads. Every native file picker hands the
/// app at most this much, so the limit is the same on every device. It leaves
/// each of [`MAX_ROWS`] rows about 400 bytes, several times what banks write.
pub(crate) const MAX_CSV_BYTES: u32 = 4 * 1024 * 1024;
const MAX_SAFE_MINOR: u64 = 9_007_199_254_740_991;

#[derive(Clone, Debug)]
pub(crate) struct Preview {
	pub rows: Vec<PreviewRow>,
	pub errors: Vec<String>,
	/// Whether the file has more than [`MAX_ROWS`] rows. Reading stops there,
	/// so a huge file costs no more than one at the limit.
	pub over_limit: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct PreviewRow {
	pub line: usize,
	pub date: NaiveDate,
	pub input: ImportRow,
}

#[derive(Default)]
enum Field {
	#[default]
	Start,
	Unquoted,
	Quoted,
	AfterQuote,
}

type Record = (usize, Result<Vec<String>, &'static str>);

struct Records<'a> {
	chars: std::iter::Peekable<std::str::Chars<'a>>,
	line: usize,
	value: String,
	done: bool,
}

impl<'a> Records<'a> {
	fn new(csv: &'a str) -> Self {
		let csv = csv.strip_prefix('\u{feff}').unwrap_or(csv);
		Self {
			chars: csv.chars().peekable(),
			line: 1,
			value: String::new(),
			done: false,
		}
	}
}

impl Iterator for Records<'_> {
	type Item = Record;

	fn next(&mut self) -> Option<Self::Item> {
		if self.done {
			return None;
		}
		let mut start = self.line;
		let mut columns = Vec::new();
		let mut field = Field::Start;
		let mut malformed = false;
		self.value.clear();

		while let Some(ch) = self.chars.next() {
			if matches!(field, Field::Quoted) {
				match ch {
					'"' if self.chars.next_if_eq(&'"').is_some() => self.value.push('"'),
					'"' => field = Field::AfterQuote,
					'\r' | '\n' => {
						if ch == '\r' {
							self.chars.next_if_eq(&'\n');
						}
						self.value.push('\n');
						self.line += 1;
					}
					_ => self.value.push(ch),
				}
				continue;
			}

			match ch {
				',' => {
					columns.push(self.value.trim().to_owned());
					self.value.clear();
					field = Field::Start;
				}
				'\r' | '\n' => {
					if ch == '\r' {
						self.chars.next_if_eq(&'\n');
					}
					self.line += 1;
					if let Some(record) =
						finish_record(start, &mut columns, &self.value, &field, malformed)
					{
						self.value.clear();
						return Some(record);
					}
					self.value.clear();
					start = self.line;
					field = Field::Start;
					malformed = false;
				}
				'"' if matches!(field, Field::Start) && !malformed => field = Field::Quoted,
				ch if ch.is_whitespace() && matches!(field, Field::Start | Field::AfterQuote) => {}
				'"' => malformed = true,
				_ => {
					malformed |= matches!(field, Field::AfterQuote);
					field = Field::Unquoted;
					self.value.push(ch);
				}
			}
		}

		self.done = true;
		if matches!(field, Field::Quoted) {
			Some((start, Err("Unclosed quoted field.")))
		} else {
			finish_record(start, &mut columns, &self.value, &field, malformed)
		}
	}
}

fn finish_record(
	line: usize,
	columns: &mut Vec<String>,
	value: &str,
	field: &Field,
	malformed: bool,
) -> Option<Record> {
	if malformed {
		columns.clear();
		Some((line, Err("Invalid CSV quoting.")))
	} else if !columns.is_empty() || !matches!(field, Field::Start) {
		columns.push(value.trim().to_owned());
		Some((line, Ok(std::mem::take(columns))))
	} else {
		None
	}
}

fn first_record(csv: &str) -> Option<Record> {
	Records::new(csv).next()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Column {
	Ignore,
	Date,
	Description,
	Amount,
	PaidOut,
	PaidIn,
	Balance,
	ExternalId,
}

impl Column {
	pub(crate) const ALL: [Self; 8] = [
		Self::Ignore,
		Self::Date,
		Self::Description,
		Self::Amount,
		Self::PaidOut,
		Self::PaidIn,
		Self::Balance,
		Self::ExternalId,
	];

	pub(crate) fn label(self) -> &'static str {
		match self {
			Self::Ignore => "Ignore",
			Self::Date => "Date",
			Self::Description => "Description",
			Self::Amount => "Amount",
			Self::PaidOut => "Paid out",
			Self::PaidIn => "Paid in",
			Self::Balance => "Balance",
			Self::ExternalId => "External ID",
		}
	}
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum DateOrder {
	#[default]
	Auto,
	DayFirst,
	MonthFirst,
}

impl DateOrder {
	pub(crate) const ALL: [Self; 3] = [Self::Auto, Self::DayFirst, Self::MonthFirst];

	pub(crate) fn label(self) -> &'static str {
		match self {
			Self::Auto => "Detect dates",
			Self::DayFirst => "Day / month / year",
			Self::MonthFirst => "Month / day / year",
		}
	}
}

pub(crate) fn detected_columns(csv: &str) -> Option<Vec<(String, Column)>> {
	let (_, header) = first_record(csv)?;
	let header = header.ok()?;
	let columns = Columns::from_header(&header);
	Some(
		header
			.into_iter()
			.enumerate()
			.map(|(index, label)| {
				let kind = if index == columns.date {
					Column::Date
				} else if index == columns.description {
					Column::Description
				} else if Some(index) == columns.amount {
					Column::Amount
				} else if Some(index) == columns.outflow {
					Column::PaidOut
				} else if Some(index) == columns.inflow {
					Column::PaidIn
				} else if Some(index) == columns.external_id {
					Column::ExternalId
				} else if label.to_lowercase().contains("balance") {
					Column::Balance
				} else {
					Column::Ignore
				};
				(label, kind)
			})
			.collect(),
	)
}

struct Columns {
	width: usize,
	date: usize,
	description: usize,
	amount: Option<usize>,
	inflow: Option<usize>,
	outflow: Option<usize>,
	external_id: Option<usize>,
}

impl Columns {
	fn from_header(header: &[String]) -> Self {
		let header: Vec<_> = header.iter().map(|cell| cell.to_lowercase()).collect();
		let find = |names: &[&str]| {
			header
				.iter()
				.position(|cell| names.iter().any(|name| cell.contains(name)))
		};
		let inflow = find(&["inflow", "paid in"]);
		let outflow = find(&["outflow", "paid out"]);
		let amount =
			(inflow.is_none() && outflow.is_none()).then(|| find(&["amount"]).unwrap_or(2));

		Self {
			width: header.len(),
			date: find(&["date"]).unwrap_or(0),
			description: find(&["description", "memo", "payee", "name"]).unwrap_or(1),
			amount,
			inflow,
			outflow,
			external_id: header
				.iter()
				.position(|cell| cell.contains("external") && cell.contains("id")),
		}
	}

	fn overridden(columns: &[Column]) -> Option<Self> {
		let find = |role| columns.iter().position(|column| *column == role);
		let amount = find(Column::Amount);
		let inflow = find(Column::PaidIn);
		let outflow = find(Column::PaidOut);
		if amount.is_none() && inflow.is_none() && outflow.is_none() {
			return None;
		}
		Some(Self {
			width: columns.len(),
			date: find(Column::Date)?,
			description: find(Column::Description)?,
			amount,
			inflow,
			outflow,
			external_id: find(Column::ExternalId),
		})
	}

	fn row(
		&self,
		line: usize,
		fields: &[String],
		amount_format: &AmountFormat<'_>,
		order: DateOrder,
	) -> Result<PreviewRow, &'static str> {
		if fields.len() > self.width {
			return Err("Too many columns. Quote fields that contain commas.");
		}
		let get = |index| fields.get(index).map_or("", String::as_str);
		let date = date_in_order(get(self.date), order).ok_or("Enter a valid calendar date.")?;

		let amount = if let Some(index) = self.amount {
			parse_amount(get(index), amount_format)
		} else {
			let leg = |index: Option<usize>, error| {
				match index.map(get).unwrap_or("") {
					"" => Ok(0),
					value => parse_amount(value, amount_format).ok_or(error),
				}
			};
			let inflow = leg(self.inflow, "Enter a valid received amount.")?;
			let outflow = leg(self.outflow, "Enter a valid spent amount.")?;

			match (inflow, outflow) {
				(0, outflow) => Some(-outflow.abs()),
				(inflow, 0) if inflow > 0 => Some(inflow),
				(_, 0) => return Err("Enter a positive received amount."),
				_ => return Err("A row cannot have both a received and a spent amount."),
			}
		};
		let amount = amount
			.filter(|value| *value != 0)
			.ok_or("Enter a nonzero amount within the account currency's precision and range.")?;
		let description = match get(self.description) {
			"" => "Imported transaction",
			value => value,
		};
		let external_id = self.external_id.map(get).filter(|value| !value.is_empty());
		let input = ImportRow::new(
			format!("{date}T00:00:00.000Z"),
			amount,
			description.to_owned(),
			external_id.map(str::to_owned),
		);
		Ok(PreviewRow { line, date, input })
	}
}

/// What a CSV holds before anyone has chosen an account for it: how many
/// rows, the days they span, and whether its header names the columns a
/// bank statement needs. Amounts are not read here, because how they parse
/// depends on the account's currency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Sniff {
	/// The header's cells, as written.
	pub(crate) header: Vec<String>,
	/// Records below the header that split into fields.
	pub(crate) rows: usize,
	/// The earliest and latest dates the date column holds, when any parse.
	pub(crate) span: Option<(NaiveDate, NaiveDate)>,
	/// Whether the header names a date column and an amount, or paid-in and
	/// paid-out, columns, so the rows can be reviewed without matching
	/// columns first.
	pub(crate) named: bool,
	/// The first few records, for a preview.
	pub(crate) sample: Vec<Vec<String>>,
}

/// Reads a CSV's shape: `None` unless it has a header of at least two
/// columns and at least one record under it.
pub(crate) fn sniff(csv: &str) -> Option<Sniff> {
	let mut records = Records::new(csv);
	let (_, header) = records.next()?;
	let header = header.ok()?;
	if header.len() < 2 {
		return None;
	}
	let lower: Vec<_> = header.iter().map(|cell| cell.to_lowercase()).collect();
	let has = |names: &[&str]| {
		lower
			.iter()
			.any(|cell| names.iter().any(|name| cell.contains(name)))
	};
	let named = has(&["date"]) && has(&["amount", "inflow", "outflow", "paid in", "paid out"]);
	let date = lower.iter().position(|cell| cell.contains("date"));
	let mut rows = 0;
	let mut span: Option<(NaiveDate, NaiveDate)> = None;
	let mut sample = Vec::new();
	for fields in records.filter_map(|(_, record)| record.ok()) {
		rows += 1;
		if let Some(day) = date
			.and_then(|column| fields.get(column))
			.and_then(|value| parse_date(value))
		{
			span = Some(span.map_or((day, day), |(first, last)| (first.min(day), last.max(day))));
		}
		if sample.len() < 3 {
			sample.push(fields);
		}
	}
	(rows > 0).then_some(Sniff {
		header,
		rows,
		span,
		named,
		sample,
	})
}

pub(crate) fn parse(csv: &str, currency: &Currency) -> Preview {
	parse_with(csv, currency, &[], DateOrder::Auto)
}

pub(crate) fn parse_with(
	csv: &str,
	currency: &Currency,
	columns: &[Column],
	order: DateOrder,
) -> Preview {
	let mut preview = Preview {
		rows: Vec::new(),
		errors: Vec::new(),
		over_limit: false,
	};
	let mut records = Records::new(csv).peekable();
	let Some((line, header)) = records.next() else {
		preview
			.errors
			.push("Paste a header and at least one transaction.".into());
		return preview;
	};
	let header = match header {
		Ok(cells) if columns.is_empty() => Columns::from_header(&cells),
		Ok(_) => {
			let Some(columns) = Columns::overridden(columns) else {
				preview.errors.push("Choose Date, Description, and either Amount or the paid-in and paid-out columns.".into());
				return preview;
			};
			columns
		}
		Err(reason) => {
			preview.errors.push(format!("Row {line}: {reason}"));
			return preview;
		}
	};
	if records.peek().is_none() {
		preview
			.errors
			.push("Paste at least one transaction below the header.".into());
	}
	let amount_format = AmountFormat::new(currency);
	for (index, (line, record)) in records.enumerate() {
		if index == MAX_ROWS {
			preview.over_limit = true;
			break;
		}
		match record.and_then(|fields| header.row(line, &fields, &amount_format, order)) {
			Ok(row) => preview.rows.push(row),
			Err(reason) => preview.errors.push(format!("Row {line}: {reason}")),
		}
	}
	preview
}

fn date_in_order(value: &str, order: DateOrder) -> Option<NaiveDate> {
	if order == DateOrder::Auto || !value.contains('/') {
		return parse_date(value);
	}
	let (first, rest) = value.split_once('/')?;
	let (second, year) = rest.split_once('/')?;
	let (first, second, year) = (
		first.parse().ok()?,
		second.parse().ok()?,
		year.parse().ok()?,
	);
	let (month, day) = if order == DateOrder::DayFirst {
		(second, first)
	} else {
		(first, second)
	};
	NaiveDate::from_ymd_opt(year, month, day).filter(|date| (1..=9999).contains(&date.year()))
}

fn parse_date(value: &str) -> Option<NaiveDate> {
	let date = if let Some((a, rest)) = value.split_once('/') {
		let (b, c) = rest.split_once('/')?;
		let (a, b, c): (u32, u32, u32) = (a.parse().ok()?, b.parse().ok()?, c.parse().ok()?);
		match a {
			32.. => NaiveDate::from_ymd_opt(i32::try_from(a).ok()?, b, c),
			13..=31 => NaiveDate::from_ymd_opt(i32::try_from(c).ok()?, b, a),
			_ => NaiveDate::from_ymd_opt(i32::try_from(c).ok()?, a, b),
		}
	} else {
		NaiveDate::parse_from_str(value, "%Y-%m-%d")
			.or_else(|_| NaiveDate::parse_from_str(value, "%Y%m%d"))
			.or_else(|_| {
				DateTime::parse_from_rfc3339(value)
					.map(|date| date.with_timezone(&Utc).date_naive())
			})
			.or_else(|_| {
				NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f")
					.or_else(|_| NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f"))
					.map(|datetime| datetime.date())
			})
			.ok()
	}?;
	(1..=9999).contains(&date.year()).then_some(date)
}

/// Currency metadata precomputed once per CSV parse so row amount parsing avoids
/// repeated `to_uppercase()` allocations.
struct AmountFormat<'a> {
	code: &'a str,
	symbol: &'a str,
	upper_symbol: String,
	decimals: u8,
	code_is_ascii: bool,
	symbol_is_ascii: bool,
	symbol_has_unicode_case: bool,
}

impl<'a> AmountFormat<'a> {
	fn new(currency: &'a Currency) -> Self {
		let symbol_is_ascii = currency.symbol.is_ascii();
		let upper_symbol = if symbol_is_ascii {
			String::new()
		} else {
			currency.symbol.to_uppercase()
		};
		let symbol_has_unicode_case = !symbol_is_ascii
			&& (upper_symbol != currency.symbol
				|| currency.symbol.chars().any(char::is_alphabetic));
		Self {
			code: currency.code,
			symbol: currency.symbol,
			upper_symbol,
			decimals: currency.decimals,
			code_is_ascii: currency.code.is_ascii(),
			symbol_is_ascii,
			symbol_has_unicode_case,
		}
	}
}

fn parse_amount(value: &str, format: &AmountFormat<'_>) -> Option<i64> {
	let trimmed = value.trim();
	if let Some(minor) = parse_amount_str(trimmed, format) {
		return Some(minor);
	}
	if format.symbol_has_unicode_case && !trimmed.is_ascii() {
		let upper = trimmed.to_uppercase();
		return parse_amount_str(&upper, format);
	}
	None
}

fn parse_amount_str(trimmed: &str, format: &AmountFormat<'_>) -> Option<i64> {
	let (value, stripped_unit) =
		strip_currency(trimmed, format).map_or((trimmed, false), |value| (value, true));
	let value = value.trim();
	let (sign, value) = match value.chars().next()? {
		ch @ ('-' | '−') => (-1, &value[ch.len_utf8()..]),
		'+' => (1, &value[1..]),
		_ => (1, value),
	};
	let value = if stripped_unit {
		value
	} else {
		strip_currency(value, format).unwrap_or(value)
	}
	.trim();
	let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
	if fraction.contains([',', ' ']) {
		return None;
	}
	let mut groups = whole.split([',', ' ']);
	let first = groups.next()?;
	if let Some(second) = groups.next()
		&& (first.is_empty()
			|| first.len() > 3
			|| second.len() != 3
			|| groups.any(|group| group.len() != 3))
	{
		return None;
	}
	let minor = parse_money_input(value, format.decimals, false)?;
	(minor.unsigned_abs() <= MAX_SAFE_MINOR).then_some(sign * minor)
}

fn strip_prefix_ascii_ci<'a>(value: &'a str, unit: &str) -> Option<&'a str> {
	let len = unit.len();
	let head = value.as_bytes().get(..len)?;
	head.eq_ignore_ascii_case(unit.as_bytes())
		.then(|| &value[len..])
}

fn strip_suffix_ascii_ci<'a>(value: &'a str, unit: &str) -> Option<&'a str> {
	let len = unit.len();
	let start = value.len().checked_sub(len)?;
	let tail = value.as_bytes().get(start..)?;
	tail.eq_ignore_ascii_case(unit.as_bytes())
		.then(|| &value[..start])
}

fn strip_unit<'a>(value: &'a str, unit: &str, is_ascii: bool) -> Option<&'a str> {
	if unit.is_empty() {
		return None;
	}
	if is_ascii {
		strip_prefix_ascii_ci(value, unit).or_else(|| strip_suffix_ascii_ci(value, unit))
	} else {
		value
			.strip_prefix(unit)
			.or_else(|| value.strip_suffix(unit))
	}
}

fn strip_currency<'a>(value: &'a str, format: &AmountFormat<'_>) -> Option<&'a str> {
	let value = value.trim();
	strip_unit(value, format.code, format.code_is_ascii)
		.or_else(|| strip_unit(value, format.symbol, format.symbol_is_ascii))
		.or_else(|| {
			(!format.symbol_is_ascii && format.upper_symbol != format.symbol)
				.then(|| strip_unit(value, &format.upper_symbol, false))
				.flatten()
		})
}

#[cfg(test)]
mod tests {
	use openbudget_money::currency_for_code;

	use super::*;

	fn preview(csv: &str, currency: &str) -> Preview {
		parse(csv, currency_for_code(currency).unwrap())
	}

	/// Two years of a busy account, as its bank would export them.
	#[test]
	fn reads_a_two_year_statement_and_stops_at_the_row_limit() {
		let first = NaiveDate::from_ymd_opt(2024, 3, 1).unwrap();
		let statement = |rows: usize| {
			let mut csv = String::from("Date,Description,Amount,Balance\n");
			for row in 0..rows {
				let date = first + chrono::Days::new((row * 730 / rows) as u64);
				csv.push_str(&format!(
					"{date},CARD PAYMENT SHOP {row},-{}.25,100.00\n",
					row % 90 + 1
				));
			}
			csv
		};
		let csv = statement(5_000);
		assert!(csv.len() < MAX_CSV_BYTES as usize);
		let parsed = preview(&csv, "GBP");
		assert!(parsed.errors.is_empty() && !parsed.over_limit);
		assert_eq!(parsed.rows.len(), 5_000);
		assert_eq!(parsed.rows[4_999].line, 5_001);
		assert_eq!(
			(parsed.rows[4_999].date - parsed.rows[0].date).num_days(),
			729
		);

		let full = preview(&statement(MAX_ROWS), "GBP");
		assert_eq!((full.rows.len(), full.over_limit), (MAX_ROWS, false));
		let over = preview(&statement(MAX_ROWS + 1), "GBP");
		assert_eq!((over.rows.len(), over.over_limit), (MAX_ROWS, true));
		// Rows that cannot be read count too, so junk is bounded as well.
		let junk = preview(
			&format!("Date,Description,Amount\n{}", "x\n".repeat(MAX_ROWS * 3)),
			"GBP",
		);
		assert_eq!((junk.errors.len(), junk.over_limit), (MAX_ROWS, true));
	}

	#[test]
	fn parses_crlf_bom_escaped_quotes_and_multiline_fields() {
		let csv = concat!(
			"\u{feff}Bank Date,Payee,Amount,External ID\r\n",
			"2026-01-15,\"Deli, \"\"Central\"\"\r\nbranch\",\"-£1,200.05\", B-1 \r\n",
			"\r\n",
			"13/02/2026,,GBP 10.22,\r\n",
			"2026/02/14,Deli,10.00,\r\n",
			"2/16/2026,Deli,12.00,",
		);
		let preview = preview(csv, "GBP");
		assert!(preview.errors.is_empty(), "{:?}", preview.errors);
		assert_eq!(preview.rows.len(), 4);
		assert_eq!(preview.rows[0].line, 2);
		assert_eq!(
			preview.rows[0].input.description,
			"Deli, \"Central\"\nbranch"
		);
		assert_eq!(preview.rows[0].input.amount_minor, -120_005);
		assert_eq!(preview.rows[0].input.external_id.as_deref(), Some("B-1"));
		assert_eq!(preview.rows[1].line, 5);
		assert_eq!(preview.rows[1].input.description, "Imported transaction");
		assert_eq!(preview.rows[1].input.external_id, None);
		assert_eq!(preview.rows[1].input.date, "2026-02-13T00:00:00.000Z");
		assert_eq!(preview.rows[2].input.date, "2026-02-14T00:00:00.000Z");
		assert_eq!(preview.rows[3].input.date, "2026-02-16T00:00:00.000Z");
	}

	#[test]
	fn keeps_exact_currency_precision_and_rejects_invalid_rows() {
		let parsed = preview(
			concat!(
				"date,name,amount\n",
				"2026-01-01,Valid,1.234\n",
				"2026-01-01,Too precise,1.2345\n",
				"2026-01-01,Unsafe,9007199254740.992\n",
				"2026-01-01,Malformed,1e3\n",
				"2026-01-01,Decimal comma,\"12,34\"\n",
				"2026-02-30,Bad date,1\n",
				"2026-01-02,Zero,0\n",
			),
			"BHD",
		);
		assert_eq!(parsed.rows.len(), 1);
		assert_eq!(parsed.rows[0].input.amount_minor, 1234);
		assert_eq!(parsed.errors.len(), 6);
		assert_eq!(parsed.errors[4], "Row 7: Enter a valid calendar date.");

		let btc = preview("date,name,amount\n2026-01-01,Buy,0.00000042", "BTC");
		assert_eq!(btc.rows[0].input.amount_minor, 42);
		let jpy = preview(
			"date,memo,inflow,outflow\n2026-01-01,In,¥12,0\n2026-01-02,Out,,-4\n2026-01-03,Invalid,,0.42",
			"JPY",
		);
		let amounts: Vec<_> = jpy.rows.iter().map(|row| row.input.amount_minor).collect();
		assert_eq!(amounts, [12, -4]);
		assert_eq!(jpy.errors.len(), 1);
	}

	#[test]
	fn named_amount_columns_determine_posting_direction() {
		for (csv, expected) in [
			(
				concat!(
					"Date,Description,Outflow\n",
					"2026-01-01,Groceries,12\n",
					"2026-01-02,Fee,-4\n",
				),
				&[-1200, -400][..],
			),
			("Date,Description,Inflow Amount\n2026-01-01,Pay,12", &[1200]),
			(
				concat!(
					"Date,Description,Outflow Amount,Inflow Amount\n",
					"2026-01-01,Fee,12\n",
					"2026-01-02,Pay,0,4\n",
					"2026-01-03,Groceries,-3,0\n",
				),
				&[-1200, 400, -300],
			),
			(
				"Date,Description,Amount\n2026-01-01,Pay,12\n2026-01-02,Fee,-4",
				&[1200, -400],
			),
		] {
			let parsed = preview(csv, "GBP");
			let amounts: Vec<_> = parsed
				.rows
				.iter()
				.map(|row| row.input.amount_minor)
				.collect();
			assert!(parsed.errors.is_empty(), "{csv}\n{:?}", parsed.errors);
			assert_eq!(amounts, expected, "{csv}");
		}
	}

	#[test]
	fn invalid_split_amounts_report_the_start_of_each_physical_csv_record() {
		let parsed = preview(
			concat!(
				"Date,Description,Inflow Amount,Outflow Amount\r\n",
				"2026-01-01,\"Two legs\r\ncontinued\",20,-4\r\n",
				"\r\n",
				"2026-01-02,Bad outflow,20,invalid\r\n",
				"2026-01-03,Bad inflow,invalid,4\r\n",
				"2026-01-04,Negative inflow,-20,0\r\n",
				"2026-01-05,Valid,,2\r\n",
			),
			"GBP",
		);
		assert_eq!(parsed.errors.len(), 4);
		for (error, (line, reason)) in parsed.errors.iter().zip([
			(2, "both a received and a spent"),
			(5, "spent"),
			(6, "received"),
			(7, "received"),
		]) {
			assert!(error.starts_with(&format!("Row {line}: ")), "{error}");
			assert!(error.contains(reason), "{error}");
		}
		assert_eq!(parsed.rows.len(), 1);
		assert_eq!(parsed.rows[0].line, 8);
		assert_eq!(parsed.rows[0].input.amount_minor, -200);
	}

	#[test]
	fn reads_ambiguous_slash_dates_month_first() {
		let parsed = preview("Date,Description,Amount\n03/04/2026,Fee,-4", "GBP");
		assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
		assert_eq!(parsed.rows[0].input.date, "2026-03-04T00:00:00.000Z");
	}

	#[test]
	fn keeps_valid_records_around_bad_quotes_and_reports_physical_lines() {
		let parsed = preview(
			"day,who,value\n2026-01-01,\"bad\"suffix,1\n2026-01-02,Good,1\n2026-01-03,\"never closed\ncontinued,1",
			"GBP",
		);
		assert_eq!(parsed.rows.len(), 1);
		assert_eq!(parsed.rows[0].line, 3);
		assert_eq!(
			parsed.errors,
			[
				"Row 2: Invalid CSV quoting.",
				"Row 4: Unclosed quoted field.",
			]
		);
	}

	#[test]
	fn sniffing_reads_rows_and_the_days_they_span_without_a_currency() {
		let sniff = sniff(concat!(
			"Date,Description,Amount\n",
			"2026-03-28,Pay,1200\n",
			"2026-03-03,\"Corner, Fresh\",-46.18\n",
			"not a date,Odd,-1\n",
		))
		.unwrap();
		assert_eq!(sniff.rows, 3);
		assert!(sniff.named);
		assert_eq!(
			sniff.span,
			Some((
				NaiveDate::from_ymd_opt(2026, 3, 3).unwrap(),
				NaiveDate::from_ymd_opt(2026, 3, 28).unwrap()
			))
		);
		assert_eq!(sniff.sample[1][1], "Corner, Fresh");

		let paid = super::sniff("Posted date,Memo,Paid out,Paid in\n03/03/2026,Fee,4,").unwrap();
		assert!(paid.named);
		let unnamed = super::sniff("When,What,How much\n2026-03-03,Tea,-2").unwrap();
		assert!(!unnamed.named);
		assert_eq!(unnamed.span, None);
		assert_eq!(super::sniff("Date,Description,Amount\n"), None);
		assert_eq!(super::sniff("just one column\nand another line"), None);
		assert_eq!(super::sniff(""), None);
	}

	#[test]
	fn rejects_unquoted_grouping_instead_of_importing_the_first_group() {
		let parsed = preview(
			"Date,Description,Amount\n2026-01-15,Salary,1,234.50\n2026-01-16,Salary,\"1,234.50\"",
			"GBP",
		);
		assert_eq!(parsed.rows.len(), 1);
		assert_eq!(parsed.rows[0].input.amount_minor, 123_450);
		assert_eq!(
			parsed.errors,
			["Row 2: Too many columns. Quote fields that contain commas.",]
		);
	}

	#[test]
	fn handles_bare_cr_line_endings_and_case_insensitive_currency_units() {
		let csv = concat!(
			"Date,Description,Amount\r",
			"2026-01-15,\"Line one\rline two\",gbp 10.22\r",
			"\r",
			"2026-01-16,Tea,-12.50 gbp\r",
		);
		let parsed = preview(csv, "GBP");
		assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
		assert_eq!(parsed.rows.len(), 2);
		assert_eq!(parsed.rows[0].line, 2);
		assert_eq!(parsed.rows[0].input.description, "Line one\nline two");
		assert_eq!(parsed.rows[0].input.amount_minor, 1022);
		assert_eq!(parsed.rows[1].line, 5);
		assert_eq!(parsed.rows[1].input.amount_minor, -1250);

		let sek = preview(
			"Date,Description,Amount\n2026-01-01,A,kr\u{a0}12.34\n2026-01-02,B,KR\u{a0}5.00\n2026-01-03,C,Kr\u{a0}2.50",
			"SEK",
		);
		assert!(sek.errors.is_empty(), "{:?}", sek.errors);
		let amounts: Vec<_> = sek.rows.iter().map(|row| row.input.amount_minor).collect();
		assert_eq!(amounts, [1234, 500, 250]);
	}

	#[test]
	fn detected_columns_only_reads_the_header_row() {
		let csv = "\u{feff}Date,Payee,Amount,Balance\r\n\"unclosed quote on body row";
		let detected = detected_columns(csv).unwrap();
		assert_eq!(
			detected,
			vec![
				("Date".to_owned(), Column::Date),
				("Payee".to_owned(), Column::Description),
				("Amount".to_owned(), Column::Amount),
				("Balance".to_owned(), Column::Balance),
			]
		);
	}
}
