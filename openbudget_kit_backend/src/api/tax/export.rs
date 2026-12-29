//! Tax summary exports: a short-lived signed link and the ZIP it serves.
//!
//! The link carries no session. It names the entity owner, the entity, the
//! year and an expiry, signed with a key derived from the server signing key.
//! The download re-checks that the entity still has that owner and builds
//! the ZIP in memory for that one response: nothing is stored.

use axum::body::Body;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::Response;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::DateTime;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use hmac::Hmac;
use hmac::Mac;
use leptoskit_auth::Account as AuthAccount;
use openbudget_core::tax::model::TaxEntry;
use openbudget_core::tax::reference::country_name;
use openbudget_db::Entity;
use openbudget_db::Id;
use serde_json::Value;
use serde_json::json;
use sha2::Sha256;
use uuid::Uuid;

use super::Result;
use super::TaxEnv;
use super::User;
use super::entity_id;
use super::entity_kind;
use super::optional_start_year;
use super::summary;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

type HmacSha256 = Hmac<Sha256>;

/// How long a signed link stays valid.
const LINK_TTL_MINUTES: i64 = 10;
/// Separates this key from every other use of the server signing key.
const KEY_CONTEXT: &[u8] = b"openbudget.tax-export.v1";
const README: &str = include_str!("export_readme.txt");

pub(super) async fn create_link(
	state: &BackendState,
	env: &TaxEnv,
	user: User,
	v: &Value,
) -> Result<Value> {
	let id = entity_id(v)?;
	let start_year = optional_start_year(v)?;
	let (entity, _) = state.require_entity(user, id, RoleLevel::Books).await?;
	let year = match start_year {
		Some(year) => year,
		None => {
			let kind = entity_kind(&entity)?;
			let pack = super::jurisdiction_of(&entity).map(|j| env.pack(j));
			summary::resolve_period(&entity, kind, pack.as_deref(), None, env.now())?.start_year
		}
	};
	let token = Payload {
		user: entity.owner_id,
		entity: entity.id,
		start_year: year,
		expires_at: env.now() + Duration::minutes(LINK_TTL_MINUTES),
	}
	.mint(&signing_key(state));
	Ok(json!(format!(
		"{}/tax/export/{token}.zip",
		state.public_origin.trim_end_matches('/')
	)))
}

/// `GET /tax/export/{token}`: the ZIP, or a bare 404 for every refusal so a
/// probe learns nothing about which check failed.
pub async fn download(State(state): State<BackendState>, Path(token): Path<String>) -> Response {
	download_with(&state, &TaxEnv::default(), &token).await
}

pub(super) async fn download_with(state: &BackendState, env: &TaxEnv, raw: &str) -> Response {
	match build_download(state, env, raw).await {
		Some((bytes, filename)) => {
			let mut response = Response::new(Body::from(bytes));
			let headers = response.headers_mut();
			headers.insert(
				header::CONTENT_TYPE,
				HeaderValue::from_static("application/zip"),
			);
			if let Ok(value) =
				HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
			{
				headers.insert(header::CONTENT_DISPOSITION, value);
			}
			headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
			response
		}
		None => {
			let mut response = Response::new(Body::from("Not found"));
			*response.status_mut() = StatusCode::NOT_FOUND;
			response
				.headers_mut()
				.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
			response
		}
	}
}

async fn build_download(
	state: &BackendState,
	env: &TaxEnv,
	raw: &str,
) -> Option<(Vec<u8>, String)> {
	let token = raw.strip_suffix(".zip").unwrap_or(raw);
	if token.is_empty() {
		return None;
	}
	let payload = Payload::verify(token, &signing_key(state), env.now())?;
	let entity = Entity::query()
		.filter(|e| e.id.eq(payload.entity))
		.first(&state.db)
		.await
		.ok()??;
	if entity.owner_id != payload.user {
		return None;
	}
	let computation = summary::compute(state, env, payload.entity, Some(payload.start_year))
		.await
		.ok()?;
	let filename = format!("openbudget-tax-{}.zip", computation.period.start_year);
	Some((archive(&computation), filename))
}

fn signing_key(state: &BackendState) -> [u8; 32] {
	let mut mac =
		HmacSha256::new_from_slice(&*state.signing_key).expect("HMAC accepts any key size");
	mac.update(KEY_CONTEXT);
	mac.finalize().into_bytes().into()
}

