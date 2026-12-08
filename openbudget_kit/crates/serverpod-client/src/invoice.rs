//! Sales invoices: the business's invoice details, customers, drafts,
//! issuing, emailing, payments and voiding.
//!
//! Amounts are integer minor units of the invoice's currency, quantities are
//! thousandths and rates are basis points, as the server stores them. Dates
//! are civil dates that Serverpod carries at UTC midnight.

use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;

/// How a line is taxed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InvoiceLineTaxKind {
	#[default]
	Standard,
	ZeroRated,
	Exempt,
	ReverseCharge,
	NoTax,
}

/// Whether VAT is rounded on each line or once per rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InvoiceTaxRounding {
	#[default]
	PerLine,
	PerInvoice,
}

/// What is stored: an invoice is a draft until it is issued.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InvoiceStatus {
	#[default]
	Draft,
	Issued,
	Voided,
}

/// What the owner sees, worked out from status, sends, payments and dates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InvoiceState {
	#[default]
	Draft,
	AwaitingPayment,
	Sent,
	PartiallyPaid,
	Paid,
	Overdue,
	Voided,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InvoiceDeliveryKind {
	#[default]
	Invoice,
	Reminder,
	MarkedSent,
}

/// The business details printed on every invoice.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvoiceProfile {
	pub id: Option<String>,
	pub trading_name: String,
	pub legal_name: Option<String>,
	pub address: Option<String>,
	pub email: Option<String>,
	pub phone: Option<String>,
	pub website: Option<String>,
	pub tax_registered: bool,
	pub tax_number: Option<String>,
	pub company_number: Option<String>,
	pub payment_details: Option<String>,
	pub footer: Option<String>,
	pub accent_color: String,
	pub logo_mime_type: Option<String>,
	pub payment_terms_days: i64,
	pub default_tax_rate_basis_points: i64,
	pub tax_rounding: InvoiceTaxRounding,
	pub number_prefix: String,
	pub number_width: i64,
	pub next_number: i64,
	pub reminders_enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvoiceProfileView {
	pub profile: InvoiceProfile,
	/// False until the owner saves details for the first time.
	pub saved: bool,
	pub next_number_preview: String,
	/// The next number cannot go below this: numbers already used.
	pub lowest_next_number: i64,
	pub logo_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceProfileInput {
	pub trading_name: String,
	pub legal_name: Option<String>,
	pub address: Option<String>,
	pub email: Option<String>,
	pub phone: Option<String>,
	pub website: Option<String>,
	pub tax_registered: bool,
	pub tax_number: Option<String>,
	pub company_number: Option<String>,
	pub payment_details: Option<String>,
	pub footer: Option<String>,
	pub accent_color: String,
	pub payment_terms_days: i64,
	pub default_tax_rate_basis_points: i64,
	pub tax_rounding: InvoiceTaxRounding,
	pub number_prefix: String,
	pub number_width: i64,
	pub next_number: i64,
	pub reminders_enabled: bool,
}

impl InvoiceProfileInput {
	/// The saved details, ready to edit.
	pub fn from_profile(profile: &InvoiceProfile) -> Self {
		Self {
			trading_name: profile.trading_name.clone(),
			legal_name: profile.legal_name.clone(),
			address: profile.address.clone(),
			email: profile.email.clone(),
			phone: profile.phone.clone(),
			website: profile.website.clone(),
			tax_registered: profile.tax_registered,
			tax_number: profile.tax_number.clone(),
			company_number: profile.company_number.clone(),
			payment_details: profile.payment_details.clone(),
			footer: profile.footer.clone(),
			accent_color: profile.accent_color.clone(),
			payment_terms_days: profile.payment_terms_days,
			default_tax_rate_basis_points: profile.default_tax_rate_basis_points,
			tax_rounding: profile.tax_rounding,
			number_prefix: profile.number_prefix.clone(),
			number_width: profile.number_width,
			next_number: profile.next_number,
			reminders_enabled: profile.reminders_enabled,
		}
	}
}

/// A customer.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Contact {
	pub id: Option<String>,
	pub name: String,
	pub email: Option<String>,
	pub phone: Option<String>,
	pub tax_number: Option<String>,
	pub address_lines: Option<String>,
	pub city: Option<String>,
	pub region: Option<String>,
	pub postal_code: Option<String>,
	pub country_code: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactInput {
	/// Set to update an existing customer.
	pub contact_id: Option<String>,
	pub name: String,
	pub email: Option<String>,
	pub phone: Option<String>,
	pub tax_number: Option<String>,
	pub address_lines: Option<String>,
	pub city: Option<String>,
	pub region: Option<String>,
	pub postal_code: Option<String>,
	pub country_code: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvoiceListItem {
	pub id: String,
	pub number: Option<String>,
	pub customer_name: Option<String>,
	pub currency_code: String,
	pub total_minor: i64,
	pub amount_due_minor: i64,
	pub issue_date: String,
	pub due_date: String,
	pub state: InvoiceState,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvoiceCurrencyTotal {
	pub currency_code: String,
	pub outstanding_minor: i64,
	pub overdue_minor: i64,
	pub draft_minor: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvoiceList {
	pub items: Vec<InvoiceListItem>,
	pub totals: Vec<InvoiceCurrencyTotal>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Invoice {
	pub id: Option<String>,
	pub contact_id: Option<String>,
	pub status: InvoiceStatus,
	pub number: Option<String>,
	pub reference: Option<String>,
	pub currency_code: String,
	pub issue_date: String,
	pub supply_date: Option<String>,
	pub due_date: String,
	pub tax_inclusive: bool,
	pub tax_registered: bool,
	pub subtotal_minor: i64,
	pub tax_minor: i64,
	pub total_minor: i64,
	pub paid_minor: i64,
	pub customer_name: Option<String>,
	pub customer_email: Option<String>,
	pub customer_address: Option<String>,
	pub notes: Option<String>,
	pub reminders_enabled: bool,
	pub reminders_sent: i64,
	pub first_sent_at: Option<String>,
	pub voided_at: Option<String>,
	pub void_reason: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvoiceLine {
	pub id: Option<String>,
	pub position: i64,
	pub description: String,
	pub quantity_thousandths: i64,
	pub unit_price_minor: i64,
	pub discount_basis_points: i64,
	pub tax_kind: InvoiceLineTaxKind,
	pub tax_rate_basis_points: i64,
	pub net_minor: i64,
	pub tax_minor: i64,
	pub gross_minor: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvoicePayment {
	pub id: Option<String>,
	pub amount_minor: i64,
	pub paid_on: String,
	pub transaction_id: Option<String>,
	pub note: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvoiceDelivery {
	pub id: Option<String>,
	pub kind: InvoiceDeliveryKind,
	pub to_email: Option<String>,
	pub succeeded: bool,
	pub created_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvoiceTaxSummary {
	pub tax_kind: InvoiceLineTaxKind,
	pub rate_basis_points: i64,
	pub net_minor: i64,
	pub tax_minor: i64,
}

/// One invoice with what it still needs before it can be issued.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InvoiceDetail {
	pub invoice: Invoice,
	pub lines: Vec<InvoiceLine>,
	pub payments: Vec<InvoicePayment>,
	pub deliveries: Vec<InvoiceDelivery>,
	pub tax_summary: Vec<InvoiceTaxSummary>,
	pub state: InvoiceState,
	pub amount_due_minor: i64,
	/// `full`, `simplified` or `plain`: which kind of invoice the rules allow.
	pub form: String,
	/// What must be filled in before the invoice can be issued.
	pub missing: Vec<String>,
	pub warnings: Vec<String>,
	pub notes: Vec<String>,
	/// The customer's link to the PDF, once issued.
	pub pdf_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceLineInput {
	pub description: String,
	pub quantity_thousandths: i64,
	pub unit_price_minor: i64,
	pub discount_basis_points: i64,
	pub tax_kind: InvoiceLineTaxKind,
	pub tax_rate_basis_points: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceDraftInput {
	/// Set to replace an existing draft.
	pub invoice_id: Option<String>,
	pub contact_id: Option<String>,
	pub currency_code: Option<String>,
	/// `YYYY-MM-DD`; sent as UTC midnight.
	#[serde(serialize_with = "civil_date")]
	pub issue_date: Option<String>,
	#[serde(serialize_with = "civil_date")]
	pub supply_date: Option<String>,
	#[serde(serialize_with = "civil_date")]
	pub due_date: Option<String>,
	pub reference: Option<String>,
	pub notes: Option<String>,
	pub tax_inclusive: bool,
	pub reminders_enabled: Option<bool>,
	pub lines: Vec<InvoiceLineInput>,
}

/// Money an issued invoice is still expected to bring in.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExpectedInvoiceIncome {
	pub invoice_id: String,
	pub number: Option<String>,
	pub customer_name: Option<String>,
	pub currency_code: String,
	pub amount_minor: i64,
	pub expected_on: String,
	pub late: bool,
}

fn midnight(date: &str) -> String {
	let day = date.get(..10).unwrap_or(date);
	format!("{day}T00:00:00.000Z")
}

fn civil_date<S: serde::Serializer>(
	date: &Option<String>,
	serializer: S,
) -> Result<S::Ok, S::Error> {
	match date {
		Some(date) => serializer.serialize_str(&midnight(date)),
		None => serializer.serialize_none(),
	}
}

/// Serverpod's JSON form of `ByteData`.
fn byte_data(bytes: &[u8]) -> String {
	const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
	let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
	for chunk in bytes.chunks(3) {
		let bits = chunk.iter().enumerate().fold(0u32, |bits, (index, byte)| {
			bits | u32::from(*byte) << (16 - 8 * index)
		});
		for index in 0..4 {
			if index <= chunk.len() {
				encoded.push(ALPHABET[(bits >> (18 - 6 * index) & 63) as usize] as char);
			} else {
				encoded.push('=');
			}
		}
	}
	format!("decode('{encoded}', 'base64')")
}

impl Client {
	pub async fn invoice_profile(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<InvoiceProfileView, Error> {
		self.call(
			"invoice",
			"profile",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	pub async fn save_invoice_profile(
		&self,
		token: &str,
		entity_id: &str,
		input: &InvoiceProfileInput,
	) -> Result<InvoiceProfileView, Error> {
		self.call(
			"invoice",
			"saveProfile",
			&json!({"entityId": entity_id, "input": input}),
			Some(token),
		)
		.await
	}

	/// A PNG or JPEG of at most 1 MB.
	pub async fn set_invoice_logo(
		&self,
		token: &str,
		entity_id: &str,
		bytes: &[u8],
	) -> Result<InvoiceProfileView, Error> {
		self.call(
			"invoice",
			"setLogo",
			&json!({"entityId": entity_id, "bytes": byte_data(bytes)}),
			Some(token),
		)
		.await
	}

	pub async fn clear_invoice_logo(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<InvoiceProfileView, Error> {
		self.call(
			"invoice",
			"clearLogo",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	pub async fn invoice_contacts(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<Contact>, Error> {
		self.call(
			"invoice",
			"contacts",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	pub async fn save_invoice_contact(
		&self,
		token: &str,
		entity_id: &str,
		input: &ContactInput,
	) -> Result<Contact, Error> {
		self.call(
			"invoice",
			"saveContact",
			&json!({"entityId": entity_id, "input": input}),
			Some(token),
		)
		.await
	}

	pub async fn list_invoices(&self, token: &str, entity_id: &str) -> Result<InvoiceList, Error> {
		self.call(
			"invoice",
			"list",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	pub async fn invoice(&self, token: &str, invoice_id: &str) -> Result<InvoiceDetail, Error> {
		self.call(
			"invoice",
			"get",
			&json!({"invoiceId": invoice_id}),
			Some(token),
		)
		.await
	}

	pub async fn save_invoice_draft(
		&self,
		token: &str,
		entity_id: &str,
		input: &InvoiceDraftInput,
	) -> Result<InvoiceDetail, Error> {
		self.call(
			"invoice",
			"saveDraft",
			&json!({"entityId": entity_id, "input": input}),
			Some(token),
		)
		.await
	}

	pub async fn delete_invoice_draft(&self, token: &str, invoice_id: &str) -> Result<(), Error> {
		self.call(
			"invoice",
			"deleteDraft",
			&json!({"invoiceId": invoice_id}),
			Some(token),
		)
		.await
	}

	/// Numbers the draft, fixes it and stores its PDF.
	pub async fn issue_invoice(
		&self,
		token: &str,
		invoice_id: &str,
	) -> Result<InvoiceDetail, Error> {
		self.call(
			"invoice",
			"issue",
			&json!({"invoiceId": invoice_id}),
			Some(token),
		)
		.await
	}

	/// Emails the invoice, issuing a draft first.
	pub async fn send_invoice(
		&self,
		token: &str,
		invoice_id: &str,
		to_email: Option<&str>,
		message: Option<&str>,
	) -> Result<InvoiceDetail, Error> {
		self.call(
			"invoice",
			"send",
			&json!({"invoiceId": invoice_id, "toEmail": to_email, "message": message}),
			Some(token),
		)
		.await
	}

	pub async fn mark_invoice_sent(
		&self,
		token: &str,
		invoice_id: &str,
	) -> Result<InvoiceDetail, Error> {
		self.call(
			"invoice",
			"markSent",
			&json!({"invoiceId": invoice_id}),
			Some(token),
		)
		.await
	}

	pub async fn set_invoice_reminders(
		&self,
		token: &str,
		invoice_id: &str,
		enabled: bool,
	) -> Result<InvoiceDetail, Error> {
		self.call(
			"invoice",
			"setReminders",
			&json!({"invoiceId": invoice_id, "enabled": enabled}),
			Some(token),
		)
		.await
	}

	/// `paid_on` is `YYYY-MM-DD`.
	pub async fn record_invoice_payment(
		&self,
		token: &str,
		invoice_id: &str,
		amount_minor: i64,
		paid_on: &str,
		note: Option<&str>,
	) -> Result<InvoiceDetail, Error> {
		self.call(
			"invoice",
			"recordPayment",
			&json!({
				"invoiceId": invoice_id,
				"amountMinor": amount_minor,
				"paidOn": midnight(paid_on),
				"note": note,
			}),
			Some(token),
		)
		.await
	}

	pub async fn remove_invoice_payment(
		&self,
		token: &str,
		payment_id: &str,
	) -> Result<InvoiceDetail, Error> {
		self.call(
			"invoice",
			"removePayment",
			&json!({"paymentId": payment_id}),
			Some(token),
		)
		.await
	}

	pub async fn void_invoice(
		&self,
		token: &str,
		invoice_id: &str,
		reason: Option<&str>,
	) -> Result<InvoiceDetail, Error> {
		self.call(
			"invoice",
			"voidInvoice",
			&json!({"invoiceId": invoice_id, "reason": reason}),
			Some(token),
		)
		.await
	}

	pub async fn expected_invoice_income(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<ExpectedInvoiceIncome>, Error> {
		self.call(
			"invoice",
			"expectedIncome",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn bytes_use_serverpods_base64_form() {
		assert_eq!(byte_data(b""), "decode('', 'base64')");
		assert_eq!(byte_data(b"f"), "decode('Zg==', 'base64')");
		assert_eq!(byte_data(b"fo"), "decode('Zm8=', 'base64')");
		assert_eq!(byte_data(b"foobar"), "decode('Zm9vYmFy', 'base64')");
		assert_eq!(byte_data(&[0xff, 0xfe, 0x00]), "decode('//4A', 'base64')");
	}

	#[test]
	fn drafts_send_dates_at_utc_midnight_and_enums_by_name() {
		let input = InvoiceDraftInput {
			issue_date: Some("2026-12-06".into()),
			lines: vec![InvoiceLineInput {
				description: "Design".into(),
				quantity_thousandths: 1_500,
				unit_price_minor: 80_000,
				tax_kind: InvoiceLineTaxKind::ZeroRated,
				..Default::default()
			}],
			..Default::default()
		};
		let value = serde_json::to_value(&input).unwrap();

		assert_eq!(value["issueDate"], "2026-12-06T00:00:00.000Z");
		assert_eq!(value["dueDate"], serde_json::Value::Null);
		assert_eq!(value["lines"][0]["taxKind"], "zeroRated");
		assert_eq!(value["lines"][0]["quantityThousandths"], 1_500);
	}

	#[test]
	fn reads_an_invoice_without_server_only_fields() {
		let detail: InvoiceDetail = serde_json::from_value(json!({
			"invoice": {
				"id": "019a",
				"entityId": "e1",
				"status": "issued",
				"number": "INV-0001",
				"currencyCode": "GBP",
				"issueDate": "2026-12-06T00:00:00.000Z",
				"dueDate": "2027-01-05T00:00:00.000Z",
				"totalMinor": 144000,
				"remindersEnabled": true
			},
			"lines": [],
			"payments": [],
			"deliveries": [],
			"taxSummary": [{"taxKind": "standard", "rateBasisPoints": 2000, "netMinor": 120000, "taxMinor": 24000}],
			"state": "awaitingPayment",
			"amountDueMinor": 144000,
			"form": "full",
			"missing": [],
			"warnings": [],
			"notes": [],
			"pdfUrl": "https://api.example/invoices/t.pdf"
		}))
		.unwrap();

		assert_eq!(detail.invoice.status, InvoiceStatus::Issued);
		assert_eq!(detail.state, InvoiceState::AwaitingPayment);
		assert_eq!(detail.tax_summary[0].tax_minor, 24_000);
	}
}
