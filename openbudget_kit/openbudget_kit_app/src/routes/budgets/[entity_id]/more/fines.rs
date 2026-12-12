//! Fines and fees: the letters being tracked, what each costs today, by
//! when, what missing that date costs, and how to act; and what fines and
//! fees cost over the last year, per currency.
//!
//! Nothing here pays, challenges or submits anything. Marking a letter
//! paid or challenged only records what the person did.

use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::format_minor_for_code;
use openbudget_serverpod_client::FineReview;
use openbudget_serverpod_client::Notice;
use openbudget_serverpod_client::NoticeStatus;
use openbudget_serverpod_client::UpdateNotice;

use super::index::More;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::intake;
use crate::navigation;
use crate::routes::Assistant;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::entity_today;
use crate::services::notices;
use crate::services::notices::Outlook;
use crate::services::notices::due_name;
use crate::services::session;
use crate::services::tasks;
use crate::theme::GUTTER;
use crate::theme::INK_2;
use crate::theme::OVERSPENT_PEN;

/// The months a review covers.
const REVIEW_MONTHS: i64 = 12;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct FinesAndFees {
	pub entity_id: String,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Load {
	#[default]
	Pending,
	Ready,
	Failed,
}

#[derive(Clone, Default)]
struct State {
	notices: Vec<Notice>,
	load: Load,
	review: Option<FineReview>,
	/// The notice a change is being saved for.
	saving: Option<String>,
	/// The notice whose last change failed.
	failed: Option<String>,
}

/// What a press on a notice records.
#[derive(Clone)]
enum Change {
	Paid(i64),
	Status(NoticeStatus),
	Remind(bool),
	Stop,
}

#[derive(Clone)]
struct Screen {
	route: FinesAndFees,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	today: NaiveDate,
	state: RwSignal<State>,
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.navigation.current() == AppRoute::FinesAndFees(self.route.clone())
			&& self.state.try_with_untracked(|_| ()).is_some()
	}

	fn load(&self) {
		if !self.active() {
			return;
		}
		self.state.update(|state| state.load = Load::Pending);
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let listed = screen
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move { client.list_notices(&token, &entity_id, false).await }
				})
				.await;
			let review = screen
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move {
						client
							.review_fines_and_fees(&token, &entity_id, REVIEW_MONTHS)
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				match listed {
					Ok(notices) => {
						state.notices = notices;
						state.load = Load::Ready;
					}
					Err(_) => state.load = Load::Failed,
				}
				// The review is extra: the letters show without it.
				state.review = review.ok();
			});
		});
	}

	fn change(&self, notice_id: String, change: Change) {
		if !self.active() || self.state.with_untracked(|state| state.saving.is_some()) {
			return;
		}
		self.state.update(|state| {
			state.saving = Some(notice_id.clone());
			state.failed = None;
		});
		let screen = self.clone();
		let today = notices::wire_date(self.today);
		tasks::spawn(async move {
			let saved = screen
				.session
				.request(|client, token| {
					let (notice_id, change, today) =
						(notice_id.clone(), change.clone(), today.clone());
					async move {
						let update = match change {
							Change::Stop => return client.delete_notice(&token, &notice_id).await,
							Change::Paid(minor) => UpdateNotice {
								status: Some(NoticeStatus::Paid),
								paid_minor: Some(minor),
								paid_on: Some(today),
								..Default::default()
							},
							Change::Status(status) => UpdateNotice {
								status: Some(status),
								..Default::default()
							},
							Change::Remind(on) => UpdateNotice {
								remind_by_email: Some(on),
								..Default::default()
							},
						};
						client.update_notice(&token, &notice_id, &update).await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			let ok = saved.is_ok();
			screen.state.update(|state| {
				state.saving = None;
				if !ok {
					state.failed = Some(notice_id.clone());
				}
			});
			if ok {
				screen.load();
			}
		});
	}
}

#[component]
pub fn Page(route: &FinesAndFees, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let today = session
		.budget_entity(&route.entity_id)
		.and_then(|entity| entity_today(&entity.time_zone))
		.or_else(|| entity_today("UTC"))
		.unwrap_or_default();
	let key = (&route.entity_id, generation, session.jot.notices_revision());
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session: session.clone(),
		generation,
		today,
		state: remember_keyed(&key, State::default),
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load());
	let state = screen.state.get();

	let back = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::back_action("More").on_press(move || {
			navigation::return_to(
				&navigation,
				More {
					entity_id: entity_id.clone(),
				},
			)
		})
	};
	let scan = {
		let session = session.clone();
		let navigation = navigation.clone();
		crate::components::sketch::SketchPrimary(En.notices_scan())
			.class("w-full min-[600px]:w-auto shrink-0")
			.on_press(move || {
				intake::pick(&session, &navigation, intake::Source::Camera, None);
			})
	};
	let guide = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		crate::components::ledger_layout::quiet_action(
			En.jot_open_guide(),
			crate::components::ledger_icons::Icon::Guide,
		)
		.on_press(move || {
			navigation.navigate(Assistant {
				entity_id: entity_id.clone(),
			})
		})
	};
	let letters = match state.load {
		Load::Pending if state.notices.is_empty() => calm::status(En.notices_loading()),
		Load::Failed => {
			let screen = screen.clone();
			calm::error_retry(En.notices_load_failed(), move || screen.load())
		}
		_ if state.notices.is_empty() => {
			calm::empty_card(
				crate::components::ledger_icons::Icon::Alert,
				crate::theme::CORAL,
				En.notices_empty(),
				None,
			)
		}
		_ => View()
			.role(Role::List)
			.aria_label(En.notices_title())
			.class("w-full gap-5")
			.children(
				state
					.notices
					.iter()
					.map(|notice| letter(&screen, notice, &state)),
			),
	};
	let header = View()
		.class("w-full gap-1.5")
		.child(back.class("self-start"))
		.child(
			View()
				.class("w-full flex-row flex-wrap items-start justify-between gap-x-6 gap-y-2")
				.child(
					View()
						.class("min-w-0 flex-1 gap-1")
						.child(calm::title_in(En.notices_title(), crate::theme::CORAL))
						.child(
							Text(En.notices_intro())
								.class("max-w-2xl text-sm min-[900px]:text-base")
								.class(crate::theme::LARGE_LEADING)
								.class(tone_class("text", INK_2)),
						),
				)
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-3")
						.child(guide)
						.child(scan),
				),
		);
	let content = View()
		.class("w-full gap-5 min-[1024px]:flex-row min-[1024px]:items-start")
		.child(View().class("min-w-0 flex-1 gap-4").child(letters))
		.children(state.review.as_ref().map(|review| {
			View()
				.class("w-full shrink-0 gap-4 min-[1024px]:w-[24rem]")
				.child(savings(review))
		}));
	ScrollView().class("h-full w-full shrink-0").child(
		calm::column("max-w-[70rem]")
			.class(GUTTER)
			.class("gap-3 pb-6")
			.child(header)
			.child(content)
			.child(
				View()
					.class("rounded-xl border px-4 py-3")
					.class(tone_class("border", crate::theme::RULE))
					.class(tone_class("bg", crate::theme::MIST))
					.child(
						Text(En.notices_guidance())
							.class("text-sm")
							.class(crate::theme::LARGE_LEADING)
							.class(tone_class("text", INK_2)),
					),
			),
	)
}