/// The signed fields: 16 bytes owner, 16 bytes entity, big-endian i32 year
/// and big-endian i64 expiry in epoch milliseconds.
#[derive(Debug, PartialEq, Eq)]
struct Payload {
	user: Id<AuthAccount>,
	entity: Id<Entity>,
	start_year: i32,
	expires_at: DateTime<Utc>,
}

impl Payload {
	fn encode(&self) -> [u8; 44] {
		let mut bytes = [0u8; 44];
		bytes[..16].copy_from_slice(self.user.uuid().as_bytes());
		bytes[16..32].copy_from_slice(self.entity.uuid().as_bytes());
		bytes[32..36].copy_from_slice(&self.start_year.to_be_bytes());
		bytes[36..].copy_from_slice(&self.expires_at.timestamp_millis().to_be_bytes());
		bytes
	}

	fn decode(bytes: &[u8]) -> Option<Self> {
		if bytes.len() != 44 {
			return None;
		}
		let year = i32::from_be_bytes(bytes[32..36].try_into().ok()?);
		let millis = i64::from_be_bytes(bytes[36..44].try_into().ok()?);
		Some(Self {
			user: Id::from_uuid(Uuid::from_slice(&bytes[..16]).ok()?),
			entity: Id::from_uuid(Uuid::from_slice(&bytes[16..32]).ok()?),
			start_year: year,
			expires_at: DateTime::from_timestamp_millis(millis)?,
		})
	}

	fn mint(&self, key: &[u8; 32]) -> String {
		let bytes = self.encode();
		let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key size");
		mac.update(&bytes);
		format!(
			"{}.{}",
			URL_SAFE_NO_PAD.encode(bytes),
			URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
		)
	}

	/// The payload, when the signature matches in constant time and the link
	/// has not expired.
	fn verify(token: &str, key: &[u8; 32], now: DateTime<Utc>) -> Option<Self> {
		let (body, signature) = token.split_once('.')?;
		if signature.contains('.') {
			return None;
		}
		let bytes = decode_part(body)?;
		let signature = decode_part(signature)?;
		let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key size");
		mac.update(&bytes);
		mac.verify_slice(&signature).ok()?;
		let payload = Self::decode(&bytes)?;
		(now <= payload.expires_at).then_some(payload)
	}
}

/// Accepts the unpadded form and the padded form a URL-safe encoder may emit.
fn decode_part(part: &str) -> Option<Vec<u8>> {
	URL_SAFE_NO_PAD.decode(part.trim_end_matches('=')).ok()
}

// ---- CSV ----

/// One CSV field. A text that a spreadsheet would run as a formula gets a
/// leading apostrophe unless it is a plain number.
fn csv_field(text: &str) -> String {
	let starts_like_formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
	let mut text = if starts_like_formula && !plain_number(text) {
		format!("'{text}")
	} else {
		text.to_owned()
	};
	if text.contains([',', '"', '\n', '\r']) {
		text = format!("\"{}\"", text.replace('"', "\"\""));
	}
	text
}

/// `^-?\d+(\.\d+)?$`
fn plain_number(text: &str) -> bool {
	let body = text.strip_prefix('-').unwrap_or(text);
	let (whole, fraction) = match body.split_once('.') {
		Some((whole, fraction)) => (whole, Some(fraction)),
		None => (body, None),
	};
	let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
	digits(whole) && fraction.is_none_or(digits)
}

fn csv_row<S: AsRef<str>>(fields: &[S]) -> String {
	let mut row = fields
		.iter()
		.map(|f| csv_field(f.as_ref()))
		.collect::<Vec<_>>()
		.join(",");
	row.push_str("\r\n");
	row
}

/// Integer minor units as a decimal string at `exponent`; never a float.
fn minor_to_decimal(minor: i64, exponent: u32) -> String {
	let sign = if minor < 0 { "-" } else { "" };
	let digits = format!(
		"{:0>width$}",
		minor.unsigned_abs(),
		width = exponent as usize + 1
	);
	if exponent == 0 {
		return format!("{sign}{digits}");
	}
	let cut = digits.len() - exponent as usize;
	format!("{sign}{}.{}", &digits[..cut], &digits[cut..])
}

