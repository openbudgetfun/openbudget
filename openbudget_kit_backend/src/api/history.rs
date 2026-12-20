//! Native history reads. Keep provider payloads and sync state out of responses.
//! Wallet history reads live in `crate::wallets`.
use super::codec::ApiError;
use super::state::{BackendState, parse_id};
use leptoskit_auth::Account as User;
use openbudget_db::{AgentUsageRecord, Id};
use serde_json::{Value, json};

fn limit(args: &Value) -> Result<u64, ApiError> {
	if args["limit"].is_null() {
		return Ok(100);
	}
	args["limit"]
		.as_u64()
		.filter(|n| (1..=200).contains(n))
		.ok_or_else(|| ApiError::validation("Expected a limit from 1 to 200."))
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