/// One tracked letter: framed as a Skribble notice card with its current cost,
/// visual price ladder, deadlines, steps, and clear action buttons.
fn letter(screen: &Screen, notice: &Notice, state: &State) -> Element {
	use crate::components::charts::Stage;
	use crate::components::charts::StageStrip;
	use crate::components::ledger_icons::Icon;

	let today = screen.today;
	let outlook = notices::outlook(notice, today);
	let prices = notices::prices(notice, today);
	let currency = notice.currency_code.as_str();
	let money = |minor: i64, up_to: bool| {
		let amount = format_minor_for_code(minor, currency);
		if up_to {
			En.notices_up_to(&amount)
		} else {
			amount
		}
	};
	let id = notice.id.clone().unwrap_or_default();
	let saving = state.saving.as_deref() == Some(id.as_str());
	let busy = state.saving.is_some();

	let due = outlook.due_now.map(|minor| {
		let amount = money(minor, outlook.due_now_up_to);
		match outlook.holds_until {
			Some(until) => En.notices_due_until(&amount, &due_name(until, today)),
			None => En.notices_due(&amount),
		}
	});
	let urgent_days = outlook.holds_until.map(|until| {
		match notices::days_left(until, today) {
			0 => En.notices_due_today().to_owned(),
			1 => En.notices_one_day().to_owned(),
			days => En.notices_days_left(&days.to_string()),
		}
	});
	let miss = miss_line(&outlook, today, currency);

	// Below the rail breakpoint, give each price and date its own line.
	let current_stage = prices.iter().position(|price| price.now).unwrap_or(0);
	let stage_strip = (notice.stages.len() > 1).then(|| {
		let stages = notice
			.stages
			.iter()
			.enumerate()
			.map(|(idx, stage)| {
				let when = prices
					.get(idx)
					.map(|p| p.when.clone())
					.unwrap_or_else(|| "Later".to_owned());
				Stage {
					minor: stage.amount_minor,
					when,
					up_to: stage.up_to,
				}
			})
			.collect();
		StageStrip {
			test_id: format!("notice-stages-{id}"),
			words: En.notice_prices_heading().to_owned(),
			currency: currency.to_owned(),
			stages,
			current: current_stage,
		}
		.render()
		.class("hidden min-[600px]:flex")
	});

	let deadlines = notice
		.deadlines
		.iter()
		.filter_map(|deadline| Some((deadline, notices::civil(&deadline.due_on)?)))
		.filter(|(_, day)| *day >= today)
		.map(|(deadline, day)| {
			let left = match notices::days_left(day, today) {
				0 => En.notices_due_today().to_owned(),
				1 => En.notices_one_day().to_owned(),
				days => En.notices_days_left(&days.to_string()),
			};
			let source = if deadline.from_letter {
				En.notices_from_letter()
			} else {
				En.notices_worked_out()
			};
			let soon = notices::days_left(day, today) <= 7;
			let (badge_bg, badge_ink) = if soon {
				crate::theme::SUN.badge()
			} else {
				(crate::theme::MIST_2, crate::theme::INK_2)
			};
			View()
				.role(Role::ListItem)
				.class("relative gap-1 py-1.5 min-[600px]:flex-row min-[600px]:items-center min-[600px]:gap-2")
				.child(calm::row_rule(Rule::Light))
				.child(
					View()
						.class("min-w-0 gap-0.5 min-[600px]:flex-1")
						.child(
							Text(En.notices_deadline(
								notices::action_label(deadline.action),
								&due_name(day, today),
							))
							.class("text-sm min-[900px]:text-base font-semibold"),
						)
						.child(
							Text(source.to_owned())
								.class("text-[0.8125rem]")
								.class(tone_class("text", INK_2)),
						),
				)
				.child(
					View()
						.class("self-start shrink-0 rounded-md px-2.5 py-0.5 min-[600px]:self-center")
						.class(tone_class("bg", badge_bg))
						.child(
							Text(left)
								.class("text-[0.8125rem] font-bold")
								.class(tone_class("text", badge_ink)),
						),
				)
		})
		.collect::<Vec<_>>();
	let steps = notice.steps.clone().unwrap_or_default();
	let how = outlook
		.next_deadline
		.as_ref()
		.map(|(deadline, _)| notices::action_how(deadline.action));

	let act_pill = |label: String, change: Change, primary_style: bool| {
		let screen = screen.clone();
		let id = id.clone();
		let (bg, border, ink) = if primary_style {
			let (wash, words) = crate::theme::MINT.badge();
			(wash, crate::theme::MINT.pen, words)
		} else {
			(crate::theme::PAPER, crate::theme::CONTROL, crate::theme::INK)
		};
		Pressable(label.clone())
			.enabled(!busy)
			.class("min-h-11 shrink-0 items-center justify-center rounded-lg border-2 px-3.5 py-1.5")
			.class(tone_class("bg", bg))
			.class(tone_class("border", border))
			.class(tone_class("hover:bg", crate::theme::MIST_2))
			.on_press(move || screen.change(id.clone(), change.clone()))
			.child(
				Text(label)
					.class("text-sm font-bold")
					.class(tone_class("text", ink)),
			)
	};
	let act_quiet = |label: String, change: Change| {
		let screen = screen.clone();
		let id = id.clone();
		calm::action(label)
			.enabled(!busy)
			.on_press(move || screen.change(id.clone(), change.clone()))
	};
	let paid = match outlook.due_now {
		Some(minor) if minor > 0 => act_pill(
			En.notices_paid(&format_minor_for_code(minor, currency)),
			Change::Paid(minor),
			true,
		),
		_ => act_pill(
			En.notices_done().into(),
			Change::Status(NoticeStatus::Closed),
			true,
		),
	};
	let challenged = (notice.status == NoticeStatus::Open).then(|| {
		act_pill(
			En.notices_challenged().into(),
			Change::Status(NoticeStatus::Challenged),
			false,
		)
	});
	let remind = act_quiet(
		if notice.remind_by_email {
			En.notices_remind_on()
		} else {
			En.notices_remind_off()
		}
		.into(),
		Change::Remind(!notice.remind_by_email),
	);

	let (urgency_bg, urgency_ink) = crate::theme::CORAL.badge();
	let show_phone_prices = stage_strip.is_some() && !prices.is_empty();
	let card = View()
		.class("relative w-full overflow-hidden rounded-lg border-2")
		.class(tone_class("border", crate::theme::CORAL.pen))
		.class(tone_class("bg", crate::theme::PAPER))
		.child(
			View()
				.class("gap-2 px-3 py-3 min-[600px]:flex-row min-[600px]:items-start min-[600px]:gap-3 min-[600px]:px-5")
				.class(tone_class("bg", crate::theme::CORAL.wash))
				.child(
					View()
						.class("min-w-0 gap-0.5 min-[600px]:flex-1")
						.child(
							Heading(2, notice.issuer.clone())
								.class(crate::theme::DISPLAY)
								.class("text-2xl")
								.class(crate::theme::LEADING),
						)
						.child(
							Text(match &notice.reference {
								Some(reference) => {
									format!(
										"{} · {}",
										notices::kind_label(notice.kind),
										En.notices_reference(reference)
									)
								}
								None => notices::kind_label(notice.kind).to_owned(),
							})
							.class("text-sm")
							.class(tone_class("text", INK_2)),
						),
				)
				.children(outlook.due_now.map(|minor| {
					let due_ink = crate::theme::OPENBUDGET.on(crate::theme::WAITING_MARKER);
					View()
						.class("flex-row flex-wrap items-center justify-between gap-1 min-[600px]:flex-col min-[600px]:items-end")
						.child(
							View()
								.class("max-w-full flex-row items-center gap-1.5 rounded-md border px-2.5 py-0.5")
								.class(tone_class("border", crate::theme::SUN.pen))
								.class(tone_class("bg", crate::theme::WAITING_MARKER))
								.child(Icon::Alert.draw("size-4 shrink-0", due_ink))
								.child(
									Text(money(minor, outlook.due_now_up_to))
										.class(crate::theme::FIGURES)
										.class("min-w-0 shrink text-lg font-bold min-[600px]:text-xl")
										.class(crate::theme::LARGE_LEADING)
										.class(tone_class("text", due_ink)),
								),
						)
						.children(urgent_days.map(|days| {
							View()
								.class("rounded-md px-2 py-0.5")
								.class(tone_class("bg", urgency_bg))
								.child(
									Text(days)
										.class("text-[0.8125rem] font-bold")
										.class(tone_class("text", urgency_ink)),
								)
						}))
				})),
		)
		.child(calm::rule(Rule::Light))
		.child(
			View()
				.class("gap-2.5 px-3 py-3 min-[600px]:px-5")
				.children(
					(notice.status == NoticeStatus::Challenged)
						.then(|| Text(En.notices_challenged_status()).class("text-base font-semibold")),
				)
				.child(
					View()
						.class("gap-0.5")
						.children(due.map(|due| Text(due).class("text-base font-bold")))
						.children(miss.map(|miss| {
							View()
								.class("flex-row items-center gap-1.5")
								.child(Icon::Alert.draw("size-4 shrink-0", OVERSPENT_PEN))
								.child(
									Text(miss)
										.class("min-w-0 flex-1 text-sm min-[900px]:text-base font-semibold")
										.class(tone_class("text", OVERSPENT_PEN)),
								)
						})),
				)
				.children(stage_strip)
				.children(show_phone_prices.then(|| {
					View()
						.role(Role::List)
						.aria_label(En.notice_prices_heading())
						.class("rounded-lg border px-3.5 py-2.5 gap-2 min-[600px]:hidden")
						.class(tone_class("border", crate::theme::RULE))
						.class(tone_class("bg", crate::theme::MIST))
						.children(prices.iter().map(|price| {
							View()
								.role(Role::ListItem)
								.class("gap-0.5")
								.child(
									Text(if price.now {
										format!("{} ({})", price.when, En.notice_price_now())
									} else {
										price.when.clone()
									})
									.class(if price.now {
										"text-sm font-bold"
									} else {
										"text-sm"
									}),
								)
								.child(
									Text(price.amount.clone())
										.class(crate::theme::FIGURES)
										.class("text-sm"),
								)
						}))
				}))
				.children(notices::escalation(notice.kind).map(|warning| {
					Text(warning.to_owned())
						.class("text-sm")
						.class(crate::theme::LARGE_LEADING)
						.class(tone_class("text", INK_2))
				}))
				.children((!deadlines.is_empty()).then(|| {
					View()
						.class("gap-0.5")
						.child(
							Text("Key deadlines")
								.class("text-[0.8125rem] font-bold tracking-wider")
								.class(tone_class("text", crate::theme::INK_3)),
						)
						.child(View().role(Role::List).children(deadlines))
				}))
				.children((!steps.is_empty()).then(|| {
					View()
						.class("gap-1 rounded-lg border px-3.5 py-2.5")
						.class(tone_class("border", crate::theme::RULE))
						.class(tone_class("bg", crate::theme::MIST))
						.child(Heading(3, En.notices_steps_heading()).class("text-sm min-[900px]:text-base font-bold"))
						.child(
							View()
								.role(Role::List)
								.class("gap-0.5")
								.children(steps.iter().enumerate().map(|(n, step)| {
									Text(format!("{}. {step}", n + 1))
										.role(Role::ListItem)
										.class("text-sm")
										.class(crate::theme::LARGE_LEADING)
								})),
						)
						.children(how.map(|how| {
							Text(how.to_owned())
								.class("pt-0.5 text-[0.8125rem]")
								.class(crate::theme::LARGE_LEADING)
								.class(tone_class("text", INK_2))
						}))
				}))
				.child(calm::rule(Rule::Light))
				.child(
					View()
						.class("gap-2 min-[600px]:flex-row min-[600px]:flex-wrap min-[600px]:items-center")
						.child(paid)
						.children(challenged)
						.child(act_quiet(
							En.notices_cancelled().into(),
							Change::Status(NoticeStatus::Cancelled),
						))
						.child(remind)
						.child(act_quiet(En.notices_stop().into(), Change::Stop)),
				)
				.children(saving.then(|| calm::status(En.notices_loading())))
				.children(
					(state.failed.as_deref() == Some(id.as_str()))
						.then(|| Alert(En.notices_save_failed())),
				),
		);
	View()
		.role(Role::ListItem)
		.class("relative w-full pb-[5px] pr-[5px]")
		.child(
			View()
				.aria_hidden(true)
				.class("absolute top-[5px] left-[5px] right-0 bottom-0 rounded-lg border-2")
				.class(tone_class("border", crate::theme::CORAL.pen))
				.class(tone_class("bg", crate::theme::CORAL.fill)),
		)
		.child(card)
}

