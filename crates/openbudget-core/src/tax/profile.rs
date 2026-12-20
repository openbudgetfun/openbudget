//! Tax profiles: the facts about a taxpayer the books cannot hold.
//!
//! A profile is decoded strictly, so a malformed stored or client-supplied
//! map is reported as invalid input naming the field, never coerced. Encoding
//! keeps the earlier key order and omission rules, so a profile saved here
//! is byte-for-byte the string the earlier server stored.

use serde_json::Map;
use serde_json::Value;

use super::model::EntityKind;
use super::model::TaxJurisdiction;

/// A profile decode failure; the message names the field.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ProfileFormatError(pub String);

pub type ProfileResult<T> = Result<T, ProfileFormatError>;

/// The fields every jurisdiction's profile shares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaxProfileCommon {
	pub entity_kind: EntityKind,
	pub sales_tax_registered: bool,
	pub tax_resident: Option<bool>,
	pub us_person: Option<bool>,
}

impl TaxProfileCommon {
	pub fn new(entity_kind: EntityKind) -> Self {
		Self {
			entity_kind,
			sales_tax_registered: false,
			tax_resident: None,
			us_person: None,
		}
	}

	pub fn from_json(json: &Map<String, Value>) -> ProfileResult<Self> {
		let kind_name = required_string(json, "entityKind")?;
		let entity_kind =
			EntityKind::parse(&kind_name).ok_or_else(|| unknown_value("entityKind"))?;
		Ok(Self {
			entity_kind,
			sales_tax_registered: field_bool(json, "salesTaxRegistered")?.unwrap_or(false),
			tax_resident: field_bool(json, "taxResident")?,
			us_person: field_bool(json, "usPerson")?,
		})
	}

