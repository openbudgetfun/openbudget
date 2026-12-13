//! Read kept originals through the private capability URLs used by the app.
//! The issuing session and the download each check book membership. Never
//! fetch a client-supplied URL or return a storage path.
use super::*;
use axum::{
	extract::Query,
	response::{IntoResponse, Response},
	routing::get,
};

pub(super) fn downloads(store: Store) -> Router {
	Router::new()
		.route("/private_files", get(download))
		.with_state(store)
}

async fn download(
	State(store): State<Store>,
	Query(q): Query<BTreeMap<String, String>>,
) -> Result<Response> {
	if q.get("method").map(String::as_str) != Some("temporaryFile")
		|| q.get("storage").map(String::as_str) != Some("private")
	{
		return Err(MISSING);
	}
	let key = q.get("key").filter(|k| k.len() == 64).ok_or(MISSING)?;
	let tx = store.db.begin().await.map_err(|_| INTERNAL)?;
	let found=rows(&tx,"SELECT f.content, e.payload::jsonb->>'mimeType', f.digest
      FROM file_grants g JOIN book_files f ON f.id=g.file_id AND f.book_id=g.book_id AND f.digest=g.file_digest
      JOIN entries e ON e.id=f.id AND e.book_id=f.book_id AND e.kind='receipt' AND e.payload::jsonb->>'digest'=f.digest
      JOIN books b ON b.id=g.book_id JOIN auth.accounts a ON a.id=g.account_id
      WHERE g.digest=$1 AND g.expires_unix>extract(epoch FROM now()) AND a.disabled_at IS NULL
      AND (a.locked_until IS NULL OR a.locked_until<=now())
      AND (b.owner_id=g.account_id OR EXISTS (SELECT FROM memberships m WHERE m.book_id=b.id AND m.account_id=g.account_id))
      FOR SHARE OF b,f",vec![Sql::Text(hash(key))]).await?;
	let row = found.first().ok_or(MISSING)?;
	let Sql::Bytes(bytes) = &row[0] else {
		return Err(INTERNAL);
	};
	let mime = string(&row[1])?;
	let disposition = match mime {
		"application/pdf" => "attachment; filename=\"document.pdf\"",
		"image/jpeg" | "image/png" | "image/webp" => "inline",
		_ => return Err(MISSING),
	};
	if format!("{:x}", Sha256::digest(bytes)) != string(&row[2])? {
		return Err(CONFLICT);
	}
	tx.commit().await.map_err(|_| INTERNAL)?;
	Ok((
		[
			("content-type", mime),
			("content-disposition", disposition),
			("cache-control", "private, no-store"),
			("x-content-type-options", "nosniff"),
			("content-security-policy", "default-src 'none'; sandbox"),
			("referrer-policy", "no-referrer"),
		],
		bytes.clone(),
	)
		.into_response())
}

fn kept(r: &V) -> bool {
	r["inboxUpload"] == true && !r["inboxKeptAt"].is_null()
}
fn stamp(r: &V) -> (Option<chrono::DateTime<Utc>>, &str) {
	(
		r["inboxKeptAt"].as_str().and_then(|v| v.parse().ok()),
		r["id"].as_str().unwrap_or_default(),
	)
}
impl Book {
	fn inbox_summary(&self, r: &V) -> V {
		let count = self
			.list("documentLink")
			.filter(|l| l["documentId"] == r["id"])
			.count();
		json!({"id":r["id"],"fileName":r["fileName"],"mimeType":r["mimeType"],"sizeBytes":r["sizeBytes"],
        "keptAt":r["inboxKeptAt"],"optimized":r["optimized"],"originalSizeBytes":r["originalSizeBytes"],
        "title":r["title"],"pageCount":r["pageCount"],"linkCount":count})
	}
	fn document(&self, key: &V) -> Result<&V> {
		let r = self.get("receipt", key)?;
		if !kept(r) {
			return Err(MISSING);
		}
		Ok(r)
	}
	pub(super) async fn receipts(&self, tx: &Tx, m: &str, a: &V) -> Result<V> {
		match m {
			"listInbox" => {
				let before = if a["beforeReceiptId"].is_null() {
					None
				} else {
					Some(stamp(self.document(&a["beforeReceiptId"])?))
				};
				let mut items = self
					.list("receipt")
					.filter(|r| kept(r) && before.is_none_or(|b| stamp(r) < b))
					.collect::<Vec<_>>();
				items.sort_by_key(|r| std::cmp::Reverse(stamp(r)));
				Ok(items
					.into_iter()
					.take(50)
					.map(|r| self.inbox_summary(r))
					.collect())
			}
			"listForJournal" => {
				if self.details["accountingMode"] != "ledger" {
					return Err(CONFLICT);
				}
				self.get("journal", &a["journalId"])?;
				let mut items = self
					.list("receipt")
					.filter(|r| r["journalId"] == a["journalId"])
					.collect::<Vec<_>>();
				items.sort_by_key(|r| r["createdAt"].as_str());
				Ok(items.into_iter().map(|r|json!({"id":r["id"],"fileName":r["fileName"],"mimeType":r["mimeType"],
                    "sizeBytes":r["sizeBytes"],"optimized":r["optimized"],"originalSizeBytes":r["originalSizeBytes"],"review":r["review"]})).collect())
			}
			"getInboxDownload" | "getDownload" => {
				let receipt = self.get("receipt", &a["receiptId"])?;
				if m == "getInboxDownload" {
					self.document(&a["receiptId"])?;
				} else if receipt["journalId"].is_null()
					|| self.details["accountingMode"] != "ledger"
				{
					return Err(MISSING);
				}
				let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
				let origin = crate::mcp::McpSettings::from_env()
					.map_err(|_| INTERNAL)?
					.public_url
					.origin()
					.ascii_serialization();
				write(
					tx,
					"DELETE FROM file_grants WHERE expires_unix<=extract(epoch FROM now())",
					vec![],
				)
				.await?;
				let issued=rows(tx,"INSERT INTO file_grants(id,account_id,book_id,file_id,digest,file_digest,expires_unix)
                    SELECT $1,$2,book_id,id,$3,digest,$4 FROM book_files WHERE id=$5 AND book_id=$6 AND digest=$7 RETURNING id",
                    vec![Sql::Uuid(Uuid::new_v4()),Sql::Uuid(self.user),Sql::Text(hash(&token)),Sql::Int(Utc::now().timestamp()+120),
                    Sql::Uuid(id(&receipt["id"])?),Sql::Uuid(self.key),Sql::Text(text(&receipt["digest"])?.into())]).await?;
				if issued.len() != 1 {
					return Err(MISSING);
				}
				Ok(format!(
					"{origin}/private_files?method=temporaryFile&storage=private&key={token}"
				)
				.into())
			}
			_ => Err(UNSUPPORTED),
		}
	}
	fn link_view(&self, l: &V) -> Result<V> {
		let mut v = json!({"id":l["id"],"documentId":l["documentId"],"suggested":l["suggested"]});
		if !l["transactionId"].is_null() {
			let t = self.get("transaction", &l["transactionId"])?;
			let bank = self.get("account", &t["accountId"])?;
			let label = if !t["payeeId"].is_null() {
				text(&self.get("payee", &t["payeeId"])?["name"])?
			} else {
				text(&t["description"]).or_else(|_| text(&bank["name"]))?
			};
			v["label"] = json!(label);
			v["transactionId"] = t["id"].clone();
			v["currencyCode"] = bank["currencyCode"].clone();
			v["date"] = t["date"].clone();
			v["amountMinor"] = t["amountMinor"].clone();
		} else {
			let bank = self.get("account", &l["accountId"])?;
			v["accountId"] = bank["id"].clone();
			v["label"] = bank["name"].clone();
		}
		Ok(v)
	}
	pub(super) fn documents(&mut self, m: &str, a: &V) -> Result<V> {
		self.editor()?;
		let doc = &a["documentId"];
		match m {
			"rename" => {
				let mut r = self.document(doc)?.clone();
				let title = a["title"].as_str().ok_or(INVALID)?.trim();
				if title.encode_utf16().count() > 150 || title.chars().any(char::is_control) {
					return Err(INVALID);
				}
				r["title"] = if title.is_empty() {
					V::Null
				} else {
					json!(title)
				};
				self.records.insert(id(doc)?, ("receipt".into(), r.clone()));
				Ok(self.inbox_summary(&r))
			}
			"link" => {
				self.document(doc)?;
				if a["transactionId"].is_null() == a["accountId"].is_null() {
					return Err(INVALID);
				}
				let mut count = 0;
				for l in self
					.list("documentLink")
					.filter(|l| l["documentId"] == *doc)
				{
					if l["transactionId"] == a["transactionId"] && l["accountId"] == a["accountId"]
					{
						return self.link_view(l);
					}
					count += 1;
				}
				if count >= 25 {
					return Err(CONFLICT);
				}
				let key = Uuid::new_v4();
				let l = json!({"id":key,"entityId":self.key,"documentId":doc,"transactionId":a["transactionId"],"accountId":a["accountId"],
                  "suggested":a["suggested"].as_bool().unwrap_or(false),"createdAt":now()});
				let reply = self.link_view(&l)?;
				self.records.insert(key, ("documentLink".into(), l));
				Ok(reply)
			}
			"unlink" => self.remove("documentLink", &a["linkId"]),
			"listLinks" | "listForTransaction" | "listForAccount" => {
				let field = match m {
					"listLinks" => {
						self.document(doc)?;
						"documentId"
					}
					"listForTransaction" => {
						self.get("transaction", &a["transactionId"])?;
						"transactionId"
					}
					_ => {
						self.get("account", &a["accountId"])?;
						"accountId"
					}
				};
				let mut links = self
					.list("documentLink")
					.filter(|l| l[field] == a[field])
					.collect::<Vec<_>>();
				links.sort_by_key(|l| l["createdAt"].as_str());
				links
					.into_iter()
					.take(50)
					.map(|l| {
						if m == "listLinks" {
							self.link_view(l)
						} else {
							Ok(self.inbox_summary(self.document(&l["documentId"])?))
						}
					})
					.collect()
			}
			_ => Err(UNSUPPORTED),
		}
	}
}
