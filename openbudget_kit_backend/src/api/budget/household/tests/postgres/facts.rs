//! The kept month facts on PostgreSQL, where triggers note the months.

use super::super::super::facts::kept::tests::follow;
use super::super::super::facts::kept::tests::follow_overlapping_writers;
use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn kept_facts_equal_facts_added_up_from_nothing_after_any_write() {
	let (book, _) = book().await;
	follow(&book, 400).await;
	settle_balances(&book).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_write_that_commits_after_a_read_it_began_before_is_noticed() {
	let (book, _) = book().await;
	follow_overlapping_writers(&book, 40).await;
	settle_balances(&book).await;
}

/// The rows above are written without the register's bookkeeping, and other
/// cases on this database check the cached balance of every account in it.
async fn settle_balances(book: &Book) {
	let sql = r#"UPDATE account a
		SET balance_minor = COALESCE((SELECT SUM(t.amount_minor) FROM "transaction" t WHERE t.account_id = a.id), 0)
		WHERE a.entity_id IN (SELECT id FROM entity WHERE owner_id = $1)"#;
	let args = vec![Sql::Uuid(book.user.uuid())];
	book.state.db.execute(Statement { sql: sql.to_owned(), args }).await.unwrap();
}
