//! XRP Ledger reads over public JSON-RPC servers: the native XRP balance
//! with its reserve, and issued-currency trust lines. A port of the old
//! `xrpl/*.dart` files.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use num_bigint::BigInt;
use num_bigint::Sign;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::decimal::ten_pow;
use super::http::HttpRequest;
use super::http::HttpTransport;
use super::provider::ProviderEnv;
use super::provider::ProviderError;
use super::provider::ProviderHolding;
use super::provider::ReadRequest;
use super::provider::Snapshot;
use super::provider::WalletProvider;
use super::vendor;

/// Exact XRPL issued-currency amounts as raw integers at `decimals`
/// (15 by default), truncating anything finer.
pub fn parse_amount(raw: &str, decimals: i64) -> Option<BigInt> {
	if raw.len() > 256 {
		return None;
	}
	let text = raw.trim();
	let (negative, body) = match text.as_bytes().first() {
		Some(b'+') => (false, &text[1..]),
		Some(b'-') => (true, &text[1..]),
		Some(_) => (false, text),
		None => return None,
	};
	if body.is_empty() {
		return None;
	}
	let (mantissa, exponent) = match body.to_ascii_lowercase().find('e') {
		Some(index) => {
			let (mantissa, exponent) = (&body[..index], &body[index + 1..]);
			if mantissa.is_empty() || exponent.is_empty() {
				return None;
			}
			(mantissa, exponent.parse::<i64>().ok()?)
		}
		None => (body, 0),
	};
	// `^(\d+\.?\d*|\.\d+)$`
	let valid = match mantissa.split_once('.') {
		Some((whole, fraction)) => {
			whole.bytes().all(|b| b.is_ascii_digit())
				&& fraction.bytes().all(|b| b.is_ascii_digit())
				&& (!whole.is_empty() || !fraction.is_empty())
				&& !fraction.contains('.')
		}
		None => !mantissa.is_empty() && mantissa.bytes().all(|b| b.is_ascii_digit()),
	};
	if !valid {
		return None;
	}
	let (digits, fraction_digits) = match mantissa.split_once('.') {
		Some((whole, fraction)) => (format!("{whole}{fraction}"), fraction.len() as i64),
		None => (mantissa.to_owned(), 0),
	};
	let value: BigInt = digits.parse().ok()?;
	let total = exponent
		.checked_sub(fraction_digits)?
		.checked_add(decimals)?;
	if total.unsigned_abs() > 10_000 {
		// Far beyond any ledger value; refuse rather than allocate.
		return None;
	}
	let raw = if total >= 0 {
		value * ten_pow(total as u32)
	} else {
		value / ten_pow((-total) as u32)
	};
	Some(if negative { -raw } else { raw })
}

/// Decodes a 40-hex currency code to its ASCII text when it is printable.
pub fn decode_currency(code: &str) -> String {
	let trimmed = code.trim();
	if trimmed.len() != 40 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
		return trimmed.to_owned();
	}
	let bytes: Vec<u8> = (0..40)
		.step_by(2)
		.map(|index| u8::from_str_radix(&trimmed[index..index + 2], 16).unwrap_or(0))
		.collect();
	let mut length = bytes.len();
	while length > 0 && bytes[length - 1] == 0 {
		length -= 1;
	}
	if length == 0
		|| bytes[..length]
			.iter()
			.any(|byte| !(0x20..=0x7e).contains(byte))
	{
		return trimmed.to_ascii_uppercase();
	}
	String::from_utf8_lossy(&bytes[..length]).into_owned()
}

/// Encodes a currency code as 40 upper-case hex digits.
pub fn encode_currency(code: &str) -> String {
	let trimmed = code.trim();
	if trimmed.len() == 40 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
		return trimmed.to_ascii_uppercase();
	}
	let mut bytes = [0u8; 20];
	for (index, unit) in trimmed.encode_utf16().take(20).enumerate() {
		bytes[index] = unit as u8;
	}
	bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

pub const DEFAULT_ENDPOINTS: [&str; 3] = [
	"https://xrplcluster.com",
	"https://s1.ripple.com:51234",
	"https://s2.ripple.com:51234",
];

const UNREACHABLE: &str = "The XRP Ledger could not be reached. Try again later.";

/// JSON-RPC over a list of servers, failing over on any error.
#[derive(Clone)]
pub struct XrplClient {
	pub endpoints: Vec<String>,
	http: Arc<dyn HttpTransport>,
}