fn exponent(code: &str) -> u32 {
	openbudget_money::currency_for_code(code).map_or(2, |c| u32::from(c.decimals))
}

/// `YYYY-MM-DD` of a view date.
fn date_of(value: &Value) -> String {
	value
		.as_str()
		.map(|s| s.chars().take(10).collect())
		.unwrap_or_default()
}

fn iso_instant(value: &Value) -> String {
	value
		.as_str()
		.and_then(|s| DateTime::parse_from_rfc3339(s).ok())
		.map(|t| {
			t.with_timezone(&Utc)
				.format("%Y-%m-%dT%H:%M:%S%.3fZ")
				.to_string()
		})
		.unwrap_or_default()
}

fn percent(rate_per_million: Option<i64>) -> String {
	match rate_per_million {
		Some(rate) => format!("{}%", minor_to_decimal(rate, 4)),
		None => "unknown rate".into(),
	}
}

fn text(value: &Value) -> String {
	match value {
		Value::Null => String::new(),
		Value::String(s) => s.clone(),
		other => other.to_string(),
	}
}

/// The names of the other countries the budget pays tax in, which these
/// figures leave out; empty when there are none.
fn other_countries(view: &Value) -> String {
	view["otherTaxCountries"]
		.as_array()
		.map(|codes| {
			codes
				.iter()
				.map(|code| country_name(&text(code)))
				.collect::<Vec<_>>()
				.join(", ")
		})
		.unwrap_or_default()
}

