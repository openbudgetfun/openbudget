//! Tax overview for an entity. All calculations are supplied by Serverpod.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::tax::Report;

use crate::components::sketch::SketchButton;
use crate::components::sketch::sketch_card;
use crate::routes::Home;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::TaxProfile;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Tax {
	pub entity_id: String,
}

#[derive(Clone)]
enum State {
	Loading,
	Missing(Entity),
	Unsupported(Entity),
	Ready(Entity, Report),
	Error(Option<i32>),
}

fn load(
	session: session::Session,
	navigation: Navigation,
	id: String,
	year: Option<i32>,
	state: RwSignal<State>,
	generation: RwSignal<u64>,
) {
	let session_generation = session.generation();
	let next = generation.get_untracked().wrapping_add(1);
	generation.set(next);
	state.set(State::Loading);
	tasks::spawn(async move {
		let entity_id = id.clone();
		let result = session
			.request(move |client, token| {
				let entity_id = entity_id.clone();
				async move {
					let entity = client.entity(&token, &entity_id).await?;
					if entity.country_code != "GB"
						|| !matches!(
							entity.kind,
							openbudget_serverpod_client::EntityKind::Individual
								| openbudget_serverpod_client::EntityKind::Company
						) {
						return Ok(State::Unsupported(entity));
					}
					if client.tax_profile(&token, &entity_id).await?.is_none() {
						return Ok(State::Missing(entity));
					}
					let report = client.tax_report(&token, &entity_id, year).await?;
					Ok(State::Ready(entity, report))
				}
			})
			.await;
		if navigation.current() != crate::routes::Route::Tax(Tax { entity_id: id })
			|| generation.get() != next
			|| session.generation() != session_generation
		{
			return;
		}
		state.set(result.unwrap_or(State::Error(year)));
	});
}

#[component]
pub fn Page(route: &Tax, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if !session.is_signed_in() {
		let nav = navigation.clone();
		return View()
			.child(Text("Sign in to see your taxes."))
			.child(SketchButton("Sign in").on_press(move || nav.replace(Login)));
	}
	let state = remember_keyed(&route.entity_id, || State::Loading);
	let generation = remember_keyed(&route.entity_id, || 0_u64);
	let init_session = session.clone();
	let init_nav = navigation.clone();
	let init_id = route.entity_id.clone();
	let _started = remember_keyed(&route.entity_id, move || {
		load(init_session, init_nav, init_id, None, state, generation);
		true
	});
	let render_nav = navigation.clone();
	let render_id = route.entity_id.clone();
	let body = For(
		move || vec![state.get()],
		|s| {
			match s {
				State::Loading => 0,
				State::Missing(_) => 1,
				State::Unsupported(_) => 2,
				State::Ready(_, r) => i64::from(r.start_year) + 10,
				State::Error(y) => i64::from(y.unwrap_or(0)) - 10000,
			}
		},
		move |current_state| {
			let navigation = render_nav.clone();
			let route = Tax {
				entity_id: render_id.clone(),
			};
			let mut body = View().class("gap-4").child(
				Heading(1, "Taxes")
					.class("text-3xl")
					.class(crate::theme::DISPLAY),
			);
			match current_state {
				State::Loading => body = body.child(Text("Loading taxes…")),
				State::Error(year) => {
					let nav = navigation.clone();
					let id = route.entity_id.clone();
					let s = session.clone();
					body = body
						.child(Text(
							"Could not load taxes. Try again or choose another year.",
						))
						.child(SketchButton("Retry").on_press(move || {
							load(s.clone(), nav.clone(), id.clone(), year, state, generation)
						}));
				}
				State::Unsupported(entity) => {
					body = body
						.child(Text(format!("{} · {}", entity.name, entity.country_code)))
						.child(Text(
							"Tax preparation is available here for UK individual and company entities.",
						))
				}
				State::Missing(entity) => {
					let nav = navigation.clone();
					let id = route.entity_id.clone();
					body = body.child(Text(format!("{} · {}", entity.name, entity.country_code)))
                .child(Heading(2, "Set up taxes").class(crate::theme::DISPLAY))
                .child(Text("Choose your country and how you file, then tag envelopes and transactions so OpenBudget can work out your tax position."))
                .child(SketchButton("Set up taxes").on_press(move || nav.navigate(TaxProfile { entity_id: id.clone() })));
				}
				State::Ready(entity, report) => {
					let profile_nav = navigation.clone();
					let profile_id = route.entity_id.clone();
					body = body.child(SketchButton("Tax profile").on_press(move || {
						profile_nav.navigate(TaxProfile {
							entity_id: profile_id.clone(),
						})
					}));
					body = body
						.child(Text(format!(
							"{} · {} · {:?}",
							entity.name, report.jurisdiction, entity.kind
						)))
						.child(Text(format!(
							"{} · {} to {} (end exclusive)",
							report.year_label,
							report
								.year_start
								.split('T')
								.next()
								.unwrap_or(&report.year_start),
							report
								.year_end
								.split('T')
								.next()
								.unwrap_or(&report.year_end)
						)));
					for (label, offset) in [("Previous year", -1), ("Next year", 1)] {
						let nav = navigation.clone();
						let id = route.entity_id.clone();
						let s = session.clone();
						let year = report.start_year.checked_add(offset);
						body = body.child(SketchButton(label).on_press(move || {
							if let Some(year) = year {
								load(
									s.clone(),
									nav.clone(),
									id.clone(),
									Some(year),
									state,
									generation,
								);
							}
						}));
					}
					if report.maturity == "preview" {
						body = body.child(Text(
							"Preview: these figures have not yet been checked by a tax professional.",
						));
					}
					let money = |amount| {
						openbudget_money::format_minor_for_code(amount, &report.currency_code)
					};
					body = body
						.child(sketch_card(
							Text(format!(
								"Total liability: {} · Already paid: {} · Balance due: {}",
								money(report.total_liability_minor),
								money(report.already_paid_minor),
								money(report.balance_due_minor)
							))
							.class(crate::theme::FIGURES),
						))
						.child(Text(format!(
							"Uncategorised entries: {}",
							report.uncategorized_count
						)))
						.child(Heading(2, "Liabilities").class(crate::theme::DISPLAY));
					for liability in &report.liabilities {
						body = body.child(
							Text(format!(
								"{}: {}",
								liability.label,
								money(liability.amount_minor)
							))
							.class(crate::theme::FIGURES),
						);
					}
					body = body.child(Heading(2, "Report lines").class(crate::theme::DISPLAY));
					for line in &report.lines {
						body = body.child(
							Text(format!(
								"{}{}: {}",
								line.label,
								line.report_reference
									.as_ref()
									.map(|r| format!(" ({r})"))
									.unwrap_or_default(),
								money(line.amount_minor)
							))
							.class(crate::theme::FIGURES),
						);
					}
					if !report.caveats.is_empty() {
						body = body.child(
							Heading(2, "What we could not verify").class(crate::theme::DISPLAY),
						);
					}
					for caveat in &report.caveats {
						body = body.child(Text(format!(
							"{}{}",
							if caveat.announced { "Announced: " } else { "" },
							caveat.text
						)));
					}
					body = body
						.child(Text(
							"Guidance only, not tax advice. Check figures with a qualified adviser before filing.",
						))
						.child(Text(
							"OpenBudget prepares figures; it does not file a return.",
						));
				}
			}
			body
		},
	);
	let home = navigation.clone();
	ScrollView()
		.class("p-6")
		.child(body.child(SketchButton("Entities").on_press(move || home.navigate(Home))))
}
