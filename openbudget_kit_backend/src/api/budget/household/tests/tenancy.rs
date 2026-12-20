//! Two-owner checks from the tenant-authorisation sweep. Each test has
//! owner A use an id from owner B's book. The call must be refused, and
//! B's rows must be unchanged afterwards.

use openbudget_db::EntityInvite;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewEntityInvite;
use openbudget_db::RecurringTransaction;
use serde_json::Value;
use serde_json::json;

use super::*;

/// One answer per kind of id. Naming another owner's budget is Forbidden,
/// as `require_entity` answers on every endpoint; naming a row of a book the
/// caller cannot see is NotFound, exactly as for a row that does not exist,
/// so the id never tells a stranger the row exists.
#[track_caller]
fn refused(result: Result<Value, ApiError>, code: &str) {
	match result {
		Ok(value) => panic!("a foreign id was accepted: {value}"),
		Err(error) => assert_eq!(error.code, code, "{}", error.message),
	}
}

async fn allocations_in(book: &Book, entity: &Entity) -> Vec<(Id<Envelope>, i32, i64)> {
	let mut rows: Vec<_> = MonthlyAllocation::query()
		.filter(|m| m.entity_id.eq(entity.id))
		.all(&book.state.db)
		.await
		.expect("allocations")
		.into_iter()
		.map(|m| (m.envelope_id, m.month, m.allocated_minor))
		.collect();
	rows.sort_by_key(|(envelope, month, _)| (envelope.uuid(), *month));
	rows
}

#[tokio::test]
async fn move_money_refuses_another_owner_envelope_and_leaves_their_allocations() {
	let a = Book::new().await;
	let b = a.sibling().await;
	let mine = a.add_envelope("Mine").await;
	let theirs = b.add_envelope("Theirs").await;
	b.add_allocation(&theirs, 202610, 5000).await;
	let before = allocations_in(&b, &b.entity).await;
	let moves = [
		(json!({"entityId": a.eid(), "month": 202610, "fromEnvelopeId": theirs.id.to_string(), "toEnvelopeId": mine.id.to_string(), "amountMinor": 100}), NOT_FOUND),
		(json!({"entityId": a.eid(), "month": 202610, "fromEnvelopeId": mine.id.to_string(), "toEnvelopeId": theirs.id.to_string(), "amountMinor": 100}), NOT_FOUND),
		(json!({"entityId": a.eid(), "month": 202610, "fromEnvelopeId": theirs.id.to_string(), "amountMinor": 100}), NOT_FOUND),
		(json!({"entityId": b.eid(), "month": 202610, "fromEnvelopeId": theirs.id.to_string(), "amountMinor": 100}), FORBIDDEN),
	];
	for (args, code) in moves {
		refused(a.call("budget", "moveMoney", args).await, code);
	}
	assert_eq!(allocations_in(&b, &b.entity).await, before);
	assert!(allocations_in(&a, &a.entity).await.is_empty());
}

#[tokio::test]
async fn set_allocations_refuses_another_owner_envelope() {
	let a = Book::new().await;
	let b = a.sibling().await;
	let mine = a.add_envelope("Mine").await;
	let theirs = b.add_envelope("Theirs").await;
	b.add_allocation(&theirs, 202610, 5000).await;
	let before = allocations_in(&b, &b.entity).await;
	refused(
		a.call(
			"budget",
			"setAllocations",
			json!({
				"entityId": a.eid(),
				"month": 202610,
				"allocations": [
					{"envelopeId": mine.id.to_string(), "allocatedMinor": 100},
					{"envelopeId": theirs.id.to_string(), "allocatedMinor": 0},
				],
			}),
		)
		.await,
		NOT_FOUND,
	);
	refused(
		a.call(
			"budget",
			"setAllocations",
			json!({
				"entityId": b.eid(),
				"month": 202610,
				"allocations": [{"envelopeId": theirs.id.to_string(), "allocatedMinor": 0}],
			}),
		)
		.await,
		FORBIDDEN,
	);
	assert_eq!(allocations_in(&b, &b.entity).await, before);
	assert!(allocations_in(&a, &a.entity).await.is_empty());
}

