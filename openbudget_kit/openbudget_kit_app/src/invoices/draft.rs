//! The forms behind the invoice screens: what the owner types, checked and
//! turned into the server's inputs, and a running total worked out the way
//! the server rounds, so the figures do not jump when a draft is saved.

use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_units;
use openbudget_money::parse_minor_units;
use openbudget_serverpod_client::invoice::Contact;
use openbudget_serverpod_client::invoice::ContactInput;
use openbudget_serverpod_client::invoice::InvoiceDetail;
use openbudget_serverpod_client::invoice::InvoiceDraftInput;
use openbudget_serverpod_client::invoice::InvoiceLineInput;
use openbudget_serverpod_client::invoice::InvoiceLineTaxKind;
use openbudget_serverpod_client::invoice::InvoiceProfile;
use openbudget_serverpod_client::invoice::InvoiceProfileInput;
use openbudget_serverpod_client::invoice::InvoiceTaxRounding;

/// The VAT treatments a line can have, in the order they are offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Vat {
	Standard,
	Reduced,
	Zero,
	Exempt,
	None,
}

impl Vat {
	pub(crate) const ALL: [Vat; 5] = [
		Vat::Standard,
		Vat::Reduced,
		Vat::Zero,
		Vat::Exempt,
		Vat::None,
	];

	pub(crate) fn label(self) -> &'static str {
		match self {
			Vat::Standard => "20%",
			Vat::Reduced => "5%",
			Vat::Zero => "0%",
			Vat::Exempt => "Exempt",
			Vat::None => "No VAT",
		}
	}

	pub(crate) fn kind(self) -> InvoiceLineTaxKind {
		match self {
			Vat::Standard | Vat::Reduced => InvoiceLineTaxKind::Standard,
			Vat::Zero => InvoiceLineTaxKind::ZeroRated,
			Vat::Exempt => InvoiceLineTaxKind::Exempt,
			Vat::None => InvoiceLineTaxKind::NoTax,
		}
	}

	pub(crate) fn rate(self) -> i64 {
		match self {
			Vat::Standard => 2_000,
			Vat::Reduced => 500,
			_ => 0,
		}
	}

	pub(crate) fn of(kind: InvoiceLineTaxKind, rate: i64) -> Self {
		match kind {
			InvoiceLineTaxKind::Standard if rate == 500 => Vat::Reduced,
			InvoiceLineTaxKind::Standard => Vat::Standard,
			InvoiceLineTaxKind::ZeroRated => Vat::Zero,
			InvoiceLineTaxKind::Exempt => Vat::Exempt,
			InvoiceLineTaxKind::ReverseCharge | InvoiceLineTaxKind::NoTax => Vat::None,
		}
	}

	/// The treatment new lines start with.
	pub(crate) fn default_for(profile: &InvoiceProfile) -> Self {
		if !profile.tax_registered {
			return Vat::None;
		}
		match profile.default_tax_rate_basis_points {
			500 => Vat::Reduced,
			0 => Vat::Zero,
			_ => Vat::Standard,
		}
	}
}

/// Payment terms offered for "Due".
pub(crate) const TERMS: [i64; 5] = [0, 7, 14, 30, 60];

pub(crate) fn terms_label(days: i64) -> String {
	match days {
		0 => En.invoices_on_receipt().to_owned(),
		days => En.invoices_terms_days(&days.to_string()),
	}
}

/// One line as typed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LineForm {
	pub(crate) description: String,
	pub(crate) quantity: String,
	pub(crate) price: String,
	pub(crate) vat: Vat,
}

impl LineForm {
	pub(crate) fn blank(vat: Vat) -> Self {
		Self {
			description: String::new(),
			quantity: "1".to_owned(),
			price: String::new(),
			vat,
		}
	}

	fn is_blank(&self) -> bool {
		self.description.trim().is_empty() && self.price.trim().is_empty()
	}
}

