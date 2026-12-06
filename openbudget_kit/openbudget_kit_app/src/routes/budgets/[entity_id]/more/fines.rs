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
		calm::action(En.notices_scan()).on_press(move || {
			intake::pick(&session, &navigation, intake::Source::Camera, None);
		})
	};
	let guide = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::action(En.jot_open_guide()).on_press(move || {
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
		_ if state.notices.is_empty() => calm::empty(En.notices_empty(), None),
		_ => View()
			.role(Role::List)
			.aria_label(En.notices_title())
			.class("gap-2")
			.children(
				state
					.notices
					.iter()
					.map(|notice| letter(&screen, notice, &state)),
			),
	};
	ScrollView().class("h-full w-full shrink-0").child(
		calm::column("max-w-[44rem]")
			.class(GUTTER)
			.class("gap-4")
			.child(back.class("self-start"))
			.child(calm::title(En.notices_title()))
			.child(Text(En.notices_intro()).class("text-base"))
			.child(
				View()
					.class("flex-row flex-wrap gap-x-4")
					.child(scan)
					.child(guide),
			)
			.child(letters)
			.children(state.review.as_ref().map(savings))
			.child(
				Text(En.notices_guidance())
					.class("text-sm")
					.class(tone_class("text", INK_2)),
			),
	)
}

/// One tracked letter: what it costs now, its dates, and how to act.
fn letter(screen: &Screen, notice: &Notice, state: &State) -> Element {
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
	let miss = miss_line(&outlook, today, currency);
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
			View()
				.role(Role::ListItem)
				.class("gap-0.5 py-1")
				.child(
					Text(format!(
						"{}, {left}",
						En.notices_deadline(
							notices::action_label(deadline.action),
							&due_name(day, today)
						)
					))
					.class("text-base"),
				)
				.child(
					Text(source.to_owned())
						.class("text-sm")
						.class(tone_class("text", INK_2)),
				)
		})
		.collect::<Vec<_>>();
	let steps = notice.steps.clone().unwrap_or_default();
	let how = outlook
		.next_deadline
		.as_ref()
		.map(|(deadline, _)| notices::action_how(deadline.action));

	let act = |label: String, change: Change| {
		let screen = screen.clone();
		let id = id.clone();
		calm::action(label)
			.enabled(!busy)
			.on_press(move || screen.change(id.clone(), change.clone()))
	};
	let paid = match outlook.due_now {
		Some(minor) if minor > 0 => act(
			En.notices_paid(&format_minor_for_code(minor, currency)),
			Change::Paid(minor),
		),
		_ => act(
			En.notices_done().into(),
			Change::Status(NoticeStatus::Closed),
		),
	};
	let challenged = (notice.status == NoticeStatus::Open).then(|| {
		act(
			En.notices_challenged().into(),
			Change::Status(NoticeStatus::Challenged),
		)
	});
	let remind = act(
		if notice.remind_by_email {
			En.notices_remind_on()
		} else {
			En.notices_remind_off()
		}
		.into(),
		Change::Remind(!notice.remind_by_email),
	);

	View()
		.role(Role::ListItem)
		.class("relative gap-2 py-4")
		.child(calm::row_rule(Rule::Light))
		.child(Heading(2, notice.issuer.clone()).class("text-xl"))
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
		)
		.children(
			(notice.status == NoticeStatus::Challenged)
				.then(|| Text(En.notices_challenged_status()).class("text-base")),
		)
		.children(due.map(|due| Text(due).class("text-lg font-bold")))
		.children(miss.map(|miss| {
			Text(miss)
				.class("text-base")
				.class(tone_class("text", OVERSPENT_PEN))
		}))
		.children((prices.len() > 1).then(|| {
			View()
				.role(Role::List)
				.aria_label(En.notice_prices_heading())
				.class("gap-0.5")
				.children(prices.iter().map(|price| {
					let words = if price.now {
						format!(
							"{}: {} ({})",
							price.when,
							price.amount,
							En.notice_price_now()
						)
					} else {
						format!("{}: {}", price.when, price.amount)
					};
					Text(words).role(Role::ListItem).class(if price.now {
						"text-base font-bold"
					} else {
						"text-base"
					})
				}))
		}))
		.children(notices::escalation(notice.kind).map(|warning| {
			Text(warning.to_owned())
				.class("text-sm")
				.class(tone_class("text", INK_2))
		}))
		.children((!deadlines.is_empty()).then(|| View().role(Role::List).children(deadlines)))
		.children((!steps.is_empty()).then(|| {
			View()
				.class("gap-1")
				.child(Heading(3, En.notices_steps_heading()).class("text-base font-bold"))
				.child(
					View()
						.role(Role::List)
						.children(steps.iter().enumerate().map(|(n, step)| {
							Text(format!("{}. {step}", n + 1))
								.role(Role::ListItem)
								.class("text-base")
						})),
				)
		}))
		.children(how.map(|how| Text(how.to_owned()).class("text-base")))
		.child(
			View()
				.class("flex-row flex-wrap gap-x-4")
				.child(paid)
				.children(challenged)
				.child(act(
					En.notices_cancelled().into(),
					Change::Status(NoticeStatus::Cancelled),
				))
				.child(remind)
				.child(act(En.notices_stop().into(), Change::Stop)),
		)
		.children(saving.then(|| calm::status(En.notices_loading())))
		.children(
			(state.failed.as_deref() == Some(id.as_str())).then(|| Alert(En.notices_save_failed())),
		)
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

/// What fines and fees cost over the review's months, one currency at a
/// time, never added across currencies.
fn savings(review: &FineReview) -> Element {
	let months = review.months.to_string();
	let lines = review.currencies.iter().map(|currency| {
		let code = currency.currency_code.as_str();
		let money = |minor: i64| format_minor_for_code(minor, code);
		View()
			.class("gap-1")
			.child(Text(En.notices_spent(&money(currency.spent_minor), &months)).class("text-base"))
			.children((currency.could_have_saved_up_to_minor > 0).then(|| {
				Text(En.notices_could_have_kept(
					&money(currency.could_have_saved_up_to_minor),
					&money(currency.monthly_up_to_minor),
				))
				.class("text-base")
			}))
			.children((currency.has_saved_minor > 0).then(|| {
				Text(En.notices_has_kept(&money(currency.has_saved_minor))).class("text-base")
			}))
	});
	View()
		.class("gap-2")
		.child(calm::section_heading(En.notices_savings_heading()))
		.children(
			review
				.currencies
				.is_empty()
				.then(|| Text(En.notices_none_found(&months)).class("text-base")),
		)
		.children(lines)
		.children(review.assumptions.iter().map(|assumption| {
			Text(assumption.clone())
				.class("text-sm")
				.class(tone_class("text", INK_2))
		}))
}
