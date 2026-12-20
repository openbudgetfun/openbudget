use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use openbudget_db::Wallet;
use openbudget_db::WalletHolding;

use super::*;

pub(super) struct Holding {
	pub wallet: String,
	pub network: String,
	pub asset: String,
	pub symbol: Option<String>,
	pub name: Option<String>,
	pub code: &'static str,
	pub value: i64,
}

fn order(network: &str) -> usize {
	assets::CATALOG
		.iter()
		.position(|r| r.0 == network)
		.unwrap_or(usize::MAX)
}

#[derive(Default)]
struct Slice {
	key: String,
	symbol: Option<String>,
	name: Option<String>,
	asset: Option<String>,
	networks: BTreeMap<String, i64>,
	count: usize,
	value: i64,
}
impl Slice {
	fn new(h: &Holding, asset: bool) -> Self {
		if !asset {
			return Self {
				key: h.network.clone(),
				..Self::default()
			};
		}
		if let Some((_, _, symbol, name)) = assets::CATALOG
			.iter()
			.find(|r| r.0 == h.network && r.1 == h.asset)
		{
			return Self {
				key: format!("asset:{symbol}"),
				symbol: Some(symbol.to_string()),
				name: (h.asset != "native").then(|| name.to_string()),
				..Self::default()
			};
		}
		Self {
			key: format!("{}:{}", h.network, h.asset),
			symbol: h.symbol.clone(),
			name: h.name.clone(),
			asset: Some(h.asset.clone()),
			..Self::default()
		}
	}

	fn row(self, share: i64) -> Value {
		let mut networks: Vec<_> = self.networks.keys().collect();
		networks.sort_by_key(|n| (Reverse(self.networks[*n]), order(n)));
		json!({
			"key": self.key,
			"networks": networks,
			"symbol": self.symbol,
			"name": self.name,
			"assetId": self.asset,
			"holdingCount": self.count,
			"valueMinor": self.value,
			"shareBasisPoints": share,
			"isOther": self.key=="other",
		})
	}
}

// Largest remainders receive the leftover units. Stable ties preserve the
// input order both for wallet conversion and the final basis-point split.
fn apportion(total: i64, weights: &[i64]) -> Vec<i64> {
	let sum = weights.iter().map(|&w| i128::from(w)).sum::<i128>();
	if sum <= 0 || total <= 0 {
		return vec![0; weights.len()];
	}
	let product = |w: i64| i128::from(w) * i128::from(total);
	let mut parts: Vec<_> = weights.iter().map(|&w| (product(w) / sum) as i64).collect();
	let mut order: Vec<_> = (0..weights.len()).collect();
	order.sort_by_key(|&i| Reverse(product(weights[i]) % sum));
	let left = total - parts.iter().sum::<i64>();
	for i in order.into_iter().take(left as usize) {
		parts[i] += 1
	}
	parts
}

pub(super) fn build(
	holdings: &[Holding],
	asset: bool,
	mut convert: impl FnMut(&'static str, i64) -> Result<Option<i64>>,
) -> Result<Value> {
	let mut cells = BTreeMap::new();
	for h in holdings {
		if h.value < 0 {
			return Err(ApiError::validation("Negative crypto holding value"));
		}
		cells
			.entry((&h.wallet, h.code))
			.or_insert_with(Vec::new)
			.push(h);
	}
	let mut missing = BTreeSet::new();
	let mut groups = BTreeMap::new();
	for ((_, code), cell) in cells {
		let native = safe(
			cell.iter().map(|h| i128::from(h.value)).sum(),
			&format!("{code} crypto value"),
		)?;
		let Some(total) = convert(code, native)? else {
			missing.insert(code);
			continue;
		};
		let shares = apportion(total, &cell.iter().map(|h| h.value).collect::<Vec<_>>());
		for (h, n) in cell.into_iter().zip(shares) {
			let slice = Slice::new(h, asset);
			let row = groups.entry(slice.key.clone()).or_insert(slice);
			row.value = add(row.value, n, "Crypto row")?;
			row.count += 1;
			*row.networks.entry(h.network.clone()).or_default() += n;
		}
	}
	let mut rows: Vec<_> = groups.into_values().filter(|s| s.value > 0).collect();
	rows.sort_by_key(|s| Reverse(s.value));
	if asset && rows.len() > 8 {
		let mut other = Slice {
			key: "other".into(),
			..Slice::default()
		};
		for s in rows.drain(8..) {
			other.value = add(other.value, s.value, "Crypto row")?;
			other.count += s.count;
			for network in s.networks.into_keys() {
				other.networks.insert(network, 0);
			}
		}
		rows.push(other);
	}
	let total = safe(
		rows.iter().map(|s| i128::from(s.value)).sum(),
		"Crypto total",
	)?;
	let shares = apportion(10000, &rows.iter().map(|s| s.value).collect::<Vec<_>>());
	let rows: Vec<_> = rows
		.into_iter()
		.zip(shares)
		.map(|(s, n)| s.row(n))
		.collect();
	Ok(json!({
		"rows": rows,
		"totalMinor": total,
		"missingCurrencyCodes": missing,
		"isComplete": missing.is_empty(),
	}))
}

pub(super) async fn read(
	tx: &Tx,
	eid: Id<Entity>,
	args: &Value,
	report: &'static str,
	day: Day,
	now: Time,
) -> Result<Value> {
	let asset = match args["grouping"].as_str() {
		Some("byAsset") => true,
		Some("byChain") => false,
		_ => return Err(ApiError::validation("Invalid crypto breakdown grouping")),
	};
	let wallets = Wallet::query()
		.filter(|w| w.entity_id.eq(eid))
		.all(tx)
		.await?;
	let mut holdings = vec![];
	let mut codes = BTreeSet::from([report.to_owned()]);
	if !wallets.is_empty() {
		let ids = wallets.iter().map(|w| w.id).collect::<Vec<_>>();
		let mut rows = WalletHolding::query()
			.filter(|h| h.wallet_id.in_list(ids))
			.all(tx)
			.await?;
		rows.sort_by(|a, b| {
			(&a.network, &a.asset_id, a.id.uuid()).cmp(&(&b.network, &b.asset_id, b.id.uuid()))
		});
		for h in rows {
			if h.price_quality == "unpriced"
				|| !matches!(h.spam_verdict.as_str(), "clean" | "allowedByUser")
			{
				continue;
			}
			let (Some(value), Some(raw)) = (h.value_minor, h.price_currency_code) else {
				continue;
			};
			let code = currency(&raw)?.code;
			codes.insert(code.into());
			holdings.push(Holding {
				wallet: h.wallet_id.to_string(),
				network: h.network,
				asset: h.asset_id,
				symbol: h.symbol,
				name: h.name,
				code,
				value,
			});
		}
	}
	let rates = fx::Rates::load(tx, codes.into_iter().collect(), day, day).await?;
	let mut stale = false;
	let mut view = build(&holdings, asset, |code, n| {
		let Some(q) = rates.select(code, report, day, now) else {
			return Ok(None);
		};
		stale |= q.is_stale;
		q.convert(n, &format!("{code} crypto value")).map(Some)
	})?;
	view["hasStaleRates"] = json!(stale);
	view["currencyCode"] = json!(report);
	view["asOf"] = json!(day);
	view["grouping"] = args["grouping"].clone();
	view["walletCount"] = json!(wallets.len());
	Ok(view)
}