fn summary_csv(view: &Value) -> String {
	let currency = text(&view["currencyCode"]);
	let exp = exponent(&currency);
	let money = |v: &Value| minor_to_decimal(v.as_i64().unwrap_or(0), exp);
	let mut out = csv_row(&[
		"section",
		"item",
		"category code",
		"label",
		"amount",
		"currency",
		"detail",
	]);
	let mut header = |item: &str, value: String| {
		out.push_str(&csv_row(&["header", item, "", "", "", "", &value]));
	};
	header("entity kind", text(&view["entityKind"]));
	header("country", text(&view["countryCode"]));
	let others = other_countries(view);
	if !others.is_empty() {
		header("other tax countries, not worked out", others);
	}
	header("summary currency", currency.clone());
	header("tax year", text(&view["yearLabel"]));
	header("year starting in", text(&view["startYear"]));
	header("period start", date_of(&view["yearStart"]));
	header("period end", date_of(&view["yearEnd"]));
	header("generated at", iso_instant(&view["generatedAt"]));
	header(
		"rules layer",
		if view["isUniversal"].as_bool() == Some(true) {
			"universal".into()
		} else {
			"rule pack".into()
		},
	);
	header("rules version", text(&view["rulesVersion"]));
	header("rules verified on", date_of(&view["rulesVerifiedOn"]));
	header(
		"rate sources used",
		view["rateSourcesUsed"]
			.as_array()
			.map(|a| a.iter().map(text).collect::<Vec<_>>().join(" "))
			.unwrap_or_default(),
	);
	header("uncategorised lines", text(&view["uncategorizedCount"]));
	header("disclaimer key", text(&view["disclaimerKey"]));
	for (section, key) in [
		("income totals", "incomeTotals"),
		("expense totals", "expenseTotals"),
		("relief totals", "reliefTotals"),
		("tax paid totals", "taxPaidTotals"),
	] {
		for row in view[key].as_array().into_iter().flatten() {
			let count = row["entryCount"].as_i64().unwrap_or(0);
			out.push_str(&csv_row(&[
				section.to_owned(),
				"total".into(),
				text(&row["categoryCode"]),
				text(&row["label"]),
				money(&row["totalMinor"]),
				currency.clone(),
				format!("{count} {}", if count == 1 { "line" } else { "lines" }),
			]));
		}
	}
	for (item, key) in [
		("income", "totalIncomeMinor"),
		("expenses", "totalExpenseMinor"),
		("reliefs", "totalReliefMinor"),
		("tax paid", "totalTaxPaidMinor"),
	] {
		out.push_str(&csv_row(&[
			"totals",
			item,
			"",
			"",
			&money(&view[key]),
			&currency,
			"",
		]));
	}
	let collected = view["salesTaxCollectedMinor"].as_i64().unwrap_or(0);
	let paid = view["salesTaxPaidMinor"].as_i64().unwrap_or(0);
	if collected != 0 || paid != 0 {
		let mut sales = |item: &str, collected: &Value, paid: &Value, detail: &str| {
			for (label, amount) in [("collected", collected), ("paid", paid)] {
				if !amount.is_null() {
					out.push_str(&csv_row(&[
						"sales tax",
						item,
						"",
						label,
						&money(amount),
						&currency,
						detail,
					]));
				}
			}
		};
		sales(
			"total",
			&view["salesTaxCollectedMinor"],
			&view["salesTaxPaidMinor"],
			"after business-use share",
		);
		for rate in view["salesTaxByRate"].as_array().into_iter().flatten() {
			sales(
				&percent(rate["ratePerMillion"].as_i64()),
				&rate["collectedMinor"],
				&rate["paidMinor"],
				"by the rate each line implies",
			);
		}
		for quarter in view["salesTaxByQuarter"].as_array().into_iter().flatten() {
			sales(
				&text(&quarter["label"]),
				&quarter["collectedMinor"],
				&quarter["paidMinor"],
				&format!(
					"{} to {}",
					date_of(&quarter["periodStart"]),
					date_of(&quarter["periodEnd"])
				),
			);
		}
	}
	for wallet in view["wallets"].as_array().into_iter().flatten() {
		let wallet_currency = text(&wallet["currencyCode"]);
		let wallet_exp = exponent(&wallet_currency);
		let count = wallet["transactionCount"].as_i64().unwrap_or(0);
		let detail = format!(
			"{count} {}, method {}",
			if count == 1 {
				"transaction"
			} else {
				"transactions"
			},
			text(&wallet["costBasisMethod"])
		);
		let name = match &wallet["label"] {
			Value::String(label) => label.clone(),
			_ => text(&wallet["walletId"]),
		};
		for (label, key) in [
			("proceeds", "proceedsMinor"),
			("cost", "costBasisMinor"),
			("gain or loss", "gainMinor"),
		] {
			out.push_str(&csv_row(&[
				"digital assets".to_owned(),
				name.clone(),
				String::new(),
				label.into(),
				minor_to_decimal(wallet[key].as_i64().unwrap_or(0), wallet_exp),
				wallet_currency.clone(),
				detail.clone(),
			]));
		}
		for caveat in wallet["caveats"].as_array().into_iter().flatten() {
			out.push_str(&csv_row(&[
				"digital assets",
				&name,
				"",
				"caveat",
				"",
				"",
				&text(caveat),
			]));
		}
	}
	for note in view["fxNotes"].as_array().into_iter().flatten() {
		let count = note["lineCount"].as_i64().unwrap_or(0);
		let detail = format!(
			"rate {} on {} from {}{}, {count} {}",
			text(&note["fxRate"]),
			date_of(&note["fxRateDate"]),
			text(&note["fxRateSource"]),
			if note["isStale"].as_bool() == Some(true) {
				", stale"
			} else {
				""
			},
			if count == 1 { "line" } else { "lines" },
		);
		out.push_str(&csv_row(&[
			"fx notes".to_owned(),
			text(&note["currencyCode"]),
			String::new(),
			"converted total".into(),
			money(&note["convertedMinor"]),
			currency.clone(),
			detail,
		]));
	}
	out
}