impl XrplClient {
	pub fn new(endpoints: Vec<String>, http: Arc<dyn HttpTransport>) -> Self {
		assert!(
			!endpoints.is_empty(),
			"At least one XRP Ledger endpoint is required."
		);
		Self { endpoints, http }
	}

	/// The `result` object of `method`, from the first server that answers.
	pub async fn call(
		&self,
		method: &str,
		params: Value,
	) -> Result<Map<String, Value>, ProviderError> {
		let body = json!({ "method": method, "params": [params] }).to_string();
		for endpoint in &self.endpoints {
			vendor::record("xrpl");
			let request =
				HttpRequest::post_json(endpoint.clone(), body.clone(), Duration::from_secs(20))
					.header("accept", "application/json")
					.header("user-agent", "OpenBudgetServer");
			let Ok(response) = self.http.send(request).await else {
				continue;
			};
			if !(200..=299).contains(&response.status) {
				continue;
			}
			let Some(Value::Object(mut decoded)) = super::chain_json::parse(&response.body) else {
				continue;
			};
			if let Some(Value::Object(result)) = decoded.remove("result") {
				return Ok(result);
			}
		}
		Err(ProviderError::new(UNREACHABLE))
	}
}

/// Reads one XRP Ledger account. Public servers need no key.
pub struct XrplProvider {
	client: XrplClient,
}

const REQUIRE_DEST_FLAG: i64 = 0x0002_0000;

fn as_int(value: Option<&Value>) -> Option<i64> {
	match value? {
		Value::Number(number) => number.as_i64(),
		Value::String(text) => text.parse().ok(),
		_ => None,
	}
}

fn xrp_to_drops(value: Option<&Value>) -> Option<i64> {
	let text = match value? {
		Value::String(text) => text.trim().to_owned(),
		Value::Number(number) => number.to_string(),
		_ => return None,
	};
	i64::try_from(parse_amount(&text, 6)?).ok()
}

fn text_of(value: Option<&Value>) -> Option<String> {
	match value? {
		Value::Null => None,
		Value::String(text) => Some(text.clone()),
		other => Some(other.to_string()),
	}
}

impl XrplProvider {
	pub fn new(client: XrplClient) -> Self {
		Self { client }
	}

	pub fn from_env(env: &ProviderEnv) -> Self {
		Self::new(XrplClient::new(
			DEFAULT_ENDPOINTS
				.iter()
				.map(|url| (*url).to_owned())
				.collect(),
			env.http.clone(),
		))
	}

	async fn read_reserves(&self) -> Result<(i64, i64), ProviderError> {
		let mut base = None;
		let mut inc = None;
		if let Ok(result) = self.client.call("server_state", json!({})).await {
			let validated = match result.get("state") {
				Some(Value::Object(state)) => state.get("validated_ledger"),
				_ => result.get("validated_ledger"),
			};
			if let Some(Value::Object(validated)) = validated {
				base = as_int(validated.get("reserve_base"));
				inc = as_int(validated.get("reserve_inc"));
				if base.is_none() {
					base = xrp_to_drops(validated.get("reserve_base_xrp"));
				}
				if inc.is_none() {
					inc = xrp_to_drops(validated.get("reserve_inc_xrp"));
				}
			}
		}
		if base.is_none() || inc.is_none() {
			let result = self.client.call("server_info", json!({})).await?;
			let validated = match result.get("info") {
				Some(Value::Object(info)) => info.get("validated_ledger"),
				_ => result.get("validated_ledger"),
			};
			if let Some(Value::Object(validated)) = validated {
				base = base
					.or_else(|| as_int(validated.get("reserve_base")))
					.or_else(|| xrp_to_drops(validated.get("reserve_base_xrp")));
				inc = inc
					.or_else(|| as_int(validated.get("reserve_inc")))
					.or_else(|| xrp_to_drops(validated.get("reserve_inc_xrp")));
			}
		}
		match (base, inc) {
			(Some(base), Some(inc)) => Ok((base, inc)),
			_ => {
				Err(ProviderError::new(
					"The XRP Ledger could not read reserve information. Try again later.",
				))
			}
		}
	}
}

