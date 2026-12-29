//! Tax profile editor; the entity owns its identity and accounting period.
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field;
use openbudget_money::Sign;
use crate::components::tax;
use crate::remember_keyed;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_api::Entity;
use openbudget_api::EntityKind;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Tax;
use crate::services::session;
use crate::services::tasks;
use crate::theme::BODY;
use crate::theme::DISPLAY;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct TaxProfile {
	pub entity_id: String,
}

#[derive(Clone, Default)]
pub struct Form {
	pub resident: Option<bool>,
	pub plan: Option<String>,
	pub associated: String,
	country: String,
	kind: &'static str,
	values: Value,
	inputs: std::collections::BTreeMap<&'static str, String>,
	linked: Option<String>,
	period: String,
	read_only: Option<&'static str>,
}

impl Form {
	fn new(entity: &Entity, raw: Option<&str>) -> Option<Self> {
		Self::build(
			entity.tax_country_code.clone()?,
			kind(entity),
			entity.fiscal_year_end_month,
			entity.fiscal_year_end_day,
			raw,
		)
	}
	pub fn from_json(
		company: bool,
		month: i32,
		day: i32,
		raw: Option<&str>,
	) -> Result<Self, &'static str> {
		Self::build(
			"GB".into(),
			if company { "company" } else { "individual" },
			month,
			day,
			raw,
		)
		.ok_or(En.tax_bad_profile())
	}
	fn build(
		country: String,
		kind: &'static str,
		month: i32,
		day: i32,
		raw: Option<&str>,
	) -> Option<Self> {
		chrono::NaiveDate::from_ymd_opt(2000, month.try_into().ok()?, day.try_into().ok()?)?;
		let mut values = match country.as_str() {
			"US" => {
				json!({"filingStatus":"single","homeOfficeMethod":"simplified","specifiedServiceTrade":false,"foreignEarnedIncomeExclusionMinor":0,"taxpayer65OrOlder":false,"spouse65OrOlder":false,"taxpayerHasSsn":true,"spouseHasSsn":true,"dependents":[]})
			}
			"DE" => {
				json!({"jointAssessment":false,"churchTax":false,"smallBusinessExemption":true,"einkunftsArt":"gewerblich","children":0,"spouseEmployed":false,"statutoryPensionMinor":0,"previousYearTurnoverMinor":0,"commuteKmOneWay":0,"commuteDays":0})
			}
			"NG" => {
				json!({"annualRentMinor":0,"smallCompanyCeiling":"ntaGazette","mneGroupMember":false})
			}
			"GB" => json!({"scottishTaxpayer":false}),
			_ => return None,
		};
		values["salesTaxRegistered"] = json!(false);
		if let Some(raw) = raw {
			let original = serde_json::from_str::<Map<String, Value>>(raw).ok()?;
			if original.get("jurisdiction").is_some_and(|j| j != &country) {
				return None;
			}
			values.as_object_mut()?.extend(original);
		}
		values["jurisdiction"] = json!(country);
		values["entityKind"] = json!(kind);
		if country == "GB" {
			if values["studentLoanPlan"] == "postgraduate" {
				values.as_object_mut()?.remove("studentLoanPlan");
				values["postgraduateLoan"] = json!(true);
			}
			for (key, n, default) in [
				("accountingPeriodEndMonth", month, 3),
				("accountingPeriodEndDay", day, 31),
			] {
				if n == default {
					values.as_object_mut()?.remove(key);
				} else {
					values[key] = json!(n);
				}
			}
		}
		if country == "US" && kind == "individual" {
			let deps = values["dependents"].as_array()?;
			let young = deps.iter().filter(|d| d["underSeventeen"] == true).count();
			let older = deps.len() - young;
			let ssn = !deps.is_empty() && deps.iter().all(|d| d["hasValidSsn"] == true);
			values["dependentsUnder17"] = json!(young);
			values["dependents17OrOlder"] = json!(older);
			values["dependentsHaveSsn"] = json!(ssn);
		}
		let mut form = Self {
			resident: values["taxResident"].as_bool(),
			plan: values["studentLoanPlan"].as_str().map(str::to_owned),
			associated: values["associatedCompanies"]
				.as_i64()
				.unwrap_or_default()
				.to_string(),
			country,
			kind,
			values,
			period: day_month(day, month),
			..Default::default()
		};
		for q in form.questions() {
			if q.options.is_empty() && q.key != "associatedCompanies" {
				let n = form.values[q.key].as_i64().unwrap_or_default();
				form.inputs.insert(
					q.key,
					if n == 0 {
						String::new()
					} else if q.money() {
						openbudget_money::format_minor_units(n, 2)
					} else {
						n.to_string()
					},
				);
			}
		}
		Some(form)
	}

	pub fn payload(&self, kind: &str) -> Result<String, &'static str> {
		let mut data = self.values.clone();
		data["taxResident"] = json!(self.resident);
		if self.country == "GB" {
			data["studentLoanPlan"] = json!(self.plan);
			if kind == "company" {
				data["associatedCompanies"] = json!(if self.associated.trim().is_empty() {
					0
				} else {
					number_field::whole(&self.associated)
						.filter(|n| (0..i64::MAX).contains(n))
						.ok_or(En.tax_profile_count_error())?
				});
			}
		}

		for (&key, value) in &self.inputs {
			let value = value.trim();
			let n = if value.is_empty() {
				0
			} else if key.ends_with("Minor") {
				number_field::amount(value, 2, false)
					.ok_or(En.tax_profile_amount_error())?
			} else {
				number_field::whole(value)
					.filter(|n| (0..i64::MAX).contains(n))
					.ok_or(En.tax_profile_count_error())?
			};
			data[key] = json!(n);
		}
		if self.country == "US" && kind == "individual" {
			let young = data["dependentsUnder17"].as_i64().unwrap_or_default();
			let older = data["dependents17OrOlder"].as_i64().unwrap_or_default();
			let count = young.saturating_add(older);
			if count > 1000 {
				return Err(En.tax_dependents_limit());
			}
			let ssn = data["dependentsHaveSsn"] == true;
			let stored = self.values["dependents"].as_array().unwrap();
			if count != stored.len() as i64
				|| young
					!= stored
						.iter()
						.filter(|d| d["underSeventeen"] == true)
						.count() as i64
				|| (!stored.is_empty() && ssn != stored.iter().all(|d| d["hasValidSsn"] == true))
			{
				data["dependents"] = Value::Array(
					(0..count)
						.map(|i| json!({"underSeventeen":i<young,"hasValidSsn":ssn}))
						.collect(),
				);
			}
			for key in [
				"dependentsUnder17",
				"dependents17OrOlder",
				"dependentsHaveSsn",
			] {
				data.as_object_mut().unwrap().remove(key);
			}
		}
		data.as_object_mut().unwrap().retain(|key, v| {
			!(v.is_null()
				|| key == "postgraduateLoan" && *v == false
				|| key == "associatedCompanies" && *v == 0)
		});
		Ok(data.to_string())
	}

	fn questions(&self) -> Vec<Question> {
		let individual = self.kind == "individual";
		let trader = self.kind == "soleTrader";
		let mut qs = vec![
			Question::guard(
				"taxResident",
				En.tax_q_common_tax_resident(),
				En.tax_q_common_tax_resident_help(),
			),
			Question::guard(
				"usPerson",
				En.tax_q_common_us_person(),
				En.tax_q_common_us_person_help(),
			),
			Question::flag(
				"salesTaxRegistered",
				En.tax_q_common_sales_tax_registered(),
				En.tax_q_common_sales_tax_registered_help(),
			),
		];
		match self.country.as_str() {
			"GB" => {
				qs.push(Question::flag(
					"scottishTaxpayer",
					En.tax_q_gb_scottish_taxpayer(),
					En.tax_q_gb_scottish_taxpayer_help(),
				));
				qs.push(Question::choice(
					"studentLoanPlan",
					En.tax_q_gb_student_loan_plan(),
					"",
					&[
						("", En.tax_q_gb_student_loan_plan_none()),
						("plan1", En.tax_q_gb_student_loan_plan_plan1()),
						("plan2", En.tax_q_gb_student_loan_plan_plan2()),
						("plan4", En.tax_q_gb_student_loan_plan_plan4()),
						("plan5", En.tax_q_gb_student_loan_plan_plan5()),
					],
				));
				qs.push(Question::flag(
					"postgraduateLoan",
					En.tax_q_gb_postgraduate_loan(),
					En.tax_q_gb_postgraduate_loan_help(),
				));
				if self.kind == "company" {
					qs.push(Question::input(
						"associatedCompanies",
						En.tax_q_gb_associated_companies(),
						En.tax_q_gb_associated_companies_help(),
					));
				}
			}
			"US" => {
				qs.push(Question::choice(
					"filingStatus",
					En.tax_q_us_filing_status(),
					"",
					&[
						("single", En.tax_q_us_filing_status_single()),
						(
							"marriedFilingJointly",
							En.tax_q_us_filing_status_married_filing_jointly(),
						),
						(
							"marriedFilingSeparately",
							En.tax_q_us_filing_status_married_filing_separately(),
						),
						(
							"headOfHousehold",
							En.tax_q_us_filing_status_head_of_household(),
						),
						(
							"qualifyingSurvivingSpouse",
							En.tax_q_us_filing_status_qualifying_surviving_spouse(),
						),
					],
				));
				if individual {
					qs.push(Question::flag(
						"taxpayerHasSsn",
						En.tax_q_us_taxpayer_has_ssn(),
						En.tax_q_us_taxpayer_has_ssn_help(),
					));
					qs.push(Question::flag(
						"taxpayer65OrOlder",
						En.tax_q_us_taxpayer65_or_older(),
						"",
					));
					if self.values["filingStatus"] == "marriedFilingJointly" {
						qs.push(Question::flag(
							"spouseHasSsn",
							En.tax_q_us_spouse_has_ssn(),
							En.tax_q_us_spouse_has_ssn_help(),
						));
						qs.push(Question::flag(
							"spouse65OrOlder",
							En.tax_q_us_spouse65_or_older(),
							"",
						));
					}
					qs.push(Question::input(
						"dependentsUnder17",
						En.tax_q_us_dependents_under17(),
						En.tax_q_us_dependents_under17_help(),
					));
					qs.push(Question::input(
						"dependents17OrOlder",
						En.tax_q_us_dependents17_or_older(),
						En.tax_q_us_dependents17_or_older_help(),
					));
					qs.push(Question::flag(
						"dependentsHaveSsn",
						En.tax_q_us_dependents_have_ssn(),
						En.tax_q_us_dependents_have_ssn_help(),
					));
					qs.push(Question::input(
						"foreignEarnedIncomeExclusionMinor",
						En.tax_q_us_foreign_earned_income_exclusion(),
						En.tax_q_us_foreign_earned_income_exclusion_help(),
					));
				} else if trader {
					qs.push(Question::flag(
						"specifiedServiceTrade",
						En.tax_q_us_specified_service_trade(),
						En.tax_q_us_specified_service_trade_help(),
					));
					qs.push(Question::choice(
						"homeOfficeMethod",
						En.tax_q_us_home_office_method(),
						"",
						&[
							("simplified", En.tax_q_us_home_office_method_simplified()),
							("regular", En.tax_q_us_home_office_method_regular()),
						],
					));
				}
			}
			"DE" => {
				qs.push(Question::flag(
					"jointAssessment",
					En.tax_q_de_joint_assessment(),
					En.tax_q_de_joint_assessment_help(),
				));
				if individual && self.values["jointAssessment"] == true {
					qs.push(Question::flag(
						"spouseEmployed",
						En.tax_q_de_spouse_employed(),
						En.tax_q_de_spouse_employed_help(),
					));
				}
				qs.push(Question::flag(
					"churchTax",
					En.tax_q_de_church_tax(),
					En.tax_q_de_church_tax_help(),
				));
				if self.values["churchTax"] == true {
					qs.push(Question::choice(
						"churchTaxState",
						En.tax_q_de_church_state(),
						En.tax_q_de_church_state_help(),
						&[
							("", En.tax_q_de_church_state_none()),
							(
								"badenWuerttemberg",
								En.tax_q_de_church_state_baden_wuerttemberg(),
							),
							("bayern", En.tax_q_de_church_state_bayern()),
							("berlin", En.tax_q_de_church_state_berlin()),
							("brandenburg", En.tax_q_de_church_state_brandenburg()),
							("bremen", En.tax_q_de_church_state_bremen()),
							("hamburg", En.tax_q_de_church_state_hamburg()),
							("hessen", En.tax_q_de_church_state_hessen()),
							(
								"mecklenburgVorpommern",
								En.tax_q_de_church_state_mecklenburg_vorpommern(),
							),
							("niedersachsen", En.tax_q_de_church_state_niedersachsen()),
							(
								"nordrheinWestfalen",
								En.tax_q_de_church_state_nordrhein_westfalen(),
							),
							("rheinlandPfalz", En.tax_q_de_church_state_rheinland_pfalz()),
							("saarland", En.tax_q_de_church_state_saarland()),
							("sachsen", En.tax_q_de_church_state_sachsen()),
							("sachsenAnhalt", En.tax_q_de_church_state_sachsen_anhalt()),
							(
								"schleswigHolstein",
								En.tax_q_de_church_state_schleswig_holstein(),
							),
							("thueringen", En.tax_q_de_church_state_thueringen()),
						],
					));
				}
				if individual {
					qs.push(Question::input(
						"children",
						En.tax_q_de_children(),
						En.tax_q_de_children_help(),
					));
					qs.push(Question::input(
						"statutoryPensionMinor",
						En.tax_q_de_statutory_pension(),
						En.tax_q_de_statutory_pension_help(),
					));
					qs.push(Question::input(
						"commuteKmOneWay",
						En.tax_q_de_commute_km(),
						En.tax_q_de_commute_km_help(),
					));
					qs.push(Question::input(
						"commuteDays",
						En.tax_q_de_commute_days(),
						En.tax_q_de_commute_days_help(),
					));
				} else {
					if trader {
						qs.push(Question::choice(
							"einkunftsArt",
							En.tax_q_de_einkunfts_art(),
							En.tax_q_de_einkunfts_art_help(),
							&[
								("gewerblich", En.tax_q_de_einkunfts_art_gewerblich()),
								("freiberuflich", En.tax_q_de_einkunfts_art_freiberuflich()),
							],
						));
					}
					qs.push(Question::input(
						"previousYearTurnoverMinor",
						En.tax_q_de_prior_turnover(),
						En.tax_q_de_prior_turnover_help(),
					));
				}
				qs.push(Question::flag(
					"smallBusinessExemption",
					En.tax_q_de_small_business_exemption(),
					En.tax_q_de_small_business_exemption_help(),
				));
			}
			"NG" => {
				qs.push(Question::input(
					"annualRentMinor",
					En.tax_q_ng_annual_rent(),
					En.tax_q_ng_annual_rent_help(),
				));
				qs.push(Question::choice(
					"smallCompanyCeiling",
					En.tax_q_ng_small_company_ceiling(),
					En.tax_q_ng_small_company_ceiling_help(),
					&[
						("ntaGazette", En.tax_q_ng_small_company_ceiling_gazette()),
						("ntaaIntended", En.tax_q_ng_small_company_ceiling_intended()),
					],
				));
				qs.push(Question::flag(
					"mneGroupMember",
					En.tax_q_ng_mne_group_member(),
					En.tax_q_ng_mne_group_member_help(),
				));
			}
			_ => {}
		}
		qs
	}
}