/// Who the invoice is for: a saved customer, or one typed in now.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CustomerForm {
	pub(crate) contact_id: Option<String>,
	pub(crate) name: String,
	pub(crate) email: String,
	pub(crate) address: String,
}

impl CustomerForm {
	pub(crate) fn from_contact(contact: &Contact) -> Self {
		Self {
			contact_id: contact.id.clone(),
			name: contact.name.clone(),
			email: contact.email.clone().unwrap_or_default(),
			address: contact.address_lines.clone().unwrap_or_default(),
		}
	}

	/// The customer to save first, when one was typed in.
	pub(crate) fn input(&self) -> Option<ContactInput> {
		let name = self.name.trim();
		if self.contact_id.is_some() || name.is_empty() {
			return None;
		}
		Some(ContactInput {
			name: name.to_owned(),
			email: some(&self.email),
			address_lines: some(&self.address),
			..ContactInput::default()
		})
	}
}

/// A draft invoice as typed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DraftForm {
	pub(crate) invoice_id: Option<String>,
	pub(crate) customer: CustomerForm,
	pub(crate) currency_code: String,
	pub(crate) issue_date: chrono::NaiveDate,
	pub(crate) terms_days: i64,
	pub(crate) reference: String,
	pub(crate) notes: String,
	pub(crate) tax_inclusive: bool,
	pub(crate) lines: Vec<LineForm>,
	/// Lines left blank are ignored; a line with a bad figure is named here.
	pub(crate) problem: Option<String>,
}

impl DraftForm {
	pub(crate) fn new(
		profile: &InvoiceProfile,
		currency_code: &str,
		today: chrono::NaiveDate,
	) -> Self {
		Self {
			invoice_id: None,
			customer: CustomerForm::default(),
			currency_code: currency_code.to_owned(),
			issue_date: today,
			terms_days: profile.payment_terms_days,
			reference: String::new(),
			notes: String::new(),
			tax_inclusive: false,
			lines: vec![LineForm::blank(Vat::default_for(profile))],
			problem: None,
		}
	}

	/// A saved draft, ready to edit again.
	pub(crate) fn from_detail(detail: &InvoiceDetail) -> Self {
		let invoice = &detail.invoice;
		let decimals = currency_decimals_for_code(&invoice.currency_code);
		let issue_date = civil(&invoice.issue_date).unwrap_or_default();
		let due = civil(&invoice.due_date).unwrap_or(issue_date);
		Self {
			invoice_id: invoice.id.clone(),
			customer: CustomerForm {
				contact_id: invoice.contact_id.clone(),
				name: invoice.customer_name.clone().unwrap_or_default(),
				email: invoice.customer_email.clone().unwrap_or_default(),
				address: invoice.customer_address.clone().unwrap_or_default(),
			},
			currency_code: invoice.currency_code.clone(),
			issue_date,
			terms_days: (due - issue_date).num_days().max(0),
			reference: invoice.reference.clone().unwrap_or_default(),
			notes: invoice.notes.clone().unwrap_or_default(),
			tax_inclusive: invoice.tax_inclusive,
			lines: detail
				.lines
				.iter()
				.map(|line| LineForm {
					description: line.description.clone(),
					quantity: quantity_text(line.quantity_thousandths),
					price: format_minor_units(line.unit_price_minor, decimals),
					vat: Vat::of(line.tax_kind, line.tax_rate_basis_points),
				})
				.collect(),
			problem: None,
		}
	}

	pub(crate) fn decimals(&self) -> u8 {
		currency_decimals_for_code(&self.currency_code)
	}

	pub(crate) fn due_date(&self) -> chrono::NaiveDate {
		self.issue_date + chrono::Days::new(self.terms_days.max(0) as u64)
	}

