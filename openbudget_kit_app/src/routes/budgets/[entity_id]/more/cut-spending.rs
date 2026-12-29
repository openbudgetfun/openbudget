//! Cut spending ("Saved from spending"): track monthly spending reductions
//! against a baseline snapshot, inspect recurring charges, price increases,
//! possible duplicates, rising categories, frequent habit spend, and
//! enjoy-aware category trims.
//!
//! OpenBudget never connects to email or reads any inbox. Instead, this screen
//! gives a copyable MCP prompt and search hints for external email-enabled AI
//! apps (Claude, ChatGPT, Gemini) connected to OpenBudget via MCP.

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::AvoidableFeesSummary;
use openbudget_api::EnjoyPreference;
use openbudget_api::EnvelopeTrimFinding;
use openbudget_api::FrequentSpendFinding;
use openbudget_api::PossibleDuplicateFinding;
use openbudget_api::RecurringChargeFinding;
use openbudget_api::RisingCategoryFinding;
use openbudget_api::SpendingCutsReview;
use openbudget_api::SpendingReductionItem;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_for_code;

use super::index::More;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field;
use crate::components::sketch::NumberLook;
use openbudget_money::Sign;
use crate::components::ai_connections;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::chip;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::navigation;
use crate::routes::FinesAndFees;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::session;
use crate::services::tasks;
use crate::theme::*;

const LOOKBACK_CHOICES: [i32; 3] = [60, 90, 180];

#[derive(Route, Clone, Debug, PartialEq)]
pub struct CutSpending {
	pub entity_id: String,
}

impl CutSpending {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
		}
	}
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Load {
	#[default]
	Pending,
	Ready,
	Failed,
}

#[derive(Clone)]
struct State {
	load: Load,
	lookback_days: i32,
	review: Option<SpendingCutsReview>,
	target_input: String,
	note_input: String,
	form_synced: bool,
	saving_target: bool,
	target_error: Option<String>,
	saving_pref: Option<String>,
	pref_error: Option<String>,
	copied: Option<String>,
}

impl Default for State {
	fn default() -> Self {
		Self {
			load: Load::Pending,
			lookback_days: 90,
			review: None,
			target_input: String::new(),
			note_input: String::new(),
			form_synced: false,
			saving_target: false,
			target_error: None,
			saving_pref: None,
			pref_error: None,
			copied: None,
		}
	}
}

