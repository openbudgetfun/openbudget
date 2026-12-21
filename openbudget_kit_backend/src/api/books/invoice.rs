use super::*;
use openbudget_core::invoicing::number_floor;
fn invoice_profile_json(p: &InvoiceProfile) -> Value {
	json!({
		"id": p.id.to_string(),
		"entityId": p.entity_id.to_string(),
		"tradingName": p.trading_name,
		"legalName": p.legal_name,
		"address": p.address,
		"email": p.email,
		"phone": p.phone,
		"website": p.website,
		"taxRegistered": p.tax_registered,
		"taxNumber": p.tax_number,
		"companyNumber": p.company_number,
		"paymentDetails": p.payment_details,
		"footer": p.footer,
		"accentColor": p.accent_color,

		"logoMimeType": p.logo_mime_type,

		"paymentTermsDays": p.payment_terms_days,
		"defaultTaxRateBasisPoints": p.default_tax_rate_basis_points,
		"taxRounding": p.tax_rounding,
		"numberPrefix": p.number_prefix,
		"numberWidth": p.number_width,
		"nextNumber": p.next_number,
		"remindersEnabled": p.reminders_enabled,
	})
}

fn contact_json(c: &Contact) -> Value {
	json!({
		"id": c.id.to_string(),
		"entityId": c.entity_id.to_string(),
		"name": c.name,
		"email": c.email,
		"phone": c.phone,
		"taxNumber": c.tax_number,
		"addressLines": c.address_lines,
		"city": c.city,
		"region": c.region,
		"postalCode": c.postal_code,
		"countryCode": c.country_code,
		"isCustomer": c.is_customer,
		"isSupplier": c.is_supplier,
		"archivedAt": c.archived_at.map(|t| t.to_rfc3339()),
	})
}

fn invoice_json(
	inv: &Invoice,
	lines: &[InvoiceLine],
	payments: &[InvoicePayment],
	deliveries: &[InvoiceDelivery],
) -> Value {
	json!({
		"id": inv.id.to_string(),
		"entityId": inv.entity_id.to_string(),
		"contactId": inv.contact_id.map(|id| id.to_string()),
		"status": inv.status,

		"number": inv.number,
		"reference": inv.reference,
		"currencyCode": inv.currency_code,
		"issueDate": inv.issue_date.to_rfc3339(),
		"supplyDate": inv.supply_date.map(|t| t.to_rfc3339()),
		"dueDate": inv.due_date.to_rfc3339(),
		"taxInclusive": inv.tax_inclusive,
		"taxRounding": inv.tax_rounding,
		"taxRegistered": inv.tax_registered,
		"subtotalMinor": inv.subtotal_minor,
		"taxMinor": inv.tax_minor,
		"totalMinor": inv.total_minor,
		"paidMinor": inv.paid_minor,
		"amountDueMinor": (inv.total_minor - inv.paid_minor).max(0),
		"customerName": inv.customer_name,
		"customerEmail": inv.customer_email,
		"customerAddress": inv.customer_address,
		"customerTaxNumber": inv.customer_tax_number,
		"notes": inv.notes,
		"supplierName": inv.supplier_name,
		"supplierAddress": inv.supplier_address,
		"supplierTaxNumber": inv.supplier_tax_number,
		"remindersEnabled": inv.reminders_enabled,
		"remindersSent": inv.reminders_sent,
		"lastReminderAt": inv.last_reminder_at.map(|t| t.to_rfc3339()),
		"pdfSha256":inv.pdf_sha256,"taxInTaxCurrencyMinor":inv.tax_in_tax_currency_minor,"taxCurrencyRate":inv.tax_currency_rate,"taxCurrencyRateDate":inv.tax_currency_rate_date,"source":inv.source,"sourceId":inv.source_id,
		"issuedAt": inv.issued_at.map(|t| t.to_rfc3339()),
		"firstSentAt": inv.first_sent_at.map(|t| t.to_rfc3339()),
		"voidedAt": inv.voided_at.map(|t| t.to_rfc3339()),
		"voidReason": inv.void_reason,
		"createdAt": inv.created_at.to_rfc3339(),
		"lines": lines.iter().map(|l| json!({
			"id": l.id.to_string(),
			"invoiceId": l.invoice_id.to_string(),
			"position": l.position,
			"description": l.description,
			"quantityThousandths": l.quantity_thousandths,
			"unitPriceMinor": l.unit_price_minor,
			"discountBasisPoints": l.discount_basis_points,
			"taxKind": l.tax_kind,
			"taxRateBasisPoints": l.tax_rate_basis_points,
			"netMinor": l.net_minor,
			"taxMinor": l.tax_minor,
			"grossMinor": l.gross_minor,
		})).collect::<Vec<_>>(),
		"payments": payments.iter().map(|p| json!({
			"id": p.id.to_string(),
			"invoiceId": p.invoice_id.to_string(),
			"amountMinor": p.amount_minor,
			"paidOn": p.paid_on.to_rfc3339(),
			"transactionId": p.transaction_id.map(|id| id.to_string()),
			"note": p.note,
		})).collect::<Vec<_>>(),
		"deliveries": deliveries.iter().map(|d| json!({
			"id": d.id.to_string(),
			"kind": d.kind,
			"toEmail": d.to_email,
			"subject": d.subject,
			"succeeded": d.succeeded,
			"failure": d.failure,"pdfSha256":d.pdf_sha256,
			"createdAt": d.created_at.to_rfc3339(),
		})).collect::<Vec<_>>(),
	})
}

