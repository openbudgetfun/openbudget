use super::*;
pub(super) type Pid = Id<Payee>;
pub(super) type Env = Id<Envelope>;
pub(super) async fn payee(db: &impl Read, k: Pid) -> Result<Payee> {
	Payee::query()
		.filter(|p| p.id.eq(k))
		.first(db)
		.await?
		.ok_or_else(|| missing("Payee"))
}
pub(super) async fn rule(db: &impl Read, k: Id<TransactionRule>) -> Result<TransactionRule> {
	TransactionRule::query()
		.filter(|p| p.id.eq(k))
		.first(db)
		.await?
		.ok_or_else(|| missing("Transaction rule"))
}
fn rule_json(r: &TransactionRule) -> Value {
	json!({
	"id": r.id,
	"entityId": r.entity_id,
	"payeeId": r.payee_id,
	"envelopeId": r.envelope_id,
	"enabled": r.enabled,
	"createdAt": r.created_at.to_rfc3339()
	})
}
fn name(v: &Value) -> Result<&str> {
	v["name"]
		.as_str()
		.map(str::trim)
		.filter(|n| !n.is_empty())
		.ok_or_else(|| invalid("Name is required"))
}

impl Register {
	pub(super) async fn ensure_envelope(&self, k: Book, env: Env) -> Result<()> {
		let row = Envelope::query()
			.filter(|e| e.id.eq(env))
			.first(&self.tx)
			.await?
			.ok_or_else(|| missing("Envelope"))?;
		if row.entity_id != k {
			return Err(ApiError::forbidden("Envelope belongs to another entity"));
		}
		Ok(())
	}
	pub(super) async fn named(&self, k: Book, name: &str) -> Result<Option<Payee>> {
		Ok(Payee::query()
			.filter(|p| p.entity_id.eq(k) & p.name.eq(name.to_owned()))
			.first(&self.tx)
			.await?)
	}
	pub(super) async fn create_payee(&self, k: Book, name: &str) -> Result<Payee> {
		if let Some(p) = self.named(k, name).await? {
			return Ok(p);
		}
		Ok(NewPayee {
			entity_id: k,
			name: name.into(),
		}
		.insert(&self.tx)
		.await?)
	}
	pub(super) async fn for_payee(&self, k: Book, pid: Pid) -> Result<Option<TransactionRule>> {
		let r = TransactionRule::query()
			.filter(|r| r.payee_id.eq(pid))
			.first(&self.tx)
			.await?;
		if r.as_ref().is_some_and(|r| r.entity_id != k) {
			return Err(invalid("A transaction rule belongs to another entity"));
		}
		Ok(r)
	}
	pub(super) async fn matching(&self, k: Book, pid: Pid) -> Result<Option<Env>> {
		Ok(self
			.for_payee(k, pid)
			.await?
			.filter(|r| r.enabled)
			.map(|r| r.envelope_id))
	}
	pub(super) async fn parties(&mut self, endpoint: &str, m: &str, v: &Value) -> Result<Value> {
		let k = *self.books.keys().next().ok_or_else(|| missing("Budget"))?;
		let rules = endpoint == "transactionRule";
		if !matches!(
			m,
			"list" | "get" | "lastUsedEnvelopeId" | "findMatchingEnvelope" | "suggest" | "stats"
		) {
			if self.book(k)?.archived_at.is_some() {
				return Err(invalid(if rules {
					"An archived entity rejects transaction-rule changes"
				} else {
					"An archived entity rejects payee changes"
				}));
			}
			self.changes.push(Change(k, None, None));
		}
		if rules {
			return self.rules(k, m, v).await;
		}
		let tx = &self.tx;
		if m == "list" {
			let rows = Payee::query()
				.filter(|p| p.entity_id.eq(k))
				.order_by(|p| p.name.asc())
				.order_by(|p| p.id.asc())
				.all(tx)
				.await?;
			return Ok(json!(rows.iter().map(payee_json).collect::<Vec<_>>()));
		}
		if m == "create" {
			return Ok(json!(payee_json(&self.create_payee(k, name(v)?).await?)));
		}
		if m == "stats" {
			return self.payee_stats(k).await;
		}
		let mut p = payee(
			tx,
			id(
				v,
				if m == "merge" {
					"sourcePayeeId"
				} else {
					"payeeId"
				},
			)?,
		)
		.await?;
		if p.entity_id != k {
			return Err(missing("Payee"));
		}
		match m {
			"update" if !v["name"].is_null() => {
				let n = name(v)?;
				if n != p.name {
					if self.named(k, n).await?.is_some() {
						return Err(invalid("A payee with this name already exists"));
					}
					p.name = n.into();
					p.save(tx).await?;
				}
			}
			"lastUsedEnvelopeId" => return self.last_used(k, p.id).await,
			"merge" | "delete" => {
				let target: Option<Pid> = if m == "merge" {
					let target = id(v, "targetPayeeId")?;
					if target == p.id {
						return Err(invalid("A payee cannot merge into itself"));
					}
					if payee(tx, target).await?.entity_id != k {
						return Err(invalid("Payees must belong to the same entity"));
					}
					Some(target)
				} else {
					None
				};
				let target_rule = if let Some(pid) = target {
					self.for_payee(k, pid).await?
				} else {
					None
				};
				if let Some(mut source) = self.for_payee(k, p.id).await? {
					if let Some(other) = target_rule {
						if source.envelope_id != other.envelope_id {
							return Err(invalid(
								"The payees have rules for different envelopes; align them before merging",
							));
						}
						if source.enabled != other.enabled {
							return Err(invalid(
								"The payees have rules with different enabled states; align them before merging",
							));
						}
					} else if let Some(pid) = target {
						source.payee_id = pid;
						source.save(tx).await?
					}
				}
				let rows = Transaction::query()
					.filter(|t| t.payee_id.eq(Some(p.id)))
					.all(tx)
					.await?;
				for t in &rows {
					if t.entity_id != k {
						return Err(ApiError::forbidden(
							"A transaction belongs to another entity",
						));
					}
					self.changes.push(Change::row(t));
				}
				Transaction::update()
					.filter(|t| t.entity_id.eq(k) & t.payee_id.eq(Some(p.id)))
					.set(|t| t.payee_id, target)
					.run(tx)
					.await?;
				for mut rec in RecurringTransaction::query()
					.filter(|r| r.payee_id.eq(Some(p.id)))
					.all(tx)
					.await?
				{
					if rec.entity_id != k {
						return Err(invalid("A recurring transaction belongs to another entity"));
					}
					rec.payee_id = target;
					rec.save(tx).await?;
				}
				let result = if target.is_some() {
					json!(rows.len())
				} else {
					json!(payee_json(&p))
				};
				p.destroy(tx).await?;
				return Ok(result);
			}
			_ => {}
		}
		Ok(json!(payee_json(&p)))
	}
	async fn last_used(&self, k: Book, pid: Pid) -> Result<Value> {
		let mut cursor = None;
		loop {
			let mut q =
				Transaction::query().filter(|t| t.entity_id.eq(k) & t.payee_id.eq(Some(pid)));
			if let Some((d, key)) = cursor {
				q = q.filter(|t| t.date.lt(d) | (t.date.eq(d) & t.id.lt(key)))
			}
			let rows = q
				.order_by(|t| t.date.desc())
				.order_by(|t| t.id.desc())
				.limit(200)
				.all(&self.tx)
				.await?;
			let Some(last) = rows.last() else {
				return Ok(Value::Null);
			};
			cursor = Some((last.date, last.id));
			let ids = rows.iter().map(|t| t.id).collect::<Vec<_>>();
			let lines = TransactionLine::query()
				.filter(|l| l.transaction_id.in_list(ids))
				.all(&self.tx)
				.await?;
			for t in &rows {
				if let Some(env) = lines
					.iter()
					.filter(|l| l.transaction_id == t.id && l.envelope_id.is_some())
					.min_by_key(|l| {
						(
							std::cmp::Reverse(l.amount_minor.unsigned_abs()),
							l.envelope_id,
							l.id,
						)
					})
					.and_then(|l| l.envelope_id)
				{
					self.ensure_envelope(k, env).await.map_err(|_| {
						invalid("A transaction line points at an envelope of another entity")
					})?;
					return Ok(json!(env.to_string()));
				}
			}
			if rows.len() < 200 {
				return Ok(Value::Null);
			}
		}
	}
	/// Rules the year's history points to: payees without a rule whose
	/// categorised spending of the last year went at least four times in
	/// five to one category, at least three times. The most used first, at
	/// most five.
	async fn suggest(&self, k: Book) -> Result<Value> {
		let tx = &self.tx;
		let ruled = TransactionRule::query()
			.filter(|r| r.entity_id.eq(k))
			.all(tx)
			.await?
			.into_iter()
			.map(|r| r.payee_id)
			.collect::<std::collections::BTreeSet<_>>();
		let since = chrono::Utc::now() - chrono::Duration::days(365);
		let rows = Transaction::query()
			.filter(|t| t.entity_id.eq(k) & t.date.gte(since))
			.all(tx)
			.await?;
		let payee_of = rows
			.iter()
			.filter_map(|t| t.payee_id.filter(|p| !ruled.contains(p)).map(|p| (t.id, p)))
			.collect::<std::collections::BTreeMap<_, _>>();
		// Each transaction's category is its largest categorised line, as
		// "last used" reads it.
		let mut largest = std::collections::BTreeMap::new();
		let ids = payee_of.keys().copied().collect::<Vec<_>>();
		for chunk in ids.chunks(500) {
			for l in TransactionLine::query()
				.filter(|l| l.transaction_id.in_list(chunk.to_vec()))
				.all(tx)
				.await?
			{
				// Only what the person chose points to a rule.
				let Some(env) = l.envelope_id.filter(|_| l.filing.is_none()) else { continue };
				let size = l.amount_minor.unsigned_abs();
				let entry = largest.entry(l.transaction_id).or_insert((size, env));
				if size > entry.0 {
					*entry = (size, env);
				}
			}
		}
		let mut counts: std::collections::BTreeMap<Pid, std::collections::BTreeMap<Env, usize>> =
			std::collections::BTreeMap::new();
		for (t, (_, env)) in &largest {
			if let Some(p) = payee_of.get(t) {
				*counts.entry(*p).or_default().entry(*env).or_default() += 1;
			}
		}
		let mut found = vec![];
		for (p, envs) in counts {
			let total: usize = envs.values().sum();
			let Some((env, n)) = envs.into_iter().max_by_key(|(env, n)| (*n, std::cmp::Reverse(*env))) else {
				continue;
			};
			if n >= 3 && n * 5 >= total * 4 {
				found.push((n, p, env));
			}
		}
		found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
		Ok(json!(found
			.into_iter()
			.take(5)
			.map(|(n, p, env)| json!({"payeeId": p, "envelopeId": env, "count": n}))
			.collect::<Vec<_>>()))
	}
	/// Each payee's last year in the budget's own currency: how many
	/// transactions, the money out and in, and the latest date. Payees with
	/// nothing in the year are left out.
	async fn payee_stats(&self, k: Book) -> Result<Value> {
		let since = chrono::Utc::now() - chrono::Duration::days(365);
		let rows = Transaction::query()
			.filter(|t| t.entity_id.eq(k) & t.date.gte(since))
			.all(&self.tx)
			.await?;
		let mut stats: std::collections::BTreeMap<Pid, (usize, i64, i64, chrono::DateTime<chrono::Utc>)> =
			std::collections::BTreeMap::new();
		for t in &rows {
			let Some(p) = t.payee_id else { continue };
			let entry = stats.entry(p).or_insert((0, 0, 0, t.date));
			entry.0 += 1;
			if t.base_amount_minor < 0 {
				entry.1 = entry.1.saturating_add(t.base_amount_minor.saturating_neg());
			} else {
				entry.2 = entry.2.saturating_add(t.base_amount_minor);
			}
			entry.3 = entry.3.max(t.date);
		}
		Ok(json!(stats
			.into_iter()
			.map(|(p, (count, out, inflow, last))| json!({
				"payeeId": p,
				"count": count,
				"outMinor": out,
				"inMinor": inflow,
				"lastDate": last.format("%Y-%m-%d").to_string(),
			}))
			.collect::<Vec<_>>()))
	}
	async fn rules(&self, k: Book, m: &str, v: &Value) -> Result<Value> {
		let tx = &self.tx;
		if m == "suggest" {
			return self.suggest(k).await;
		}
		if m == "list" {
			let rows = TransactionRule::query()
				.filter(|r| r.entity_id.eq(k))
				.order_by(|r| r.created_at.asc())
				.order_by(|r| r.id.asc())
				.all(tx)
				.await?;
			return Ok(json!(rows.iter().map(rule_json).collect::<Vec<_>>()));
		}
		let checked = async |env| -> Result<Env> {
			self.ensure_envelope(k, env).await.map_err(|err| {
				if err.status.is_server_error() {
					err
				} else {
					ApiError::not_found("Envelope not found in this entity")
				}
			})?;
			Ok(env)
		};
		if matches!(m, "create" | "upsert" | "findMatchingEnvelope") {
			let pid = id(v, "payeeId")?;
			if payee(tx, pid).await?.entity_id != k {
				return Err(ApiError::not_found("Payee not found in this entity"));
			}
			if m == "findMatchingEnvelope" {
				let env = self.matching(k, pid).await?;
				if let Some(env) = env {
					self.ensure_envelope(k, env)
						.await
						.map_err(|_| invalid("A rule points at an envelope of another entity"))?;
				}
				return Ok(json!(env.map(|x| x.to_string())));
			}
			let env = checked(id(v, "envelopeId")?).await?;
			let r = if let Some(mut r) = self.for_payee(k, pid).await? {
				if m == "create" {
					return Err(invalid("A rule already exists for this payee"));
				}
				r.envelope_id = env;
				r.enabled = v["enabled"].as_bool().unwrap_or(true);
				r.save(tx).await?;
				r
			} else {
				NewTransactionRule {
					entity_id: k,
					payee_id: pid,
					envelope_id: env,
					enabled: true,
				}
				.insert(tx)
				.await?
			};
			return Ok(rule_json(&r));
		}
		let mut r = rule(tx, id(v, "ruleId")?).await?;
		if r.entity_id != k {
			return Err(missing("Transaction rule"));
		}
		if m == "update" {
			if let Some(env) = optional(v, "envelopeId")? {
				r.envelope_id = checked(env).await?
			}
			if let Some(b) = v["enabled"].as_bool() {
				r.enabled = b
			}
			r.save(tx).await?;
		}
		let result = rule_json(&r);
		if m == "delete" {
			r.destroy(tx).await?;
		}
		Ok(result)
	}
}
