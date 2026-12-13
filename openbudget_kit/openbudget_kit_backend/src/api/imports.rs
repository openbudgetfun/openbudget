use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use openbudget_money::{currency_decimals_for_code, parse_money_input};

fn public(mut v: V) -> V {
	for key in ["parts", "rows"] {
		v.as_object_mut().unwrap().remove(key);
	}
	v
}
fn parse(data: &V, currency: &str, day_first: bool) -> Result<Vec<V>> {
	let mut bytes = Vec::new();
	for part in data["parts"].as_array().ok_or(INVALID)? {
		bytes.extend(STANDARD.decode(text(part)?).map_err(|_| INVALID)?);
	}
	let mut csv = csv::ReaderBuilder::new()
		.trim(csv::Trim::All)
		.from_reader(bytes.as_slice());
	let head = csv.headers().map_err(|_| INVALID)?.clone();
	let column = |names: &[&str]| {
		head.iter()
			.position(|h| names.iter().any(|k| h.eq_ignore_ascii_case(k)))
	};
	let date_col = column(&["date", "transaction date"]).ok_or(INVALID)?;
	let desc = column(&["description", "merchant", "payee", "name"]).ok_or(INVALID)?;
	let value = column(&["amount"]).ok_or(INVALID)?;
	let account = column(&["account", "account name"]);
	let mut rows = vec![];
	for r in csv.records() {
		let r = r.map_err(|_| INVALID)?;
		let d = NaiveDate::parse_from_str(&r[date_col], "%Y-%m-%d")
			.or_else(|_| {
				NaiveDate::parse_from_str(
					&r[date_col],
					if day_first { "%d/%m/%Y" } else { "%m/%d/%Y" },
				)
			})
			.map_err(|_| INVALID)?;
		let n = parse_money_input(&r[value], currency_decimals_for_code(currency), true)
			.ok_or(INVALID)?;
		let bank = account.map(|i| &r[i]).unwrap_or("Imported account");
		if bank.is_empty() || rows.len() >= 10000 {
			return Err(INVALID);
		}
		rows.push(json!({"date":d,"account":bank,"description":&r[desc],"amountMinor":n}));
	}
	if rows.is_empty() {
		return Err(INVALID);
	}
	Ok(rows)
}
impl Book {
	pub(super) fn import_rows(&mut self, key: &V, rows: &[V]) -> Result<V> {
		self.get("account", key)?;
		let mut count = 0;
		let mut occurrences = BTreeMap::new();
		let mut existing: std::collections::BTreeSet<_> = self
			.list("transaction")
			.filter_map(|t| t["importKey"].as_str().map(str::to_owned))
			.collect();
		for t in self.list("transaction").filter(|v| v["accountId"] == *key) {
			if let Some(external) = t["externalId"].as_str().filter(|v| !v.is_empty()) {
				existing.insert(hash(&json!([key, external]).to_string()));
			}
		}
		for row in rows {
			let fingerprint =
				if let Some(external) = row["externalId"].as_str().filter(|s| !s.is_empty()) {
					json!([key, external])
				} else {
					let fields = json!([
						key,
						date(&row["date"])?,
						amount(&row["amountMinor"])?,
						row["description"],
						row["memo"],
						row["payeeName"]
					]);
					let count = occurrences.entry(fields.to_string()).or_insert(0);
					*count += 1;
					json!([fields, *count])
				};
			let digest = hash(&fingerprint.to_string());
			if !existing.insert(digest.clone()) {
				continue;
			}
			let mut input = row.clone();
			if !input.is_object() {
				return Err(INVALID);
			}
			input["accountId"] = key.clone();
			input["status"] = "cleared".into();
			let mut t = self.post(&input, "standard", None)?;
			t["importKey"] = digest.into();
			self.put("transaction", t)?;
			count += 1;
		}
		Ok(json!({"insertedCount":count,"skippedDuplicateCount":rows.len()-count,"errors":[]}))
	}
	pub(super) fn import(&mut self, m: &str, a: &V) -> Result<V> {
		if matches!(m, "list" | "get") {
			self.editor()?;
		} else if self.role != "owner" {
			return Err(DENIED);
		}
		if m == "list" {
			let mut imports = self.list("import").collect::<Vec<_>>();
			imports.sort_by_key(|v| std::cmp::Reverse((v["createdAt"].as_str(), v["id"].as_str())));
			return Ok(imports.into_iter().take(50).cloned().map(public).collect());
		}
		if m == "start" {
			if a["source"] != "otherCsv" {
				return Err(UNSUPPORTED);
			}
			return self
				.put(
					"import",
					json!({"status":"collecting","source":a["source"],"fileNames":[],"parts":[]}),
				)
				.map(public);
		}
		let mut job = self.get("import", &a["importId"])?.clone();
		let currency = text(&self.details["baseCurrencyCode"])?.to_string();
		match m {
			"get" => return Ok(public(job)),
			"discard" if job["status"] != "applied" => {
				job["parts"] = V::Null;
				job["rows"] = V::Null;
				job["status"] = "discarded".into()
			}
			"addFilePart" if job["status"] == "collecting" => {
				let file = name(&a["fileName"])?;
				if !job["fileNames"][0].is_null() && job["fileNames"][0] != file {
					return Err(UNSUPPORTED);
				}
				job["fileNames"] = json!([file]);
				let parts = job["parts"].as_array_mut().ok_or(INVALID)?;
				if parts.len() >= 136
					|| a["partIndex"] != parts.len()
					|| STANDARD
						.decode(text(&a["base64Part"])?)
						.map_err(|_| INVALID)?
						.len() > 300 * 1024
				{
					return Err(INVALID);
				}
				parts.push(a["base64Part"].clone());
			}
			"preview" if job["status"] == "collecting" || job["status"] == "previewed" => {
				let rows = parse(&job, &currency, a["dayFirst"] == true)?;
				let mut groups = BTreeMap::new();
				for r in &rows {
					*groups.entry(text(&r["account"])?).or_insert(0) += 1;
				}
				let accounts:Vec<_>=groups.into_iter().map(|(label,n)|json!({"name":label,"kind":"checking","currencyCode":currency,"onBudget":true,"closed":false,"transactionCount":n,"alreadyImported":self.list("account").any(|v|v["name"]==label&&v["currencyCode"]==currency)})).collect();
				job["summary"] = json!({"title":job["fileNames"][0],"planCurrencyCode":currency,"accounts":accounts,"categoryCount":0,"envelopeCount":0,"transactionCount":rows.len(),"transferCount":0,"allocationCount":0,"goalCount":0,"contactCount":0,"invoiceCount":0,"alreadyImportedCount":0,"notes":[]});
				job["rows"] = rows.into();
				job["status"] = "previewed".into();
			}
			"applyStep" if job["status"] == "applied" => return Ok(public(job)),
			"applyStep" if job["status"] == "previewed" => {
				let mut added = 0;
				let mut created = 0i64;
				let rows = job["rows"].as_array().ok_or(INVALID)?;
				for account in job["summary"]["accounts"].as_array().ok_or(INVALID)? {
					let found: Vec<_> = self
						.list("account")
						.filter(|v| v["name"] == account["name"] && v["currencyCode"] == currency)
						.cloned()
						.collect();
					let acc = match found.as_slice() {
						[v] => v.clone(),
						[] => {
							added += 1;
							self.new_account(account)?
						}
						_ => return Err(CONFLICT),
					};
					let batch: Vec<_> = rows
						.iter()
						.filter(|r| r["account"] == account["name"])
						.cloned()
						.collect();
					created += amount(&self.import_rows(&acc["id"], &batch)?["insertedCount"])?;
				}
				job["progress"] = json!({"phase":"done","done":rows.len(),"total":rows.len(),"accountsCreated":added,"envelopesCreated":0,"transactionsCreated":created,"transfersCreated":0,"allocationsCreated":0,"goalsCreated":0,"skippedDuplicates":rows.len() as i64-created,"contactsCreated":0,"invoicesCreated":0,"errors":[],"errorCount":0});
				job["appliedAt"] = now().into();
				job["status"] = "applied".into();
				job["rows"] = V::Null;
				job["parts"] = V::Null;
			}
			_ => return Err(CONFLICT),
		}
		self.put("import", job).map(public)
	}
}