/// "Missing Monday 14 December costs £40.00 more."
fn miss_line(outlook: &Outlook, today: NaiveDate, currency: &str) -> Option<String> {
	let cost = outlook.miss_cost()?;
	let until = outlook.holds_until?;
	let amount = format_minor_for_code(cost, currency);
	let amount = if outlook.next_up_to {
		En.notices_up_to(&amount)
	} else {
		amount
	};
	Some(En.notices_miss(&due_name(until, today), &amount))
}

/// What fines and fees cost over the review's months, framed as a Skribble
/// summary sticker card matching Reflect and Books.
fn savings(review: &FineReview) -> Element {
	let months = review.months.to_string();
	let lines = review.currencies.iter().map(|currency| {
		let code = currency.currency_code.as_str();
		let money = |minor: i64| format_minor_for_code(minor, code);
		View()
			.class("gap-2")
			.child(
				Text(money(currency.spent_minor))
					.class(crate::theme::FIGURES)
					.class("text-3xl")
					.class(crate::theme::LARGE_LEADING),
			)
			.child(
				Text(En.notices_spent(&money(currency.spent_minor), &months))
					.class("text-sm font-semibold"),
			)
			.children((currency.could_have_saved_up_to_minor > 0).then(|| {
				Text(En.notices_could_have_kept(
					&money(currency.could_have_saved_up_to_minor),
					&money(currency.monthly_up_to_minor),
				))
				.class("text-sm")
				.class(crate::theme::LARGE_LEADING)
				.class(tone_class("text", INK_2))
			}))
			.children((currency.has_saved_minor > 0).then(|| {
				Text(En.notices_has_kept(&money(currency.has_saved_minor)))
					.class("text-sm font-semibold")
					.class(tone_class("text", crate::theme::FUNDED_PEN))
			}))
	});
	let face = View()
		.class("gap-2.5 px-4 py-4")
		.child(
			Heading(2, En.notices_savings_heading().to_uppercase())
				.class("text-[0.8125rem] font-bold tracking-wider")
				.class(tone_class("text", crate::theme::SUN.pen)),
		)
		.children(
			review
				.currencies
				.is_empty()
				.then(|| Text(En.notices_none_found(&months)).class("text-base")),
		)
		.children(lines)
		.children(review.assumptions.iter().map(|assumption| {
			Text(assumption.clone())
				.class("pt-1 text-[0.8125rem]")
				.class(crate::theme::LARGE_LEADING)
				.class(tone_class("text", INK_2))
		}));
	crate::components::sketch::sticker(crate::theme::SUN, 149, face)
}