#[tokio::test]
async fn envelope_create_and_update_refuse_another_owner_category() {
	let a = Book::new().await;
	let b = a.sibling().await;
	let mine = a.add_envelope("Mine").await;
	let their_category = b.add_category("Theirs", 0).await;
	refused(
		a.call("envelope", "create", json!({"categoryId": their_category.id.to_string(), "name": "Planted"}))
			.await,
		NOT_FOUND,
	);
	refused(
		a.call(
			"envelope",
			"update",
			json!({"envelopeId": mine.id.to_string(), "categoryId": their_category.id.to_string()}),
		)
		.await,
		NOT_FOUND,
	);
	let in_theirs = Envelope::query()
		.filter(|e| e.category_id.eq(their_category.id))
		.count(&a.state.db)
		.await
		.expect("count");
	assert_eq!(in_theirs, 0);
	let stored = Envelope::query().filter(|e| e.id.eq(mine.id)).one(&a.state.db).await.expect("envelope");
	assert_eq!(stored.category_id, mine.category_id);
	assert_eq!(stored.entity_id, a.entity.id);
}

#[tokio::test]
async fn recurring_create_and_update_refuse_another_owner_account_payee_and_envelope() {
	let a = Book::new().await;
	let b = a.sibling().await;
	let my_account = a.add_account(|_| {}).await;
	let their_account = b.add_account(|_| {}).await;
	let their_payee = b.add_payee("Theirs").await;
	let their_envelope = b.add_envelope("Theirs").await;
	let their_schedule = b.add_recurring(&their_account, None, |_| {}).await;
	let base = json!({
		"accountId": my_account.id.to_string(),
		"description": "Rent",
		"amountMinor": -1000,
		"frequency": "monthly",
		"nextDate": iso(a.day(0)),
	});
	for (key, value) in [
		("accountId", their_account.id.to_string()),
		("payeeId", their_payee.id.to_string()),
		("envelopeId", their_envelope.id.to_string()),
	] {
		let mut args = base.clone();
		args[key] = json!(value);
		refused(a.call("recurringTransaction", "create", args).await, NOT_FOUND);
	}
	let mine = a.add_recurring(&my_account, None, |_| {}).await;
	for (key, value) in [
		("accountId", their_account.id.to_string()),
		("payeeId", their_payee.id.to_string()),
		("envelopeId", their_envelope.id.to_string()),
	] {
		refused(
			a.call("recurringTransaction", "update", json!({"recurringTransactionId": mine.id.to_string(), key: value}))
				.await,
			NOT_FOUND,
		);
	}
	let stored = RecurringTransaction::query().filter(|r| r.id.eq(mine.id)).one(&a.state.db).await.expect("mine");
	assert_eq!((stored.account_id, stored.payee_id, stored.envelope_id), (my_account.id, None, None));
	let theirs = RecurringTransaction::query()
		.filter(|r| r.entity_id.eq(b.entity.id))
		.all(&a.state.db)
		.await
		.expect("theirs");
	assert_eq!(theirs.len(), 1);
	assert_eq!(theirs[0].id, their_schedule.id);
	assert_eq!(theirs[0].updated_at, their_schedule.updated_at);
	let created_by_a = RecurringTransaction::query()
		.filter(|r| r.entity_id.eq(a.entity.id))
		.count(&a.state.db)
		.await
		.expect("count");
	assert_eq!(created_by_a, 1);
}

#[tokio::test]
async fn entity_create_and_update_refuse_another_owner_linked_personal_entity() {
	let a = Book::new().await;
	let b = a.sibling().await;
	let create = json!({
		"name": "Ltd",
		"kind": "company",
		"countryCode": "GB",
		"baseCurrencyCode": "GBP",
		"timeZone": "Europe/London",
		"linkedPersonalEntityId": b.eid(),
	});
	refused(a.call("entity", "create", create).await, NOT_FOUND);
	refused(
		a.call("entity", "update", json!({"entityId": a.eid(), "linkedPersonalEntityId": b.eid()}))
			.await,
		NOT_FOUND,
	);
	let owned = Entity::query().filter(|e| e.owner_id.eq(a.user)).all(&a.state.db).await.expect("owned");
	assert_eq!(owned.len(), 1);
	assert_eq!(owned[0].linked_personal_entity_id, None);
}

