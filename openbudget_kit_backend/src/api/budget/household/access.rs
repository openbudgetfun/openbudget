//! Member management rules the shared role table does not cover.
//!
//! [`RoleLevel::granted_by`] is the earlier server's role table and decides
//! what a role may do. This module adds which roles a member may be given and
//! whom an owner or admin may manage, as the retired `EntityRoles` did.

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Id;

use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

/// Every role the API accepts, in display order.
pub(super) const ROLES: &[&str] = &["owner", "admin", "editor", "accountant", "viewer"];

/// Whether `actor` may invite, re-role or remove someone holding `target`.
/// An admin manages editors, accountants and viewers, never another admin.
/// `RoleLevel::ManageMembers` says who manages at all; this says whom.
pub(super) fn can_manage(actor: &str, target: &str) -> bool {
	match actor {
		"owner" => target != "owner",
		"admin" => target != "owner" && target != "admin",
		_ => false,
	}
}

/// A budget that does not exist.
pub(super) fn hidden() -> ApiError {
	ApiError::not_found("Budget not found.")
}

/// What a caller with no role on a budget is told when they name the
/// budget itself: Forbidden, as `BackendState::require_entity` answers on
/// every other endpoint and main's MCP tenancy test pins.
const STRANGER: &str = "You do not have access to this budget.";

/// For a call that names a row rather than its budget: a row in a book the
/// caller cannot see, or of a book that is gone, gets exactly the answer of
/// a row that does not exist, as `state::*_in` answers. A role that is
/// merely too small stays Forbidden.
pub(super) fn as_missing(error: ApiError, missing: &str) -> ApiError {
	let stranger = error.code == "ForbiddenException" && error.message == STRANGER;
	if stranger || error.code == "NotFoundException" {
		ApiError::not_found(missing)
	} else {
		error
	}
}

/// The caller's role on `entity`, read from the database. Only
/// `entity.owner_id` is the owner; a member row claiming that role gets a
/// viewer's reach, as `RoleLevel::granted_to_member` gives it.
pub(super) async fn role_of(
	conn: &impl openbudget_db::Read,
	entity: &Entity,
	user_id: Id<AuthAccount>,
) -> Result<Option<String>, ApiError> {
	let member = if entity.owner_id == user_id {
		None
	} else {
		member(conn, entity.id, user_id).await?
	};
	Ok(role_from(entity, user_id, member))
}

/// The caller's member row on a budget, if any. A caller that reads it
/// beside the budget itself passes both to [`check_member`].
pub(super) async fn member(
	conn: &impl openbudget_db::Read,
	entity_id: Id<Entity>,
	user_id: Id<AuthAccount>,
) -> Result<Option<EntityMember>, ApiError> {
	Ok(EntityMember::query()
		.filter(|m| m.entity_id.eq(entity_id) & m.user_id.eq(user_id))
		.first(conn)
		.await?)
}

fn role_from(entity: &Entity, user_id: Id<AuthAccount>, member: Option<EntityMember>) -> Option<String> {
	// An outside caller limited to other budgets has no role here.
	if !crate::api::state::budget_granted(entity.id) {
		return None;
	}
	if entity.owner_id == user_id {
		return Some("owner".to_owned());
	}
	member.map(|m| if m.role == "owner" { "viewer".to_owned() } else { m.role })
}

/// Checks the caller's current role on `entity` grants `level`. No role and
/// a role too small are both `ForbiddenException`, with different messages;
/// [`as_missing`] masks the first for a row-addressed call.
pub(super) async fn check(
	conn: &impl openbudget_db::Read,
	entity: &Entity,
	user_id: Id<AuthAccount>,
	level: RoleLevel,
) -> Result<String, ApiError> {
	granted(role_of(conn, entity, user_id).await?, level)
}

/// [`check`] with the caller's member row already read in the same snapshot
/// as `entity`.
pub(super) fn check_member(
	entity: &Entity,
	user_id: Id<AuthAccount>,
	member: Option<EntityMember>,
	level: RoleLevel,
) -> Result<String, ApiError> {
	granted(role_from(entity, user_id, member), level)
}

fn granted(role: Option<String>, level: RoleLevel) -> Result<String, ApiError> {
	match role {
		Some(role) if level.granted_by(&role) => Ok(role),
		Some(_) => Err(ApiError::forbidden("Your role on this budget does not allow this action.")),
		None => Err(ApiError::forbidden(STRANGER)),
	}
}

/// Loads the entity and the caller's role, then checks `level`.
///
/// Reads the database rather than `BackendState::require_entity`'s cache,
/// which can hold a removed role for a few seconds; the answers are the
/// same. Writes check again under their entity lock
/// ([`super::locks::entity`]); this first check only fails fast.
pub(super) async fn require(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	level: RoleLevel,
) -> Result<(Entity, String), ApiError> {
	let entity = Entity::query()
		.filter(|e| e.id.eq(entity_id))
		.first(&state.db)
		.await?
		.ok_or_else(hidden)?;
	let role = check(&state.db, &entity, user_id, level).await?;
	Ok((entity, role))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn role_table_matches_the_retired_entity_roles() {
		use RoleLevel::*;
		let all = [Viewer, Editor, Books, ManageMembers, Owner];
		let expect = |role: &str, allowed: &[RoleLevel]| {
			for level in all {
				assert_eq!(level.granted_by(role), allowed.contains(&level), "{role} {level:?}");
			}
		};
		expect("owner", &all);
		expect("admin", &[Viewer, Editor, Books, ManageMembers]);
		expect("editor", &[Viewer, Editor]);
		expect("accountant", &[Viewer, Books]);
		expect("viewer", &[Viewer]);
		expect("stranger", &[]);
	}

	#[test]
	fn an_admin_manages_everyone_below_admin() {
		assert!(can_manage("owner", "admin"));
		assert!(!can_manage("owner", "owner"));
		assert!(can_manage("admin", "editor"));
		assert!(can_manage("admin", "accountant"));
		assert!(can_manage("admin", "viewer"));
		assert!(!can_manage("admin", "admin"));
		assert!(!can_manage("admin", "owner"));
		assert!(!can_manage("editor", "viewer"));
	}
}