	/// The lines the server would get, or the first that cannot be read.
	pub(crate) fn line_inputs(&self) -> Result<Vec<InvoiceLineInput>, String> {
		let decimals = self.decimals();
		let mut inputs = Vec::new();
		for (index, line) in self.lines.iter().enumerate() {
			if line.is_blank() {
				continue;
			}
			let number = index + 1;
			if line.description.trim().is_empty() {
				return Err(En.invoices_line_needs_description(&number.to_string()));
			}
			let Some(quantity) = parse_quantity(&line.quantity) else {
				return Err(En.invoices_line_bad_quantity(&number.to_string()));
			};
			let Some(price) = parse_minor_units(&line.price, decimals) else {
				return Err(En.invoices_line_bad_price(&number.to_string()));
			};
			inputs.push(InvoiceLineInput {
				description: line.description.trim().to_owned(),
				quantity_thousandths: quantity,
				unit_price_minor: price,
				discount_basis_points: 0,
				tax_kind: line.vat.kind(),
				tax_rate_basis_points: line.vat.rate(),
			});
		}
		Ok(inputs)
	}

	/// The draft for the server, with `contact_id` once the customer exists.
	pub(crate) fn input(&self, contact_id: Option<String>) -> Result<InvoiceDraftInput, String> {
		Ok(InvoiceDraftInput {
			invoice_id: self.invoice_id.clone(),
			contact_id: contact_id.or_else(|| self.customer.contact_id.clone()),
			currency_code: Some(self.currency_code.trim().to_uppercase()),
			issue_date: Some(self.issue_date.to_string()),
			supply_date: None,
			due_date: Some(self.due_date().to_string()),
			reference: some(&self.reference),
			notes: some(&self.notes),
			tax_inclusive: self.tax_inclusive,
			reminders_enabled: None,
			lines: self.line_inputs()?,
		})
	}