#[derive(Clone)]
struct Screen {
	route: CutSpending,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.navigation.current() == AppRoute::CutSpending(self.route.clone())
			&& self.state.try_with_untracked(|_| ()).is_some()
	}

	fn load(&self, lookback_days: i32) {
		if !self.active() {
			return;
		}
		self.state.update(|state| {
			state.load = Load::Pending;
			state.lookback_days = lookback_days;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let result = screen
				.session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move {
						client
							.review_spending_cuts(&token, &entity_id, Some(lookback_days))
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			if !screen.session.is_signed_in() {
				navigation::session_ended(&screen.navigation, &screen.session, Login);
				return;
			}
			screen.state.update(|state| match result {
				Ok(review) => {
					sync_form_from_review(state, &review, false);
					state.review = Some(review);
					state.load = Load::Ready;
				}
				Err(_) => {
					state.load = Load::Failed;
				}
			});
		});
	}

	fn save_target(&self, reset_baseline: bool) {
		if !self.active() {
			return;
		}
		let (saving, raw_amount, raw_note, lookback_days, currency, fallback_minor) =
			self.state.with_untracked(|state| {
				let currency = state
					.review
					.as_ref()
					.map(|r| r.currency_code.clone())
					.unwrap_or_else(|| "GBP".to_owned());
				let fallback_minor = state
					.review
					.as_ref()
					.and_then(|r| r.progress.target.as_ref())
					.map(|t| t.monthly_target_minor);
				(
					state.saving_target,
					state.target_input.clone(),
					state.note_input.clone(),
					state.lookback_days,
					currency,
					fallback_minor,
				)
			});
		if saving {
			return;
		}
		let decimals = currency_decimals_for_code(&currency);
		let parsed = if raw_amount.trim().is_empty() && reset_baseline {
			fallback_minor
		} else {
			number_field::amount(raw_amount.trim(), decimals, false).filter(|v| *v > 0)
		};
		let Some(monthly_target_minor) = parsed else {
			self.state.update(|state| {
				state.target_error = Some(En.spending_cuts_target_invalid().to_owned());
			});
			return;
		};
		let note = {
			let trimmed = raw_note.trim();
			(!trimmed.is_empty()).then(|| trimmed.to_owned())
		};
		self.state.update(|state| {
			state.saving_target = true;
			state.target_error = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let result = screen
				.session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					let note = note.clone();
					async move {
						client
							.set_spending_cut_target(
								&token,
								&entity_id,
								monthly_target_minor,
								Some(lookback_days),
								reset_baseline,
								note.as_deref(),
							)
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				state.saving_target = false;
				match result {
					Ok(review) => {
						sync_form_from_review(state, &review, true);
						state.review = Some(review);
						state.load = Load::Ready;
					}
					Err(_) => {
						state.target_error = Some(En.spending_cuts_target_save_failed().to_owned());
					}
				}
			});
		});
	}

	fn clear_target(&self) {
		if !self.active() || self.state.with_untracked(|s| s.saving_target) {
			return;
		}
		self.state.update(|state| {
			state.saving_target = true;
			state.target_error = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let result = screen
				.session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move { client.clear_spending_cut_target(&token, &entity_id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				state.saving_target = false;
				match result {
					Ok(review) => {
						state.target_input.clear();
						state.note_input.clear();
						state.form_synced = true;
						state.review = Some(review);
						state.load = Load::Ready;
					}
					Err(_) => {
						state.target_error = Some(En.spending_cuts_target_save_failed().to_owned());
					}
				}
			});
		});
	}

	fn set_preference(
		&self,
		envelope_id: String,
		envelope_name: String,
		preference: EnjoyPreference,
	) {
		if !self.active() || self.state.with_untracked(|s| s.saving_pref.is_some()) {
			return;
		}
		let lookback_days = self.state.with_untracked(|s| s.lookback_days);
		self.state.update(|state| {
			state.saving_pref = Some(envelope_id.clone());
			state.pref_error = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let saved = screen
				.session
				.request({
					let entity_id = entity_id.clone();
					let envelope_id = envelope_id.clone();
					let envelope_name = envelope_name.clone();
					move |client, token| {
						let entity_id = entity_id.clone();
						let envelope_id = envelope_id.clone();
						let envelope_name = envelope_name.clone();
						async move {
							client
								.save_envelope_enjoy_preference(
									&token,
									&entity_id,
									&envelope_id,
									&envelope_name,
									preference,
								)
								.await
						}
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			if saved.is_err() {
				screen.state.update(|state| {
					state.saving_pref = None;
					state.pref_error = Some(En.spending_cuts_pref_save_failed().to_owned());
				});
				return;
			}
			let refreshed = screen
				.session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move {
						client
							.review_spending_cuts(&token, &entity_id, Some(lookback_days))
							.await
					}
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.state.update(|state| {
				state.saving_pref = None;
				if let Ok(review) = refreshed {
					state.review = Some(review);
				}
			});
		});
	}

	fn copy(&self, key: String, text: String) {
		if crate::services::display::get().money.hidden {
			return;
		}
		copy_to_clipboard(&text);
		self.state.update(|state| {
			state.copied = Some(key);
		});
	}
}

fn sync_form_from_review(state: &mut State, review: &SpendingCutsReview, force: bool) {
	if state.form_synced && !force {
		return;
	}
	if let Some(target) = &review.progress.target {
		let decimals = currency_decimals_for_code(&target.currency_code);
		state.target_input = format_editable_minor(target.monthly_target_minor, decimals);
		state.note_input = target.note.clone().unwrap_or_default();
	}
	state.form_synced = true;
}

fn format_editable_minor(minor: i64, decimals: u8) -> String {
	if decimals == 0 {
		return minor.to_string();
	}
	let factor = 10_i64.pow(u32::from(decimals));
	let whole = minor / factor;
	let frac = (minor % factor).abs();
	if frac == 0 {
		whole.to_string()
	} else {
		format!("{whole}.{frac:0width$}", width = usize::from(decimals))
	}
}

fn copy_to_clipboard(text: &str) {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	crate::components::intake::copy_text(text);
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	let _ = text;
}

pub(crate) fn mcp_prompt_text(review: &SpendingCutsReview) -> String {
	format!(
		"Use the OpenBudget MCP cut_spending prompt (or review_spending_cuts) for my budget \"{}\" ({}). Compare the recurring charges, possible duplicates, and price increases from OpenBudget with renewal emails, receipts, and bills in my inbox, and list concrete options to check before cancelling or switching.",
		review.entity_name, review.currency_code
	)
}

fn duplicate_kind_label(kind: &str) -> &'static str {
	match kind {
		"same_window_duplicate" => "Same-window duplicate",
		"multi_account_recurring" => "Multiple accounts",
		"overlapping_category" => "Overlapping subscriptions",
		_ => "Possible duplicate",
	}
}

fn preference_label(pref: EnjoyPreference) -> &'static str {
	match pref {
		EnjoyPreference::Enjoy => En.spending_cuts_pref_enjoy(),
		EnjoyPreference::Neutral => En.spending_cuts_pref_neutral(),
		EnjoyPreference::CutFirst => En.spending_cuts_pref_cut_first(),
	}
}

#[component]
pub fn Page(route: &CutSpending, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (&route.entity_id, generation);
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session: session.clone(),
		generation,
		state: remember_keyed(&key, State::default),
	};
	let ai_apps = remember_keyed(&(key, "ai-apps"), || false);
	{
		let initial = screen.clone();
		remember_keyed(&key, move || initial.load(90));
	}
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

	let lookback_chips = View()
		.role(Role::Group)
		.aria_label("Lookback window")
		.class("flex-row flex-wrap items-center gap-2")
		.children(LOOKBACK_CHOICES.into_iter().map(|days| {
			let selected = state.lookback_days == days;
			let screen = screen.clone();
			let label = format!("{days} days");
			chip(&label, label.clone(), selected, None).on_press(move || {
				if !selected {
					screen.load(days);
				}
			})
		}));

	let currency_caption = state.review.as_ref().map(|review| {
		Text(format!(
			"All figures in {} · {} days to {}",
			review.currency_code,
			review.lookback_days,
			crate::components::calm_forms::display_date(&review.as_of_date)
		))
		.class("text-sm")
		.class(crate::theme::TEXT_INK_2)
	});

	let header = View()
		.class("w-full gap-1.5")
		.child(back.class("self-start"))
		.child(
			View()
				.class("w-full items-start gap-x-6 gap-y-2 min-[600px]:flex-row min-[600px]:justify-between")
				.child(
					View()
						.class("w-full min-w-0 gap-1 min-[600px]:flex-1")
						.child(calm::title_in(En.spending_cuts_title(), MINT))
						.child(
							Text(En.spending_cuts_intro())
								.class("max-w-2xl text-sm min-[900px]:text-base")
								.class(LARGE_LEADING)
								.class(crate::theme::TEXT_INK_2),
						)
						.children(currency_caption),
				)
				.child(lookback_chips),
		);

	let body = match (&state.load, &state.review) {
		(Load::Pending, None) => calm::status(En.spending_cuts_loading()),
		(Load::Failed, None) => {
			let screen = screen.clone();
			let days = state.lookback_days;
			calm::error_retry(En.spending_cuts_load_failed(), move || screen.load(days))
		}
		(_, Some(review)) => review_body(&screen, review, &state, ai_apps),
		_ => calm::status(En.spending_cuts_loading()),
	};

	let page = ScrollView().class("h-full w-full shrink-0").child(
		calm::column("max-w-[70rem]")
			.class(GUTTER)
			.class("gap-5 pb-8")
			.child(header)
			.child(body),
	);

	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(crate::theme::BG_PAPER)
		.child(page)
		.children(
			ai_apps
				.get()
				.then(|| ai_connections::sheet(&session, ai_apps)),
		)
}

