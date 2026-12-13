//! Bank statement & books import parsers (CSV, YNAB, Xero, OFX, QIF, MT940,
//! CAMT.053).
//!
//! Follows `xero-migration` rules:
//! - Map headers by normalized name (strip UTF-8 BOM, trim, strip leading `*`,
//!   case-fold) — never by position. Fail loudly with found headers on missing
//!   required columns.
//! - Parse money as exact integer minor units — never `f64`.

use std::collections::HashMap;

use chrono::NaiveDate;
use serde::Deserialize;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedStatementRow {
	pub date: NaiveDate,
	pub payee: String,
	pub memo: Option<String>,
	pub amount_minor: i64,
	pub external_id: Option<String>,
	pub account_name: Option<String>,
	pub category_name: Option<String>,
}

/// Parses an exact decimal string (e.g. `"-1,234.56"`, `"(45.00)"`, `"£12.5"`)
/// into integer minor units with `decimals` fraction digits (no floating point).
pub fn parse_decimal_minor(raw: &str, decimals: u32) -> Result<i64, String> {
	let mut s = raw.trim().to_owned();
	if s.is_empty() {
		return Ok(0);
	}
	let mut negative = false;
	if s.starts_with('(') && s.ends_with(')') && s.len() >= 2 {
		negative = true;
		s = s[1..s.len() - 1].trim().to_owned();
	}
	// Strip leading/trailing currency symbols & whitespace
	s = s
		.chars()
		.filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+'))
		.collect();
	if let Some(rest) = s.strip_prefix('-') {
		negative = !negative;
		s = rest.to_owned();
	} else if let Some(rest) = s.strip_prefix('+') {
		s = rest.to_owned();
	}
	// Remove thousands separators (commas when a dot is present or followed by 3 digits)
	let cleaned = if s.contains('.') {
		s.replace(',', "")
	} else if s.matches(',').count() == 1 && s.split(',').nth(1).is_some_and(|f| f.len() <= 2) {
		s.replace(',', ".")
	} else {
		s.replace(',', "")
	};

	let (whole_str, frac_str) = match cleaned.split_once('.') {
		Some((w, f)) => (w, f),
		None => (cleaned.as_str(), ""),
	};
	let whole: i64 = if whole_str.is_empty() {
		0
	} else {
		whole_str
			.parse()
			.map_err(|_| format!("invalid integer part in amount `{raw}`"))?
	};
	let scale = 10i64.pow(decimals);
	let mut frac_digits = frac_str.chars().take(decimals as usize).collect::<String>();
	while frac_digits.len() < decimals as usize {
		frac_digits.push('0');
	}
	let frac: i64 = if frac_digits.is_empty() {
		0
	} else {
		frac_digits
			.parse()
			.map_err(|_| format!("invalid fraction part in amount `{raw}`"))?
	};
	let mag = whole
		.checked_mul(scale)
		.and_then(|v| v.checked_add(frac))
		.ok_or_else(|| format!("amount overflow `{raw}`"))?;
	Ok(if negative { -mag } else { mag })
}

/// Normalizes a CSV header name per `xero-migration` rules (strip UTF-8 BOM,
/// trim, strip leading `*`, lowercase).
#[must_use]
pub fn normalize_header(raw: &str) -> String {
	raw.trim_start_matches('\u{FEFF}')
		.trim()
		.trim_start_matches('*')
		.trim()
		.to_lowercase()
}

/// Parses RFC 4180 CSV into rows of string fields.
#[must_use]
pub fn parse_csv_rows(input: &str) -> Vec<Vec<String>> {
	let text = input.trim_start_matches('\u{FEFF}');
	let mut rows = Vec::new();
	let mut row = Vec::new();
	let mut field = String::new();
	let mut in_quotes = false;
	let mut chars = text.chars().peekable();

	while let Some(c) = chars.next() {
		if in_quotes {
			if c == '"' {
				if chars.peek() == Some(&'"') {
					let _ = chars.next();
					field.push('"');
				} else {
					in_quotes = false;
				}
			} else {
				field.push(c);
			}
		} else {
			match c {
				'"' => in_quotes = true,
				',' => {
					row.push(std::mem::take(&mut field));
				}
				'\r' => {
					if chars.peek() == Some(&'\n') {
						let _ = chars.next();
					}
					row.push(std::mem::take(&mut field));
					if row.iter().any(|f| !f.trim().is_empty()) {
						rows.push(std::mem::take(&mut row));
					} else {
						row.clear();
					}
				}
				'\n' => {
					row.push(std::mem::take(&mut field));
					if row.iter().any(|f| !f.trim().is_empty()) {
						rows.push(std::mem::take(&mut row));
					} else {
						row.clear();
					}
				}
				_ => field.push(c),
			}
		}
	}
	if !field.is_empty() || !row.is_empty() {
		row.push(field);
		if row.iter().any(|f| !f.trim().is_empty()) {
			rows.push(row);
		}
	}
	rows
}

