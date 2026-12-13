use super::*;
use std::collections::BTreeSet;

pub(super) fn month(v: &V) -> Result<i32> {
	let n = v.as_i64().ok_or(INVALID)?;
	if !(190001..=999912).contains(&n) || !(1..=12).contains(&(n % 100)) {
		return Err(INVALID);
	}
	Ok(n as i32)
}
pub(super) fn month_of(d: NaiveDate) -> i32 {
	d.year() * 100 + d.month() as i32
}
pub(super) fn next(m: i32) -> i32 {
	if m % 100 == 12 { m + 89 } else { m + 1 }
}

impl Book {
	pub(super) fn plan(&mut self, s: &str, m: &str, a: &V) -> Result<V> {
		match (s, m) {
			("purchase", "listPreferences") => {
				return Ok(self.list("preference").cloned().collect());
			}
			("notice", "list") => {
				let mut out: Vec<_> = self
					.list("notice")
					.filter(|n| {
						a["includeClosed"] == true
							|| matches!(n["status"].as_str(), Some("open" | "challenged"))
					})
					.collect();
				out.sort_by_cached_key(|n| {
					n["deadlines"]
						.as_array()
						.into_iter()
						.flatten()
						.filter_map(|d| d["dueOn"].as_str())
						.min()
						.unwrap_or("9999")
						.to_owned()
				});
				return Ok(json!(out));
			}
			("entity", "get") => return Ok(self.details.clone()),
			("budget", "getMonth") => return self.snapshot(month(&a["month"])?),
			("report", "netWorth" | "netWorthHistory") => {
				return self.worth(a, m == "netWorthHistory");
			}
			("report", "ageOfMoney") => return self.age(),
			("budget", "listTemplates") => return Ok(self.list("template").cloned().collect()),
			("budget", "getTemplateLines") => {
				return Ok(self.get("template", &a["templateId"])?["lines"].clone());
			}
			("report", "monthSummaries") => {
				let mut i = month(&a["fromMonth"])?;
				let end = month(&a["toMonth"])?;
				let mut out = vec![];
				while i <= end {
					if out.len() >= 120 {
						return Err(INVALID);
					}
					out.push(self.snapshot(i)?["summary"].clone());
					i = next(i)
				}
				return Ok(out.into());
			}
			("report", "spending") => return self.spending(a),
			(
				"category" | "envelope" | "envelopeGoal" | "recurringTransaction" | "wallet",
				"list",
			) => return Ok(self.list(s).cloned().collect()),
			("category" | "envelope", "get") => return self.get(s, &a[format!("{s}Id")]).cloned(),
			_ => self.editor()?,
		}
		match (s, m) {
			("purchase", "savePreference") => {
				if !matches!(
					text(&a["topic"])?,
					"home"
						| "travel" | "family"
						| "work" | "enjoyment"
						| "security" | "freedom"
						| "other"
				) || !(1..=5).contains(&amount(&a["importance"])?)
				{
					return Err(INVALID);
				}
				self.put("preference",json!({"id":a["id"],"topic":a["topic"],"statement":name(&a["statement"])?,"importance":a["importance"]}))
			}
			("purchase", "deletePreference") => self.remove("preference", &a["id"]),
			("notice", "create") => {
				let mut v = a["draft"].clone();
				name(&v["issuer"])?;
				date(&v["issuedOn"])?;
				if !v["id"].is_null()
					|| !v["createdAt"].is_null()
					|| amount(&v["fullAmountMinor"])? < 0
					|| openbudget_money::currency_for_code(text(&v["currencyCode"])?).is_none()
				{
					return Err(INVALID);
				}
				if v["remindByEmail"] == true {
					return Err(UNSUPPORTED);
				}
				for deadline in v["deadlines"].as_array().ok_or(INVALID)? {
					date(&deadline["dueOn"])?;
				}
				v["status"] = "open".into();
				v["paidMinor"] = V::Null;
				v["paidOn"] = V::Null;
				if v["stages"].as_array().ok_or(INVALID)?.is_empty() {
					v["stages"] = json!([{"amountMinor":v["fullAmountMinor"]}]);
				}
				self.put("notice", v)
			}
			("notice", "update" | "delete") => {
				let mut v = self.get("notice", &a["noticeId"])?.clone();
				if m == "delete" {
					self.remove("notice", &v["id"])?;
					return Ok(v);
				}
				if a["remindByEmail"] == true {
					return Err(UNSUPPORTED);
				}
				for f in ["status", "paidMinor", "paidOn", "remindByEmail"] {
					if !a[f].is_null() {
						v[f] = a[f].clone()
					}
				}
				if v["status"] == "paid" {
					date(&v["paidOn"])?;
					if amount(&v["paidMinor"])? < 0 {
						return Err(INVALID);
					}
				}
				self.put("notice", v)
			}
			("entity", "archive" | "unarchive") if self.role == "owner" => {
				self.details["archivedAt"] = if m == "archive" {
					now().into()
				} else {
					V::Null
				};
				Ok(self.details.clone())
			}
			("category" | "envelope", "create" | "update") => {
				let mut v = if m == "create" {
					json!({"isHidden":false,"sortOrder":self.list(s).count(),"name":name(&a["name"])?})
				} else {
					self.get(s, &a[format!("{s}Id")])?.clone()
				};
				if !a["name"].is_null() {
					v["name"] = name(&a["name"])?.into()
				}
				if let Some(h) = a["isHidden"].as_bool() {
					v["isHidden"] = h.into()
				}
				if s == "envelope" {
					if !a["categoryId"].is_null() {
						v["categoryId"] = a["categoryId"].clone()
					}
					self.get("category", &v["categoryId"])?;
					for f in ["note", "taxCategoryCode", "defaultLedgerAccountId"] {
						if !a[f].is_null() {
							v[f] = a[f].clone()
						}
					}
					if a["clearTaxCategoryCode"] == true {
						v["taxCategoryCode"] = V::Null
					}
					if a["clearDefaultLedgerAccount"] == true {
						v["defaultLedgerAccountId"] = V::Null
					}
					if !v["defaultLedgerAccountId"].is_null() {
						self.get("chart", &v["defaultLedgerAccountId"])?;
					}
				}
				self.put(s, v)
			}
			("category" | "envelope" | "account", "reorder") => {
				let mut out = vec![];
				let mut seen = BTreeSet::new();
				for k in a[format!("{s}Ids")].as_array().ok_or(INVALID)? {
					let mut v = self.get(s, k)?.clone();
					if !seen.insert(id(k)?) || s == "envelope" && v["categoryId"] != a["categoryId"]
					{
						return Err(INVALID);
					}
					v["sortOrder"] = out.len().into();
					out.push(self.put(s, v)?);
				}
				Ok(out.into())
			}
			("category", "delete") => {
				if self
					.list("envelope")
					.any(|v| v["categoryId"] == a["categoryId"])
				{
					return Err(CONFLICT);
				}
				self.remove(s, &a["categoryId"])
			}
			("envelope", "delete") => {
				let key = &a["envelopeId"];
				if self
					.list("allocation")
					.chain(self.list("envelopeGoal"))
					.chain(self.list("lifeGoal"))
					.chain(self.list("template").flat_map(lines))
					.any(|v| v["envelopeId"] == *key)
					|| self
						.list("transaction")
						.any(|t| lines(t).any(|l| l["envelopeId"] == *key))
				{
					return Err(CONFLICT);
				}
				self.remove(s, key)
			}
			("envelopeGoal", "upsert") => {
				self.get("envelope", &a["envelopeId"])?;
				if amount(&a["amountMinor"])? <= 0 {
					return Err(INVALID);
				}
				match text(&a["kind"])? {
					"targetByDate" => {
						date(&a["targetDate"])?;
					}
					"targetBalance" | "monthlyFunding" => {}
					_ => return Err(INVALID),
				}
				let old = self
					.list(s)
					.find(|v| v["envelopeId"] == a["envelopeId"])
					.cloned()
					.unwrap_or_default();
				self.put(s,json!({"id":old["id"],"createdAt":old["createdAt"],"envelopeId":a["envelopeId"],"kind":a["kind"],"amountMinor":a["amountMinor"],"targetDate":a["targetDate"]}))
			}
			("envelopeGoal", "delete") => self.remove(s, &a["goalId"]),
			("budget", "deleteTemplate") => self.remove("template", &a["templateId"]),
			("budget", "saveTemplate" | "copyMonth" | "applyTemplate") => {
				let source = if m == "applyTemplate" {
					self.get("template", &a["templateId"])?["lines"]
						.as_array()
						.ok_or(INTERNAL)?
						.clone()
				} else {
					let source_month = month(
						&a[if m == "copyMonth" {
							"fromMonth"
						} else {
							"month"
						}],
					)?;
					self.list("allocation")
						.filter(|v| v["month"] == source_month)
						.cloned()
						.collect::<Vec<_>>()
				};
				if m == "saveTemplate" {
					let mut template = self.put("template", json!({"name":name(&a["name"])?}))?;
					template["lines"]=source.iter().map(|v|json!({"id":Uuid::new_v4(),"templateId":template["id"],"envelopeId":v["envelopeId"],"allocatedMinor":v["allocatedMinor"]})).collect();
					return self.put("template", template);
				}
				let target = month(&a[if m == "copyMonth" { "toMonth" } else { "month" }])?;
				self.records
					.retain(|_, (k, v)| k != "allocation" || v["month"] != target);
				for line in source {
					self.assign(
						target,
						&line["envelopeId"],
						amount(&line["allocatedMinor"])?,
						false,
					)?;
				}
				self.snapshot(target)
			}
			("budget", "moveMoney" | "setAllocations") => {
				let mon = month(&a["month"])?;
				if m == "moveMoney" {
					let n = amount(&a["amountMinor"])?;
					if n <= 0 || a["fromEnvelopeId"] == a["toEnvelopeId"] {
						return Err(INVALID);
					}
					for (key, delta) in [(&a["fromEnvelopeId"], -n), (&a["toEnvelopeId"], n)] {
						if !key.is_null() {
							self.assign(mon, key, delta, true)?;
						}
					}
				} else {
					let mut seen = BTreeSet::new();
					for alloc in a["allocations"].as_array().ok_or(INVALID)? {
						let key = &alloc["envelopeId"];
						if !seen.insert(id(key)?) {
							return Err(INVALID);
						}
						self.assign(mon, key, amount(&alloc["allocatedMinor"])?, false)?;
					}
				}
				self.snapshot(mon)
			}
			_ => Err(UNSUPPORTED),
		}
	}
	fn assign(&mut self, mon: i32, key: &V, n: i64, relative: bool) -> Result<()> {
		self.get("envelope", key)?;
		let old = self
			.list("allocation")
			.find(|v| v["envelopeId"] == *key && v["month"] == mon)
			.cloned();
		let mut v = old.unwrap_or_else(|| json!({"envelopeId":key,"month":mon,"allocatedMinor":0}));
		let value = if relative {
			safe(n as i128 + amount(&v["allocatedMinor"])? as i128)?
		} else {
			n
		};
		if value == 0 {
			if !v["id"].is_null() {
				self.remove("allocation", &v["id"])?;
			}
		} else {
			v["allocatedMinor"] = value.into();
			self.put("allocation", v)?;
		}
		Ok(())
	}

