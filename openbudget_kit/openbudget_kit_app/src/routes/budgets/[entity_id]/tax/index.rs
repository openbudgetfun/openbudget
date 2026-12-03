//! Tax overview for an entity. All calculations are supplied by Serverpod.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::tax::Caveat;
use openbudget_serverpod_client::tax::Report;

use crate::components::calm;
use crate::components::calm_ledger;
use crate::components::sketch::SketchButton;
use crate::components::sketch::sketch_card;
use crate::routes::Login;
use crate::routes::More;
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

fn preview_disclaimer() -> Element {
	Text("Preview: these figures have not yet been checked by a tax professional.")
}

fn guardrails(caveats: &[Caveat], open: RwSignal<bool>) -> Element {
	let mut view = View().class("gap-4");
	if !caveats.is_empty() {
		view = view.child(
			calm::action(format!("What we could not verify ({})", caveats.len()))
				.aria_expanded(open.get())
				.on_press(move || open.update(|value| *value = !*value)),
		);
		if open.get() {
			for caveat in caveats {
				view = view.child(Text(format!(
					"{}{}",
					if caveat.announced { "Announced: " } else { "" },
					caveat.text
				)));
			}
		}
	}
	view.child(Text(
		"Guidance only, not tax advice. Check figures with a qualified adviser before filing.",
	))
	.child(Text(
		"OpenBudget prepares figures; it does not file a return.",
	))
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
	let caveats_open = remember_keyed(&route.entity_id, || false);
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
			let mut body = View().class("gap-4");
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
                .child(calm::navigation_row("Set up taxes").on_press(move || nav.navigate(TaxProfile { entity_id: id.clone() })));
				}
				State::Ready(entity, report) => {
					let profile_nav = navigation.clone();
					let profile_id = route.entity_id.clone();
					body = body.child(calm::navigation_row("Tax profile").on_press(move || {
						profile_nav.navigate(TaxProfile {
							entity_id: profile_id.clone(),
						})
					}));
					let _ = entity;
					let mut stepper = View().class("flex-row items-center justify-between");
					for (label, offset) in [("Previous year", -1), ("Next year", 1)] {
						let nav = navigation.clone();
						let id = route.entity_id.clone();
						let s = session.clone();
						let year = report.start_year.checked_add(offset);
						if offset == 1 {
							stepper =
								stepper.child(Text(report.year_label.clone()).class("text-lg"));
						}
						stepper = stepper.child(
							calm::action(if offset == -1 { "‹" } else { "›" })
								.aria_label(label)
								.on_press(move || {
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
								}),
						);
					}
					let end = crate::services::books::stored_date(&report.year_end)
						.and_then(|date| date.pred_opt())
						.map(|date| date.format("%-d %b %Y").to_string())
						.unwrap_or_else(|| {
							crate::components::calm_forms::display_date(&report.year_end)
						});
					body = body.child(stepper).child(Text(format!(
						"{} to {end}",
						crate::components::calm_forms::display_date(&report.year_start)
					)));
					body = body.children((report.maturity == "preview").then(preview_disclaimer));
					let money = |amount| {
						openbudget_money::format_minor_for_code(amount, &report.currency_code)
					};
					body = body
						.child(sketch_card(
							View()
								.class("gap-2")
								.child(Text("Balance due"))
								.child(
									Text(money(report.balance_due_minor))
										.class(crate::theme::FIGURES)
										.class("text-3xl"),
								)
								.child(calm::data_row(
									"Total liability",
									None,
									&money(report.total_liability_minor),
								))
								.child(calm::data_row(
									"Already paid",
									None,
									&money(report.already_paid_minor),
								)),
						))
						.child(Text(format!(
							"Uncategorised entries: {}",
							report.uncategorized_count
						)));
					if !report.liabilities.is_empty() {
						body = body.child(calm::section_heading("Liabilities"));
					}
					for liability in &report.liabilities {
						body = body.child(calm_ledger::report_row(
							&liability.label,
							None,
							&money(liability.amount_minor),
						));
					}
					if !report.lines.is_empty() {
						body = body.child(calm::section_heading("Report lines"));
					}
					for line in &report.lines {
						body = body.child(calm_ledger::report_row(
							&line.label,
							line.report_reference.as_deref(),
							&money(line.amount_minor),
						));
					}
					body = body.child(guardrails(&report.caveats, caveats_open));
				}
			}
			body
		},
	);
	calm::page(
		Some(calm::back(
			navigation,
			"More",
			More {
				entity_id: route.entity_id.clone(),
			},
		)),
		None,
		"Taxes",
		body,
	)
}

#[cfg(test)]
mod tests {
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;

	use super::*;

	#[test]
	fn disclaimers_remain_visible_when_caveats_are_closed() {
		let owner = reactive_graph::owner::Owner::new();
		let open = owner.with(|| RwSignal::new(false));
		let mut tester = WidgetTester::new(
			move || {
				For(
					move || vec![open.get()],
					|value| *value,
					move |_| {
						View().child(preview_disclaimer()).child(guardrails(
							&[Caveat {
								text: "An unverified fact".into(),
								announced: false,
							}],
							open,
						))
					},
				)
			},
			390.0,
			844.0,
		)
		.unwrap();
		for disclaimer in [
			"Preview: these figures have not yet been checked by a tax professional.",
			"Guidance only, not tax advice. Check figures with a qualified adviser before filing.",
			"OpenBudget prepares figures; it does not file a return.",
		] {
			tester.get_by_text(disclaimer).unwrap();
		}
		assert!(
			tester
				.query_by_text("An unverified fact")
				.unwrap()
				.is_none()
		);
		tester
			.tap(&Finder::label("What we could not verify (1)"))
			.unwrap();
		tester.get_by_text("An unverified fact").unwrap();
	}

	#[test]
	fn long_report_labels_keep_figures_on_the_right() {
		let tester = WidgetTester::new(
			|| {
				calm_ledger::report_row(
					"Total profits before deductions and reliefs",
					Some("CT600 box 235"),
					"£123.45",
				)
			},
			342.0,
			844.0,
		)
		.unwrap();
		let label = tester
			.find(&Finder::text("Total profits before deductions and reliefs"))
			.unwrap()
			.frame;
		let amount = tester.find(&Finder::text("£123.45")).unwrap().frame;
		assert!(label.x + label.width <= amount.x);
		assert!((amount.x + amount.width - 342.0).abs() < 1.0);
	}
}