fn review_body(
	screen: &Screen,
	review: &SpendingCutsReview,
	state: &State,
	ai_apps: RwSignal<bool>,
) -> Element {
	let currency = review.currency_code.as_str();
	let money = |minor: i64| format_minor_for_code(minor, currency);

	let main_column = View()
		.class("min-w-0 gap-6 min-[1024px]:flex-1")
		.child(progress_card(review, &money))
		.children(already_reduced_section(review, &money))
		.children(duplicates_section(&review.possible_duplicates, &money))
		.children(recurring_section(&review.recurring_charges, &money))
		.children(rising_and_frequent_section(
			&review.rising_categories,
			&review.frequent_spend,
			&money,
		))
		.children(envelope_trims_section(
			screen,
			&review.envelope_trims,
			state,
			&money,
		));

	let side_column = View()
		.class("w-full shrink-0 gap-5 min-[1024px]:w-[24rem]")
		.child(target_form_card(screen, review, state))
		.children(
			review
				.avoidable_fees
				.as_ref()
				.map(|fees| avoidable_fees_card(screen, fees)),
		)
		.child(mcp_email_card(screen, review, state, ai_apps));

	let assumptions = (!review.assumptions.is_empty()).then(|| {
		View()
			.class("w-full gap-1.5 rounded-xl border px-4 py-3")
			.class(crate::theme::BORDER_RULE)
			.class(crate::theme::BG_MIST)
			.child(
				Heading(3, En.spending_cuts_assumptions_heading())
					.class("text-sm font-bold")
					.class(crate::theme::TEXT_INK),
			)
			.children(review.assumptions.iter().map(|item| {
				Text(format!("• {item}"))
					.class("text-sm")
					.class(LARGE_LEADING)
					.class(crate::theme::TEXT_INK_2)
			}))
	});

	let disclaimer = if review.disclaimer.trim().is_empty() {
		En.spending_cuts_guidance().to_owned()
	} else {
		review.disclaimer.clone()
	};

	View()
		.class("w-full gap-6")
		.child(
			View()
				.class("w-full gap-6 min-[1024px]:flex-row min-[1024px]:items-start")
				.child(main_column)
				.child(side_column),
		)
		.children(assumptions)
		.child(
			View()
				.class("rounded-xl border px-4 py-3")
				.class(crate::theme::BORDER_RULE)
				.class(crate::theme::BG_MIST)
				.child(
					Text(disclaimer)
						.class("text-sm")
						.class(LARGE_LEADING)
						.class(crate::theme::TEXT_INK_2),
				),
		)
}

