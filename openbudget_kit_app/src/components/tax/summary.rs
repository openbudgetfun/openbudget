//! Evidence totals come only from getSummary. Country reference material
//! is the dated research dataset shipped with the earlier app, independent
//! of the network and never used to calculate a liability.
use chrono::NaiveDate;
use leptoskit::prelude::*;
use openbudget_api::Entity;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::format_minor_for_code;
use serde_json::Value;

use super::evidence::*;
use crate::components::calm;
use crate::components::calm_ledger::report_row;
use crate::services::session::Session;
use crate::services::tasks;

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
	v[key].as_str().unwrap_or_default()
}
fn rows<'a>(v: &'a Value, key: &str) -> &'a [Value] {
	v[key].as_array().map(Vec::as_slice).unwrap_or_default()
}
fn rate(n: i64, separator: char) -> String {
	let amount = openbudget_money::format_minor_units(n, 4);
	amount
		.trim_end_matches('0')
		.trim_end_matches('.')
		.replace('.', &separator.to_string())
}
fn percent(n: i64) -> String {
	En.tax_rate_percent(&rate(n, '.'))
}

fn amount(v: &Value, key: &str, label: &str, currency: &str) -> Option<Element> {
	let n = v[key].as_i64()?;
	Some(report_row(label, None, &format_minor_for_code(n, currency)))
}

fn totals(v: &Value, name: &str) -> Element {
	let currency = text(v, "currencyCode");
	let mut panel = View()
		.test_id("tax-summary-hero")
		.class("w-full gap-2")
		.child(calm::section_heading(En.tax_summary_title()))
		.child(Text(currency.to_owned()).class("font-semibold"));
	let categories = [
		"incomeTotals",
		"expenseTotals",
		"reliefTotals",
		"taxPaidTotals",
	];
	let has_sales = ["salesTaxCollectedMinor", "salesTaxPaidMinor"]
		.iter()
		.any(|key| v[*key].as_i64().is_some_and(|n| n != 0));
	if !has_sales
		&& categories.iter().all(|k| rows(v, k).is_empty())
		&& [
			"totalIncomeMinor",
			"totalExpenseMinor",
			"totalReliefMinor",
			"totalTaxPaidMinor",
		]
		.iter()
		.all(|k| v[*k] == 0)
	{
		panel = panel.child(Text(En.tax_no_coding()).class("w-full"));
	}
	for (key, label) in [
		("totalIncomeMinor", En.tax_summary_income()),
		("totalExpenseMinor", En.tax_summary_expenses()),
		("totalReliefMinor", En.tax_summary_reliefs()),
		("totalTaxPaidMinor", En.tax_summary_tax_paid()),
	] {
		if key != "totalReliefMinor" || v[key] != 0 {
			panel = panel.children(amount(v, key, label, currency));
		}
	}
	if has_sales {
		panel = panel
			.children(amount(
				v,
				"salesTaxCollectedMinor",
				&En.tax_summary_sales_tax_collected(name),
				currency,
			))
			.children(amount(
				v,
				"salesTaxPaidMinor",
				&En.tax_summary_sales_tax_paid(name),
				currency,
			));
	}
	for key in categories {
		for row in rows(v, key) {
			panel = panel.children(amount(row, "totalMinor", text(row, "label"), currency));
		}
	}
	for (key, title) in [
		("salesTaxByRate", En.tax_by_rate()),
		("salesTaxByQuarter", En.tax_by_period()),
	] {
		if !rows(v, key).is_empty() {
			panel = panel.child(calm::section_heading(title));
		}
		for row in rows(v, key) {
			let label = if key == "salesTaxByRate" {
				row["ratePerMillion"]
					.as_i64()
					.map(percent)
					.unwrap_or_else(|| En.tax_unknown_rate().into())
			} else {
				format!(
					"{} · {}",
					text(row, "label"),
					period(row, "periodStart", "periodEnd")
				)
			};
			panel = panel
				.child(Text(label).class("font-bold"))
				.children(amount(row, "collectedMinor", En.tax_collected(), currency))
				.children(amount(row, "paidMinor", En.tax_paid(), currency));
		}
	}
	if !rows(v, "wallets").is_empty() {
		panel = panel.child(calm::section_heading(En.tax_digital()));
	}
	for wallet in rows(v, "wallets") {
		let code = text(wallet, "currencyCode");
		let title = wallet["label"].as_str().unwrap_or(En.tax_wallet());
		panel = panel
			.child(
				Text(format!(
					"{title} · {code} · {}",
					text(wallet, "costBasisMethod")
				))
				.class("w-full font-bold"),
			)
			.children(
				wallet["transactionCount"]
					.as_i64()
					.map(|n| Text(En.tax_entry_count(n))),
			)
			.children(amount(wallet, "proceedsMinor", En.tax_proceeds(), code))
			.children(amount(wallet, "costBasisMinor", En.tax_cost(), code))
			.children(amount(wallet, "gainMinor", En.tax_gain(), code))
			.children(rows(wallet, "caveats").iter().filter_map(|v| {
				v.as_str()
					.map(|s| Text(s.to_owned()).class("w-full text-sm"))
			}));
	}
	panel
}
fn period(v: &Value, start: &str, end: &str) -> String {
	let through = civil(text(v, end))
		.and_then(|d| d.pred_opt())
		.map(|d| date(&d.to_string()))
		.unwrap_or_default();
	En.tax_universal_year_period(&date(text(v, start)), &through)
}

