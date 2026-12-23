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
use leptoskit_skribble::ink::tone_class;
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
		.map(|d| d.format("%-d %b %Y").to_string())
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

/// A small flat label in a hue's badge colours: what kind of date it is,
/// which year it belongs to, how sure the source is.
fn tag(words: &str, hue: crate::theme::Hue) -> Element {
	let (fill, ink) = hue.badge();
	// Centred, because an iPhone draws words from the left edge of their box,
	// whatever space is asked for beside them.
	Text(words.to_owned())
		.class("rounded-md px-2 text-center text-[0.8125rem] font-semibold")
		.class(tone_class("bg", fill))
		.class(tone_class("text", ink))
}

/// The day a deadline falls on as a paper calendar leaf: weekday, day and
/// month, in the tax pages' orange.
fn leaf(raw: &str) -> Element {
	let Some(day) = civil(raw) else {
		return Text(date(raw)).class("w-14 shrink-0 text-base font-bold");
	};
	let (fill, ink) = crate::theme::ORANGE.badge();
	View()
		.aria_hidden(true)
		.class("w-14 shrink-0 items-center rounded-lg py-1")
		.class(tone_class("bg", fill))
		.child(
			Text(day.format("%a").to_string())
				.class("text-[0.8125rem] font-semibold")
				.class(tone_class("text", ink)),
		)
		.child(
			Text(day.format("%-d").to_string())
				.class(crate::theme::FIGURES)
				.class("text-xl leading-tight")
				.class(tone_class("text", ink)),
		)
		.child(
			Text(day.format("%b").to_string())
				.class("text-[0.8125rem] font-semibold")
				.class(tone_class("text", ink)),
		)
}

/// How soon, in the colour of how pressing: two weeks or less is coral,
/// two months sun, later mint.
fn countdown(days_left: i64) -> Element {
	let hue = if days_left <= 1 {
		crate::theme::CORAL
	} else if days_left <= 60 {
		crate::theme::SUN
	} else {
		crate::theme::MINT
	};
	// The card behind it is washed in the same hue, so the chip is filled
	// with the pen colour to stand out from it in both themes.
	Text(En.tax_upcoming_days_left(days_left))
		.class("self-start rounded-md px-2 text-center text-[0.8125rem] font-semibold")
		.class(tone_class("bg", hue.pen))
		.class(tone_class("text", crate::theme::PAPER))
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
		.child(
			View()
				.class("w-full gap-3 min-[900px]:grid min-[900px]:grid-cols-2")
				.children(
				items
					.iter()
					.take(if shown { items.len() } else { 4 })
					.enumerate()
					.map(|(index, d)| {
						let kind = match d.kind.as_str() {
							"payment" => En.tax_upcoming_kind_payment(),
							"filingAndPayment" => En.tax_upcoming_kind_filing_and_payment(),
							_ => En.tax_upcoming_kind_filing(),
						};
						let kind_hue = match d.kind.as_str() {
							"payment" => crate::theme::MINT,
							"filingAndPayment" => crate::theme::GRAPE,
							_ => crate::theme::TEAL,
						};
						let tags = View()
							.class("w-full flex-row flex-wrap items-center gap-1.5")
							.child(
								Text(date(&d.due_date))
									.class("pr-1 text-sm font-semibold")
									.class(tone_class("text", crate::theme::INK_2)),
							)
							.child(tag(kind, kind_hue))
							.child(tag(&En.tax_upcoming_period(&d.period_label), crate::theme::SLATE))
							.children(
								d.depends_on_profile
									.then(|| tag(En.tax_upcoming_depends_on_profile(), crate::theme::INDIGO)),
							)
							.children((d.grade != "primary").then(|| {
								tag(
									if d.grade == "secondary" {
										En.tax_secondary_source_badge()
									} else {
										En.tax_upcoming_inferred_badge()
									},
									// Not SUN: a card due within a fortnight is washed in it.
									crate::theme::PINK,
								)
							}));
						let body = View()
							.class("min-w-0 flex-1 gap-1")
							.child(
								View()
									.class("w-full flex-row items-start justify-between gap-2")
									.child(Text(d.title.clone()).class("min-w-0 flex-1 text-base font-semibold"))
									.child(countdown(d.days_left)),
							)
							.child(tags)
							.children(
								d.rolled_from
									.as_deref()
									.map(|s| Text(En.tax_upcoming_moved(&date(s))).class("w-full text-sm")),
							)
							.children(d.note.as_ref().map(|s| {
								Text(s.clone())
									.class("w-full text-sm")
									.class(tone_class("text", crate::theme::INK_2))
							}))
							.child(source(&En.tax_upcoming_source(&d.citation), &d.source));
						let card = View()
							.class("w-full flex-row items-start gap-3 px-4 pt-3 pb-1")
							.test_id(format!(
								"tax-deadline-{}-{}",
								d.id,
								d.due_date.replace('-', "")
							))
							.child(leaf(&d.due_date))
							.child(body);
						// Only how soon it is colours a card: today in red, the
						// next fortnight in yellow, the rest a calm blue.
						let urgency = if d.days_left <= 1 {
							crate::theme::CORAL
						} else if d.days_left <= 14 {
							crate::theme::SUN
						} else {
							crate::theme::SKY
						};
						crate::components::sketch::tall_card_sticker(urgency, 71 + index as i64, card)
					}),
			),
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
