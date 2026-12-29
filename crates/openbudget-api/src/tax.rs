//! Tax profile, coding, report, deadline, summary and export calls.
//!
//! Tax endpoint data is retained as JSON where its shape varies by
//! jurisdiction, so jurisdiction-specific fields and integer minor units
//! survive unchanged.

use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::Client;
use super::Error;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
	pub entity_id: String,
	pub profile_json: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
	pub jurisdiction: String,
	pub start_year: i32,
	pub year_label: String,
	pub year_start: String,
	pub year_end: String,
	pub currency_code: String,
	pub total_liability_minor: i64,
	pub already_paid_minor: i64,
	pub balance_due_minor: i64,
	pub maturity: String,
	pub lines: Vec<ReportLine>,
	pub liabilities: Vec<Liability>,
	pub caveats: Vec<Caveat>,
	pub uncategorized_count: i64,
	#[serde(default)]
	pub assumptions: Vec<String>,
	#[serde(default)]
	pub sources: Vec<String>,
	#[serde(default)]
	pub figures: Vec<Figure>,
	#[serde(default)]
	pub opportunities: Vec<Opportunity>,
	pub rules_verified_on: Option<String>,
	pub rules_version: Option<String>,
	#[serde(default)]
	pub converted_entry_count: i64,
	/// The other countries the budget pays tax in, which these figures leave
	/// out.
	#[serde(default)]
	pub other_tax_countries: Vec<String>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportLine {
	pub label: String,
	pub amount_minor: i64,
	pub report_reference: Option<String>,
	pub figure_id: Option<String>,
	pub entry_count: Option<i64>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Figure {
	pub id: String,
	pub grade: String,
	pub source: String,
	pub verified_on: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Opportunity {
	pub title: String,
	pub explanation: String,
	pub estimated_saving_minor: Option<i64>,
	pub deadline: Option<String>,
	pub source: String,
	pub rule_year: String,
	pub grade: String,
	pub announced: bool,
	pub signpost_only: bool,
	pub needs_evidence: bool,
	pub assumptions: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Band {
	pub label: String,
	pub base_minor: i64,
	pub rate_basis_points: i64,
	pub tax_minor: i64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Liability {
	#[serde(default)]
	pub bands: Vec<Band>,
	pub label: String,
	pub amount_minor: i64,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Caveat {
	pub text: String,
	pub announced: bool,
}

/// One tax category an envelope or line can be coded to.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
	pub code: String,
	pub label: String,
	pub kind: String,
	pub report_reference: Option<String>,
	pub description: Option<String>,
}

/// One upcoming filing or payment date. Dates are `YYYY-MM-DD`.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deadline {
	pub id: String,
	pub title: String,
	pub kind: String,
	pub due_date: String,
	pub days_left: i64,
	pub period_start: String,
	pub period_end: String,
	pub period_label: String,
	pub source: String,
	pub citation: String,
	pub grade: String,
	pub depends_on_profile: bool,
	pub note: Option<String>,
	pub rolled_from: Option<String>,
}

/// A budget's country reference: the dated research for a country with no
/// rule pack. The server picks the country from the budget.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountryReferenceReply {
	pub entity_id: String,
	pub country_code: String,
	pub status: ReferenceStatus,
	pub reference: Option<CountryReference>,
}

/// `None` is a country the research does not cover, each rule-pack country
/// among them: an answer, not a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReferenceStatus {
	Found,
	None,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountryReference {
	pub name: String,
	pub authority: Option<Authority>,
	pub verified_on: Option<String>,
	#[serde(default)]
	pub caveats: Vec<String>,
	/// `None` when the research has not looked the country's VAT or sales
	/// tax up yet, unlike a country without one.
	pub indirect_tax: Option<IndirectTax>,
	/// Sources by the number each rate and threshold cites.
	#[serde(default)]
	pub sources: std::collections::BTreeMap<u32, ReferenceSource>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Authority {
	pub name: String,
	pub url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IndirectTaxKind {
	Vat,
	Gst,
	SalesTax,
	ConsumptionTax,
	None,
	/// A kind added after this client was built.
	#[serde(other)]
	Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndirectTax {
	pub kind: IndirectTaxKind,
	pub local_name: Option<String>,
	#[serde(default)]
	pub rates: Vec<IndirectRate>,
	pub registration_threshold: Option<RegistrationThreshold>,
	#[serde(default)]
	pub subdivisions: Vec<Subdivision>,
}

/// A rate in force over `[from, to)`, in millionths (9.975% is 99,750).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndirectRate {
	pub label: String,
	pub rate_per_million: i64,
	pub from: String,
	pub to: Option<String>,
	pub applies_to: Option<String>,
	pub source: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationThreshold {
	pub amount_minor: i64,
	pub currency: String,
	pub period: String,
	pub source: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subdivision {
	pub code: String,
	#[serde(default)]
	pub rates: Vec<IndirectRate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceSource {
	pub title: String,
	pub url: String,
	pub grade: String,
	pub retrieved_on: String,
}

/// The tax code and evidence to set on one transaction line. `None` keeps
/// the stored value; `clear_tax_category_code` removes the code.
#[derive(Clone, Debug, Default)]
pub struct LineTax {
	pub tax_category_code: Option<String>,
	pub clear_tax_category_code: bool,
	pub business_use_percent: Option<i64>,
	pub sales_tax_minor: Option<i64>,
}

impl Client {
	pub async fn tax_profile(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Option<Profile>, Error> {
		let profile: Option<Profile> = self
			.call(
				"tax",
				"getProfile",
				&json!({"entityId": entity_id}),
				Some(token),
			)
			.await?;
		if profile
			.as_ref()
			.is_some_and(|profile| profile.entity_id != entity_id)
		{
			return Err(Error::InvalidPayload);
		}
		Ok(profile)
	}

	pub async fn save_tax_profile(
		&self,
		token: &str,
		entity_id: &str,
		jurisdiction: &str,
		entity_kind: &str,
		profile_json: &str,
	) -> Result<Profile, Error> {
		let profile: Profile = self
			.call(
				"tax",
				"saveProfile",
				&json!({"entityId": entity_id, "jurisdiction": jurisdiction, "entityKind": entity_kind, "profileJson": profile_json}),
				Some(token),
			)
			.await?;
		if profile.entity_id != entity_id {
			return Err(Error::InvalidPayload);
		}
		Ok(profile)
	}

	pub async fn tax_report(
		&self,
		token: &str,
		entity_id: &str,
		start_year: Option<i32>,
	) -> Result<Report, Error> {
		self.call(
			"tax",
			"getReport",
			&json!({"entityId": entity_id, "startYear": start_year}),
			Some(token),
		)
		.await
	}

	pub async fn tax_categories(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<Category>, Error> {
		self.call(
			"tax",
			"listCategories",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Codes an envelope; `None` clears its code. Returns the envelope as
	/// the budget endpoints render it.
	pub async fn set_envelope_tax_category(
		&self,
		token: &str,
		envelope_id: &str,
		code: Option<&str>,
	) -> Result<Value, Error> {
		self.call(
			"tax",
			"setEnvelopeTaxCategory",
			&json!({"envelopeId": envelope_id, "code": code}),
			Some(token),
		)
		.await
	}

	/// Codes one transaction line. Returns the transaction as the register
	/// renders it.
	pub async fn set_line_tax(
		&self,
		token: &str,
		transaction_line_id: &str,
		tax: &LineTax,
	) -> Result<Value, Error> {
		self.call(
			"tax",
			"setLineTax",
			&json!({
				"transactionLineId": transaction_line_id,
				"taxCategoryCode": tax.tax_category_code,
				"clearTaxCategoryCode": tax.clear_tax_category_code,
				"businessUsePercent": tax.business_use_percent,
				"salesTaxMinor": tax.sales_tax_minor,
			}),
			Some(token),
		)
		.await
	}

	pub async fn tax_deadlines(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<Deadline>, Error> {
		self.call(
			"tax",
			"listDeadlines",
			&json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// The year's evidence summary: buckets, sales tax and disposals.
	pub async fn tax_summary(
		&self,
		token: &str,
		entity_id: &str,
		start_year: Option<i32>,
	) -> Result<Value, Error> {
		self.call(
			"tax",
			"getSummary",
			&json!({"entityId": entity_id, "startYear": start_year}),
			Some(token),
		)
		.await
	}

	/// The budget's country reference. A reply for another budget, or one
	/// whose status and material disagree, is refused.
	pub async fn tax_country_reference(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<CountryReferenceReply, Error> {
		let reply: CountryReferenceReply = self
			.call(
				"tax",
				"getCountryReference",
				&json!({"entityId": entity_id}),
				Some(token),
			)
			.await?;
		let found = reply.status == ReferenceStatus::Found;
		if reply.entity_id != entity_id || found != reply.reference.is_some() {
			return Err(Error::InvalidPayload);
		}
		Ok(reply)
	}

	/// A short-lived signed URL for the year's evidence ZIP.
	pub async fn tax_export_link(
		&self,
		token: &str,
		entity_id: &str,
		start_year: Option<i32>,
	) -> Result<String, Error> {
		self.call(
			"tax",
			"createExportLink",
			&json!({"entityId": entity_id, "startYear": start_year}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	#[test]
	fn profile_uses_camel_case_and_preserves_json() {
		let profile: super::Profile = serde_json::from_str(r#"{"entityId":"entity-1","profileJson":"{\"jurisdiction\":\"GB\",\"entityKind\":\"company\",\"amount\":9007199254740993}"}"#).unwrap();
		assert_eq!(profile.entity_id, "entity-1");
		let answers: serde_json::Value = serde_json::from_str(&profile.profile_json).unwrap();
		assert_eq!(answers["amount"].as_i64(), Some(9_007_199_254_740_993));
	}

	#[test]
	fn report_keeps_the_workings_and_evidence() {
		let report:super::Report=serde_json::from_value(serde_json::json!({
 "jurisdiction":"US","yearLabel":"2026","startYear":2026,"yearStart":"2026-01-01","yearEnd":"2027-01-01","currencyCode":"USD",
 "lines":[{"label":"Income","amountMinor":9007199254740993_i64,"figureId":"f","entryCount":2}],
 "liabilities":[{"label":"Tax","amountMinor":100,"bands":[{"label":"First","rateBasisPoints":850,"baseMinor":1200,"taxMinor":100}]}],
 "figures":[{"id":"f","grade":"secondary","verifiedOn":"2026-01-01","source":"source"}],
 "opportunities":[{"title":"Example","explanation":"Details","ruleYear":"2026","source":"source","grade":"primary","announced":false,"signpostOnly":true,"needsEvidence":true,"assumptions":[]}],
 "totalLiabilityMinor":100,"alreadyPaidMinor":0,"balanceDueMinor":100,"maturity":"preview","caveats":[],"uncategorizedCount":0
 })).unwrap();
		assert_eq!(report.lines[0].amount_minor, 9007199254740993);
		assert_eq!(report.liabilities[0].bands[0].rate_basis_points, 850);
		assert!(report.opportunities[0].signpost_only);
		assert_eq!(report.figures[0].grade, "secondary");
		assert_eq!(
			crate::parse_server_exception(
				"tax",
				None,
				br#"{"code":"TaxRulesUnavailableException"}"#
			),
			Some(crate::ServerException::TaxRulesUnavailable)
		);
	}

	#[test]
	fn deadline_reads_the_server_shape() {
		let deadline: super::Deadline = serde_json::from_str(r#"{"id":"us.form_1040","title":"Form 1040","kind":"filing","dueDate":"2027-04-15","daysLeft":116,"periodStart":"2026-01-01","periodEnd":"2026-12-31","periodLabel":"2026","source":"https://www.irs.gov","citation":"IRC 6072","grade":"primary","dependsOnProfile":false,"note":null,"rolledFrom":null}"#).unwrap();
		assert_eq!(deadline.due_date, "2027-04-15");
		assert_eq!(deadline.days_left, 116);
		assert!(deadline.rolled_from.is_none());
	}
}

/// Only recognised reasons cross the API boundary. Never forward a raw
/// server message, which can contain a private category or identifier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WriteProblem {
	Locked,
	Reconciled,
	Transfer,
	Posted,
	Changed,
	Archived,
	Sales,
	Category,
}

pub(super) fn write_problem(message: &str) -> Option<WriteProblem> {
	Some(match message {
		"The entity period lock rejects this date" => WriteProblem::Locked,
		"A reconciled transaction unlocks before money can change" => WriteProblem::Reconciled,
		"A transfer leg changes only through updateTransfer" => WriteProblem::Transfer,
		"Reverse the linked book entry before changing this movement." => WriteProblem::Posted,
		"The transaction changed concurrently; retry the edit" => WriteProblem::Changed,
		"An archived entity rejects tax changes" => WriteProblem::Archived,
		"salesTaxMinor must share the line sign and fit inside it" => WriteProblem::Sales,
		s if s.starts_with("Unknown ") && s.contains(" tax category ") => WriteProblem::Category,
		_ => return None,
	})
}

#[test]
fn validation_errors_keep_only_the_recognised_reason() {
	assert_eq!(
		write_problem("Unknown GB tax category \"private\" for individual books"),
		Some(WriteProblem::Category)
	);
	assert_eq!(
		write_problem("The entity period lock rejects this date"),
		Some(WriteProblem::Locked)
	);
	assert_eq!(write_problem("private"), None);
}
