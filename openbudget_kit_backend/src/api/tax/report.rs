//! The tax report for one year, and the deadlines ahead.
//!
//! A report reads one consistent snapshot: the entity, the books linked to
//! it, their profiles, their coded lines and the exchange rates.

use std::collections::HashMap;

use chrono::Duration;
use chrono::NaiveDate;
use openbudget_core::tax::model::EntityKind;
use openbudget_core::tax::model::TaxDeadline;
use openbudget_core::tax::model::TaxEntry;
use openbudget_core::tax::model::TaxJurisdiction;
use openbudget_core::tax::model::TaxOpportunity;
use openbudget_core::tax::model::TaxReport;
use openbudget_core::tax::model::TaxRuleSet;
use openbudget_core::tax::model::TaxYear;
use openbudget_core::tax::pack::TaxInput;
use openbudget_core::tax::pack::TaxRulePack;
use openbudget_core::tax::pack::sort_tax_deadlines;
use openbudget_core::tax::universal::is_universal_category_code;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Tx;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::Result;
use super::TaxEnv;
use super::User;
use super::entity_id;
use super::entity_kind;
use super::entity_today;
use super::fx;
use super::lines;
use super::midnight;
use super::optional_start_year;
use super::profile;
use super::require_jurisdiction;
use super::rules_unavailable;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

const CONVERSION_ASSUMPTION: &str =
	"Amounts in other currencies were converted at the exchange rate on each transaction date.";

/// How far ahead the deadline list looks.
const DEADLINE_HORIZON_DAYS: i64 = 366;

pub(super) fn day(date: NaiveDate) -> String {
	midnight(date).to_rfc3339()
}

pub(super) async fn get(
	state: &BackendState,
	env: &TaxEnv,
	user: User,
	v: &Value,
) -> Result<Value> {
	let id = entity_id(v)?;
	let start_year = optional_start_year(v)?;
	state.require_entity(user, id, RoleLevel::Viewer).await?;
	let tx = state.db.begin_serializable().await?;
	let built = build(&tx, env, id, start_year).await;
	tx.commit().await?;
	match built? {
		Ok(view) => Ok(view),
		Err(missing) => Err(fx::backfill_and_fail(state, &missing)),
	}
}

/// Everything a year's computation reads, inside one snapshot.
pub(super) struct Snapshot {
	pub entity: Entity,
	pub jurisdiction: TaxJurisdiction,
	pub pack: std::sync::Arc<dyn TaxRulePack>,
	pub year: TaxYear,
	pub main: profile::Stored,
	pub included_linked: Vec<Entity>,
	pub profiles: HashMap<Id<Entity>, profile::Stored>,
	pub lines: HashMap<Id<Entity>, Vec<lines::SourceLine>>,
}

