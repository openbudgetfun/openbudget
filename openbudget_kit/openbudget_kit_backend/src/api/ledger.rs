//! Journal changes serialize with the register, including period closure.
use super::*;
use openbudget_money::{
	convert_minor_units, currency_decimals_for_code as decimals, currency_for_code,
};

impl Book {
	fn bank_account(&self, a: &V) -> Result<&V> {
		let acc = self.get("account", &a["accountId"])?;
		if !matches!(
			acc["kind"].as_str(),
			Some("checking" | "savings" | "creditCard")
		) || acc["balanceSource"] != "transactions"
			|| self.details["accountingMode"] != "ledger"
		{
			return Err(INVALID);
		}
		Ok(acc)
	}
	fn bank_page(&self, a: &V) -> Result<V> {
		let acc = self.bank_account(a)?;
		let mut q = a.clone();
		q["importedOnly"] = true.into();
		let mut page = self.page(&q)?;
		let mut used = std::collections::BTreeSet::new();
		let mut candidates = vec![];
		let mut booked = BTreeMap::new();
		for j in self
			.list("journal")
			.filter(|j| j["status"] == "posted" && j["reversalOfJournalId"].is_null())
		{
			if !j["sourceTransactionId"].is_null() {
				booked.insert(id(&j["sourceTransactionId"])?, &j["id"]);
				continue;
			}
			let mut n = 0i128;
			for line in budget::lines(j).filter(|v| v["ledgerAccountId"] == acc["ledgerAccountId"])
			{
				n += amount(&line["baseDebitMinor"])? as i128
					- amount(&line["baseCreditMinor"])? as i128;
			}
			if n != 0 {
				candidates.push((id(&j["id"])?, date(&j["date"])?, safe(n)?, &j["reference"]))
			}
		}
		for item in page["items"].as_array_mut().ok_or(INTERNAL)? {
			let t = &item["transaction"];
			if let Some(j) = booked.get(&id(&t["id"])?) {
				item["bookedJournalId"] = (*j).clone();
				continue;
			}
			let d = date(&t["date"])?;
			let n = amount(&t["baseAmountMinor"])?;
			if let Some((key, _, _, reference)) = candidates
				.iter()
				.filter(|(key, when, v, _)| {
					*v == n && !used.contains(key) && (*when - d).num_days().abs() <= 7
				})
				.min_by_key(|(_, when, _, _)| (*when - d).num_days().abs())
			{
				used.insert(*key);
				item["suggestedJournalId"] = json!(key);
				item["suggestedJournalReference"] = (*reference).clone();
			}
		}
		Ok(page)
	}
	fn bank_journal(&mut self, a: &V) -> Result<V> {
		let bank = self.bank_account(a)?;
		let t = self.get("transaction", &a["transactionId"])?;
		if t["accountId"] != bank["id"] {
			return Err(MISSING);
		}
		if amount(&t["revision"])? != amount(&a["revision"])? {
			return Err(CONFLICT);
		}
		if let Some(j) = self.list("journal").find(|j| {
			j["source"] == "transaction"
				&& j["sourceTransactionId"] == t["id"]
				&& j["status"] == "posted"
		}) {
			return if j["sourceRevision"] == t["revision"] {
				Ok(j.clone())
			} else {
				Err(CONFLICT)
			};
		}
		self.unlocked(date(&t["date"])?)?;
		let n = amount(&t["amountMinor"])?;
		let line = &t["lines"][0];
		if n == 0
			|| t["kind"] != "standard"
			|| (t["importKey"].is_null() && t["externalId"].is_null())
			|| !t["transferId"].is_null()
			|| bank["currencyCode"] != self.details["baseCurrencyCode"]
			|| t["amountMinor"] != t["baseAmountMinor"]
			|| t["fxRateSource"] != "identity"
			|| budget::lines(t).count() != 1
			|| line["amountMinor"] != t["amountMinor"]
			|| line["baseAmountMinor"] != t["baseAmountMinor"]
			|| ["taxCategoryCode", "businessUsePercent", "salesTaxMinor"]
				.iter()
				.any(|k| !line[*k].is_null())
		{
			return Err(INVALID);
		}
		let bank_id = &bank["ledgerAccountId"];
		self.get("chart", bank_id)?;
		let category = &a["categoryId"];
		if category.is_null() {
			return Ok(V::Null);
		}
		let c = self.get("chart", category)?;
		if !c["systemRole"].is_null()
			|| !matches!(c["type"].as_str(), Some("income" | "expense"))
			|| !line["ledgerAccountId"].is_null() && line["ledgerAccountId"] != *category
		{
			return Err(INVALID);
		}
		let mut lines = vec![];
		for (account, debit) in [(bank_id, n > 0), (category, n < 0)] {
			let d = if debit { n.abs() } else { 0 };
			let c = if debit { 0 } else { n.abs() };
			lines.push(json!({"ledgerAccountId":account,"debitMinor":d,"baseDebitMinor":d,"creditMinor":c,"baseCreditMinor":c,"currencyCode":bank["currencyCode"],"fxRate":"1","fxRateDate":t["date"],"fxRateSource":"identity"}));
		}
		let lines = V::Array(lines);
		let total = self.check_lines(&lines, date(&t["date"])?)?;
		let value = json!({"date":t["date"],"status":"posted","source":"transaction","sourceTransactionId":t["id"],"sourceRevision":t["revision"],"reference":"","narration":t["description"],"baseTotalMinor":total,"lines":lines,"postedAt":now(),"postedBy":self.user});
		let saved = self.put("journal", value)?;
		let saved = self.number_lines(saved)?;
		self.record_event("journalPosted","journal",&saved["id"],json!({"source":"transaction","sourceTransactionId":saved["sourceTransactionId"],"revision":saved["sourceRevision"]}))?;
		Ok(saved)
	}