fn progress_card(review: &SpendingCutsReview, money: &dyn Fn(i64) -> String) -> Element {
	let progress = &review.progress;
	let status_badge = progress.target.as_ref().map(|target| {
		let (badge_bg, badge_ink, text) = if progress.target_met {
			let (bg, ink) = MINT.badge();
			(bg, ink, En.spending_cuts_target_met_badge().to_owned())
		} else {
			let (bg, ink) = SUN.badge();
			(
				bg,
				ink,
				En.spending_cuts_target_remaining(&money(progress.remaining_gap_minor)),
			)
		};
		View()
			.class("flex-row flex-wrap items-center gap-2")
			.child(
				Text(text)
					.test_id("spending-cuts-target-status")
					.class("rounded-[0.625rem] px-2.5 py-0.5 text-[0.8125rem] font-bold")
					.class(tone_class("bg", badge_bg))
					.class(tone_class("text", badge_ink)),
			)
			.child(
				Text(format!(
					"Target: {}/month ({})",
					money(target.monthly_target_minor),
					target.currency_code
				))
				.class("text-sm font-semibold")
				.class(crate::theme::TEXT_INK_2),
			)
	});

	let target_note = progress
		.target
		.as_ref()
		.and_then(|t| t.note.as_ref())
		.filter(|note| !note.trim().is_empty())
		.map(|note| {
			Text(format!("Note: {note}"))
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2)
		});

	let saved = progress.saved_per_month_minor;
	let saved_tone = if saved > 0 { MINT.pen } else { INK };
	let hero = View()
		.class("w-full flex-row flex-wrap items-end gap-x-2")
		.role(Role::Group)
		.aria_label(format!(
			"{}: {}",
			En.spending_cuts_saved_per_month_label(),
			En.spending_cuts_saved_a_month(&money(saved))
		))
		.child(
			Text(money(saved))
				.aria_hidden(true)
				.test_id("spending-cuts-saved-figure")
				.class(DISPLAY)
				.class(FIGURES)
				.class("text-[2.25rem] leading-[2.75rem]")
				.class(tone_class("text", saved_tone)),
		)
		.child(
			Text(En.spending_cuts_saved_a_month("").trim().to_owned())
				.aria_hidden(true)
				.class("pb-1.5 text-base font-semibold")
				.class(crate::theme::TEXT_INK_2),
		);

	// How far the saving goes toward the target, full once it is reached.
	let meter = progress.target.as_ref().filter(|t| t.monthly_target_minor > 0).map(|target| {
		let goal = target.monthly_target_minor;
		let percent = (saved.max(0) as i128 * 100 / goal as i128) as i64;
		let share = En.spending_cuts_share_of_target(&percent.to_string(), &money(goal));
		View()
			.class("w-full gap-1.5")
			.test_id("spending-cuts-meter")
			.child(
				View()
					.role(Role::ProgressBar)
					.aria_label(share.clone())
					.class("h-4 w-full flex-row overflow-hidden rounded-md border-2")
					.class(tone_class("border", MINT.pen))
					.class(crate::theme::BG_PAPER)
					.child(
						View()
							.class("h-full")
							.class(twentieths(saved.clamp(0, goal), goal))
							.class(tone_class("bg", MINT.fill)),
					),
			)
			.child(
				Text(share)
					.aria_hidden(true)
					.class("text-sm font-semibold")
					.class(crate::theme::TEXT_INK_2),
			)
	});

	// Spending before the baseline and recently, on one scale.
	let before = progress.baseline_monthly_spend_minor.max(0);
	let recent = progress.recent_monthly_spend_minor.max(0);
	let scale = before.max(recent);
	let recent_fill = if recent <= before { MINT.fill } else { CORAL.fill };
	let compare_row = |label: &str, value: i64, fill: leptoskit_skribble::Tone| {
		let amount = format!("{}/mo", money(value));
		View()
			.role(Role::ListItem)
			.aria_label(format!("{label}: {amount}"))
			.class("w-full flex-row items-center gap-3")
			.child(
				Text(label.to_owned())
					.aria_hidden(true)
					.class("w-[5.5rem] shrink-0 text-sm font-semibold")
					.class(crate::theme::TEXT_INK_2),
			)
			.child(
				View()
					.aria_hidden(true)
					.class("h-3 min-w-0 flex-1 flex-row")
					.child(
						View()
							.class("h-full rounded-sm")
							.class(twentieths(value, scale))
							.class(tone_class("bg", fill)),
					),
			)
			.child(
				View()
					.class("w-[7.5rem] shrink-0 items-end")
					.child(
						Text(amount)
							.aria_hidden(true)
							.class(FIGURES)
							.class("text-sm font-bold"),
					),
			)
	};
	let compare = View()
		.role(Role::List)
		.aria_label(En.spending_cuts_saved_heading())
		.test_id("spending-cuts-compare")
		.class("w-full gap-2 rounded-lg border px-3 py-3")
		.class(crate::theme::BORDER_RULE)
		.class(crate::theme::BG_PAPER)
		.child(compare_row(En.spending_cuts_before_label(), before, SKY.fill))
		.child(compare_row(En.spending_cuts_recently_label(), recent, recent_fill));

	let still = (progress.potential_monthly_cuts_minor > 0).then(|| {
		Text(En.spending_cuts_could_still_cut(&money(progress.potential_monthly_cuts_minor)))
			.class("text-sm font-semibold")
			.class(tone_class("text", BALLPOINT))
	});

	View()
		.test_id("saved-from-spending-card")
		.class("w-full gap-4 rounded-xl border-2 p-4")
		.class(tone_class("border", MINT.pen))
		.class(tone_class("bg", MINT.wash))
		.child(
			View()
				.class("w-full flex-row flex-wrap items-center justify-between gap-2")
				.child(
					Heading(2, En.spending_cuts_saved_heading())
						.class(DISPLAY)
						.class("text-xl"),
				)
				.children(status_badge),
		)
		.child(hero)
		.children(meter)
		.child(compare)
		.children(still)
		.children(target_note)
}

/// The width class for `part` of `whole`, in twentieths, so widths stay
/// to classes Tailwind already has.
fn twentieths(part: i64, whole: i64) -> &'static str {
	const WIDTHS: [&str; 21] = [
		"w-0", "w-[5%]", "w-[10%]", "w-[15%]", "w-[20%]", "w-[25%]", "w-[30%]", "w-[35%]", "w-[40%]",
		"w-[45%]", "w-[50%]", "w-[55%]", "w-[60%]", "w-[65%]", "w-[70%]", "w-[75%]", "w-[80%]",
		"w-[85%]", "w-[90%]", "w-[95%]", "w-full",
	];
	if whole <= 0 {
		return WIDTHS[0];
	}
	let at = (part.clamp(0, whole) as i128 * 20 / whole as i128) as usize;
	WIDTHS[at]
}