fn in_force(row: &Value, on: NaiveDate) -> bool {
	civil(text(row, "from")).is_some_and(|from| on >= from)
		&& civil(text(row, "to")).is_none_or(|to| on < to)
}
fn rate_name(raw: &str) -> String {
	if raw.len() <= 4 {
		return raw.to_uppercase();
	}
	let mut chars = raw.chars();
	chars
		.next()
		.map(|c| c.to_uppercase().to_string() + chars.as_str())
		.unwrap_or_default()
}
fn short(title: &str, url: &str) -> String {
	if let Some(u) = web_link(url)
		&& let Some(host) = u.host_str()
	{
		return host.strip_prefix("www.").unwrap_or(host).into();
	}
	title
		.split(" — ")
		.next()
		.unwrap_or(title)
		.split(':')
		.next()
		.unwrap_or(title)
		.trim()
		.into()
}
fn tax_name(data: &Value) -> &'static str {
	match text(&data["indirectTax"], "kind") {
		"vat" => En.tax_indirect_kind_vat(),
		"gst" => En.tax_indirect_kind_gst(),
		"salesTax" => En.tax_indirect_kind_sales_tax(),
		"consumptionTax" => En.tax_indirect_kind_consumption_tax(),
		_ => En.tax_indirect_kind_none(),
	}
}
fn facts(data: &Value, on: NaiveDate) -> Element {
	let name = text(data, "name");
	let tax = &data["indirectTax"];
	let kind = tax_name(data);
	let mut secondary = 0;
	let mut cite = |row: &Value| {
		let info = &data["sources"][row["source"].to_string()];
		if info.is_null() {
			return None;
		}
		let title = text(info, "title");
		let url = text(info, "url");
		if info["grade"] == "secondary" {
			secondary += 1;
		}
		Some(
			View()
				.class("w-full")
				.child(Text(grade(text(info, "grade"))).class("text-sm"))
				.child(cited_source(
					&En.tax_rate_source(&short(title, url)),
					url,
					&En.tax_rate_source_open(title),
					title,
					&format!(
						"tax-citation-{}",
						row["ratePerMillion"]
							.as_i64()
							.map(|v| v.to_string())
							.unwrap_or_else(|| "threshold".to_owned())
					),
				)),
		)
	};
	let mut view = View()
		.test_id("tax-country-facts")
		.class("w-full gap-2")
		.child(calm::section_heading(
			&if kind == En.tax_indirect_kind_none() {
				kind.to_owned()
			} else {
				En.tax_indirect_title(kind)
			},
		));
	if tax.is_null() {
		view = view.child(Text(En.tax_indirect_unknown()));
	} else if tax["kind"] == "none" {
		view = view.child(Text(En.tax_indirect_none(name)));
	} else {
		if let Some(local) = tax["localName"].as_str().filter(|s| *s != kind) {
			view = view.child(Text(En.tax_indirect_local_name(local)));
		}
		let current = rows(tax, "rates")
			.iter()
			.filter(|r| in_force(r, on))
			.collect::<Vec<_>>();
		if current.is_empty() {
			view = view.child(Text(En.tax_indirect_no_rate_for_year()));
		}
		for r in current {
			let Some(n) = r["ratePerMillion"].as_i64() else {
				continue;
			};
			let label = rate_name(text(r, "label"));
			let value = percent(n);
			view = view.child(
				View()
					.test_id(format!("tax-rate-{}-{n}", text(r, "label")))
					.class("w-full gap-1")
					.child(calm::spoken(
						View()
							.class("w-full gap-1")
							.child(Text(value.clone()).class("text-xl font-bold"))
							.child(Text(label.clone())),
						format!("{value} {label}"),
					))
					.children(
						r["appliesTo"]
							.as_str()
							.map(|s| Text(En.tax_rate_applies_to(s))),
					)
					.child(Text(En.tax_rate_since(&date(text(r, "from")))).class("text-sm"))
					.children(cite(r)),
			);
		}
		let threshold = &tax["registrationThreshold"];
		if let Some(n) = threshold["amountMinor"].as_i64() {
			let period = match text(threshold, "period") {
				"annualTurnover" => En.tax_annual(),
				"rolling12Months" => En.tax_rolling(),
				"calendarYear" => En.tax_calendar(),
				"fourConsecutiveQuarters" => En.tax_quarters(),
				"annualTurnoverGoodsOnly" => En.tax_goods(),
				"annualTurnoverSmallBusinessExclusion" => En.tax_exclusion(),
				_ => En.tax_turnover(),
			};
			view = view
				.child(calm::section_heading(En.tax_registration_threshold_title()))
				.child(Text(format_minor_for_code(n, text(threshold, "currency"))))
				.child(Text(period))
				.children(cite(threshold));
		}
		let regions = rows(tax, "subdivisions").to_vec();
		if !regions.is_empty() {
			view = view.child(toggle(En.tax_regional_rates_title(), move || {
				View()
					.class("w-full gap-2")
					.children(regions.iter().filter_map(|region| {
						let values = rows(region, "rates")
							.iter()
							.filter(|r| in_force(r, on))
							.filter_map(|r| {
								Some(format!(
									"{} {}",
									rate_name(text(r, "label")),
									percent(r["ratePerMillion"].as_i64()?)
								))
							})
							.collect::<Vec<_>>()
							.join(" · ");
						(!values.is_empty())
							.then(|| Text(format!("{} · {values}", text(region, "code"))))
					}))
			}));
		}
	}
	let authority = &data["authority"];
	if let Some(label) = authority["name"].as_str() {
		view = view
			.child(calm::section_heading(En.tax_authority_title()))
			.child(cited_source(
				label,
				text(authority, "url"),
				&En.tax_authority_open(label),
				label,
				"tax-authority-link",
			));
	}
	let notes = rows(data, "caveats").to_vec();
	if !notes.is_empty() {
		view = view
			.child(calm::section_heading(En.tax_unverified_title()))
			.children((secondary > 0).then(|| Text(En.tax_universal_caveat_secondary(secondary))))
			.child(Text(En.tax_universal_caveat_assumed(name)))
			.child(Text(En.tax_research_notes_hint()).class("w-full text-sm"))
			.child(toggle(En.tax_research_notes_title(), move || {
				View()
					.class("w-full gap-2")
					.children(notes.iter().filter_map(|n| {
						n.as_str()
							.map(|s| Text(s.to_owned()).class("w-full text-sm"))
					}))
			}));
	}
	view.children(
		data["verifiedOn"]
			.as_str()
			.map(|d| Text(En.tax_universal_verified_on(&date(d))).class("w-full text-sm")),
	)
}

