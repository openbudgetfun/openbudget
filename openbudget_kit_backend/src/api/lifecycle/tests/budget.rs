//! `entity/delete` erases a budget the way account deletion does: one
//! transaction removes its rows, stored files, every member's saved views
//! of it and its bank links, and the links are revoked after the commit.
//! [`full_budget`] and [`assert_erased`] are shared with the PostgreSQL run.

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentView;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Id;
use openbudget_db::Journal;
use openbudget_db::JournalLine;
use openbudget_db::LedgerAccount;
use openbudget_db::NewAgentView;
use openbudget_db::NewEntityMember;
use openbudget_db::NewObjectBlob;
use openbudget_db::ObjectBlob;
use openbudget_db::PlaidConnection;
use serde_json::Value;
use serde_json::json;

use super::*;

/// A budget with books on and a posted journal, a receipt, an invoice PDF
/// and logo, a linked bank item, and a saved view of it by another member;
/// plus what must survive: that member's view of their own budget and a
/// file of their budget.
pub(super) struct Full {
	pub budget: Id<Entity>,
	pub name: String,
	pub journal: Id<Journal>,
	pub files: Vec<String>,
	pub view: Id<AgentView>,
	pub link: PlaidConnection,
	pub token: String,
	pub kept_view: Id<AgentView>,
	pub kept_file: String,
	pub member: Id<AuthAccount>,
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

async fn saved_view(state: &BackendState, user: Id<AuthAccount>, budget: Id<Entity>) -> Id<AgentView> {
	NewAgentView {
		user_id: user,
		entity_id: Some(budget),
		title: "Spending this month".into(),
		source: "chat".into(),
		data_json: "{}".into(),
		app_name: None,
		expires_at: chrono::Utc::now() + chrono::Duration::days(30),
	}
	.insert(&state.db)
	.await
	.unwrap()
	.id
}

fn png() -> Vec<u8> {
	let mut bytes = std::io::Cursor::new(vec![]);
	image::DynamicImage::new_rgb8(64, 64)
		.write_to(&mut bytes, image::ImageFormat::Png)
		.expect("png");
	bytes.into_inner()
}

/// One raw request through the router: a signed upload URL takes bytes.
#[cfg_attr(not(feature = "history-rehearsal"), allow(dead_code))]
pub(super) async fn upload_status(state: &BackendState, path: &str, bytes: Vec<u8>) -> axum::http::StatusCode {
	use axum::body::Body;
	use axum::http::Request;
	use tower::ServiceExt;

	crate::api::router::<()>(state.clone())
		.oneshot(
			Request::post(path)
				.header(axum::http::header::CONTENT_TYPE, "application/octet-stream")
				.body(Body::from(bytes))
				.expect("request"),
		)
		.await
		.expect("response")
		.status()
}

async fn upload(state: &BackendState, path: &str, bytes: Vec<u8>) {
	assert_eq!(upload_status(state, path, bytes).await, axum::http::StatusCode::OK);
}

/// Begins a receipt upload in `budget`: the signed upload path, the bytes
/// to send, and the path the file would be stored at.
#[cfg_attr(not(feature = "history-rehearsal"), allow(dead_code))]
pub(super) async fn begin_receipt(state: &BackendState, owner: &Person, budget: Id<Entity>) -> (String, Vec<u8>, String) {
	let image = png();
	let begun = ok(rpc(
		state,
		Some(&owner.token),
		"receipt",
		"beginUpload",
		json!({"entityId": budget, "fileName": "receipt.png", "mimeType": "image/png", "sizeBytes": image.len()}),
	)
	.await);
	let described: Value =
		serde_json::from_str(begun["uploadDescription"].as_str().expect("description")).expect("json");
	let url = described["url"].as_str().expect("url");
	let signed = url[url.find("/api/").expect("path")..].to_owned();
	let query = signed.split_once('?').expect("query").1;
	let stored = query
		.split('&')
		.find_map(|pair| pair.strip_prefix("path="))
		.map(|path| path.replace("%2F", "/"))
		.expect("stored path");
	(signed, image, stored)
}


/// The files stored under `budget`'s own path prefixes.
async fn files_of(state: &BackendState, budget: Id<Entity>) -> Vec<String> {
	let mut paths: Vec<String> = ObjectBlob::query()
		.all(&state.db)
		.await
		.expect("files")
		.into_iter()
		.map(|b| b.storage_path)
		.filter(|p| {
			crate::api::lifecycle::budget::FILE_PREFIXES
				.iter()
				.any(|prefix| p.starts_with(&format!("{prefix}/{budget}/")))
		})
		.collect();
	paths.sort();
	paths
}

/// Builds the budget through the app's own routes, as a person would: the
/// books, a posted journal, a receipt upload, a logo and an issued invoice.
pub(super) async fn full_budget(state: &BackendState, owner: &Person, member: &Person) -> Full {
	let name = format!("Studio {}", uuid::Uuid::new_v4().simple());
	let book = create_book(state, owner, &name, "company").await;
	let budget: Id<Entity> = id_of(&book);
	let call = |path: &'static str, args: Value| {
		let (state, token) = (state.clone(), owner.token.clone());
		async move {
			let (endpoint, method) = path.split_once('/').unwrap();
			ok(rpc(&state, Some(&token), endpoint, method, args).await)
		}
	};
	call("ledger/enableLedger", json!({"entityId": budget})).await;