#[derive(Clone)]
struct Question {
	key: &'static str,
	label: &'static str,
	hint: &'static str,
	options: Vec<(Value, &'static str)>,
}
impl Question {
	fn input(key: &'static str, label: &'static str, hint: &'static str) -> Self {
		Self {
			key,
			label,
			hint,
			options: vec![],
		}
	}
	fn money(&self) -> bool {
		self.key.ends_with("Minor")
	}
	fn flag(key: &'static str, label: &'static str, hint: &'static str) -> Self {
		Self {
			options: vec![
				(json!(true), En.tax_profile_answer_yes()),
				(json!(false), En.tax_profile_answer_no()),
			],
			..Self::input(key, label, hint)
		}
	}
	fn guard(key: &'static str, label: &'static str, hint: &'static str) -> Self {
		let mut q = Self::flag(key, label, hint);
		q.options.push((Value::Null, En.tax_not_sure()));
		q
	}
	fn choice(
		key: &'static str,
		label: &'static str,
		hint: &'static str,
		options: &[(&str, &'static str)],
	) -> Self {
		Self {
			options: options
				.iter()
				.map(|(code, label)| {
					(
						if code.is_empty() {
							Value::Null
						} else {
							json!(code)
						},
						*label,
					)
				})
				.collect(),
			..Self::input(key, label, hint)
		}
	}
}

#[component]
pub fn Fields(form: RwSignal<Form>) -> Element {
	fields(form, RwSignal::new(String::new()))
}
fn fields(form: RwSignal<Form>, error: RwSignal<String>) -> Element {
	let initial = form.get_untracked();
	let (country, currency) = tax::country_and_currency(&initial.country);
	let mut view = View()
		.class("w-full gap-4")
		.child(Text(country).class(DISPLAY).class("text-xl"))
		.child(Text(match initial.kind {
			"company" => En.tax_as_company(),
			"soleTrader" => En.tax_as_trader(),
			_ => En.tax_as_individual(),
		}))
		.children(initial.read_only.map(|reason| Text(reason)));
	// The linked budget is shown here but cannot be chosen in the app yet.
	if initial.kind != "individual" {
		view = view
			.child(Text(En.tax_linked_budget()).class("font-semibold"))
			.child(Text(
				initial.linked.unwrap_or_else(|| En.tax_no_link().into()),
			))
			.child(Text(En.tax_link_limit()).class("text-sm"));
	}
	if initial.country == "GB" && initial.kind == "company" {
		view = view
			.child(Text(En.tax_q_gb_accounting_period_end()).class("font-semibold"))
			.child(Text(En.tax_period_end(&initial.period)))
			.child(Text(En.tax_year_end_limit()).class("text-sm"));
	}
	view.child(For(
		move || form.with(|f| vec![f.questions()]),
		|qs| qs.iter().map(|q| q.key).collect::<Vec<_>>(),
		move |qs| {
			View()
				.class("w-full gap-5")
				.children(qs.into_iter().map(move |q| {
					let key = q.key;
					let label = q.label;
					let money = q.money();
					let mut row = View()
						.test_id(format!("tax-field-{key}"))
						.class("w-full gap-1")
						.child(Text(label).class("w-full text-base font-semibold"))
						.children((!q.hint.is_empty()).then(|| {
							Text(q.hint)
								.class("w-full text-sm")
								.class(crate::theme::TEXT_INK_2)
						}));
					if q.options.is_empty() {
						if money {
							row = row.child(Text(currency).class("text-sm"));
						}
						let typed = move |f: &Form| {
							if key == "associatedCompanies" {
								f.associated.clone()
							} else {
								f.inputs[key].clone()
							}
						};
						if initial.read_only.is_some() {
							let value = form.with_untracked(typed);
							return row.child(Text(if value.is_empty() {
								"0".into()
							} else {
								value
							}));
						}
						// The rest of the page holds still while a number is
						// typed: only its own field is drawn again.
						row.child(Show(
							|| true,
							move || {
								let text = form.with(typed);
								let kind = if money {
									Kind::money(currency, Sign::Unsigned)
								} else {
									Kind::count()
								};
								let field = NumberField::of(&("tax-input", key), kind, &text, move |text| {
									error.set(String::new());
									form.update(|f| {
										if key == "associatedCompanies" {
											f.associated = text;
										} else {
											f.inputs.insert(key, text);
										}
									});
								})
								.test_id(format!("tax-input-{key}"));
								View()
									.class("gap-1")
									.child(field.cell(label, &text, "", None, |input| {
										input.class("text-base")
									}))
									.children(field.open_pad(label, &text, None))
							},
						))
					} else {
						let options = q.options;
						let name = if key == "taxResident" {
							En.tax_resident()
						} else if key == "studentLoanPlan" {
							En.tax_student_loan()
						} else {
							label
						};
						row.child(For(
							move || {
								form.with(|f| {
									vec![match key {
										"studentLoanPlan" => json!(f.plan),
										"taxResident" => json!(f.resident),
										_ => f.values[key].clone(),
									}]
								})
							},
							|v| v.to_string(),
							move |value| {
								calm_forms::choice_group(
									label,
									options.iter().map(|(v, title)| {
										let selected = *v == value
											|| (value.is_null()
												&& *v == false && key == "postgraduateLoan");
										let v = v.clone();
										calm_forms::choice_disabled(
											title,
											selected,
											initial.read_only.is_some(),
										)
										.aria_label(format!("{name}: {title}"))
										.test_id(format!("tax-answer-{key}-{v}"))
										.on_press(move || {
											if initial.read_only.is_none() {
												error.set(String::new());
												form.update(|f| match key {
													"studentLoanPlan" => {
														f.plan = v.as_str().map(str::to_owned)
													}
													"taxResident" => f.resident = v.as_bool(),
													_ => f.values[key] = v.clone(),
												});
											}
										})
									}),
								)
							},
						))
					}
				}))
		},
	))
	.child(Text(En.tax_disclaimer()).class("w-full text-sm"))
}
#[derive(Clone)]
enum State {
	Loading,
	Ready(Entity, Form),
	Unsupported,
	/// Nobody has said where the budget pays tax: Taxes asks first.
	Unanswered,
	Error,
}
/// Where saving stands. The form stays on screen through all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Save {
	Idle,
	Pending,
	Done,
}
fn current(nav: &Navigation, id: &str) -> bool {
	nav.current()
		== crate::routes::Route::TaxProfile(TaxProfile {
			entity_id: id.to_owned(),
		})
}
fn kind(entity: &Entity) -> &'static str {
	match entity.kind {
		EntityKind::Company => "company",
		EntityKind::SoleTrader => "soleTrader",
		EntityKind::Individual => "individual",
	}
}
/// Reads the entity and its profile. `saved` keeps what the server holds,
/// so the page can say when answers have changed since; before a profile
/// exists it holds the blank answers the page starts from.
fn load(
	session: session::Session,
	nav: Navigation,
	id: String,
	state: RwSignal<State>,
	form: RwSignal<Form>,
	saved: RwSignal<Option<String>>,
	request_generation: RwSignal<u64>,
) {
	let request_id = request_generation.get_untracked().wrapping_add(1);
	request_generation.set(request_id);
	state.set(State::Loading);
	let generation = session.generation();
	tasks::spawn(async move {
		let entity_id = id.clone();
		let result = session
			.request(move |client, token| {
				let id = entity_id.clone();
				async move {
					let entity = client.entity(&token, &id).await?;
					let Some(country) = entity.tax_country() else {
						return Ok(State::Unanswered);
					};
					if !tax::pack(country) {
						return Ok(State::Unsupported);
					}
					let profile = client.tax_profile(&token, &id).await?;
					let Some(data) =
						Form::new(&entity, profile.as_ref().map(|p| p.profile_json.as_str()))
					else {
						return Ok(State::Error);
					};
					Ok(State::Ready(entity, data))
				}
			})
			.await;
		let mut result = result.unwrap_or(State::Error);
		if let State::Ready(entity, data) = &mut result {
			data.read_only = tax::books(&session, entity).await.err();
			if let Some(link) = entity.linked_personal_entity_id.clone() {
				let linked = session
					.request(move |client, token| {
						let link = link.clone();
						async move { client.entity(&token, &link).await }
					})
					.await;
				data.linked = Some(
					linked
						.map(|e| e.name)
						.unwrap_or_else(|_| En.tax_link_hidden().into()),
				);
			}
		}
		if current(&nav, &id)
			&& session.generation() == generation
			&& request_generation.get() == request_id
		{
			if let State::Ready(ref entity, ref data) = result {
				form.set(data.clone());
				// A budget with no profile yet starts from the blank answers, so
				// an untouched page has nothing waiting to be saved.
				saved.set(data.payload(kind(entity)).ok());
			}
			state.set(result);
		}
	});
}
#[component]
pub fn Page(route: &TaxProfile, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if session.signed_out() {
		let nav = navigation.clone();
		return View()
			.child(Text(En.tax_profile_sign_in()))
			.child(SketchButton(En.tax_sign_in()).on_press(move || nav.replace(Login)));
	}
	let state = remember_keyed(&route.entity_id, || State::Loading);
	let form = remember_keyed(&route.entity_id, Form::default);
	let error = remember_keyed(&route.entity_id, String::new);
	let saving = remember_keyed(&route.entity_id, || Save::Idle);
	let saved = remember_keyed(&route.entity_id, || None::<String>);
	let request_generation = remember_keyed(&route.entity_id, || 0_u64);
	let init_session = session.clone();
	let init_nav = navigation.clone();
	let init_id = route.entity_id.clone();
	let _started = remember_keyed(&route.entity_id, move || {
		load(
			init_session,
			init_nav,
			init_id,
			state,
			form,
			saved,
			request_generation,
		);
		true
	});
	let render_nav = navigation.clone();
	let render_id = route.entity_id.clone();
	let render_session = session.clone();
	let content = For(
		move || vec![state.get()],
		|s| match s {
			State::Loading => 0,
			State::Ready(..) => 1,
			State::Unsupported => 2,
			State::Error => 3,
			State::Unanswered => 4,
		},
		move |current_state| match current_state {
			State::Loading => calm::status(En.tax_profile_loading()),
			State::Unsupported => Text(En.tax_no_pack()),
			State::Unanswered => Text(En.tax_no_country()),
			State::Error => {
				let s = render_session.clone();
				let nav = render_nav.clone();
				let id = render_id.clone();
				calm::error_retry(En.tax_profile_load_error(), move || {
					load(
						s.clone(),
						nav.clone(),
						id.clone(),
						state,
						form,
						saved,
						request_generation,
					)
				})
			}
			State::Ready(_, _) => fields(form, error),
		},
	);
	let footer_nav = navigation.clone();
	let footer_id = route.entity_id.clone();
	let footer = For(
		move || vec![matches!(state.get(), State::Ready(..))],
		|ready| *ready,
		move |ready| {
			let State::Ready(entity, _) = state.get_untracked() else {
				return View();
			};
			if !ready || form.with_untracked(|f| f.read_only.is_some()) {
				return View();
			}
			let nav = footer_nav.clone();
			let id = footer_id.clone();
			let s = session.clone();
			let entity_kind = kind(&entity);
			let country = entity.tax_country_code.unwrap_or_default();
			// What the bar says: saving, a problem, saved, or changes waiting.
			let words = move || {
				let problem = error.get();
				if !problem.is_empty() {
					return problem;
				}
				let changed = form.with(|data| data.payload(entity_kind).ok()) != saved.get();
				match saving.get() {
					Save::Pending => En.tax_saving().to_owned(),
					Save::Done if !changed => En.tax_saved().to_owned(),
					_ if changed => En.tax_unsaved().to_owned(),
					_ => String::new(),
				}
			};
			let save = SketchPrimary(En.tax_save())
				.class("w-full min-[600px]:w-auto min-[600px]:min-w-[10rem]")
				// Kept enabled so focus stays on it; a press while saving waits.
				.on_press(move || {
					if saving.get_untracked() == Save::Pending
						|| !matches!(state.get_untracked(), State::Ready(..))
					{
						return;
					}
					let data = form.get_untracked();
					let payload = match data.payload(entity_kind) {
						Ok(p) => p,
						Err(e) => {
							error.set(e.into());
							return;
						}
					};
					error.set(String::new());
					let request_id = request_generation.get_untracked().wrapping_add(1);
					request_generation.set(request_id);
					saving.set(Save::Pending);
					let nav = nav.clone();
					let id = id.clone();
					let session = s.clone();
					let generation = session.generation();
					let country = country.clone();
					tasks::spawn(async move {
						let entity_id = id.clone();
						let sent = payload.clone();
						let result = session
							.request(move |client, token| {
								let id = entity_id.clone();
								let payload = sent.clone();
								let country = country.clone();
								async move {
									client
										.save_tax_profile(
											&token,
											&id,
											&country,
											entity_kind,
											&payload,
										)
										.await
								}
							})
							.await;
						if !current(&nav, &id)
							|| session.generation() != generation
							|| request_generation.get() != request_id
						{
							return;
						}
						match result {
							Ok(_) => {
								saved.set(Some(payload));
								saving.set(Save::Done);
							}
							Err(e) => {
								error.set(
									tax::problem(
										&e,
										if tax::exception(&e)
											== Some(openbudget_api::ServerException::Validation)
										{
											En.tax_bad_profile()
										} else {
											En.tax_save_error()
										},
									)
									.into(),
								);
								saving.set(Save::Idle);
							}
						}
					});
				});
			View()
				.test_id("tax-profile-save")
				.class("relative w-full shrink-0 py-3")
				.class(crate::theme::BG_PAPER)
				.child(calm::rule(calm::Rule::Light).class("absolute top-0 left-0"))
				// The bar keeps to the form's column, so Save sits under it.
				.child(
					View()
						// Save sits under the form's left edge, where the eye
						// finishes the questions, with what it will do beside it.
						.class("w-full max-w-[36rem] gap-2 self-center min-[900px]:self-start min-[600px]:flex-row min-[600px]:items-center min-[600px]:gap-4")
						.class(crate::theme::GUTTER)
						.child(save)
						.child(
							Status(words)
								.class("w-full text-sm min-[600px]:w-auto min-[600px]:min-w-0 min-[600px]:shrink")
								.class(crate::theme::TEXT_INK_2),
						),
				)
		},
	);
	let wide = crate::navigation::full_sidebar_width();
	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(crate::theme::BG_PAPER)
		.child(
			ScrollView().class("min-h-0 min-w-0 flex-1").child(
				calm::column(if wide { "max-w-[64rem]" } else { "max-w-[36rem]" })
					.class("gap-4")
					.child(calm::page_head(
						Some(calm::back(
							navigation,
							En.tax_overview_title(),
							Tax {
								entity_id: route.entity_id.clone(),
							},
						)),
						calm::title_in(En.tax_profile_title(), crate::theme::ORANGE),
					))
					.child(
						View()
							.class("w-full flex-row items-start gap-8")
							.child(
								View()
									.class("w-full max-w-[36rem] gap-4")
									.child(
										Text(En.tax_profile_hint())
											.class("text-sm")
											.class(crate::theme::TEXT_INK_2),
									)
									.child(content),
							)
							.children(wide.then(what_it_changes)),
					),
			),
		)
		.child(footer)
}

/// A day and month as "31 Mar", the app's date style.
/// Beside the questions on a wide screen: what the answers are used for,
/// so each one reads as worth answering.
fn what_it_changes() -> Element {
	let point = |icon: crate::components::ledger_icons::Icon, hue: crate::theme::Hue, words: &str| {
		View()
			.class("w-full flex-row items-start gap-3")
			.child(
				View()
					.aria_hidden(true)
					.class("size-8 shrink-0 items-center justify-center rounded-lg")
					.class(leptoskit_skribble::ink::tone_class("bg", crate::theme::PAPER))
					.child(icon.draw("size-5", hue.pen)),
			)
			.child(Text(words.to_owned()).class("min-w-0 flex-1 text-sm"))
	};
	View().class("min-w-0 flex-1 basis-0 pt-1").child(crate::components::sketch::sticker(
		crate::theme::ORANGE,
		91,
		View()
			.class("w-full gap-3 p-5")
			.child(Heading(2, En.tax_profile_side_title()).class(crate::theme::DISPLAY).class("text-xl"))
			.child(point(
				crate::components::ledger_icons::Icon::Taxes,
				crate::theme::ORANGE,
				En.tax_profile_side_rules(),
			))
			.child(point(
				crate::components::ledger_icons::Icon::Recurring,
				crate::theme::SUN,
				En.tax_profile_side_dates(),
			))
			.child(point(
				crate::components::ledger_icons::Icon::Guide,
				crate::theme::SKY,
				En.tax_profile_side_guide(),
			))
			.child(
				Text(En.tax_profile_side_not_sure())
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
			),
	))
}

fn day_month(day: i32, month: i32) -> String {
	const MONTHS: [&str; 12] = [
		"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
	];
	let name = usize::try_from(month - 1)
		.ok()
		.and_then(|index| MONTHS.get(index));
	match name {
		Some(name) => format!("{day} {name}"),
		None => format!("{day}/{month}"),
	}
}

#[cfg(test)]
mod route_tests {
	use std::io::Read;
	use std::io::Write;
	use std::net::TcpListener;
	use std::time::Duration;

