//! Draft Xero CSV reader. Headers are based on constructed examples pending
//! regional Demo Company fixtures. No account codes or tax rates are inferred.
use std::collections::BTreeMap;

use serde_json::Value;
use serde_json::json;

use super::bundle::*;
use super::files::Table;
use super::files::amount;
use super::files::date;

fn scaled(s: &str) -> Option<(i128, u32)> {
	let (w, f) = s.split_once('.').unwrap_or((s, ""));
	if w.trim_start_matches('-').is_empty()
		|| !f.bytes().all(|b| b.is_ascii_digit())
		|| f.len() > 12
	{
		return None;
	}
	Some((format!("{w}{f}").parse().ok()?, f.len() as u32))
}
fn extended(q: &str, u: &str, discount: &str, d: u8) -> Option<i64> {
	let (q, a) = scaled(q)?;
	let (u, b) = scaled(u)?;
	let (off, c) = scaled(discount)?;
	let scale = 10i128.checked_pow(a + b + c + 2)?;
	let n = q
		.checked_mul(u)?
		.checked_mul((100 * 10i128.pow(c)).checked_sub(off)?)?
		.checked_mul(10i128.pow(d.into()))?;
	i64::try_from(n.checked_abs()?.checked_add(scale / 2)? / scale * n.signum())
		.ok()
		.filter(|x| x.unsigned_abs() <= 9007199254740991)
}
fn yes(s: &str) -> bool {
	matches!(fold(s).as_str(), "yes" | "y" | "true" | "1")
}
fn contact(name: &str) -> Value {
	json!({"name":name,"sourceId":format!("contact:{}",fold(name)),"isCustomer":false,"isSupplier":false})
}
const CONTACT: &str = "contactname|contact name|contact|name";
const NUMBER: &str = "invoicenumber|invoice number|number";
const DATE: &str = "invoicedate|invoice date|date";

