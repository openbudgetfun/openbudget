//! Ports `settings/account_deletion_test` (9 tests) and adds the native
//! guarantees: one transaction, retries, shared budgets and stored files.

use std::sync::Arc;
use std::sync::Mutex;

use axum::http::StatusCode;
use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Account;
use openbudget_db::AgentConversation;
use openbudget_db::AgentMessage;
use openbudget_db::AgentView;
use openbudget_db::Entitlement;
use openbudget_db::Entity;
use openbudget_db::EntityInvite;
use openbudget_db::EntityMember;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::Journal;
use openbudget_db::JournalLine;
use openbudget_db::LedgerAccount;
use openbudget_db::NewAgentConversation;
use openbudget_db::NewAgentMessage;
use openbudget_db::NewAgentView;
use openbudget_db::NewEntityInvite;
use openbudget_db::NewEntityMember;
use openbudget_db::NewJournal;
use openbudget_db::NewJournalLine;
use openbudget_db::NewObjectBlob;
use openbudget_db::NewPlaidConnection;
use openbudget_db::NewWallet;
use openbudget_db::ObjectBlob;
use openbudget_db::PlaidConnection;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::UserSettings;
use openbudget_db::Wallet;
use serde_json::Value;
use serde_json::json;

use super::*;
use crate::api::lifecycle::deletion::RENEWING_SUBSCRIPTION;
use crate::billing::EntitlementSource;
use crate::billing::EntitlementStatus;
use crate::billing::SubscriptionUpdate;

/// A local Plaid stand-in that records the body of each `/item/remove`.
async fn plaid_server() -> (String, Arc<Mutex<Vec<String>>>) {
	let removals = Arc::new(Mutex::new(Vec::new()));
	let seen = removals.clone();
	let app = axum::Router::new().route(
		"/item/remove",
		axum::routing::post(move |body: String| {
			let seen = seen.clone();
			async move {
				seen.lock().unwrap().push(body);
				axum::Json(json!({}))
			}
		}),
	);
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let address = listener.local_addr().unwrap();
	tokio::spawn(async move {
		axum::serve(listener, app).await.unwrap();
	});
	(format!("http://{address}"), removals)
}

/// A state whose Plaid settings point at `base`.
async fn plaid_state(base: String) -> BackendState {
	let db = openbudget_db::open_in_memory().await.unwrap();
	state_in(db, move |name| match name {
		"PLAID_CLIENT_ID" => Some("test-client".into()),
		"PLAID_SECRET" => Some("test-secret".into()),
		"PLAID_BASE_URL" => Some(base.clone()),
		"PLAID_TOKEN_ENCRYPTION_KEY" => Some(PLAID_KEY.into()),
		_ => None,
	})
}