	/// Subtotal, VAT and total as the server will work them out.
	pub(crate) fn totals(&self, rounding: InvoiceTaxRounding) -> Option<Totals> {
		let lines = self.line_inputs().ok()?;
		Some(totals(&lines, self.tax_inclusive, rounding))
	}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Totals {
	pub(crate) subtotal: i64,
	pub(crate) tax: i64,
	pub(crate) total: i64,
}

fn round_half_up(numerator: i128, denominator: i128) -> i128 {
	let magnitude = (numerator.abs() * 2 + denominator) / (denominator * 2);
	if numerator < 0 { -magnitude } else { magnitude }
}

fn effective_rate(line: &InvoiceLineInput) -> i64 {
	match line.tax_kind {
		InvoiceLineTaxKind::Standard => line.tax_rate_basis_points,
		_ => 0,
	}
}

fn line_amount(line: &InvoiceLineInput) -> i128 {
	round_half_up(
		i128::from(line.quantity_thousandths)
			* i128::from(line.unit_price_minor)
			* i128::from(10_000 - line.discount_basis_points),
		1_000 * 10_000,
	)
}

fn tax_on(amount: i128, rate: i64, inclusive: bool) -> i128 {
	if rate == 0 || amount == 0 {
		return 0;
	}
	let rate = i128::from(rate);
	if inclusive {
		round_half_up(amount * rate, 10_000 + rate)
	} else {
		round_half_up(amount * rate, 10_000)
	}
}

/// The same sums as `computeInvoiceTotals` in `openbudget_core`.
pub(crate) fn totals(
	lines: &[InvoiceLineInput],
	inclusive: bool,
	rounding: InvoiceTaxRounding,
) -> Totals {
	let amounts: Vec<i128> = lines.iter().map(line_amount).collect();
	let mut taxes: Vec<i128> = lines
		.iter()
		.zip(&amounts)
		.map(|(line, amount)| tax_on(*amount, effective_rate(line), inclusive))
		.collect();
	if rounding == InvoiceTaxRounding::PerInvoice {
		let mut groups: Vec<((InvoiceLineTaxKind, i64), Vec<usize>)> = Vec::new();
		for (index, line) in lines.iter().enumerate() {
			let key = (line.tax_kind, effective_rate(line));
			match groups.iter_mut().find(|(group, _)| *group == key) {
				Some((_, indexes)) => indexes.push(index),
				None => groups.push((key, vec![index])),
			}
		}
		for ((_, rate), indexes) in groups {
			let sum: i128 = indexes.iter().map(|index| amounts[*index]).sum();
			let residue = tax_on(sum, rate, inclusive)
				- indexes.iter().map(|index| taxes[*index]).sum::<i128>();
			if residue != 0 {
				let largest = indexes.iter().copied().fold(indexes[0], |largest, index| {
					if amounts[index].abs() > amounts[largest].abs() {
						index
					} else {
						largest
					}
				});
				taxes[largest] += residue;
			}
		}
	}
	let tax: i128 = taxes.iter().sum();
	let amount: i128 = amounts.iter().sum();
	let subtotal = if inclusive { amount - tax } else { amount };
	let clamp = |value: i128| i64::try_from(value).unwrap_or(i64::MAX);
	Totals {
		subtotal: clamp(subtotal),
		tax: clamp(tax),
		total: clamp(subtotal + tax),
	}
}

/// Reads `1`, `2.5` or `0.125` as thousandths.
pub(crate) fn parse_quantity(text: &str) -> Option<i64> {
	let value = parse_minor_units(text.trim(), 3)?;
	(value > 0 && value <= 1_000_000_000).then_some(value)
}

pub(crate) fn quantity_text(thousandths: i64) -> String {
	let text = format_minor_units(thousandths, 3);
	let text = text.trim_end_matches('0').trim_end_matches('.');
	if text.is_empty() {
		"0".to_owned()
	} else {
		text.to_owned()
	}
}

/// The civil date in a Serverpod timestamp.
pub(crate) fn civil(timestamp: &str) -> Option<chrono::NaiveDate> {
	chrono::NaiveDate::parse_from_str(timestamp.get(..10)?, "%Y-%m-%d").ok()
}

fn some(text: &str) -> Option<String> {
	let text = text.trim();
	(!text.is_empty()).then(|| text.to_owned())
}

/// The business details form.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DetailsForm {
	pub(crate) trading_name: String,
	pub(crate) legal_name: String,
	pub(crate) address: String,
	pub(crate) email: String,
	pub(crate) phone: String,
	pub(crate) website: String,
	pub(crate) company_number: String,
	pub(crate) tax_registered: bool,
	pub(crate) tax_number: String,
	pub(crate) default_vat: Vat,
	pub(crate) terms_days: i64,
	pub(crate) payment_details: String,
	pub(crate) footer: String,
	pub(crate) accent: String,
	pub(crate) prefix: String,
	pub(crate) next_number: String,
	pub(crate) reminders: bool,
	pub(crate) problem: Option<String>,
}

impl DetailsForm {
	pub(crate) fn from_profile(profile: &InvoiceProfile, business_name: &str) -> Self {
		let text = |value: &Option<String>| value.clone().unwrap_or_default();
		Self {
			trading_name: if profile.trading_name.trim().is_empty() {
				business_name.to_owned()
			} else {
				profile.trading_name.clone()
			},
			legal_name: text(&profile.legal_name),
			address: text(&profile.address),
			email: text(&profile.email),
			phone: text(&profile.phone),
			website: text(&profile.website),
			company_number: text(&profile.company_number),
			tax_registered: profile.tax_registered,
			tax_number: text(&profile.tax_number),
			default_vat: match profile.default_tax_rate_basis_points {
				500 => Vat::Reduced,
				0 if profile.tax_registered => Vat::Zero,
				_ => Vat::Standard,
			},
			terms_days: profile.payment_terms_days,
			payment_details: text(&profile.payment_details),
			footer: text(&profile.footer),
			accent: profile.accent_color.clone(),
			prefix: profile.number_prefix.clone(),
			next_number: profile.next_number.to_string(),
			reminders: profile.reminders_enabled,
			problem: None,
		}
	}

