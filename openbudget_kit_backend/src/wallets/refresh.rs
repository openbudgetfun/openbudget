//! The hourly wallet refresh. A port of the earlier server's
//! `wallet_refresh_future_call.dart`.
//!
//! Each run reads the wallets that are due, oldest first and at most
//! [`Wallets::read_cap`] of them, and revalues every other wallet from one
//! shared price sweep, which calls no chain reader. Archived entities are
//! skipped.

use std::collections::HashMap;
use std::collections::HashSet;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use futures_util::FutureExt;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Wallet;
use openbudget_db::WalletHolding;

use super::network::Network;
use super::prices;
use super::service::Caller;
use super::service::PlanLookup;
use super::service::Wallets;
use super::vendor;

/// How often a free-plan wallet is read.
pub const FREE_READ_INTERVAL: chrono::Duration = chrono::Duration::hours(24);

/// How often a paid-plan wallet is read.
pub const PLUS_READ_INTERVAL: chrono::Duration = chrono::Duration::hours(6);

/// What one run did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefreshReport {
	pub reads: usize,
	pub revaluations: usize,
	pub processed: usize,
	pub skipped: usize,
}

/// The injected plan override. The refresh asks billing for each owner's
/// active plan; this lookup only adds to that, so tests can set a cadence
/// without writing entitlement rows.
pub fn default_plan_lookup() -> PlanLookup {
	Arc::new(|_| false)
}

/// Runs one refresh, counting vendor requests for the whole run.
pub async fn run(wallets: &Wallets) -> RefreshReport {
	vendor::track(&wallets.log, run_inner(wallets)).await
}

async fn run_inner(wallets: &Wallets) -> RefreshReport {
	let mut report = RefreshReport::default();
	let now = wallets.now();
	let db = &wallets.state.db;
	let Ok(mut all) = Wallet::query().all(db).await else {
		(wallets.log)("wallet.refresh could not list wallets");
		return report;
	};
	// Oldest read first; a wallet never read comes last, as Postgres sorts
	// NULL after every time in ascending order.
	all.sort_by(|a, b| {
		match (a.last_synced_at, b.last_synced_at) {
			(Some(a), Some(b)) => a.cmp(&b),
			(Some(_), None) => std::cmp::Ordering::Less,
			(None, Some(_)) => std::cmp::Ordering::Greater,
			(None, None) => std::cmp::Ordering::Equal,
		}
	});
	let entity_ids: Vec<Id<Entity>> = all
		.iter()
		.map(|w| w.entity_id)
		.collect::<HashSet<_>>()
		.into_iter()
		.collect();
	let entities: HashMap<Id<Entity>, Entity> = if entity_ids.is_empty() {
		HashMap::new()
	} else {
		match Entity::query()
			.filter(|e| e.id.in_list(entity_ids))
			.all(db)
			.await
		{
			Ok(rows) => rows.into_iter().map(|e| (e.id, e)).collect(),
			Err(_) => {
				(wallets.log)("wallet.refresh could not load entities");
				return report;
			}
		}
	};
	// A billing read that fails leaves the owner on the free cadence, which
	// reads less often and so never spends more provider quota.
	let mut paid = HashSet::new();
	for owner in entities
		.values()
		.filter(|e| e.archived_at.is_none())
		.map(|e| e.owner_id)
		.collect::<HashSet<_>>()
	{
		if matches!(
			crate::billing::active_for(db, owner, now).await,
			Ok(Some(_))
		) {
			paid.insert(owner);
		}
	}
	let mut due: Vec<Id<Wallet>> = Vec::new();
	for wallet in &all {
		let Some(entity) = entities.get(&wallet.entity_id) else {
			continue;
		};
		if entity.archived_at.is_some() {
			continue;
		}
		let interval =
			if paid.contains(&entity.owner_id) || (wallets.has_paid_plan)(entity.owner_id) {
				PLUS_READ_INTERVAL
			} else {
				FREE_READ_INTERVAL
			};
		if wallet
			.last_synced_at
			.is_none_or(|last| now - last >= interval)
		{
			due.push(wallet.id);
		}
	}
	let to_read: HashSet<Id<Wallet>> = due.into_iter().take(wallets.read_cap).collect();
	let revalued: Vec<Id<Wallet>> = all
		.iter()
		.map(|w| w.id)
		.filter(|id| !to_read.contains(id))
		.collect();
	let sweep_holdings = if revalued.is_empty() {
		Vec::new()
	} else {
		let Ok(holdings) = WalletHolding::query()
			.filter(|h| h.wallet_id.in_list(revalued))
			.all(db)
			.await
		else {
			(wallets.log)("wallet.refresh could not load holdings");
			return report;
		};
		holdings
	};
	let mut keys: Vec<(Network, String)> = Vec::new();
	for holding in &sweep_holdings {
		if let Some(network) = Network::from_name(&holding.network) {
			let key = (network, holding.asset_id.clone());
			if !keys.contains(&key) {
				keys.push(key);
			}
		}
	}
	let sweep = if keys.is_empty() {
		HashMap::new()
	} else {
		let coingecko = prices::CoinGeckoKeys::from_settings(&*wallets.settings);
		let mut warnings = Vec::new();
		let Ok(prices) =
			prices::resolve_with_warnings(db, &*wallets.http, &coingecko, keys, now, &mut warnings)
				.await
		else {
			(wallets.log)("wallet.refresh could not load prices");
			return report;
		};
		if !warnings.is_empty() && prices.values().any(Option::is_none) {
			(wallets.log)("wallet.refresh price sweep incomplete");
			return report;
		}
		prices
	};
	for wallet in &all {
		let Some(entity) = entities.get(&wallet.entity_id) else {
			report.skipped += 1;
			continue;
		};
		if entity.archived_at.is_some() {
			report.skipped += 1;
			continue;
		}
		let outcome = AssertUnwindSafe(async {
			if to_read.contains(&wallet.id) {
				wallets
					.sync(Caller::System, wallet.id, true)
					.await
					.map(|_| report.reads += 1)
			} else {
				wallets
					.revalue(Caller::System, wallet.id, Some(&sweep))
					.await
					.map(|()| report.revaluations += 1)
			}
		})
		.catch_unwind()
		.await;
		let Ok(outcome) = outcome else {
			wallets
				.mark_failed(
					wallet.id,
					now,
					super::service::GENERIC_FAILURE,
					&[],
					&Default::default(),
				)
				.await;
			(wallets.log)("wallet.refresh wallet read failed");
			report.skipped += 1;
			continue;
		};
		match outcome {
			Ok(()) => report.processed += 1,
			Err(error) => {
				(wallets.log)(&format!(
					"wallet.refresh failed wallet={} code={}",
					wallet.id, error.code
				));
				report.skipped += 1;
			}
		}
	}
	report
}
