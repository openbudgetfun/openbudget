use super::*;

#[test]
fn every_pack_question_label_and_help_key_has_a_generated_translation() {
	let catalog: serde_json::Value = serde_json::from_str(include_str!(
		"../../../../crates/messages/catalog/app_en.arb"
	))
	.unwrap();
	let declared = [
		("taxQCommonEntityKind", En.tax_q_common_entity_kind()),
		(
			"taxQCommonEntityKindIndividual",
			En.tax_q_common_entity_kind_individual(),
		),
		(
			"taxQCommonEntityKindSoleTrader",
			En.tax_q_common_entity_kind_sole_trader(),
		),
		(
			"taxQCommonEntityKindCompany",
			En.tax_q_common_entity_kind_company(),
		),
		(
			"taxQCommonSalesTaxRegistered",
			En.tax_q_common_sales_tax_registered(),
		),
		(
			"taxQCommonSalesTaxRegisteredHelp",
			En.tax_q_common_sales_tax_registered_help(),
		),
		("taxQCommonTaxResident", En.tax_q_common_tax_resident()),
		(
			"taxQCommonTaxResidentHelp",
			En.tax_q_common_tax_resident_help(),
		),
		("taxQCommonUsPerson", En.tax_q_common_us_person()),
		("taxQCommonUsPersonHelp", En.tax_q_common_us_person_help()),
		("taxQGbScottishTaxpayer", En.tax_q_gb_scottish_taxpayer()),
		(
			"taxQGbScottishTaxpayerHelp",
			En.tax_q_gb_scottish_taxpayer_help(),
		),
		("taxQGbStudentLoanPlan", En.tax_q_gb_student_loan_plan()),
		(
			"taxQGbStudentLoanPlanPlan1",
			En.tax_q_gb_student_loan_plan_plan1(),
		),
		(
			"taxQGbStudentLoanPlanPlan2",
			En.tax_q_gb_student_loan_plan_plan2(),
		),
		(
			"taxQGbStudentLoanPlanPlan4",
			En.tax_q_gb_student_loan_plan_plan4(),
		),
		(
			"taxQGbStudentLoanPlanPlan5",
			En.tax_q_gb_student_loan_plan_plan5(),
		),
		(
			"taxQGbStudentLoanPlanNone",
			En.tax_q_gb_student_loan_plan_none(),
		),
		("taxQGbPostgraduateLoan", En.tax_q_gb_postgraduate_loan()),
		(
			"taxQGbPostgraduateLoanHelp",
			En.tax_q_gb_postgraduate_loan_help(),
		),
		(
			"taxQGbAccountingPeriodEnd",
			En.tax_q_gb_accounting_period_end(),
		),
		(
			"taxQGbAccountingPeriodEndHelp",
			En.tax_q_gb_accounting_period_end_help(),
		),
		(
			"taxQGbAccountingPeriodMonth",
			En.tax_q_gb_accounting_period_month(),
		),
		(
			"taxQGbAccountingPeriodDay",
			En.tax_q_gb_accounting_period_day(),
		),
		(
			"taxQGbAssociatedCompanies",
			En.tax_q_gb_associated_companies(),
		),
		(
			"taxQGbAssociatedCompaniesHelp",
			En.tax_q_gb_associated_companies_help(),
		),
		("taxQUsFilingStatus", En.tax_q_us_filing_status()),
		(
			"taxQUsFilingStatusSingle",
			En.tax_q_us_filing_status_single(),
		),
		(
			"taxQUsFilingStatusMarriedFilingJointly",
			En.tax_q_us_filing_status_married_filing_jointly(),
		),
		(
			"taxQUsFilingStatusMarriedFilingSeparately",
			En.tax_q_us_filing_status_married_filing_separately(),
		),
		(
			"taxQUsFilingStatusHeadOfHousehold",
			En.tax_q_us_filing_status_head_of_household(),
		),
		(
			"taxQUsFilingStatusQualifyingSurvivingSpouse",
			En.tax_q_us_filing_status_qualifying_surviving_spouse(),
		),
		("taxQUsTaxpayerHasSsn", En.tax_q_us_taxpayer_has_ssn()),
		(
			"taxQUsTaxpayerHasSsnHelp",
			En.tax_q_us_taxpayer_has_ssn_help(),
		),
		("taxQUsSpouseHasSsn", En.tax_q_us_spouse_has_ssn()),
		("taxQUsSpouseHasSsnHelp", En.tax_q_us_spouse_has_ssn_help()),
		("taxQUsTaxpayer65OrOlder", En.tax_q_us_taxpayer65_or_older()),
		("taxQUsSpouse65OrOlder", En.tax_q_us_spouse65_or_older()),
		("taxQUsDependentsUnder17", En.tax_q_us_dependents_under17()),
		(
			"taxQUsDependentsUnder17Help",
			En.tax_q_us_dependents_under17_help(),
		),
		(
			"taxQUsDependents17OrOlder",
			En.tax_q_us_dependents17_or_older(),
		),
		(
			"taxQUsDependents17OrOlderHelp",
			En.tax_q_us_dependents17_or_older_help(),
		),
		("taxQUsDependentsHaveSsn", En.tax_q_us_dependents_have_ssn()),
		(
			"taxQUsDependentsHaveSsnHelp",
			En.tax_q_us_dependents_have_ssn_help(),
		),
		(
			"taxQUsForeignEarnedIncomeExclusion",
			En.tax_q_us_foreign_earned_income_exclusion(),
		),
		(
			"taxQUsForeignEarnedIncomeExclusionHelp",
			En.tax_q_us_foreign_earned_income_exclusion_help(),
		),
		(
			"taxQUsSpecifiedServiceTrade",
			En.tax_q_us_specified_service_trade(),
		),
		(
			"taxQUsSpecifiedServiceTradeHelp",
			En.tax_q_us_specified_service_trade_help(),
		),
		("taxQUsHomeOfficeMethod", En.tax_q_us_home_office_method()),
		(
			"taxQUsHomeOfficeMethodSimplified",
			En.tax_q_us_home_office_method_simplified(),
		),
		(
			"taxQUsHomeOfficeMethodRegular",
			En.tax_q_us_home_office_method_regular(),
		),
		("taxQNgAnnualRent", En.tax_q_ng_annual_rent()),
		("taxQNgAnnualRentHelp", En.tax_q_ng_annual_rent_help()),
		(
			"taxQNgSmallCompanyCeiling",
			En.tax_q_ng_small_company_ceiling(),
		),
		(
			"taxQNgSmallCompanyCeilingHelp",
			En.tax_q_ng_small_company_ceiling_help(),
		),
		(
			"taxQNgSmallCompanyCeilingGazette",
			En.tax_q_ng_small_company_ceiling_gazette(),
		),
		(
			"taxQNgSmallCompanyCeilingIntended",
			En.tax_q_ng_small_company_ceiling_intended(),
		),
		("taxQNgMneGroupMember", En.tax_q_ng_mne_group_member()),
		(
			"taxQNgMneGroupMemberHelp",
			En.tax_q_ng_mne_group_member_help(),
		),
		("taxQDeJointAssessment", En.tax_q_de_joint_assessment()),
		(
			"taxQDeJointAssessmentHelp",
			En.tax_q_de_joint_assessment_help(),
		),
		("taxQDeSpouseEmployed", En.tax_q_de_spouse_employed()),
		(
			"taxQDeSpouseEmployedHelp",
			En.tax_q_de_spouse_employed_help(),
		),
		("taxQDeChurchTax", En.tax_q_de_church_tax()),
		("taxQDeChurchTaxHelp", En.tax_q_de_church_tax_help()),
		("taxQDeChurchState", En.tax_q_de_church_state()),
		("taxQDeChurchStateHelp", En.tax_q_de_church_state_help()),
		(
			"taxQDeChurchStateBadenWuerttemberg",
			En.tax_q_de_church_state_baden_wuerttemberg(),
		),
		("taxQDeChurchStateBayern", En.tax_q_de_church_state_bayern()),
		("taxQDeChurchStateBerlin", En.tax_q_de_church_state_berlin()),
		(
			"taxQDeChurchStateBrandenburg",
			En.tax_q_de_church_state_brandenburg(),
		),
		("taxQDeChurchStateBremen", En.tax_q_de_church_state_bremen()),
		(
			"taxQDeChurchStateHamburg",
			En.tax_q_de_church_state_hamburg(),
		),
		("taxQDeChurchStateHessen", En.tax_q_de_church_state_hessen()),
		(
			"taxQDeChurchStateMecklenburgVorpommern",
			En.tax_q_de_church_state_mecklenburg_vorpommern(),
		),
		(
			"taxQDeChurchStateNiedersachsen",
			En.tax_q_de_church_state_niedersachsen(),
		),
		(
			"taxQDeChurchStateNordrheinWestfalen",
			En.tax_q_de_church_state_nordrhein_westfalen(),
		),
		(
			"taxQDeChurchStateRheinlandPfalz",
			En.tax_q_de_church_state_rheinland_pfalz(),
		),
		(
			"taxQDeChurchStateSaarland",
			En.tax_q_de_church_state_saarland(),
		),
		(
			"taxQDeChurchStateSachsen",
			En.tax_q_de_church_state_sachsen(),
		),
		(
			"taxQDeChurchStateSachsenAnhalt",
			En.tax_q_de_church_state_sachsen_anhalt(),
		),
		(
			"taxQDeChurchStateSchleswigHolstein",
			En.tax_q_de_church_state_schleswig_holstein(),
		),
		(
			"taxQDeChurchStateThueringen",
			En.tax_q_de_church_state_thueringen(),
		),
		("taxQDeChurchStateNone", En.tax_q_de_church_state_none()),
		("taxQDeChildren", En.tax_q_de_children()),
		("taxQDeChildrenHelp", En.tax_q_de_children_help()),
		("taxQDeStatutoryPension", En.tax_q_de_statutory_pension()),
		(
			"taxQDeStatutoryPensionHelp",
			En.tax_q_de_statutory_pension_help(),
		),
		("taxQDeCommuteKm", En.tax_q_de_commute_km()),
		("taxQDeCommuteKmHelp", En.tax_q_de_commute_km_help()),
		("taxQDeCommuteDays", En.tax_q_de_commute_days()),
		("taxQDeCommuteDaysHelp", En.tax_q_de_commute_days_help()),
		(
			"taxQDeSmallBusinessExemption",
			En.tax_q_de_small_business_exemption(),
		),
		(
			"taxQDeSmallBusinessExemptionHelp",
			En.tax_q_de_small_business_exemption_help(),
		),
		("taxQDeEinkunftsArt", En.tax_q_de_einkunfts_art()),
		("taxQDeEinkunftsArtHelp", En.tax_q_de_einkunfts_art_help()),
		(
			"taxQDeEinkunftsArtFreiberuflich",
			En.tax_q_de_einkunfts_art_freiberuflich(),
		),
		(
			"taxQDeEinkunftsArtGewerblich",
			En.tax_q_de_einkunfts_art_gewerblich(),
		),
		("taxQDePriorTurnover", En.tax_q_de_prior_turnover()),
		("taxQDePriorTurnoverHelp", En.tax_q_de_prior_turnover_help()),
	];
	assert_eq!(declared.len(), 100);
	let mut seen = std::collections::HashSet::new();
	for (key, text) in declared {
		assert!(seen.insert(key));
		assert!(!text.trim().is_empty());
		assert_eq!(catalog[key], text);
	}
	assert_eq!(
		seen.len(),
		catalog
			.as_object()
			.unwrap()
			.keys()
			.filter(|k| k.starts_with("taxQ") && k.as_bytes()[4].is_ascii_uppercase())
			.count()
	);
	assert!(catalog.get("taxQNowhereAtAll").is_none());
}