	fn base_pairs(&self, jurisdiction: TaxJurisdiction) -> Vec<(&'static str, Value)> {
		let mut pairs = vec![
			("jurisdiction", Value::from(jurisdiction.country_code())),
			("entityKind", Value::from(self.entity_kind.name())),
			("salesTaxRegistered", Value::from(self.sales_tax_registered)),
		];
		if let Some(resident) = self.tax_resident {
			pairs.push(("taxResident", Value::from(resident)));
		}
		if let Some(us_person) = self.us_person {
			pairs.push(("usPerson", Value::from(us_person)));
		}
		pairs
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GbStudentLoanPlan {
	Plan1,
	Plan2,
	Plan4,
	Plan5,
	Postgraduate,
}

impl GbStudentLoanPlan {
	const ALL: [Self; 5] = [
		Self::Plan1,
		Self::Plan2,
		Self::Plan4,
		Self::Plan5,
		Self::Postgraduate,
	];

	pub fn name(self) -> &'static str {
		match self {
			Self::Plan1 => "plan1",
			Self::Plan2 => "plan2",
			Self::Plan4 => "plan4",
			Self::Plan5 => "plan5",
			Self::Postgraduate => "postgraduate",
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GbTaxProfile {
	pub common: TaxProfileCommon,
	pub scottish_taxpayer: bool,
	pub student_loan_plan: Option<GbStudentLoanPlan>,
	pub postgraduate_loan: bool,
	pub accounting_period_end_month: u32,
	pub accounting_period_end_day: u32,
	pub associated_companies: i64,
}

impl GbTaxProfile {
	pub fn new(entity_kind: EntityKind) -> Self {
		Self {
			common: TaxProfileCommon::new(entity_kind),
			scottish_taxpayer: false,
			student_loan_plan: None,
			postgraduate_loan: false,
			accounting_period_end_month: 3,
			accounting_period_end_day: 31,
			associated_companies: 0,
		}
	}

	pub fn from_json(json: &Map<String, Value>) -> ProfileResult<Self> {
		let common = TaxProfileCommon::from_json(json)?;
		let legacy_plan = field_enum(json, "studentLoanPlan", &GbStudentLoanPlan::ALL, |p| {
			p.name()
		})?;
		let student_loan_plan = match legacy_plan {
			None | Some(GbStudentLoanPlan::Postgraduate) => None,
			other => other,
		};
		let postgraduate_loan = field_bool(json, "postgraduateLoan")?
			.unwrap_or(legacy_plan == Some(GbStudentLoanPlan::Postgraduate));
		let end_month = field_int(json, "accountingPeriodEndMonth")?.unwrap_or(3);
		if !(1..=12).contains(&end_month) {
			return Err(ProfileFormatError(
				"Tax profile field \"accountingPeriodEndMonth\" must be 1 to 12".into(),
			));
		}
		let end_day = field_int(json, "accountingPeriodEndDay")?.unwrap_or(31);
		let last_day = match end_month {
			2 => 29,
			4 | 6 | 9 | 11 => 30,
			_ => 31,
		};
		if end_day < 1 || end_day > last_day {
			return Err(ProfileFormatError(format!(
				"Tax profile field \"accountingPeriodEndDay\" must be 1 to {last_day}"
			)));
		}
		Ok(Self {
			common,
			scottish_taxpayer: field_bool(json, "scottishTaxpayer")?.unwrap_or(false),
			student_loan_plan,
			postgraduate_loan,
			accounting_period_end_month: end_month as u32,
			accounting_period_end_day: end_day as u32,
			associated_companies: non_negative_int(json, "associatedCompanies")?.unwrap_or(0),
		})
	}

	fn pairs(&self) -> Vec<(&'static str, Value)> {
		let mut pairs = self.common.base_pairs(TaxJurisdiction::Gb);
		pairs.push(("scottishTaxpayer", Value::from(self.scottish_taxpayer)));
		if let Some(plan) = self.student_loan_plan {
			pairs.push(("studentLoanPlan", Value::from(plan.name())));
		}
		// Omitted at their defaults so profiles saved before these fields
		// existed keep their exact stored shape.
		if self.postgraduate_loan {
			pairs.push(("postgraduateLoan", Value::from(true)));
		}
		if self.accounting_period_end_month != 3 {
			pairs.push((
				"accountingPeriodEndMonth",
				Value::from(self.accounting_period_end_month),
			));
		}
		if self.accounting_period_end_day != 31 {
			pairs.push((
				"accountingPeriodEndDay",
				Value::from(self.accounting_period_end_day),
			));
		}
		if self.associated_companies > 0 {
			pairs.push((
				"associatedCompanies",
				Value::from(self.associated_companies),
			));
		}
		pairs
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsFilingStatus {
	Single,
	MarriedFilingJointly,
	MarriedFilingSeparately,
	HeadOfHousehold,
	QualifyingSurvivingSpouse,
}

impl UsFilingStatus {
	const ALL: [Self; 5] = [
		Self::Single,
		Self::MarriedFilingJointly,
		Self::MarriedFilingSeparately,
		Self::HeadOfHousehold,
		Self::QualifyingSurvivingSpouse,
	];

	pub fn name(self) -> &'static str {
		match self {
			Self::Single => "single",
			Self::MarriedFilingJointly => "marriedFilingJointly",
			Self::MarriedFilingSeparately => "marriedFilingSeparately",
			Self::HeadOfHousehold => "headOfHousehold",
			Self::QualifyingSurvivingSpouse => "qualifyingSurvivingSpouse",
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsHomeOfficeMethod {
	Simplified,
	Regular,
}

impl UsHomeOfficeMethod {
	const ALL: [Self; 2] = [Self::Simplified, Self::Regular];

	pub fn name(self) -> &'static str {
		match self {
			Self::Simplified => "simplified",
			Self::Regular => "regular",
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsDependent {
	pub under_seventeen: bool,
	pub has_valid_ssn: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsTaxProfile {
	pub common: TaxProfileCommon,
	pub filing_status: UsFilingStatus,
	pub home_office_method: UsHomeOfficeMethod,
	pub specified_service_trade: bool,
	pub foreign_earned_income_exclusion_minor: i64,
	pub taxpayer_65_or_older: bool,
	pub spouse_65_or_older: bool,
	pub taxpayer_has_ssn: bool,
	pub spouse_has_ssn: bool,
	pub dependents: Vec<UsDependent>,
}

impl UsTaxProfile {
	pub fn new(entity_kind: EntityKind) -> Self {
		Self {
			common: TaxProfileCommon::new(entity_kind),
			filing_status: UsFilingStatus::Single,
			home_office_method: UsHomeOfficeMethod::Simplified,
			specified_service_trade: false,
			foreign_earned_income_exclusion_minor: 0,
			taxpayer_65_or_older: false,
			spouse_65_or_older: false,
			taxpayer_has_ssn: true,
			spouse_has_ssn: true,
			dependents: Vec::new(),
		}
	}

	pub fn from_json(json: &Map<String, Value>) -> ProfileResult<Self> {
		let common = TaxProfileCommon::from_json(json)?;
		let mut dependents = Vec::new();
		match json.get("dependents") {
			None | Some(Value::Null) => {}
			Some(Value::Array(items)) => {
				for item in items {
					let Value::Object(fields) = item else {
						return Err(ProfileFormatError(
							"Tax profile field \"dependents\" must hold objects".into(),
						));
					};
					dependents.push(UsDependent {
						under_seventeen: field_bool(fields, "underSeventeen")?.unwrap_or(false),
						has_valid_ssn: field_bool(fields, "hasValidSsn")?.unwrap_or(false),
					});
				}
			}
			Some(_) => return Err(wrong_type("dependents", "List<Object?>")),
		}
		Ok(Self {
			common,
			filing_status: field_enum(json, "filingStatus", &UsFilingStatus::ALL, |s| s.name())?
				.unwrap_or(UsFilingStatus::Single),
			home_office_method: field_enum(
				json,
				"homeOfficeMethod",
				&UsHomeOfficeMethod::ALL,
				|m| m.name(),
			)?
			.unwrap_or(UsHomeOfficeMethod::Simplified),
			specified_service_trade: field_bool(json, "specifiedServiceTrade")?.unwrap_or(false),
			foreign_earned_income_exclusion_minor: non_negative_int(
				json,
				"foreignEarnedIncomeExclusionMinor",
			)?
			.unwrap_or(0),
			taxpayer_65_or_older: field_bool(json, "taxpayer65OrOlder")?.unwrap_or(false),
			spouse_65_or_older: field_bool(json, "spouse65OrOlder")?.unwrap_or(false),
			taxpayer_has_ssn: field_bool(json, "taxpayerHasSsn")?.unwrap_or(true),
			spouse_has_ssn: field_bool(json, "spouseHasSsn")?.unwrap_or(true),
			dependents,
		})
	}

	fn pairs(&self) -> Vec<(&'static str, Value)> {
		let mut pairs = self.common.base_pairs(TaxJurisdiction::Us);
		pairs.push(("filingStatus", Value::from(self.filing_status.name())));
		pairs.push((
			"homeOfficeMethod",
			Value::from(self.home_office_method.name()),
		));
		pairs.push((
			"specifiedServiceTrade",
			Value::from(self.specified_service_trade),
		));
		pairs.push((
			"foreignEarnedIncomeExclusionMinor",
			Value::from(self.foreign_earned_income_exclusion_minor),
		));
		pairs.push(("taxpayer65OrOlder", Value::from(self.taxpayer_65_or_older)));
		pairs.push(("spouse65OrOlder", Value::from(self.spouse_65_or_older)));
		pairs.push(("taxpayerHasSsn", Value::from(self.taxpayer_has_ssn)));
		pairs.push(("spouseHasSsn", Value::from(self.spouse_has_ssn)));
		let dependents = self
			.dependents
			.iter()
			.map(|d| {
				let mut map = Map::new();
				map.insert("underSeventeen".into(), Value::from(d.under_seventeen));
				map.insert("hasValidSsn".into(), Value::from(d.has_valid_ssn));
				Value::Object(map)
			})
			.collect::<Vec<_>>();
		pairs.push(("dependents", Value::Array(dependents)));
		pairs
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeEinkunftsArt {
	Freiberuflich,
	Gewerblich,
}

impl DeEinkunftsArt {
	const ALL: [Self; 2] = [Self::Freiberuflich, Self::Gewerblich];

	pub fn name(self) -> &'static str {
		match self {
			Self::Freiberuflich => "freiberuflich",
			Self::Gewerblich => "gewerblich",
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeBundesland {
	BadenWuerttemberg,
	Bayern,
	Berlin,
	Brandenburg,
	Bremen,
	Hamburg,
	Hessen,
	MecklenburgVorpommern,
	Niedersachsen,
	NordrheinWestfalen,
	RheinlandPfalz,
	Saarland,
	Sachsen,
	SachsenAnhalt,
	SchleswigHolstein,
	Thueringen,
}

impl DeBundesland {
	const ALL: [Self; 16] = [
		Self::BadenWuerttemberg,
		Self::Bayern,
		Self::Berlin,
		Self::Brandenburg,
		Self::Bremen,
		Self::Hamburg,
		Self::Hessen,
		Self::MecklenburgVorpommern,
		Self::Niedersachsen,
		Self::NordrheinWestfalen,
		Self::RheinlandPfalz,
		Self::Saarland,
		Self::Sachsen,
		Self::SachsenAnhalt,
		Self::SchleswigHolstein,
		Self::Thueringen,
	];

	pub fn name(self) -> &'static str {
		match self {
			Self::BadenWuerttemberg => "badenWuerttemberg",
			Self::Bayern => "bayern",
			Self::Berlin => "berlin",
			Self::Brandenburg => "brandenburg",
			Self::Bremen => "bremen",
			Self::Hamburg => "hamburg",
			Self::Hessen => "hessen",
			Self::MecklenburgVorpommern => "mecklenburgVorpommern",
			Self::Niedersachsen => "niedersachsen",
			Self::NordrheinWestfalen => "nordrheinWestfalen",
			Self::RheinlandPfalz => "rheinlandPfalz",
			Self::Saarland => "saarland",
			Self::Sachsen => "sachsen",
			Self::SachsenAnhalt => "sachsenAnhalt",
			Self::SchleswigHolstein => "schleswigHolstein",
			Self::Thueringen => "thueringen",
		}
	}

	pub fn label(self) -> &'static str {
		match self {
			Self::BadenWuerttemberg => "Baden-Württemberg",
			Self::Bayern => "Bayern",
			Self::Berlin => "Berlin",
			Self::Brandenburg => "Brandenburg",
			Self::Bremen => "Bremen",
			Self::Hamburg => "Hamburg",
			Self::Hessen => "Hessen",
			Self::MecklenburgVorpommern => "Mecklenburg-Vorpommern",
			Self::Niedersachsen => "Niedersachsen",
			Self::NordrheinWestfalen => "Nordrhein-Westfalen",
			Self::RheinlandPfalz => "Rheinland-Pfalz",
			Self::Saarland => "Saarland",
			Self::Sachsen => "Sachsen",
			Self::SachsenAnhalt => "Sachsen-Anhalt",
			Self::SchleswigHolstein => "Schleswig-Holstein",
			Self::Thueringen => "Thüringen",
		}
	}

	pub fn church_tax_rate_basis_points(self) -> i64 {
		if matches!(self, Self::Bayern | Self::BadenWuerttemberg) {
			800
		} else {
			900
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeTaxProfile {
	pub common: TaxProfileCommon,
	pub joint_assessment: bool,
	pub church_tax: bool,
	pub church_tax_state: Option<DeBundesland>,
	pub small_business_exemption: bool,
	pub einkunfts_art: DeEinkunftsArt,
	pub children: i64,
	pub spouse_employed: bool,
	pub statutory_pension_minor: i64,
	pub previous_year_turnover_minor: i64,
	pub commute_km_one_way: i64,
	pub commute_days: i64,
}

impl DeTaxProfile {
	pub fn new(entity_kind: EntityKind) -> Self {
		Self {
			common: TaxProfileCommon::new(entity_kind),
			joint_assessment: false,
			church_tax: false,
			church_tax_state: None,
			small_business_exemption: true,
			einkunfts_art: DeEinkunftsArt::Gewerblich,
			children: 0,
			spouse_employed: false,
			statutory_pension_minor: 0,
			previous_year_turnover_minor: 0,
			commute_km_one_way: 0,
			commute_days: 0,
		}
	}

	/// A chosen state sets the rate; without one, church tax means 9%.
	pub fn church_tax_rate_basis_points(&self) -> i64 {
		match self.church_tax_state {
			Some(state) => state.church_tax_rate_basis_points(),
			None if self.church_tax => 900,
			None => 0,
		}
	}

	pub fn from_json(json: &Map<String, Value>) -> ProfileResult<Self> {
		Ok(Self {
			common: TaxProfileCommon::from_json(json)?,
			joint_assessment: field_bool(json, "jointAssessment")?.unwrap_or(false),
			church_tax: field_bool(json, "churchTax")?.unwrap_or(false),
			church_tax_state: field_enum(json, "churchTaxState", &DeBundesland::ALL, |s| s.name())?,
			small_business_exemption: field_bool(json, "smallBusinessExemption")?.unwrap_or(true),
			einkunfts_art: field_enum(json, "einkunftsArt", &DeEinkunftsArt::ALL, |a| a.name())?
				.unwrap_or(DeEinkunftsArt::Gewerblich),
			children: non_negative_int(json, "children")?.unwrap_or(0),
			spouse_employed: field_bool(json, "spouseEmployed")?.unwrap_or(false),
			statutory_pension_minor: non_negative_int(json, "statutoryPensionMinor")?.unwrap_or(0),
			previous_year_turnover_minor: non_negative_int(json, "previousYearTurnoverMinor")?
				.unwrap_or(0),
			commute_km_one_way: non_negative_int(json, "commuteKmOneWay")?.unwrap_or(0),
			commute_days: non_negative_int(json, "commuteDays")?.unwrap_or(0),
		})
	}

	fn pairs(&self) -> Vec<(&'static str, Value)> {
		let mut pairs = self.common.base_pairs(TaxJurisdiction::De);
		pairs.push(("jointAssessment", Value::from(self.joint_assessment)));
		pairs.push(("churchTax", Value::from(self.church_tax)));
		if let Some(state) = self.church_tax_state {
			pairs.push(("churchTaxState", Value::from(state.name())));
		}
		pairs.push((
			"smallBusinessExemption",
			Value::from(self.small_business_exemption),
		));
		pairs.push(("einkunftsArt", Value::from(self.einkunfts_art.name())));
		pairs.push(("children", Value::from(self.children)));
		pairs.push(("spouseEmployed", Value::from(self.spouse_employed)));
		pairs.push((
			"statutoryPensionMinor",
			Value::from(self.statutory_pension_minor),
		));
		pairs.push((
			"previousYearTurnoverMinor",
			Value::from(self.previous_year_turnover_minor),
		));
		pairs.push(("commuteKmOneWay", Value::from(self.commute_km_one_way)));
		pairs.push(("commuteDays", Value::from(self.commute_days)));
		pairs
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NgSmallCompanyCeiling {
	NtaGazette,
	NtaaIntended,
}

impl NgSmallCompanyCeiling {
	const ALL: [Self; 2] = [Self::NtaGazette, Self::NtaaIntended];

	pub fn name(self) -> &'static str {
		match self {
			Self::NtaGazette => "ntaGazette",
			Self::NtaaIntended => "ntaaIntended",
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NgTaxProfile {
	pub common: TaxProfileCommon,
	pub annual_rent_minor: i64,
	pub small_company_ceiling: NgSmallCompanyCeiling,
	pub mne_group_member: bool,
}

impl NgTaxProfile {
	pub fn new(entity_kind: EntityKind) -> Self {
		Self {
			common: TaxProfileCommon::new(entity_kind),
			annual_rent_minor: 0,
			small_company_ceiling: NgSmallCompanyCeiling::NtaGazette,
			mne_group_member: false,
		}
	}

	pub fn from_json(json: &Map<String, Value>) -> ProfileResult<Self> {
		Ok(Self {
			common: TaxProfileCommon::from_json(json)?,
			annual_rent_minor: non_negative_int(json, "annualRentMinor")?.unwrap_or(0),
			small_company_ceiling: field_enum(
				json,
				"smallCompanyCeiling",
				&NgSmallCompanyCeiling::ALL,
				|c| c.name(),
			)?
			.unwrap_or(NgSmallCompanyCeiling::NtaGazette),
			mne_group_member: field_bool(json, "mneGroupMember")?.unwrap_or(false),
		})
	}

	fn pairs(&self) -> Vec<(&'static str, Value)> {
		let mut pairs = self.common.base_pairs(TaxJurisdiction::Ng);
		pairs.push(("annualRentMinor", Value::from(self.annual_rent_minor)));
		pairs.push((
			"smallCompanyCeiling",
			Value::from(self.small_company_ceiling.name()),
		));
		pairs.push(("mneGroupMember", Value::from(self.mne_group_member)));
		pairs
	}
}

/// A decoded profile for one of the four pack jurisdictions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaxProfile {
	Gb(GbTaxProfile),
	Us(UsTaxProfile),
	De(DeTaxProfile),
	Ng(NgTaxProfile),
}

impl TaxProfile {
	pub fn jurisdiction(&self) -> TaxJurisdiction {
		match self {
			Self::Gb(_) => TaxJurisdiction::Gb,
			Self::Us(_) => TaxJurisdiction::Us,
			Self::De(_) => TaxJurisdiction::De,
			Self::Ng(_) => TaxJurisdiction::Ng,
		}
	}

	pub fn common(&self) -> &TaxProfileCommon {
		match self {
			Self::Gb(p) => &p.common,
			Self::Us(p) => &p.common,
			Self::De(p) => &p.common,
			Self::Ng(p) => &p.common,
		}
	}

	pub fn entity_kind(&self) -> EntityKind {
		self.common().entity_kind
	}

	/// The default profile a jurisdiction assumes when none is saved.
	pub fn default_for(jurisdiction: TaxJurisdiction, kind: EntityKind) -> Self {
		match jurisdiction {
			TaxJurisdiction::Gb => Self::Gb(GbTaxProfile::new(kind)),
			TaxJurisdiction::Us => Self::Us(UsTaxProfile::new(kind)),
			TaxJurisdiction::De => Self::De(DeTaxProfile::new(kind)),
			TaxJurisdiction::Ng => Self::Ng(NgTaxProfile::new(kind)),
		}
	}

	pub fn from_json_for(
		jurisdiction: TaxJurisdiction,
		json: &Map<String, Value>,
	) -> ProfileResult<Self> {
		Ok(match jurisdiction {
			TaxJurisdiction::Gb => Self::Gb(GbTaxProfile::from_json(json)?),
			TaxJurisdiction::Us => Self::Us(UsTaxProfile::from_json(json)?),
			TaxJurisdiction::De => Self::De(DeTaxProfile::from_json(json)?),
			TaxJurisdiction::Ng => Self::Ng(NgTaxProfile::from_json(json)?),
		})
	}

	/// The profile's fields in the earlier encoder's order.
	pub fn json_pairs(&self) -> Vec<(&'static str, Value)> {
		match self {
			Self::Gb(p) => p.pairs(),
			Self::Us(p) => p.pairs(),
			Self::De(p) => p.pairs(),
			Self::Ng(p) => p.pairs(),
		}
	}

	pub fn to_json(&self) -> Map<String, Value> {
		self.json_pairs()
			.into_iter()
			.map(|(k, v)| (k.to_string(), v))
			.collect()
	}

	/// Encoded as the earlier server stored it: insertion-ordered keys.
	pub fn to_json_string(&self) -> String {
		ordered_json_object(&self.json_pairs())
	}
}

/// Encode `pairs` as one JSON object keeping their order.
pub fn ordered_json_object(pairs: &[(&str, Value)]) -> String {
	let mut out = String::from("{");
	for (index, (key, value)) in pairs.iter().enumerate() {
		if index > 0 {
			out.push(',');
		}
		out.push_str(&Value::from(*key).to_string());
		out.push(':');
		out.push_str(&value.to_string());
	}
	out.push('}');
	out
}

fn type_name_of<'a>(expected: &'a str) -> &'a str {
	expected
}

fn wrong_type(key: &str, expected: &str) -> ProfileFormatError {
	ProfileFormatError(format!(
		"Tax profile field \"{key}\" must be a {}",
		type_name_of(expected)
	))
}

fn unknown_value(key: &str) -> ProfileFormatError {
	ProfileFormatError(format!("Tax profile field \"{key}\" has an unknown value"))
}

fn required_string(json: &Map<String, Value>, key: &str) -> ProfileResult<String> {
	field_string(json, key)?
		.ok_or_else(|| ProfileFormatError(format!("Tax profile field \"{key}\" is required")))
}

pub fn field_string(json: &Map<String, Value>, key: &str) -> ProfileResult<Option<String>> {
	match json.get(key) {
		None | Some(Value::Null) => Ok(None),
		Some(Value::String(s)) => Ok(Some(s.clone())),
		Some(_) => Err(wrong_type(key, "String")),
	}
}

pub fn field_bool(json: &Map<String, Value>, key: &str) -> ProfileResult<Option<bool>> {
	match json.get(key) {
		None | Some(Value::Null) => Ok(None),
		Some(Value::Bool(b)) => Ok(Some(*b)),
		Some(_) => Err(wrong_type(key, "bool")),
	}
}

/// Integers only: a JSON `5.0` is a double and is rejected, as before.
pub fn field_int(json: &Map<String, Value>, key: &str) -> ProfileResult<Option<i64>> {
	match json.get(key) {
		None | Some(Value::Null) => Ok(None),
		Some(Value::Number(n)) if n.is_i64() => Ok(n.as_i64()),
		Some(_) => Err(wrong_type(key, "int")),
	}
}

pub fn non_negative_int(json: &Map<String, Value>, key: &str) -> ProfileResult<Option<i64>> {
	let value = field_int(json, key)?;
	if matches!(value, Some(v) if v < 0) {
		return Err(ProfileFormatError(format!(
			"Tax profile field \"{key}\" must not be negative"
		)));
	}
	Ok(value)
}

fn field_enum<T: Copy>(
	json: &Map<String, Value>,
	key: &str,
	values: &[T],
	name: impl Fn(T) -> &'static str,
) -> ProfileResult<Option<T>> {
	let Some(raw) = field_string(json, key)? else {
		return Ok(None);
	};
	values
		.iter()
		.copied()
		.find(|v| name(*v) == raw)
		.map(Some)
		.ok_or_else(|| unknown_value(key))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn obj(value: Value) -> Map<String, Value> {
		value.as_object().unwrap().clone()
	}

	#[test]
	fn gb_profile_omits_defaults_and_keeps_order() {
		let profile = TaxProfile::Gb(GbTaxProfile::new(EntityKind::Individual));
		assert_eq!(
			profile.to_json_string(),
			r#"{"jurisdiction":"GB","entityKind":"individual","salesTaxRegistered":false,"scottishTaxpayer":false}"#
		);
	}

	#[test]
	fn gb_legacy_postgraduate_plan_becomes_the_flag() {
		let json =
			obj(serde_json::json!({"entityKind": "individual", "studentLoanPlan": "postgraduate"}));
		let profile = GbTaxProfile::from_json(&json).unwrap();
		assert_eq!(profile.student_loan_plan, None);
		assert!(profile.postgraduate_loan);
	}

	#[test]
	fn strict_readers_name_the_field() {
		let json = obj(serde_json::json!({"entityKind": "individual", "scottishTaxpayer": "yes"}));
		assert_eq!(
			GbTaxProfile::from_json(&json).unwrap_err().0,
			"Tax profile field \"scottishTaxpayer\" must be a bool"
		);
		let json = obj(
			serde_json::json!({"entityKind": "individual", "accountingPeriodEndMonth": 2, "accountingPeriodEndDay": 30}),
		);
		assert_eq!(
			GbTaxProfile::from_json(&json).unwrap_err().0,
			"Tax profile field \"accountingPeriodEndDay\" must be 1 to 29"
		);
		let json = obj(serde_json::json!({}));
		assert_eq!(
			GbTaxProfile::from_json(&json).unwrap_err().0,
			"Tax profile field \"entityKind\" is required"
		);
		let json = obj(serde_json::json!({"entityKind": "individual", "children": -1}));
		assert_eq!(
			DeTaxProfile::from_json(&json).unwrap_err().0,
			"Tax profile field \"children\" must not be negative"
		);
	}
}
