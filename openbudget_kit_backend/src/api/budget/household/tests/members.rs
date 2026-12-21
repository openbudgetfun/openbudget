//! Ports of the earlier server's `test/members/member_endpoint_test`.

use openbudget_db::EntityInvite;
use serde_json::Value;
use serde_json::json;

use super::*;

/// The old fixture: an owner with one book, and two other people.
struct Crew {
	state: BackendState,
	owner: Id<AuthAccount>,
	alice: Id<AuthAccount>,
	/// Alice's session, for methods routed outside the household module.
	alice_token: String,
	bob: Id<AuthAccount>,
	entity: String,
}

impl Crew {
	async fn new() -> Self {
		let state = new_state().await;
		let owner = new_user(&state).await;
		let (alice, alice_token) = signed_up(&state).await;
		let bob = new_user(&state).await;
		let created = call(
			&state,
			owner,
			"entity",
			"create",
			json!({
				"name": "Household",
				"kind": "individual",
				"countryCode": "GB",
				"baseCurrencyCode": "GBP",
				"timeZone": "Europe/London",
			}),
		)
		.await
		.expect("entity");
		Self {
			state,
			owner,
			alice,
			alice_token,
			bob,
			entity: s(&created, "id"),
		}
	}

	async fn as_(&self, who: Id<AuthAccount>, endpoint: &str, method: &str, args: Value) -> Result<Value, ApiError> {
		call(&self.state, who, endpoint, method, args).await
	}

	async fn invite(&self, by: Id<AuthAccount>, role: &str) -> Result<Value, ApiError> {
		self.as_(by, "member", "invite", json!({"entityId": self.entity, "role": role})).await
	}

	async fn accept(&self, who: Id<AuthAccount>, created: &Value) -> Result<Value, ApiError> {
		self.as_(who, "member", "acceptInvite", json!({"token": s(created, "token")})).await
	}

	async fn preview(&self, who: Id<AuthAccount>, created: &Value) -> Result<Value, ApiError> {
		self.as_(who, "member", "previewInvite", json!({"token": s(created, "token")})).await
	}

	/// The old `join`: the owner invites and `who` accepts.
	async fn join(&self, who: Id<AuthAccount>, role: &str) {
		let created = self.invite(self.owner, role).await.expect("invite");
		self.accept(who, &created).await.expect("accept");
	}

	async fn entities_of(&self, who: Id<AuthAccount>) -> Vec<Value> {
		self.as_(who, "entity", "list", json!({}))
			.await
			.expect("list")
			.as_array()
			.unwrap()
			.clone()
	}

	async fn role_of(&self, who: Id<AuthAccount>) -> String {
		let summaries = self.as_(who, "entity", "listSummaries", json!({})).await.expect("summaries");
		let rows = summaries.as_array().unwrap();
		assert_eq!(rows.len(), 1);
		s(&rows[0], "role")
	}

	async fn create_category(&self, who: Id<AuthAccount>, name: &str) -> Result<Value, ApiError> {
		self.as_(who, "category", "create", json!({"entityId": self.entity, "name": name})).await
	}

	async fn invite_ids(&self) -> Vec<String> {
		ids(&self
			.as_(self.owner, "member", "listInvites", json!({"entityId": self.entity}))
			.await
			.expect("invites"))
	}
}

// ---- when the owner invites by link ----

#[tokio::test]
async fn then_the_invitee_sees_a_preview_and_joins_with_that_role() {
	let crew = Crew::new().await;
	let created = crew.invite(crew.owner, "editor").await.expect("invite");
	assert!(s(&created, "token").starts_with("obi_"));
	assert_eq!(created["emailSent"], json!(false));
	let preview = crew.preview(crew.alice, &created).await.expect("preview");
	assert_eq!(s(&preview, "entityName"), "Household");
	assert_eq!(s(&preview, "role"), "editor");
	assert_eq!(preview["alreadyMember"], json!(false));
	let joined = crew.accept(crew.alice, &created).await.expect("accept");
	assert_eq!(s(&joined, "id"), crew.entity);
	let listed = crew.entities_of(crew.alice).await;
	assert_eq!(listed.iter().map(|e| s(e, "id")).collect::<Vec<_>>(), [crew.entity.clone()]);
	assert_eq!(crew.role_of(crew.alice).await, "editor");
	assert_eq!(crew.role_of(crew.owner).await, "owner");
	let people = crew.as_(crew.owner, "member", "list", json!({"entityId": crew.entity})).await.expect("people");
	let people = people.as_array().unwrap();
	let roles: Vec<String> = people.iter().map(|p| s(p, "role")).collect();
	assert_eq!(roles, ["owner", "editor"]);
	assert_eq!(s(&people[0], "userId"), crew.owner.to_string());
	assert_eq!(people[0]["isYou"], json!(true));
	assert_eq!(s(&people[1], "userId"), crew.alice.to_string());
}

