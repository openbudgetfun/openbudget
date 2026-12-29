//! Fines and fees: the letters being tracked, what each costs today, by
//! when, what missing that date costs, and how to act; and what fines and
//! fees cost over the last year, per currency.
//!
//! Nothing here pays, challenges or submits anything. Marking a letter
//! paid or challenged only records what the person did.

use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::format_minor_for_code;
use openbudget_api::FineReview;
use openbudget_api::Notice;
use openbudget_api::NoticeStatus;
use openbudget_api::UpdateNotice;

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
	let key = (&route.entity_id, generation, session.jot().notices_revision());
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
		// Nothing tracked is good news: a calm mint page with the scan
		// inside it and what a letter will show, never a warning.
		_ if state.notices.is_empty() => {
			use crate::components::ledger_icons::Icon;
			let session = session.clone();
			let navigation = navigation.clone();
			calm::empty_hero(
				Icon::Camera,
				crate::theme::MINT,
				En.notices_empty_headline(),
				En.notices_empty(),
				Some(
					crate::components::sketch::SketchPrimary(En.notices_scan())
						.class("self-start")
						.on_press(move || {
							intake::pick(&session, &navigation, intake::Source::Camera, None);
						}),
				),
				&[
					(Icon::Recurring, "Every date", "The reply and payment dates, with a reminder"),
					(Icon::Wallet, "What it costs", "The price now and what paying early keeps"),
					(Icon::Check, "What to do", "The next step for each letter"),
				],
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
					// A basis wider than a phone's half, so the actions wrap
					// under the title there rather than squeezing it.
					View()
						.class("min-w-0 flex-1 basis-[22rem] gap-1")
						.child(calm::title_in(En.notices_title(), crate::theme::CORAL))
						.child(
							Text(En.notices_intro())
								.class("max-w-2xl text-sm min-[900px]:text-base")
								.class(crate::theme::LARGE_LEADING)
								.class(crate::theme::TEXT_INK_2),
						),
				)
				.child(
					View()
						// A phone's full-width Scan needs a full-width row to
						// measure against, or it runs past the column.
						.class("w-full flex-row flex-wrap items-center gap-3 pr-1 min-[600px]:w-auto")
						.child(guide)
						.children((!state.notices.is_empty()).then_some(scan)),
				),
		);
	let content = View()
		.class("w-full gap-5 min-[1024px]:flex-row min-[1024px]:items-start")
		.child(View().class("min-w-0 flex-1 gap-4").child(letters))
		.children(state.review.as_ref().map(|review| {
			View()
				.class("w-full shrink-0 gap-4 min-[1024px]:w-[24rem]")
				.child(savings(review))
				.children(
					navigation::full_sidebar_width()
						.then(|| upcoming(&state.notices, screen.today))
						.flatten(),
				)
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
					.class(crate::theme::BORDER_RULE)
					.class(crate::theme::BG_MIST)
					.child(
						Text(En.notices_guidance())
							.class("text-sm")
							.class(crate::theme::LARGE_LEADING)
							.class(crate::theme::TEXT_INK_2),
					),
			),
	)
}

