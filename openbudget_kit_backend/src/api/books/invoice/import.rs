//! Preserve amounts printed by the source, even when our own rounding would differ.
use super::*;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::parse_minor_units;

fn add(a: i64, b: i64) -> Outcome<i64> {
	a.checked_add(b)
		.ok_or_else(|| Error::validation("Imported invoice amount is too large."))
}
fn line(k: Id<Invoice>, position: usize, code: &str, v: &Value) -> Outcome<InvoiceLine> {
	let net = number(v, "lineAmountMinor")?;
	let tax = number(v, "taxAmountMinor")?;
	let rate = bounded(v, "taxRateBasisPoints", 0, 0, 10000)? as i32;
	let quantity = s_opt(v, "quantity").and_then(|s| parse_minor_units(s, 3));
	let unit = s_opt(v, "unitAmount").and_then(|s| {
		let n = parse_minor_units(s.trim_start_matches('-'), currency_decimals_for_code(code))?;
		Some(if s.starts_with('-') { -n } else { n })
	});
	let (quantity_thousandths, unit_price_minor) = quantity.zip(unit).unwrap_or((1000, net));
	Ok(NewInvoiceLine {
		invoice_id: k,
		position: position as i32,
		description: text(v, "description").unwrap_or_else(|| "Item".into()),
		quantity_thousandths,
		unit_price_minor,
		discount_basis_points: 0,
		tax_kind: if tax != 0 || rate > 0 {
			"standard"
		} else {
			"noTax"
		}
		.into(),
		tax_rate_basis_points: rate,
		net_minor: net,
		tax_minor: tax,
		gross_minor: add(net, tax)?,
	}
	.into_row())
}