/// Parses common statement date strings (`YYYY-MM-DD`, `DD/MM/YYYY`, `MM/DD/YYYY`).
pub fn parse_date(raw: &str, prefer_day_first: bool) -> Result<NaiveDate, String> {
	let s = raw.trim();
	for fmt in ["%Y-%m-%d", "%Y/%m/%d", "%Y%m%d"] {
		if let Ok(d) = NaiveDate::parse_from_str(s, fmt) {
			return Ok(d);
		}
	}
	let formats: [&str; 4] = if prefer_day_first {
		["%d/%m/%Y", "%d-%m-%Y", "%m/%d/%Y", "%m-%d-%Y"]
	} else {
		["%m/%d/%Y", "%m-%d-%Y", "%d/%m/%Y", "%d-%m-%Y"]
	};
	for fmt in formats {
		if let Ok(d) = NaiveDate::parse_from_str(s, fmt) {
			return Ok(d);
		}
	}
	Err(format!("unrecognized date `{raw}`"))
}

/// Parses a generic bank / YNAB / Xero CSV statement by header name aliases.
/// Fails loudly with the discovered header names if required columns are missing.
pub fn parse_statement_csv(
	input: &str,
	decimals: u32,
	prefer_day_first: bool,
) -> Result<Vec<ImportedStatementRow>, String> {
	let rows = parse_csv_rows(input);
	let Some(header_row) = rows.first() else {
		return Ok(Vec::new());
	};
	let headers: Vec<String> = header_row.iter().map(|h| normalize_header(h)).collect();
	let index: HashMap<&str, usize> = headers
		.iter()
		.enumerate()
		.map(|(i, h)| (h.as_str(), i))
		.collect();

	let find_col = |aliases: &[&str]| aliases.iter().find_map(|a| index.get(*a).copied());
	let date_col = find_col(&["date", "transaction date", "posted date", "booking date"])
		.ok_or_else(|| format!("missing date column; found headers: {headers:?}"))?;
	let payee_col = find_col(&["payee", "description", "merchant", "name", "contact", "narrative"])
		.ok_or_else(|| format!("missing payee/description column; found headers: {headers:?}"))?;
	let amount_col = find_col(&["amount", "value", "total"]);
	let outflow_col = find_col(&["outflow", "debit", "withdrawal", "paid out"]);
	let inflow_col = find_col(&["inflow", "credit", "deposit", "paid in"]);
	if amount_col.is_none() && outflow_col.is_none() && inflow_col.is_none() {
		return Err(format!(
			"missing amount/outflow/inflow column; found headers: {headers:?}"
		));
	}
	let memo_col = find_col(&["memo", "notes", "reference"]);
	let account_col = find_col(&["account", "account name"]);
	let category_col = find_col(&["category", "envelope"]);
	let id_col = find_col(&["id", "transaction id", "fitid", "reference"]);

	let mut out = Vec::with_capacity(rows.len().saturating_sub(1));
	for r in rows.iter().skip(1) {
		let get = |col: usize| r.get(col).map(String::as_str).unwrap_or("").trim();
		let date_str = get(date_col);
		if date_str.is_empty() {
			continue;
		}
		let date = parse_date(date_str, prefer_day_first)?;
		let amount_minor = if let Some(col) = amount_col {
			parse_decimal_minor(get(col), decimals)?
		} else {
			let inflow = inflow_col
				.map(|c| parse_decimal_minor(get(c), decimals))
				.transpose()?
				.unwrap_or(0);
			let outflow = outflow_col
				.map(|c| parse_decimal_minor(get(c), decimals))
				.transpose()?
				.unwrap_or(0);
			inflow - outflow.abs()
		};
		let payee = get(payee_col).to_owned();
		let memo = memo_col.map(get).filter(|s| !s.is_empty()).map(str::to_owned);
		let account_name = account_col
			.map(get)
			.filter(|s| !s.is_empty())
			.map(str::to_owned);
		let category_name = category_col
			.map(get)
			.filter(|s| !s.is_empty())
			.map(str::to_owned);
		let external_id = id_col.map(get).filter(|s| !s.is_empty()).map(str::to_owned);

		out.push(ImportedStatementRow {
			date,
			payee,
			memo,
			amount_minor,
			external_id,
			account_name,
			category_name,
		});
	}
	Ok(out)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_exact_decimals_and_ynab_csv_with_bom() {
		assert_eq!(parse_decimal_minor("£1,234.56", 2).unwrap(), 123_456);
		assert_eq!(parse_decimal_minor("(45.10)", 2).unwrap(), -4_510);

		let csv = "\u{FEFF}Account,Date,Payee,Category,Memo,Outflow,Inflow\n\
			Current,2026-12-01,Pret A Manger,Coffee,Latte,4.50,0.00\n\
			Current,2026-12-02,Employer,Income,Salary,0.00,3500.00\n";
		let rows = parse_statement_csv(csv, 2, true).unwrap();
		assert_eq!(rows.len(), 2);
		assert_eq!(rows[0].amount_minor, -450);
		assert_eq!(rows[1].amount_minor, 350_000);
	}
}