#[async_trait]
impl WalletProvider for XrplProvider {
	async fn fetch_snapshot(&self, request: &ReadRequest) -> Result<Snapshot, ProviderError> {
		let network = request
			.networks
			.first()
			.copied()
			.unwrap_or(request.home_network);
		let address = request.address.as_str();
		let mut warnings = Vec::new();
		let info = self
			.client
			.call(
				"account_info",
				json!({ "account": address, "ledger_index": "validated" }),
			)
			.await?;
		let error = text_of(info.get("error"));
		if error.as_deref() == Some("actNotFound") {
			return Ok(Snapshot {
				read_networks: vec![network],
				warnings,
				..Snapshot::default()
			});
		}
		if error.is_some() {
			return Err(ProviderError::new(
				"The XRP Ledger could not read the account. Try again later.",
			));
		}
		let Some(Value::Object(account)) = info.get("account_data") else {
			return Err(ProviderError::new(
				"The XRP Ledger sent data OpenBudget could not read. Try again later.",
			));
		};
		let mut holdings = Vec::new();
		let invalid = || ProviderError::new("The XRP Ledger returned an invalid amount.");
		{
			let balance = text_of(account.get("Balance"))
				.filter(|s| s.len() <= 256)
				.and_then(|v| v.parse::<BigInt>().ok())
				.filter(|v| v.sign() != Sign::Minus)
				.ok_or_else(invalid)?;
			let owner_count = match account.get("OwnerCount") {
				None => 0,
				other => as_int(other).filter(|v| *v >= 0).ok_or_else(invalid)?,
			};
			let flags = as_int(account.get("Flags")).unwrap_or(0);
			let require_dest = flags & REQUIRE_DEST_FLAG != 0;
			if require_dest {
				warnings.push(
					"RequireDest (lsfRequireDestTag) is set: include a destination tag when sending to this account."
						.to_owned(),
				);
			}
			let (base, inc) = self.read_reserves().await?;
			let reserve = inc
				.checked_mul(owner_count)
				.and_then(|n| base.checked_add(n))
				.ok_or_else(invalid)?;
			let mut holding = ProviderHolding::new(network, "native", 6, balance);
			holding.symbol = Some("XRP".into());
			holding.name = Some("XRP".into());
			holding.metadata_json = Some(
				json!({
					"reserveDrops": reserve.to_string(),
					"ownerCount": owner_count,
					"requireDestTag": require_dest,
				})
				.to_string(),
			);
			holdings.push(holding);
		}
		let mut marker: Option<String> = None;
		for _ in 0..50 {
			let mut params = json!({ "account": address, "ledger_index": "validated" });
			if let Some(marker) = &marker {
				params["marker"] = Value::String(marker.clone());
			}
			let lines = self.client.call("account_lines", params).await?;
			if lines.get("error").is_some_and(|value| !value.is_null()) {
				return Err(ProviderError::new(
					"The XRP Ledger could not read trust lines. Try again later.",
				));
			}
			{
				let entries = lines
					.get("lines")
					.and_then(Value::as_array)
					.ok_or_else(invalid)?;
				for entry in entries {
					let currency = text_of(entry.get("currency")).ok_or_else(invalid)?;
					let issuer = text_of(entry.get("account"))
						.filter(|v| !v.is_empty())
						.ok_or_else(invalid)?;
					let balance = text_of(entry.get("balance")).ok_or_else(invalid)?;
					let quantity = parse_amount(&balance, 15).ok_or_else(invalid)?;
					match quantity.sign() {
						Sign::NoSign => {
							warnings.push(
								"Skipped trust line amount that rounds to zero at 15 decimals."
									.to_owned(),
							);
							continue;
						}
						Sign::Minus => {
							warnings.push(
								"Skipped trust line with a negative balance (owed to issuer)."
									.to_owned(),
							);
							continue;
						}
						Sign::Plus => {}
					}
					let currency = decode_currency(&currency);
					let mut holding =
						ProviderHolding::new(network, format!("{currency}.{issuer}"), 15, quantity);
					holding.symbol = Some(currency.clone());
					holding.name = Some(currency);
					holding.token_program = Some("xrplIou".into());
					holdings.push(holding);
				}
			}
			marker = text_of(lines.get("marker")).filter(|marker| !marker.is_empty());
			if marker.is_none() {
				break;
			}
		}
		if marker.is_some() {
			return Err(ProviderError::new(
				"The XRP Ledger returned too many trust line pages.",
			));
		}
		Ok(Snapshot {
			read_networks: vec![network],
			holdings,
			warnings,
			..Snapshot::default()
		})
	}
}