fn target_form_card(screen: &Screen, review: &SpendingCutsReview, state: &State) -> Element {
	let has_target = review.progress.target.is_some();
	let busy = state.saving_target.then_some("Saving target…");
	let amount_label = En.spending_cuts_target_amount_label(&review.currency_code);

	let amount_field = {
		let state_sig = screen.state;
		let submit = screen.clone();
		NumberField::of(
			&"cut-spending-target",
			Kind::money(&review.currency_code, Sign::Unsigned),
			&state.target_input,
			move |text| {
				state_sig.update(|s| {
					s.target_input = text;
					s.target_error = None;
				});
			},
		)
		.field(
			&amount_label,
			NumberLook::plain(11),
			&state.target_input,
			"200",
			None,
			Some(std::sync::Arc::new(move || submit.save_target(false))),
		)
	};

	let note_field = {
		let state_sig = screen.state;
		let submit = screen.clone();
		let field = TextInput()
			.keyboard(Keyboard::Text)
			.placeholder("e.g. Cancel unused subscriptions")
			.value(state.note_input.clone())
			.on_change(move |text| {
				let text = text.to_owned();
				state_sig.update(|s| s.note_input = text);
			});
		labeled_editor(
			En.spending_cuts_target_note_label(),
			calm_forms::submits(field, move || submit.save_target(false)),
			13,
		)
	};

	let save_label = if has_target {
		En.spending_cuts_target_update()
	} else {
		En.spending_cuts_target_save()
	};
	let save_btn = {
		let screen = screen.clone();
		SketchPrimary(save_label)
			.unavailable(busy)
			.on_press(move || screen.save_target(false))
	};
	let reset_btn = has_target.then(|| {
		let screen = screen.clone();
		SketchButton(En.spending_cuts_target_reset_baseline())
			.unavailable(busy)
			.on_press(move || screen.save_target(true))
	});
	let clear_btn = has_target.then(|| {
		let screen = screen.clone();
		calm::action(En.spending_cuts_target_clear())
			.unavailable(busy)
			.on_press(move || screen.clear_target())
	});

	let baseline_caption = review.progress.target.as_ref().map(|target| {
		let date = target
			.baseline_set_at
			.get(..10)
			.unwrap_or(&target.baseline_set_at);
		Text(format!(
			"Baseline locked on {date} ({} days window).",
			target.baseline_window_days
		))
		.class("text-[0.8125rem]")
		.class(crate::theme::TEXT_INK_2)
	});

	View()
		.test_id("spending-cut-target-form")
		.class("w-full gap-3 rounded-xl border-2 p-4")
		.class(crate::theme::BORDER_CONTROL)
		.class(crate::theme::BG_PAPER)
		.child(
			Heading(2, En.spending_cuts_target_heading())
				.class(DISPLAY)
				.class("text-lg"),
		)
		.children(baseline_caption)
		.child(amount_field)
		.child(note_field)
		.children(state.target_error.as_ref().map(|err| {
			Alert(err.clone())
				.class("text-sm")
				.class(crate::theme::TEXT_OVERSPENT_PEN)
		}))
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-2")
				.child(save_btn)
				.children(reset_btn)
				.children(clear_btn),
		)
}

fn reduction_rows(
	title: &str,
	items: &[SpendingReductionItem],
	money: &dyn Fn(i64) -> String,
) -> Option<Element> {
	if items.is_empty() {
		return None;
	}
	Some(
		View()
			.class("w-full gap-1")
			.child(
				Heading(3, title)
					.class("text-sm font-bold")
					.class(crate::theme::TEXT_INK_2),
			)
			.child(
				View()
					.role(Role::List)
					.aria_label(title)
					.class("w-full")
					.children(items.iter().map(|item| {
						let saved = money(item.saved_per_month_minor);
						let prior = money(item.prior_monthly_minor);
						let recent = money(item.recent_monthly_minor);
						View()
							.role(Role::ListItem)
							.aria_label(format!(
								"{}: down {saved} per month, from {prior} to {recent}",
								item.name
							))
							.class("relative min-h-11 flex-row flex-wrap items-center justify-between gap-2 py-2")
							.child(calm::row_rule(Rule::Light))
							.child(
								View()
									.class("min-w-0 flex-1 gap-0.5")
									.child(Text(item.name.clone()).class("text-base font-semibold"))
									.child(
										Text(format!("{prior}/mo → {recent}/mo"))
											.class("text-[0.8125rem]")
											.class(crate::theme::TEXT_INK_2),
									)
									.child(fall_bar(item.prior_monthly_minor, item.recent_monthly_minor)),
							)
							.child(
								// One width for every amount, so every bar ends at the same place.
								View()
									.class("shrink-0 min-[600px]:w-[10rem] min-[600px]:items-end")
									.child(
										Text(format!("{saved}/mo saved"))
											.class(FIGURES)
											.class("text-base font-bold")
											.class(tone_class("text", MINT.pen)),
									),
							)
					})),
			),
	)
}

/// A bar the width of the baseline, filled with the share that was saved,
/// so a cut to nothing reads as a full bar.
fn fall_bar(prior: i64, recent: i64) -> Element {
	let cut = if prior <= 0 { 0 } else { prior - recent.clamp(0, prior) };
	View()
		.aria_hidden(true)
		.class("mt-1 h-2 w-full flex-row overflow-hidden rounded-sm")
		.class(tone_class("bg", MINT.wash))
		.child(
			View()
				.class("h-full rounded-sm")
				.class(twentieths(cut, prior))
				.class(tone_class("bg", MINT.pen)),
		)
}