pub(crate) fn default_profile(e: &Entity) -> InvoiceProfile {
	NewInvoiceProfile {
		entity_id: e.id,
		trading_name: e.name.clone(),
		legal_name: None,
		address: None,
		email: None,
		phone: None,
		website: None,
		tax_registered: false,
		tax_number: None,
		company_number: None,
		payment_details: None,
		footer: None,
		accent_color: "#0F766E".into(),
		logo_path: None,
		logo_mime_type: None,
		logo_token: None,
		payment_terms_days: 30,
		default_tax_rate_basis_points: 0,
		tax_rounding: "perLine".into(),
		number_prefix: "INV-".into(),
		number_width: 4,
		next_number: 1,
		reminders_enabled: true,
	}
	.into_row()
}
pub async fn handle_invoice(
	state: &BackendState,
	m: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Outcome<Response> {
	let user = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;
	let result = Box::pin(dispatch(state, user, m, &args)).await?;
	Ok(encode_response(WireFormat::negotiate(headers), &result))
}
fn today(e: &Entity) -> Outcome<Day> {
	let day = jiff::Timestamp::now()
		.in_tz(&e.time_zone)
		.map_err(|_| Error::validation("Invalid entity time zone."))?
		.date();
	crate::api::budget::parse_timestamp(&day.to_string())
}
fn limited(v: &Value, keys: &[&str]) -> Outcome<()> {
	if keys
		.iter()
		.any(|k| v[*k].as_str().is_some_and(|s| s.chars().count() > 2000))
	{
		return Err(Error::validation("A detail is too long."));
	}
	Ok(())
}
fn email(v: &Value, k: &str) -> Outcome<Option<String>> {
	let addr = text(v, k);
	if let Some(a) = &addr
		&& (a.len() > 254
			|| a.chars()
				.any(|c| c.is_whitespace() || c.is_control() || "<>,;".contains(c))
			|| !a.split_once('@').is_some_and(|(name, host)| {
				!name.is_empty()
					&& !host.contains('@')
					&& host
						.split_once('.')
						.is_some_and(|(x, y)| !x.is_empty() && !y.is_empty())
			})) {
		return Err(Error::validation("That email address looks wrong."));
	}
	Ok(addr)
}
fn name(v: &Value, k: &str) -> Outcome<String> {
	text(v, k)
		.filter(|n| n.chars().count() <= 200 && !n.chars().any(char::is_control))
		.ok_or_else(|| Error::validation("A name is required."))
}
fn bounded(v: &Value, k: &str, default: i64, min: i64, max: i64) -> Outcome<i64> {
	let n = if v.get(k).is_some() {
		number(v, k)?
	} else {
		default
	};
	if !(min..=max).contains(&n) {
		return Err(Error::validation(format!("{k} is out of range.")));
	}
	Ok(n)
}
async fn floor(tx: &Tx, p: &InvoiceProfile) -> Outcome<i64> {
	let rows = Invoice::query()
		.filter(|r| r.entity_id.eq(p.entity_id) & r.number.is_not_null())
		.all(tx)
		.await?;
	Ok(number_floor(
		&p.number_prefix,
		rows.iter().filter_map(|r| r.number.as_deref()),
	))
}
async fn profile(
	state: &BackendState,
	tx: &Tx,
	m: &str,
	v: &Value,
	mut p: InvoiceProfile,
	saved: bool,
) -> Outcome<Value> {
	if m == "saveProfile" {
		limited(
			v,
			&[
				"legalName",
				"address",
				"phone",
				"website",
				"taxNumber",
				"companyNumber",
				"paymentDetails",
				"footer",
			],
		)?;
		p.trading_name = name(v, "tradingName")?;
		p.email = email(v, "email")?;
		p.legal_name = text(v, "legalName");
		p.address = text(v, "address");
		p.phone = text(v, "phone");
		p.website = text(v, "website");
		p.tax_number = text(v, "taxNumber");
		p.company_number = text(v, "companyNumber");
		p.payment_details = text(v, "paymentDetails");
		p.footer = text(v, "footer");
		p.tax_registered = v["taxRegistered"] == true;
		if p.tax_registered && p.tax_number.is_none() {
			return Err(Error::validation(
				"Add your VAT number, or turn off VAT registration.",
			));
		}
		p.accent_color = s_opt(v, "accentColor")
			.unwrap_or("#0F766E")
			.to_ascii_uppercase();
		if p.accent_color.len() != 7
			|| !p.accent_color.starts_with('#')
			|| !p.accent_color[1..].bytes().all(|b| b.is_ascii_hexdigit())
		{
			return Err(Error::validation("Pick a colour like #0F766E."));
		}
		p.payment_terms_days = bounded(v, "paymentTermsDays", 30, 0, 365)? as i32;
		p.default_tax_rate_basis_points =
			bounded(v, "defaultTaxRateBasisPoints", 0, 0, 10000)? as i32;
		p.tax_rounding = s_opt(v, "taxRounding").unwrap_or("perLine").into();
		p.number_prefix = v["numberPrefix"].as_str().unwrap_or("INV-").into();
		if p.number_prefix.trim() != p.number_prefix
			|| p.number_prefix.chars().count() > 20
			|| p.number_prefix.chars().any(char::is_control)
			|| !matches!(p.tax_rounding.as_str(), "perLine" | "perInvoice")
		{
			return Err(Error::validation("Invalid invoice series or tax rounding."));
		}
		p.number_width = bounded(v, "numberWidth", 4, 1, 12)? as i32;
		p.next_number = bounded(v, "nextNumber", 1, 1, 999999999999)?;
		p.reminders_enabled = v["remindersEnabled"].as_bool().unwrap_or(true);
	} else if m == "setLogo" || m == "clearLogo" {
		delivery::logo(tx, &mut p, m, v).await?;
	}
	let lowest = floor(tx, &p).await?;
	if m == "saveProfile" && p.next_number < lowest {
		return Err(Error::validation(format!(
			"The next invoice number must be {lowest} or higher, because lower numbers in this series are already used."
		)));
	}
	p.next_number = p.next_number.max(lowest);
	let change = m != "profile" && (m != "clearLogo" || saved);
	if change {
		// A fresh logo token could only collide with another by chance.
		let retry = || taken("The logo could not be saved. Try again.");
		if saved {
			p.save(tx).await.map_err(retry())?;
		} else {
			insert_many_fast(tx, vec![p.clone()]).await.map_err(retry())?;
		}
	}
	let mut data = invoice_profile_json(&p);
	if !saved && !change {
		data["id"] = Value::Null
	}
	Ok(
		json!({"profile":data,"saved":saved||change,"lowestNextNumber":lowest,"nextNumberPreview":format_invoice_number(&p.number_prefix,p.number_width,p.next_number),"logoUrl":delivery::logo_url(state,&p)}),
	)
}

async fn contact(tx: &Tx, e: &Entity, key: Id<Contact>) -> Outcome<Contact> {
	Contact::query()
		.filter(|c| c.entity_id.eq(e.id) & c.id.eq(key))
		.first(tx)
		.await?
		.ok_or_else(|| Error::not_found("Contact not found."))
}
async fn customers(tx: &Tx, e: &Entity, m: &str, v: &Value) -> Outcome<Value> {
	if m == "contacts" {
		let rows = Contact::query()
			.filter(|c| c.entity_id.eq(e.id) & c.is_customer.eq(true) & c.archived_at.is_null())
			.order_by(|c| c.name.asc())
			.all(tx)
			.await?;
		return Ok(json!(rows.iter().map(contact_json).collect::<Vec<_>>()));
	}
	if m == "archiveContact" {
		let mut c = contact(tx, e, id(v, "contactId")?).await?;
		c.archived_at = Some(stamp());
		c.save(tx).await?;
		return Ok(Value::Null);
	}
	limited(
		v,
		&[
			"addressLines",
			"phone",
			"taxNumber",
			"city",
			"postalCode",
			"region",
		],
	)?;
	let country_code = text(v, "countryCode").map(|s| s.to_ascii_uppercase());
	if country_code
		.as_ref()
		.is_some_and(|s| s.len() != 2 || !s.bytes().all(|b| b.is_ascii_uppercase()))
	{
		return Err(Error::validation("Use a two-letter country code."));
	}
	let mut c = NewContact {
		entity_id: e.id,
		name: name(v, "name")?,
		email: email(v, "email")?,
		phone: text(v, "phone"),
		tax_number: text(v, "taxNumber"),
		address_lines: text(v, "addressLines"),
		city: text(v, "city"),
		region: text(v, "region"),
		postal_code: text(v, "postalCode"),
		country_code,
		is_customer: true,
		is_supplier: false,
		source_id: None,
		archived_at: None,
	}
	.into_row();
	if let Some(key) = optional(v, "contactId")? {
		let old = contact(tx, e, key).await?;
		c.id = old.id;
		c.source_id = old.source_id;
		c.created_at = old.created_at;
		c.archived_at = old.archived_at;
		c.is_supplier = old.is_supplier;
		c.is_customer = old.is_customer;
		c.save(tx).await?;
	} else {
		insert_many_fast(tx, vec![c.clone()]).await?;
	}
	Ok(contact_json(&c))
}
fn display(i: &Invoice, now: Day) -> (&'static str, i64) {
	let status = if i.status == "issued" && i.first_sent_at.is_some() {
		"sent"
	} else {
		&i.status
	};
	let s = derive_invoice_status(
		status,
		i.total_minor,
		i.paid_minor,
		i.due_date.date_naive(),
		now.date_naive(),
	);
	let due = if matches!(status, "sent" | "issued") {
		i.total_minor.saturating_sub(i.paid_minor).max(0)
	} else {
		0
	};
	(if s == "issued" { "awaitingPayment" } else { s }, due)
}
async fn list(tx: &Tx, e: &Entity, m: &str, v: &Value) -> Outcome<Value> {
	let now = today(e)?;
	let until = (!v["until"].is_null())
		.then(|| date(v, "until"))
		.transpose()?;
	let rows = Invoice::query()
		.filter(|i| i.entity_id.eq(e.id))
		.order_by(|i| i.issue_date.desc())
		.order_by(|i| i.created_at.desc())
		.order_by(|i| i.id.desc())
		.all(tx)
		.await?;
	let mut totals = std::collections::BTreeMap::<String, [i64; 3]>::new();
	let mut items = vec![];
	for i in rows {
		let (state, due) = display(&i, now);
		if m == "expectedIncome" {
			let expected = now.max(i.due_date);
			if due > 0 && until.is_none_or(|d| d >= expected) {
				items.push(json!({"invoiceId":i.id,"number":i.number,"customerName":i.customer_name,"currencyCode":i.currency_code,"amountMinor":due,"expectedOn":expected,"late":i.due_date<now}));
			}
			continue;
		}
		items.push(json!({"id":i.id,"number":i.number,"customerName":i.customer_name,"currencyCode":i.currency_code,"totalMinor":i.total_minor,"amountDueMinor":due,"issueDate":i.issue_date,"dueDate":i.due_date,"state":state}));
		let sums = totals.entry(i.currency_code).or_default();
		for (sum, amount) in sums.iter_mut().zip([
			due,
			if state == "overdue" { due } else { 0 },
			if state == "draft" { i.total_minor } else { 0 },
		]) {
			*sum = sum
				.checked_add(amount)
				.ok_or_else(|| Error::validation("Invoice total overflow."))?;
		}
	}
	if m == "expectedIncome" {
		items.sort_by(|a, b| a["expectedOn"].as_str().cmp(&b["expectedOn"].as_str()));
		return Ok(json!(items));
	}
	Ok(
		json!({"items":items,"totals":totals.into_iter().map(|(c,[outstanding,overdue,draft])|json!({"currencyCode":c,"outstandingMinor":outstanding,"overdueMinor":overdue,"draftMinor":draft})).collect::<Vec<_>>()}),
	)
}
async fn lines(tx: &Tx, i: &Invoice) -> Outcome<Vec<InvoiceLine>> {
	Ok(InvoiceLine::query()
		.filter(|l| l.invoice_id.eq(i.id))
		.order_by(|l| l.position.asc())
		.all(tx)
		.await?)
}
fn customer(i: &mut Invoice, c: Contact) {
	i.contact_id = Some(c.id);
	i.customer_name = Some(c.name);
	i.customer_email = c.email;
	i.customer_tax_number = c.tax_number;
	i.customer_address = Some(
		[
			c.address_lines,
			c.city,
			c.region,
			c.postal_code,
			c.country_code,
		]
		.into_iter()
		.flatten()
		.collect::<Vec<_>>()
		.join("\n"),
	);
}
fn supplier(i: &mut Invoice, p: &InvoiceProfile) {
	i.supplier_name = Some(p.trading_name.clone());
	i.supplier_address = p.address.clone();
	i.supplier_tax_number = p.tax_number.clone().filter(|_| p.tax_registered);
	i.tax_registered = p.tax_registered;
}
fn calculate(i: &mut Invoice, rows: &mut [InvoiceLine], p: &InvoiceProfile) -> Outcome<()> {
	let inputs = rows
		.iter()
		.map(|l| InvoiceLineInput {
			quantity_thousandths: l.quantity_thousandths,
			unit_price_minor: l.unit_price_minor,
			discount_basis_points: l.discount_basis_points,
			tax_kind: InvoiceTaxKind::parse(&l.tax_kind),
			tax_rate_basis_points: l.tax_rate_basis_points,
		})
		.collect::<Vec<_>>();
	let totals = compute_invoice_totals(
		&inputs,
		i.tax_inclusive,
		InvoiceTaxRounding::parse(&p.tax_rounding),
	)
	.map_err(Error::validation)?;
	i.tax_rounding = p.tax_rounding.clone();
	i.tax_registered = p.tax_registered;
	i.subtotal_minor = totals.subtotal_minor;
	i.tax_minor = totals.tax_minor;
	i.total_minor = totals.total_minor;
	for (l, a) in rows.iter_mut().zip(totals.lines) {
		l.net_minor = a.net_minor;
		l.tax_minor = a.tax_minor;
		l.gross_minor = a.gross_minor;
	}
	Ok(())
}
async fn draft(
	tx: &Tx,
	e: &Entity,
	v: &Value,
	p: &InvoiceProfile,
	existing: Option<Invoice>,
) -> Outcome<Invoice> {
	if existing.as_ref().is_some_and(|i| i.status != "draft") {
		return Err(Error::validation(
			"An issued invoice cannot be edited. Void it and make a new one instead.",
		));
	}
	limited(v, &["notes", "reference"])?;
	let issue_date = if v["issueDate"].is_null() {
		today(e)?
	} else {
		date(v, "issueDate")?
	};
	let due_date = if v["dueDate"].is_null() {
		issue_date
			.checked_add_signed(Duration::days(p.payment_terms_days.into()))
			.ok_or_else(|| Error::validation("Invalid due date."))?
	} else {
		date(v, "dueDate")?
	};
	if due_date < issue_date {
		return Err(Error::validation(
			"The due date cannot be before the issue date.",
		));
	}
	let mut i = NewInvoice {
		entity_id: e.id,
		contact_id: None,
		status: "draft".into(),
		number: None,
		reference: text(v, "reference"),
		currency_code: currency(v["currencyCode"].as_str().unwrap_or(&e.base_currency_code))?,
		issue_date,
		due_date,
		supply_date: (!v["supplyDate"].is_null())
			.then(|| date(v, "supplyDate"))
			.transpose()?,
		tax_inclusive: v["taxInclusive"] == true,
		tax_rounding: p.tax_rounding.clone(),
		tax_registered: p.tax_registered,
		subtotal_minor: 0,
		tax_minor: 0,
		total_minor: 0,
		paid_minor: 0,
		tax_in_tax_currency_minor: None,
		tax_currency_rate: None,
		tax_currency_rate_date: None,
		customer_name: None,
		customer_email: None,
		customer_tax_number: None,
		customer_address: None,
		notes: text(v, "notes"),
		supplier_name: None,
		supplier_address: None,
		supplier_tax_number: None,
		reminders_enabled: v["remindersEnabled"]
			.as_bool()
			.or_else(|| existing.as_ref().map(|i| i.reminders_enabled))
			.unwrap_or(p.reminders_enabled),
		reminders_sent: 0,
		last_reminder_at: None,
		public_token: None,
		pdf_path: None,
		pdf_sha256: None,
		source: "created".into(),
		source_id: None,
		issued_at: None,
		first_sent_at: None,
		voided_at: None,
		void_reason: None,
	}
	.into_row();
	if let Some(old) = &existing {
		i.id = old.id;
		i.created_at = old.created_at;
		i.source = old.source.clone();
		i.source_id = old.source_id.clone();
	}
	if let Some(key) = optional(v, "contactId")? {
		customer(&mut i, contact(tx, e, key).await?)
	}
	let raw = v["lines"]
		.as_array()
		.filter(|a| a.len() <= 200)
		.ok_or_else(|| Error::validation("An invoice can have at most 200 lines."))?;
	let mut rows = vec![];
	for (n, l) in raw.iter().enumerate() {
		let description = text(l, "description").unwrap_or_default();
		let kind = s_opt(l, "taxKind").unwrap_or("standard");
		if description.chars().count() > 500
			|| !matches!(
				kind,
				"standard" | "exempt" | "zeroRated" | "noTax" | "reverseCharge"
			) {
			return Err(Error::validation(
				"Invalid tax kind or line description over 500 characters.",
			));
		}
		rows.push(
			NewInvoiceLine {
				invoice_id: i.id,
				position: n as i32,
				description,
				quantity_thousandths: bounded(
					l,
					"quantityThousandths",
					1000,
					0,
					1_000_000_000_000,
				)?,
				unit_price_minor: bounded(
					l,
					"unitPriceMinor",
					0,
					-1_000_000_000_000,
					1_000_000_000_000,
				)?,
				discount_basis_points: bounded(l, "discountBasisPoints", 0, 0, 10000)? as i32,
				tax_kind: kind.into(),
				tax_rate_basis_points: bounded(l, "taxRateBasisPoints", 0, 0, 10000)? as i32,
				net_minor: 0,
				tax_minor: 0,
				gross_minor: 0,
			}
			.into_row(),
		);
	}
	calculate(&mut i, &mut rows, p)?;
	if existing.is_some() {
		i.save(tx).await?;
		InvoiceLine::query()
			.filter(|l| l.invoice_id.eq(i.id))
			.delete(tx)
			.await?;
	} else {
		insert_many_fast(tx, vec![i.clone()]).await?;
	}
	if !rows.is_empty() {
		insert_many_fast(tx, rows).await?;
	}
	Ok(i)
}

fn check(i: &Invoice, rows: &[InvoiceLine], e: &Entity, gbp: Option<i64>) -> Value {
	use openbudget_core::invoicing::{InvoiceFacts, InvoiceLineFacts, check_invoice};
	let lines = rows
		.iter()
		.map(|l| InvoiceLineFacts {
			description: &l.description,
			tax_kind: &l.tax_kind,
			tax_rate_basis_points: l.tax_rate_basis_points,
		})
		.collect::<Vec<_>>();
	json!(check_invoice(
		&InvoiceFacts {
			country_code: &e.country_code,
			currency_code: &i.currency_code,
			issue_date: i.issue_date.date_naive(),
			supply_date: i.supply_date.map(|d| d.date_naive()),
			supplier_name: i.supplier_name.as_deref(),
			supplier_address: i.supplier_address.as_deref(),
			supplier_tax_number: i.supplier_tax_number.as_deref(),
			customer_name: i.customer_name.as_deref(),
			customer_address: i.customer_address.as_deref(),
			tax_registered: i.tax_registered,
			total_minor: i.total_minor,
			tax_minor: i.tax_minor,
			tax_currency_known: i.tax_in_tax_currency_minor.is_some(),
			total_in_tax_currency_minor: gbp
		},
		&lines
	))
}
pub(super) fn summary(rows: &[InvoiceLine]) -> Vec<Value> {
	let mut groups = Vec::<(&str, i32, i128, i128)>::new();
	for l in rows {
		let rate = if l.tax_kind == "standard" {
			l.tax_rate_basis_points
		} else {
			0
		};
		let n = groups
			.iter()
			.position(|g| g.0 == l.tax_kind && g.1 == rate)
			.unwrap_or_else(|| {
				groups.push((&l.tax_kind, rate, 0, 0));
				groups.len() - 1
			});
		groups[n].2 += i128::from(l.net_minor);
		groups[n].3 += i128::from(l.tax_minor);
	}
	groups.into_iter().map(|(kind,rate,net,tax)|json!({"taxKind":kind,"rateBasisPoints":rate,"netMinor":net,"taxMinor":tax})).collect()
}
async fn view(
	state: &BackendState,
	tx: &Tx,
	e: &Entity,
	i: &Invoice,
	p: Option<&InvoiceProfile>,
) -> Outcome<Value> {
	let rows = lines(tx, i).await?;
	let payments = InvoicePayment::query()
		.filter(|r| r.invoice_id.eq(i.id))
		.order_by(|r| r.paid_on.asc())
		.order_by(|r| r.id.asc())
		.all(tx)
		.await?;
	let deliveries = InvoiceDelivery::query()
		.filter(|r| r.invoice_id.eq(i.id))
		.order_by(|r| r.created_at.asc())
		.all(tx)
		.await?;
	let mut facts = i.clone();
	if i.status == "draft" {
		if let Some(p) = p {
			supplier(&mut facts, p)
		}
		if let Some(key) = i.contact_id {
			customer(&mut facts, contact(tx, e, key).await?)
		}
	}
	let gbp = i
		.tax_currency_rate
		.as_deref()
		.and_then(|s| sterling(i, i.total_minor, s));
	let mut result = check(&facts, &rows, e, gbp);
	let mut data = invoice_json(i, &rows, &payments, &deliveries);
	for k in ["lines", "payments", "deliveries"] {
		result[k] = data.as_object_mut().unwrap().remove(k).unwrap();
	}
	let (status, due) = display(i, today(e)?);
	result["state"] = json!(status);
	result["amountDueMinor"] = json!(due);
	result["taxSummary"] = json!(summary(&rows));
	result["pdfUrl"] = json!(delivery::pdf_url(state, i));
	result["invoice"] = data;
	Ok(result)
}

fn sterling(i: &Invoice, n: i64, rate: &str) -> Option<i64> {
	openbudget_money::convert_minor_units(
		n,
		rate,
		openbudget_money::currency_decimals_for_code(&i.currency_code),
		openbudget_money::currency_decimals_for_code("GBP"),
	)
}
async fn issue(tx: &Tx, e: &Entity, i: &mut Invoice, p: &mut InvoiceProfile) -> Outcome<()> {
	if i.status != "draft" {
		return Err(Error::validation("This invoice is already issued."));
	}
	lock(tx, "invoice_profile", p.id.uuid()).await?;
	let mut rows = lines(tx, i).await?;
	calculate(i, &mut rows, p)?;
	supplier(i, p);
	if let Some(key) = i.contact_id {
		customer(i, contact(tx, e, key).await?)
	}
	let mut gbp = None;
	if e.country_code == "GB" && i.tax_registered && i.currency_code != "GBP" {
		if let Ok((rate, day)) = market(
			tx,
			&i.currency_code,
			"GBP",
			i.supply_date.unwrap_or(i.issue_date),
		)
		.await
		{
			gbp = sterling(i, i.total_minor, &rate);
			i.tax_in_tax_currency_minor = sterling(i, i.tax_minor, &rate);
			i.tax_currency_rate = Some(rate);
			i.tax_currency_rate_date = Some(day);
		}
	}
	let requirements = check(i, &rows, e, gbp);
	let missing = requirements["missing"].as_array().unwrap();
	if !missing.is_empty() {
		let names = missing
			.iter()
			.map(|k| match k.as_str().unwrap_or_default() {
				"supplierName" => "your business name",
				"supplierAddress" => "your business address",
				"supplierTaxNumber" => "your VAT number",
				"customerName" => "a customer",
				"customerAddress" => "the customer’s address",
				"lines" => "at least one line",
				"lineDescription" => "a description on every line",
				"positiveTotal" => "a total above zero",
				_ => "an exchange rate to show the VAT in sterling",
			})
			.collect::<Vec<_>>();
		return Err(Error::validation(format!(
			"This invoice still needs: {}.",
			names.join(", ")
		)));
	}
	let counter = p.next_number.max(floor(tx, p).await?);
	i.number = Some(format_invoice_number(
		&p.number_prefix,
		p.number_width,
		counter,
	));
	p.next_number = counter
		.checked_add(1)
		.ok_or_else(|| Error::validation("Number series exhausted."))?;
	p.save(tx).await?;
	i.status = "issued".into();
	i.public_token = Some(Uuid::new_v4().simple().to_string());
	i.issued_at = Some(stamp());
	for l in &mut rows {
		l.save(tx).await?;
	}
	delivery::freeze(tx, i, p, &rows, &requirements).await?;
	let number = i.number.clone().unwrap_or_default();
	i.save(tx).await.map_err(taken(format!(
		"Invoice number {number} is already used in this budget. Try again."
	)))?;
	Ok(())
}
// PARITY-SEAM: use register::fx::market once exposed for transaction callers.
use chrono::Days;
use num_bigint::BigUint;
use openbudget_db::FxRate;
use openbudget_money::convert_minor_units;
fn decimal(raw: &str) -> Outcome<String> {
	let raw = raw.trim();
	if convert_minor_units(0, raw, 0, 0).is_none() || !raw.bytes().any(|b| matches!(b, b'1'..=b'9'))
	{
		return Err(Error::validation(
			"FX rate must be a positive exact decimal",
		));
	}
	let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
	let w = whole.trim_start_matches('0');
	let mut text = if w.is_empty() { "0" } else { w }.to_owned();
	if !fraction.is_empty() {
		text.push('.');
		text.push_str(fraction)
	}
	Ok(text)
}
fn simplified(s: &str) -> &str {
	if s.contains('.') {
		s.trim_end_matches('0').trim_end_matches('.')
	} else {
		s
	}
}
fn power(n: u32) -> BigUint {
	BigUint::from(10u8).pow(n)
}
fn ratio(n: BigUint, d: BigUint) -> String {
	let mut order = n.to_string().len() as i32 - d.to_string().len() as i32;
	if &n * power((-order).max(0) as u32) < &d * power(order.max(0) as u32) {
		order -= 1
	}
	let scale = 11 - order;
	let n = n * power(scale.max(0) as u32);
	let d = d * power((-scale).max(0) as u32);
	let rounded = (n * 2u8 + &d) / (d * 2u8);
	if scale <= 0 {
		return (rounded * power((-scale) as u32)).to_string();
	}
	let mut digits = format!("{:0width$}", rounded, width = scale as usize + 1);
	digits.insert(digits.len() - scale as usize, '.');
	simplified(&digits).to_owned()
}
fn parts(raw: &str) -> Option<(BigUint, BigUint)> {
	let s = decimal(raw).ok()?;
	Some((
		s.replace('.', "").parse().ok()?,
		power(s.split_once('.').map_or(0, |(_, f)| f.len()) as u32),
	))
}
async fn market(tx: &Tx, from: &str, to: &str, date: Day) -> Outcome<(String, Day)> {
	let start = date
		.checked_sub_days(Days::new(7))
		.ok_or_else(|| Error::validation("Invalid rate date"))?;
	let rows = FxRate::query()
		.filter(|r| {
			r.currency_code
				.in_list(vec![from.to_owned(), to.to_owned()])
				& r.rate_date.lte(date)
				& r.rate_date.gt(start)
		})
		.order_by(|r| r.rate_date.desc())
		.all(tx)
		.await?;
	// Each currency can have a different latest usable day. Carry the
	// older day through to the posting so its stated age is conservative.
	let best = |code: &str| {
		rows.iter()
			.filter(|r| r.currency_code == code)
			.find_map(|r| parts(&r.rate).map(|fraction| (fraction, r.rate_date)))
	};
	if let (Some(((a, b), from_date)), Some(((c, d), to_date))) = (best(from), best(to)) {
		return Ok((ratio(c * b, a * d), from_date.min(to_date)));
	}
	Err(Error::fx_unavailable(format!(
		"Exchange rate not available for {from} to {to} on {}",
		date.date_naive()
	)))
}

pub(crate) async fn dispatch(
	state: &BackendState,
	user: User,
	m: &str,
	args: &Value,
) -> Outcome<Value> {
	let v = args.get("input").unwrap_or(args);
	let mut key = optional::<Invoice>(v, "invoiceId")?;
	if m == "removePayment" {
		let pid = id(v, "paymentId")?;
		key = Some(
			InvoicePayment::query()
				.filter(|r| r.id.eq(pid))
				.first(&state.db)
				.await?
				.ok_or_else(|| Error::not_found("Payment not found."))?
				.invoice_id,
		);
	}
	let eid = if m == "archiveContact" {
		let cid = id(v, "contactId")?;
		Contact::query()
			.filter(|r| r.id.eq(cid))
			.first(&state.db)
			.await?
			.ok_or_else(|| Error::not_found("Contact not found."))?
			.entity_id
	} else if matches!(
		m,
		"profile"
			| "saveProfile"
			| "clearLogo"
			| "setLogo"
			| "contacts"
			| "saveContact"
			| "list" | "expectedIncome"
			| "saveDraft"
	) {
		id(args, "entityId")?
	} else {
		let k = key.ok_or_else(|| Error::not_found("Invoice not found."))?;
		Invoice::query()
			.filter(|r| r.id.eq(k))
			.first(&state.db)
			.await?
			.ok_or_else(|| Error::not_found("Invoice not found."))?
			.entity_id
	};
	let read = matches!(
		m,
		"profile" | "contacts" | "list" | "expectedIncome" | "get"
	);
	let role = if read && m != "get" {
		RoleLevel::Viewer
	} else {
		RoleLevel::Books
	};
	let (entity, _) = state.require_entity(user, eid, role).await?;
	if let Some(cid) = optional(v, "contactId")? {
		contact_in(&state.db, eid, cid).await?;
	}
	if let Some(tid) = optional(v, "transactionId")? {
		transaction_in(&state.db, eid, tid).await?;
	}
	let (tx, e) = if read {
		(state.db.begin_serializable().await?, entity)
	} else {
		write(state, user, eid, role, Operation::Invoice).await?
	};

	let value = match m {
		"contacts" | "archiveContact" | "saveContact" => customers(&tx, &e, m, v).await?,
		"list" | "expectedIncome" => list(&tx, &e, m, v).await?,
		_ => {
			let existing = if let Some(k) = key {
				if !read {
					lock(&tx, "invoice", k.uuid()).await?;
				}
				Some(
					Invoice::query()
						.filter(|i| i.id.eq(k) & i.entity_id.eq(e.id))
						.first(&tx)
						.await?
						.ok_or_else(|| Error::not_found("Invoice not found."))?,
				)
			} else {
				None
			};
			let current = InvoiceProfile::query()
				.filter(|r| r.entity_id.eq(e.id))
				.first(&tx)
				.await?;
			let saved = current.is_some();
			let mut p = current.unwrap_or_else(|| default_profile(&e));
			if matches!(m, "profile" | "saveProfile" | "clearLogo" | "setLogo") {
				if !read && saved {
					lock(&tx, "invoice_profile", p.id.uuid()).await?;
				}
				profile(state, &tx, m, v, p, saved).await?
			} else {
				let mut i = if m == "saveDraft" {
					draft(&tx, &e, v, &p, existing).await?
				} else {
					existing.ok_or_else(|| Error::not_found("Invoice not found."))?
				};
				match m {
					"get" | "saveDraft" => {}
					"deleteDraft" => {
						if i.status != "draft" {
							return Err(Error::validation(
								"Only a draft can be deleted. Void an issued invoice.",
							));
						}
						i.destroy(&tx).await?;
						tx.commit().await?;
						return Ok(Value::Null);
					}
					"issue" | "send" | "markSent" => {
						if i.status == "voided" {
							return Err(Error::validation("A void invoice cannot be sent."));
						}
						if m == "send" {
							limited(v, &["message"])?;
							if state.mail.as_ref().and_then(|s| s.auth_sender()).is_none() {
								return Err(Error::validation(
									"Invoice email is not set up yet. Download the PDF to send it yourself, then mark it as sent.",
								));
							}
						}
						if m == "issue" || i.status == "draft" {
							if !saved {
								return Err(Error::validation(
									"Add your business details before issuing your first invoice.",
								));
							}
							issue(&tx, &e, &mut i, &mut p).await?;
						}
						if m == "send" {
							let to = email(v, "toEmail")?
								.or(i.customer_email.clone())
								.ok_or_else(|| {
									Error::validation(
										"Add the customer’s email address to send the invoice.",
									)
								})?;
							email(&json!({"to":to}), "to")?;
							i.customer_email = Some(to);
							let data =
								delivery::message(state, &i, &p, today(&e)?, text(v, "message"))?;
							i.save(&tx).await?;
							tx.commit().await?;
							delivery::deliver(state, &i, data).await?;
							let tx = state.db.begin_serializable().await?;
							let fresh = Invoice::query()
								.filter(|r| r.entity_id.eq(e.id) & r.id.eq(i.id))
								.one(&tx)
								.await?;
							let result = view(state, &tx, &e, &fresh, Some(&p)).await?;
							tx.commit().await?;
							return Ok(result);
						} else if m == "markSent" {
							NewInvoiceDelivery {
								invoice_id: i.id,
								kind: "markedSent".into(),
								to_email: None,
								subject: None,
								succeeded: true,
								failure: None,
								pdf_sha256: i.pdf_sha256.clone(),
							}
							.insert(&tx)
							.await?;
						}
						if m == "markSent" {
							i.first_sent_at.get_or_insert_with(stamp);
							i.save(&tx).await?;
						}
					}
					"setReminders" => {
						i.reminders_enabled = v["enabled"].as_bool().ok_or_else(|| {
							Error::validation("Specify whether to enable reminders.")
						})?;
						i.save(&tx).await?;
					}
					"recordPayment" | "removePayment" => {
						if i.status != "issued" {
							return Err(Error::validation("Only an issued invoice can be paid."));
						}
						if m == "recordPayment" {
							let n = number(v, "amountMinor")?;
							let d = date(v, "paidOn")?;
							limited(v, &["note"])?;
							if n <= 0
								|| i.paid_minor
									.checked_add(n)
									.is_none_or(|x| x > i.total_minor)
							{
								return Err(Error::validation(
									"Payment must be positive and no greater than the amount owed.",
								));
							}
							let transaction_id = optional(v, "transactionId")?;
							if let Some(tid) = transaction_id {
								let t = Transaction::query()
									.filter(|r| r.id.eq(tid) & r.entity_id.eq(e.id))
									.first(&tx)
									.await?
									.ok_or_else(|| Error::not_found("Transaction not found."))?;
								let a = Account::query()
									.filter(|r| r.id.eq(t.account_id) & r.entity_id.eq(e.id))
									.first(&tx)
									.await?
									.ok_or_else(|| Error::not_found("Account not found."))?;
								if t.amount_minor <= 0 || a.currency_code != i.currency_code {
									return Err(Error::validation(
										"Link to money coming in in the invoice currency.",
									));
								}
							}
							NewInvoicePayment {
								invoice_id: i.id,
								amount_minor: n,
								paid_on: d,
								transaction_id,
								note: text(v, "note"),
							}
							.insert(&tx)
							.await?;
							i.paid_minor += n;
						} else {
							let pid = id(v, "paymentId")?;
							let payment = InvoicePayment::query()
								.filter(|r| r.id.eq(pid) & r.invoice_id.eq(i.id))
								.first(&tx)
								.await?
								.ok_or_else(|| Error::not_found("Payment not found."))?;
							i.paid_minor = i
								.paid_minor
								.checked_sub(payment.amount_minor)
								.filter(|n| *n >= 0)
								.ok_or_else(|| Error::validation("Invalid payment balance."))?;
							payment.destroy(&tx).await?;
						}
						i.save(&tx).await?;
					}
					"voidInvoice" => {
						if i.status != "issued" || i.paid_minor != 0 {
							return Err(Error::validation(
								"Only an issued invoice without payments can be voided.",
							));
						}
						i.status = "voided".into();
						i.voided_at = Some(stamp());
						i.void_reason = text(v, "reason");
						i.reminders_enabled = false;
						let rows = lines(&tx, &i).await?;
						let requirements = check(
							&i,
							&rows,
							&e,
							i.tax_currency_rate
								.as_deref()
								.and_then(|r| sterling(&i, i.total_minor, r)),
						);
						delivery::freeze(&tx, &mut i, &p, &rows, &requirements).await?;
						i.save(&tx).await?;
					}
					_ => return Err(Error::not_found("Unknown invoice method.")),
				}
				view(state, &tx, &e, &i, saved.then_some(&p)).await?
			}
		}
	};
	tx.commit().await?;

	Ok(value)
}

/// The reminder step due for `i` on `day`, if any. `crate::background::invoice_reminders`
/// advances the count only after a successful send or a skipped step.
pub(crate) fn reminder(
	i: &Invoice,
	archived: bool,
	day: NaiveDate,
) -> Option<openbudget_core::invoicing::ReminderStep> {
	if archived
		|| i.status != "issued"
		|| !i.reminders_enabled
		|| i.customer_email.is_none()
		|| i.first_sent_at.is_none()
		|| i.paid_minor >= i.total_minor
	{
		return None;
	}
	openbudget_core::invoicing::due_invoice_reminder(
		i.issue_date.date_naive(),
		i.due_date.date_naive(),
		day,
		i.reminders_sent as usize,
	)
}
pub(crate) mod import;