#[test]
fn every_universal_category_has_a_generated_label() {
	let catalog: serde_json::Value = serde_json::from_str(include_str!(
		"../../../../crates/messages/catalog/app_en.arb"
	))
	.unwrap();
	let categories = [
		(
			"universal.income.employment",
			"taxUniversalCategoryIncomeEmployment",
		),
		(
			"universal.income.self_employment",
			"taxUniversalCategoryIncomeSelfEmployment",
		),
		(
			"universal.income.interest",
			"taxUniversalCategoryIncomeInterest",
		),
		(
			"universal.income.dividends",
			"taxUniversalCategoryIncomeDividends",
		),
		("universal.income.rent", "taxUniversalCategoryIncomeRent"),
		(
			"universal.income.pension",
			"taxUniversalCategoryIncomePension",
		),
		(
			"universal.income.capital_gains_proceeds",
			"taxUniversalCategoryIncomeCapitalGainsProceeds",
		),
		(
			"universal.income.capital_gains_cost",
			"taxUniversalCategoryIncomeCapitalGainsCost",
		),
		(
			"universal.income.digital_asset_proceeds",
			"taxUniversalCategoryIncomeDigitalAssetProceeds",
		),
		(
			"universal.income.digital_asset_cost",
			"taxUniversalCategoryIncomeDigitalAssetCost",
		),
		(
			"universal.income.digital_asset_income",
			"taxUniversalCategoryIncomeDigitalAssetIncome",
		),
		("universal.income.other", "taxUniversalCategoryIncomeOther"),
		(
			"universal.expense.cost_of_goods",
			"taxUniversalCategoryExpenseCostOfGoods",
		),
		(
			"universal.expense.office",
			"taxUniversalCategoryExpenseOffice",
		),
		("universal.expense.rent", "taxUniversalCategoryExpenseRent"),
		(
			"universal.expense.utilities",
			"taxUniversalCategoryExpenseUtilities",
		),
		(
			"universal.expense.phone_and_internet",
			"taxUniversalCategoryExpensePhoneAndInternet",
		),
		(
			"universal.expense.software",
			"taxUniversalCategoryExpenseSoftware",
		),
		(
			"universal.expense.travel",
			"taxUniversalCategoryExpenseTravel",
		),
		(
			"universal.expense.vehicle",
			"taxUniversalCategoryExpenseVehicle",
		),
		(
			"universal.expense.meals",
			"taxUniversalCategoryExpenseMeals",
		),
		(
			"universal.expense.professional_fees",
			"taxUniversalCategoryExpenseProfessionalFees",
		),
		(
			"universal.expense.insurance",
			"taxUniversalCategoryExpenseInsurance",
		),
		(
			"universal.expense.equipment",
			"taxUniversalCategoryExpenseEquipment",
		),
		(
			"universal.expense.wages",
			"taxUniversalCategoryExpenseWages",
		),
		(
			"universal.expense.bank_fees",
			"taxUniversalCategoryExpenseBankFees",
		),
		(
			"universal.expense.marketing",
			"taxUniversalCategoryExpenseMarketing",
		),
		(
			"universal.expense.training",
			"taxUniversalCategoryExpenseTraining",
		),
		(
			"universal.expense.other",
			"taxUniversalCategoryExpenseOther",
		),
		(
			"universal.relief.pension",
			"taxUniversalCategoryReliefPension",
		),
		(
			"universal.relief.charitable",
			"taxUniversalCategoryReliefCharitable",
		),
		(
			"universal.relief.medical",
			"taxUniversalCategoryReliefMedical",
		),
		(
			"universal.relief.education",
			"taxUniversalCategoryReliefEducation",
		),
		(
			"universal.relief.childcare",
			"taxUniversalCategoryReliefChildcare",
		),
		(
			"universal.relief.mortgage_interest",
			"taxUniversalCategoryReliefMortgageInterest",
		),
		(
			"universal.relief.social_contributions",
			"taxUniversalCategoryReliefSocialContributions",
		),
		(
			"universal.tax.income_tax_withheld",
			"taxUniversalCategoryTaxIncomeTaxWithheld",
		),
		(
			"universal.tax.instalments",
			"taxUniversalCategoryTaxInstalments",
		),
		(
			"universal.tax.sales_tax_paid",
			"taxUniversalCategoryTaxSalesTaxPaid",
		),
		(
			"universal.tax.sales_tax_collected",
			"taxUniversalCategoryTaxSalesTaxCollected",
		),
		(
			"universal.out_of_scope.transfers",
			"taxUniversalCategoryOutOfScopeTransfers",
		),
		(
			"universal.out_of_scope.loans",
			"taxUniversalCategoryOutOfScopeLoans",
		),
		(
			"universal.out_of_scope.gifts_received",
			"taxUniversalCategoryOutOfScopeGiftsReceived",
		),
		(
			"universal.out_of_scope.owner_capital_and_drawings",
			"taxUniversalCategoryOutOfScopeOwnerCapitalAndDrawings",
		),
	];
	assert!(!categories.is_empty());
	for (code, key) in categories {
		let label = super::coding::category_label(code, "");
		assert!(!label.is_empty());
		assert_eq!(catalog[key], label);
	}
}

#[test]
fn transport_and_unrecognised_server_errors_use_the_control_fallback() {
	for problem_kind in [
		Error::Transport,
		Error::Server {
			status: 500,
			exception: None,
		},
	] {
		assert_eq!(
			problem(&SessionError::Request(problem_kind), "fallback"),
			"fallback"
		);
	}
}