fn already_reduced_section(
	review: &SpendingCutsReview,
	money: &dyn Fn(i64) -> String,
) -> Option<Element> {
	if review.already_reduced_envelopes.is_empty() && review.already_reduced_merchants.is_empty() {
		return None;
	}
	Some(
		View()
			.test_id("already-reduced-section")
			.class("w-full gap-3")
			.child(calm::section_heading(
				En.spending_cuts_already_reduced_heading(),
			))
			.children(reduction_rows(
				En.spending_cuts_already_reduced_envelopes(),
				&review.already_reduced_envelopes,
				money,
			))
			.children(reduction_rows(
				En.spending_cuts_already_reduced_merchants(),
				&review.already_reduced_merchants,
				money,
			)),
	)
}

fn duplicates_section(
	items: &[PossibleDuplicateFinding],
	money: &dyn Fn(i64) -> String,
) -> Option<Element> {
	if items.is_empty() {
		return None;
	}
	let (badge_bg, badge_ink) = CORAL.badge();
	Some(
		View()
			.test_id("possible-duplicates-section")
			.class("w-full gap-3")
			.child(calm::section_heading(En.spending_cuts_duplicates_heading()))
			.child(
				View()
					.role(Role::List)
					.aria_label(En.spending_cuts_duplicates_heading())
					.class("w-full gap-3")
					.children(items.iter().map(|item| {
						let saving = money(item.estimated_monthly_saving_minor);
						let meta = [
							(!item.merchants.is_empty()).then(|| item.merchants.join(", ")),
							(!item.accounts.is_empty()).then(|| item.accounts.join(", ")),
							(!item.dates.is_empty()).then(|| item.dates.join(", ")),
						]
						.into_iter()
						.flatten()
						.collect::<Vec<_>>()
						.join(" · ");
						View()
							.role(Role::ListItem)
							.class("w-full gap-2 rounded-xl border-2 p-3.5")
							.class(tone_class("border", CORAL.pen))
							.class(crate::theme::BG_PAPER)
							.child(
								View()
									.class("flex-row flex-wrap items-center justify-between gap-2")
									.child(
										View()
											.class("flex-row flex-wrap items-center gap-2")
											.child(
												Text(item.title.clone())
													.class("text-base font-bold"),
											)
											.child(
												Text(duplicate_kind_label(&item.kind))
													.class("rounded-[0.625rem] px-2 py-0.5 text-[0.8125rem] font-semibold")
													.class(tone_class("bg", badge_bg))
													.class(tone_class("text", badge_ink)),
											),
									)
									.child(
										Text(format!("Up to {saving}/mo"))
											.class(FIGURES)
											.class("text-base font-bold")
											.class(tone_class("text", CORAL.pen)),
									),
							)
							.child(
								Text(item.explanation.clone())
									.class("text-sm")
									.class(LARGE_LEADING),
							)
							.children((!meta.is_empty()).then(|| {
								Text(meta)
									.class("text-[0.8125rem]")
									.class(crate::theme::TEXT_INK_2)
							}))
					})),
			),
	)
}

fn recurring_section(
	items: &[RecurringChargeFinding],
	money: &dyn Fn(i64) -> String,
) -> Option<Element> {
	if items.is_empty() {
		return None;
	}
	let (up_bg, up_ink) = ORANGE.badge();
	Some(
		View()
			.test_id("recurring-charges-section")
			.class("w-full gap-2")
			.child(calm::section_heading(En.spending_cuts_recurring_heading()))
			.child(
				View()
					.role(Role::List)
					.aria_label(En.spending_cuts_recurring_heading())
					.class("w-full")
					.children(items.iter().map(|item| {
						let monthly = money(item.estimated_monthly_minor);
						let latest = money(item.latest_amount_minor);
						let badge = item.price_increased.then(|| {
							let label =
								En.spending_cuts_price_increased_badge(&money(item.price_increase_minor));
							Text(label)
								.test_id("price-increase-badge")
								.class("rounded-[0.625rem] px-2 py-0.5 text-[0.8125rem] font-bold")
								.class(tone_class("bg", up_bg))
								.class(tone_class("text", up_ink))
						});
						let mut parts = vec![
							item.cadence.clone(),
							format!("latest {latest} on {}", item.last_charged_on),
						];
						if let Some(env) = &item.envelope_name {
							parts.push(env.clone());
						}
						if !item.account_names.is_empty() {
							parts.push(item.account_names.join(", "));
						}
						View()
							.role(Role::ListItem)
							.class("relative w-full gap-1 py-2.5")
							.child(calm::row_rule(Rule::Light))
							.child(
								View()
									.class("flex-row flex-wrap items-center justify-between gap-2")
									.child(
										View()
											.class("flex-row flex-wrap items-center gap-2")
											.child(
												Text(item.merchant_name.clone())
													.class("text-base font-semibold"),
											)
											.children(badge),
									)
									.child(
										Text(format!("{monthly}/mo"))
											.class(FIGURES)
											.class("text-base font-bold"),
									),
							)
							.child(
								Text(parts.join(" · "))
									.class("text-[0.8125rem]")
									.class(crate::theme::TEXT_INK_2),
							)
							.children((!item.note.trim().is_empty()).then(|| {
								Text(item.note.clone())
									.class("text-sm")
									.class(crate::theme::TEXT_INK_2)
							}))
					})),
			),
	)
}