	// A journal posted to the company chart.
	let chart = call("ledger/listAccounts", json!({"entityId": budget})).await;
	let code = |c: &str| {
		chart
			.as_array()
			.expect("chart")
			.iter()
			.find(|a| a["code"] == c)
			.unwrap_or_else(|| panic!("no {c} in {chart}"))["id"]
			.clone()
	};
	let line = |account: Value, n: i64| {
		json!({"ledgerAccountId": account, "currencyCode": "GBP", "debitMinor": n.max(0),
			"creditMinor": (-n).max(0), "baseDebitMinor": n.max(0), "baseCreditMinor": (-n).max(0),
			"fxRate": "1", "fxRateSource": "identity"})
	};
	let draft = call(
		"ledger/saveDraftJournal",
		json!({"entityId": budget, "date": "2026-03-10", "source": "manual", "reference": "JB",
			"lines": [line(code("1000"), 50000), line(code("3000"), -50000)]}),
	)
	.await;
	let posted = call("ledger/postJournal", json!({"entityId": budget, "journalId": draft["id"]})).await;
	assert_eq!(posted["status"], "posted", "{posted}");
	let journal: Id<Journal> = id_of(&posted);

	// A receipt scan, uploaded through its signed URL.
	let image = png();
	let begun = call(
		"receipt/beginUpload",
		json!({"entityId": budget, "fileName": "receipt.png", "mimeType": "image/png", "sizeBytes": image.len()}),
	)
	.await;
	let described: Value =
		serde_json::from_str(begun["uploadDescription"].as_str().expect("description")).expect("json");
	let url = described["url"].as_str().expect("url");
	upload(state, &url[url.find("/api/").expect("path")..], image.clone()).await;

	// A logo, and an issued invoice whose PDF is kept from the day it issued.
	use base64::Engine;
	call(
		"invoice/setLogo",
		json!({"entityId": budget, "bytes": base64::engine::general_purpose::STANDARD.encode(&image)}),
	)
	.await;
	call(
		"invoice/saveProfile",
		json!({"entityId": budget, "input": {"tradingName": "Studio", "legalName": "Studio Ltd",
			"address": "1 High Street\nLeeds LS1 1AA", "email": "hello@studio.example",
			"taxRegistered": false, "paymentTermsDays": 30, "defaultTaxRateBasisPoints": 0,
			"taxRounding": "perLine", "numberPrefix": "INV-", "numberWidth": 4, "nextNumber": 1,
			"remindersEnabled": false}}),
	)
	.await;
	let customer = call(
		"invoice/saveContact",
		json!({"entityId": budget, "input": {"name": "Customer Co", "email": "accounts@customer.example",
			"addressLines": "2 Low Road", "city": "York", "postalCode": "YO1 1AA", "countryCode": "gb"}}),
	)
	.await;
	let invoice = call(
		"invoice/saveDraft",
		json!({"entityId": budget, "input": {"contactId": customer["id"], "issueDate": "2026-03-10",
			"lines": [{"description": "Design work", "quantityThousandths": 1000,
				"unitPriceMinor": 120000, "taxRateBasisPoints": 0}]}}),
	)
	.await;
	call("invoice/issue", json!({"entityId": budget, "invoiceId": invoice["invoice"]["id"]})).await;

	let files = files_of(state, budget).await;
	for prefix in crate::api::lifecycle::budget::FILE_PREFIXES {
		assert!(
			files.iter().any(|p| p.starts_with(&format!("{prefix}/{budget}/"))),
			"no {prefix} file in {files:?}"
		);
	}

	let token = format!("access-sandbox-{}", uuid::Uuid::new_v4().simple());
	let link = add_linked_item(state, budget, &token).await;

	NewEntityMember {
		entity_id: budget,
		user_id: member.user,
		role: "editor".into(),
		invited_by_id: Some(owner.user),
	}
	.insert(&state.db)
	.await
	.unwrap();
	let view = saved_view(state, member.user, budget).await;

	let theirs: Id<Entity> = id_of(&create_book(state, member, "Theirs", "individual").await);
	let kept_view = saved_view(state, member.user, theirs).await;
	let kept_file = format!("receipts/{theirs}/{}", uuid::Uuid::new_v4());
	put_file(state, &kept_file).await;

