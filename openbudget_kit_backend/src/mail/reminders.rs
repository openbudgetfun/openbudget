//! Who OpenBudget writes to about an account.

use leptoskit_auth::Account as AuthAccount;
use leptoskit_auth::EmailAddress;
use openbudget_db::Db;
use openbudget_db::Id;

use super::valid_recipient;

/// The address OpenBudget writes to for an account: its primary confirmed
/// address, else its earliest confirmed one. `None` when it has no confirmed
/// address, so nothing is sent to an address nobody proved they read.
pub(crate) async fn recipient(db: &Db, account: Id<AuthAccount>) -> Option<String> {
	let mut rows = EmailAddress::query()
		.filter(|e| e.account_id.eq(account))
		.all(&db.system("openbudget-reminder-recipient"))
		.await
		.ok()?;
	rows.retain(|e| e.verified_at.is_some());
	rows.sort_by_key(|e| (!e.is_primary, e.created_at));
	let address: &str = rows.first()?.address.as_ref();
	let address = address.to_owned();
	valid_recipient(&address).then_some(address)
}
