//! Journal changes serialize with the register, including period closure.
use super::*;
use openbudget_money::{
	convert_minor_units, currency_decimals_for_code as decimals, currency_for_code,
};

impl Book {
	fn unlocked(&self, d: NaiveDate) -> Result<()> {
		if let Some(lock) = self.list("lock").next()
			&& d <= date(&lock["lockDate"])?
		{
			return Err(CONFLICT);
		}
		Ok(())
	}
	fn check_lines(&self, lines: &V) -> Result<i64> {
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
			"listBankTransactions" => return self.page(a),
			"getLockDate" => return Ok(self.list("lock").next().cloned().unwrap_or_default()),
			"trialBalance" => return self.trial(a),
			"listAuditEvents" => return Ok(self.list("audit").cloned().collect()),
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
			return Ok(self.details.clone());
		}
		if self.details["accountingMode"] != "ledger" {
			return Err(CONFLICT);
		}
		let result = match m {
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
				let total = self.check_lines(&a["lines"])?;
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
					self.check_lines(&j["lines"])?;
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
				self.put("lock", json!({"id":old["id"],"lockDate":a["lockDate"]}))?
			}
			_ => return Err(UNSUPPORTED),
		};
		self.put(
			"audit",
			json!({"action":m,"userId":self.user,"recordId":result["id"]}),
		)?;
		Ok(result)
	}
	pub(super) fn link(&mut self, mut account: V) -> Result<V> {
		if self.details["accountingMode"] == "ledger" && account["ledgerAccountId"].is_null() {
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