	pub(super) fn unlocked(&self, d: NaiveDate) -> Result<()> {
		if let Some(lock) = self.list("lock").next()
			&& d <= date(&lock["lockDate"])?
		{
			return Err(CONFLICT);
		}
		Ok(())
	}
	fn check_lines(&self, lines: &V, posted: NaiveDate) -> Result<i64> {
		let base = text(&self.details["baseCurrencyCode"])?;
		let entries = lines.as_array().ok_or(INVALID)?;
		if !(2..=500).contains(&entries.len()) {
			return Err(INVALID);
		}
		let (mut debit, mut credit) = (0i128, 0i128);
		for l in entries {
			let acc = self.get("chart", &l["ledgerAccountId"])?;
			let cur = text(&l["currencyCode"])?;
			if currency_for_code(cur).is_none()
				|| !acc["archivedAt"].is_null()
				|| !acc["currencyCode"].is_null() && acc["currencyCode"] != cur
			{
				return Err(INVALID);
			}
			let (d, c) = (amount(&l["debitMinor"])?, amount(&l["creditMinor"])?);
			if d < 0 || c < 0 || (d == 0) == (c == 0) {
				return Err(INVALID);
			}
			let fx = text(&l["fxRate"])?;
			let source = text(&l["fxRateSource"])?;
			let day = if l["fxRateDate"].is_null() {
				posted
			} else {
				date(&l["fxRateDate"])?
			};
			if (cur == base) != (source == "identity")
				|| !matches!(source, "identity" | "manual" | "market" | "implied")
				|| day > posted
			{
				return Err(INVALID);
			}
			rates::valid(fx, cur == base)?;
			for (n, field) in [(d, "baseDebitMinor"), (c, "baseCreditMinor")] {
				let expected = if cur == base {
					n
				} else {
					convert_minor_units(n, fx, decimals(cur), decimals(base)).ok_or(INVALID)?
				};
				if amount(&l[field])? != expected {
					return Err(INVALID);
				}
			}
			debit += amount(&l["baseDebitMinor"])? as i128;
			credit += amount(&l["baseCreditMinor"])? as i128;
		}
		if debit != credit || debit == 0 {
			return Err(INVALID);
		}
		safe(debit)
	}
	fn trial(&self, a: &V) -> Result<V> {
		let as_of = date(&a["asOf"])?;
		let mut groups = BTreeMap::new();
		for j in self.list("journal") {
			if j["status"] == "draft" || date(&j["date"])? > as_of {
				continue;
			}
			for l in j["lines"].as_array().ok_or(INTERNAL)? {
				let entry = groups
					.entry(id(&l["ledgerAccountId"])?)
					.or_insert((0i128, 0i128));
				entry.0 += amount(&l["baseDebitMinor"])? as i128;
				entry.1 += amount(&l["baseCreditMinor"])? as i128;
			}
		}
		let mut out = vec![];
		let (mut debit, mut credit) = (0i128, 0i128);
		for (k, (d, c)) in groups {
			let account = self.get("chart", &json!(k))?;
			debit += d;
			credit += c;
			out.push(json!({"ledgerAccountId":k,"accountCode":account["code"],"accountName":account["name"],"accountType":account["type"],"systemRole":account["systemRole"],"debitMinor":safe(d)?,"creditMinor":safe(c)?,"netMinor":safe(d-c)?}));
		}
		if debit != credit {
			return Err(CONFLICT);
		}
		out.sort_by_key(|v| v["accountCode"].to_string());
		Ok(
			json!({"entityId":self.key,"asOf":a["asOf"],"currencyCode":self.details["baseCurrencyCode"],"rows":out,"totalDebitMinor":safe(debit)?,"totalCreditMinor":safe(credit)?}),
		)
	}
	pub(super) fn ledger(&mut self, m: &str, a: &V) -> Result<V> {
		let key = &a["journalId"];
		match m {
			"listAccounts" => {
				return Ok(self
					.list("chart")
					.filter(|v| v["archivedAt"].is_null() || a["includeArchived"] == true)
					.cloned()
					.collect());
			}
			"listJournalLines" => return Ok(self.get("journal", key)?["lines"].clone()),
			"listJournals" => {
				let mut journals: Vec<_> = self.list("journal").collect();
				journals.sort_by_cached_key(|v| {
					std::cmp::Reverse((v["date"].to_string(), v["id"].to_string()))
				});
				let start = if a["cursor"].is_null() {
					0
				} else {
					journals
						.iter()
						.position(|v| v["id"] == a["cursor"])
						.ok_or(INVALID)? + 1
				};
				return Ok(json!(
					journals
						.into_iter()
						.skip(start)
						.take(a["limit"].as_u64().unwrap_or(50).min(200) as usize)
						.collect::<Vec<_>>()
				));
			}
			"listBankTransactions" => return self.bank_page(a),
			"getLockDate" => return Ok(self.list("lock").next().cloned().unwrap_or_default()),
			"trialBalance" => return self.trial(a),
			"listAuditEvents" => return self.audit_history(a),
			_ => {
				if !matches!(self.role.as_str(), "owner" | "admin" | "accountant") {
					return Err(DENIED);
				}
			}
		}
		if m == "enableLedger" {
			if self.role != "owner" || self.details["kind"] == "individual" {
				return Err(DENIED);
			}
			if self.details["accountingMode"] == "ledger" {
				return Ok(self.details.clone());
			}
			let charts: V =
				serde_json::from_str(include_str!("charts.json")).map_err(|_| INTERNAL)?;
			let suffix = if self.details["kind"] == "company" {
				"Company"
			} else {
				"SoleTrader"
			};
			let label = format!("{}{suffix}", text(&self.details["countryCode"])?);
			let entries = charts
				.get(&label)
				.unwrap_or(&charts[format!("GENERIC{suffix}")]);
			for entry in entries.as_array().ok_or(INTERNAL)? {
				self.put("chart", entry.clone())?;
			}
			self.details["accountingMode"] = "ledger".into();
			let accounts: Vec<_> = self.list("account").cloned().collect();
			for acc in accounts {
				self.link(acc)?;
			}
			self.record_event(
				"ledgerEnabled",
				"entity",
				&json!(self.key),
				json!({"mode":"ledger"}),
			)?;
			return Ok(self.details.clone());
		}
		if self.details["accountingMode"] != "ledger" {
			return Err(CONFLICT);
		}
		let result = match m {
			"bankJournal" => return self.bank_journal(a),
			"createAccount" => {
				let code = name(&a["code"])?;
				if !matches!(
					text(&a["type"])?,
					"asset" | "liability" | "equity" | "income" | "expense"
				) || !a["systemRole"].is_null()
					|| self.list("chart").any(|v| v["code"] == code)
				{
					return Err(INVALID);
				}
				self.put("chart",json!({"name":name(&a["name"])?,"code":code,"type":a["type"],"currencyCode":a["currencyCode"]}))?
			}
			"archiveAccount" => {
				let mut v = self.get("chart", &a["accountId"])?.clone();
				if !v["systemRole"].is_null()
					|| self
						.list("account")
						.any(|t| t["ledgerAccountId"] == v["id"])
				{
					return Err(CONFLICT);
				}
				v["archivedAt"] = now().into();
				self.put("chart", v)?
			}
			"saveDraftJournal" => {
				let d = date(&a["date"])?;
				self.unlocked(d)?;
				let source = a["source"].as_str().unwrap_or("manual");
				if !matches!(source, "manual" | "opening" | "imported") {
					return Err(INVALID);
				}
				let mut j = if key.is_null() {
					json!({"status":"draft"})
				} else {
					self.get("journal", key)?.clone()
				};
				if j["status"] != "draft" {
					return Err(CONFLICT);
				}
				if !j["date"].is_null() {
					self.unlocked(date(&j["date"])?)?;
				}
				let total = self.check_lines(&a["lines"], d)?;
				j["baseTotalMinor"] = total.into();
				j["date"] = a["date"].clone();
				j["source"] = source.into();
				j["reference"] = a["reference"].as_str().unwrap_or("").into();
				j["narration"] = a["narration"].clone();
				j["lines"] = a["lines"].clone();
				let j = self.put("journal", j)?;
				self.number_lines(j)?
			}
			"postJournal" | "postReviewedJournal" | "deleteDraftJournal" => {
				let mut j = self.get("journal", key)?.clone();
				if j["status"] != "draft" {
					return Err(CONFLICT);
				}
				self.unlocked(date(&j["date"])?)?;
				if m == "deleteDraftJournal" {
					self.remove("journal", key)?
				} else {
					self.check_lines(&j["lines"], date(&j["date"])?)?;
					if m == "postReviewedJournal" {
						let c = &a["confirmation"];
						if ["reference", "source", "narration"]
							.iter()
							.any(|k| j[*k] != c[*k])
							|| date(&c["date"])? != date(&j["date"])?
						{
							return Err(CONFLICT);
						}
						let expected = c["lines"].as_array().ok_or(INVALID)?;
						let actual = j["lines"].as_array().ok_or(INTERNAL)?;
						if expected.len() != actual.len() {
							return Err(CONFLICT);
						}
						for (l, r) in expected.iter().zip(actual) {
							if [
								"description",
								"ledgerAccountId",
								"debitMinor",
								"creditMinor",
								"baseDebitMinor",
								"baseCreditMinor",
								"currencyCode",
								"fxRate",
								"fxRateSource",
								"taxCode",
							]
							.iter()
							.any(|k| l[*k] != r[*k]) || date(if l["fxRateDate"].is_null() {
								&c["date"]
							} else {
								&l["fxRateDate"]
							})? != date(&r["fxRateDate"])?
							{
								return Err(CONFLICT);
							}
						}
					}
					j["status"] = "posted".into();
					j["postedBy"] = json!(self.user);
					j["postedAt"] = now().into();
					self.put("journal", j)?
				}
			}
			"reverseJournal" => {
				let mut orig = self.get("journal", key)?.clone();
				let d = date(&a["date"])?;
				self.unlocked(d)?;
				if orig["status"] != "posted"
					|| orig["source"] == "reversal"
					|| d < date(&orig["date"])?
				{
					return Err(CONFLICT);
				}
				let mut reversed = orig.clone();
				orig["status"] = "reversed".into();
				self.put("journal", orig)?;
				reversed["id"] = V::Null;
				reversed["postedBy"] = json!(self.user);
				reversed["postedAt"] = now().into();
				reversed["sourceTransactionId"] = V::Null;
				reversed["sourceRevision"] = V::Null;
				reversed["createdAt"] = V::Null;
				reversed["date"] = a["date"].clone();
				reversed["reversalOfJournalId"] = key.clone();
				reversed["source"] = "reversal".into();
				for l in reversed["lines"].as_array_mut().ok_or(INTERNAL)? {
					for (d, c) in [
						("debitMinor", "creditMinor"),
						("baseDebitMinor", "baseCreditMinor"),
					] {
						let tmp = l[d].clone();
						l[d] = l[c].clone();
						l[c] = tmp
					}
				}
				let j = self.put("journal", reversed)?;
				self.number_lines(j)?
			}
			"setLockDate" => {
				let d = date(&a["lockDate"])?;
				self.unlocked(d)?;
				let old = self.list("lock").next().cloned().unwrap_or_default();
				self.put(
					"lock",
					json!({"id":old["id"],"lockDate":a["lockDate"],"setBy":self.user,"setAt":now()}),
				)?
			}
			_ => return Err(UNSUPPORTED),
		};
		let (action, subject) = match m {
			"createAccount" => ("ledgerAccountCreated", "ledgerAccount"),
			"archiveAccount" => ("ledgerAccountArchived", "ledgerAccount"),
			"postJournal" | "postReviewedJournal" => ("journalPosted", "journal"),
			"reverseJournal" => ("journalReversed", "journal"),
			"setLockDate" => ("lockSet", "periodLock"),
			_ => (m, "journal"),
		};
		let target = if result["id"].is_null() {
			key
		} else {
			&result["id"]
		};
		self.record_event(
			action,
			subject,
			target,
			json!({"operation":m,"lockDate":result["lockDate"],"baseTotalMinor":result["baseTotalMinor"]}),
		)?;
		Ok(result)
	}
	pub(super) fn link(&mut self, mut account: V) -> Result<V> {
		if self.details["accountingMode"] == "ledger"
			&& account["balanceSource"] != "valuations"
			&& account["ledgerAccountId"].is_null()
		{
			let v=self.put("chart",json!({"name":account["name"],"type":if matches!(account["kind"].as_str(),Some("creditCard"|"loan"|"mortgage"|"otherLiability")){"liability"}else{"asset"},"code":format!("B-{}",id(&account["id"])?),"currencyCode":account["currencyCode"]}))?;
			account["ledgerAccountId"] = v["id"].clone();
			self.put("account", account)
		} else {
			Ok(account)
		}
	}
	fn number_lines(&mut self, mut j: V) -> Result<V> {
		let id = j["id"].clone();
		let d = j["date"].clone();
		for (i, l) in j["lines"]
			.as_array_mut()
			.ok_or(INVALID)?
			.iter_mut()
			.enumerate()
		{
			l["journalId"] = id.clone();
			l["lineNumber"] = (i + 1).into();
			if l["fxRateDate"].is_null() {
				l["fxRateDate"] = d.clone()
			}
		}
		self.put("journal", j)
	}
}
