//! Decode chain quantities from their JSON lexemes. Preserve ordinary integers
//! as numbers and retain larger or fractional quantities as exact text.
use std::collections::BTreeMap;

use serde_json::Value;
use serde_json::value::RawValue;

pub(super) fn parse(body: &str) -> Option<Value> {
	decode(serde_json::from_str(body).ok()?, 32)
}

fn decode(raw: &RawValue, depth: u8) -> Option<Value> {
	let remaining = depth.checked_sub(1)?;
	let text = raw.get();
	match text.as_bytes().first()? {
		b'[' => {
			let items: Vec<&RawValue> = serde_json::from_str(text).ok()?;
			items
				.into_iter()
				.map(|v| decode(v, remaining))
				.collect::<Option<Vec<_>>>()
				.map(Value::Array)
		}
		b'{' => {
			let entries: BTreeMap<String, &RawValue> = serde_json::from_str(text).ok()?;
			let mut object = serde_json::Map::new();
			for (key, v) in entries {
				let value = match key.as_str() {
					"amount" | "tokenAmount" | "nativeBalance" | "supply" | "Balance"
					| "balance" | "reserve_base_xrp" | "reserve_inc_xrp" | "reserve_base"
					| "reserve_inc" | "funded_txo_sum" | "spent_txo_sum"
						if matches!(v.get().as_bytes().first(), Some(b'-' | b'0'..=b'9')) =>
					{
						let number = v.get();
						if number.len() > 256 {
							return None;
						}
						number
							.parse::<u64>()
							.map(Value::from)
							.unwrap_or_else(|_| Value::String(number.into()))
					}
					_ => decode(v, remaining)?,
				};
				object.insert(key, value);
			}
			Some(Value::Object(object))
		}
		_ => serde_json::from_str(text).ok(),
	}
}