#[tokio::test]
async fn then_the_link_works_only_once() {
	let crew = Crew::new().await;
	let created = crew.invite(crew.owner, "viewer").await.expect("invite");
	crew.accept(crew.alice, &created).await.expect("accept");
	expect_code(crew.accept(crew.bob, &created).await, NOT_FOUND);
	expect_code(crew.preview(crew.bob, &created).await, NOT_FOUND);
}

#[tokio::test]
async fn then_an_expired_or_cancelled_link_is_refused() {
	let crew = Crew::new().await;
	let before = leptoskit_db::now();
	let expired = crew.invite(crew.owner, "viewer").await.expect("invite");
	// The issued lifetime is seven days: the link is still open a minute
	// before that and closed a minute after.
	let issued = at(&expired["invite"], "expiresAt");
	assert!(issued >= before + chrono::Duration::days(7) - chrono::Duration::minutes(1), "{issued}");
	assert!(issued <= leptoskit_db::now() + chrono::Duration::days(7) + chrono::Duration::minutes(1), "{issued}");
	// The old test moved the service clock past the invite lifetime; the
	// native clock is the database's, so the stored expiry moves instead.
	let expired_id = Id::<EntityInvite>::from_uuid(s(&expired["invite"], "id").parse().unwrap());
	let mut row = EntityInvite::query()
		.filter(|i| i.id.eq(expired_id))
		.one(&crew.state.db)
		.await
		.expect("invite");
	row.expires_at = leptoskit_db::now() - chrono::Duration::minutes(1);
	row.save(&crew.state.db).await.expect("expire");
	expect_code(crew.accept(crew.alice, &expired).await, NOT_FOUND);
	let cancelled = crew.invite(crew.owner, "viewer").await.expect("invite");
	let cancelled_id = s(&cancelled["invite"], "id");
	assert!(crew.invite_ids().await.contains(&cancelled_id));
	let reply = crew
		.as_(crew.owner, "member", "revokeInvite", json!({"inviteId": cancelled_id}))
		.await
		.expect("revoke");
	assert_eq!(reply, Value::Null);
	expect_code(crew.accept(crew.alice, &cancelled).await, NOT_FOUND);
	assert!(!crew.invite_ids().await.contains(&cancelled_id));
}

#[tokio::test]
async fn then_an_invite_for_an_email_refuses_another_account() {
	let crew = Crew::new().await;
	let created = crew
		.as_(
			crew.owner,
			"member",
			"invite",
			json!({"entityId": crew.entity, "role": "editor", "email": " Someone@Example.com "}),
		)
		.await
		.expect("invite");
	assert_eq!(s(&created["invite"], "email"), "someone@example.com");
	expect_code(crew.accept(crew.alice, &created).await, FORBIDDEN);
	assert!(crew.entities_of(crew.alice).await.is_empty());
}

#[tokio::test]
async fn then_nobody_can_be_invited_as_owner() {
	let crew = Crew::new().await;
	expect_code(crew.invite(crew.owner, "owner").await, VALIDATION);
}

// ---- when roles decide what a member may do ----

#[tokio::test]
async fn then_an_editor_moves_money_but_cannot_run_the_owner_tasks() {
	let crew = Crew::new().await;
	crew.join(crew.alice, "editor").await;
	let category = crew.create_category(crew.alice, "Bills").await.expect("category");
	assert_eq!(s(&category, "entityId"), crew.entity);
	let eid = crew.entity.clone();
	expect_code(crew.as_(crew.alice, "entity", "exportData", json!({"entityId": eid})).await, FORBIDDEN);
	expect_code(
		crew.as_(crew.alice, "entity", "delete", json!({"entityId": eid, "confirmName": "Household"})).await,
		FORBIDDEN,
	);
	expect_code(
		crew.as_(crew.alice, "entity", "update", json!({"entityId": eid, "name": "Mine now"})).await,
		FORBIDDEN,
	);
	expect_code(crew.invite(crew.alice, "viewer").await, FORBIDDEN);
}

#[tokio::test]
async fn then_a_viewer_reads_but_changes_nothing() {
	let crew = Crew::new().await;
	crew.create_category(crew.owner, "Bills").await.expect("category");
	crew.join(crew.alice, "viewer").await;
	let categories = crew
		.as_(crew.alice, "category", "list", json!({"entityId": crew.entity}))
		.await
		.expect("list");
	assert!(categories.as_array().unwrap().iter().any(|c| c["name"] == json!("Bills")));
	let entity = crew.as_(crew.alice, "entity", "get", json!({"entityId": crew.entity})).await.expect("get");
	assert_eq!(s(&entity, "id"), crew.entity);
	expect_code(crew.create_category(crew.alice, "Fun").await, FORBIDDEN);
}

