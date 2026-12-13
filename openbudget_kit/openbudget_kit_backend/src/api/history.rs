//! Native history reads. Keep provider payloads and sync state out of responses.
use super::codec::ApiError;
use super::state::{BackendState, RoleLevel, parse_id};
use leptoskit_auth::Account as User;
use openbudget_db::{Account, AgentUsageRecord, Id, Wallet, WalletHolding, WalletTransaction};
use serde_json::{Value, json};

pub(super) fn header(w: &Wallet) -> Value {
	json!({
		"id":w.id.to_string(), "entityId":w.entity_id.to_string(), "accountId":w.account_id.to_string(),
		"network":w.network, "address":w.address, "label":w.label, "syncStatus":w.sync_status,
		"lastSyncedAt":w.last_synced_at.map(|at|at.to_rfc3339())
	})
}

pub(super) async fn for_account(
	state: &BackendState,
	user: Id<User>,
	args: &Value,
) -> Result<Value, ApiError> {
	let id = parse_id::<Account>(args["accountId"].as_str().unwrap_or_default(), "accountId")?;
	let account = Account::query()
		.filter(|a| a.id.eq(id))
		.one(&state.db)
		.await?;
	state
		.require_entity(user, account.entity_id, RoleLevel::Viewer)
		.await?;
	let wallet = Wallet::query()
		.filter(|w| w.account_id.eq(id) & w.entity_id.eq(account.entity_id))
		.first(&state.db)
		.await?;
	Ok(wallet.as_ref().map(header).unwrap_or(Value::Null))
}

fn limit(args: &Value) -> Result<u64, ApiError> {
	if args["limit"].is_null() {
		return Ok(100);
	}
	args["limit"]
		.as_u64()
		.filter(|n| (1..=200).contains(n))
		.ok_or_else(|| ApiError::validation("Expected a limit from 1 to 200."))
}

pub(super) async fn wallet_rows(
	state: &BackendState,
	user: Id<User>,
	method: &str,
	args: &Value,
) -> Result<Value, ApiError> {
	let id = parse_id::<Wallet>(args["walletId"].as_str().unwrap_or_default(), "walletId")?;
	let wallet = Wallet::query()
		.filter(|w| w.id.eq(id))
		.one(&state.db)
		.await?;
	state
		.require_entity(user, wallet.entity_id, RoleLevel::Viewer)
		.await?;
	// The database has two separate foreign keys. Validate the pair before reading children.
	Account::query()
		.filter(|a| a.id.eq(wallet.account_id) & a.entity_id.eq(wallet.entity_id))
		.one(&state.db)
		.await?;
	if method == "listHoldings" {
		let mut rows = WalletHolding::query()
			.filter(|h| h.wallet_id.eq(id))
			.all(&state.db)
			.await?;
		rows.sort_by(|a, b| {
			b.value_minor
				.cmp(&a.value_minor)
				.then(a.asset_id.cmp(&b.asset_id))
				.then(a.position.cmp(&b.position))
		});
		let mut out = vec![];
		for h in rows {
			if !(0..=36).contains(&h.decimals)
				|| h.quantity_raw.is_empty()
				|| !h.quantity_raw.bytes().all(|c| c.is_ascii_digit())
			{
				return Err(ApiError::validation("Invalid stored holding quantity."));
			}
			out.push(json!({
                "id":h.id.to_string(),"walletId":id.to_string(),"network":h.network,"assetId":h.asset_id,
                "position":h.position,"symbol":h.symbol,"name":h.name,"decimals":h.decimals,
                "quantityRaw":h.quantity_raw,"isNft":h.is_nft,"spamVerdict":h.spam_verdict,
                "priceCurrencyCode":h.price_currency_code,"unitPrice":h.unit_price,"valueMinor":h.value_minor,
                "priceSource":h.price_source,"priceQuality":h.price_quality,"priceAsOf":h.price_as_of.map(|d|d.to_rfc3339()),
                "costBasisMinor":h.cost_basis_minor,"realizedPnlMinor":h.realized_pnl_minor
            }));
		}
		return Ok(Value::Array(out));
	}
	let size = limit(args)?;
	let mut query = WalletTransaction::query().filter(|t| t.wallet_id.eq(id));
	if !args["before"].is_null() {
		let at = super::budget::parse_timestamp(args["before"].as_str().unwrap_or_default())?;
		query = query.filter(|t| t.occurred_at.lt(Some(at)));
	}
	// A NULL timestamp sorts first under descending PostgreSQL order and last on SQLite.
	let mut rows = query
		.filter(|t| t.occurred_at.is_not_null())
		.order_by(|t| t.occurred_at.desc())
		.order_by(|t| t.slot.desc())
		.order_by(|t| t.signature.desc())
		.limit(size)
		.all(&state.db)
		.await?;
	if args["before"].is_null() && rows.len() < size as usize {
		rows.extend(
			WalletTransaction::query()
				.filter(|t| t.wallet_id.eq(id) & t.occurred_at.is_null())
				.order_by(|t| t.slot.desc())
				.order_by(|t| t.signature.desc())
				.limit(size - rows.len() as u64)
				.all(&state.db)
				.await?,
		);
	}
	Ok(Value::Array(rows.into_iter().map(|t|json!({
        "id":t.id.to_string(),"walletId":id.to_string(),"network":t.network,"signature":t.signature,
        "occurredAt":t.occurred_at.map(|at|at.to_rfc3339()),"slot":t.slot,"description":t.description,
        "txType":t.tx_type,"source":t.source,"category":t.category,"tags":t.tags.map(|tags|tags.0),"memo":t.memo,
        "costBasisMinor":t.cost_basis_minor,"proceedsMinor":t.proceeds_minor,"realizedPnlMinor":t.realized_pnl_minor,
        "pnlCurrencyCode":t.pnl_currency_code
    })).collect()))
}

