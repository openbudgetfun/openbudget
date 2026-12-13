//! Historical observations only. No scanner, allowance or provider authority.
use super::*;
use chrono::{DateTime, Duration};
use num_bigint::BigUint;
use std::cmp::Reverse;

fn instant(value: &V) -> Result<DateTime<Utc>> {
	text(value)?.parse().map_err(|_| INVALID)
}

fn cursor(args: &V) -> Result<(Option<DateTime<Utc>>, usize)> {
	let before = (!args["before"].is_null())
		.then(|| instant(&args["before"]))
		.transpose()?;
	let limit = match &args["limit"] {
		V::Null => 100,
		n => n
			.as_u64()
			.filter(|n| (1..=200).contains(n))
			.ok_or(INVALID)?,
	};
	Ok((before, limit as usize))
}

// Recompute the historical mark in USD cents from decimal digits. A
// provider total that disagrees with its rounded display price needs review.
fn mark(h: &V) -> Result<Option<i64>> {
	let raw = text(&h["quantityRaw"])?;
	if raw.len() > 128 || !raw.bytes().all(|b| b.is_ascii_digit()) {
		return Err(INVALID);
	}
	let decimals = h["decimals"].as_u64().filter(|d| *d <= 36).ok_or(INVALID)?;
	if h["priceQuality"] == "unpriced" {
		return if h["valueMinor"].is_null() && h["unitPrice"].is_null() {
			Ok(None)
		} else {
			Err(CONFLICT)
		};
	}
	if h["priceCurrencyCode"] != "USD"
		|| !matches!(text(&h["priceQuality"])?, "live" | "derived" | "cached")
	{
		return Err(CONFLICT);
	}
	let (n, d) = rates::decimal(text(&h["unitPrice"])?)?;
	let d = d * BigUint::from(10u8).pow(decimals as u32);
	let qty = raw.parse::<BigUint>().map_err(|_| INVALID)?;
	let cents = (qty * n * 100u8 + (&d / 2u8)) / d;
	let expected = amount(&h["valueMinor"])?;
	if expected < 0 || cents != BigUint::from(expected as u64) {
		return Err(CONFLICT);
	}
	Ok(Some(expected))
}

fn fiscal_start(day: NaiveDate, month: u32, last: u32) -> Result<i32> {
	// Match the historical UTC date constructor, including leap-day overflow.
	if !(1..=31).contains(&last) {
		return Err(INVALID);
	}
	let end = |year| {
		NaiveDate::from_ymd_opt(year, month, 1)
			.and_then(|d| d.checked_add_signed(Duration::days(last as i64 - 1)))
			.ok_or(INVALID)
	};
	let year = day.year() + i32::from(day > end(day.year())?);
	Ok(end(year - 1)?.succ_opt().ok_or(INVALID)?.year())
}

impl Book {
	pub(super) fn archive(&self, m: &str, a: &V) -> Result<V> {
		if m == "list" {
			return self
				.list("wallet")
				.map(|w| self.wallet_header(w))
				.collect::<Result<Vec<_>>>()
				.map(V::Array);
		}
		if m == "getForAccount" {
			let account = self.get("account", &a["accountId"])?;
			return self
				.list("wallet")
				.find(|w| w["accountId"] == account["id"])
				.map(|w| self.wallet_header(w))
				.unwrap_or(Ok(V::Null));
		}
		let wallet = self.get("wallet", &a["walletId"])?;
		self.wallet_header(wallet)?;
		let children = |field: &str| -> Result<&Vec<V>> {
			let items = wallet[field].as_array().ok_or(CONFLICT)?;
			if items.iter().any(|v| {
				v["walletId"] != wallet["id"]
					|| v["network"] != wallet["network"]
					|| v.get("rawJson").is_some()
			}) {
				return Err(CONFLICT);
			}
			Ok(items)
		};
		match m {
			"listHoldings" => {
				let mut holdings = children("holdings")?.clone();
				let mut total = 0i128;
				for h in &holdings {
					let value = mark(h)?;
					match text(&h["spamVerdict"])? {
						"clean" | "allowedByUser" => total += i128::from(value.unwrap_or(0)),
						"suspected" | "hiddenByUser" => {}
						_ => return Err(CONFLICT),
					}
				}
				if safe(total)?
					!= amount(&self.get("account", &wallet["accountId"])?["balanceMinor"])?
				{
					return Err(CONFLICT);
				}
				holdings.sort_by_key(|h| {
					(
						Reverse(h["valueMinor"].as_i64()),
						h["assetId"].as_str().unwrap_or_default().to_owned(),
					)
				});
				Ok(holdings.into())
			}
			"listTransactions" => {
				let (before, limit) = cursor(a)?;
				let mut rows = Vec::new();
				for t in children("transactions")? {
					let at = (!t["occurredAt"].is_null())
						.then(|| instant(&t["occurredAt"]))
						.transpose()?;
					if before.is_some_and(|b| at.is_none_or(|d| d >= b)) {
						continue;
					}
					rows.push(((at, amount(&t["slot"])?, text(&t["signature"])?), t));
				}
				rows.sort_by_key(|(key, _)| Reverse(*key));
				Ok(V::Array(
					rows.into_iter()
						.take(limit)
						.map(|(_, t)| t.clone())
						.collect(),
				))
			}
			"listTaxYearSummaries" => {
				let zone: chrono_tz::Tz = text(&self.details["timeZone"])?
					.parse()
					.map_err(|_| INVALID)?;
				let mut sums = BTreeMap::new();
				for t in children("transactions")? {
					let fields = ["costBasisMinor", "proceedsMinor", "realizedPnlMinor"];
					if t["pnlCurrencyCode"].is_null()
						|| t["occurredAt"].is_null()
						|| fields.iter().all(|&k| t[k].is_null())
					{
						continue;
					}
					let date = instant(&t["occurredAt"])?.with_timezone(&zone).date_naive();
					let year = fiscal_start(
						date,
						amount(&self.details["fiscalYearEndMonth"])? as u32,
						amount(&self.details["fiscalYearEndDay"])? as u32,
					)?;
					let bucket = sums
						.entry((Reverse(year), text(&t["pnlCurrencyCode"])?))
						.or_insert([0i128; 4]);
					for (i, key) in fields.into_iter().enumerate() {
						if !t[key].is_null() {
							bucket[i] += i128::from(amount(&t[key])?);
						}
					}
					bucket[3] += 1;
				}
				let mut out = vec![];
				for ((Reverse(year), currency), [basis, proceeds, gain, count]) in sums {
					out.push(json!({"walletId":wallet["id"],"taxYear":year,"pnlCurrencyCode":currency,
                      "transactionCount":safe(count)?,"costBasisMinor":safe(basis)?,"proceedsMinor":safe(proceeds)?,"realizedPnlMinor":safe(gain)?}));
				}
				Ok(out.into())
			}
			_ => Err(UNSUPPORTED),
		}
	}
	fn wallet_header(&self, w: &V) -> Result<V> {
		let account = self.get("account", &w["accountId"])?;
		if w["archived"] != true
			|| w["entityId"] != json!(self.key)
			|| account["kind"] != "crypto"
			|| account["currencyCode"] != "USD"
			|| account["balanceSource"] != "valuations"
			|| account["onBudget"] != false
		{
			return Err(CONFLICT);
		}
		Ok(
			json!({"id":w["id"],"accountId":account["id"],"entityId":self.key,"archived":true,"address":"",
            "network":w["network"],"label":w["label"],"syncStatus":w["syncStatus"],"lastSyncedAt":w["lastSyncedAt"]}),
		)
	}
}

