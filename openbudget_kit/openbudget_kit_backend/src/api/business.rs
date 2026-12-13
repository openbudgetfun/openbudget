//! Historical invoices have frozen amounts. Reading them never issues an
//! invoice, contacts a customer, regenerates a PDF, or converts a currency.
use super::*;

fn invoice_state(i: &V, today: NaiveDate) -> Result<(&'static str, i64)> {
	match text(&i["status"])? {
		"draft" => Ok(("draft", 0)),
		"voided" => Ok(("voided", 0)),
		"issued" => {
			let paid = amount(&i["paidMinor"])?;
			let due = (amount(&i["totalMinor"])? - paid).max(0);
			let state = if due == 0 {
				"paid"
			} else if date(&i["dueDate"])? < today {
				"overdue"
			} else if paid > 0 {
				"partiallyPaid"
			} else if !i["firstSentAt"].is_null() {
				"sent"
			} else {
				"awaitingPayment"
			};
			Ok((state, due))
		}
		_ => Err(INVALID),
	}
}
impl Book {
	pub(super) fn invoices(&self, m: &str, a: &V) -> Result<V> {
		let zone: chrono_tz::Tz = text(&self.details["timeZone"])?
			.parse()
			.map_err(|_| INVALID)?;
		let today = Utc::now().with_timezone(&zone).date_naive();
		match m {
			"contacts" => {
				let mut contacts = self
					.list("contact")
					.filter(|v| v["archivedAt"].is_null() && v["isCustomer"] == true)
					.collect::<Vec<_>>();
				contacts.sort_by_key(|v| v["name"].as_str());
				Ok(json!(contacts))
			}
			"profile" => {
				let Some(p) = self.list("invoiceProfile").next() else {
					return Ok(json!({"profile":{},"saved":false,"historicalOnly":true}));
				};
				let prefix = p["numberPrefix"].as_str().ok_or(INVALID)?;
				let width = amount(&p["numberWidth"])?;
				if !(1..=18).contains(&width) {
					return Err(INVALID);
				}
				let mut floor = 1;
				for n in self
					.list("invoice")
					.filter_map(|i| i["number"].as_str()?.strip_prefix(prefix))
				{
					if n.len() >= width as usize && n.bytes().all(|b| b.is_ascii_digit()) {
						floor =
							floor.max(safe(n.parse::<i64>().map_err(|_| INVALID)? as i128 + 1)?);
					}
				}
				let next = floor.max(amount(&p["nextNumber"])?);
				let mut profile = p.clone();
				profile["nextNumber"] = json!(next);
				Ok(
					json!({"profile":profile,"saved":true,"historicalOnly":true,"lowestNextNumber":floor,
                    "nextNumberPreview":format!("{prefix}{next:0width$}",width=width as usize)}),
				)
			}
			"list" | "expectedIncome" => {
				let until = if a["until"].is_null() {
					None
				} else {
					Some(date(&a["until"])?)
				};
				let mut items = vec![];
				let mut totals = BTreeMap::new();
				for i in self.list("invoice") {
					let (state, due) = invoice_state(i, today)?;
					let unit = text(&i["currencyCode"])?;
					if m == "expectedIncome" {
						let expected = date(&i["dueDate"])?.max(today);
						if due > 0 && until.is_none_or(|d| expected <= d) {
							items.push(json!({"invoiceId":i["id"],"number":i["number"],"customerName":i["customerName"],
                            "currencyCode":unit,"amountMinor":due,"expectedOn":expected.to_string(),"late":state=="overdue"}));
						}
						continue;
					}
					let group = totals.entry(unit).or_insert([0i128; 3]);
					group[0] += due as i128;
					if state == "overdue" {
						group[1] += due as i128;
					}
					if state == "draft" {
						group[2] += amount(&i["totalMinor"])? as i128;
					}
					items.push(json!({"id":i["id"],"number":i["number"],"customerName":i["customerName"],"currencyCode":unit,
                       "totalMinor":i["totalMinor"],"amountDueMinor":due,"issueDate":i["issueDate"],"dueDate":i["dueDate"],"state":state,"createdAt":i["createdAt"]}));
				}
				if m == "expectedIncome" {
					items.sort_by(|a, b| a["expectedOn"].as_str().cmp(&b["expectedOn"].as_str()));
					return Ok(items.into());
				}
				items.sort_by(|a, b| {
					b["issueDate"]
						.as_str()
						.cmp(&a["issueDate"].as_str())
						.then_with(|| b["createdAt"].as_str().cmp(&a["createdAt"].as_str()))
				});
				let mut result = vec![];
				for (currency, [outstanding, late, draft]) in totals {
					result.push(json!({"currencyCode":currency,"outstandingMinor":safe(outstanding)?,"overdueMinor":safe(late)?,"draftMinor":safe(draft)?}));
				}
				Ok(json!({"items":items,"totals":result}))
			}
			"get" => {
				if !matches!(self.role.as_str(), "owner" | "admin" | "accountant") {
					return Err(DENIED);
				}
				let mut invoice = self.get("invoice", &a["invoiceId"])?.clone();
				let (state, due) = invoice_state(&invoice, today)?;
				let doc = invoice.as_object_mut().ok_or(INTERNAL)?;
				let lines = doc.remove("lines").ok_or(INTERNAL)?;
				let payments = doc.remove("payments").ok_or(INTERNAL)?;
				let deliveries = doc.remove("deliveries").ok_or(INTERNAL)?;
				for k in ["publicToken", "pdfPath", "pdfSha256"] {
					doc.remove(k);
				}
				let mut groups = BTreeMap::new();
				for line in lines.as_array().ok_or(INTERNAL)? {
					let group = groups
						.entry((
							text(&line["taxKind"])?,
							amount(&line["taxRateBasisPoints"])?,
						))
						.or_insert([0i128; 2]);
					group[0] += amount(&line["netMinor"])? as i128;
					group[1] += amount(&line["taxMinor"])? as i128;
				}
				let mut summary = vec![];
				for ((kind, rate), [net, tax]) in groups {
					summary.push(
						json!({"taxKind":kind,"rateBasisPoints":rate,"netMinor":safe(net)?,"taxMinor":safe(tax)?}),
					);
				}
				Ok(
					json!({"invoice":invoice,"lines":lines,"payments":payments,"deliveries":deliveries,"taxSummary":summary,
                   "state":state,"amountDueMinor":due,"form":"historical","missing":[],
                   "warnings":["Historical record. Issuance and jurisdiction checks are unavailable."],"notes":[]}),
				)
			}
			_ => Err(UNSUPPORTED),
		}
	}