pub(super) fn read(tables: Vec<Table>, currency: &str, day: bool) -> Result<Bundle, String> {
	let mut b = Bundle {
		scope: "xero".into(),
		currency: currency.into(),
		title: tables[0].name.clone(),
		..Default::default()
	};
	let mut contacts = BTreeMap::new();
	for t in tables {
		if t.has("code|account code|accountcode") && !t.has(NUMBER) {
			let trial = t.has("debit") && t.has("credit");
			if !trial && !(t.has("name|account name") && t.has("type|account type")) {
				return Err(t.bad());
			}
			for (_, r) in &t.rows {
				let c = |k: &str| t.cell(r, k);
				let code = c("code|account code|accountcode");
				if code.is_empty() {
					return Err("Missing Xero account code".into());
				}
				if trial {
					let minor = |s: &str| {
						if s.is_empty() {
							Ok(0)
						} else {
							amount(s, decimals(currency)?, false)
						}
					};
					if !c("currency").is_empty() && c("currency") != currency {
						return Err("Trial balance currency mismatch".into());
					}
					if c("debit").is_empty() && c("credit").is_empty() {
						return Err("Missing trial balance amount".into());
					}
					let debit = minor(c("debit"))?;
					let credit = minor(c("credit"))?;
					if debit < 0 || credit < 0 || debit > 0 && credit > 0 {
						return Err("Invalid trial balance line".into());
					}
					b.balances.push(
						json!({"code":code,"debitMinor":debit,"creditMinor":credit,"date":c("as of|date")}),
					);
				} else {
					b.chart.push(
						json!({"code":code,"name":c("name|account name"),"type":c("type|account type")}),
					)
				}
			}
			continue;
		}
		if !t.has(CONTACT) {
			return Err(t.bad());
		}
		if !t.has(NUMBER) {
			if !t.has("emailaddress|email address|poaddressline1|accountnumber|taxnumber") {
				return Err(t.bad());
			}
			for (_, r) in &t.rows {
				let c = |k: &str| t.cell(r, k);
				let name = c(CONTACT);
				if name.is_empty() {
					continue;
				}
				let mut v = contact(name);
				for (k, key) in [
					("email", "emailaddress|email address|email"),
					(
						"phone",
						"phonenumber|phone number|phone|mobilenumber|mobile number",
					),
					("taxNumber", "taxnumber|tax number|vat number"),
					("accountNumber", "accountnumber|account number"),
					("firstName", "firstname|first name"),
					("lastName", "lastname|last name"),
				] {
					v[k] = json!(opt(c(key)))
				}
				let lines = |p: &str| {
					(1..=4)
						.filter_map(|i| opt(c(&format!("{p}addressline{i}"))))
						.collect::<Vec<_>>()
				};
				let prefix = if lines("po").is_empty() { "sa" } else { "po" };
				v["addressLines"] = json!(lines(prefix));
				for k in ["city", "region", "postalCode", "country"] {
					v[k] = json!(opt(c(&format!("{prefix}{k}").to_ascii_lowercase())))
				}
				v["isCustomer"] = json!(yes(c("iscustomer")));
				v["isSupplier"] = json!(yes(c("issupplier")));
				contacts.entry(fold(name)).or_insert(v);
			}
			continue;
		}
		if !t.has(DATE) || !t.has("lineamount|line amount|unitamount|unit amount|unit price") {
			return Err(t.bad());
		}
		let order = t.order(DATE, day);
		let mut groups = BTreeMap::new();
		for (line, r) in &t.rows {
			let number = t.cell(r, NUMBER);
			if number.is_empty() {
				return Err(format!("Row {line}: missing invoice number"));
			}
			groups
				.entry((t.cell(r, "type"), number))
				.or_insert_with(Vec::new)
				.push(r);
		}
		for ((ty, number), rows) in groups {
			let h = |k: &str| t.cell(rows[0], k);
			let name = h(CONTACT);
			if name.is_empty() {
				return Err("Missing invoice contact".into());
			}
			let bill = t.name.to_lowercase().contains("bill")
				|| t.name.to_lowercase().contains("purchase");
			let kind = match fold(ty).replace(' ', "").as_str() {
				"accrec" | "salesinvoice" | "invoice" => "sales",
				"accreccredit" | "salescreditnote" | "creditnote" => "salesCredit",
				"accpay" | "bill" | "purchaseinvoice" => "bill",
				"accpaycredit" | "billcreditnote" | "purchasecreditnote" => "billCredit",
				"" if bill => "bill",
				"" => "sales",
				_ => return Err("Unknown Xero document type".into()),
			};
			let code = opt(h("currency|currencycode"))
				.unwrap_or_else(|| currency.into())
				.to_ascii_uppercase();
			let d = decimals(&code)?;
			let money = |s: &str| opt(s).map(|x| amount(&x, d, false)).transpose();
			let issue = date(h(DATE), order)?;
			let due = opt(h("duedate|due date"))
				.map(|s| date(&s, order))
				.transpose()?
				.unwrap_or(issue);
			let mut lines = vec![];
			let (mut sum, mut tax) = (0i64, 0i64);
			for r in &rows {
				let c = |k: &str| t.cell(r, k);
				if c(CONTACT) != name
					|| c(DATE) != h(DATE)
					|| c("currency|currencycode") != h("currency|currencycode")
				{
					return Err("Inconsistent invoice lines".into());
				}
				let qty = opt(c("quantity")).unwrap_or_else(|| "1".into());
				let unit = opt(c("unitamount|unit amount|unit price"));
				let discount = opt(c("discount|discount %")).unwrap_or_else(|| "0".into());
				if scaled(&qty).is_none() || unit.as_deref().is_some_and(|s| scaled(s).is_none()) {
					return Err("Invalid quantity or unit price".into());
				}
				let n = match money(c("lineamount|line amount"))? {
					Some(n) => n,
					None => {
						extended(
							&qty,
							unit.as_deref().ok_or("Missing line amount")?,
							&discount,
							d,
						)
						.ok_or("Invalid invoice amount")?
					}
				};
				let n = if kind.ends_with("Credit") { n.abs() } else { n };
				let vat = money(c("taxamount|tax amount"))?.unwrap_or(0).abs();
				sum = sum.checked_add(n).ok_or("Invoice total overflow")?;
				tax = tax.checked_add(vat).ok_or("Tax overflow")?;
				lines.push(json!({"description":c("description"),"quantity":qty,"unitAmount":unit,"lineAmountMinor":n,"taxAmountMinor":vat,"accountCode":c("accountcode|account code"),"taxName":c("taxtype|tax type|tax rate"),"itemCode":c("inventoryitemcode|item code")}));
			}
			let total = money(h("total|invoicetotal"))?.map(i64::abs);
			if total.is_none() {
				b.note(
					"invoiceTaxAssumed",
					"Line amounts without an invoice total were read as before tax.",
				)
			}
			let inclusive = total == Some(sum) && tax > 0;
			let subtotal = if inclusive {
				sum.checked_sub(tax).ok_or("Invoice overflow")?
			} else {
				sum
			};
			let gross = subtotal.checked_add(tax).ok_or("Invoice overflow")?;
			if total.is_some_and(|x| x != gross)
				|| money(h("taxtotal|tax total"))?.is_some_and(|x| x.abs() != tax)
			{
				return Err("Invoice lines disagree with the stated totals".into());
			}
			let paid = money(h("invoiceamountpaid|amountpaid|paid"))?.map(i64::abs);
			let owed = money(h("invoiceamountdue|amountdue|due"))?.map(i64::abs);
			if kind == "sales"
				&& (paid.is_some_and(|x| x > gross)
					|| owed.is_some_and(|x| x > gross)
					|| paid.zip(owed).is_some_and(|(p, o)| {
						p + o != gross
							&& !matches!(fold(h("status")).as_str(), "void" | "voided" | "deleted")
					})) {
				return Err("Invoice payments disagree with the stated total".into());
			}
			let paid = paid.or_else(|| owed.map(|o| gross - o)).unwrap_or(0);
			let status = match fold(h("status")).replace(' ', "").as_str() {
				"draft" => "draft",
				"submitted" | "awaitingapproval" => "awaitingApproval",
				"paid" => "paid",
				"voided" | "void" | "deleted" => "voided",
				_ if owed == Some(0) && paid > 0 => "paid",
				_ => "awaitingPayment",
			};
			if status == "paid" && (owed.is_some_and(|o| o != 0) || (paid != 0 && paid != gross)) {
				return Err("A paid invoice still has an outstanding balance".into());
			}
			b.invoices.push(json!({
				"sourceId":format!("{kind}:{number}"), "kind":kind, "number":number,
				"reference":opt(h("reference")), "contactName":name,
				"contactSourceId":format!("contact:{}",fold(name)),
				"issueDate":issue, "dueDate":due, "status":status, "currencyCode":code,
				"lines":lines, "taxInclusive":inclusive, "subtotalMinor":subtotal,
				"taxMinor":tax, "totalMinor":gross, "paidMinor":paid, "dueMinor":owed
			}));
		}
	}
	for i in &b.invoices {
		let name = i["contactName"].as_str().unwrap_or("");
		let c = contacts.entry(fold(name)).or_insert_with(|| contact(name));
		c[if matches!(i["kind"].as_str(), Some("sales" | "salesCredit")) {
			"isCustomer"
		} else {
			"isSupplier"
		}] = json!(true);
	}
	b.contacts = contacts.into_values().collect();
	b.invoices.sort_by_key(|v| v["issueDate"].to_string());
	if b.balances
		.iter()
		.map(|r| {
			r["debitMinor"].as_i64().unwrap_or(0) as i128
				- r["creditMinor"].as_i64().unwrap_or(0) as i128
		})
		.sum::<i128>()
		!= 0
	{
		return Err("The trial balance does not balance".into());
	}
	b.finish()
}
