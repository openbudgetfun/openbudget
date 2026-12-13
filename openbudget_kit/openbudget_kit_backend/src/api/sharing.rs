use super::*;

fn manages(actor: &str, role: &str) -> bool {
	matches!(role, "editor" | "viewer" | "accountant" | "admin")
		&& (actor == "owner" || actor == "admin" && role != "admin")
}
pub(super) async fn join(tx: &Tx, user: Uuid, m: &str, a: &V) -> Result<V> {
	let digest = hash(text(&a["token"])?);
	let rows_found=rows(tx,"SELECT b.id,b.details FROM books b JOIN entries e ON b.id=e.book_id WHERE e.kind='invite' AND e.payload::jsonb->>'hash'=$1 FOR UPDATE OF b",vec![Sql::Text(digest.clone())]).await?;
	let r = rows_found.first().ok_or(MISSING)?;
	let details = decode(&r[1])?;
	// Re-read after taking the lock so two acceptances cannot consume one link.
	let invites=rows(tx,"SELECT id,payload FROM entries WHERE book_id=$1 AND kind='invite' AND payload::jsonb->>'hash'=$2",vec![r[0].clone(),Sql::Text(digest)]).await?;
	let invite = invites.first().ok_or(MISSING)?;
	let data = decode(&invite[1])?;
	let role = text(&data["role"])?;
	if !manages("owner", role)
		|| text(&data["expiresAt"])?
			.parse::<chrono::DateTime<Utc>>()
			.map_err(|_| INVALID)?
			<= Utc::now()
	{
		return Err(MISSING);
	}
	if let Some(email) = data["email"].as_str() {
		if rows(
			tx,
			"SELECT id FROM auth.emails WHERE account_id=$1 AND address=$2 AND verified_at IS NOT NULL",
			vec![Sql::Uuid(user), Sql::Text(email.to_lowercase())],
		)
		.await?
		.is_empty()
		{
			return Err(DENIED);
		}
	}
	let member = id(&details["ownerId"])? == user
		|| !rows(
			tx,
			"SELECT id FROM memberships WHERE book_id=$1 AND account_id=$2",
			vec![r[0].clone(), Sql::Uuid(user)],
		)
		.await?
		.is_empty();
	if m == "previewInvite" {
		return Ok(
			json!({"entityName":details["name"],"entityKind":details["kind"],"role":role,"expiresAt":data["expiresAt"],"alreadyMember":member}),
		);
	}
	if member {
		return Err(CONFLICT);
	}
	write(
		tx,
		"INSERT INTO memberships(id,book_id,account_id,role) VALUES($1,$2,$3,$4)",
		vec![
			Sql::Uuid(Uuid::new_v4()),
			r[0].clone(),
			Sql::Uuid(user),
			Sql::Text(role.into()),
		],
	)
	.await?;
	write(
		tx,
		"DELETE FROM entries WHERE id=$1 AND book_id=$2",
		vec![invite[0].clone(), r[0].clone()],
	)
	.await?;
	Ok(details)
}
impl Book {
	pub(super) async fn members(&mut self, tx: &Tx, m: &str, a: &V) -> Result<V> {
		let role = self.role.as_str();
		let book = Sql::Uuid(self.key);
		match m {
			"list" => {
				let owner = id(&self.details["ownerId"])?;
				let mut result =
					vec![json!({"userId":owner,"role":"owner","isYou":owner==self.user})];
				for row in rows(
					tx,
					"SELECT account_id,role FROM memberships WHERE book_id=$1",
					vec![book],
				)
				.await?
				{
					let Sql::Uuid(uid) = row[0] else {
						return Err(INTERNAL);
					};
					result
						.push(json!({"userId":uid,"role":string(&row[1])?,"isYou":uid==self.user}));
				}
				Ok(result.into())
			}
			"invite" => {
				if !manages(role, text(&a["role"])?) {
					return Err(DENIED);
				}
				let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
				let mut invite=self.put("invite",json!({"hash":hash(&token),"role":a["role"],"email":a["email"],"expiresAt":(Utc::now()+chrono::Duration::days(7)).to_rfc3339()}))?;
				invite.as_object_mut().unwrap().remove("hash");
				Ok(json!({"invite":invite,"token":token,"emailSent":false}))
			}
			"listInvites" if matches!(role, "owner" | "admin") => Ok(self
				.list("invite")
				.filter(|v| v["expiresAt"].as_str().is_some_and(|d| d > now().as_str()))
				.cloned()
				.map(|mut v| {
					v.as_object_mut().unwrap().remove("hash");
					v
				})
				.collect()),
			"revokeInvite" => {
				if !manages(role, text(&self.get("invite", &a["inviteId"])?["role"])?) {
					return Err(DENIED);
				}
				self.remove("invite", &a["inviteId"])
			}
			"changeRole" | "remove" => {
				let target = id(&a["userId"])?;
				let params = vec![book, Sql::Uuid(target)];
				let found = rows(
					tx,
					"SELECT role FROM memberships WHERE book_id=$1 AND account_id=$2",
					params.clone(),
				)
				.await?;
				let old = string(&found.first().ok_or(MISSING)?[0])?;
				if !(manages(role, old) || m == "remove" && self.user == target) {
					return Err(DENIED);
				}
				if m == "remove" {
					write(
						tx,
						"DELETE FROM memberships WHERE book_id=$1 AND account_id=$2",
						params,
					)
					.await?;
					return Ok(V::Null);
				}
				let new = text(&a["role"])?;
				if !manages(role, new) {
					return Err(DENIED);
				}
				let mut p = params;
				p.push(Sql::Text(new.into()));
				write(
					tx,
					"UPDATE memberships SET role=$3 WHERE book_id=$1 AND account_id=$2",
					p,
				)
				.await?;
				Ok(json!({"userId":target,"role":new,"isYou":false}))
			}
			_ => Err(DENIED),
		}
	}
}