pub(super) async fn usage(
	state: &BackendState,
	user: Id<User>,
	args: &Value,
) -> Result<Value, ApiError> {
	if !args
		.as_object()
		.is_some_and(|a| a.keys().all(|k| matches!(k.as_str(), "limit" | "afterId")))
	{
		return Err(ApiError::validation("Only limit and afterId are accepted."));
	}
	let size = limit(args)?;
	let mut query = AgentUsageRecord::query().filter(|r| r.user_id.eq(user));
	if !args["afterId"].is_null() {
		let after =
			parse_id::<AgentUsageRecord>(args["afterId"].as_str().unwrap_or_default(), "afterId")?;
		query = query.filter(|r| r.id.gt(after));
	}
	let rows = query
		.order_by(|r| r.id.asc())
		.limit(size + 1)
		.all(&state.db)
		.await?;
	let mut out = vec![];
	let mut sums = [0i64; 4];
	let mut next = None;
	for r in &rows[..rows.len().min(size as usize)] {
		for (total, value) in sums.iter_mut().zip([
			r.prompt_tokens,
			r.cached_tokens,
			r.completion_tokens,
			r.cost_micro_usd,
		]) {
			*total = total
				.checked_add(value)
				.filter(|t| value >= 0 && *t <= openbudget_money::MAX_SAFE_MINOR)
				.ok_or_else(|| ApiError::validation("Usage total outside the supported range."))?;
		}
		out.push(json!({"id":r.id.to_string(),"createdAt":r.created_at.to_rfc3339(),
            "model":r.model,"provider":r.provider,"promptTokens":r.prompt_tokens,
            "cachedTokens":r.cached_tokens,"completionTokens":r.completion_tokens,"costMicroUsd":r.cost_micro_usd}));
		if rows.len() > size as usize {
			next = Some(r.id.to_string());
		}
	}
	Ok(
		json!({"records":out,"nextAfterId":next,"pageTotals":{"promptTokens":sums[0],
        "cachedTokens":sums[1],"completionTokens":sums[2],"costMicroUsd":sums[3]}}),
	)
}