/// One tracked letter: framed as a Skribble notice card with its current cost,
/// visual price ladder, deadlines, steps, and clear action buttons.
fn letter(screen: &Screen, notice: &Notice, state: &State) -> Element {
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

	// Today, each price step and each deadline on one line across the card.
	let stage_strip = timeline(notice, today);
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
				.class("relative flex-row flex-wrap items-center justify-between gap-2 py-1.5")
				.child(calm::row_rule(Rule::Light))
				.child(
					View()
						.class("min-w-0 flex-1 gap-0.5")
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
								.class(crate::theme::TEXT_INK_2),
						),
				)
				.child(
					View()
						.class("shrink-0 rounded-md px-2.5 py-0.5")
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
			.class(crate::theme::HOVER_BG_MIST_2)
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
	let has_stage_strip = stage_strip.is_some();
	let card = View()
		.class("relative w-full overflow-hidden rounded-lg border-2")
		.class(tone_class("border", crate::theme::CORAL.pen))
		.class(crate::theme::BG_PAPER)
		.child(
			View()
				.class("flex-row flex-wrap items-start justify-between gap-3 px-5 py-3")
				.class(crate::theme::BG_CORAL_WASH)
				.child(
					View()
						.class("min-w-0 flex-1 gap-0.5")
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
							.class(crate::theme::TEXT_INK_2),
						),
				)
				.children(outlook.due_now.map(|minor| {
					let due_ink = crate::theme::OPENBUDGET.on(crate::theme::WAITING_MARKER);
					View()
						.class("items-end gap-1")
						.child(
							View()
								.class("flex-row items-center gap-1.5 rounded-md border px-2.5 py-0.5")
								.class(crate::theme::BORDER_SUN_PEN)
								.class(tone_class("bg", crate::theme::WAITING_MARKER))
								.child(Icon::Alert.draw("size-4 shrink-0", due_ink))
								.child(
									Text(money(minor, outlook.due_now_up_to))
										.class(crate::theme::FIGURES)
										.class("text-xl font-bold")
										.class(crate::theme::LARGE_LEADING)
										.class(tone_class("text", due_ink)),
								),
						)
						.children(urgent_days.map(|days| {
							// Outlined, so it stands off the header's own wash.
							View()
								.class("rounded-md border px-2 py-0.5")
								.class(tone_class("border", crate::theme::CORAL.pen))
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
				.class("gap-2.5 px-5 py-3")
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
										.class(crate::theme::TEXT_OVERSPENT_PEN),
								)
						})),
				)
				.children(stage_strip)
				.children((!has_stage_strip && prices.len() > 1).then(|| {
					View()
						.role(Role::List)
						.aria_label(En.notice_prices_heading())
						.class("rounded-lg border px-3.5 py-2.5 gap-1")
						.class(crate::theme::BORDER_RULE)
						.class(crate::theme::BG_MIST)
						.children(prices.iter().map(|price| {
							View()
								.role(Role::ListItem)
								.class("flex-row items-center justify-between gap-3 py-0.5")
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
						.class(crate::theme::TEXT_INK_2)
				}))
				.children((!has_stage_strip && !deadlines.is_empty()).then(|| {
					View()
						.class("gap-0.5")
						.child(
							Text("Key deadlines")
								.class("text-[0.8125rem] font-bold tracking-wider")
								.class(crate::theme::TEXT_INK_3),
						)
						.child(View().role(Role::List).children(deadlines))
				}))
				.children((!steps.is_empty()).then(|| {
					View()
						.class("gap-1 rounded-lg border px-3.5 py-2.5")
						.class(crate::theme::BORDER_RULE)
						.class(crate::theme::BG_MIST)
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
								.class(crate::theme::TEXT_INK_2)
						}))
				}))
				.child(calm::rule(Rule::Light))
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-x-4 gap-y-2")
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
				.class(crate::theme::TEXT_INK_2)
			}))
			.children((currency.has_saved_minor > 0).then(|| {
				Text(En.notices_has_kept(&money(currency.has_saved_minor)))
					.class("text-sm font-semibold")
					.class(crate::theme::TEXT_FUNDED_PEN)
			}))
	});
	let face = View()
		.class("gap-2.5 px-4 py-4")
		.child(
			Heading(2, En.notices_savings_heading().to_uppercase())
				.class("text-[0.8125rem] font-bold tracking-wider")
				.class(crate::theme::TEXT_SUN_PEN),
		)
		.children(review.currencies.is_empty().then(|| {
			// Nothing paid leads as the card's figure, as a sum would.
			View()
				.class("gap-2")
				.child(
					Text(En.notices_none_paid())
						.class(crate::theme::FIGURES)
						.class("text-3xl")
						.class(crate::theme::LARGE_LEADING),
				)
				.child(Text(En.notices_none_found(&months)).class("text-sm font-semibold"))
		}))
		.children(lines)
		.children((!review.assumptions.is_empty()).then(|| {
			// How the figures are found is there for whoever asks, so the
			// card leads with what was paid.
			let open = remember_keyed(&"fines-savings-how", || false);
			let shown = open.get();
			View()
				.class("w-full gap-1.5 pt-1")
				.child(
					crate::components::calm_forms::disclosure(
						if shown {
							En.notices_how_worked_out_hide()
						} else {
							En.notices_how_worked_out()
						},
						shown,
					)
					.class("self-start")
					.on_press(move || open.update(|open| *open = !*open)),
				)
				.children(shown.then(|| {
					View().class("w-full gap-1.5").children(review.assumptions.iter().map(|assumption| {
						Text(assumption.clone())
							.class("text-[0.8125rem]")
							.class(crate::theme::LARGE_LEADING)
							.class(crate::theme::TEXT_INK_2)
					}))
				}))
		}));
	crate::components::sketch::long_sticker(crate::theme::SUN, 149, face)
}

