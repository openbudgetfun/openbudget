use super::*;
use openbudget_core::ledger::chart_for_books;

async fn record(
	tx: &Tx,
	e: &Entity,
	user: User,
	a: &LedgerAccount,
	account: Option<Id<Account>>,
) -> Outcome<()> {
	audit(tx,e,user,"ledgerAccountCreated","ledgerAccount",a.id.uuid(),json!({"before":null,"after":{"code":a.code,"name":a.name,"type":a.kind,"systemRole":a.system_role,"currencyCode":a.currency_code,"taxCategoryCode":a.tax_category_code,"accountId":account.map(|i|i.to_string())}})).await
}

/// Call after inserting a money account while holding its entity write lock.
/// PARITY-SEAM: the household account creator calls this in the same transaction.
pub(crate) async fn attach_money_account(
	tx: &Tx,
	e: &Entity,
	account: &mut Account,
	user: User,
) -> Outcome<()> {
	if account.entity_id != e.id {
		return Err(Error::not_found("Account not found."));
	}
	if account.balance_source != "transactions" || account.ledger_account_id.is_some() {
		return Ok(());
	}
	let existing = LedgerAccount::query()
		.filter(|a| a.entity_id.eq(e.id))
		.all(tx)
		.await?;
	let codes = existing
		.iter()
		.map(|a| a.code.as_str())
		.collect::<std::collections::HashSet<_>>();
	let code = (1000..)
		.map(|i| i.to_string())
		.find(|s| !codes.contains(s.as_str()))
		.unwrap();
	let a = NewLedgerAccount {
		entity_id: e.id,
		code,
		name: account.name.clone(),
		kind: if matches!(
			account.kind.as_str(),
			"creditCard" | "loan" | "mortgage" | "otherLiability"
		) {
			"liability"
		} else {
			"asset"
		}
		.into(),
		currency_code: (account.currency_code != e.base_currency_code)
			.then(|| account.currency_code.clone()),
		system_role: None,
		tax_category_code: None,
		archived_at: None,
	}
	.insert(tx)
	.await?;
	record(tx, e, user, &a, Some(account.id)).await?;
	account.ledger_account_id = Some(a.id.uuid());
	account.save(tx).await.map_err(taken(
		"This account is already linked to the books. Try again.",
	))?;
	Ok(())
}

pub(super) async fn enable(tx: &Tx, e: &mut Entity, user: User) -> Outcome<Value> {
	if e.accounting_mode == "ledger" {
		return Ok(json!(crate::api::budget::entity_json(e)));
	}
	if e.kind == "individual" {
		return Err(Error::validation(
			"Only sole-trader and company entities can use the ledger.",
		));
	}
	let template = chart_for_books(&e.country_code, &e.kind).ok_or_else(|| {
		Error::validation(format!(
			"No chart of accounts template exists for {} {} books.",
			e.country_code, e.kind
		))
	})?;
	let before = e.accounting_mode.clone();
	let seeded = template.len();
	for a in &template {
		NewLedgerAccount {
			entity_id: e.id,
			code: a.code.into(),
			name: a.name.into(),
			kind: a.kind.into(),
			system_role: a.system_role.map(str::to_owned),
			currency_code: None,
			tax_category_code: None,
			archived_at: None,
		}
		.insert(tx)
		.await
		.map_err(taken("The books are already set up for this budget."))?;
	}
	let mut accounts = Account::query()
		.filter(|a| a.entity_id.eq(e.id) & a.balance_source.eq("transactions".to_owned()))
		.order_by(|a| a.id.asc())
		.all(tx)
		.await?;
	for a in &accounts {
		lock(tx, "account", a.id.uuid()).await?;
	}
	accounts.sort_by_key(|a| (a.sort_order, a.id.uuid()));
	let mut linked = 0;
	for a in &mut accounts {
		if a.ledger_account_id.is_none() {
			let mut fresh = Account::query()
				.filter(|r| r.entity_id.eq(e.id) & r.id.eq(a.id))
				.one(tx)
				.await?;
			attach_money_account(tx, e, &mut fresh, user).await?;
			linked += 1;
		}
	}

	e.accounting_mode = "ledger".into();
	e.save(tx).await?;
	audit(tx,e,user,"ledgerEnabled","entity",e.id.uuid(),json!({"before":{"accountingMode":before,"kind":e.kind,"countryCode":e.country_code,"baseCurrencyCode":e.base_currency_code},"after":{"accountingMode":"ledger","seededAccountCount":seeded,"linkedMoneyAccountCount":linked}})).await?;
	Ok(json!(crate::api::budget::entity_json(e)))
}

