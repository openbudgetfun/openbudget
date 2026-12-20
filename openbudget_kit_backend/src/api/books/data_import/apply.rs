use openbudget_core::migration::Entry;
use openbudget_core::migration::fold;
use openbudget_db::Category;
use openbudget_db::Envelope;
use openbudget_db::EnvelopeGoal;
use openbudget_db::MonthlyAllocation;
use openbudget_db::NewCategory;
use openbudget_db::NewEnvelope;
use openbudget_db::NewEnvelopeGoal;
use openbudget_db::NewMonthlyAllocation;
use sha2::Digest;
use sha2::Sha256;

use super::*;
use crate::api::budget::register::Register;
mod documents;
struct Run<'a> {
	reg: Register,
	user: User,
	e: &'a Entity,
	r: &'a DataImport,
	b: &'a Bundle,
	map: HashMap<String, HashMap<String, Option<Uuid>>>,
	progress: Value,
}
impl Run<'_> {
	fn tx(&self) -> &Tx {
		&self.reg.tx
	}

	fn seen(&self, kind: &str, key: &str) -> bool {
		self.map.get(kind).is_some_and(|m| m.contains_key(key))
	}

	fn target<T>(&self, kind: &str, key: &str) -> Outcome<Id<T>> {
		self.map
			.get(kind)
			.and_then(|m| m.get(key))
			.copied()
			.flatten()
			.map(Id::from_uuid)
			.ok_or_else(|| Error::validation(format!("Missing imported {kind}")))
	}

	async fn link(&mut self, kind: &str, key: &str, target: Option<Uuid>) -> Outcome<()> {
		NewDataImportLink {
			entity_id: self.e.id,
			scope: self.b.scope.clone(),
			kind: kind.into(),
			source_id: key.into(),
			target_id: target,
			data_import_id: self.r.id,
		}
		.insert(self.tx())
		.await?;
		self.map
			.entry(kind.into())
			.or_default()
			.insert(key.into(), target);
		Ok(())
	}

	fn inc(&mut self, key: &str) {
		self.progress[key] = json!(self.progress[key].as_u64().unwrap_or(0) + 1)
	}

	// PARITY-SEAM: replace with household::create_account_in_transaction.
	async fn accounts(&mut self) -> Outcome<()> {
		let mut rows = Account::query()
			.filter(|a| a.entity_id.eq(self.e.id))
			.all(self.tx())
			.await?;
		for a in &self.b.accounts {
			if self.seen("account", &a.id) {
				let k = self.target("account", &a.id)?;
				if !rows.iter().any(|x| {
					x.id == k && x.currency_code == a.currency && x.on_budget == a.on_budget
				}) {
					return Err(Error::validation(
						"The linked account was removed or changed",
					));
				}
				continue;
			}
			let mut name = if a.name.is_empty() {
				"Imported account".into()
			} else {
				a.name.clone()
			};
			if rows.iter().any(|x| fold(&x.name) == fold(&name)) {
				name = format!("{name} ({})", self.r.source)
			}
			let row = NewAccount {
				entity_id: self.e.id,
				name: name.chars().take(100).collect(),
				kind: a.kind.clone(),
				currency_code: a.currency.clone(),
				balance_source: "transactions".into(),
				balance_minor: 0,
				on_budget: a.on_budget,
				institution_id: None,
				plaid_connection_id: None,
				plaid_account_id: None,
				reported_balance_minor: None,
				reported_balance_at: None,
				ledger_account_id: None,
				reconciled_through_date: None,
				note: a.note.clone(),
				sort_order: rows.len() as i32,
				closed_at: None,
			}
			.insert(self.tx())
			.await?;
			self.link("account", &a.id, Some(row.id.uuid())).await?;
			rows.push(row);
			self.inc("accountsCreated");
		}
		Ok(())
	}

	// PARITY-SEAM: household::create_category, create_envelope and set_envelope_goal in this transaction.
	async fn plan(&mut self) -> Outcome<()> {
		let eid = self.e.id;
		let mut groups = Category::query()
			.filter(|a| a.entity_id.eq(eid))
			.all(self.tx())
			.await?;
		let mut envs = Envelope::query()
			.filter(|a| a.entity_id.eq(eid))
			.all(self.tx())
			.await?;
		let name = |s: &str| {
			if s.trim().is_empty() {
				"Imported".to_owned()
			} else {
				s.trim().chars().take(100).collect()
			}
		};
		for g in &self.b.groups {
			if self.seen("category", &g.id) {
				continue;
			}
			let name = name(&g.name);
			let k = if let Some(old) = groups.iter().find(|x| fold(&x.name) == fold(&name)) {
				old.id
			} else {
				let row = NewCategory {
					entity_id: eid,
					name,
					sort_order: groups
						.iter()
						.map(|g| g.sort_order)
						.max()
						.unwrap_or(-1)
						.saturating_add(1),
					is_hidden: g.hidden,
				}
				.insert(self.tx())
				.await?;
				let k = row.id;
				groups.push(row);
				k
			};
			self.link("category", &g.id, Some(k.uuid())).await?;
		}
		for x in &self.b.envelopes {
			let group = self.target("category", &x.group)?;
			if !groups.iter().any(|g| g.id == group) {
				return Err(Error::validation("Imported category no longer exists"));
			}
			if self.seen("envelope", &x.id) {
				let k = self.target("envelope", &x.id)?;
				if !envs.iter().any(|e| e.id == k) {
					return Err(Error::validation("Imported envelope no longer exists"));
				}
				continue;
			}
			let name = name(&x.name);
			let k = if let Some(old) = envs
				.iter()
				.find(|e| e.category_id == group && fold(&e.name) == fold(&name))
			{
				old.id
			} else {
				let order = envs
					.iter()
					.filter(|e| e.category_id == group)
					.map(|e| e.sort_order)
					.max()
					.unwrap_or(-1)
					.saturating_add(1);
				let row = NewEnvelope {
					entity_id: eid,
					category_id: group,
					name,
					sort_order: order,
					note: x.note.clone(),
					tax_category_code: None,
					default_ledger_account_id: None,
					is_hidden: x.hidden,
				}
				.insert(self.tx())
				.await?;
				self.inc("envelopesCreated");
				let k = row.id;
				envs.push(row);
				k
			};
			self.link("envelope", &x.id, Some(k.uuid())).await?;
		}
		for g in &self.b.goals {
			if self.seen("goal", &g.envelope) {
				continue;
			}
			let k = self.target("envelope", &g.envelope)?;
			let target = if EnvelopeGoal::query()
				.filter(|r| r.envelope_id.eq(k))
				.first(self.tx())
				.await?
				.is_some()
			{
				None
			} else {
				let goal = NewEnvelopeGoal {
					entity_id: eid,
					envelope_id: k,
					kind: g.kind.clone(),
					amount_minor: g.amount,
					target_date: g.date.map(|d| d.and_time(chrono::NaiveTime::MIN).and_utc()),
				}
				.insert(self.tx())
				.await?;
				self.inc("goalsCreated");
				Some(goal.id.uuid())
			};
			self.link("goal", &g.envelope, target).await?;
		}
		Ok(())
	}

	async fn entries(&mut self, rows: &[Entry], kind: &str) -> Outcome<()> {
		let banks = self
			.b
			.accounts
			.iter()
			.map(|a| (a.id.as_str(), a.on_budget))
			.collect::<HashMap<_, _>>();
		for t in rows {
			if self.seen(kind, &t.id) {
				continue;
			}
			let a: Id<Account> = self.target("account", &t.account)?;
			let on = banks.get(t.account.as_str()).copied().unwrap_or_default();
			let env = |x: &Option<String>| {
				x.as_deref()
					.map(|key| self.target::<Envelope>("envelope", key))
					.transpose()
			};
			let mut v = json!({"date":t.date,"memo":t.memo,"status":t.status});
			let external = if let Some(to) = &t.to {
				v["fromAccountId"] = json!(a);
				v["toStatus"] = json!(t.to_status);
				v["toAccountId"] = json!(self.target::<Account>("account", to)?);
				v["fromAmountMinor"] = json!(
					t.amount
						.checked_neg()
						.ok_or_else(|| Error::validation("Invalid transfer"))?
				);
				if on && banks.get(to.as_str()) == Some(&false) {
					v["envelopeId"] = json!(env(&t.lines[0].envelope)?)
				}
				None
			} else {
				v["accountId"] = json!(a);
				v["amountMinor"] = json!(t.amount);
				v["payeeName"] = json!(t.payee);
				v["description"] = json!(t.payee.as_deref().unwrap_or(""));
				let mut lines = vec![];
				for l in &t.lines {
					let envelope = if on { env(&l.envelope)? } else { None };
					lines.push(json!({"envelopeId":envelope,"amountMinor":l.amount,"memo":l.memo}))
				}
				v["lines"] = Value::Array(lines);
				let hash = format!("{:x}", Sha256::digest(format!("{}|{}", self.b.scope, t.id)));
				Some(format!("import:{}", &hash[..40]))
			};
			let (k, created) = self.reg.imported(v, external).await?;
			self.link(kind, &t.id, Some(k)).await?;
			self.inc(if !created {
				"skippedDuplicates"
			} else if t.to.is_some() {
				"transfersCreated"
			} else {
				"transactionsCreated"
			});
		}
		Ok(())
	}

	// PARITY-SEAM: household::create_monthly_allocation_if_absent.
	async fn allocations(&mut self, range: std::ops::Range<usize>) -> Outcome<()> {
		for a in &self.b.allocations[range] {
			let key = format!("{}@{}", a.envelope, a.month);
			if self.seen("allocation", &key) {
				continue;
			}
			let k = self.target("envelope", &a.envelope)?;
			if Envelope::query()
				.filter(|r| r.id.eq(k) & r.entity_id.eq(self.e.id))
				.first(self.tx())
				.await?
				.is_none()
			{
				return Err(Error::validation("Imported envelope no longer exists"));
			}
			let target = if MonthlyAllocation::query()
				.filter(|r| r.envelope_id.eq(k) & r.month.eq(a.month))
				.first(self.tx())
				.await?
				.is_some()
			{
				self.inc("skippedDuplicates");
				None
			} else {
				let row = NewMonthlyAllocation {
					entity_id: self.e.id,
					envelope_id: k,
					month: a.month,
					allocated_minor: a.amount,
				}
				.insert(self.tx())
				.await?;
				self.inc("allocationsCreated");
				Some(row.id.uuid())
			};
			self.link("allocation", &key, target).await?;
		}
		Ok(())
	}

	async fn close(&self) -> Outcome<()> {
		for a in self.b.accounts.iter().filter(|a| a.closed) {
			let k = self.target("account", &a.id)?;
			let mut row = Account::query()
				.filter(|r| r.id.eq(k) & r.entity_id.eq(self.e.id))
				.one(self.tx())
				.await?;
			if row.closed_at.is_none() && row.balance_minor == 0 {
				row.closed_at = Some(stamp());
				row.save(self.tx()).await?;
			}
		}
		Ok(())
	}
}
/// Each cursor advances in the transaction that saves the corresponding
/// source links, register deltas and import row. Retrying a failed batch
/// therefore starts at the last committed record.
pub(super) async fn step(tx: Tx, e: Entity, mut r: DataImport, user: User) -> Outcome<Value> {
	match r.status.as_str() {
		"applied" => return Ok(data_import_json(&r)),
		"discarded" => return Err(Error::validation("This import was discarded")),
		"previewed" | "applying" | "failed" => {}
		_ => return Err(Error::validation("Preview this import first")),
	}
	let parts = DataImportBlob::query()
		.filter(|x| x.data_import_id.eq(r.id) & x.name.eq("bundle".to_owned()))
		.order_by(|x| x.part_index.asc())
		.all(&tx)
		.await?;
	let encoded = parts.into_iter().map(|p| p.content).collect::<String>();
	let b: Bundle = serde_json::from_str(&encoded)
		.map_err(|_| Error::validation("Preview this import again"))?;
	if b.currency != e.base_currency_code && (!b.goals.is_empty() || !b.allocations.is_empty()) {
		return Err(Error::validation(
			"Import into a matching currency budget to keep assignments and targets.",
		));
	}
	if e.accounting_mode == "ledger" && !b.accounts.is_empty() {
		return Err(Error::validation(
			"Use bank statement import for a ledger budget.",
		));
	}
	if b.notes.iter().any(|n| n["code"] == "rowUnreadable") {
		return Err(Error::validation(
			"Resolve unreadable dates or amounts before applying.",
		));
	}
	if r.progress.is_none() {
		crate::api::budget::register::check_import(&tx, &e, &b).await?;
	}
	let phases = [
		("accounts", b.accounts.len()),
		("plan", b.groups.len() + b.envelopes.len() + b.goals.len()),
		("transactions", b.transactions.len()),
		("transfers", b.transfers.len()),
		("allocations", b.allocations.len()),
		(
			"documents",
			b.contacts.len() + b.invoices.len() + b.chart.len() + b.balances.len(),
		),
	];
	let total = phases.iter().map(|x| x.1).sum::<usize>();
	let progress = r.progress.as_ref().map(|p| p.0.clone()).unwrap_or_else(|| {
		json!({
			"phase":"accounts", "total":total, "done":0,
			"accountsCreated":0, "transactionsCreated":0, "transfersCreated":0,
			"envelopesCreated":0, "allocationsCreated":0, "goalsCreated":0,
			"skippedDuplicates":0, "contactsCreated":0, "invoicesCreated":0,
			"errors":[], "errorCount":0
		})
	});
	let mut map = HashMap::new();
	for l in links(&tx, &e, &b).await? {
		map.entry(l.kind)
			.or_insert_with(HashMap::new)
			.insert(l.source_id, l.target_id);
	}
	let mut run = Run {
		reg: Register::for_import(tx, user, e.clone()),
		user,
		r: &r,
		e: &e,
		b: &b,
		map,
		progress,
	};
	let done = number(&run.progress, "done")? as usize;
	let mut offset = 0;
	if done >= total {
		run.close().await?;
		clear(run.tx(), r.id).await?;
		run.progress["phase"] = json!("done");
	} else {
		for (phase, len) in phases {
			if done >= offset + len {
				offset += len;
				continue;
			}
			let start = done - offset;
			let end = len.min(
				start
					+ match phase {
						"transactions" | "transfers" => {
							if cfg!(test) {
								2
							} else {
								150
							}
						}
						"allocations" => 2000,
						_ => len,
					},
			);
			match phase {
				"accounts" => run.accounts().await?,
				"plan" => run.plan().await?,
				"transactions" => {
					run.entries(&b.transactions[start..end], "transaction")
						.await?
				}
				"transfers" => run.entries(&b.transfers[start..end], "transfer").await?,
				"allocations" => run.allocations(start..end).await?,
				_ => run.documents().await?,
			}
			run.progress["phase"] = json!(if phase == "documents" {
				"finish"
			} else {
				phase
			});
			run.progress["done"] = json!(offset + end);
			break;
		}
	}
	let Run { reg, progress, .. } = run;
	r.status = if done >= total { "applied" } else { "applying" }.into();
	r.applied_at = (done >= total).then(stamp);
	r.progress = Some(Json(progress));
	r.error = None;
	r.save(&reg.tx).await?;
	reg.finish().await?;
	Ok(data_import_json(&r))
}