/// One stop on a notice's timeline.
struct Stop {
	day: NaiveDate,
	words: Vec<String>,
	/// The price from this day on, when it changes here.
	price: Option<String>,
	/// A deadline that falls on this day.
	deadline: bool,
}

/// Today, every day the price rises and every deadline, in date order,
/// joined by one line: across the card on wide screens, down it on a phone.
/// `None` when there is nothing ahead but today.
fn timeline(notice: &Notice, today: NaiveDate) -> Option<Element> {
	use crate::components::ledger_icons::Icon;

	let currency = notice.currency_code.as_str();
	let amount = |minor: i64, up_to: bool| {
		let amount = format_minor_for_code(minor, currency);
		if up_to { En.notices_up_to(&amount) } else { amount }
	};
	let mut stages: Vec<_> = notice
		.stages
		.iter()
		.map(|stage| (stage, stage.until.as_deref().and_then(notices::civil)))
		.filter(|(_, until)| until.is_none_or(|until| until >= today))
		.collect();
	stages.sort_by_key(|(_, until)| until.unwrap_or(NaiveDate::MAX));
	let mut stops = vec![Stop {
		day: today,
		words: Vec::new(),
		price: stages.first().map(|(stage, _)| amount(stage.amount_minor, stage.up_to)),
		deadline: false,
	}];
	let mut add = |day: NaiveDate, words: String, price: Option<String>, deadline: bool| {
		match stops.iter_mut().find(|stop| stop.day == day) {
			Some(stop) => {
				stop.words.push(words);
				stop.price = stop.price.take().or(price);
				stop.deadline |= deadline;
			}
			None => stops.push(Stop { day, words: vec![words], price, deadline }),
		}
	};
	for pair in stages.windows(2) {
		let ((_, until), (next, _)) = (&pair[0], &pair[1]);
		if let Some(day) = until.and_then(|until| until.succ_opt()) {
			let price = amount(next.amount_minor, next.up_to);
			add(day, En.notices_rises_to(&price), Some(price), false);
		}
	}
	for deadline in &notice.deadlines {
		if let Some(day) = notices::civil(&deadline.due_on).filter(|day| *day >= today) {
			add(day, notices::action_label(deadline.action).to_owned(), None, true);
		}
	}
	if stops.len() < 2 {
		return None;
	}
	stops.sort_by_key(|stop| stop.day);
	let last = stops.len() - 1;
	let items = stops.into_iter().enumerate().map(|(index, stop)| {
		let now = index == 0;
		let hue = if now {
			crate::theme::SUN
		} else if stop.price.is_some() {
			crate::theme::CORAL
		} else {
			crate::theme::SKY
		};
		let date = if now {
			En.notices_timeline_today().to_owned()
		} else {
			stop.day.format("%a %-d %b").to_string()
		};
		let days = notices::days_left(stop.day, today);
		let label = if stop.words.is_empty() {
			date.clone()
		} else {
			format!("{date}: {}", stop.words.join(", "))
		};
		let (dot_bg, dot_ink) = hue.badge();
		let dot = View()
			.class("size-7 shrink-0 items-center justify-center rounded-md border-2")
			.class(tone_class("border", hue.pen))
			.class(tone_class("bg", dot_bg))
			.child(
				if now {
					Icon::Alert
				} else if stop.deadline {
					Icon::Check
				} else {
					Icon::Recurring
				}
				.draw("size-4", dot_ink),
			);
		// The line to the next stop, under the dots.
		let line = (index < last).then(|| {
			View()
				.aria_hidden(true)
				.class("absolute left-[13px] top-8 bottom-0 w-0.5 min-[900px]:left-8 min-[900px]:right-0 min-[900px]:top-[2.6875rem] min-[900px]:bottom-auto min-[900px]:h-0.5 min-[900px]:w-auto")
				.class(tone_class("bg", crate::theme::INK_3))
		});
		View()
			.role(Role::ListItem)
			.aria_label(match &stop.price {
				Some(price) if now => format!("{label}, {price}"),
				_ => label,
			})
			.class("relative min-w-0 flex-row gap-3 pb-4 min-[900px]:flex-1 min-[900px]:flex-col min-[900px]:gap-1.5 min-[900px]:pb-0 min-[900px]:pr-3")
			.children(line)
			.child(
				Text(date.clone())
					.aria_hidden(true)
					.class("hidden text-[0.8125rem] font-bold min-[900px]:flex")
					.class(if now { crate::theme::TEXT_INK } else { crate::theme::TEXT_INK_2 }),
			)
			.child(dot.aria_hidden(true))
			.child(
				View()
					.aria_hidden(true)
					.class("min-w-0 flex-1 gap-0.5 min-[900px]:flex-none")
					.child(
						Text(date)
							.class("text-[0.8125rem] font-bold min-[900px]:hidden")
							.class(crate::theme::TEXT_INK_2),
					)
					.children(stop.words.iter().map(|words| {
						Text(words.clone()).class("text-sm font-semibold")
					}))
					.children(stop.price.filter(|_| now).map(|price| {
						Text(price)
							.class(crate::theme::FIGURES)
							.class("text-base font-bold")
					}))
					.children((!now).then(|| {
						Text(match days {
							1 => En.notices_one_day().to_owned(),
							days => En.notices_days_left(&days.to_string()),
						})
						.class("text-[0.8125rem]")
						.class(crate::theme::TEXT_INK_2)
					})),
			)
	});
	Some(
		View()
			.class("gap-2 rounded-lg border px-3.5 pt-3 pb-1 min-[900px]:pb-3")
			.class(crate::theme::BORDER_RULE)
			.class(crate::theme::BG_MIST)
			.test_id(format!("notice-timeline-{}", notice.id.clone().unwrap_or_default()))
			.child(
				Heading(3, En.notices_timeline_heading())
					.class("text-[0.8125rem] font-bold tracking-wider")
					.class(crate::theme::TEXT_INK_3),
			)
			.child(
				View()
					.role(Role::List)
					.aria_label(En.notices_timeline_heading())
					.class("w-full min-[900px]:flex-row")
					.children(items),
			),
	)
}