fn rising_and_frequent_section(
	rising: &[RisingCategoryFinding],
	frequent: &[FrequentSpendFinding],
	money: &dyn Fn(i64) -> String,
) -> Option<Element> {
	if rising.is_empty() && frequent.is_empty() {
		return None;
	}
	let rising_part = (!rising.is_empty()).then(|| {
		View()
			.test_id("rising-categories-section")
			.class("w-full gap-2")
			.child(calm::section_heading(En.spending_cuts_rising_heading()))
			.child(
				View()
					.role(Role::List)
					.aria_label(En.spending_cuts_rising_heading())
					.class("w-full")
					.children(rising.iter().map(|item| {
						let inc = money(item.increase_monthly_minor);
						let pct = item.increase_bps / 100;
						View()
							.role(Role::ListItem)
							.class("relative w-full gap-1 py-2.5")
							.child(calm::row_rule(Rule::Light))
							.child(
								View()
									.class("flex-row flex-wrap items-center justify-between gap-2")
									.child(
										Text(item.envelope_name.clone())
											.class("text-base font-semibold"),
									)
									.child(
										Text(format!("+{inc}/mo (+{pct}%)"))
											.class(FIGURES)
											.class("text-base font-bold")
											.class(crate::theme::TEXT_OVERSPENT_PEN),
									),
							)
							.child(
								Text(format!(
									"{}/mo → {}/mo · {}",
									money(item.prior_monthly_minor),
									money(item.recent_monthly_minor),
									item.explanation
								))
								.class("text-sm")
								.class(crate::theme::TEXT_INK_2),
							)
					})),
			)
	});

	let frequent_part = (!frequent.is_empty()).then(|| {
		View()
			.test_id("frequent-spend-section")
			.class("w-full gap-2")
			.child(calm::section_heading(En.spending_cuts_frequent_heading()))
			.child(
				View()
					.role(Role::List)
					.aria_label(En.spending_cuts_frequent_heading())
					.class("w-full")
					.children(frequent.iter().map(|item| {
						View()
							.role(Role::ListItem)
							.class("relative w-full gap-1 py-2.5")
							.child(calm::row_rule(Rule::Light))
							.child(
								View()
									.class("flex-row flex-wrap items-center justify-between gap-2")
									.child(
										Text(item.merchant_name.clone())
											.class("text-base font-semibold"),
									)
									.child(
										Text(format!(
											"{}/mo (25% trim: {}/mo)",
											money(item.monthly_spend_minor),
											money(item.trim_quarter_monthly_minor)
										))
										.class(FIGURES)
										.class("text-sm font-bold"),
									),
							)
							.child(
								Text(format!(
									"{} visits · avg {} · {}",
									item.visit_count,
									money(item.average_visit_minor),
									item.explanation
								))
								.class("text-sm")
								.class(crate::theme::TEXT_INK_2),
							)
					})),
			)
	});

	Some(
		View()
			.class("w-full gap-5")
			.children(rising_part)
			.children(frequent_part),
	)
}

fn envelope_trims_section(
	screen: &Screen,
	items: &[EnvelopeTrimFinding],
	state: &State,
	money: &dyn Fn(i64) -> String,
) -> Option<Element> {
	if items.is_empty() {
		return None;
	}
	Some(
		View()
			.test_id("envelope-trims-section")
			.class("w-full gap-3")
			.child(calm::section_heading(En.spending_cuts_trims_heading()))
			.children(state.pref_error.as_ref().map(|err| {
				Alert(err.clone())
					.class("text-sm")
					.class(crate::theme::TEXT_OVERSPENT_PEN)
			}))
			.child(
				View()
					.role(Role::List)
					.aria_label(En.spending_cuts_trims_heading())
					.class("w-full gap-3")
					.children(items.iter().map(|item| {
						let saving = state.saving_pref.as_deref() == Some(item.envelope_id.as_str());
						let busy = state
							.saving_pref
							.is_some()
							.then_some("Saving preference…");
						let group = item
							.category_name
							.as_deref()
							.map(|cat| format!("{cat} · "))
							.unwrap_or_default();
						let choices = [
							EnjoyPreference::Enjoy,
							EnjoyPreference::Neutral,
							EnjoyPreference::CutFirst,
						]
						.into_iter()
						.map(|pref| {
							let chosen = item.preference == pref;
							let screen = screen.clone();
							let env_id = item.envelope_id.clone();
							let env_name = item.envelope_name.clone();
							let label = preference_label(pref);
							let spoken = format!("{label} for {}", item.envelope_name);
							chip(label, spoken, chosen, None)
								.unavailable(busy)
								.on_press(move || {
									if !chosen {
										screen.set_preference(
											env_id.clone(),
											env_name.clone(),
											pref,
										);
									}
								})
						});
						View()
							.role(Role::ListItem)
							.class("w-full gap-2 rounded-xl border p-3.5")
							.class(crate::theme::BORDER_CONTROL)
							.class(crate::theme::BG_PAPER)
							.child(
								View()
									.class("flex-row flex-wrap items-center justify-between gap-2")
									.child(
										Text(format!("{group}{}", item.envelope_name))
											.class("text-base font-bold"),
									)
									.child(
										Text(format!(
											"{}/mo · trim option {}/mo",
											money(item.monthly_spend_minor),
											money(item.suggested_trim_monthly_minor)
										))
										.class(FIGURES)
										.class("text-sm font-bold")
										.class(crate::theme::TEXT_BALLPOINT),
									),
							)
							.child(
								Text(item.explanation.clone())
									.class("text-sm")
									.class(crate::theme::TEXT_INK_2),
							)
							.child(
								View()
									.role(Role::Group)
									.aria_label(format!(
										"{} {}",
										En.spending_cuts_enjoy_question(),
										item.envelope_name
									))
									.class("flex-row flex-wrap items-center gap-2 pt-1")
									.child(
										Text(if saving {
											"Saving…"
										} else {
											En.spending_cuts_enjoy_question()
										})
										.class("text-[0.8125rem] font-semibold")
										.class(crate::theme::TEXT_INK_2),
									)
									.children(choices),
							)
					})),
			),
	)
}