fn lines_csv(computation: &summary::Computation) -> String {
	let view = &computation.view;
	let exp = exponent(&computation.currency_code);
	let mut label_by_code = std::collections::HashMap::new();
	for key in [
		"incomeTotals",
		"expenseTotals",
		"reliefTotals",
		"taxPaidTotals",
	] {
		for total in view[key].as_array().into_iter().flatten() {
			label_by_code.insert(text(&total["categoryCode"]), text(&total["label"]));
		}
	}
	let entry_by_line: std::collections::HashMap<&str, &TaxEntry> = computation
		.entries
		.iter()
		.filter_map(|e| e.source_id.as_deref().map(|id| (id, e)))
		.collect();
	let mut out = csv_row(&[
		"date",
		"payee",
		"description",
		"amount",
		"currency",
		"base amount",
		"fx rate",
		"fx rate date",
		"fx rate source",
		"category code",
		"category label",
		"business use %",
		"sales tax",
		"envelope",
	]);
	let mut lines = computation.source_lines.values().collect::<Vec<_>>();
	lines.sort_by(|a, b| {
		a.date
			.cmp(&b.date)
			.then_with(|| a.id.to_string().cmp(&b.id.to_string()))
	});
	for line in lines {
		if line.is_transfer {
			continue;
		}
		let id = line.id.to_string();
		let amount = minor_to_decimal(line.amount_minor, exponent(&line.currency_code));
		let mut row = vec![
			iso_day(line.date),
			line.payee_name.clone().unwrap_or_default(),
			line.description.clone(),
			amount,
			line.currency_code.clone(),
			String::new(),
			String::new(),
			String::new(),
			String::new(),
			String::new(),
			String::new(),
			line.business_use_percent.map_or(100, i64::from).to_string(),
			String::new(),
			line.envelope_name.clone().unwrap_or_default(),
		];
		if let Some(entry) = entry_by_line.get(id.as_str()) {
			row[11] = entry.business_use_percent.to_string();
			if let Some(label) = label_by_code.get(&entry.category_code) {
				row[9] = entry.category_code.clone();
				row[10] = label.clone();
				row[5] = minor_to_decimal(entry.allowable_minor(), exp);
				row[12] = minor_to_decimal(entry.sales_tax_minor, exp);
				if let Some(quote) = computation.quotes.get(&id) {
					row[6] = quote.rate.clone();
					row[7] = iso_day(quote.rate_date);
					row[8] = quote.source.to_owned();
				}
			}
		}
		out.push_str(&csv_row(&row));
	}
	out
}

fn iso_day(day: NaiveDate) -> String {
	day.format("%Y-%m-%d").to_string()
}

fn readme(view: &Value) -> String {
	let verified = match date_of(&view["rulesVerifiedOn"]) {
		d if d.is_empty() => "an unknown date".to_owned(),
		d => d,
	};
	let rules = match &view["rulesVersion"] {
		Value::String(version) => format!(
			"The figures follow rule pack {version}, last checked against its sources on {verified}."
		),
		_ if text(&view["countryCode"]).is_empty() => {
			"Nobody has said where this budget pays tax yet, so this summary names no country's rules and comes from the universal layer.".to_owned()
		}
		_ => format!(
			"Your country has no detailed rule pack yet, so this summary comes from the universal layer. The country facts behind it were last checked against their sources on {verified}."
		),
	};
	let country = match (text(&view["countryCode"]), other_countries(view)) {
		(country, _) if country.is_empty() => "not said yet".to_owned(),
		(country, others) if others.is_empty() => country,
		(country, others) => {
			format!("{} only. Not worked out here: {others}", country_name(&country))
		}
	};
	let currency = text(&view["currencyCode"]);
	let exp = exponent(&currency);
	README
		.replace("{year_label}", &text(&view["yearLabel"]))
		.replace("{start}", &date_of(&view["yearStart"]))
		.replace("{end}", &date_of(&view["yearEnd"]))
		.replace("{country}", &country)
		.replace("{generated}", &iso_instant(&view["generatedAt"]))
		.replace("{currency}", &currency)
		.replace("{exponent}", &exp.to_string())
		.replace("{plural}", if exp == 1 { "" } else { "s" })
		.replace("{rules}", &rules)
}

fn archive(computation: &summary::Computation) -> Vec<u8> {
	zip(&[
		("summary.csv", summary_csv(&computation.view).into_bytes()),
		("lines.csv", lines_csv(computation).into_bytes()),
		("README.txt", readme(&computation.view).into_bytes()),
	])
}

// ---- ZIP ----

fn crc32(bytes: &[u8]) -> u32 {
	let mut crc = !0u32;
	for &byte in bytes {
		crc ^= u32::from(byte);
		for _ in 0..8 {
			crc = if crc & 1 == 1 {
				(crc >> 1) ^ 0xEDB8_8320
			} else {
				crc >> 1
			};
		}
	}
	!crc
}