	pub(super) fn audit_history(&self, a: &V) -> Result<V> {
		if self.details["accountingMode"] != "ledger" {
			return Err(CONFLICT);
		}
		let limit = if a["limit"].is_null() {
			100
		} else {
			amount(&a["limit"])?
		};
		if !(1..=200).contains(&limit) {
			return Err(INVALID);
		}
		let instant = |v: &V| {
			text(v)?
				.parse::<chrono::DateTime<Utc>>()
				.map_err(|_| INVALID)
		};
		let before = if a["before"].is_null() {
			None
		} else {
			Some(instant(&a["before"])?)
		};
		let mut rows = vec![];
		for event in self.list("audit") {
			let when = instant(&event["createdAt"])?;
			if before.is_none_or(|b| when < b) {
				rows.push(((when, id(&event["id"])?), event));
			}
		}
		rows.sort_by_key(|(key, _)| std::cmp::Reverse(*key));
		Ok(rows
			.into_iter()
			.take(limit as usize)
			.map(|(_, v)| v.clone())
			.collect())
	}

	pub(super) fn record_event(
		&mut self,
		action: &str,
		subject: &str,
		key: &V,
		payload: V,
	) -> Result<()> {
		let k = Uuid::new_v4();
		self.records.insert(k,("audit".into(),json!({"id":k,"entityId":self.key,"actorId":self.user,
          "action":action,"subjectType":subject,"subjectId":key,"payloadJson":payload.to_string(),"createdAt":now()})));
		Ok(())
	}

	pub(super) fn rule(&mut self, m: &str, a: &V) -> Result<V> {
		let key = &a["ruleId"];
		let payee = &a["payeeId"];
		match m {
			"list" => return Ok(self.list("rule").cloned().collect()),
			"get" => return self.get("rule", key).cloned(),
			"findMatchingEnvelope" => {
				self.get("payee", payee)?;
				return Ok(self
					.list("rule")
					.find(|r| r["payeeId"] == *payee && r["enabled"] == true)
					.map(|r| r["envelopeId"].clone())
					.unwrap_or_default());
			}
			_ => self.editor()?,
		}
		let mut r = match m {
			"create" => {
				self.get("payee", payee)?;
				if self.list("rule").any(|r| r["payeeId"] == *payee) {
					return Err(CONFLICT);
				}
				json!({"id":Uuid::new_v4(),"entityId":self.key,"payeeId":payee,"enabled":true,"createdAt":now()})
			}
			"update" => self.get("rule", key)?.clone(),
			"delete" => {
				let r = self.get("rule", key)?.clone();
				self.remove("rule", key)?;
				return Ok(r);
			}
			_ => return Err(UNSUPPORTED),
		};
		if m == "create" || !a["envelopeId"].is_null() {
			r["envelopeId"] = self.get("envelope", &a["envelopeId"])?["id"].clone();
		}
		if m == "update" && !a["enabled"].is_null() {
			r["enabled"] = json!(a["enabled"].as_bool().ok_or(INVALID)?);
		}
		self.records
			.insert(id(&r["id"])?, ("rule".into(), r.clone()));
		Ok(r)
	}
}

