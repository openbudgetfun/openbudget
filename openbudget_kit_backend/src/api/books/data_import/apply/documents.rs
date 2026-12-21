use super::*;
impl Run<'_> {
	pub(super) async fn documents(&mut self) -> Outcome<()> {
		if !crate::api::state::budget_granted(self.e.id) {
			return Err(crate::api::state::outside_reach().into());
		}
		if self.e.owner_id != self.user
			&& !openbudget_db::EntityMember::query()
				.filter(|m| m.entity_id.eq(self.e.id) & m.user_id.eq(self.user))
				.first(self.tx())
				.await?
				.is_some_and(|m| RoleLevel::Books.granted_to_member(&m.role))
		{
			return Err(Error::forbidden(
				"Books access is required to import Xero documents.",
			));
		}
		if !self.b.chart.is_empty() || !self.b.balances.is_empty() {
			self.opening().await?
		}
		let mut contacts = vec![];
		for c in &self.b.contacts {
			if c["isSupplier"] == true && c["isCustomer"] != true {
				continue;
			}
			let mut row = c.clone();
			if let Some(country) = text(c, "country") {
				if country.len() == 2 && country.bytes().all(|c| c.is_ascii_alphabetic()) {
					row["countryCode"] = json!(country.to_uppercase())
				} else {
					row["addressLines"]
						.as_array_mut()
						.ok_or_else(|| Error::validation("Invalid address"))?
						.push(json!(country))
				}
			}
			contacts.push(row);
		}
		let mut sales = vec![];
		for i in &self.b.invoices {
			if i["kind"] != "sales" {
				continue;
			}
			let mut row = i.clone();
			if row["taxInclusive"] == true {
				for line in row["lines"]
					.as_array_mut()
					.ok_or_else(|| Error::validation("Missing invoice lines"))?
				{
					line["lineAmountMinor"] =
						json!(number(line, "lineAmountMinor")? - number(line, "taxAmountMinor")?);
				}
			}
			sales.push(row);
		}
		let left = self.b.invoices.len() - sales.len();
		if left > 0 {
			self.progress["errors"] = json!([format!(
				"{left} supplier bills and credit notes were left out: invoicing takes sales invoices only."
			)]);
			self.progress["errorCount"] = json!(1);
		}
		if !contacts.is_empty() || !sales.is_empty() {
			let result = invoice::import::insert(self.tx(), self.e, &contacts, &sales).await?;
			for key in ["contactsCreated", "invoicesCreated"] {
				self.progress[key] = result[key].clone()
			}
		}
		Ok(())
	}

	async fn opening(&mut self) -> Outcome<()> {
		ledger(self.e)?;
		let e = self.e;
		let user = self.user;
		let mut chart = LedgerAccount::query()
			.filter(|a| a.entity_id.eq(e.id))
			.all(self.tx())
			.await?;
		for a in &self.b.chart {
			let code = text(a, "code").ok_or_else(|| Error::validation("Missing chart code"))?;
			let kind = match fold(s_opt(a, "type").unwrap_or("")).as_str() {
				"asset" | "current asset" | "fixed asset" | "non-current asset" | "prepayment" => {
					"asset"
				}
				"liability" | "current liability" | "non-current liability" => "liability",
				"equity" => "equity",
				"income" | "revenue" | "sales" | "other income" => "income",
				"expense" | "direct costs" | "overheads" | "depreciation" => "expense",
				_ => {
					return Err(Error::validation(
						"This Xero account type needs manual mapping",
					));
				}
			};
			if let Some(existing) = chart.iter().find(|x| x.code == code) {
				if existing.kind != kind
					|| existing.archived_at.is_some()
					|| a["name"] != existing.name
				{
					return Err(Error::validation(
						"A chart code conflicts with an existing account",
					));
				}
				continue;
			}
			chart::mutate(
				self.tx(),
				e,
				user,
				"createAccount",
				&json!({"code":code,"name":a["name"],"type":kind}),
			)
			.await?;
		}
		let Some(first) = self.b.balances.first() else {
			return Ok(());
		};
		let day = date(first, "date").map_err(|_| {
			Error::validation("A trial balance needs an ISO as-of date on each line")
		})?;
		let date_key = day.date_naive().to_string();
		let mut source = self
			.b
			.balances
			.iter()
			.map(Value::to_string)
			.collect::<Vec<_>>();
		source.sort_unstable();
		let key = format!("{date_key}:{:x}", Sha256::digest(source.join("\n")));
		if self.seen("opening", &key) {
			return Ok(());
		}
		if Journal::query()
			.filter(|j| j.entity_id.eq(e.id))
			.first(self.tx())
			.await?
			.is_some()
		{
			return Err(Error::validation("An opening balance requires empty books"));
		}
		chart = LedgerAccount::query()
			.filter(|a| a.entity_id.eq(e.id))
			.all(self.tx())
			.await?;
		let mut lines = vec![];
		let mut seen = std::collections::HashSet::new();
		for row in &self.b.balances {
			let a = chart
				.iter()
				.find(|x| row["code"] == x.code)
				.ok_or_else(|| Error::validation("Missing trial balance account"))?;
			if !seen.insert(a.id)
				|| date(row, "date")? != day
				|| a.system_role.is_some()
				|| a.archived_at.is_some()
				|| a.currency_code
					.as_ref()
					.is_some_and(|c| c != &e.base_currency_code)
			{
				return Err(Error::validation(
					"This trial balance needs manual account or currency reconciliation",
				));
			}
			let debit = number(row, "debitMinor")?;
			let credit = number(row, "creditMinor")?;
			if debit == 0 && credit == 0 {
				continue;
			}
			lines.push(json!({"ledgerAccountId":a.id,"currencyCode":e.base_currency_code,"debitMinor":debit,"creditMinor":credit,"baseDebitMinor":debit,"baseCreditMinor":credit}));
		}
		let input = json!({"reference":"Xero opening balance","date":date_key,"source":"opening","lines":lines});
		let draft = journal::change(self.tx(), e, user, "saveDraftJournal", &input, None).await?;
		let k = id(&draft, "id")?;
		journal::change(self.tx(), e, user, "postJournal", &input, Some(k)).await?;
		journal::set_lock(self.tx(), e, user, day).await?;
		self.link("opening", &key, Some(k.uuid())).await
	}
}