// A private history page, separate from the current subscription or allowance.
// No account selector is accepted. A UUID cursor also handles tied timestamps.
pub(super) async fn usage(tx: &Tx, user: Uuid, a: &V) -> Result<V> {
	if !a.as_object().is_some_and(|obj| {
		obj.keys()
			.all(|k| matches!(k.as_str(), "limit" | "afterId"))
	}) {
		return Err(INVALID);
	}
	let (_, limit) = cursor(a)?;
	let after = if a["afterId"].is_null() {
		String::new()
	} else {
		id(&a["afterId"])?.to_string()
	};
	let mut output = vec![];
	let mut total = [0i128; 4];
	let page = rows(
		tx,
		"SELECT id,payload FROM personal_records WHERE account_id=$1 AND kind='usageHistory'
        AND id::text > $2 ORDER BY id LIMIT $3",
		vec![
			Sql::Uuid(user),
			Sql::Text(after),
			Sql::Int(limit as i64 + 1),
		],
	)
	.await?;
	for row in page.iter().take(limit) {
		let record = decode(&row[1])?;
		if id(&record["userId"])? != user
			|| !matches!(row[0],Sql::Uuid(key) if Some(key)==id(&record["id"]).ok())
		{
			return Err(CONFLICT);
		}
		for (i, key) in [
			"promptTokens",
			"cachedTokens",
			"completionTokens",
			"costMicroUsd",
		]
		.into_iter()
		.enumerate()
		{
			let n = amount(&record[key])?;
			if n < 0 {
				return Err(CONFLICT);
			}
			total[i] += i128::from(n);
		}
		output.push(record);
	}
	let next = if page.len() > limit {
		output.last().ok_or(INTERNAL)?["id"].clone()
	} else {
		V::Null
	};
	Ok(
		json!({"records":output,"nextAfterId":next,"pageTotals":{"promptTokens":safe(total[0])?,
        "cachedTokens":safe(total[1])?,"completionTokens":safe(total[2])?,"costMicroUsd":safe(total[3])?}}),
	)
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn half_cent_counts_once_beyond_integer_precision() {
		let mut h = json!({"quantityRaw":"1234500000000000000000","decimals":20,"priceCurrencyCode":"USD",
            "unitPrice":"1","priceQuality":"cached","valueMinor":1235});
		assert_eq!(mark(&h), Ok(Some(1235)));
		h["quantityRaw"] = json!("1234499999999999999999");
		assert_eq!(mark(&h), Err(CONFLICT));
		h["valueMinor"] = json!(1234);
		assert_eq!(mark(&h), Ok(Some(1234)));
		h["decimals"] = json!(37);
		assert_eq!(mark(&h), Err(INVALID));
	}
	#[test]
	fn fiscal_start_is_inclusive() {
		let day = NaiveDate::from_ymd_opt(2026, 4, 5).unwrap();
		assert_eq!(fiscal_start(day, 4, 5), Ok(2025));
		assert_eq!(fiscal_start(day.succ_opt().unwrap(), 4, 5), Ok(2026));
		assert_eq!(fiscal_start(day, 12, 31), Ok(2026));
	}
}