/// Every deadline still ahead, across all notices, soonest first: what a
/// wide rail holds under the costs.
fn upcoming(notices_list: &[Notice], today: NaiveDate) -> Option<Element> {
	let mut rows: Vec<(NaiveDate, &Notice, &'static str)> = notices_list
		.iter()
		.filter(|notice| matches!(notice.status, NoticeStatus::Open | NoticeStatus::Challenged))
		.flat_map(|notice| {
			notice.deadlines.iter().filter_map(move |deadline| {
				let day = notices::civil(&deadline.due_on).filter(|day| *day >= today)?;
				Some((day, notice, notices::action_label(deadline.action)))
			})
		})
		.collect();
	if rows.is_empty() {
		return None;
	}
	rows.sort_by_key(|(day, _, _)| *day);
	rows.truncate(6);
	let face = View()
		.class("gap-2 px-4 py-4")
		.test_id("notices-upcoming")
		.child(
			Heading(2, En.notices_upcoming_heading().to_uppercase())
				.class("text-[0.8125rem] font-bold tracking-wider")
				.class(tone_class("text", crate::theme::SKY.pen)),
		)
		.child(View().role(Role::List).aria_label(En.notices_upcoming_heading()).children(
			rows.into_iter().map(|(day, notice, action)| {
				let days = notices::days_left(day, today);
				let left = match days {
					0 => En.notices_due_today().to_owned(),
					1 => En.notices_one_day().to_owned(),
					days => En.notices_days_left(&days.to_string()),
				};
				let (pill_bg, pill_ink) = if days <= 7 {
					crate::theme::CORAL.badge()
				} else {
					(crate::theme::MIST_2, crate::theme::INK_2)
				};
				View()
					.role(Role::ListItem)
					.class("relative flex-row items-center gap-3 py-2")
					.child(calm::row_rule(Rule::Light))
					.child(
						Text(day.format("%-d %b").to_string())
							.class(crate::theme::FIGURES)
							.class("w-[3.75rem] shrink-0 text-sm font-bold"),
					)
					.child(
						View()
							.class("min-w-0 flex-1 gap-0.5")
							.child(Text(notice.issuer.clone()).class("text-sm font-semibold"))
							.child(
								Text(action.to_owned())
									.class("text-[0.8125rem]")
									.class(crate::theme::TEXT_INK_2),
							),
					)
					.child(
						View()
							.class("shrink-0 rounded-md px-2 py-0.5")
							.class(tone_class("bg", pill_bg))
							.child(
								Text(left)
									.class("text-[0.8125rem] font-bold")
									.class(tone_class("text", pill_ink)),
							),
					)
			}),
		));
	Some(crate::components::sketch::long_sticker(crate::theme::SKY, 151, face))
}