#[derive(Clone)]
enum State {
	Loading,
	Failed(&'static str),
	Ready(Value),
}
fn load(session: &Session, id: &str, year: Option<i32>, state: RwSignal<State>) {
	let session = session.clone();
	let id = id.to_owned();
	state.set(State::Loading);
	tasks::spawn(async move {
		let requested = id.clone();
		let result = session
			.request(move |client, token| {
				let id = id.clone();
				async move { client.tax_summary(&token, &id, year).await }
			})
			.await;
		state.try_set(match result {
			Ok(v)
				if v["entityId"] == requested
					&& v["startYear"].is_i64()
					&& !text(&v, "currencyCode").is_empty()
					&& year.is_none_or(|y| v["startYear"] == y) =>
			{
				State::Ready(v)
			}
			Ok(_) => State::Failed(En.tax_summary_load_error()),
			Err(e) => State::Failed(super::problem(&e, En.tax_summary_load_error())),
		});
	});
}
pub(crate) fn details(session: &Session, entity: &Entity, year: Option<i32>) -> Element {
	panel(
		session,
		entity,
		year,
		Ok(()),
		false,
		|_, _, _| {},
		|_| View(),
	)
}
pub(crate) fn panel(
	session: &Session,
	entity: &Entity,
	year: Option<i32>,
	access: Result<(), &'static str>,
	beside: bool,
	show: impl Fn(i32, String, String) + Send + Sync + 'static,
	review: impl Fn(i64) -> Element + Send + Sync + 'static,
) -> Element {
	let session = session.clone();
	let id = entity.id.clone().unwrap_or_default();
	let universal = !super::pack(&entity.country_code);
	let data = if universal {
		static RESEARCH: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| {
			serde_json::from_str(include_str!("countries.json")).expect("country research")
		});
		RESEARCH[&entity.country_code].clone()
	} else {
		Value::Null
	};
	if universal && data.is_null() {
		return View()
			.child(Text(entity.country_code.clone()))
			.child(Alert(En.tax_overview_load_error()));
	}
	let today = crate::services::entity_today(&entity.time_zone);
	let key = (&id, year);
	let state = crate::remember_keyed(&key, || State::Loading);
	let _started = crate::remember_keyed(&key, || load(&session, &id, year, state));
	let name = text(&data, "name");
	let mut outer = View().class("w-full gap-4");
	if universal {
		outer = outer
			.child(calm::section_heading(&En.tax_universal_intro_title(name)))
			.child(Text(En.tax_universal_intro_message()).class("w-full"))
			.child(Text(name.to_owned()))
			.child(Text(super::kind_label(entity.kind)));
	}
	outer.child(For(
		move || vec![state.get()],
		std::mem::discriminant,
		move |result| {
			let mut selected = year;
			let mut on = today;
			let mut left = View().class(if beside {
				"min-w-0 flex-1 gap-4"
			} else {
				"w-full gap-4"
			});
			left = left.child(match result {
				State::Loading => View()
					.child(calm::status(En.tax_overview_loading()))
					.children(
						year.is_none()
							.then(|| Text(En.tax_universal_year_loading())),
					),
				State::Failed(message) => {
					let s = session.clone();
					let id = id.clone();
					calm::error_retry(message, move || load(&s, &id, year, state))
				}
				State::Ready(v) => {
					let start = v["startYear"].as_i64().unwrap() as i32;
					selected = Some(start);
					show(
						start,
						En.tax_universal_year_label(text(&v, "yearLabel")),
						period(&v, "yearStart", "yearEnd"),
					);
					if let Some(end) = civil(text(&v, "yearEnd")).and_then(|d| d.pred_opt()) {
						on = Some(today.map_or(end, |d| d.min(end)));
					}
					totals(&v, tax_name(&data)).children(
						v["uncategorizedCount"]
							.as_i64()
							.filter(|n| *n > 0)
							.map(&review),
					)
				}
			});
			if !universal {
				return left;
			}
			left = left.child(export(&session, &id, selected, access));
			View()
				.class(if beside {
					"w-full flex-row items-start gap-8"
				} else {
					"w-full gap-5"
				})
				.child(left)
				.children(on.map(|d| {
					View()
						.class(if beside { "min-w-0 flex-1" } else { "w-full" })
						.child(facts(&data, d))
				}))
		},
	))
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	#[test]
	fn band_and_sales_rates_are_exact() {
		for (n, s) in [(2000, "20"), (4500, "45"), (850, "8.50"), (333, "3.33")] {
			assert_eq!(basis(n), s);
		}
		for (n, s) in [
			(99750, "9.975"),
			(160000, "16"),
			(175000, "17.5"),
			(50000, "5"),
			(5000, "0.5"),
			(1, "0.0001"),
			(10001, "1.0001"),
			(0, "0"),
			(-25000, "-2.5"),
		] {
			assert_eq!(rate(n, '.'), s);
		}
		assert_eq!(rate(99750, ','), "9,975");
	}
	#[test]
	fn rates_use_calendar_days_with_exclusive_ends() {
		let mut r = json!({"from":"2021-01-01","to":"2023-07-01"});
		for (day, expected) in [
			("2021-01-01", true),
			("2023-06-30", true),
			("2023-07-01", false),
			("2020-12-31", false),
			("2023-06-30T23:59:00Z", true),
		] {
			assert_eq!(in_force(&r, civil(day).unwrap()), expected);
		}
		r["to"] = Value::Null;
		assert!(in_force(&r, civil("2040-01-01").unwrap()));
	}
	#[test]
	fn short_sources_and_public_web_links() {
		for address in ["https://www.kra.go.ke", "http://localhost:8082/x"] {
			assert!(web_link(address).is_some());
		}
		for address in [
			"javascript:alert(1)",
			"mailto:someone@example.com",
			"www.kra.go.ke",
			"",
			"https://user:token@example.org",
		] {
			assert!(web_link(address).is_none());
		}
		assert_eq!(
			short(
				"afriref: Kenya — VAT standard rate",
				"https://afriref.dev/ke"
			),
			"afriref.dev"
		);
		assert_eq!(short("HMRC", "https://www.gov.uk/vat-rates"), "gov.uk");
		for title in ["Tax Act — s. 4: rates", "Tax Act: rates — s. 4"] {
			assert_eq!(short(title, "not a url"), "Tax Act");
		}
		assert_eq!(short("Plain title", "not a url"), "Plain title");
	}
}
