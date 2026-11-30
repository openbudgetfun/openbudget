//! Parse and validate a paste before sending a single ordered import batch.

use chrono::DateTime;
use chrono::Datelike;
use chrono::NaiveDate;
use chrono::NaiveDateTime;
use chrono::Utc;
use openbudget_money::Currency;
use openbudget_money::parse_money_input;
use openbudget_serverpod_client::ImportRow;

pub(crate) const MAX_ROWS: usize = 1_000;
const MAX_SAFE_MINOR: u64 = 9_007_199_254_740_991;

#[derive(Debug)]
pub(crate) struct Preview {
	pub rows: Vec<PreviewRow>,
	pub errors: Vec<String>,
}

#[derive(Debug)]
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

fn records(csv: &str) -> Vec<Record> {
	let csv = csv.strip_prefix('\u{feff}').unwrap_or(csv);
	let normalized = csv.replace("\r\n", "\n").replace('\r', "\n");
	let mut chars = normalized.chars().peekable();
	let (mut line, mut start) = (1, 1);
	let mut records = Vec::new();
	let mut columns = Vec::new();
	let mut value = String::new();
	let mut field = Field::Start;
	let mut malformed = false;

	while let Some(ch) = chars.next() {
		if matches!(field, Field::Quoted) {
			match ch {
				'"' if chars.next_if_eq(&'"').is_some() => value.push('"'),
				'"' => field = Field::AfterQuote,
				'\n' => {
					value.push(ch);
					line += 1;
				}
				_ => value.push(ch),
			}
			continue;
		}

		match ch {
			',' => {
				columns.push(value.trim().to_owned());
				value.clear();
				field = Field::Start;
			}
			'\n' => {
				finish_record(&mut records, start, &mut columns, &value, &field, malformed);
				value.clear();
				line += 1;
				start = line;
				field = Field::Start;
				malformed = false;
			}
			'"' if matches!(field, Field::Start) && !malformed => field = Field::Quoted,
			ch if ch.is_whitespace() && matches!(field, Field::Start | Field::AfterQuote) => {}
			'"' => malformed = true,
			_ => {
				malformed |= matches!(field, Field::AfterQuote);
				field = Field::Unquoted;
				value.push(ch);
			}
		}
	}

	if matches!(field, Field::Quoted) {
		records.push((start, Err("Unclosed quoted field.")));
	} else {
		finish_record(&mut records, start, &mut columns, &value, &field, malformed);
	}
	records
}

fn finish_record(
	records: &mut Vec<Record>,
	line: usize,
	columns: &mut Vec<String>,
	value: &str,
	field: &Field,
	malformed: bool,
) {
	if malformed {
		columns.clear();
		records.push((line, Err("Invalid CSV quoting.")));
	} else if !columns.is_empty() || !matches!(field, Field::Start) {
		columns.push(value.trim().to_owned());
		records.push((line, Ok(std::mem::take(columns))));
	}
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
	fn from_header(header: Vec<String>) -> Self {
		let header: Vec<_> = header.into_iter().map(|cell| cell.to_lowercase()).collect();
		let find = |names: &[&str]| {
			header
				.iter()
				.position(|cell| names.iter().any(|name| cell.contains(name)))
		};
		let inflow = find(&["inflow"]);
		let outflow = find(&["outflow"]);
		Self {
			width: header.len(),
			date: find(&["date"]).unwrap_or(0),
			description: find(&["description", "memo", "payee", "name"]).unwrap_or(1),
			amount: find(&["amount"]).or((inflow.is_none() || outflow.is_none()).then_some(2)),
			inflow,
			outflow,
			external_id: header
				.iter()
				.position(|cell| cell.contains("external") && cell.contains("id")),
		}
	}

	fn row(
		&self,
		line: usize,
		fields: &[String],
		currency: &Currency,
	) -> Result<PreviewRow, &'static str> {
		if fields.len() > self.width {
			return Err("Too many columns. Quote fields that contain commas.");
		}
		let get = |index| fields.get(index).map_or("", String::as_str);
		let date = parse_date(get(self.date)).ok_or("Enter a valid calendar date.")?;
		let amount = match (
			self.amount.and_then(|i| fields.get(i)),
			self.inflow,
			self.outflow,
		) {
			(Some(value), ..) => parse_amount(value, currency),
			(None, Some(inflow), Some(outflow)) => {
				parse_amount(get(inflow), currency)
					.filter(|value| *value > 0)
					.or_else(|| parse_amount(get(outflow), currency).map(|value| -value.abs()))
			}
			_ => None,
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

pub(crate) fn parse(csv: &str, currency: &Currency) -> Preview {
	let mut preview = Preview {
		rows: Vec::new(),
		errors: Vec::new(),
	};
	let mut records = records(csv).into_iter().peekable();
	let Some((line, header)) = records.next() else {
		preview
			.errors
			.push("Paste a header and at least one transaction.".into());
		return preview;
	};
	let header = match header {
		Ok(cells) => Columns::from_header(cells),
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
	for (line, record) in records {
		match record.and_then(|fields| header.row(line, &fields, currency)) {
			Ok(row) => preview.rows.push(row),
			Err(reason) => preview.errors.push(format!("Row {line}: {reason}")),
		}
	}
	preview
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

fn parse_amount(value: &str, currency: &Currency) -> Option<i64> {
	let symbol = currency.symbol.to_uppercase();
	let decoration = [currency.code, symbol.as_str()];
	let upper = value.trim().to_uppercase();
	let (value, stripped_unit) =
		strip_currency(&upper, &decoration).map_or((upper.as_str(), false), |value| (value, true));
	let value = value.trim();
	let (sign, value) = match value.chars().next()? {
		ch @ ('-' | '−') => (-1, &value[ch.len_utf8()..]),
		'+' => (1, &value[1..]),
		_ => (1, value),
	};
	let value = if stripped_unit {
		value
	} else {
		strip_currency(value, &decoration).unwrap_or(value)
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
	let minor = parse_money_input(value, currency.decimals, false)?;
	(minor.unsigned_abs() <= MAX_SAFE_MINOR).then_some(sign * minor)
}

fn strip_currency<'a>(value: &'a str, units: &[&str]) -> Option<&'a str> {
	let value = value.trim();
	units
		.iter()
		.filter(|unit| !unit.is_empty())
		.find_map(|unit| {
			value
				.strip_prefix(unit)
				.or_else(|| value.strip_suffix(unit))
		})
}

#[cfg(test)]
mod tests {
	use openbudget_money::currency_for_code;

	use super::*;

	fn preview(csv: &str, currency: &str) -> Preview {
		parse(csv, currency_for_code(currency).unwrap())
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
			"date,memo,inflow,outflow\n2026-01-01,In,¥12,4\n2026-01-02,Out,,-4\n2026-01-03,Invalid,,0.42",
			"JPY",
		);
		let amounts: Vec<_> = jpy.rows.iter().map(|row| row.input.amount_minor).collect();
		assert_eq!(amounts, [12, -4]);
		assert_eq!(jpy.errors.len(), 1);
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
}