#[cfg(test)]
mod tests {
	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;
	use openbudget_serverpod_client::Client;
	use openbudget_serverpod_client::Environment;

	use super::*;

	const ISSUER: &str = "North Borough Council Parking and Traffic Enforcement Services";

	fn card(width: f32) -> WidgetTester {
		let notice: Notice = serde_json::from_value(serde_json::json!({
			"id": "pcn", "entityId": "home", "kind": "councilPcn", "status": "open",
			"issuer": ISSUER, "reference": "PCN-2026-1234567890-9876543210",
			"currencyCode": "GBP", "fullAmountMinor": 2469134, "issuedOn": "2026-12-01",
			"remindByEmail": true,
			"stages": [
				{"amountMinor": 1234567, "until": "2026-12-14"},
				{"amountMinor": 2469134, "until": "2026-12-28"},
				{"amountMinor": 3703701, "upTo": true}
			],
			"deadlines": [
				{"action": "challenge", "dueOn": "2026-12-28", "fromLetter": true},
				{"action": "pay", "dueOn": "2026-12-28"}
			]
		}))
		.unwrap();
		let owner = reactive_graph::owner::Owner::new();
		let route = FinesAndFees {
			entity_id: notice.entity_id.clone(),
		};
		let screen = Screen {
			navigation: Navigation::new(route.clone()),
			route,
			session: session::Session::new(
				Client::new(Environment::Dev, Some("http://127.0.0.1:1/")).unwrap(),
			),
			generation: 0,
			today: NaiveDate::from_ymd_opt(2026, 12, 12).unwrap(),
			state: owner.with(|| RwSignal::new(State::default())),
		};
		// Use the page gutters and enough height to inspect the whole scrolling card.
		WidgetTester::new(
			move || {
				owner.with(|| {
					View()
						.class(GUTTER)
						.child(letter(&screen, &notice, &State::default()))
				})
			},
			width,
			2400.0,
		)
		.unwrap()
	}

