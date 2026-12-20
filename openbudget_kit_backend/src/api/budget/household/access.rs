//! Member management rules the shared role table does not cover.
//!
//! [`RoleLevel::granted_by`] is the earlier server's role table and decides
//! what a role may do. This module adds which roles a member may be given and
//! whom an owner or admin may manage, as the retired `EntityRoles` did.

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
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

/// Loads the entity and the caller's role, then checks `level`.
///
/// An unknown entity is `NotFoundException`; an entity the caller cannot
/// see, or a role that does not grant `level`, is `ForbiddenException`.
pub(super) async fn require(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	level: RoleLevel,
) -> Result<(Entity, String), ApiError> {
	state.require_entity(user_id, entity_id, level).await
}

/// Reads the caller's role again inside a write transaction, after its row
/// locks. [`require`] answers from a short-lived cache before the
/// transaction, so a role removed while the write waited is not used.
pub(super) async fn recheck(
	conn: &impl openbudget_db::Read,
	entity: &Entity,
	user_id: Id<AuthAccount>,
	level: RoleLevel,
) -> Result<(), ApiError> {
	match super::members::role_of(conn, entity, user_id).await? {
		Some(role) if level.granted_by(&role) => Ok(()),
		Some(_) => Err(ApiError::forbidden("Your role on this budget does not allow this action.")),
		None => Err(ApiError::forbidden("You do not have access to this budget.")),
	}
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
