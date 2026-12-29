//! Erasing one budget: the part of a deletion that is the same whether the
//! budget goes alone (`entity/delete`) or with its owner's account.
//!
//! The caller holds the budget's row lock (`FOR UPDATE`) in its own
//! transaction and calls [`revoke_after_commit`] once that transaction has
//! committed. Inside the transaction [`erase_budget`]:
//!
//! 1. queues a revocation for each linked bank item (the sealed token is
//!    kept only until the provider confirms the removal, and the hourly
//!    retry job takes over when the provider is down). A bank reached with a
//!    pasted token has nothing to revoke: its provider takes no such request,
//!    so the sealed address simply goes with the budget;
//! 2. removes the files the budget stored (receipts, invoice PDFs and
//!    logos), which no foreign key reaches;
//! 3. removes saved Money guide views of the budget, including those other
//!    members made, and unlinks any budget that pointed at it;
//! 4. deletes journals, then transactions, then the budget, whose foreign
//!    keys take everything else. Journal lines restrict the deletion of the
//!    ledger accounts they post to, so the journals go first.

use openbudget_db::AgentView;
use openbudget_db::Connection;
use openbudget_db::DbError;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Journal;
use openbudget_db::MonzoConnection;
use openbudget_db::PlaidConnection;
use openbudget_db::Statement;
use openbudget_db::Transaction;
use openbudget_db::Tx;
use openbudget_db::Value;

use crate::api::state::BackendState;

/// Path prefixes of the files a budget stores in `object_blob`, each
/// followed by the budget id. The rows that point at them cascade with the
/// budget; the files do not.
pub(crate) const FILE_PREFIXES: &[&str] = &["receipts", "invoice-logos", "invoices"];

/// What erasing one budget removed, for the after-commit work and counts.
#[derive(Default)]
pub(crate) struct BudgetErased {
	pub(crate) connections: Links,
	pub(crate) files: u64,
}

/// The bank links whose credentials wait to be ended at each provider.
#[derive(Default)]
pub(crate) struct Links {
	pub(crate) plaid: Vec<PlaidConnection>,
	pub(crate) monzo: Vec<Id<MonzoConnection>>,
}

impl Links {
	pub(crate) fn len(&self) -> usize {
		self.plaid.len() + self.monzo.len()
	}

	pub(crate) fn extend(&mut self, more: Self) {
		self.plaid.extend(more.plaid);
		self.monzo.extend(more.monzo);
	}
}

/// Erases `budget` inside `tx`. The caller holds the budget's row lock.
pub(crate) async fn erase_budget(tx: &Tx, budget: Id<Entity>) -> Result<BudgetErased, DbError> {
	// The sealed tokens are queued in this transaction and revoked only
	// after it commits: a rolled-back deletion never breaks a bank link.
	let connections = Links {
		plaid: crate::plaid::items_for_budgets(tx, &[budget]).await?,
		monzo: crate::monzo::enqueue_budget(tx, budget).await?,
	};

	let mut files = 0;
	for prefix in FILE_PREFIXES {
		files += tx
			.execute(Statement {
				sql: "DELETE FROM \"object_blob\" WHERE \"storage_path\" LIKE $1".to_owned(),
				args: vec![Value::Text(format!("{prefix}/{budget}/%"))],
			})
			.await?;
	}
	// The earlier schema cascaded these from the budget.
	AgentView::query()
		.filter(|v| v.entity_id.eq(Some(budget)))
		.delete(tx)
		.await?;
	Entity::update()
		.filter(|e| e.linked_personal_entity_id.eq(Some(budget)))
		.set(|e| e.linked_personal_entity_id, None)
		.run(tx)
		.await?;

	Journal::query()
		.filter(|j| j.entity_id.eq(budget))
		.delete(tx)
		.await?;
	Transaction::query()
		.filter(|t| t.entity_id.eq(budget))
		.delete(tx)
		.await?;
	Entity::query().filter(|e| e.id.eq(budget)).delete(tx).await?;

	Ok(BudgetErased { connections, files })
}

/// Disconnects the erased budgets' banks at the provider. Call it only after
/// the erasing transaction has committed.
pub(crate) async fn revoke_after_commit(state: &BackendState, connections: &Links) {
	crate::plaid::revoke_items(state, &connections.plaid).await;
	crate::monzo::after_commit(state, &connections.monzo).await;
}