pub(super) async fn mutate(tx: &Tx, e: &Entity, user: User, m: &str, v: &Value) -> Outcome<Value> {
	let accounts = LedgerAccount::query()
		.filter(|a| a.entity_id.eq(e.id))
		.all(tx)
		.await?;
	if m == "archiveAccount" {
		let key = id(v, "accountId")?;
		let mut a = accounts
			.into_iter()
			.find(|a| a.id == key)
			.ok_or_else(|| Error::not_found("Ledger account not found."))?;
		lock(tx, "ledger_account", a.id.uuid()).await?;
		if a.system_role.is_some() {
			return Err(Error::validation(format!(
				"Structural account {} cannot be archived or deleted.",
				a.code
			)));
		}
		if Account::query()
			.filter(|r| r.entity_id.eq(e.id) & r.ledger_account_id.eq(Some(a.id.uuid())))
			.first(tx)
			.await?
			.is_some()
		{
			return Err(Error::validation(format!(
				"Linked account {} cannot be archived.",
				a.code
			)));
		}
		if a.archived_at.is_none() {
			a.archived_at = Some(stamp());
			a.save(tx).await?;
			audit(tx,e,user,"ledgerAccountArchived","ledgerAccount",a.id.uuid(),json!({"before":{"code":a.code,"name":a.name,"type":a.kind,"currencyCode":a.currency_code,"archivedAt":null},"after":{"code":a.code,"archivedAt":a.archived_at}})).await?;
		}
		return Ok(json!(ledger_account_json(&a)));
	}
	let required =
		|k| text(v, k).ok_or_else(|| Error::validation(format!("{k} must not be empty.")));
	let code = required("code")?;
	let name = required("name")?;
	let kind = required("type")?;
	let system_role = text(v, "systemRole");
	if LedgerAccountType::parse(&kind).is_none() || kind == "revenue" {
		return Err(Error::validation("Invalid account type."));
	}
	if accounts.iter().any(|a| a.code == code) {
		return Err(Error::validation(format!(
			"Account code {code} is already in use."
		)));
	}
	if let Some(role) = &system_role
		&& let Some(existing) = accounts.iter().find(|a| a.system_role == system_role)
	{
		return Err(Error::validation(format!(
			"{role} is already assigned to account {}.",
			existing.code
		)));
	}
	if let Some(role) = &system_role
		&& ![
			"bank",
			"bankClearing",
			"accountsReceivable",
			"accountsPayable",
			"vatControl",
			"payrollLiabilities",
			"directorsLoan",
			"ownerDrawings",
			"retainedEarnings",
			"openingBalanceEquity",
			"suspense",
			"rounding",
			"realisedFx",
			"unrealisedFx",
		]
		.contains(&role.as_str())
	{
		return Err(Error::validation("Invalid account role."));
	}
	let a = NewLedgerAccount {
		entity_id: e.id,
		code,
		name,
		kind,
		system_role,
		currency_code: s_opt(v, "currencyCode").map(currency).transpose()?,
		tax_category_code: text(v, "taxCategoryCode"),
		archived_at: None,
	}
	.insert(tx)
	.await
	.map_err(taken("That account code or role is already in use."))?;
	record(tx, e, user, &a, None).await?;
	Ok(json!(ledger_account_json(&a)))
}
