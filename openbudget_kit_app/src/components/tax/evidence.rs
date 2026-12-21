//! Dates are already civil days in the budget's zone. Neither the device
//! clock nor a UTC offset belongs in the display of a deadline.
use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::tax::Deadline;
use openbudget_api::tax::Report;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::format_minor_for_code;
use url::Url;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::SketchPrimary;
use crate::services::session::Session;
use crate::services::tasks;

pub(crate) fn civil(raw: &str) -> Option<NaiveDate> {
	raw.parse().ok().or_else(|| {
		chrono::DateTime::parse_from_rfc3339(raw)
			.ok()
			.map(|time| time.date_naive())
	})
}
pub(crate) fn date(raw: &str) -> String {
	civil(raw)
		.map(|d| d.format("%b %-d, %Y").to_string())
		.unwrap_or_else(|| raw.to_owned())
}
pub(crate) fn web_link(raw: &str) -> Option<Url> {
	Url::parse(raw).ok().filter(|u| {
		matches!(u.scheme(), "http" | "https")
			&& u.host().is_some()
			&& u.username().is_empty()
			&& u.password().is_none()
	})
}
pub(crate) fn source(name: &str, address: &str) -> Element {
	cited_source(name, address, name, name, "tax-source")
}
pub(crate) fn cited_source(
	name: &str,
	address: &str,
	accessible: &str,
	title: &str,
	id: &str,
) -> Element {
	if web_link(address).is_none() {
		return Text(name.to_owned()).class("w-full text-sm");
	}
	let url = address.to_owned();
	let failed = remember(|| false);
	View()
		.class("w-full")
		.child(
			Pressable(accessible.to_owned())
				.test_id(id.to_owned())
				.aria_description(title.to_owned())
				.role(Role::Link)
				.class("min-h-11 w-full justify-center")
				.child(
					Text(name.to_owned())
						.class("w-full text-sm font-semibold")
						.class(crate::theme::TEXT_BALLPOINT),
				)
				.on_press(move || {
					let url = url.clone();
					tasks::spawn(async move {
						let result = crate::receipt_entry::open_link(url.as_str()).await;
						failed.try_set(result.is_err());
					});
				}),
		)
		.child(For(
			move || vec![failed.get()],
			|v| *v,
			|v| {
				if v {
					Alert(En.tax_link_open_failed())
				} else {
					View()
				}
			},
		))
}

pub(crate) fn toggle(title: &str, body: impl Fn() -> Element + Send + Sync + 'static) -> Element {
	let open = remember(|| false);
	let title = title.to_owned();
	For(
		move || vec![open.get()],
		|v| *v,
		move |shown| {
			View()
				.class("w-full gap-2")
				.child(
					calm_forms::disclosure(
						if shown && title == En.tax_bands_show() {
							En.tax_bands_hide()
						} else {
							&title
						},
						shown,
					)
					.on_press(move || open.set(!shown)),
				)
				.children(shown.then(&body))
		},
	)
}

pub(crate) fn grade(grade: &str) -> &'static str {
	match grade {
		"primary" => En.tax_grade_primary_badge(),
		"secondary" => En.tax_secondary_source_badge(),
		"inferred" => En.tax_grade_inferred_badge(),
		_ => En.tax_grade_background_badge(),
	}
}
pub(crate) fn basis(points: i64) -> String {
	if points % 100 == 0 {
		(points / 100).to_string()
	} else {
		openbudget_money::format_minor_units(points, 2)
	}
}
pub(crate) fn workings(report: &Report) -> Element {
	let money = |n| format_minor_for_code(n, &report.currency_code);
	let mut view = View().class("w-full gap-3");
	if report.converted_entry_count > 0 {
		view = view.child(Text(En.tax_converted_entries(report.converted_entry_count)));
	}
	if !report.opportunities.is_empty() {
		view = view.child(calm::section_heading(En.tax_opportunities_title()));
		for o in &report.opportunities {
			view = view.child(
				View()
					.class("w-full gap-1 py-2")
					.child(Text(o.title.clone()).class("w-full text-base font-bold"))
					.child(Text(format!("{} · {}", o.rule_year, grade(&o.grade))).class("text-sm"))
					.children(o.announced.then(|| Text(En.tax_announced_badge())))
					.child(Text(o.explanation.clone()).class("w-full"))
					.children(
						o.assumptions
							.iter()
							.map(|s| Text(s.clone()).class("w-full text-sm")),
					)
					.children(
						o.estimated_saving_minor
							.filter(|_| !o.signpost_only && !o.announced && o.grade == "primary")
							.map(|n| Text(En.tax_opportunity_saving(&money(n))).class("font-bold")),
					)
					.children(
						o.deadline
							.as_deref()
							.map(|d| Text(En.tax_opportunity_deadline(&date(d)))),
					)
					.children(o.needs_evidence.then(|| Text(En.tax_evidence())))
					.children(o.signpost_only.then(|| Text(En.tax_professional())))
					.child(source(&o.source, &o.source)),
			);
		}
	}
	let r = report.clone();
	view.child(toggle(En.tax_how_worked_out_title(), move || {
		View()
			.class("w-full gap-2")
			.children(r.rules_version.as_ref().map(|v| Text(v.clone())))
			.children(
				r.rules_verified_on
					.as_deref()
					.map(|d| Text(En.tax_rules_verified_on(&date(d)))),
			)
			.children(
				(!r.assumptions.is_empty())
					.then(|| calm::section_heading(En.tax_assumptions_title())),
			)
			.children(
				r.assumptions
					.iter()
					.map(|s| Text(s.clone()).class("w-full")),
			)
			.children(
				(!r.sources.is_empty()).then(|| calm::section_heading(En.tax_sources_title())),
			)
			.children(r.sources.iter().map(|s| source(s, s)))
	}))
}