#[tokio::test]
async fn then_an_accountant_reads_the_books_but_cannot_move_envelope_money() {
	let crew = Crew::new().await;
	crew.join(crew.alice, "accountant").await;
	let profile = call_signed_in(
		&crew.state,
		&crew.alice_token,
		"tax",
		"getProfile",
		json!({"entityId": crew.entity}),
	)
	.await
	.expect("profile");
	assert!(profile.is_null());
	expect_code(crew.create_category(crew.alice, "Fun").await, FORBIDDEN);
}

#[tokio::test]
async fn then_a_stranger_cannot_see_the_people_list() {
	let crew = Crew::new().await;
	expect_code(crew.as_(crew.bob, "member", "list", json!({"entityId": crew.entity})).await, FORBIDDEN);
}

// ---- when admins manage people ----

#[tokio::test]
async fn then_an_admin_invites_below_them_but_not_another_admin() {
	let crew = Crew::new().await;
	crew.join(crew.alice, "admin").await;
	let invite = crew.invite(crew.alice, "accountant").await.expect("invite");
	crew.accept(crew.bob, &invite).await.expect("accept");
	assert_eq!(crew.role_of(crew.bob).await, "accountant");
	expect_code(crew.invite(crew.alice, "admin").await, FORBIDDEN);
}

#[tokio::test]
async fn then_an_admin_cannot_demote_or_remove_another_admin() {
	let crew = Crew::new().await;
	crew.join(crew.alice, "admin").await;
	crew.join(crew.bob, "admin").await;
	let bob = crew.bob.to_string();
	expect_code(
		crew.as_(crew.alice, "member", "changeRole", json!({"entityId": crew.entity, "userId": bob, "role": "viewer"}))
			.await,
		FORBIDDEN,
	);
	expect_code(
		crew.as_(crew.alice, "member", "remove", json!({"entityId": crew.entity, "userId": bob})).await,
		FORBIDDEN,
	);
}

#[tokio::test]
async fn then_the_owner_changes_a_role_and_it_takes_effect() {
	let crew = Crew::new().await;
	crew.join(crew.alice, "editor").await;
	let changed = crew
		.as_(
			crew.owner,
			"member",
			"changeRole",
			json!({"entityId": crew.entity, "userId": crew.alice.to_string(), "role": "viewer"}),
		)
		.await
		.expect("change");
	assert_eq!(s(&changed, "role"), "viewer");
	expect_code(crew.create_category(crew.alice, "Fun").await, FORBIDDEN);
}

#[tokio::test]
async fn then_the_owner_cannot_be_changed_or_removed() {
	let crew = Crew::new().await;
	crew.join(crew.alice, "admin").await;
	expect_code(
		crew.as_(crew.alice, "member", "remove", json!({"entityId": crew.entity, "userId": crew.owner.to_string()}))
			.await,
		NOT_FOUND,
	);
	expect_code(
		crew.as_(
			crew.owner,
			"member",
			"changeRole",
			json!({"entityId": crew.entity, "userId": crew.alice.to_string(), "role": "owner"}),
		)
		.await,
		VALIDATION,
	);
}

#[tokio::test]
async fn then_a_member_can_leave_and_loses_access() {
	let crew = Crew::new().await;
	crew.join(crew.alice, "editor").await;
	let reply = crew
		.as_(crew.alice, "member", "remove", json!({"entityId": crew.entity, "userId": crew.alice.to_string()}))
		.await
		.expect("leave");
	assert_eq!(reply, Value::Null);
	assert!(crew.entities_of(crew.alice).await.is_empty());
	expect_code(crew.as_(crew.alice, "category", "list", json!({"entityId": crew.entity})).await, FORBIDDEN);
}

#[tokio::test]
async fn then_a_repeat_invite_to_a_member_keeps_their_role() {
	let crew = Crew::new().await;
	crew.join(crew.alice, "editor").await;
	let again = crew.invite(crew.owner, "viewer").await.expect("invite");
	let preview = crew.preview(crew.alice, &again).await.expect("preview");
	assert_eq!(preview["alreadyMember"], json!(true));
	crew.accept(crew.alice, &again).await.expect("accept");
	assert_eq!(crew.role_of(crew.alice).await, "editor");
}

#[tokio::test]
async fn member_methods_require_login() {
	let crew = Crew::new().await;
	let entity = json!({"entityId": crew.entity});
	for method in ["list", "listInvites"] {
		expect_code(anonymous(&crew.state, "member", method, entity.clone()).await, AUTH_REQUIRED);
	}
	expect_code(
		anonymous(&crew.state, "member", "invite", json!({"entityId": crew.entity, "role": "viewer"})).await,
		AUTH_REQUIRED,
	);
}
