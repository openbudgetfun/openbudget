use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

fn required_str<'a>(currency: &'a Value, key: &str) -> &'a str {
	currency[key]
		.as_str()
		.filter(|value| !value.trim().is_empty())
		.unwrap_or_else(|| panic!("currency {key} must be a nonempty string"))
}

fn main() {
	let source = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"))
		.join("data/iso4217.json");
	println!("cargo:rerun-if-changed={}", source.display());
	let json: Value = serde_json::from_slice(&fs::read(source).expect("read currency data"))
		.expect("parse currency data");
	let currencies = json["currencies"]
		.as_array()
		.expect("currencies must be an array");
	assert!(!currencies.is_empty(), "currencies must not be empty");
	let mut codes = HashSet::new();
	let mut entries = Vec::with_capacity(currencies.len());
	for currency in currencies {
		let code = required_str(currency, "code");
		assert!(
			code.len() == 3 && code.bytes().all(|c| c.is_ascii_uppercase()),
			"invalid currency code: {code}"
		);
		assert!(codes.insert(code), "duplicate currency code: {code}");
		let iso_name = required_str(currency, "name");
		let name = if currency["displayName"].is_null() {
			iso_name
		} else {
			required_str(currency, "displayName")
		};
		let symbol = required_str(currency, "symbol");
		let decimals = currency["exponent"]
			.as_u64()
			.filter(|value| *value <= 8)
			.expect("currency exponent must be between 0 and 8");
		entries.push((code, name, symbol, decimals));
	}
	let mut symbol_counts = std::collections::HashMap::<&str, usize>::with_capacity(entries.len());
	for &(_, _, symbol, _) in &entries {
		*symbol_counts.entry(symbol).or_insert(0) += 1;
	}
	entries.sort_unstable_by_key(|(code, ..)| *code);
	let mut output = String::from(
		"/// Supported currencies sorted by ASCII uppercase code. Data comes\n/// from `openbudget_core/data/iso4217.json` and includes BTC.\npub static CURRENCIES: &[Currency] = &[\n",
	);
	for (code, name, symbol, decimals) in entries {
		let ambiguous_symbol = symbol_counts[symbol] > 1;
		output.push_str(&format!(
			"Currency {{ code: {code:?}, display_name: {name:?}, symbol: {symbol:?}, decimals: {decimals}, ambiguous_symbol: {ambiguous_symbol} }},\n"
		));
	}
	output.push_str("];\n");
	let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("output directory"));
	fs::write(out_dir.join("currencies.rs"), output).expect("write currency metadata");
}