/// The earlier `createBook` also inserted a Plaid item with placeholder
/// credentials.
async fn book_with_link(state: &BackendState, person: &Person, name: &str, kind: &str) -> Value {
	let entity = create_book(state, person, name, kind).await;
	NewPlaidConnection {
		entity_id: id_of(&entity),
		plaid_item_id: format!("item-{}", uuid::Uuid::new_v4()),
		access_token_ciphertext: Some("ciphertext".into()),
		access_token_nonce: Some("nonce".into()),
		plaid_institution_id: None,
		institution_name: None,
		transactions_cursor: None,
		sync_status: "pending".into(),
		last_synced_at: None,
		last_sync_error: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	entity
}

/// A second Plaid item whose token the server can actually open.
async fn add_linked_item(state: &BackendState, entity: Id<Entity>, token: &str) -> PlaidConnection {
	let sealed = crate::secret_box::seal(token, PLAID_KEY).unwrap();
	NewPlaidConnection {
		entity_id: entity,
		plaid_item_id: "item-linked".into(),
		access_token_ciphertext: Some(sealed.ciphertext),
		access_token_nonce: Some(sealed.nonce),
		plaid_institution_id: None,
		institution_name: None,
		transactions_cursor: None,
		sync_status: "pending".into(),
		last_synced_at: None,
		last_sync_error: None,
	}
	.insert(&state.db)
	.await
	.unwrap()
}

async fn record_entitlement(state: &BackendState, user: Id<AuthAccount>, status: EntitlementStatus) {
	let now = Utc::now();
	crate::billing::record(
		&state.db,
		&SubscriptionUpdate {
			user_id: user,
			source: EntitlementSource::Stripe,
			external_id: format!("sub_{user}"),
			status,
			current_period_start: now - Duration::days(1),
			current_period_end: now + Duration::days(29),
			plan_id: None,
		},
	)
	.await
	.unwrap();
}

async fn delete(state: &BackendState, person: &Person) -> Result<Value, Refusal> {
	rpc(state, Some(&person.token), "settings", "deleteAccount", json!({})).await
}

async fn entity_list(state: &BackendState, person: &Person) -> Vec<String> {
	ok(rpc(state, Some(&person.token), "entity", "list", json!({})).await)
		.as_array()
		.unwrap()
		.iter()
		.map(|e| e["id"].as_str().unwrap().to_owned())
		.collect()
}

async fn accounts_in(state: &BackendState, entity: Id<Entity>) -> u64 {
	Account::query()
		.filter(|a| a.entity_id.eq(entity))
		.count(&state.db)
		.await
		.unwrap()
}

async fn connections_in(state: &BackendState, entity: Id<Entity>) -> u64 {
	PlaidConnection::query()
		.filter(|p| p.entity_id.eq(entity))
		.count(&state.db)
		.await
		.unwrap()
}

// ---- when the user has data and no renewing subscription ----

#[tokio::test]
async fn then_their_entities_rows_and_auth_user_are_removed() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	let other = sign_up(&state).await;
	let mine = book_with_link(&state, &owner, "Mine", "individual").await;
	book_with_link(&state, &owner, "Business", "individual").await;
	let theirs = book_with_link(&state, &other, "Theirs", "individual").await;
	ok(rpc(
		&state,
		Some(&owner.token),
		"settings",
		"setReportingCurrency",
		json!({"currencyCode": "USD"}),
	)
	.await);

	assert_eq!(ok(delete(&state, &owner).await), Value::Null);

	assert_eq!(
		Entity::query()
			.filter(|e| e.owner_id.eq(owner.user))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(accounts_in(&state, id_of(&mine)).await, 0);
	assert_eq!(connections_in(&state, id_of(&mine)).await, 0);
	assert_eq!(
		UserSettings::query()
			.filter(|s| s.user_id.eq(owner.user))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert!(!account_exists(&state, owner.user).await);

	// Another user's books are untouched.
	assert!(account_exists(&state, other.user).await);
	assert_eq!(
		entity_list(&state, &other).await,
		vec![theirs["id"].as_str().unwrap().to_owned()]
	);
	assert_eq!(accounts_in(&state, id_of(&theirs)).await, 1);
}

#[tokio::test]
async fn then_transactions_journals_wallets_and_conversations_go_too() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	let mine = book_with_link(&state, &owner, "Mine", "company").await;
	let mine_id: Id<Entity> = id_of(&mine);
	ok(rpc(
		&state,
		Some(&owner.token),
		"ledger",
		"enableLedger",
		json!({"entityId": mine_id}),
	)
	.await);

	// seedActivity: a transaction with an envelope line and a ledger line,
	// a posted journal and its reversal, a wallet, and a conversation.
	let account = Account::query()
		.filter(|a| a.entity_id.eq(mine_id))
		.first(&state.db)
		.await
		.unwrap()
		.expect("The book should have a checking account.");
	let envelope = Envelope::query()
		.filter(|e| e.entity_id.eq(mine_id))
		.first(&state.db)
		.await
		.unwrap()
		.expect("The book should have an envelope.");
	let chart = ok(rpc(
		&state,
		Some(&owner.token),
		"ledger",
		"listAccounts",
		json!({"entityId": mine_id, "includeArchived": false}),
	)
	.await);
	let ledger_account: Id<LedgerAccount> = chart
		.as_array()
		.unwrap()
		.iter()
		.map(id_of::<LedgerAccount>)
		.find(|id| Some(id.uuid()) != account.ledger_account_id)
		.unwrap();
	ok(rpc(
		&state,
		Some(&owner.token),
		"transaction",
		"create",
		json!({"input": {
			"accountId": account.id,
			"date": "2026-06-10",
			"amountMinor": -4500,
			"description": "Groceries",
			"lines": [
				{"amountMinor": -3000, "envelopeId": envelope.id},
				{"amountMinor": -1500, "ledgerAccountId": ledger_account},
			],
		}}),
	)
	.await);
	let transaction = Transaction::query()
		.filter(|t| t.entity_id.eq(mine_id) & t.description.eq("Groceries".to_owned()))
		.first(&state.db)
		.await
		.unwrap()
		.expect("transaction");

	let day = |d: u32| {
		chrono::NaiveDate::from_ymd_opt(2026, 6, d)
			.unwrap()
			.and_hms_opt(0, 0, 0)
			.unwrap()
			.and_utc()
	};
	let posted = NewJournal {
		entity_id: mine_id,
		date: day(11),
		reference: "JB-test".into(),
		narration: None,
		status: "posted".into(),
		source: "manual".into(),
		source_transaction_id: None,
		source_revision: None,
		posted_at: Some(day(11)),
		posted_by: Some(owner.user),
		reversal_of_journal_id: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	let line = |journal: Id<Journal>, date, debit: i64, credit: i64| NewJournalLine {
		journal_id: journal,
		ledger_account_id: ledger_account,
		description: None,
		line_number: 0,
		debit_minor: debit,
		credit_minor: credit,
		currency_code: "GBP".into(),
		base_debit_minor: debit,
		base_credit_minor: credit,
		fx_rate: "1".into(),
		fx_rate_date: date,
		fx_rate_source: "identity".into(),
		tax_code: None,
	};
	line(posted.id, day(11), 4500, 0).insert(&state.db).await.unwrap();
	let reversal = NewJournal {
		entity_id: mine_id,
		date: day(12),
		reference: "JB-test-reversal".into(),
		narration: None,
		status: "posted".into(),
		source: "reversal".into(),
		source_transaction_id: None,
		source_revision: None,
		posted_at: Some(day(12)),
		posted_by: Some(owner.user),
		reversal_of_journal_id: Some(posted.id),
	}
	.insert(&state.db)
	.await
	.unwrap();
	line(reversal.id, day(12), 0, 4500).insert(&state.db).await.unwrap();

	let crypto = ok(rpc(
		&state,
		Some(&owner.token),
		"account",
		"create",
		json!({
			"entityId": mine_id,
			"name": "Solana",
			"kind": "crypto",
			"currencyCode": "GBP",
			"balanceSource": "valuations",
			"onBudget": false,
		}),
	)
	.await);
	let wallet = NewWallet {
		entity_id: mine_id,
		account_id: id_of(&crypto),
		network: "solanaMainnet".into(),
		address: "So11111111111111111111111111111111111111112".into(),
		scan_networks: None,
		descriptor_ciphertext: None,
		descriptor_nonce: None,
		label: None,
		last_signature: None,
		sync_status: "pending".into(),
		last_synced_at: None,
		last_sync_error: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	let conversation = NewAgentConversation {
		user_id: owner.user,
		entity_id: mine_id,
		title: "Where can I cut spending?".into(),
	}
	.insert(&state.db)
	.await
	.unwrap();
	NewAgentMessage {
		conversation_id: conversation.id,
		role: "user".into(),
		content: "Where can I cut spending?".into(),
		tool_calls_json: None,
		tool_call_id: None,
		citations_json: None,
		touches_tax_or_investment: false,
	}
	.insert(&state.db)
	.await
	.unwrap();

	let lines_of = |id: Id<Transaction>| {
		let db = state.db.clone();
		async move {
			TransactionLine::query()
				.filter(|l| l.transaction_id.eq(id))
				.count(&db)
				.await
				.unwrap()
		}
	};
	let journal_lines = |id: Id<Journal>| {
		let db = state.db.clone();
		async move {
			JournalLine::query()
				.filter(|l| l.journal_id.eq(id))
				.count(&db)
				.await
				.unwrap()
		}
	};
	let messages = || {
		let db = state.db.clone();
		async move {
			AgentMessage::query()
				.filter(|m| m.conversation_id.eq(conversation.id))
				.count(&db)
				.await
				.unwrap()
		}
	};
	assert_eq!(lines_of(transaction.id).await, 2);
	assert_eq!(journal_lines(posted.id).await, 1);
	assert_eq!(messages().await, 1);

	ok(delete(&state, &owner).await);

	assert_eq!(
		Transaction::query()
			.filter(|t| t.entity_id.eq(mine_id))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(lines_of(transaction.id).await, 0);
	for journal in [posted.id, reversal.id] {
		assert_eq!(
			Journal::query()
				.filter(|j| j.id.eq(journal))
				.count(&state.db)
				.await
				.unwrap(),
			0
		);
		assert_eq!(journal_lines(journal).await, 0);
	}
	assert_eq!(
		Wallet::query()
			.filter(|w| w.id.eq(wallet.id))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(
		AgentConversation::query()
			.filter(|c| c.id.eq(conversation.id))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(messages().await, 0);
	assert_eq!(
		LedgerAccount::query()
			.filter(|l| l.entity_id.eq(mine_id))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
}

#[tokio::test]
async fn then_a_user_with_no_entities_is_still_removed() {
	let state = new_state().await;
	let owner = sign_up(&state).await;

	ok(delete(&state, &owner).await);

	assert!(!account_exists(&state, owner.user).await);
}

#[tokio::test]
async fn then_a_cancelled_plan_running_to_period_end_does_not_block() {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	book_with_link(&state, &owner, "Mine", "individual").await;
	record_entitlement(&state, owner.user, EntitlementStatus::Canceled).await;

	ok(delete(&state, &owner).await);

	assert!(!account_exists(&state, owner.user).await);
	assert_eq!(
		Entitlement::query()
			.filter(|e| e.user_id.eq(owner.user))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
}

// ---- when a linked bank account exists ----

#[tokio::test]
async fn then_the_plaid_item_is_removed_after_the_account_is_gone() {
	let (base, removals) = plaid_server().await;
	let state = plaid_state(base).await;
	let owner = sign_up(&state).await;
	let mine = book_with_link(&state, &owner, "Mine", "individual").await;
	let token = "access-sandbox-linked";
	add_linked_item(&state, id_of(&mine), token).await;

	ok(delete(&state, &owner).await);

	let removals = removals.lock().unwrap().clone();
	assert_eq!(removals.len(), 1);
	assert!(removals[0].contains(token));
	assert_eq!(connections_in(&state, id_of(&mine)).await, 0);
}

#[tokio::test]
async fn when_a_renewing_subscription_refuses_then_plaid_is_untouched() {
	let (base, removals) = plaid_server().await;
	let state = plaid_state(base).await;
	let owner = sign_up(&state).await;
	let mine = book_with_link(&state, &owner, "Mine", "individual").await;
	record_entitlement(&state, owner.user, EntitlementStatus::Active).await;
	add_linked_item(&state, id_of(&mine), "access-sandbox-linked").await;

	let refused = delete(&state, &owner).await.unwrap_err();
	assert_eq!(refused.code, VALIDATION);

	// The delete rolled back, so the bank link still works and no
	// /item/remove call went out.
	assert!(removals.lock().unwrap().is_empty());
	assert_eq!(connections_in(&state, id_of(&mine)).await, 2);
	assert!(
		ObjectBlob::query().all(&state.db).await.unwrap().is_empty(),
		"no revocation stays queued"
	);
}

async fn renewing_refuses_and_removes_nothing(status: EntitlementStatus) {
	let state = new_state().await;
	let owner = sign_up(&state).await;
	book_with_link(&state, &owner, "Mine", "individual").await;
	record_entitlement(&state, owner.user, status).await;

	let refused = delete(&state, &owner).await.unwrap_err();
	assert_eq!(refused.code, VALIDATION);
	assert_eq!(refused.message, RENEWING_SUBSCRIPTION);
	assert_eq!(
		refused.message,
		"Cancel your OpenBudget Plus subscription before deleting your account."
	);

	assert!(account_exists(&state, owner.user).await);
	assert_eq!(entity_list(&state, &owner).await.len(), 1);
}

#[tokio::test]
async fn when_a_active_subscription_renews_then_deletion_is_refused_and_nothing_is_removed() {
	renewing_refuses_and_removes_nothing(EntitlementStatus::Active).await;
}

#[tokio::test]
async fn when_a_past_due_subscription_renews_then_deletion_is_refused_and_nothing_is_removed() {
	renewing_refuses_and_removes_nothing(EntitlementStatus::PastDue).await;
}

#[tokio::test]
async fn when_the_caller_is_signed_out_then_it_is_rejected() {
	let state = new_state().await;
	let refused = rpc(&state, None, "settings", "deleteAccount", json!({}))
		.await
		.unwrap_err();
	assert_eq!(refused.code, AUTH_REQUIRED);
	assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
}

// ---- native guarantees ----

/// A budget owned by someone else that `person` belongs to as an editor,
/// invited by `person`'s own invitation.
async fn join(state: &BackendState, owner: &Person, member: &Person, name: &str) -> Value {
	let theirs = create_book(state, owner, name, "individual").await;
	NewEntityMember {
		entity_id: id_of(&theirs),
		user_id: member.user,
		role: "editor".into(),
		invited_by_id: Some(owner.user),
	}
	.insert(&state.db)
	.await
	.unwrap();
	theirs
}

#[tokio::test]
async fn a_shared_budget_the_person_owns_goes_and_their_memberships_elsewhere_end() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	let friend = sign_up(&state).await;

	// The leaver's own budget, shared with the friend.
	let mine = create_book(&state, &leaver, "Household", "individual").await;
	NewEntityMember {
		entity_id: id_of(&mine),
		user_id: friend.user,
		role: "editor".into(),
		invited_by_id: Some(leaver.user),
	}
	.insert(&state.db)
	.await
	.unwrap();
	// The friend's budget, where the leaver is an editor who wrote a
	// transaction, invited someone else and left a Money guide view.
	let theirs = join(&state, &friend, &leaver, "Friend's").await;
	let theirs_id: Id<Entity> = id_of(&theirs);
	let account = Account::query()
		.filter(|a| a.entity_id.eq(theirs_id))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();
	ok(rpc(
		&state,
		Some(&leaver.token),
		"transaction",
		"create",
		json!({"input": {
			"accountId": account.id,
			"date": "2026-06-10",
			"amountMinor": -1200,
			"description": "Shared shop",
			"lines": [{"amountMinor": -1200}],
		}}),
	)
	.await);
	let third = sign_up(&state).await;
	NewEntityMember {
		entity_id: theirs_id,
		user_id: third.user,
		role: "viewer".into(),
		invited_by_id: Some(leaver.user),
	}
	.insert(&state.db)
	.await
	.unwrap();
	let invite = NewEntityInvite {
		entity_id: theirs_id,
		email: None,
		role: "viewer".into(),
		token_hash: "hash".into(),
		invited_by_id: Some(leaver.user),
		expires_at: Utc::now() + Duration::days(7),
		accepted_at: Some(Utc::now()),
		accepted_by_id: Some(leaver.user),
		revoked_at: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	// Views that people made of the leaver's budget go with it; the friend's
	// own view of their own budget stays.
	let view = |user, entity| NewAgentView {
		user_id: user,
		entity_id: Some(entity),
		title: "Spending".into(),
		source: "test".into(),
		data_json: "{}".into(),
		app_name: None,
		expires_at: Utc::now() + Duration::days(30),
	};
	let friends_view_of_mine = view(friend.user, id_of(&mine)).insert(&state.db).await.unwrap();
	let friends_view_of_theirs = view(friend.user, theirs_id).insert(&state.db).await.unwrap();

	ok(delete(&state, &leaver).await);

	// The leaver's own budget is gone for everyone, as before.
	assert_eq!(
		Entity::query()
			.filter(|e| e.id.eq(id_of::<Entity>(&mine)))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(
		entity_list(&state, &friend).await,
		vec![theirs["id"].as_str().unwrap().to_owned()]
	);
	// Their membership elsewhere ends; the friend's data stays whole.
	assert_eq!(
		EntityMember::query()
			.filter(|m| m.user_id.eq(leaver.user))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(
		Transaction::query()
			.filter(|t| t.entity_id.eq(theirs_id) & t.description.eq("Shared shop".to_owned()))
			.count(&state.db)
			.await
			.unwrap(),
		1
	);
	assert_eq!(accounts_in(&state, theirs_id).await, 1);
	// No row the earlier schema cleared still names the leaver.
	let third_membership = EntityMember::query()
		.filter(|m| m.user_id.eq(third.user))
		.first(&state.db)
		.await
		.unwrap()
		.expect("the third person's membership stays");
	assert_eq!(third_membership.invited_by_id, None);
	let invite = EntityInvite::query()
		.filter(|i| i.id.eq(invite.id))
		.first(&state.db)
		.await
		.unwrap()
		.expect("the invitation stays with the friend's budget");
	assert_eq!(invite.invited_by_id, None);
	assert_eq!(invite.accepted_by_id, None);
	assert_eq!(
		AgentView::query()
			.filter(|v| v.id.eq(friends_view_of_mine.id))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(
		AgentView::query()
			.filter(|v| v.id.eq(friends_view_of_theirs.id))
			.count(&state.db)
			.await
			.unwrap(),
		1
	);
}

async fn put_file(state: &BackendState, path: &str) {
	NewObjectBlob {
		storage_path: path.to_owned(),
		content_type: "application/pdf".into(),
		sha256: "0".repeat(64),
		bytes: b"%PDF".to_vec(),
		expires_at: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
}

async fn file_exists(state: &BackendState, path: &str) -> bool {
	ObjectBlob::query()
		.filter(|b| b.storage_path.eq(path.to_owned()))
		.count(&state.db)
		.await
		.unwrap()
		> 0
}

#[tokio::test]
async fn stored_files_of_owned_budgets_go_and_other_budgets_files_stay() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	let other = sign_up(&state).await;
	let mine = create_book(&state, &leaver, "Mine", "individual").await;
	let theirs = join(&state, &other, &leaver, "Theirs").await;
	let (mine, theirs) = (mine["id"].as_str().unwrap(), theirs["id"].as_str().unwrap());
	let gone = [
		format!("receipts/{mine}/{}", uuid::Uuid::new_v4()),
		format!("invoice-logos/{mine}/{}", uuid::Uuid::new_v4()),
		format!("invoices/{mine}/{}/{}.pdf", uuid::Uuid::new_v4(), "a".repeat(64)),
	];
	let kept = [
		format!("receipts/{theirs}/{}", uuid::Uuid::new_v4()),
		format!("invoices/{theirs}/{}/{}.pdf", uuid::Uuid::new_v4(), "b".repeat(64)),
	];
	for path in gone.iter().chain(&kept) {
		put_file(&state, path).await;
	}

	ok(delete(&state, &leaver).await);

	for path in &gone {
		assert!(!file_exists(&state, path).await, "{path} should be deleted");
	}
	for path in &kept {
		assert!(file_exists(&state, path).await, "{path} belongs to another budget");
	}
}

#[tokio::test]
async fn a_failure_part_way_deletes_nothing_and_a_retry_finishes() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	let other = sign_up(&state).await;
	let mine = book_with_link(&state, &leaver, "Mine", "company").await;
	let mine_id: Id<Entity> = id_of(&mine);
	ok(rpc(
		&state,
		Some(&leaver.token),
		"ledger",
		"enableLedger",
		json!({"entityId": mine_id}),
	)
	.await);
	let receipt = format!("receipts/{mine_id}/{}", uuid::Uuid::new_v4());
	put_file(&state, &receipt).await;
	// A journal in someone else's budget posts to one of the leaver's ledger
	// accounts. Its line restricts that account's deletion, so the erasure
	// fails after it has already removed files, transactions and journals.
	let theirs = create_book(&state, &other, "Theirs", "individual").await;
	let mine_ledger = LedgerAccount::query()
		.filter(|l| l.entity_id.eq(mine_id))
		.first(&state.db)
		.await
		.unwrap()
		.unwrap();
	let now = Utc::now();
	let blocker = NewJournal {
		entity_id: id_of(&theirs),
		date: now,
		reference: "blocker".into(),
		narration: None,
		status: "draft".into(),
		source: "manual".into(),
		source_transaction_id: None,
		source_revision: None,
		posted_at: None,
		posted_by: None,
		reversal_of_journal_id: None,
	}
	.insert(&state.db)
	.await
	.unwrap();
	NewJournalLine {
		journal_id: blocker.id,
		ledger_account_id: mine_ledger.id,
		description: None,
		line_number: 0,
		debit_minor: 1,
		credit_minor: 0,
		currency_code: "GBP".into(),
		base_debit_minor: 1,
		base_credit_minor: 0,
		fx_rate: "1".into(),
		fx_rate_date: now,
		fx_rate_source: "identity".into(),
		tax_code: None,
	}
	.insert(&state.db)
	.await
	.unwrap();

	let refused = delete(&state, &leaver).await.unwrap_err();
	assert_eq!(refused.status, StatusCode::INTERNAL_SERVER_ERROR);

	// Nothing was deleted and the account still works.
	assert!(account_exists(&state, leaver.user).await);
	assert_eq!(entity_list(&state, &leaver).await.len(), 1);
	assert_eq!(accounts_in(&state, mine_id).await, 1);
	assert_eq!(connections_in(&state, mine_id).await, 1);
	assert!(file_exists(&state, &receipt).await);
	assert!(
		ObjectBlob::query()
			.filter(|b| b.content_type.eq("application/vnd.openbudget.plaid-revocation".to_owned()))
			.all(&state.db)
			.await
			.unwrap()
			.is_empty(),
		"no revocation is queued for a deletion that rolled back"
	);

	// With the obstacle gone, the same request finishes.
	Journal::query()
		.filter(|j| j.id.eq(blocker.id))
		.delete(&state.db)
		.await
		.unwrap();
	ok(delete(&state, &leaver).await);
	assert!(!account_exists(&state, leaver.user).await);
	assert!(!file_exists(&state, &receipt).await);
	assert_eq!(accounts_in(&state, mine_id).await, 0);
}

#[tokio::test]
async fn a_second_deletion_after_the_first_succeeds_too() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	create_book(&state, &leaver, "Mine", "individual").await;
	let headers = axum::http::HeaderMap::new();

	crate::api::lifecycle::deletion::delete_account(&state, leaver.user, &headers)
		.await
		.unwrap();
	// The second request authenticated before the first committed; it finds
	// the account gone and answers as if it had deleted it.
	crate::api::lifecycle::deletion::delete_account(&state, leaver.user, &headers)
		.await
		.unwrap();
	assert!(!account_exists(&state, leaver.user).await);
}

#[tokio::test]
async fn the_session_stops_working_at_once() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	// Warm the session cache.
	entity_list(&state, &leaver).await;

	ok(delete(&state, &leaver).await);

	let refused = rpc(&state, Some(&leaver.token), "entity", "list", json!({}))
		.await
		.unwrap_err();
	assert_eq!(refused.code, AUTH_REQUIRED);
}

#[tokio::test]
async fn the_library_route_stays_off_and_a_direct_deletion_runs_the_erasure() {
	let state = new_state().await;
	let leaver = sign_up(&state).await;
	let mine = create_book(&state, &leaver, "Mine", "individual").await;

	let (status, _, _) = {
		let response = crate::api::router::<()>(state.clone())
			.layer(state.auth.layer())
			.oneshot(
				axum::http::Request::post("/auth/account/delete")
					.header(axum::http::header::AUTHORIZATION, format!("Bearer {}", leaver.token))
					.header(axum::http::header::ACCEPT, "application/json")
					.body(axum::body::Body::empty())
					.unwrap(),
			)
			.await
			.unwrap();
		(response.status(), (), ())
	};
	assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
	assert!(account_exists(&state, leaver.user).await);

	state
		.auth
		.delete_account(leaver.user, &leptoskit_auth::RequestInfo::default())
		.await
		.unwrap();
	assert!(!account_exists(&state, leaver.user).await);
	assert_eq!(accounts_in(&state, id_of(&mine)).await, 0);
}
