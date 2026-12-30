//! Sharing a budget: members, their roles and invite links.

use serde::Deserialize;
use serde::Serialize;

use crate::Client;
use crate::Error;

/// What one person may do in a shared budget. Each role's rights are fixed
/// by the server; the owner holds every right and cannot be invited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntityRole {
	/// Created the budget. Can delete it and manage admins.
	Owner,
	/// Runs the budget and manages editors, accountants and viewers.
	Admin,
	/// Moves money and records transactions.
	Editor,
	/// Reads everything and keeps the books and tax records, without
	/// moving envelope money.
	Accountant,
	/// Only reads.
	Viewer,
}

impl EntityRole {
	/// The roles someone can be invited with, most powerful first.
	pub const INVITABLE: [Self; 4] = [Self::Admin, Self::Editor, Self::Accountant, Self::Viewer];

	/// Whether this role may invite, change and remove people with `target`.
	/// Mirrors the server's rule, which is the one that counts.
	pub fn can_manage(self, target: Self) -> bool {
		match self {
			Self::Owner => target != Self::Owner,
			Self::Admin => !matches!(target, Self::Owner | Self::Admin),
			_ => false,
		}
	}
}

/// One person with access to a budget.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityMember {
	pub user_id: String,
	pub role: EntityRole,
	/// A name or email to show, when the server knows one.
	#[serde(default)]
	pub label: Option<String>,
	#[serde(default)]
	pub is_you: bool,
}

/// An invite that has not been accepted, revoked or expired.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityInvite {
	pub id: String,
	pub entity_id: String,
	#[serde(default)]
	pub email: Option<String>,
	pub role: EntityRole,
	pub expires_at: String,
}

/// A new invite and its secret token, which the server never shows again.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityInviteCreated {
	pub invite: EntityInvite,
	/// Goes in the join link as `/join?invite=<token>`.
	pub token: String,
	/// Whether the server mailed the link to the invite's address. False
	/// without an address, without mail set up, or when delivery failed:
	/// the invite stands and the link can still be shared by hand.
	#[serde(default)]
	pub email_sent: bool,
}

/// What the join screen shows before someone accepts.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntityInvitePreview {
	pub entity_name: String,
	pub entity_kind: crate::EntityKind,
	pub role: EntityRole,
	#[serde(default)]
	pub invited_by: Option<String>,
	pub expires_at: String,
	pub already_member: bool,
}

impl Client {
	/// Everyone with access to a budget, the owner first.
	pub async fn entity_members(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<EntityMember>, Error> {
		self.call(
			"member",
			"list",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Open invites for a budget, newest first.
	pub async fn entity_invites(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<EntityInvite>, Error> {
		self.call(
			"member",
			"listInvites",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Invites someone with `role`. With an email, the server sends the link
	/// and only that address can accept it.
	pub async fn invite_member(
		&self,
		token: &str,
		entity_id: &str,
		role: EntityRole,
		email: Option<&str>,
	) -> Result<EntityInviteCreated, Error> {
		self.call(
			"member",
			"invite",
			&serde_json::json!({"entityId": entity_id, "role": role, "email": email}),
			Some(token),
		)
		.await
	}

	/// Cancels an open invite.
	pub async fn revoke_invite(&self, token: &str, invite_id: &str) -> Result<(), Error> {
		self.request(
			"member",
			"revokeInvite",
			&serde_json::json!({"inviteId": invite_id}),
			Some(token),
		)
		.await?;
		Ok(())
	}

	/// Reads an invite by the token in a join link.
	pub async fn preview_invite(
		&self,
		token: &str,
		invite: &str,
	) -> Result<EntityInvitePreview, Error> {
		self.call(
			"member",
			"previewInvite",
			&serde_json::json!({"token": invite}),
			Some(token),
		)
		.await
	}

	/// Accepts an invite and returns the budget joined.
	pub async fn accept_invite(&self, token: &str, invite: &str) -> Result<crate::Entity, Error> {
		self.call(
			"member",
			"acceptInvite",
			&serde_json::json!({"token": invite}),
			Some(token),
		)
		.await
	}

	/// Reads an invite sent to the signed-in person's own verified address,
	/// by its id.
	pub async fn preview_invite_by_id(
		&self,
		token: &str,
		id: &str,
	) -> Result<EntityInvitePreview, Error> {
		self.call(
			"member",
			"previewInvite",
			&serde_json::json!({"inviteId": id}),
			Some(token),
		)
		.await
	}

	/// Accepts an invite sent to the signed-in person's own verified address,
	/// and returns the budget joined.
	pub async fn accept_invite_by_id(&self, token: &str, id: &str) -> Result<crate::Entity, Error> {
		self.call(
			"member",
			"acceptInvite",
			&serde_json::json!({"inviteId": id}),
			Some(token),
		)
		.await
	}

	/// Gives a member another role.
	pub async fn change_member_role(
		&self,
		token: &str,
		entity_id: &str,
		user_id: &str,
		role: EntityRole,
	) -> Result<EntityMember, Error> {
		self.call(
			"member",
			"changeRole",
			&serde_json::json!({"entityId": entity_id, "userId": user_id, "role": role}),
			Some(token),
		)
		.await
	}

	/// Removes a member, or leaves when `user_id` is the caller.
	pub async fn remove_member(
		&self,
		token: &str,
		entity_id: &str,
		user_id: &str,
	) -> Result<(), Error> {
		self.request(
			"member",
			"remove",
			&serde_json::json!({"entityId": entity_id, "userId": user_id}),
			Some(token),
		)
		.await?;
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::EntityInviteCreated;
	use super::EntityMember;
	use super::EntityRole;

	#[test]
	fn roles_go_over_the_wire_by_name() {
		assert_eq!(
			serde_json::to_value(EntityRole::Accountant).unwrap(),
			serde_json::json!("accountant")
		);
	}

	#[test]
	fn only_owners_manage_admins() {
		assert!(EntityRole::Owner.can_manage(EntityRole::Admin));
		assert!(!EntityRole::Admin.can_manage(EntityRole::Admin));
		assert!(EntityRole::Admin.can_manage(EntityRole::Viewer));
		assert!(!EntityRole::Editor.can_manage(EntityRole::Viewer));
		assert!(!EntityRole::Owner.can_manage(EntityRole::Owner));
	}

	#[test]
	fn member_identity_can_be_matched_by_id_without_is_you() {
		let member: super::EntityMember =
			serde_json::from_str(r#"{"userId":"a","role":"accountant"}"#).unwrap();
		assert!(!member.is_you);
		assert_eq!(member.user_id, "a");
	}

	#[test]
	fn members_read_the_server_shape() {
		let member: EntityMember = serde_json::from_value(serde_json::json!({
			"userId": "0193a000-0000-7000-8000-000000000001",
			"role": "owner",
			"isYou": true
		}))
		.unwrap();
		assert_eq!(member.role, EntityRole::Owner);
		assert_eq!(member.label, None);
	}

	#[test]
	fn created_invites_carry_the_token() {
		let created: EntityInviteCreated = serde_json::from_value(serde_json::json!({
			"invite": {
				"id": "0193a000-0000-7000-8000-000000000002",
				"entityId": "0193a000-0000-7000-8000-000000000003",
				"role": "viewer",
				"expiresAt": "2026-12-13T10:00:00.000Z",
				"createdAt": "2026-12-06T10:00:00.000Z"
			},
			"token": "obi_abc",
			"emailSent": false
		}))
		.unwrap();
		assert_eq!(created.token, "obi_abc");
		assert_eq!(created.invite.email, None);
	}
}
