//! The year's tax evidence: coded totals, sales tax by rate and quarter,
//! wallet disposals and the exchange rates used.
//!
//! Unlike a report, a summary needs no profile and works for any country:
//! one without a rule pack is summarised against the universal catalogue
//! over the country's individual tax year or the entity's fiscal year.

use std::collections::BTreeMap;
use std::collections::HashMap;

use chrono::DateTime;
use chrono::Datelike;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use openbudget_core::tax::countries::IndividualTaxYear;
use openbudget_core::tax::countries::country;
use openbudget_core::tax::model::EntityKind;
use openbudget_core::tax::model::TaxCategory;
use openbudget_core::tax::model::TaxCategoryKind;
use openbudget_core::tax::model::TaxEntry;
use openbudget_core::tax::model::utc_date;
use openbudget_core::tax::pack::TaxRulePack;
use openbudget_core::tax::universal::universal_categories_for;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Tx;
use openbudget_db::Wallet;
use openbudget_db::WalletTransaction;
use serde_json::Value;
use serde_json::json;

use super::Result;
use super::TaxEnv;
use super::User;
use super::entity_id;
use super::entity_kind;
use super::entity_today;
use super::fx;
use super::jurisdiction_of;
use super::lines;
use super::optional_start_year;
use super::report::day;
use super::report::map_universal;
use super::rules_unavailable;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

pub(super) const DISCLAIMER_KEY: &str = "taxSummaryDisclaimer";
const WALLET_METHOD: &str = "fifo";
const WALLET_METHOD_CAVEAT: &str = "Wallet figures are FIFO estimates on stored wallet valuations, not a tax disposal computation; your jurisdiction's cost-basis and matching rules may differ.";

/// The period a summary covers: `[start, end)`.
#[derive(Clone, Debug)]
pub(super) struct Period {
	pub start_year: i32,
	pub start: NaiveDate,
	pub end: NaiveDate,
	pub label: String,
}

/// A summary plus what an export needs to list each entry's source line.
pub(super) struct Computation {
	pub view: Value,
	pub period: Period,
	pub currency_code: String,
	pub entries: Vec<TaxEntry>,
	pub source_lines: HashMap<String, lines::SourceLine>,
	pub quotes: HashMap<String, fx::Quote>,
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
	Ok(compute(state, env, id, start_year).await?.view)
}

/// Builds the summary in one snapshot. Access is the caller's to check.
pub(super) async fn compute(
	state: &BackendState,
	env: &TaxEnv,
	id: Id<Entity>,
	start_year: Option<i32>,
) -> Result<Computation> {
	let tx = state.db.begin_serializable().await?;
	let built = build(&tx, env, id, start_year).await;
	tx.commit().await?;
	match built? {
		Ok(computation) => Ok(computation),
		Err(missing) => Err(fx::backfill_and_fail(state, &missing)),
	}
}