	/// The input for the server, or what to fix first.
	pub(crate) fn input(
		&self,
		saved: &InvoiceProfile,
		lowest_next: i64,
	) -> Result<InvoiceProfileInput, String> {
		let trading_name = self.trading_name.trim();
		if trading_name.is_empty() {
			return Err(En.invoices_needs_trading_name().to_owned());
		}
		if self.tax_registered && self.tax_number.trim().is_empty() {
			return Err(En.invoices_needs_vat_number().to_owned());
		}
		let Some(accent) = accent(&self.accent) else {
			return Err(En.invoices_bad_colour().to_owned());
		};
		let next_number = self
			.next_number
			.trim()
			.parse::<i64>()
			.ok()
			.filter(|number| *number >= lowest_next.max(1));
		let Some(next_number) = next_number else {
			return Err(En.invoices_next_too_low(&lowest_next.max(1).to_string()));
		};
		let prefix = self.prefix.trim();
		if prefix.chars().count() > 20 || prefix.chars().any(|it| it.is_control()) {
			return Err(En.invoices_bad_prefix().to_owned());
		}
		Ok(InvoiceProfileInput {
			trading_name: trading_name.to_owned(),
			legal_name: some(&self.legal_name),
			address: some(&self.address),
			email: some(&self.email),
			phone: some(&self.phone),
			website: some(&self.website),
			tax_registered: self.tax_registered,
			tax_number: some(&self.tax_number),
			company_number: some(&self.company_number),
			payment_details: some(&self.payment_details),
			footer: some(&self.footer),
			accent_color: accent,
			payment_terms_days: self.terms_days,
			default_tax_rate_basis_points: if self.tax_registered {
				self.default_vat.rate()
			} else {
				0
			},
			tax_rounding: saved.tax_rounding,
			number_prefix: prefix.to_owned(),
			number_width: saved.number_width.max(1),
			next_number,
			reminders_enabled: self.reminders,
		})
	}
}

