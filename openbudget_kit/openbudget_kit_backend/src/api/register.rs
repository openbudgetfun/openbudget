use super::budget::lines;
use super::*;
use openbudget_money::{
	convert_minor_units, currency_decimals_for_code as decimals, currency_for_code,
};

impl Book {
	fn change_balance(&mut self, key: &V, n: i64) -> Result<V> {
		let mut account = self.get("account", key)?.clone();
		if account["balanceSource"] == "valuations" {
			return Err(CONFLICT);
		}
		account["balanceMinor"] =
			safe(amount(&account["balanceMinor"])? as i128 + n as i128)?.into();
		self.put("account", account)
	}
	fn payee(&mut self, n: &V) -> Result<V> {
		let label = name(n)?;
		let found = self.list("payee").find(|v| v["name"] == label).cloned();
		if let Some(v) = found {
			return Ok(v);
		}
		self.put("payee", json!({"__className__":"Payee","name":label}))
	}
	pub(super) fn new_account(&mut self, a: &V) -> Result<V> {
		let cur = text(&a["currencyCode"])?;
		if currency_for_code(cur).is_none()
			|| !matches!(
				text(&a["kind"])?,
				"cash"
					| "checking" | "savings"
					| "creditCard" | "loan"
					| "mortgage" | "investment"
					| "crypto" | "property"
					| "vehicle" | "otherAsset"
					| "otherLiability"
			) {
			return Err(INVALID);
		}
		let kind = text(&a["kind"])?;
		let budgetable = matches!(kind, "cash" | "checking" | "savings" | "creditCard");
		let default_value = matches!(
			kind,
			"crypto" | "investment" | "vehicle" | "property" | "otherAsset"
		);
		let source = if a["balanceSource"].is_null() {
			if default_value {
				"valuations"
			} else {
				"transactions"
			}
		} else {
			text(&a["balanceSource"])?
		};
		let on_budget = a["onBudget"].as_bool().unwrap_or(budgetable);
		if !matches!(source, "transactions" | "valuations")
			|| (!budgetable && on_budget)
			|| (source == "valuations" && budgetable)
			|| (source == "transactions" && matches!(kind, "crypto" | "vehicle" | "property"))
		{
			return Err(INVALID);
		}
		if !a["plaidConnectionId"].is_null() || !a["plaidAccountId"].is_null() {
			return Err(UNSUPPORTED);
		}
		let acc=self.put("account",json!({"__className__":"Account","name":name(&a["name"])?,"kind":a["kind"],"currencyCode":cur,"balanceSource":source,"institutionId":a["institutionId"],"onBudget":on_budget,"balanceMinor":0,"note":a["note"],"sortOrder":self.list("account").count()}))?;
		let opening = if a["openingBalanceMinor"].is_null() {
			0
		} else {
			amount(&a["openingBalanceMinor"])?
		};
		if opening != 0 || source == "valuations" {
			let when = if a["openingDate"].is_null() {
				let tz: chrono_tz::Tz = text(&self.details["timeZone"])?
					.parse()
					.map_err(|_| INVALID)?;
				Utc::now().with_timezone(&tz).date_naive()
			} else {
				date(&a["openingDate"])?
			};
			if source == "valuations" {
				self.valuations(
					"setValuation",
					&json!({"accountId":acc["id"],"valuationDate":when,"valueMinor":opening}),
				)?;
				return self.get("account", &acc["id"]).cloned();
			}
			self.post(&json!({"accountId":acc["id"],"date":when,"amountMinor":a["openingBalanceMinor"],"description":"Opening balance","status":"cleared","fxRate":a["fxRate"]}),"openingBalance",None)?;
		}
		self.link(self.get("account", &acc["id"])?.clone())
	}
	fn view(&self, t: &V) -> Result<V> {
		let account = self.get("account", &t["accountId"])?;
		let payee = self.get("payee", &t["payeeId"]).ok().map(|p| &p["name"]);
		let peer = if !t["transferId"].is_null() {
			let other = self
				.list("transaction")
				.find(|v| v["transferId"] == t["transferId"] && v["id"] != t["id"])
				.ok_or(CONFLICT)?;
			let dest = self.get("account", &other["accountId"])?;
			json!({"transferId":t["transferId"],"accountId":dest["id"],"accountName":dest["name"],"currencyCode":dest["currencyCode"],"entityId":self.key,"amountMinor":other["amountMinor"],"transactionId":other["id"]})
		} else {
			V::Null
		};
		Ok(
			json!({"transaction":t,"accountName":account["name"],"accountCurrencyCode":account["currencyCode"],"payeeName":payee,"transferPeer":peer,"lines":t["lines"]}),
		)
	}
	pub(super) fn post(&mut self, a: &V, kind: &str, old: Option<&V>) -> Result<V> {
		self.post_at(a, kind, old, None)
	}
	fn post_at(
		&mut self,
		a: &V,
		kind: &str,
		old: Option<&V>,
		transfer_base: Option<i64>,
	) -> Result<V> {
		let key = &a["accountId"];
		let acc = self.get("account", key)?.clone();
		if !acc["closedAt"].is_null() || acc["balanceSource"] == "valuations" {
			return Err(CONFLICT);
		}
		let n = amount(&a["amountMinor"])?;
		let d = date(&a["date"])?;
		let cur = text(&acc["currencyCode"])?;
		let base = text(&self.details["baseCurrencyCode"])?;
		let (rate, rate_day, source) = if cur == base {
			("1".to_string(), d, "identity")
		} else if let Some(target) = transfer_base {
			(rates::implied(n, target, cur, base)?, d, "implied")
		} else if !a["fxRate"].is_null() && a["fxRate"].as_str() != Some("") {
			let manual = text(&a["fxRate"])?.trim();
			rates::valid(manual, false)?;
			(manual.to_string(), d, "manual")
		} else {
			let q = self.rates.quote(cur, base, d)?.ok_or(MISSING)?;
			(q.rate, q.day, q.source)
		};
		let convert =
			|n| convert_minor_units(n, &rate, decimals(cur), decimals(base)).ok_or(INVALID);
		let total = match transfer_base {
			Some(target) => target,
			None => convert(n)?,
		};
		let mut splits = a["lines"].as_array().cloned().unwrap_or_default();
		if splits.is_empty() {
			splits.push(json!({"amountMinor":n,"envelopeId":a["envelopeId"]}))
		}
		let mut sum = 0i128;
		let mut converted = 0i128;
		let (mut largest, mut magnitude) = (0, 0);
		let tx_id = old
			.map(|t| t["id"].clone())
			.unwrap_or_else(|| json!(Uuid::new_v4()));
		for (idx, l) in splits.iter_mut().enumerate() {
			if !l["envelopeId"].is_null() {
				self.get("envelope", &l["envelopeId"])?;
			}
			if !l["ledgerAccountId"].is_null() {
				self.get("chart", &l["ledgerAccountId"])?;
			}
			let part = amount(&l["amountMinor"])?;
			sum += part as i128;
			if part.unsigned_abs() > magnitude {
				largest = idx;
				magnitude = part.unsigned_abs();
			}
			let b = convert(part)?;
			converted += b as i128;
			*l = json!({"id":Uuid::new_v4(),"transactionId":tx_id,"amountMinor":part,"baseAmountMinor":b,"envelopeId":l["envelopeId"],"ledgerAccountId":l["ledgerAccountId"],"memo":l["memo"],"sortOrder":idx,"taxCategoryCode":l["taxCategoryCode"],"businessUsePercent":l["businessUsePercent"],"salesTaxMinor":l["salesTaxMinor"]});
		}
		if sum != n as i128 {
			return Err(INVALID);
		}
		// Match the original split rule. Correct the first largest magnitude
		// after rounding each line, including negative and equal-sized lines.
		let corrected =
			safe(amount(&splits[largest]["baseAmountMinor"])? as i128 + total as i128 - converted)?;
		splits[largest]["baseAmountMinor"] = json!(corrected);
		if splits
			.iter()
			.any(|v| v["amountMinor"] == 0 && v["baseAmountMinor"] == 0)
		{
			return Err(INVALID);
		}
		let status = a["status"].as_str().unwrap_or("uncleared");
		if !matches!(status, "cleared" | "uncleared")
			|| !matches!(
				a["flag"].as_str(),
				None | Some("red" | "orange" | "yellow" | "green" | "blue" | "purple")
			) {
			return Err(INVALID);
		}
		let mut t = json!({"id":tx_id,"entityId":self.key,"accountId":key,"date":format!("{d}T00:00:00.000Z"),"amountMinor":n,"baseAmountMinor":total,"kind":kind,"status":status,"fxRate":rate,"fxRateDate":rate_day,"fxRateSource":source,"lines":splits,"description":a["description"],"flag":a["flag"],"memo":a["memo"],"revision":1,"createdAt":now(),"updatedAt":now()});
		if let Some(v) = old {
			if v["status"] == "reconciled" || !v["transferId"].is_null() {
				return Err(CONFLICT);
			}
			self.change_balance(&v["accountId"], -amount(&v["amountMinor"])?)?;
			t["revision"] = (amount(&v["revision"])? + 1).into();
			t["createdAt"] = v["createdAt"].clone();
			t["importKey"] = v["importKey"].clone();
			t["externalId"] = v["externalId"].clone();
		}
		if !a["payeeId"].is_null() {
			t["payeeId"] = self.get("payee", &a["payeeId"])?["id"].clone()
		} else if !a["payeeName"].is_null() {
			t["payeeId"] = self.payee(&a["payeeName"])?["id"].clone()
		}
		if kind == "standard"
			&& old.is_none()
			&& a["lines"].as_array().is_none_or(Vec::is_empty)
			&& a["envelopeId"].is_null()
			&& !t["payeeId"].is_null()
		{
			let found = self
				.list("rule")
				.find(|r| r["enabled"] == true && r["payeeId"] == t["payeeId"]);
			if let Some(rule) = found {
				self.get("envelope", &rule["envelopeId"])?;
				t["lines"][0]["envelopeId"] = rule["envelopeId"].clone();
			}
		}
		self.change_balance(key, n)?;
		self.records
			.insert(id(&tx_id)?, ("transaction".into(), t.clone()));
		Ok(t)
	}
	pub(super) fn page(&self, q: &V) -> Result<V> {
		let limit = q["limit"].as_u64().unwrap_or(50);
		if !(1..=200).contains(&limit) {
			return Err(INVALID);
		}
		let search = q["search"].as_str().unwrap_or("").to_lowercase();
		let mut items = vec![];
		for t in self.list("transaction") {
			if q["importedOnly"] == true && t["importKey"].is_null() && t["externalId"].is_null() {
				continue;
			}
			if ["accountId", "payeeId", "status"]
				.iter()
				.any(|k| !q[*k].is_null() && q[*k] != t[*k])
			{
				continue;
			}
			if !q["envelopeId"].is_null() && !lines(t).any(|l| l["envelopeId"] == q["envelopeId"]) {
				continue;
			}
			let d = date(&t["date"])?;
			if !q["fromDate"].is_null() && d < date(&q["fromDate"])?
				|| !q["toDate"].is_null() && d > date(&q["toDate"])?
			{
				continue;
			}
			if q["uncategorizedOnly"] == true
				&& (!lines(t).any(|l| {
					l["envelopeId"].is_null() && l["amountMinor"].as_i64().is_some_and(|n| n < 0)
				}) || self.get("account", &t["accountId"])?["onBudget"] != true)
			{
				continue;
			}
			let item = self.view(t)?;
			if [&t["memo"], &t["description"], &item["payeeName"]]
				.iter()
				.any(|v| v.as_str().unwrap_or("").to_lowercase().contains(&search))
			{
				items.push(item)
			}
		}
		items.sort_by_cached_key(|v| {
			std::cmp::Reverse((
				v["transaction"]["date"].to_string(),
				v["transaction"]["id"].to_string(),
			))
		});
		let start = if q["cursor"].is_null() {
			0
		} else {
			items
				.iter()
				.position(|v| v["transaction"]["id"] == q["cursor"])
				.ok_or(INVALID)?
				+ 1
		};
		let end = (start + limit as usize).min(items.len());
		let cursor = if end < items.len() {
			items[end - 1]["transaction"]["id"].clone()
		} else {
			V::Null
		};
		Ok(json!({"items":items[start..end],"nextCursor":cursor}))
	}
	pub(super) fn register(&mut self, s: &str, m: &str, a: &V) -> Result<V> {
		let key = &a["accountId"];
		let tid = &a["transactionId"];
		let input = &a["input"];
		match (s, m) {
			("account", "listValuations" | "setValuation" | "deleteValuation") => {
				return self.valuations(m, a);
			}
			("account" | "payee", "list") => {
				let mut v: Vec<_> = self.list(s).collect();
				v.sort_by_key(|v| v["sortOrder"].as_i64());
				return Ok(json!(v));
			}
			("account" | "payee", "get") => return self.get(s, &a[format!("{s}Id")]).cloned(),
			("transaction", "list") => return self.page(&a["query"]),
			("transaction", "get") => return self.view(self.get(s, tid)?),
			("transaction", "findDuplicates") => {
				self.get("account", key)?;
				let d = date(&a["date"])?;
				let mut found = vec![];
				for t in self.list(s) {
					if t["accountId"] == *key
						&& t["amountMinor"] == a["amountMinor"]
						&& date(&t["date"])? == d
					{
						found.push(self.view(t)?)
					}
				}
				return Ok(found.into());
			}
			("account", "getBalances") => {
				let acc = self.get(s, key)?;
				if acc["balanceSource"] == "valuations" {
					return Err(UNSUPPORTED);
				}
				let mut cleared = 0i128;
				for t in self
					.list("transaction")
					.filter(|t| t["accountId"] == *key && t["status"] != "uncleared")
				{
					cleared += amount(&t["amountMinor"])? as i128
				}
				return Ok(
					json!({"__className__":"AccountBalancesView","accountId":key,"currencyCode":acc["currencyCode"],"balanceMinor":acc["balanceMinor"],"clearedMinor":safe(cleared)?,"unclearedMinor":safe(amount(&acc["balanceMinor"])? as i128-cleared)?,"reconciledThroughDate":acc["reconciledThroughDate"]}),
				);
			}
			_ => self.editor()?,
		}
		match (s, m) {
			("payee", "create") => self.payee(&a["name"]),
			("account", "create") => self.new_account(a),
			("account", "reorder") => self.plan(s, m, a),
			("account", "update" | "close" | "reopen") => {
				let mut acc = self.get(s, key)?.clone();
				if acc["balanceSource"] == "valuations" && m == "update" {
					return Err(UNSUPPORTED);
				}
				if m == "update" {
					if a["clearInstitution"] == true {
						acc["institutionId"] = V::Null;
					} else if !a["institutionId"].is_null() {
						acc["institutionId"] = a["institutionId"].clone();
					}
					if !a["name"].is_null() {
						acc["name"] = name(&a["name"])?.into()
					}
					for f in ["kind", "note", "sortOrder", "onBudget"] {
						if !a[f].is_null() {
							acc[f] = a[f].clone()
						}
					}
				} else {
					acc["closedAt"] = if m == "close" { now().into() } else { V::Null }
				}
				self.put(s, acc)
			}
			("account", "delete") => {
				if self.list("transaction").any(|t| t["accountId"] == *key) {
					return Err(CONFLICT);
				}
				self.remove(s, key)
			}
			("transaction", "create" | "update") => {
				let old = if m == "update" {
					Some(self.get(s, tid)?.clone())
				} else {
					None
				};
				let t = self.post(input, "standard", old.as_ref())?;
				self.view(&t)
			}
			("transaction", "createTransfer") => {
				let from = self.get("account", &input["fromAccountId"])?;
				let to = self.get("account", &input["toAccountId"])?;
				let n = amount(&input["fromAmountMinor"])?;
				if n <= 0 || from["id"] == to["id"] {
					return Err(INVALID);
				}
				let target = if input["toAmountMinor"].is_null()
					&& from["currencyCode"] == to["currencyCode"]
				{
					n
				} else {
					amount(&input["toAmountMinor"])?
				};
				if target <= 0 || (from["currencyCode"] == to["currencyCode"] && n != target) {
					return Err(INVALID);
				}
				let from_base = from["currencyCode"] == self.details["baseCurrencyCode"];
				let to_base = to["currencyCode"] == self.details["baseCurrencyCode"];
				let first = if !from_base && to_base {
					Some(-target)
				} else {
					None
				};
				let crossing = from["onBudget"] != to["onBudget"];
				let transfer = Uuid::new_v4();
				let mut ts: Vec<V> = vec![];
				for (k, signed) in [("fromAccountId", -n), ("toAccountId", target)] {
					let env = if crossing && self.get("account", &input[k])?["onBudget"] == true {
						input["envelopeId"].clone()
					} else {
						V::Null
					};
					let implied = if k == "fromAccountId" {
						first
					} else if !to_base {
						Some(-amount(&ts[0]["baseAmountMinor"])?)
					} else {
						None
					};
					let mut t=self.post_at(&json!({"accountId":input[k],"date":input["date"],"memo":input["memo"],"status":input["status"],"amountMinor":signed,"envelopeId":env}),"standard",None,implied)?;
					t["transferId"] = json!(transfer);
					ts.push(self.put(s, t)?);
				}
				Ok(json!([self.view(&ts[0])?, self.view(&ts[1])?]))
			}
			("transaction", "delete") => {
				let t = self.get(s, tid)?.clone();
				let removed: Vec<_> = self
					.list(s)
					.filter(|v| {
						v["id"] == *tid
							|| !t["transferId"].is_null() && v["transferId"] == t["transferId"]
					})
					.cloned()
					.collect();
				for v in removed {
					if v["status"] == "reconciled" {
						return Err(CONFLICT);
					}
					self.change_balance(&v["accountId"], -amount(&v["amountMinor"])?)?;
					self.remove(s, &v["id"])?;
				}
				Ok(V::Null)
			}
			("transaction", "setStatus" | "setFlag") => {
				let ids = a["transactionIds"].as_array().ok_or(INVALID)?;
				let field = if m == "setStatus" { "status" } else { "flag" };
				if field == "status" && !matches!(text(&a[field])?, "cleared" | "uncleared") {
					return Err(INVALID);
				}
				for key in ids {
					let mut t = self.get(s, key)?.clone();
					if t["status"] == "reconciled" && field == "status" {
						return Err(CONFLICT);
					}
					t[field] = a[field].clone();
					t["revision"] = (amount(&t["revision"])? + 1).into();
					self.put(s, t)?;
				}
				Ok(ids.len().into())
			}
			("transaction", "importRows") => {
				self.import_rows(key, a["rows"].as_array().ok_or(INVALID)?)
			}
			("transaction", "reconcile") => {
				let mut account = self.get("account", key)?.clone();
				if account["balanceSource"] == "valuations" {
					return Err(CONFLICT);
				}
				let through = date(&a["statementDate"])?;
				if !account["reconciledThroughDate"].is_null()
					&& through < date(&account["reconciledThroughDate"])?
				{
					return Err(CONFLICT);
				}
				let mut cleared = 0i128;
				let mut pending = vec![];
				for t in self
					.list(s)
					.filter(|t| t["accountId"] == *key && t["status"] != "uncleared")
				{
					if date(&t["date"])? <= through {
						cleared += amount(&t["amountMinor"])? as i128;
						if t["status"] == "cleared" {
							pending.push(t.clone())
						}
					}
				}
				let diff = safe(amount(&a["statementBalanceMinor"])? as i128 - cleared)?;
				let mut adjustment = V::Null;
				let mut count = 0;
				if diff == 0 || a["createAdjustment"] == true {
					if diff != 0 {
						let t=self.post(&json!({"accountId":key,"date":through,"amountMinor":diff,"description":"Reconciliation adjustment"}),"balanceAdjustment",None)?;
						adjustment = t["id"].clone();
						pending.push(t);
						account = self.get("account", key)?.clone();
					}
					for mut t in pending {
						t["status"] = "reconciled".into();
						self.put(s, t)?;
						count += 1;
					}
					account["reconciledThroughDate"] = json!(through);
					self.put("account", account)?;
				}
				Ok(
					json!({"__className__":"ReconcileResult","clearedBalanceMinor":safe(cleared)?,"differenceMinor":diff,"adjustmentTransactionId":adjustment,"reconciledCount":count}),
				)
			}
			_ => Err(UNSUPPORTED),
		}
	}
}