/// Reads the entity, its linked books, profiles and lines for the year.
pub(super) async fn snapshot(
	tx: &Tx,
	env: &TaxEnv,
	id: Id<Entity>,
	start_year: Option<i32>,
) -> Result<Snapshot> {
	let entity = Entity::query()
		.filter(|e| e.id.eq(id))
		.first(tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Budget not found."))?;
	let jurisdiction = require_jurisdiction(&entity)?;
	let pack = env.pack(jurisdiction);
	let linked = linked_entities(tx, &entity).await?;
	// The report carries the linked books' figures: an outside caller needs
	// each of them in reach too.
	if linked.iter().any(|e| !crate::api::state::budget_granted(e.id)) {
		return Err(crate::api::state::outside_reach());
	}
	let mut all = vec![&entity];
	all.extend(linked.iter());
	let mut profiles = profile::load_many(tx, &all).await?;
	let Some(main) = profiles.remove(&entity.id) else {
		return Err(ApiError::not_found("Tax profile not found for this entity"));
	};
	let year = resolve_year(pack.as_ref(), &entity, env, start_year)?;
	let included_linked = linked
		.into_iter()
		.filter(|e| profiles.contains_key(&e.id))
		.collect::<Vec<_>>();
	let mut ids = vec![entity.id];
	ids.extend(included_linked.iter().map(|e| e.id));
	let lines = lines::load(tx, &ids, year.start, year.end).await?;
	Ok(Snapshot {
		entity,
		jurisdiction,
		pack,
		year,
		main,
		included_linked,
		profiles,
		lines,
	})
}

/// The report view, or the conversions no stored rate can price.
async fn build(
	tx: &Tx,
	env: &TaxEnv,
	id: Id<Entity>,
	start_year: Option<i32>,
) -> Result<std::result::Result<Value, Vec<fx::Request>>> {
	let s = snapshot(tx, env, id, start_year).await?;
	let target = s.jurisdiction.currency_code();
	let all = s.lines.values().flatten().collect::<Vec<_>>();
	let requests = lines::requests(&all, s.year.start, s.year.end, target);
	let rates = fx::Rates::load(tx, &requests).await?;
	let missing = rates.missing(&requests)?;
	if !missing.is_empty() {
		return Ok(Err(missing));
	}
	let none = vec![];
	let built_for = |entity: &Entity| {
		lines::build(
			s.lines.get(&entity.id).unwrap_or(&none),
			s.year.start,
			s.year.end,
			&rates,
			target,
		)
	};
	let main_built = built_for(&s.entity)?;
	let mut uncategorized = main_built.uncategorized_count;
	let mut converted = main_built.converted_count;
	let mut unmapped = 0;
	let mut linked_inputs = vec![];
	for linked in &s.included_linked {
		let built = built_for(linked)?;
		linked_inputs.push(TaxInput {
			profile: s.profiles[&linked.id].profile.clone(),
			year: s.year.clone(),
			entries: map_universal(
				built.entries,
				s.pack.as_ref(),
				entity_kind(linked)?,
				&mut unmapped,
			),
			linked: vec![],
		});
		uncategorized += built.uncategorized_count;
		converted += built.converted_count;
	}
	let input = TaxInput {
		profile: s.main.profile.clone(),
		year: s.year.clone(),
		entries: map_universal(
			main_built.entries,
			s.pack.as_ref(),
			entity_kind(&s.entity)?,
			&mut unmapped,
		),
		linked: linked_inputs,
	};
	let report = s
		.pack
		.report(&input)
		.map_err(|e| rules_unavailable(e.to_string()))?;
	let opportunities = s.pack.opportunities(&input, &report);
	let rule_set = s
		.pack
		.rule_set(input.year.start_year)
		.map_err(|e| rules_unavailable(e.to_string()))?;
	let mut out = view(
		&report,
		&opportunities,
		&rule_set,
		uncategorized,
		converted,
		unmapped,
	);
	super::note_other_countries(tx, &s.entity, &mut out).await?;
	Ok(Ok(out))
}

fn resolve_year(
	pack: &dyn TaxRulePack,
	entity: &Entity,
	env: &TaxEnv,
	start_year: Option<i32>,
) -> Result<TaxYear> {
	match start_year {
		Some(year) => pack
			.tax_year(year)
			.map_err(|e| rules_unavailable(e.to_string())),
		None => Ok(pack.tax_year_for(entity_today(entity, env.now())?)),
	}
}

/// The books reported with `main`: a person's sole-trader businesses, or a
/// company's director. A sole trader reports alone.
async fn linked_entities(tx: &Tx, main: &Entity) -> Result<Vec<Entity>> {
	match entity_kind(main)? {
		EntityKind::Individual => {
			let mut rows = Entity::query()
				.filter(|e| {
					e.owner_id.eq(main.owner_id)
						& e.kind.eq(EntityKind::SoleTrader.name().to_owned())
						& e.linked_personal_entity_id.eq(Some(main.id))
						& e.country_code.eq(main.country_code.clone())
				})
				.all(tx)
				.await?;
			rows.sort_by_key(|e| e.id.uuid());
			Ok(rows)
		}
		EntityKind::Company => {
			let Some(linked_id) = main.linked_personal_entity_id else {
				return Ok(vec![]);
			};
			let linked = Entity::query()
				.filter(|e| e.id.eq(linked_id))
				.first(tx)
				.await?
				.ok_or_else(|| {
					ApiError::validation("The linked personal entity no longer exists.")
				})?;
			if linked.owner_id != main.owner_id {
				return Err(ApiError::validation(
					"The linked personal entity must belong to the same owner.",
				));
			}
			if linked.kind != EntityKind::Individual.name() {
				return Err(ApiError::validation(
					"The linked entity must be a personal entity.",
				));
			}
			if linked.country_code != main.country_code {
				return Err(ApiError::validation(
					"The linked personal entity must be in the same country.",
				));
			}
			Ok(vec![linked])
		}
		EntityKind::SoleTrader => Ok(vec![]),
	}
}

/// Universal codes become the pack's return boxes; a code with no box is
/// counted as uncategorised.
pub(super) fn map_universal(
	entries: Vec<TaxEntry>,
	pack: &dyn TaxRulePack,
	kind: EntityKind,
	unmapped: &mut i64,
) -> Vec<TaxEntry> {
	let mut mapped = Vec::with_capacity(entries.len());
	for mut entry in entries {
		if !is_universal_category_code(&entry.category_code) {
			mapped.push(entry);
			continue;
		}
		match pack.map_universal_category(&entry.category_code, kind) {
			None => *unmapped += 1,
			Some(code) => {
				entry.category_code = code;
				mapped.push(entry);
			}
		}
	}
	mapped
}

fn unmapped_caveat(count: i64, jurisdiction: TaxJurisdiction) -> String {
	let entries = if count == 1 { "entry" } else { "entries" };
	format!(
		"Caveat: {count} tagged {entries} use universal tax categories with no {} return box, so they are counted as uncategorised.",
		jurisdiction.country_code()
	)
}

pub(super) fn view(
	report: &TaxReport,
	opportunities: &[TaxOpportunity],
	rule_set: &TaxRuleSet,
	uncategorized: i64,
	converted: i64,
	unmapped: i64,
) -> Value {
	let mut assumptions = report.assumptions.clone();
	if converted > 0 {
		assumptions.push(CONVERSION_ASSUMPTION.into());
	}
	if unmapped > 0 {
		assumptions.push(unmapped_caveat(unmapped, report.year.jurisdiction));
	}
	// Figures quoted by a line, once each, in first-quoted order.
	let mut quoted: Vec<&str> = vec![];
	for line in &report.lines {
		if let Some(id) = line.figure_id.as_deref()
			&& !quoted.contains(&id)
		{
			quoted.push(id);
		}
	}
	let figures = quoted
		.iter()
		.filter_map(|id| rule_set.figures.get(*id))
		.map(|f| {
			json!({
				"id": f.id,
				"value": f.value,
				"unit": f.unit.name(),
				"grade": f.grade.name(),
				"verifiedOn": day(f.verified_on),
				"source": f.source,
			})
		})
		.collect::<Vec<_>>();
	let coverage = report
		.coverage
		.iter()
		.map(|(section, coverage)| (section.name().to_owned(), json!(coverage.name())))
		.collect::<Map<_, _>>();
	json!({
		"jurisdiction": report.year.jurisdiction.country_code(),
		"startYear": report.year.start_year,
		"yearLabel": report.year.label,
		"yearStart": day(report.year.start),
		"yearEnd": day(report.year.end),
		"entityKind": report.entity_kind.name(),
		"currencyCode": report.currency_code(),
		"lines": report.lines.iter().map(|l| json!({
			"label": l.label,
			"amountMinor": l.amount_minor,
			"code": l.code,
			"reportReference": l.report_reference,
			"entryCount": l.entry_count,
			"figureId": l.figure_id,
		})).collect::<Vec<_>>(),
		"liabilities": report.liabilities.iter().map(|l| json!({
			"label": l.label,
			"amountMinor": l.amount_minor,
			"bands": l.bands.iter().map(|b| json!({
				"label": b.label,
				"baseMinor": b.base_minor,
				"rateBasisPoints": b.rate_basis_points,
				"taxMinor": b.tax_minor,
			})).collect::<Vec<_>>(),
		})).collect::<Vec<_>>(),
		"totalLiabilityMinor": report.total_liability_minor(),
		"alreadyPaidMinor": report.already_paid_minor,
		"balanceDueMinor": report.balance_due_minor(),
		"assumptions": assumptions,
		"sources": report.sources,
		"caveats": report.caveats.iter().map(|c| json!({
			"id": c.id,
			"text": c.text,
			"grade": c.grade.name(),
			"sections": c.sections.iter().map(|s| s.name()).collect::<Vec<_>>(),
			"keys": c.keys.iter().collect::<Vec<_>>(),
			"recheckBy": day(c.recheck_by),
			"announced": c.announced,
		})).collect::<Vec<_>>(),
		"figures": figures,
		"rulesVerifiedOn": day(report.rules_verified_on),
		"rulesVersion": report.rules_version,
		"maturity": report.maturity.name(),
		"coverage": coverage,
		"uncategorizedCount": report.uncategorized_count + uncategorized + unmapped,
		"convertedEntryCount": converted,
		"opportunities": opportunities.iter().map(|o| json!({
			"id": o.id,
			"title": o.title,
			"explanation": o.explanation,
			"estimatedSavingMinor": o.estimated_saving_minor,
			"deadline": o.deadline.map(day),
			"source": o.source,
			"ruleYear": o.rule_year,
			"grade": o.grade.name(),
			"announced": o.announced,
			"signpostOnly": o.signpost_only,
			"needsEvidence": o.needs_evidence,
			"assumptions": o.assumptions,
		})).collect::<Vec<_>>(),
	})
}

pub(super) async fn deadlines(
	state: &BackendState,
	env: &TaxEnv,
	user: User,
	v: &Value,
) -> Result<Value> {
	let id = entity_id(v)?;
	let (entity, _) = state.require_entity(user, id, RoleLevel::Viewer).await?;
	let Some(jurisdiction) = super::jurisdiction_of(&entity) else {
		return Ok(json!([]));
	};
	let pack = env.pack(jurisdiction);
	let profile = match profile::load(&state.db, &entity).await? {
		Some(stored) => stored.profile,
		None => profile::parse_canonical(&entity, "{}")?,
	};
	let today = entity_today(&entity, env.now())?;
	let horizon = today + Duration::days(DEADLINE_HORIZON_DAYS);
	let mut upcoming = vec![];
	for start_year in pack.supported_start_years() {
		let year = pack
			.tax_year(start_year)
			.map_err(|e| rules_unavailable(e.to_string()))?;
		for deadline in pack
			.deadlines(&year, &profile)
			.map_err(|e| rules_unavailable(e.to_string()))?
		{
			if deadline.due_date >= today && deadline.due_date <= horizon {
				upcoming.push(deadline);
			}
		}
	}
	Ok(Value::Array(
		sort_tax_deadlines(upcoming)
			.iter()
			.map(|d| deadline_view(d, today))
			.collect(),
	))
}

fn deadline_view(d: &TaxDeadline, today: NaiveDate) -> Value {
	json!({
		"id": d.id,
		"title": d.title,
		"kind": d.kind.name(),
		"dueDate": day(d.due_date),
		"daysLeft": d.days_left(today),
		"periodStart": day(d.period_start),
		"periodEnd": day(d.period_end),
		"periodLabel": d.period_label,
		"source": d.source,
		"citation": d.citation,
		"grade": d.grade.name(),
		"dependsOnProfile": d.depends_on_profile,
		"note": d.note,
		"rolledFrom": d.rolled_from.map(day),
	})
}