async fn build(
	tx: &Tx,
	env: &TaxEnv,
	id: Id<Entity>,
	start_year: Option<i32>,
) -> Result<std::result::Result<Computation, Vec<fx::Request>>> {
	let entity = Entity::query()
		.filter(|e| e.id.eq(id))
		.first(tx)
		.await?
		.ok_or_else(|| ApiError::not_found("Budget not found."))?;
	let kind = entity_kind(&entity)?;
	let pack = jurisdiction_of(&entity).map(|j| env.pack(j));
	let currency_code = match &pack {
		Some(pack) => pack.jurisdiction().currency_code().to_owned(),
		None => entity.base_currency_code.clone(),
	};
	let now = env.now();
	let period = resolve_period(&entity, kind, pack.as_deref(), start_year, now)?;
	let mut grouped = lines::load(tx, &[entity.id], period.start, period.end).await?;
	let source = grouped.remove(&entity.id).unwrap_or_default();
	let refs = source.iter().collect::<Vec<_>>();
	let requests = lines::requests(&refs, period.start, period.end, &currency_code);
	let rates = fx::Rates::load(tx, &requests).await?;
	let missing = rates.missing(&requests)?;
	if !missing.is_empty() {
		return Ok(Err(missing));
	}
	let built = lines::build(&source, period.start, period.end, &rates, &currency_code)?;
	let mut notes: BTreeMap<(String, String, NaiveDate, &'static str), FxNote> = BTreeMap::new();
	let mut quotes = HashMap::new();
	for (entry, request) in built.entries.iter().zip(&requests) {
		if request.is_identity() {
			continue;
		}
		let quote = rates
			.quote(request, now)
			.ok_or_else(|| ApiError::internal("A checked exchange rate vanished while grouping"))?;
		if let Some(source_id) = &entry.source_id {
			quotes.insert(source_id.clone(), quote.clone());
		}
		let note = notes
			.entry((
				request.from.clone(),
				quote.rate.clone(),
				quote.rate_date,
				quote.source,
			))
			.or_insert_with(|| FxNote {
				currency_code: request.from.clone(),
				quote: quote.clone(),
				line_count: 0,
				converted_minor: 0,
			});
		note.line_count += 1;
		note.converted_minor += entry.amount_minor;
	}
	let mut unmapped = 0;
	let entries = match &pack {
		Some(pack) => map_universal(built.entries, pack.as_ref(), kind, &mut unmapped),
		None => built.entries,
	};
	let wallets = wallet_views(tx, &entity, &period).await?;
	let mut view = to_view(
		&entity,
		kind,
		&entries,
		pack.as_deref(),
		&period,
		now,
		&currency_code,
		built.uncategorized_count + unmapped,
		notes.into_values().collect(),
		wallets,
	)?;
	super::note_other_countries(tx, &entity, &mut view).await?;
	Ok(Ok(Computation {
		view,
		period,
		currency_code,
		entries,
		source_lines: source.into_iter().map(|l| (l.id.to_string(), l)).collect(),
		quotes,
	}))
}

/// The pack's tax year, else the country's individual year, else the
/// entity's fiscal year, which is all there is until someone has said which
/// country.
pub(super) fn resolve_period(
	entity: &Entity,
	kind: EntityKind,
	pack: Option<&dyn TaxRulePack>,
	start_year: Option<i32>,
	now: DateTime<Utc>,
) -> Result<Period> {
	if let Some(pack) = pack {
		let year = match start_year {
			Some(year) => pack
				.tax_year(year)
				.map_err(|e| rules_unavailable(e.to_string()))?,
			None => pack.tax_year_for(entity_today(entity, now)?),
		};
		return Ok(Period {
			start_year: year.start_year,
			start: year.start,
			end: year.end,
			label: year.label,
		});
	}
	let individual = if kind == EntityKind::Company {
		None
	} else {
		entity.tax_country().and_then(country).and_then(|c| c.individual_tax_year)
	};
	if let Some(year) = individual {
		let resolved = start_year.unwrap_or_else(|| year_containing(now, year));
		let start = civil(resolved, year.start_month, year.start_day);
		let end = civil(resolved + 1, year.start_month, year.start_day);
		return Ok(Period {
			start_year: resolved,
			start,
			end,
			label: year_label(start, end, resolved),
		});
	}
	let end_month = entity.fiscal_year_end_month as u32;
	let end_day = entity.fiscal_year_end_day as u32;
	let end_year = match start_year {
		Some(year) if end_month == 12 && end_day == 31 => year,
		Some(year) => year + 1,
		None => {
			let today = entity_today(entity, now)?;
			if today > fiscal_year_end(today.year(), end_month, end_day) {
				today.year() + 1
			} else {
				today.year()
			}
		}
	};
	let start = fiscal_year_end(end_year - 1, end_month, end_day) + Duration::days(1);
	let end = fiscal_year_end(end_year, end_month, end_day) + Duration::days(1);
	Ok(Period {
		start_year: start.year(),
		start,
		end,
		label: year_label(start, end, start.year()),
	})
}

fn civil(year: i32, month: u32, day: u32) -> NaiveDate {
	utc_date(year, month as i32, day as i32)
}

/// The start year of the individual tax year containing `now`, read as a
/// UTC calendar day as the earlier server did.
fn year_containing(now: DateTime<Utc>, year: IndividualTaxYear) -> i32 {
	let today = now.date_naive();
	if today >= civil(today.year(), year.start_month, year.start_day) {
		today.year()
	} else {
		today.year() - 1
	}
}

fn fiscal_year_end(year: i32, month: u32, day: u32) -> NaiveDate {
	let last = utc_date(year, month as i32 + 1, 0).day();
	civil(year, month, day.min(last))
}

fn year_label(start: NaiveDate, end: NaiveDate, start_year: i32) -> String {
	if start.month() == 1
		&& start.day() == 1
		&& end.month() == 1
		&& end.day() == 1
		&& end.year() == start_year + 1
	{
		return start_year.to_string();
	}
	format!("{start_year}/{:02}", (start_year + 1).rem_euclid(100))
}

struct FxNote {
	currency_code: String,
	quote: fx::Quote,
	line_count: i64,
	converted_minor: i64,
}

#[derive(Default)]
struct Bucket {
	totals: HashMap<String, (i64, i64)>,
}

impl Bucket {
	fn add(&mut self, code: &str, amount: i64) {
		let total = self.totals.entry(code.to_owned()).or_default();
		total.0 += amount;
		total.1 += 1;
	}
}

#[derive(Default, Clone, Copy)]
struct SalesTax {
	collected: i64,
	paid: i64,
}

#[allow(clippy::too_many_arguments)]
fn to_view(
	entity: &Entity,
	kind: EntityKind,
	entries: &[TaxEntry],
	pack: Option<&dyn TaxRulePack>,
	period: &Period,
	generated_at: DateTime<Utc>,
	currency_code: &str,
	uncategorised: i64,
	mut notes: Vec<FxNote>,
	wallets: Vec<Value>,
) -> Result<Value> {
	let catalogue: Vec<TaxCategory> = match pack {
		Some(pack) => pack.categories_for(kind),
		None => universal_categories_for(kind),
	};
	let mut kind_by_code = HashMap::new();
	let mut label_by_code = HashMap::new();
	let mut order = HashMap::new();
	for (index, category) in catalogue.iter().enumerate() {
		kind_by_code.insert(category.code, category.kind);
		label_by_code.insert(category.code, category.label);
		order.insert(category.code, index);
	}
	let mut uncategorized = uncategorised;
	let (mut income, mut expense, mut relief, mut tax_paid) = (
		Bucket::default(),
		Bucket::default(),
		Bucket::default(),
		Bucket::default(),
	);
	let mut by_rate: BTreeMap<Option<i64>, SalesTax> = BTreeMap::new();
	let mut quarters = [SalesTax::default(); 4];
	let (mut collected_total, mut paid_total) = (0, 0);
	let mut record = |entry: &TaxEntry, collected: i64, paid: i64, rate: Option<i64>| {
		if collected == 0 && paid == 0 {
			return 0;
		}
		let bucket = by_rate.entry(rate).or_default();
		bucket.collected += collected;
		bucket.paid += paid;
		let quarter = &mut quarters[quarter_index(entry.date, period.start)];
		quarter.collected += collected;
		quarter.paid += paid;
		collected + paid
	};
	for entry in entries {
		let Some(category_kind) = kind_by_code.get(entry.category_code.as_str()).copied() else {
			uncategorized += 1;
			continue;
		};
		let apportioned = entry.allowable_minor();
		match category_kind {
			TaxCategoryKind::Income | TaxCategoryKind::DisposalProceeds => {
				income.add(&entry.category_code, apportioned)
			}
			TaxCategoryKind::Expense | TaxCategoryKind::DisposalCost => {
				expense.add(&entry.category_code, apportioned)
			}
			TaxCategoryKind::Relief => relief.add(&entry.category_code, apportioned),
			TaxCategoryKind::TaxPaid => tax_paid.add(&entry.category_code, apportioned),
			TaxCategoryKind::SalesTaxCollected => {
				collected_total += record(entry, apportioned, 0, None)
			}
			TaxCategoryKind::SalesTaxPaid => paid_total += record(entry, 0, apportioned, None),
			TaxCategoryKind::OutOfScope => {}
		}
		let sales_tax = entry.sales_tax_minor;
		if sales_tax > 0 {
			let collected = match category_kind {
				TaxCategoryKind::Income | TaxCategoryKind::DisposalProceeds => Some(true),
				TaxCategoryKind::Expense | TaxCategoryKind::DisposalCost => Some(false),
				_ => None,
			};
			if let Some(collected) = collected {
				let net = entry.amount_minor - sales_tax;
				let apportioned_tax = sales_tax * entry.business_use_percent / 100;
				let rate = (net > 0).then(|| rate_per_million(sales_tax, net));
				let recorded = if collected {
					record(entry, apportioned_tax, 0, rate)
				} else {
					record(entry, 0, apportioned_tax, rate)
				};
				if collected {
					collected_total += recorded;
				} else {
					paid_total += recorded;
				}
			}
		}
	}
	let category_views = |bucket: &Bucket| {
		let mut codes = bucket.totals.keys().cloned().collect::<Vec<_>>();
		codes.sort_by(|a, b| {
			let rank = |code: &str| order.get(code).copied().unwrap_or(catalogue.len());
			rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
		});
		codes
			.into_iter()
			.map(|code| {
				let (total, count) = bucket.totals[&code];
				json!({
					"categoryCode": code,
					"label": label_by_code.get(code.as_str()).copied().unwrap_or(code.as_str()),
					"totalMinor": total,
					"entryCount": count,
				})
			})
			.collect::<Vec<_>>()
	};
	let sum = |views: &[Value]| {
		views
			.iter()
			.map(|v| v["totalMinor"].as_i64().unwrap_or(0))
			.sum::<i64>()
	};
	let income_totals = category_views(&income);
	let expense_totals = category_views(&expense);
	let relief_totals = category_views(&relief);
	let tax_paid_totals = category_views(&tax_paid);
	// Unknown rates (no derivable net) sort last.
	let mut rate_keys = by_rate.keys().copied().collect::<Vec<_>>();
	rate_keys.sort_by(|a, b| match (a, b) {
		(None, None) => std::cmp::Ordering::Equal,
		(None, _) => std::cmp::Ordering::Greater,
		(_, None) => std::cmp::Ordering::Less,
		(Some(a), Some(b)) => a.cmp(b),
	});
	let by_rate_views = rate_keys
		.iter()
		.map(|rate| {
			let bucket = by_rate[rate];
			json!({"ratePerMillion": rate, "collectedMinor": bucket.collected, "paidMinor": bucket.paid})
		})
		.collect::<Vec<_>>();
	let mut by_quarter = vec![];
	for (index, bucket) in quarters.iter().enumerate() {
		if bucket.collected == 0 && bucket.paid == 0 {
			continue;
		}
		let start_month = period.start.month() as i32;
		let start_day = period.start.day() as i32;
		let quarter_start = utc_date(
			period.start.year(),
			start_month + 3 * index as i32,
			start_day,
		);
		let quarter_end = utc_date(
			period.start.year(),
			start_month + 3 * (index as i32 + 1),
			start_day,
		)
		.min(period.end);
		by_quarter.push(json!({
			"label": format!("Q{}", index + 1),
			"periodStart": day(quarter_start),
			"periodEnd": day(quarter_end),
			"collectedMinor": bucket.collected,
			"paidMinor": bucket.paid,
		}));
	}
	notes.sort_by(|a, b| {
		a.currency_code
			.cmp(&b.currency_code)
			.then(a.quote.rate_date.cmp(&b.quote.rate_date))
			.then_with(|| a.quote.rate.cmp(&b.quote.rate))
	});
	let mut sources = notes.iter().map(|n| n.quote.source).collect::<Vec<_>>();
	sources.sort_unstable();
	sources.dedup();
	let rule_set = pack
		.map(|p| {
			p.rule_set(period.start_year)
				.map_err(|e| rules_unavailable(e.to_string()))
		})
		.transpose()?;
	let rules_verified_on = match (&rule_set, pack) {
		(Some(set), _) => Some(set.verified_on),
		(None, _) => entity.tax_country().and_then(country).and_then(|c| c.verified_on_date()),
	};
	Ok(json!({
		"entityId": entity.id.to_string(),
		"entityKind": kind.name(),
		// Empty until someone has said: released apps read a string.
		"countryCode": entity.tax_country().unwrap_or_default().to_uppercase(),
		"currencyCode": currency_code,
		"startYear": period.start_year,
		"yearLabel": period.label,
		"yearStart": day(period.start),
		"yearEnd": day(period.end),
		"generatedAt": generated_at.to_rfc3339(),
		"isUniversal": pack.is_none(),
		"rulesVersion": rule_set.as_ref().zip(pack).map(|(set, p)| set.version_for(p.jurisdiction())),
		"rulesVerifiedOn": rules_verified_on.map(day),
		"disclaimerKey": DISCLAIMER_KEY,
		"totalIncomeMinor": sum(&income_totals),
		"totalExpenseMinor": sum(&expense_totals),
		"totalReliefMinor": sum(&relief_totals),
		"totalTaxPaidMinor": sum(&tax_paid_totals),
		"incomeTotals": income_totals,
		"expenseTotals": expense_totals,
		"reliefTotals": relief_totals,
		"taxPaidTotals": tax_paid_totals,
		"salesTaxCollectedMinor": collected_total,
		"salesTaxPaidMinor": paid_total,
		"salesTaxByRate": by_rate_views,
		"salesTaxByQuarter": by_quarter,
		"wallets": wallets,
		"fxNotes": notes.iter().map(|n| json!({
			"currencyCode": n.currency_code,
			"fxRate": n.quote.rate,
			"fxRateDate": day(n.quote.rate_date),
			"fxRateSource": n.quote.source,
			"isStale": n.quote.is_stale,
			"lineCount": n.line_count,
			"convertedMinor": n.converted_minor,
		})).collect::<Vec<_>>(),
		"rateSourcesUsed": sources,
		"uncategorizedCount": uncategorized,
	}))
}

/// Sales tax as parts per million of the net, rounded half up on magnitude.
fn rate_per_million(tax: i64, net: i64) -> i64 {
	let scaled = i128::from(tax.unsigned_abs()) * 1_000_000;
	let net = i128::from(net);
	let magnitude = (scaled * 2 + net) / (net * 2);
	let magnitude = i64::try_from(magnitude).unwrap_or(i64::MAX);
	if tax < 0 { -magnitude } else { magnitude }
}

fn quarter_index(date: NaiveDate, start: NaiveDate) -> usize {
	let months = (date.year() - start.year()) * 12 + date.month() as i32 - start.month() as i32;
	(months.div_euclid(3)).clamp(0, 3) as usize
}

/// FIFO estimates already stored on wallet rows, totalled per wallet and P&L
/// currency for the period.
/// Reads the wallet tables that `wallets` owns, and never recomputes cost
/// basis.
async fn wallet_views(tx: &Tx, entity: &Entity, period: &Period) -> Result<Vec<Value>> {
	let wallets = Wallet::query()
		.filter(|w| w.entity_id.eq(entity.id))
		.all(tx)
		.await?;
	if wallets.is_empty() {
		return Ok(vec![]);
	}
	let ids = wallets.iter().map(|w| w.id).collect::<Vec<_>>();
	let rows = WalletTransaction::query()
		.filter(|t| t.wallet_id.in_list(ids))
		.all(tx)
		.await?;
	let zone = jiff::tz::TimeZone::get(&entity.time_zone)
		.map_err(|_| ApiError::validation("Unknown IANA time zone"))?;
	#[derive(Default)]
	struct WalletBucket {
		count: i64,
		proceeds: i128,
		cost: i128,
		realized: i128,
	}
	let mut buckets: HashMap<(Id<Wallet>, String), WalletBucket> = HashMap::new();
	let mut unpriced: HashMap<Id<Wallet>, i64> = HashMap::new();
	for row in rows {
		let currency = row
			.pnl_currency_code
			.as_deref()
			.map(|c| c.trim().to_uppercase());
		let (Some(currency), Some(at)) = (currency.filter(|c| !c.is_empty()), row.occurred_at)
		else {
			continue;
		};
		let Ok(stamp) = jiff::Timestamp::from_second(at.timestamp()) else {
			continue;
		};
		let local = stamp.to_zoned(zone.clone());
		let Some(day) = NaiveDate::from_ymd_opt(
			local.year().into(),
			local.month() as u32,
			local.day() as u32,
		) else {
			continue;
		};
		if day < period.start || day >= period.end {
			continue;
		}
		if row.cost_basis_minor.is_none()
			&& row.proceeds_minor.is_none()
			&& row.realized_pnl_minor.is_none()
		{
			*unpriced.entry(row.wallet_id).or_default() += 1;
			continue;
		}
		let bucket = buckets.entry((row.wallet_id, currency)).or_default();
		bucket.count += 1;
		bucket.proceeds += i128::from(row.proceeds_minor.unwrap_or(0));
		bucket.cost += i128::from(row.cost_basis_minor.unwrap_or(0));
		bucket.realized += i128::from(row.realized_pnl_minor.unwrap_or(0));
	}
	let by_id = wallets.iter().map(|w| (w.id, w)).collect::<HashMap<_, _>>();
	let name = |id: &Id<Wallet>| {
		by_id
			.get(id)
			.and_then(|w| w.label.clone())
			.unwrap_or_default()
	};
	let mut keys = buckets.keys().cloned().collect::<Vec<_>>();
	keys.sort_by(|a, b| {
		name(&a.0)
			.cmp(&name(&b.0))
			.then(a.0.uuid().cmp(&b.0.uuid()))
			.then_with(|| a.1.cmp(&b.1))
	});
	let mut views = vec![];
	for key in keys {
		let bucket = &buckets[&key];
		let mut caveats = vec![WALLET_METHOD_CAVEAT.to_owned()];
		let unpriced_count = unpriced.get(&key.0).copied().unwrap_or(0);
		if unpriced_count > 0 {
			let (noun, verb) = if unpriced_count == 1 {
				("transaction", "has")
			} else {
				("transactions", "have")
			};
			caveats.push(format!(
				"{unpriced_count} wallet {noun} in the period {verb} no stored valuation and {verb} not been counted."
			));
		}
		views.push(json!({
			"walletId": key.0.to_string(),
			"label": by_id.get(&key.0).and_then(|w| w.label.clone()),
			"currencyCode": key.1,
			"transactionCount": bucket.count,
			"proceedsMinor": safe(bucket.proceeds, "proceeds")?,
			"costBasisMinor": safe(bucket.cost, "cost basis")?,
			"gainMinor": safe(bucket.realized, "realised gain")?,
			"costBasisMethod": WALLET_METHOD,
			"caveats": caveats,
		}));
	}
	Ok(views)
}

fn safe(value: i128, what: &str) -> Result<i64> {
	let max = i128::from(openbudget_money::MAX_SAFE_MINOR);
	if value > max || value < -max {
		return Err(ApiError::validation(format!(
			"Wallet {what} exceeds the safe minor-unit range."
		)));
	}
	Ok(value as i64)
}