fn calendar(items: &[Deadline], all: RwSignal<bool>) -> Element {
	if items.is_empty() {
		return Text(En.tax_upcoming_empty());
	}
	let shown = all.get();
	let title = if shown {
		En.tax_upcoming_show_fewer().to_owned()
	} else {
		En.tax_upcoming_show_all(&items.len().to_string())
	};
	View()
		.class("w-full gap-3")
		.children(
			items
				.iter()
				.take(if shown { items.len() } else { 4 })
				.map(|d| {
					let kind = match d.kind.as_str() {
						"payment" => En.tax_upcoming_kind_payment(),
						"filingAndPayment" => En.tax_upcoming_kind_filing_and_payment(),
						_ => En.tax_upcoming_kind_filing(),
					};
					View()
						.class("w-full gap-1")
						.test_id(format!(
							"tax-deadline-{}-{}",
							d.id,
							d.due_date.replace('-', "")
						))
						.child(Text(date(&d.due_date)).class("text-base font-bold"))
						.child(Text(d.title.clone()).class("w-full font-semibold"))
						.child(Text(En.tax_upcoming_days_left(d.days_left)))
						.child(Text(kind))
						.child(Text(En.tax_upcoming_period(&d.period_label)))
						.children(
							d.depends_on_profile
								.then(|| Text(En.tax_upcoming_depends_on_profile())),
						)
						.children((d.grade != "primary").then(|| {
							Text(if d.grade == "secondary" {
								En.tax_secondary_source_badge()
							} else {
								En.tax_upcoming_inferred_badge()
							})
						}))
						.children(
							d.rolled_from
								.as_deref()
								.map(|s| Text(En.tax_upcoming_moved(&date(s)))),
						)
						.children(
							d.note
								.as_ref()
								.map(|s| Text(s.clone()).class("w-full text-sm")),
						)
						.child(source(&En.tax_upcoming_source(&d.citation), &d.source))
						.child(calm::rule(calm::Rule::Light))
				}),
		)
		.children(
			(items.len() > 4)
				.then(|| calm_forms::disclosure(&title, shown).on_press(move || all.set(!shown))),
		)
}

#[derive(Clone)]
pub(crate) enum Dates {
	Idle,
	Loading,
	Failed,
	Ready(Vec<Deadline>),
}
pub(crate) fn deadlines(session: &Session, id: &str, state: RwSignal<Dates>) -> Element {
	let all = crate::remember_keyed(id, || false);
	let session = session.clone();
	let id = id.to_owned();
	let fetch = move || {
		state.set(Dates::Loading);
		let session = session.clone();
		let id = id.clone();
		tasks::spawn(async move {
			let result = session
				.request(move |client, token| {
					let id = id.clone();
					async move { client.tax_deadlines(&token, &id).await }
				})
				.await;
			state.try_set(match result {
				Ok(mut rows) => {
					rows.sort_by(|a, b| a.due_date.cmp(&b.due_date));
					Dates::Ready(rows)
				}
				Err(_) => Dates::Failed,
			});
		});
	};
	if matches!(state.get_untracked(), Dates::Idle) {
		fetch();
	}
	View()
		.class("w-full gap-2")
		.child(calm::section_heading(En.tax_upcoming_title()))
		.child(For(
			move || vec![(state.get(), all.get())],
			|(s, a)| (std::mem::discriminant(s), *a),
			move |(s, _)| match s {
				Dates::Idle | Dates::Loading => calm::status(En.tax_overview_loading()),
				Dates::Failed => calm::error_retry(En.tax_upcoming_load_error(), fetch.clone()),
				Dates::Ready(items) => calendar(&items, all),
			},
		))
}

pub(crate) fn export(
	session: &Session,
	id: &str,
	year: Option<i32>,
	access: Result<(), &'static str>,
) -> Element {
	if let Err(reason) = access {
		return Text(reason).class("w-full text-sm");
	}
	let busy = crate::remember_keyed(&(id, year), || false);
	let error = crate::remember_keyed(&(id, year), || None::<&'static str>);
	let session = session.clone();
	let id = id.to_owned();
	View()
		.class("w-full gap-2")
		.child(calm::section_heading(En.tax_export_title()))
		.child(Text(En.tax_export_message()).class("w-full text-sm"))
		.child(For(
			move || vec![busy.get()],
			|b| *b,
			move |pending| {
				if pending {
					return calm::status(En.tax_export_preparing());
				}
				let session = session.clone();
				let id = id.clone();
				SketchPrimary(En.tax_export_button()).on_press(move || {
					if busy.get_untracked() {
						return;
					}
					busy.set(true);
					error.set(None);
					let session = session.clone();
					let id = id.clone();
					tasks::spawn(async move {
						let result = session
							.request(move |client, token| {
								let id = id.clone();
								async move { client.tax_export_link(&token, &id, year).await }
							})
							.await;
						if busy.try_get_untracked() != Some(true) {
							return;
						}
						let problem = match result {
							Ok(link) if web_link(&link).is_some() => {
								crate::receipt_entry::open_link(&link)
									.await
									.err()
									.map(|_| En.tax_export_open_failed())
							}
							Ok(_) => Some(En.tax_export_open_failed()),
							Err(e) => Some(super::problem(&e, En.tax_export_failed())),
						};
						error.try_set(problem);
						busy.try_set(false);
					});
				})
			},
		))
		.child(For(
			move || error.get().into_iter().collect::<Vec<_>>(),
			|e| *e,
			|e| Alert(e),
		))
}