	use leptoskit::reactive::Owner;
	use leptoskit::remember::ScreenState;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use openbudget_api::Client;
	use openbudget_api::Environment;
	use serde_json::Value;
	use serde_json::json;

	use super::*;

	#[tokio::test(flavor = "current_thread")]
	async fn profiles_save_and_reload_through_route() {
		for kind in ["individual", "company"] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/api", listener.local_addr().unwrap());
			let worker = std::thread::spawn(move || {
				let mut saved = String::new();
				for index in 0..5 {
					let (mut socket, _) = listener.accept().unwrap();
					let mut bytes = Vec::new();
					let end = loop {
						let mut buf = [0; 4096];
						let n = socket.read(&mut buf).unwrap();
						assert!(n > 0);
						bytes.extend_from_slice(&buf[..n]);
						if let Some(pos) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
							let end = pos + 4;
							let headers = String::from_utf8_lossy(&bytes[..end]);
							let length: usize = headers
								.lines()
								.find_map(|line| {
									let (name, value) = line.split_once(':')?;
									name.eq_ignore_ascii_case("content-length")
										.then(|| value.trim().parse().unwrap())
								})
								.unwrap();
							if bytes.len() >= end + length {
								break end;
							}
						}
					};
					let request = String::from_utf8_lossy(&bytes[..end]);
					let data: Value = serde_json::from_slice(&bytes[end..]).unwrap();
					assert_eq!(data["entityId"], "id");
					assert!(
						request
							.to_ascii_lowercase()
							.contains("authorization: bearer token")
					);
					let response = match index {
						0 | 3 => {
							assert!(request.starts_with("POST /api/entity/get "));
							json!({"id":"id","ownerId":"user","name":"Test","kind":kind,"countryCode":"GB","taxCountryCode":"GB","baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope","fiscalYearEndMonth":12,"fiscalYearEndDay":31,"includeInNetWorth":true,"sortOrder":0,"createdAt":"now","updatedAt":"now"})
						}
						1 => {
							assert!(request.starts_with("POST /api/tax/getProfile "));
							Value::Null
						}
						2 => {
							assert!(request.starts_with("POST /api/tax/saveProfile "));
							assert_eq!(data["entityKind"], kind);
							saved = data["profileJson"].as_str().unwrap().to_owned();
							let profile: Value = serde_json::from_str(&saved).unwrap();
							assert_eq!(profile["taxResident"], true);
							json!({"entityId":"id", "profileJson":saved})
						}
						_ => {
							assert!(request.starts_with("POST /api/tax/getProfile "));
							json!({"entityId":"id", "profileJson":saved})
						}
					};
					let response = response.to_string();
					write!(
						socket,
						"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
						response.len(),
						response
					)
					.unwrap();
				}
			});
			tokio::task::LocalSet::new()
				.run_until(async {
					let session = session::Session::new(
						Client::new_json(Environment::Dev, Some(&url)).unwrap(),
					);
					session.sign_in(
						serde_json::from_value(
							json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
						)
						.unwrap(),
					);
					for reload in [false, true] {
						let owner = Owner::new();
						let screen = owner.with(ScreenState::new);
						let route = TaxProfile {
							entity_id: "id".into(),
						};
						let nav = Navigation::new(crate::routes::Route::TaxProfile(route.clone()));
						let session = session.clone();
						let mut tester = WidgetTester::new(
							move || {
								owner.with(|| {
									screen.provide();
									session::install(Ok(session.clone()));
									screen.build(|| nav.render())
								})
							},
							390.0,
							1800.0,
						)
						.unwrap();
						let expected = if reload {
							"Tax resident: Yes, selected"
						} else {
							"Tax resident: Not sure, selected"
						};
						for _ in 0..200 {
							tokio::time::sleep(Duration::from_millis(10)).await;
							tester.pump();
							if tester.find(&Finder::label(expected)).is_ok() {
								break;
							}
						}
						assert_eq!(
							tester
								.find(&Finder::label(expected))
								.unwrap()
								.props
								.aria()
								.checked,
							Some(true.into())
						);
						if !reload {
							tester.tap(&Finder::label("Tax resident: Yes")).unwrap();
							tester.tap(&Finder::text("Save")).unwrap();
							for _ in 0..200 {
								tokio::time::sleep(Duration::from_millis(10)).await;
								tester.pump();
								if tester
									.query_by_text("Tax profile saved.")
									.unwrap()
									.is_some()
								{
									break;
								}
							}
							tester.get_by_text("Tax profile saved.").unwrap();
						}
					}
				})
				.await;
			worker.join().unwrap();
		}
	}
}