	// Sparse monthly fold. Negative balances consume next month's ready money,
	// while only positive balances carry forward inside an envelope.
	pub(super) fn snapshot(&self, mon: i32) -> Result<V> {
		let mut flows: BTreeMap<Uuid, BTreeMap<i32, (i128, i128)>> = BTreeMap::new();
		let (
			mut income,
			mut uncategorized,
			mut unassigned,
			mut allocated,
			mut activity,
			mut future,
		) = (0i128, 0i128, 0i128, 0i128, 0i128, 0i128);
		for v in self.list("allocation") {
			let i = month(&v["month"])?;
			let n = amount(&v["allocatedMinor"])? as i128;
			if i > mon {
				future += n;
			} else {
				flows
					.entry(id(&v["envelopeId"])?)
					.or_default()
					.entry(i)
					.or_default()
					.0 += n;
				unassigned -= n;
			}
		}
		for t in self.list("transaction") {
			let i = month_of(date(&t["date"])?);
			if i > mon || self.get("account", &t["accountId"])?["onBudget"] != true {
				continue;
			}
			for l in lines(t) {
				let n = amount(&l["baseAmountMinor"])? as i128;
				if l["envelopeId"].is_null() {
					unassigned += n;
					if i == mon && t["transferId"].is_null() {
						if n > 0 {
							income += n
						} else {
							uncategorized += n
						}
					}
				} else {
					flows
						.entry(id(&l["envelopeId"])?)
						.or_default()
						.entry(i)
						.or_default()
						.1 += n
				}
			}
		}
		let (mut last, mut available) = (0i128, 0i128);
		let mut envelopes = vec![];
		for e in self.list("envelope") {
			let mut carry = 0i128;
			let mut data = flows.remove(&id(&e["id"])?).unwrap_or_default();
			let (n, spent) = data.remove(&mon).unwrap_or_default();
			for (i, (assigned, change)) in data {
				let close = carry + assigned + change;
				if close < 0 {
					unassigned += close;
					if next(i) == mon {
						last -= close
					}
				}
				carry = close.max(0);
			}
			let balance = carry + n + spent;
			available += balance;
			allocated += n;
			activity += spent;
			let goal = self
				.list("envelopeGoal")
				.find(|v| v["envelopeId"] == e["id"]);
			let mut gap = 0;
			if let Some(g) = goal {
				let target = amount(&g["amountMinor"])? as i128;
				gap = match g["kind"].as_str() {
					Some("monthlyFunding") => target - n,
					Some("targetByDate") => {
						let d = date(&g["targetDate"])?;
						let count = ((d.year() - mon / 100) * 12 + d.month() as i32 - mon % 100 + 1)
							.max(1) as i128;
						((target - carry).max(0) + count - 1) / count - n
					}
					_ => target - balance,
				};
			}
			envelopes.push(json!({"envelope":e,"goal":goal,"carryoverMinor":safe(carry)?,"allocatedMinor":safe(n)?,"activityMinor":safe(spent)?,"availableMinor":safe(balance)?,"goalUnderfundedMinor":safe(gap.max(0))?}));
		}
		if !flows.is_empty() {
			return Err(CONFLICT);
		}
		envelopes.sort_by_key(|v| v["envelope"]["sortOrder"].as_i64());
		let mut categories: Vec<_> = self.list("category").collect();
		categories.sort_by_key(|v| v["sortOrder"].as_i64());
		Ok(
			json!({"entityId":self.key,"month":mon,"currencyCode":self.details["baseCurrencyCode"],"categories":categories,"envelopes":envelopes,
 "summary":{"month":mon,"incomeMinor":safe(income)?,"uncategorizedMinor":safe(uncategorized)?,"fxDifferenceMinor":0,"allocatedMinor":safe(allocated)?,"activityMinor":safe(activity)?,"overspentLastMonthMinor":safe(last)?,"assignedInFutureMinor":safe(future)?,"readyToAssignMinor":safe(unassigned-future)?,"availableMinor":safe(available)?}}),
		)
	}
	fn spending(&self, a: &V) -> Result<V> {
		let (from, to) = (month(&a["fromMonth"])?, month(&a["toMonth"])?);
		if from > to {
			return Err(INVALID);
		}
		let mut grouped = BTreeMap::new();
		for t in self.reportable()? {
			let mon = month_of(date(&t["date"])?);
			if !(from..=to).contains(&mon) {
				continue;
			}
			for l in lines(t) {
				let group = match text(&a["grouping"])? {
					"payee" => self.get("payee", &t["payeeId"]).ok(),
					"envelope" => self.get("envelope", &l["envelopeId"]).ok(),
					"category" => self
						.get("envelope", &l["envelopeId"])
						.ok()
						.and_then(|e| self.get("category", &e["categoryId"]).ok()),
					_ => return Err(INVALID),
				};
				let key = group.and_then(|g| g["id"].as_str());
				let label = group
					.and_then(|g| g["name"].as_str())
					.unwrap_or("Uncategorized");
				let entry = grouped
					.entry((key, label, (a["byMonth"] == true).then_some(mon)))
					.or_insert((0i128, 0i128, BTreeSet::new()));
				let n = amount(&l["baseAmountMinor"])? as i128;
				entry.0 += (-n).max(0);
				entry.1 += n.max(0);
				entry.2.insert(id(&t["id"])?);
			}
		}
		grouped.into_iter().map(|((key,label,mon),(out,inc,count))|Ok(json!({"groupId":key,"name":label,"month":mon,"outflowMinor":safe(out)?,"inflowMinor":safe(inc)?,"transactionCount":count.len()}))).collect::<Result<Vec<_>>>().map(V::from)
	}
}
pub(super) fn lines(t: &V) -> impl Iterator<Item = &V> {
	t["lines"].as_array().into_iter().flatten()
}