/// An uncompressed (stored) ZIP archive. The files are small text, so
/// compression buys little and this keeps the format to one page of code.
fn zip(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
	// 1980-01-01 00:00 in DOS form: no wall-clock time leaks into the file.
	const DOS_TIME: u16 = 0;
	const DOS_DATE: u16 = (1 << 5) | 1;
	let mut out = Vec::new();
	let mut central = Vec::new();
	for (name, data) in files {
		let offset = out.len() as u32;
		let crc = crc32(data);
		let size = data.len() as u32;
		let name = name.as_bytes();
		out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
		out.extend_from_slice(&20u16.to_le_bytes());
		out.extend_from_slice(&0x0800u16.to_le_bytes());
		out.extend_from_slice(&0u16.to_le_bytes());
		out.extend_from_slice(&DOS_TIME.to_le_bytes());
		out.extend_from_slice(&DOS_DATE.to_le_bytes());
		out.extend_from_slice(&crc.to_le_bytes());
		out.extend_from_slice(&size.to_le_bytes());
		out.extend_from_slice(&size.to_le_bytes());
		out.extend_from_slice(&(name.len() as u16).to_le_bytes());
		out.extend_from_slice(&0u16.to_le_bytes());
		out.extend_from_slice(name);
		out.extend_from_slice(data);

		central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
		central.extend_from_slice(&20u16.to_le_bytes());
		central.extend_from_slice(&20u16.to_le_bytes());
		central.extend_from_slice(&0x0800u16.to_le_bytes());
		central.extend_from_slice(&0u16.to_le_bytes());
		central.extend_from_slice(&DOS_TIME.to_le_bytes());
		central.extend_from_slice(&DOS_DATE.to_le_bytes());
		central.extend_from_slice(&crc.to_le_bytes());
		central.extend_from_slice(&size.to_le_bytes());
		central.extend_from_slice(&size.to_le_bytes());
		central.extend_from_slice(&(name.len() as u16).to_le_bytes());
		central.extend_from_slice(&[0u8; 12]);
		central.extend_from_slice(&offset.to_le_bytes());
		central.extend_from_slice(name);
	}
	let central_offset = out.len() as u32;
	let central_size = central.len() as u32;
	out.extend_from_slice(&central);
	out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
	out.extend_from_slice(&[0u8; 4]);
	out.extend_from_slice(&(files.len() as u16).to_le_bytes());
	out.extend_from_slice(&(files.len() as u16).to_le_bytes());
	out.extend_from_slice(&central_size.to_le_bytes());
	out.extend_from_slice(&central_offset.to_le_bytes());
	out.extend_from_slice(&0u16.to_le_bytes());
	out
}

#[cfg(test)]
pub(super) mod testing {
	//! Hooks the tests use to mint tokens and read archives.
	use super::*;

	pub fn mint(
		state: &BackendState,
		user: User,
		entity: Id<Entity>,
		year: i32,
		expires_at: DateTime<Utc>,
	) -> String {
		Payload {
			user,
			entity,
			start_year: year,
			expires_at,
		}
		.mint(&signing_key(state))
	}

	pub fn verify(
		state: &BackendState,
		token: &str,
		now: DateTime<Utc>,
	) -> Option<(Id<Entity>, i32)> {
		Payload::verify(token, &signing_key(state), now).map(|p| (p.entity, p.start_year))
	}

	pub fn field(text: &str) -> String {
		csv_field(text)
	}

	pub fn decimal(minor: i64, exponent: u32) -> String {
		minor_to_decimal(minor, exponent)
	}

	/// The files of a stored ZIP, checked against their CRC.
	pub fn unzip(bytes: &[u8]) -> Vec<(String, String)> {
		let mut files = vec![];
		let mut at = 0;
		while bytes.len() >= at + 30 && bytes[at..at + 4] == 0x0403_4b50u32.to_le_bytes() {
			let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]) as usize;
			let u32_at = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
			let crc = u32_at(at + 14);
			let size = u32_at(at + 18) as usize;
			let name_len = u16_at(at + 26);
			let extra = u16_at(at + 28);
			let name = String::from_utf8(bytes[at + 30..at + 30 + name_len].to_vec()).unwrap();
			let start = at + 30 + name_len + extra;
			let data = &bytes[start..start + size];
			assert_eq!(crc32(data), crc, "{name}");
			files.push((name, String::from_utf8(data.to_vec()).unwrap()));
			at = start + size;
		}
		files
	}

	pub async fn download(state: &BackendState, env: &TaxEnv, token: &str) -> Response {
		download_with(state, env, token).await
	}
}
