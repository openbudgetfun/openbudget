//! What each entity role may do, as the retired `EntityRoles` table defined.
//!
//! [`BackendState::require_entity`] answers who the caller is on the entity;
//! this module answers whether that role grants the permission an RPC needs.
//! The shared role scale only has viewer, editor and owner, so admin and
//! accountant are checked here rather than ranked there.

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::Id;

use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

/// One capability an RPC needs on an entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Permission {
	Read,
	Write,
	#[allow(dead_code, reason = "the ledger endpoints of a later workstream check it; the role table already grants it")]
	Books,
	ManageMembers,
	Owner,
}

/// Every role the API accepts, in display order.
pub(super) const ROLES: &[&str] = &["owner", "admin", "editor", "accountant", "viewer"];

/// Whether `role` grants `permission`.
// PARITY-SEAM: security branch `RoleLevel::granted_by` (with `Books` and `ManageMembers`) implements this table.
pub(super) fn grants(role: &str, permission: Permission) -> bool {
	match role {
		"owner" => true,
		"admin" => permission != Permission::Owner,
		"editor" => matches!(permission, Permission::Read | Permission::Write),
		"accountant" => matches!(permission, Permission::Read | Permission::Books),
		"viewer" => permission == Permission::Read,
		_ => false,
	}
}

/// Whether `actor` may invite, re-role or remove someone holding `target`.
/// An admin manages editors, accountants and viewers, never another admin.
// PARITY-SEAM: security branch `RoleLevel::ManageMembers`.
pub(super) fn can_manage(actor: &str, target: &str) -> bool {
	match actor {
		"owner" => target != "owner",
		"admin" => target != "owner" && target != "admin",
		_ => false,
	}
}

/// Loads the entity and the caller's role, then checks `permission`.
///
/// An unknown entity is `NotFoundException`; an entity the caller cannot
/// see, or a role without the permission, is `ForbiddenException`.
pub(super) async fn require(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	entity_id: Id<Entity>,
	permission: Permission,
) -> Result<(Entity, String), ApiError> {
	let (entity, role) = state
		.require_entity(user_id, entity_id, RoleLevel::Viewer)
		.await?;
	if !grants(&role, permission) {
		return Err(ApiError::forbidden(
			"Your role on this budget does not allow this action.",
		));
	}
	Ok((entity, role))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn role_table_matches_the_retired_entity_roles() {
		use Permission::*;
		let all = [Read, Write, Books, ManageMembers, Owner];
		let expect = |role: &str, allowed: &[Permission]| {
			for permission in all {
				assert_eq!(
					grants(role, permission),
					allowed.contains(&permission),
					"{role} {permission:?}"
				);
			}
		};
		expect("owner", &all);
		expect("admin", &[Read, Write, Books, ManageMembers]);
		expect("editor", &[Read, Write]);
		expect("accountant", &[Read, Books]);
		expect("viewer", &[Read]);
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