	Full {
		budget,
		name,
		journal,
		files,
		view,
		link,
		token,
		kept_view,
		kept_file,
		member: member.user,
	}
}

/// Deletes the budget through the real route.
pub(super) async fn delete_budget(state: &BackendState, owner: &Person, full: &Full) -> Result<Value, Refusal> {
	rpc(
		state,
		Some(&owner.token),
		"entity",
		"delete",
		json!({"entityId": full.budget, "confirmName": full.name}),
	)
	.await
}

async fn count_views(state: &BackendState, id: Id<AgentView>) -> u64 {
	AgentView::query()
		.filter(|v| v.id.eq(id))
		.count(&state.db)
		.await
		.unwrap()
}

/// Everything of the budget is gone, the bank link was revoked once with
/// its own token, and nothing of the member's own budget was touched.
pub(super) async fn assert_erased(state: &BackendState, full: &Full, removals: &[String]) {
	let budget = full.budget;
	assert_eq!(Entity::query().filter(|e| e.id.eq(budget)).count(&state.db).await.unwrap(), 0);
	assert_eq!(Journal::query().filter(|j| j.entity_id.eq(budget)).count(&state.db).await.unwrap(), 0);
	assert_eq!(
		JournalLine::query()
			.filter(|l| l.journal_id.eq(full.journal))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(
		LedgerAccount::query()
			.filter(|l| l.entity_id.eq(budget))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(
		EntityMember::query()
			.filter(|m| m.entity_id.eq(budget))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert_eq!(files_of(state, budget).await, Vec::<String>::new());
	assert_eq!(count_views(state, full.view).await, 0, "the member's view of it goes");
	assert_eq!(
		PlaidConnection::query()
			.filter(|p| p.entity_id.eq(budget))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	let revoked: Vec<&String> = removals.iter().filter(|body| body.contains(&full.token)).collect();
	assert_eq!(revoked.len(), 1, "the bank link is revoked once: {removals:?}");
	assert!(
		!file_exists(state, &format!("internal/plaid-revocations/{}", full.link.id)).await,
		"a revocation that went through is not kept for the retry job"
	);

	assert!(account_exists(state, full.member).await);
	assert_eq!(count_views(state, full.kept_view).await, 1);
	assert!(file_exists(state, &full.kept_file).await);
}

#[tokio::test]
async fn deleting_a_budget_removes_its_books_files_views_and_bank_links() {
	let (base, removals) = plaid_server().await;
	let state = plaid_state(base).await;
	let owner = sign_up(&state).await;
	let member = sign_up(&state).await;
	let full = full_budget(&state, &owner, &member).await;

	assert_eq!(ok(delete_budget(&state, &owner, &full).await), Value::Null);

	let removals = removals.lock().unwrap().clone();
	assert_erased(&state, &full, &removals).await;
	assert!(account_exists(&state, owner.user).await);
}

#[tokio::test]
async fn a_bank_that_is_down_leaves_the_revocation_queued_and_the_budget_deleted() {
	// Nothing listens on this port.
	let closed = {
		let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		listener.local_addr().unwrap()
	};
	let state = plaid_state(format!("http://{closed}")).await;
	let owner = sign_up(&state).await;
	let member = sign_up(&state).await;
	let full = full_budget(&state, &owner, &member).await;

	ok(delete_budget(&state, &owner, &full).await);

	assert_eq!(
		Entity::query()
			.filter(|e| e.id.eq(full.budget))
			.count(&state.db)
			.await
			.unwrap(),
		0
	);
	assert!(
		file_exists(&state, &format!("internal/plaid-revocations/{}", full.link.id)).await,
		"the retry job finds it"
	);
}

#[tokio::test]
async fn a_wrong_name_or_a_member_deletes_nothing() {
	let (base, removals) = plaid_server().await;
	let state = plaid_state(base).await;
	let owner = sign_up(&state).await;
	let member = sign_up(&state).await;
	let full = full_budget(&state, &owner, &member).await;

	let refused = rpc(
		&state,
		Some(&owner.token),
		"entity",
		"delete",
		json!({"entityId": full.budget, "confirmName": "Not the name"}),
	)
	.await
	.unwrap_err();
	assert_eq!(refused.code, VALIDATION);
	let refused = delete_budget(&state, &member, &full).await.unwrap_err();
	assert_eq!(refused.code, "ForbiddenException");

	assert!(removals.lock().unwrap().is_empty());
	for path in &full.files {
		assert!(file_exists(&state, path).await);
	}
	assert_eq!(count_views(&state, full.view).await, 1);
	assert!(
		!file_exists(&state, &format!("internal/plaid-revocations/{}", full.link.id)).await,
		"a refused deletion queues nothing"
	);
}