pub(super) async fn settings(tx: &Tx, user: Uuid, m: &str, a: &V) -> Result<V> {
	if !matches!(m, "get" | "setReportingCurrency") {
		return Err(UNSUPPORTED);
	}
	// Serialize lazy creation against the same Kit account, even before its first book.
	let args = vec![Sql::Uuid(user)];
	rows(
		tx,
		"SELECT id FROM auth.accounts WHERE id=$1 FOR UPDATE",
		args.clone(),
	)
	.await?;
	let stored = rows(
		tx,
		"SELECT payload FROM personal_records WHERE account_id=$1 AND kind='settings' FOR UPDATE",
		args.clone(),
	)
	.await?;
	let mut prefs = match stored.as_slice() {
		[row] => decode(&row[0])?,
		[] => {
			let first=rows(tx,"SELECT details FROM books WHERE owner_id=$1 ORDER BY (details::jsonb->>'createdAt')::timestamptz,id LIMIT 1",args).await?;
			let currency = match first.first() {
				Some(row) => decode(&row[0])?["baseCurrencyCode"].clone(),
				None => json!("USD"),
			};
			json!({"id":Uuid::new_v4(),"userId":user,"reportingCurrencyCode":currency,"privateGuide":false,"updatedAt":now()})
		}
		_ => return Err(CONFLICT),
	};
	if prefs["userId"] != json!(user) {
		return Err(CONFLICT);
	}
	if m == "setReportingCurrency" {
		if openbudget_money::currency_for_code(text(&a["currencyCode"])?).is_none() {
			return Err(INVALID);
		}
		prefs["reportingCurrencyCode"] = a["currencyCode"].clone();
		prefs["updatedAt"] = now().into();
	}
	if stored.is_empty() || m == "setReportingCurrency" {
		let sql = if stored.is_empty() {
			"INSERT INTO personal_records(id,account_id,kind,payload) VALUES ($1,$2,'settings',$3)"
		} else {
			"UPDATE personal_records SET payload=$3 WHERE id=$1 AND account_id=$2 AND kind='settings'"
		};
		write(
			tx,
			sql,
			vec![
				Sql::Uuid(id(&prefs["id"])?),
				Sql::Uuid(user),
				Sql::Text(prefs.to_string()),
			],
		)
		.await?;
	}
	Ok(prefs)
}

impl Book {
	fn valuation_history(&self, key: &V) -> Vec<V> {
		let mut history: Vec<_> = self
			.list("valuation")
			.filter(|v| v["accountId"] == *key)
			.cloned()
			.collect();
		history.sort_by_cached_key(|v| {
			std::cmp::Reverse(v["valuationDate"].as_str().unwrap_or_default().to_owned())
		});
		history
	}
	pub(super) fn valuations(&mut self, m: &str, a: &V) -> Result<V> {
		let key = if m == "deleteValuation" {
			self.get("valuation", &a["valuationId"])?["accountId"].clone()
		} else {
			a["accountId"].clone()
		};
		let mut account = self.get("account", &key)?.clone();
		if m == "listValuations" {
			return Ok(self.valuation_history(&key).into());
		}
		self.editor()?;
		if self.list("wallet").any(|w| w["accountId"] == key)
			|| account["balanceSource"] != "valuations"
			|| !account["closedAt"].is_null()
		{
			return Err(CONFLICT);
		}
		let result = if m == "deleteValuation" {
			let v = self.get("valuation", &a["valuationId"])?;
			if v["source"] != "manual" {
				return Err(CONFLICT);
			}
			self.remove("valuation", &a["valuationId"])?
		} else {
			let d = date(&a["valuationDate"])?;
			let zone: chrono_tz::Tz = text(&self.details["timeZone"])?
				.parse()
				.map_err(|_| INVALID)?;
			if d.year() < 1900 || d > Utc::now().with_timezone(&zone).date_naive() {
				return Err(INVALID);
			}
			let mut v = self
				.valuation_history(&key)
				.into_iter()
				.find(|v| date(&v["valuationDate"]) == Ok(d))
				.unwrap_or_else(|| json!({"accountId":key,"source":"manual"}));
			if v["source"] != "manual" {
				return Err(CONFLICT);
			}
			v["valuationDate"] = format!("{d}T00:00:00Z").into();
			v["valueMinor"] = amount(&a["valueMinor"])?.into();
			v["note"] = json!(a["note"].as_str().map(str::trim).filter(|s| !s.is_empty()));
			self.put("valuation", v)?
		};
		account["balanceMinor"] = self
			.valuation_history(&key)
			.first()
			.map(|v| v["valueMinor"].clone())
			.unwrap_or(json!(0));
		self.put("account", account)?;
		Ok(result)
	}
}
