//! Server-valued balances, in the user's reporting currency.
use chrono::Days;
use chrono::Months;
use chrono::NaiveDate;
use leptoskit::prelude::*;
use openbudget_api::Client;
use openbudget_api::Error;
use openbudget_api::NetWorthGranularity;
use openbudget_api::NetWorthHistory;
use openbudget_api::NetWorthView;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::currency_symbol_for_code;

use crate::components::balances::named_amount;
use crate::components::budget_picker::worth::Read;
use crate::components::budget_picker::worth::read;
use crate::components::budget_picker::worth::summary;
use crate::components::calendar;
use crate::components::calm;
use crate::components::calm_forms;
use crate::components::charts::LineChart;
use crate::components::charts::Series;
use crate::remember_keyed;
use crate::services::session::Session;

pub(crate) fn note(view: &NetWorthView) -> Option<String> {
	let mut lines = vec![];
	match view.accounts.len() {
		0 => {}
		1 => lines.push(En.worth_one().to_owned()),
		n => lines.push(En.worth_many(&n.to_string()).to_string()),
	}
	for row in &view.currencies {
		if row.currency_code == view.currency_code {
			continue;
		}
		if let Some(rate) = &row.fx_rate {
			let rate = if rate.contains('.') {
				rate.trim_end_matches('0').trim_end_matches('.')
			} else {
				rate
			};
			let mut text = format!(
				"{}1 = {}{}",
				currency_symbol_for_code(&row.currency_code),
				currency_symbol_for_code(&view.currency_code),
				rate
			);
			if let Some(day) = row
				.fx_rate_date
				.as_deref()
				.and_then(calendar::parse_iso_date)
			{
				text.push_str(&format!(
					" · {}",
					En.worth_rate_date(&calendar::day_month(day))
				));
			}
			lines.push(text);
		}
	}
	for row in view
		.currencies
		.iter()
		.filter(|r| r.converted_minor.is_none())
	{
		lines.push(
			En.worth_omitted(&openbudget_money::format_minor_for_code(
				row.native_minor,
				&row.currency_code,
			))
			.to_string(),
		);
	}
	if view.has_stale_rates {
		lines.push(En.worth_stale().to_owned())
	}
	(!lines.is_empty()).then(|| lines.join(". "))
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Range {
	Quarter,
	Year,
	All,
}

impl Range {
	fn window(self, end: NaiveDate) -> (NaiveDate, NetWorthGranularity) {
		match self {
			Self::Quarter => (end - Days::new(92), NetWorthGranularity::Day),
			Self::Year => (end - Days::new(366), NetWorthGranularity::Week),
			Self::All => (
				NaiveDate::from_ymd_opt(1900, 1, 1).unwrap(),
				NetWorthGranularity::Month,
			),
		}
	}
}

async fn history(
	client: Client,
	token: String,
	code: &str,
	range: Range,
	end: NaiveDate,
) -> Result<NetWorthHistory, Error> {
	let (mut from, granularity) = range.window(end);
	let mut points = vec![];
	loop {
		// The server accepts up to 400 monthly points per request.
		let to = if range == Range::All {
			end.min(from + Months::new(400) - Days::new(1))
		} else {
			end
		};
		let part = client
			.report_net_worth_history_for_entities(
				&token,
				None,
				Some(code),
				&calendar::wire_day(from),
				&calendar::wire_day(to),
				granularity,
			)
			.await?;
		if part.currency_code != code || part.granularity != granularity {
			return Err(Error::InvalidPayload);
		}
		points.extend(part.points);
		if to == end {
			break;
		}
		from = to + Days::new(1);
	}
	Ok(NetWorthHistory {
		currency_code: code.to_owned(),
		granularity,
		points,
	})
}

fn chart(session: &Session, view: &NetWorthView) -> Element {
	let Some(end) = calendar::parse_iso_date(&view.as_of) else {
		return Text(En.worth_history_error());
	};
	let range = remember_keyed(&session.generation(), || Range::Quarter);
	let selected = range.get();
	let code = view.currency_code.clone();
	let (state, retry) = read(
		(selected, end, code.clone()),
		session,
		async move |client, token| history(client, token, &code, selected, end).await,
	);
	let controls = calm_forms::choice_group(
		En.worth_history(),
		[
			(Range::Quarter, En.worth_short()),
			(Range::Year, En.worth_year()),
			(Range::All, En.worth_all()),
		]
		.map(|(value, label)| {
			calm_forms::choice(label, value == selected).on_press(move || range.set(value))
		}),
	);
	let mut body = View()
		.class("gap-2")
		.child(calm::section_heading(En.worth_history()))
		.child(controls);
	let series = match state {
		Read::Loading => return body.child(Text(En.worth_loading())),
		Read::Failed => {
			return body.child(calm::error_retry(En.worth_history_error(), move || {
				retry.update(|n| *n += 1)
			}));
		}
		Read::Ready(series) => series,
	};
	let skip = if selected == Range::All {
		series
			.points
			.iter()
			.take_while(|p| p.is_complete && p.assets_minor == 0 && p.liabilities_minor == 0)
			.count()
	} else {
		0
	};
	let points = &series.points[skip..];
	if points.is_empty() {
		return body.child(Text(En.worth_history_empty()));
	}
	let labels = points
		.iter()
		.map(|p| {
			let label = calendar::parse_iso_date(&p.date).map_or_else(
				|| p.date.clone(),
				|d| {
					if selected == Range::All {
						calendar::short_month_short_year(d)
					} else {
						calendar::day_month(d)
					}
				},
			);
			if p.is_complete {
				label
			} else {
				format!("{label}*")
			}
		})
		.collect();
	let values = points.iter().map(|p| p.net_worth_minor).collect();
	if points.len() > 1 {
		let first = &points[0];
		let last = &points[points.len() - 1];
		if first.is_complete
			&& last.is_complete
			&& let Some(delta) = last.net_worth_minor.checked_sub(first.net_worth_minor)
		{
			body = body.child(Text(format!(
				"{} {} · {}",
				En.worth_change(),
				first.date,
				named_amount(delta, &series.currency_code)
			)));
		}
		body = body.child(
			LineChart::new(
				"reflect-worth-chart",
				En.worth_history(),
				series.currency_code.clone(),
				labels,
			)
			.series(Series::new(En.worth_title(), values, crate::theme::GRAPE))
			.height(150.)
			.render(),
		);
	}
	let count = remember_keyed(&(selected, end), || 6usize);
	body.children(
		points
			.iter()
			.any(|p| !p.is_complete)
			.then(|| Text(En.worth_incomplete())),
	)
	.children(points.iter().rev().take(count.get()).map(|p| {
		Text(format!(
			"{}{} · {}",
			p.date,
			if p.is_complete { "" } else { "*" },
			named_amount(p.net_worth_minor, &series.currency_code)
		))
	}))
	.children(
		(points.len() > count.get())
			.then(|| calm::action(En.worth_more()).on_press(move || count.update(|n| *n += 24))),
	)
}

fn equivalent(amount: i64, code: &str, converted: Option<i64>, base: &str) -> String {
	let native = named_amount(amount, code);
	if code == base {
		return native;
	}
	let value = converted.map_or_else(|| En.worth_missing().to_owned(), |v| named_amount(v, base));
	format!("{native} · {value}")
}

fn breakdown(view: &NetWorthView, tab: usize) -> Vec<String> {
	let code = &view.currency_code;
	let mut rows: Vec<(Option<i64>, String)> = match tab {
		0 => view
			.entities
			.iter()
			.map(|row| {
				(
					Some(row.net_worth_minor),
					format!(
						"{} · {}{}\n{} {} · {} {}",
						row.name,
						named_amount(row.net_worth_minor, code),
						if row.is_complete {
							String::new()
						} else {
							format!(" · {}", En.worth_partial())
						},
						En.worth_assets(),
						named_amount(row.assets_minor, code),
						En.worth_debts(),
						named_amount(row.liabilities_minor, code)
					),
				)
			})
			.collect(),
		1 => view
			.currencies
			.iter()
			.map(|row| {
				let mut line = equivalent(
					row.native_minor,
					&row.currency_code,
					row.converted_minor,
					code,
				);
				if let Some(rate) = &row.fx_rate {
					line.push_str(&format!("\n1 {} = {rate} {code}", row.currency_code));
					for text in [
						row.fx_rate_date.as_deref(),
						row.fx_rate_source.as_deref(),
						row.is_stale.then(|| En.worth_old()),
					]
					.into_iter()
					.flatten()
					{
						line.push_str(&format!(" · {text}"));
					}
				}
				(row.converted_minor, line)
			})
			.collect(),
		_ => view
			.accounts
			.iter()
			.map(|row| {
				let mut line = row.name.clone();
				if let Some(entity) = view.entities.iter().find(|e| e.entity_id == row.entity_id) {
					line.push_str(&format!(" · {}", entity.name));
				}
				line.push_str(&format!(
					"\n{}",
					equivalent(
						row.balance_minor,
						&row.currency_code,
						row.converted_minor,
						code
					)
				));
				if let Some(date) = &row.valuation_date {
					line.push_str(&format!(" · {date}"))
				}
				(row.converted_minor, line)
			})
			.collect(),
	};
	rows.sort_by_key(|(amount, _)| std::cmp::Reverse(*amount));
	rows.into_iter().map(|(_, line)| line).collect()
}

pub(crate) fn panel(session: &Session, view: &NetWorthView) -> Element {
	let key = (session.generation(), &view.currency_code);
	let open = remember_keyed(&key, || false);
	let tab = remember_keyed(&key, || 0usize);
	let mut body = View()
		.class("w-full gap-3")
		.child(summary(view, En.worth_combined()))
		.child(
			calm::action(if open.get() {
				En.worth_hide()
			} else {
				En.worth_open()
			})
			.on_press(move || open.update(|v| *v = !*v)),
		);
	if open.get() {
		let rows = breakdown(view, tab.get());
		body = body
			.child(chart(session, view))
			.child(calm_forms::choice_group(
				En.worth_title(),
				[En.worth_entity(), En.worth_currency(), En.worth_account()]
					.into_iter()
					.enumerate()
					.map(|(index, label)| {
						calm_forms::choice(label, index == tab.get())
							.on_press(move || tab.set(index))
					}),
			))
			.children(rows.is_empty().then(|| Text(En.worth_empty())))
			.children(rows.into_iter().map(|line| Text(line).class("text-base")));
	}
	body
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	#[test]
	fn range_dates_bound_the_history_window_per_toggle() {
		let end = NaiveDate::from_ymd_opt(2026, 9, 15).unwrap();
		for (range, first, step) in [
			(Range::Quarter, "2026-06-15", NetWorthGranularity::Day),
			(Range::Year, "2025-09-14", NetWorthGranularity::Week),
			(Range::All, "1900-01-01", NetWorthGranularity::Month),
		] {
			assert_eq!(
				range.window(end),
				(first.parse::<NaiveDate>().unwrap(), step)
			);
		}
	}

	#[test]
	fn accounts_and_currencies_order_only_server_equivalents_and_list_missing_rates() {
		let view:NetWorthView=serde_json::from_value(json!({
			"currencyCode":"GBP","asOf":"2026-09-15","assetsMinor":43160,"liabilitiesMinor":0,"netWorthMinor":43160,
			"isComplete":false,"missingCurrencyCodes":["JPY"],"hasStaleRates":true,"entities":[],
			"accounts":[
				{"accountId":"a","entityId":"home","name":"Yen","kind":"checking","currencyCode":"JPY","balanceMinor":9999999,"isLiability":false},
				{"accountId":"b","entityId":"home","name":"Euro","kind":"checking","currencyCode":"EUR","balanceMinor":100000,"isLiability":false,"convertedMinor":43160}
			],
			"currencies":[
				{"currencyCode":"JPY","nativeMinor":9999999,"isStale":false,"accountCount":1},
				{"currencyCode":"EUR","nativeMinor":100000,"convertedMinor":43160,"isStale":true,"accountCount":1,"fxRate":"0.4316","fxRateSource":"market","fxRateDate":"2026-09-10"}
			]
		})).unwrap();
		let accounts = breakdown(&view, 2);
		assert!(accounts[0].contains("Euro") && accounts[0].contains("£431.60"));
		assert!(
			accounts[1].contains("Yen")
				&& accounts[1].contains(En.worth_missing())
				&& !accounts[1].contains('£')
		);
		let codes = breakdown(&view, 1);
		for text in ["EUR", "0.4316", "2026-09-10", "market", En.worth_old()] {
			assert!(codes[0].contains(text))
		}
		assert!(codes[1].contains(En.worth_missing()));
	}
}