/// `#RRGGBB`, upper-cased, or `None`.
pub(crate) fn accent(text: &str) -> Option<String> {
	let text = text.trim();
	let hex = text.strip_prefix('#').unwrap_or(text);
	(hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
		.then(|| format!("#{}", hex.to_uppercase()))
}

/// The red, green and blue of an accent.
pub(crate) fn accent_rgb(text: &str) -> Option<(u8, u8, u8)> {
	let hex = accent(text)?;
	let channel = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
	Some((channel(1)?, channel(3)?, channel(5)?))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn line(quantity: i64, price: i64, vat: Vat) -> InvoiceLineInput {
		InvoiceLineInput {
			description: "Work".into(),
			quantity_thousandths: quantity,
			unit_price_minor: price,
			discount_basis_points: 0,
			tax_kind: vat.kind(),
			tax_rate_basis_points: vat.rate(),
		}
	}

	#[test]
	fn totals_round_like_the_server() {
		// 1.5 days at £800 and a 5% line: VAT per line, half up.
		let lines = [
			line(1_500, 80_000, Vat::Standard),
			line(1_000, 333, Vat::Reduced),
		];
		assert_eq!(
			totals(&lines, false, InvoiceTaxRounding::PerLine),
			Totals {
				subtotal: 120_333,
				tax: 24_017,
				total: 144_350
			}
		);
		// Three lines of 0.05 at 20%: 1p each per line, 3p rounded once.
		let small = [
			line(1_000, 5, Vat::Standard),
			line(1_000, 5, Vat::Standard),
			line(1_000, 7, Vat::Standard),
		];
		assert_eq!(totals(&small, false, InvoiceTaxRounding::PerLine).tax, 3);
		assert_eq!(totals(&small, false, InvoiceTaxRounding::PerInvoice).tax, 3);
		// £120 including 20% VAT is £100 plus £20.
		let inclusive = [line(1_000, 12_000, Vat::Standard)];
		assert_eq!(
			totals(&inclusive, true, InvoiceTaxRounding::PerLine),
			Totals {
				subtotal: 10_000,
				tax: 2_000,
				total: 12_000
			}
		);
		// Exempt and zero-rated lines carry no VAT.
		let none = [
			line(1_000, 10_000, Vat::Exempt),
			line(1_000, 10_000, Vat::Zero),
		];
		assert_eq!(totals(&none, false, InvoiceTaxRounding::PerLine).tax, 0);
	}

	#[test]
	fn reads_quantities_prices_and_names_the_bad_line() {
		let profile = InvoiceProfile {
			tax_registered: true,
			default_tax_rate_basis_points: 2_000,
			payment_terms_days: 30,
			..InvoiceProfile::default()
		};
		let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
		let mut form = DraftForm::new(&profile, "GBP", today);
		form.lines[0].description = "Design".into();
		form.lines[0].quantity = "1.5".into();
		form.lines[0].price = "800".into();
		form.lines.push(LineForm::blank(Vat::Standard));
		let input = form.input(Some("c1".into())).unwrap();

		assert_eq!(input.lines.len(), 1, "blank lines are left out");
		assert_eq!(input.lines[0].quantity_thousandths, 1_500);
		assert_eq!(input.lines[0].unit_price_minor, 80_000);
		assert_eq!(input.due_date.as_deref(), Some("2027-01-05"));
		assert_eq!(input.contact_id.as_deref(), Some("c1"));

		form.lines[1].description = "Hosting".into();
		form.lines[1].price = "12.345".into();
		assert_eq!(
			form.line_inputs().unwrap_err(),
			"Item 2: enter a price such as 120.00."
		);
	}

	#[test]
	fn quantities_read_back_without_trailing_zeros() {
		assert_eq!(quantity_text(1_000), "1");
		assert_eq!(quantity_text(1_500), "1.5");
		assert_eq!(quantity_text(125), "0.125");
		assert_eq!(parse_quantity("0"), None);
		assert_eq!(parse_quantity("2.25"), Some(2_250));
	}

	const TEAL: &str = crate::theme::INVOICE_ACCENTS[0].1;
	const GRAPE: &str = crate::theme::INVOICE_ACCENTS[2].1;

	#[test]
	fn business_details_are_checked_before_saving() {
		let saved = InvoiceProfile {
			number_width: 4,
			next_number: 7,
			accent_color: TEAL.to_owned(),
			..InvoiceProfile::default()
		};
		let mut form = DetailsForm::from_profile(&saved, "Acme Studio");
		assert_eq!(form.trading_name, "Acme Studio");

		form.tax_registered = true;
		assert!(form.input(&saved, 7).unwrap_err().contains("VAT number"));
		form.tax_number = "GB123456789".into();
		form.next_number = "3".into();
		assert!(form.input(&saved, 7).unwrap_err().contains("7 or more"));
		form.next_number = "12".into();
		form.accent = "7c3aed".into();
		let input = form.input(&saved, 7).unwrap();
		assert_eq!(input.accent_color, GRAPE);
		assert_eq!(input.next_number, 12);
		assert_eq!(input.default_tax_rate_basis_points, 2_000);
		assert_eq!(accent_rgb(GRAPE), Some((124, 58, 237)));
		assert_eq!(accent("#12345"), None);
	}

	#[test]
	fn a_typed_customer_is_saved_first_and_a_chosen_one_is_not() {
		let typed = CustomerForm {
			name: " Customer Co ".into(),
			email: "accounts@customer.example".into(),
			..CustomerForm::default()
		};
		assert_eq!(typed.input().unwrap().name, "Customer Co");
		let chosen = CustomerForm::from_contact(&Contact {
			id: Some("c1".into()),
			name: "Customer Co".into(),
			..Contact::default()
		});
		assert!(chosen.input().is_none());
	}
}
