//! Per-user preferences shared by every book, ported from the retired
//! `UserSettingsService`. Settings are created on first read with the
//! caller's first book's base currency (or USD), so a new user's combined
//! totals start in a currency they already use.
//!
//! `settings.deleteAccount` is deliberately not answered here: native
//! account deletion lives in `auth/account/delete`, which refuses while
//! other modules (Plaid revocation, renewing subscriptions) still need a
//! say. PARITY-SEAM: `settings.deleteAccount` until those guards land.

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Connection;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewUserSettings;
use openbudget_db::UserSettings;
use serde::Serialize;

use super::args::Args;
use super::entities::require_currency;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;

/// The settings wire shape.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SettingsWire {
	id: String,
	user_id: String,
	reporting_currency_code: String,
	private_guide: bool,
	updated_at: String,
}

fn wire(row: &UserSettings) -> SettingsWire {
	SettingsWire {
		id: row.id.to_string(),
		user_id: row.user_id.to_string(),
		reporting_currency_code: row.reporting_currency_code.clone(),
		private_guide: row.private_guide,
		updated_at: row.updated_at.to_rfc3339(),
	}
}

/// Loads the caller's settings, creating them on first use. Run it inside
/// a transaction: the advisory lock keeps two first reads from racing.
pub(super) async fn ensure(
	conn: &impl Connection,
	user_id: Id<AuthAccount>,
) -> Result<UserSettings, ApiError> {
	super::locks::advisory(conn, &format!("user-settings:{user_id}")).await?;
	if let Some(existing) = UserSettings::query()
		.filter(|s| s.user_id.eq(user_id))
		.first(conn)
		.await?
	{
		return Ok(existing);
	}
	let first = Entity::query()
		.filter(|e| e.owner_id.eq(user_id))
		.order_by(|e| e.created_at.asc())
		.first(conn)
		.await?;
	Ok(NewUserSettings {
		user_id,
		reporting_currency_code: first.map_or_else(|| "USD".to_owned(), |e| e.base_currency_code),
		private_guide: false,
	}
	.insert(conn)
	.await?)
}

/// The caller's reporting currency, initialised once from their first book
/// (or USD) and stored, as the earlier `UserSettingsService` did. Reports
/// call this so a combined total and `settings.get` always name the same
/// currency, even after the first book is deleted.
pub(in crate::api::budget) async fn reporting_currency(
	conn: &impl Connection,
	user_id: Id<AuthAccount>,
) -> Result<String, ApiError> {
	Ok(ensure(conn, user_id).await?.reporting_currency_code)
}

pub(super) async fn get(state: &BackendState, user_id: Id<AuthAccount>) -> Result<SettingsWire, ApiError> {
	let row = state
		.db
		.transaction(async |tx| ensure(tx, user_id).await)
		.await?;
	Ok(wire(&row))
}

pub(super) async fn set_reporting_currency(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<SettingsWire, ApiError> {
	let code = require_currency(args.str("currencyCode")?)?;
	let row = state
		.db
		.transaction(async |tx| {
			let mut row = ensure(tx, user_id).await?;
			row.reporting_currency_code = code;
			row.save(tx).await?;
			Ok::<_, ApiError>(row)
		})
		.await?;
	Ok(wire(&row))
}

/// Native extra the app uses: changes the reporting currency and the
/// private-guide switch together. Each field is optional.
pub(super) async fn update(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<SettingsWire, ApiError> {
	let code = args
		.opt_str("reportingCurrencyCode")?
		.map(require_currency)
		.transpose()?;
	let private_guide = args.opt_bool("privateGuide")?;
	// Turning privacy mode on here needs what its own switch needs, so the
	// ordinary guide never refuses someone who cannot use privacy mode.
	// Turning it off always works.
	if private_guide == Some(true) {
		crate::private_ai::service::may_enable(state, user_id).await?;
	}
	let row = state
		.db
		.transaction(async |tx| {
			let mut row = ensure(tx, user_id).await?;
			if let Some(code) = code {
				row.reporting_currency_code = code;
			}
			if let Some(private_guide) = private_guide {
				row.private_guide = private_guide;
			}
			row.save(tx).await?;
			Ok::<_, ApiError>(row)
		})
		.await?;
	Ok(wire(&row))
}
