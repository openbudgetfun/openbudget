//! People who share an entity: the owner, members with roles and pending
//! invitations, ported from the retired `MemberService`.
//!
//! The owner is `entity.owner_id` and never has a member row. Only the owner
//! manages admins; admins manage editors, accountants and viewers. Nobody
//! can change or remove the owner here. An invitation link carries a random
//! token; only its SHA-256 hash is stored, it works once, and it expires
//! after seven days. With an email it can only be accepted by an account
//! that signed in with that address.

use std::collections::HashMap;
use std::collections::HashSet;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Duration;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Entity;
use openbudget_db::EntityInvite;
use openbudget_db::EntityMember;
use openbudget_db::Id;
use openbudget_db::NewEntityInvite;
use openbudget_db::NewEntityMember;
use openbudget_db::Timestamp;
use serde::Serialize;

use super::access;
use crate::api::state::RoleLevel;
use super::args::Args;
use super::locks;
use crate::api::budget::EntityWire;
use crate::api::budget::entity_json;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::mail::Mail;

/// How long an invitation link works.
const INVITE_LIFETIME_DAYS: i64 = 7;

/// Most pending invitations one entity may hold at once.
const MAX_PENDING_INVITES: u64 = 20;

/// Most people, owner included, one entity may hold.
const MAX_MEMBERS: u64 = 50;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MemberWire {
	user_id: String,
	role: String,
	/// A name or email to show, when the person's account has one.
	label: Option<String>,
	is_you: bool,
	/// When they joined; `None` for the owner.
	joined_at: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InviteWire {
	id: String,
	entity_id: String,
	email: Option<String>,
	role: String,
	expires_at: String,
	created_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InviteCreatedWire {
	invite: InviteWire,
	/// The secret for the join link. Shown once.
	token: String,
	email_sent: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InvitePreviewWire {
	entity_name: String,
	entity_kind: String,
	role: String,
	invited_by: Option<String>,
	expires_at: String,
	already_member: bool,
}

fn invite_wire(row: &EntityInvite) -> InviteWire {
	InviteWire {
		id: row.id.to_string(),
		entity_id: row.entity_id.to_string(),
		email: row.email.clone(),
		role: row.role.clone(),
		expires_at: row.expires_at.to_rfc3339(),
		created_at: row.created_at.to_rfc3339(),
	}
}

/// The retired `_requireCanManage`: owner as a target is a validation error,
/// anything else outside the actor's reach is forbidden.
fn require_can_manage(actor: &str, target: &str) -> Result<(), ApiError> {
	if target == "owner" {
		return Err(ApiError::validation(
			"A budget has one owner, set when it is created.",
		));
	}
	if !access::ROLES.contains(&target) {
		return Err(ApiError::validation("Unknown role"));
	}
	if !access::can_manage(actor, target) {
		return Err(ApiError::forbidden("You cannot manage this person's role."));
	}
	Ok(())
}

/// The role a member row grants. A row claiming "owner" (the owner is
/// `entity.owner_id`, never a row) or an unknown role grants a viewer's
/// rights, as `access::role_of` reads it, so it is shown and managed as one.
fn member_role(stored: &str) -> &str {
	if stored != "owner" && access::ROLES.contains(&stored) { stored } else { "viewer" }
}

fn normalize_email(raw: Option<&str>) -> Result<Option<String>, ApiError> {
	let Some(email) = raw.map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()) else {
		return Ok(None);
	};
	// The earlier server measured UTF-16 code units, as its strings did.
	let valid = email.encode_utf16().count() <= 254
		&& !email.chars().any(char::is_whitespace)
		&& email
			.split_once('@')
			.is_some_and(|(local, domain)| {
				!local.is_empty()
					&& !domain.contains('@')
					&& domain
						.split_once('.')
						.is_some_and(|(host, tld)| !host.is_empty() && !tld.is_empty())
			});
	if !valid {
		return Err(ApiError::validation("Enter a valid email address."));
	}
	Ok(Some(email))
}

fn new_token() -> String {
	let mut bytes = [0u8; 32];
	bytes[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
	bytes[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
	format!("obi_{}", URL_SAFE_NO_PAD.encode(bytes))
}

fn hash_token(token: &str) -> String {
	BackendState::sha256_hex(token.as_bytes())
}

fn is_open(invite: &EntityInvite, now: Timestamp) -> bool {
	invite.accepted_at.is_none() && invite.revoked_at.is_none() && invite.expires_at > now
}

/// The verified email addresses of `user_id`, lower-cased. An invitation
/// bound to an address joins only someone who proved they receive mail
/// there.
async fn emails_of(state: &BackendState, user_id: Id<AuthAccount>) -> Result<HashSet<String>, ApiError> {
	let system = state.db.system("openbudget-members");
	let rows = leptoskit_auth::EmailAddress::query()
		.filter(|e| e.account_id.eq(user_id) & e.verified_at.is_not_null())
		.all(&system)
		.await?;
	Ok(rows
		.into_iter()
		.map(|row| row.address.to_string().to_lowercase())
		.collect())
}

/// An email to show for each of `user_ids` in the people list: the primary
/// verified address, else any verified one. People without one are left out.
///
/// The earlier server showed a profile name first; native accounts hold no
/// name, so a verified address is the only label there is.
async fn labels_of(
	state: &BackendState,
	user_ids: Vec<Id<AuthAccount>>,
) -> Result<HashMap<Id<AuthAccount>, String>, ApiError> {
	if user_ids.is_empty() {
		return Ok(HashMap::new());
	}
	let system = state.db.system("openbudget-members");
	let rows = leptoskit_auth::EmailAddress::query()
		.filter(|e| e.account_id.in_list(user_ids) & e.verified_at.is_not_null())
		.all(&system)
		.await?;
	let mut labels = HashMap::new();
	for row in rows.iter().filter(|row| row.is_primary).chain(rows.iter()) {
		labels
			.entry(row.account_id)
			.or_insert_with(|| row.address.to_string());
	}
	Ok(labels)
}

fn manager(user_id: Id<AuthAccount>) -> locks::Actor {
	locks::Actor::User(user_id, RoleLevel::ManageMembers)
}

pub(super) async fn list(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<MemberWire>, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let (entity, _) = access::require(state, user_id, entity_id, RoleLevel::Viewer).await?;
	let mut members = EntityMember::query()
		.filter(|m| m.entity_id.eq(entity_id))
		.all(&state.db)
		.await?;
	members.sort_by_key(|m| m.created_at);
	let mut ids = vec![entity.owner_id];
	ids.extend(members.iter().map(|m| m.user_id));
	let labels = labels_of(state, ids).await?;
	let mut out = vec![MemberWire {
		user_id: entity.owner_id.to_string(),
		role: "owner".to_owned(),
		label: labels.get(&entity.owner_id).cloned(),
		is_you: entity.owner_id == user_id,
		joined_at: None,
	}];
	out.extend(members.iter().map(|m| MemberWire {
		user_id: m.user_id.to_string(),
		role: member_role(&m.role).to_owned(),
		label: labels.get(&m.user_id).cloned(),
		is_you: m.user_id == user_id,
		joined_at: Some(m.created_at.to_rfc3339()),
	}));
	Ok(out)
}

pub(super) async fn list_invites(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<Vec<InviteWire>, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	access::require(state, user_id, entity_id, RoleLevel::ManageMembers).await?;
	let now = leptoskit_db::now();
	let mut rows = EntityInvite::query()
		.filter(|i| i.entity_id.eq(entity_id) & i.accepted_at.is_null() & i.revoked_at.is_null() & i.expires_at.gt(now))
		.all(&state.db)
		.await?;
	rows.sort_by(|a, b| b.created_at.cmp(&a.created_at));
	Ok(rows.iter().map(invite_wire).collect())
}

pub(super) async fn invite(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<InviteCreatedWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let role = args.str("role")?.to_owned();
	let email = normalize_email(args.opt_str("email")?)?;
	let (_, caller_role) = access::require(state, user_id, entity_id, RoleLevel::ManageMembers).await?;
	require_can_manage(&caller_role, &role)?;
	let token = new_token();
	let (entity, row) = state
		.db
		.transaction(async |tx| {
			// The role may have changed since the first check.
			let entity = locks::entity(tx, entity_id, locks::Mode::NoKeyUpdate, manager(user_id)).await?;
			let current = access::check(tx, &entity, user_id, RoleLevel::ManageMembers).await?;
			require_can_manage(&current, &role)?;
			if entity.archived_at.is_some() {
				return Err(ApiError::validation("This budget is archived."));
			}
			let now = leptoskit_db::now();
			let pending = EntityInvite::query()
				.filter(|i| {
					i.entity_id.eq(entity_id) & i.accepted_at.is_null() & i.revoked_at.is_null() & i.expires_at.gt(now)
				})
				.count(tx)
				.await?;
			if pending >= MAX_PENDING_INVITES {
				return Err(ApiError::validation(
					"Too many open invitations. Cancel some first.",
				));
			}
			let members = EntityMember::query()
				.filter(|m| m.entity_id.eq(entity_id))
				.count(tx)
				.await?;
			if members + 1 >= MAX_MEMBERS {
				return Err(ApiError::validation("This budget is full."));
			}
			let row = NewEntityInvite {
				entity_id,
				email: email.clone(),
				role: role.clone(),
				token_hash: hash_token(&token),
				invited_by_id: Some(user_id),
				expires_at: now + Duration::days(INVITE_LIFETIME_DAYS),
				accepted_at: None,
				accepted_by_id: None,
				revoked_at: None,
			}
			.insert(tx)
			.await?;
			Ok::<_, ApiError>((entity, row))
		})
		.await?;
	let link = join_link(&state.public_origin, &token);
	let email_sent = match (&email, state.auth_mailer.as_ref(), link) {
		(Some(to), Some(mailer), Some(link)) => {
			let inviter = labels_of(state, vec![user_id]).await?.remove(&user_id);
			let mail = invite_mail(to, &entity.name, &role, &link, inviter.as_deref());
			// The invite stands when delivery fails; the link can still be shared.
			mailer.send(mail).await.is_ok()
		}
		_ => false,
	};
	Ok(InviteCreatedWire {
		invite: invite_wire(&row),
		token,
		email_sent,
	})
}

/// The word for a role in invitations.
fn role_label(role: &str) -> &'static str {
	match role {
		"admin" => "an admin",
		"editor" => "an editor",
		"accountant" => "the accountant",
		"viewer" => "a viewer",
		_ => "a member",
	}
}

/// Keeps user text on one line, then escapes it for HTML.
fn plain(value: &str) -> String {
	value
		.chars()
		.map(|c| if c.is_control() { ' ' } else { c })
		.collect::<String>()
		.trim()
		.to_owned()
}

fn html_escape(value: &str) -> String {
	value
		.replace('&', "&amp;")
		.replace('<', "&lt;")
		.replace('>', "&gt;")
		.replace('"', "&quot;")
		.replace('\'', "&#39;")
}

/// The join link for an email, or `None` when the configured origin is not
/// an http(s) URL with a host, as the earlier `joinUrlFor` decided: no mail
/// goes out with a link that cannot open the app. Only the origin is kept;
/// the path is always `/join`.
fn join_link(origin: &str, token: &str) -> Option<String> {
	let origin = url::Url::parse(origin.trim()).ok()?;
	if !matches!(origin.scheme(), "http" | "https") || origin.host_str().is_none_or(str::is_empty) {
		return None;
	}
	let mut link = origin;
	link.set_path("/join");
	link.set_fragment(None);
	link.query_pairs_mut().clear().append_pair("invite", token);
	Some(link.to_string())
}

fn invite_mail(to: &str, entity_name: &str, role: &str, link: &str, inviter: Option<&str>) -> Mail {
	let name = plain(entity_name);
	let who = inviter.map_or_else(|| "Someone".to_owned(), plain);
	let role = role_label(role);
	let text = format!(
		"{who} invited you to join \"{name}\" on OpenBudget as {role}.\n\nOpen this link to accept. It works once and expires in 7 days:\n{link}\n"
	);
	let html = format!(
		"<p>{} invited you to join <strong>{}</strong> on OpenBudget as {role}.</p><p><a href=\"{}\">Accept the invitation</a>. The link works once and expires in 7 days.</p>",
		html_escape(&who),
		html_escape(&name),
		html_escape(&link)
	);
	Mail {
		to: to.to_owned(),
		reply_to: None,
		subject: format!("Join {name} on OpenBudget"),
		text,
		html,
	}
}

pub(super) async fn revoke_invite(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<(), ApiError> {
	let invite_id = args.id::<EntityInvite>("inviteId")?;
	let invite = EntityInvite::query()
		.filter(|i| i.id.eq(invite_id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Invite not found"))?;
	let (_, caller_role) = access::require(state, user_id, invite.entity_id, RoleLevel::ManageMembers)
		.await
		.map_err(|e| access::as_missing(e, "Invite not found"))?;
	require_can_manage(&caller_role, &invite.role)?;
	// Entity, then invite: the order acceptance and entity deletion take,
	// so a revoke and an accept queue instead of one overwriting the other.
	state
		.db
		.transaction(async |tx| {
			let entity = locks::entity(tx, invite.entity_id, locks::Mode::NoKeyUpdate, manager(user_id)).await?;
			let caller_role = access::check(tx, &entity, user_id, RoleLevel::ManageMembers).await?;
			locks::rows_in(tx, "entity_invite", entity.id, &[invite_id.uuid()], locks::Mode::Update).await?;
			let Some(current) = EntityInvite::query()
				.filter(|i| i.id.eq(invite_id) & i.entity_id.eq(entity.id))
				.first(tx)
				.await?
			else {
				return Ok(());
			};
			require_can_manage(&caller_role, &current.role)?;
			if current.accepted_at.is_some() || current.revoked_at.is_some() {
				return Ok(());
			}
			EntityInvite::update()
				.filter(|i| i.id.eq(invite_id))
				.set(|i| i.revoked_at, Some(leptoskit_db::now()))
				.run(tx)
				.await?;
			Ok::<_, ApiError>(())
		})
		.await
}

/// Finds an open invite by its token. A used, cancelled, expired or unknown
/// token is the same "not found", so a token cannot be probed.
async fn open_invite(conn: &impl openbudget_db::Read, token: &str) -> Result<EntityInvite, ApiError> {
	let hash = hash_token(token);
	EntityInvite::query()
		.filter(|i| i.token_hash.eq(hash))
		.first(conn)
		.await?
		.filter(|invite| is_open(invite, leptoskit_db::now()))
		.ok_or_else(|| ApiError::not_found("Invite not found"))
}

pub(super) async fn preview_invite(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<InvitePreviewWire, ApiError> {
	let invite = open_invite(&state.db, args.str("token")?).await?;
	let entity = Entity::query()
		.filter(|e| e.id.eq(invite.entity_id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Invite not found"))?;
	let role = access::role_of(&state.db, &entity, user_id).await?;
	let invited_by = match invite.invited_by_id {
		Some(inviter) => labels_of(state, vec![inviter]).await?.remove(&inviter),
		None => None,
	};
	Ok(InvitePreviewWire {
		entity_name: entity.name,
		entity_kind: entity.kind,
		role: invite.role,
		invited_by,
		expires_at: invite.expires_at.to_rfc3339(),
		already_member: role.is_some(),
	})
}

pub(super) async fn accept_invite(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<EntityWire, ApiError> {
	let token = args.str("token")?.to_owned();
	let emails = emails_of(state, user_id).await?;
	let entity = state
		.db
		.transaction(async |tx| {
			// Entity first, then the invite, as entity deletion (whose cascade
			// reaches the invite) and revocation take them; the invite is read
			// again once both are held.
			let seen = open_invite(tx, &token).await?;
			let entity = locks::entity(tx, seen.entity_id, locks::Mode::NoKeyUpdate, locks::Actor::System)
				.await
				.map_err(|e| access::as_missing(e, "Invite not found"))?;
			locks::rows_in(tx, "entity_invite", entity.id, &[seen.id.uuid()], locks::Mode::Update).await?;
			let invite = open_invite(tx, &token).await?;
			if invite.id != seen.id || entity.archived_at.is_some() {
				return Err(ApiError::not_found("Invite not found"));
			}
			// Someone who already belongs keeps their role, and the invite
			// stays open for the person it was meant for.
			if access::role_of(tx, &entity, user_id).await?.is_some() {
				return Ok(entity);
			}
			// The cap is checked again here, under the book's lock: two
			// invitations issued while one seat was left cannot both join.
			let members = EntityMember::query()
				.filter(|m| m.entity_id.eq(entity.id))
				.count(tx)
				.await?;
			if members + 1 >= MAX_MEMBERS {
				return Err(ApiError::validation("This budget is full."));
			}
			if let Some(email) = &invite.email
				&& !emails.contains(email)
			{
				return Err(ApiError::forbidden(
					"This invitation is for another email address.",
				));
			}
			NewEntityMember {
				entity_id: entity.id,
				user_id,
				role: invite.role.clone(),
				invited_by_id: invite.invited_by_id,
			}
			.insert(tx)
			.await?;
			EntityInvite::update()
				.filter(|i| i.id.eq(invite.id))
				.set(|i| i.accepted_at, Some(leptoskit_db::now()))
				.set(|i| i.accepted_by_id, Some(user_id))
				.run(tx)
				.await?;
			Ok::<_, ApiError>(entity)
		})
		.await?;
	state.invalidate_entity(entity.id);
	Ok(entity_json(&entity))
}

pub(super) async fn change_role(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<MemberWire, ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let target = args.id::<AuthAccount>("userId")?;
	let role = args.str("role")?.to_owned();
	access::require(state, user_id, entity_id, RoleLevel::ManageMembers).await?;
	let member = state
		.db
		.transaction(async |tx| {
			let entity = locks::entity(tx, entity_id, locks::Mode::NoKeyUpdate, manager(user_id)).await?;
			let caller_role = access::check(tx, &entity, user_id, RoleLevel::ManageMembers).await?;
			let mut member = EntityMember::query()
				.filter(|m| m.entity_id.eq(entity_id) & m.user_id.eq(target))
				.first(tx)
				.await?
				.ok_or_else(|| ApiError::not_found("Member not found"))?;
			require_can_manage(&caller_role, member_role(&member.role))?;
			require_can_manage(&caller_role, &role)?;
			member.role = role.clone();
			member.save(tx).await?;
			Ok::<_, ApiError>(member)
		})
		.await?;
	state.invalidate_entity(entity_id);
	let label = labels_of(state, vec![target]).await?.remove(&target);
	Ok(MemberWire {
		user_id: member.user_id.to_string(),
		role: member.role,
		label,
		is_you: target == user_id,
		joined_at: Some(member.created_at.to_rfc3339()),
	})
}

pub(super) async fn remove(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	args: &Args<'_>,
) -> Result<(), ApiError> {
	let entity_id = args.id::<Entity>("entityId")?;
	let target = args.id::<AuthAccount>("userId")?;
	let leaving = target == user_id;
	if !leaving {
		access::require(state, user_id, entity_id, RoleLevel::ManageMembers).await?;
	}
	state
		.db
		.transaction(async |tx| {
			// Leaving needs no role; managing someone else is checked again
			// under the lock.
			let actor = if leaving { locks::Actor::System } else { manager(user_id) };
			let entity = locks::entity(tx, entity_id, locks::Mode::NoKeyUpdate, actor).await?;
			let member = EntityMember::query()
				.filter(|m| m.entity_id.eq(entity_id) & m.user_id.eq(target))
				.first(tx)
				.await?;
			if !leaving {
				let caller_role = access::check(tx, &entity, user_id, RoleLevel::ManageMembers).await?;
				let member = member
					.as_ref()
					.ok_or_else(|| ApiError::not_found("Member not found"))?;
				require_can_manage(&caller_role, member_role(&member.role))?;
			}
			let member = member.ok_or_else(|| ApiError::not_found("Member not found"))?;
			member.destroy(tx).await?;
			Ok::<_, ApiError>(())
		})
		.await?;
	state.invalidate_entity(entity_id);
	Ok(())
}