fn avoidable_fees_card(screen: &Screen, fees: &AvoidableFeesSummary) -> Element {
	let code = fees.currency_code.as_str();
	let money = |minor: i64| format_minor_for_code(minor, code);
	let open_fines = {
		let nav = screen.navigation.clone();
		let entity_id = screen.route.entity_id.clone();
		SketchButton(En.spending_cuts_open_fines())
			.class("self-start")
			.on_press(move || {
				nav.navigate(FinesAndFees {
					entity_id: entity_id.clone(),
				})
			})
	};
	View()
		.test_id("avoidable-fees-card")
		.class("w-full gap-2.5 rounded-xl border-2 p-4")
		.class(tone_class("border", CORAL.pen))
		.class(crate::theme::BG_CORAL_WASH)
		.child(
			Heading(2, En.spending_cuts_fees_heading())
				.class(DISPLAY)
				.class("text-lg"),
		)
		.child(
			Text(format!(
				"Recorded in {}: {} spent · up to {} avoidable ({}/mo) · {} already saved.",
				fees.currency_code,
				money(fees.total_spent_minor),
				money(fees.could_have_saved_up_to_minor),
				money(fees.monthly_up_to_minor),
				money(fees.has_saved_minor),
			))
			.class("text-sm font-semibold"),
		)
		.child(
			Text(fees.explanation.clone())
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(open_fines)
}

fn mcp_email_card(
	screen: &Screen,
	review: &SpendingCutsReview,
	state: &State,
	ai_apps: RwSignal<bool>,
) -> Element {
	if crate::services::display::get().money.hidden {
		return Text(En.prefs_export());
	}
	let privacy_note = if review.email_privacy_note.trim().is_empty() {
		En.spending_cuts_mcp_privacy().to_owned()
	} else {
		review.email_privacy_note.clone()
	};
	let prompt = mcp_prompt_text(review);
	let prompt_copied = state.copied.as_deref() == Some("mcp-prompt");

	let copy_prompt = {
		let screen = screen.clone();
		let prompt = prompt.clone();
		SketchButton(if prompt_copied {
			En.spending_cuts_mcp_copied()
		} else {
			En.spending_cuts_mcp_copy_prompt()
		})
		.on_press(move || screen.copy("mcp-prompt".to_owned(), prompt.clone()))
	};
	let connections_btn = calm::action(En.spending_cuts_mcp_connections())
		.on_press(move || ai_apps.set(true));

	let queries = (!review.suggested_email_queries.is_empty()).then(|| {
		View()
			.class("w-full gap-2 pt-1")
			.child(
				Heading(3, En.spending_cuts_mcp_queries_heading())
					.class("text-sm font-bold")
					.class(crate::theme::TEXT_INK),
			)
			.children(
				review
					.suggested_email_queries
					.iter()
					.enumerate()
					.map(|(idx, query)| {
						let key = format!("email-query-{idx}");
						let copied = state.copied.as_deref() == Some(key.as_str());
						let screen = screen.clone();
						let hint = query.query_hint.clone();
						View()
							.class("w-full gap-1 rounded-lg border p-2.5")
							.class(crate::theme::BORDER_RULE)
							.class(crate::theme::BG_PAPER)
							.child(
								View()
									.class("flex-row items-center justify-between gap-2")
									.child(
										Text(query.label.clone())
											.class("min-w-0 flex-1 text-sm font-semibold"),
									)
									.child(
										calm::action(if copied {
											En.spending_cuts_mcp_copied()
										} else {
											"Copy"
										})
										.on_press(move || screen.copy(key.clone(), hint.clone())),
									),
							)
							.child(
								Text(query.query_hint.clone())
									.class(FIGURES)
									.class("text-[0.8125rem]")
									.class(crate::theme::TEXT_INK),
							)
							.child(
								Text(query.reason.clone())
									.class("text-[0.8125rem]")
									.class(crate::theme::TEXT_INK_2),
							)
					}),
			)
	});

	View()
		.test_id("mcp-email-crosscheck-card")
		.class("w-full gap-3 rounded-xl border-2 p-4")
		.class(tone_class("border", SKY.pen))
		.class(tone_class("bg", SKY.wash))
		.child(
			View()
				.class("flex-row items-center gap-2")
				.child(Icon::Lock.draw("size-5 shrink-0", SKY.pen))
				.child(
					Heading(2, En.spending_cuts_mcp_heading())
						.class(DISPLAY)
						.class("min-w-0 flex-1 text-lg"),
				),
		)
		.child(
			Text(privacy_note)
				.class("text-sm")
				.class(LARGE_LEADING),
		)
		.child(
			View()
				.class("w-full rounded-lg border p-3")
				.class(crate::theme::BORDER_RULE)
				.class(crate::theme::BG_PAPER)
				.child(
					Text(prompt)
						.test_id("mcp-cut-spending-prompt")
						.class("text-sm")
						.class(LARGE_LEADING),
				),
		)
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-2")
				.child(copy_prompt)
				.child(connections_btn),
		)
		.children(queries)
}