	#[test]
	fn phone_notice_keeps_the_heading_prices_deadlines_and_actions_in_bounds() {
		for width in [320.0, 390.0] {
			let tester = card(width);
			let frame = |finder| {
				let frame = tester.find(&finder).unwrap().frame;
				assert!(
					frame.x >= 0.0 && frame.x + frame.width <= width,
					"{finder:?} {frame:?}"
				);
				frame
			};
			let text = |words: &str| frame(Finder::text(words));
			let heading = frame(Finder::aria_role(Role::Heading, ISSUER));
			let reference =
				text("Parking penalty from a council · Reference PCN-2026-1234567890-9876543210");
			assert!(heading.width >= width - 80.0);
			let days = text("2 days left");
			assert!(days.y >= reference.y + reference.height);
			assert!(
				tester
					.find_all(&Finder::test_id("notice-stages-pcn"))
					.is_empty()
			);
			frame(Finder::aria_role(Role::List, En.notice_prices_heading()));
			let amounts = tester.find_all(&Finder::text("£12,345.67"));
			assert_eq!(amounts.len(), 2);
			assert!(amounts[0].frame.y >= reference.y + reference.height);
			assert!(amounts[1].frame.y > text("Until Monday 14 December (now)").y);
			assert!(text("£24,691.34").y > text("Until Monday 28 December").y);
			assert!(text("up to £37,037.01").y > text("After that").y);
			let challenge = text("Challenge it by Monday 28 December");
			let pay = text("Pay it by Monday 28 December");
			assert!(pay.y >= challenge.y + challenge.height);
			let mut bottom = pay.y + pay.height;
			for label in [
				"I've paid £12,345.67",
				En.notices_challenged(),
				En.notices_cancelled(),
				En.notices_remind_on(),
				En.notices_stop(),
			] {
				let button = frame(Finder::aria_role(Role::Button, label));
				assert!(
					button.y >= bottom && button.height >= 44.0,
					"{label} {button:?}"
				);
				bottom = button.y + button.height;
			}
		}
	}

	#[test]
	fn wider_notices_show_the_chart_without_a_duplicate_price_list() {
		for width in [600.0, 1280.0] {
			let tester = card(width);
			tester.find(&Finder::test_id("notice-stages-pcn")).unwrap();
			assert!(
				tester
					.find_all(&Finder::aria_role(Role::List, En.notice_prices_heading()))
					.is_empty()
			);
		}
	}
}