/// The invoice tests run the same operation without an enclosing data import.
#[cfg(test)]
pub(crate) async fn batch(
	state: &BackendState,
	user: User,
	eid: Id<Entity>,
	contacts: &[Value],
	invoices: &[Value],
) -> Outcome<(Tx, Value)> {
	let (tx, e) = write(state, user, eid, RoleLevel::Books, Operation::Import).await?;
	let result = insert(&tx, &e, contacts, invoices).await?;
	Ok((tx, result))
}
pub(crate) async fn insert(tx: &Tx, e: &Entity, contacts: &[Value], invoices: &[Value]) -> Outcome<Value> {
	let (mut created, mut updated, mut added, mut skipped) = (0, 0, 0, 0);
	for v in contacts {
		let Some(name) = text(v, "name") else {
			continue;
		};
		let source = Some(super::name(v, "sourceId")?);
		let existing = Contact::query()
			.filter(|r| r.entity_id.eq(e.id) & r.source_id.eq(source.clone()))
			.first(tx)
			.await?;
		let address = v["addressLines"]
			.as_array()
			.into_iter()
			.flatten()
			.filter_map(Value::as_str)
			.map(str::trim)
			.filter(|s| !s.is_empty())
			.collect::<Vec<_>>()
			.join("\n");
		let mut c = NewContact {
			entity_id: e.id,
			name,
			email: text(v, "email"),
			phone: text(v, "phone"),
			tax_number: text(v, "taxNumber"),
			address_lines: (!address.is_empty()).then_some(address),
			city: text(v, "city"),
			region: text(v, "region"),
			postal_code: text(v, "postalCode"),
			country_code: text(v, "countryCode").map(|x| x.to_ascii_uppercase()),
			is_customer: true,
			is_supplier: false,
			source_id: source,
			archived_at: None,
		}
		.into_row();
		if let Some(old) = existing {
			c.id = old.id;
			c.created_at = old.created_at;
			c.save(tx).await?;
			updated += 1;
		} else {
			insert_many_fast(tx, vec![c]).await.map_err(taken(
				"A customer in this file is already imported. Import the file again.",
			))?;
			created += 1;
		}
	}
	let mut numbers = vec![];
	for v in invoices {
		let issue_date = date(v, "issueDate")?;
		let due_date = date(v, "dueDate")?;
		let code = currency(s_opt(v, "currencyCode").unwrap_or_default())?;
		let source = Some(name(v, "sourceId")?);
		if Invoice::query()
			.filter(|r| r.entity_id.eq(e.id) & r.source_id.eq(source.clone()))
			.first(tx)
			.await?
			.is_some()
		{
			skipped += 1;
			continue;
		}
		let serial = text(v, "number");
		if let Some(n) = &serial {
			if Invoice::query()
				.filter(|r| r.entity_id.eq(e.id) & r.number.eq(serial.clone()))
				.first(tx)
				.await?
				.is_some()
			{
				return Err(Error::validation(format!(
					"Invoice number {n} is already used in this budget. Rename it in the export, or remove the copy here."
				)));
			}
			numbers.push(n.clone());
		}
		let c = if let Some(key) = text(v, "contactSourceId") {
			Contact::query()
				.filter(|r| r.entity_id.eq(e.id) & r.source_id.eq(Some(key.clone())))
				.first(tx)
				.await?
		} else {
			None
		};
		let status = match s_opt(v, "status") {
			Some("draft" | "awaitingApproval") => "draft",
			Some("voided") => "voided",
			Some("paid" | "awaitingPayment") => "issued",
			_ => return Err(Error::validation("Invalid imported invoice status.")),
		};
		let total = number(v, "totalMinor")?;
		if total < 0 {
			return Err(Error::validation("Invalid imported invoice total."));
		}
		let paid = if v["status"] == "paid" {
			total
		} else {
			number(v, "paidMinor")?.clamp(0, total)
		};
		let issued = (status != "draft").then(stamp);
		let mut i = NewInvoice {
			entity_id: e.id,
			contact_id: c.as_ref().map(|c| c.id),
			status: status.into(),
			number: if issued.is_some() { serial } else { None },
			reference: text(v, "reference"),
			currency_code: code.clone(),
			issue_date,
			due_date,
			supply_date: None,
			tax_inclusive: v["taxInclusive"] == true,
			tax_rounding: "perLine".into(),
			tax_registered: false,
			subtotal_minor: 0,
			tax_minor: 0,
			total_minor: total,
			paid_minor: paid,
			tax_in_tax_currency_minor: None,
			tax_currency_rate: None,
			tax_currency_rate_date: None,
			customer_name: c
				.as_ref()
				.map(|c| c.name.clone())
				.or_else(|| text(v, "contactName")),
			customer_email: c.as_ref().and_then(|c| c.email.clone()),
			customer_address: c.as_ref().and_then(|c| c.address_lines.clone()),
			customer_tax_number: c.and_then(|c| c.tax_number),
			notes: None,
			supplier_name: None,
			supplier_address: None,
			supplier_tax_number: None,
			reminders_enabled: false,
			reminders_sent: 0,
			last_reminder_at: None,
			public_token: None,
			pdf_path: None,
			pdf_sha256: None,
			source: "imported".into(),
			source_id: source,
			issued_at: issued,
			first_sent_at: issued,
			voided_at: (status == "voided").then(stamp),
			void_reason: None,
		}
		.into_row();
		let mut rows = vec![];
		for (position, l) in v["lines"]
			.as_array()
			.ok_or_else(|| Error::validation("Missing imported invoice lines."))?
			.iter()
			.enumerate()
		{
			let r = line(i.id, position, &code, l)?;
			i.subtotal_minor = add(i.subtotal_minor, r.net_minor)?;
			i.tax_minor = add(i.tax_minor, r.tax_minor)?;
			rows.push(r);
		}
		i.tax_registered = i.tax_minor != 0;
		let k = i.id;
		insert_many_fast(tx, vec![i]).await.map_err(taken(
			"An invoice in this file is already imported, or its number is already used in this budget. Import the file again.",
		))?;
		insert_many_fast(tx, rows).await?;
		if status == "issued" && paid > 0 {
			NewInvoicePayment {
				invoice_id: k,
				amount_minor: paid,
				paid_on: issue_date,
				transaction_id: None,
				note: Some("Paid before import".into()),
			}
			.insert(tx)
			.await?;
		}
		added += 1;
	}
	let existing = InvoiceProfile::query()
		.filter(|r| r.entity_id.eq(e.id))
		.first(tx)
		.await?;
	let saved = existing.is_some();
	let mut p = existing.unwrap_or_else(|| default_profile(e));
	if saved {
		lock(tx, "invoice_profile", p.id.uuid()).await?;
	}
	p.next_number = p.next_number.max(floor(tx, &p).await?).max(number_floor(
		&p.number_prefix,
		numbers.iter().map(String::as_str),
	));
	let next = p.next_number;
	if saved {
		p.save(tx).await?;
	} else {
		insert_many_fast(tx, vec![p]).await?;
	}
	Ok(
		json!({"contactsCreated":created,"contactsUpdated":updated,"invoicesCreated":added,"invoicesSkipped":skipped,"nextNumber":next}),
	)
}