#[tokio::test]
async fn member_methods_refuse_another_owner_book_and_its_invites() {
	let a = Book::new().await;
	let b = a.sibling().await;
	let invite = NewEntityInvite {
		entity_id: b.entity.id,
		email: None,
		role: "viewer".into(),
		token_hash: "not-a-real-hash".into(),
		invited_by_id: Some(b.user),
		expires_at: leptoskit_db::now() + chrono::Duration::days(7),
		accepted_at: None,
		accepted_by_id: None,
		revoked_at: None,
	}
	.insert(&a.state.db)
	.await
	.expect("invite");
	let bid = b.eid();
	refused(a.call("member", "list", json!({"entityId": bid})).await, FORBIDDEN);
	refused(a.call("member", "listInvites", json!({"entityId": bid})).await, FORBIDDEN);
	refused(a.call("member", "createInvite", json!({"entityId": bid, "role": "viewer"})).await, FORBIDDEN);
	refused(a.call("member", "revokeInvite", json!({"inviteId": invite.id.to_string()})).await, NOT_FOUND);
	refused(
		a.call("member", "changeRole", json!({"entityId": bid, "userId": b.user.to_string(), "role": "viewer"}))
			.await,
		FORBIDDEN,
	);
	refused(a.call("member", "remove", json!({"entityId": bid, "userId": b.user.to_string()})).await, FORBIDDEN);
	let stored = EntityInvite::query().filter(|i| i.id.eq(invite.id)).one(&a.state.db).await.expect("invite");
	assert!(stored.revoked_at.is_none());
	let theirs = b.ok("member", "list", json!({"entityId": bid})).await;
	assert_eq!(theirs.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn member_roles_outside_the_table_are_refused() {
	let book = Book::new().await;
	for role in ["owner", "superuser", ""] {
		expect_code(
			book.call("member", "createInvite", json!({"entityId": book.eid(), "role": role})).await,
			VALIDATION,
		);
	}
}

/// Only `entity.owner_id` is the owner. A member row that claims "owner"
/// (written before the role table was enforced, or by hand) reads like a
/// viewer and cannot manage members, as `RoleLevel::granted_to_member` says.
#[tokio::test]
async fn a_member_row_claiming_owner_gets_only_a_viewers_reach() {
	let book = Book::new().await;
	let (pretender, token) = signed_up(&book.state).await;
	let target = new_user(&book.state).await;
	for (user, role) in [(pretender, "owner"), (target, "viewer")] {
		openbudget_db::NewEntityMember {
			entity_id: book.entity.id,
			user_id: user,
			role: role.into(),
			invited_by_id: None,
		}
		.insert(&book.state.db)
		.await
		.expect("member");
	}
	let read = call_signed_in(&book.state, &token, "entity", "get", json!({"entityId": book.eid()})).await;
	assert!(read.is_ok(), "a viewer still reads");
	for (method, args) in [
		("changeRole", json!({"entityId": book.eid(), "userId": target.to_string(), "role": "editor"})),
		("remove", json!({"entityId": book.eid(), "userId": target.to_string()})),
		("invite", json!({"entityId": book.eid(), "email": "new@openbudget.test", "role": "viewer"})),
	] {
		expect_code(call_signed_in(&book.state, &token, "member", method, args).await, FORBIDDEN);
	}
	let category = call_signed_in(
		&book.state,
		&token,
		"category",
		"create",
		json!({"entityId": book.eid(), "name": "Pretend"}),
	)
	.await;
	expect_code(category, FORBIDDEN);
	let roles: Vec<String> = openbudget_db::EntityMember::query()
		.filter(|m| m.entity_id.eq(book.entity.id) & m.user_id.eq(target))
		.all(&book.state.db)
		.await
		.expect("members")
		.into_iter()
		.map(|m| m.role)
		.collect();
	assert_eq!(roles, vec!["viewer".to_owned()]);
}
