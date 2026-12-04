//! What kind of account each one is and what was agreed with its lender:
//! the product picker and its fields, the panel above a register, the
//! terms and add-a-fee sheets, the debts list and the payoff planner.

use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_debt::Charge;
use openbudget_debt::Field;
use openbudget_debt::Product;
use openbudget_debt::mileage::DistanceUnit;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::AccountTermsInput;
use openbudget_serverpod_client::Terms;
use reactive_graph::traits::UpdateUntracked;

use super::Context;
use super::debt;
use super::debt::Fact;
use super::debt::TermsDraft;
use super::papers;
use super::papers::Original;
use super::entry::field;
use super::entry::labeled;
use super::table;
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::routes::Accounts;
use crate::services::account_terms::TermsState;
use crate::services::tasks;
use crate::theme::*;

const SAVING: &str = "Saving…";

/// What Jot read for an account, left for the sheet it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AccountHandOver {
	/// A new account: its name, product, opening balance and terms.
	SetUp {
		name: String,
		product: Product,
		balance: String,
		currency: Option<String>,
		terms: Terms,
		/// The file the details were read from, to keep with the account.
		original: Option<Original>,
	},
	/// New or changed terms for an account, laid over what is stored.
	Terms {
		product: Option<Product>,
		terms: Terms,
		original: Option<Original>,
	},
	/// A fee on an account.
	Fee {
		charge: Charge,
		amount: String,
		day: Option<NaiveDate>,
	},
}

/// `patch` laid over `base`: every term `patch` states replaces the stored
/// one.
pub(crate) fn overlay(base: &Terms, patch: &Terms) -> Terms {
	macro_rules! pick {
		($($field:ident),*) => {
			Terms {
				$($field: patch.$field.clone().or_else(|| base.$field.clone()),)*
				deferred_interest: patch.deferred_interest || base.deferred_interest,
				minimum_plus_interest: patch.minimum_plus_interest || base.minimum_plus_interest,
			}
		};
	}
	pick!(
		lender,
		rate_bps,
		promo_rate_bps,
		promo_ends_on,
		credit_limit_minor,
		minimum_percent_bps,
		minimum_floor_minor,
		payment_day,
		statement_day,
		scheduled_payment_minor,
		principal_minor,
		deposit_minor,
		term_months,
		first_payment_on,
		final_payment_minor,
		distance_unit,
		annual_distance,
		excess_distance_milli_minor,
		distance_at_start,
		distance_now,
		distance_now_on
	)
}

pub(super) fn today(ctx: &Context) -> Option<NaiveDate> {
	ctx.session
		.budget_entity(&ctx.route.entity_id)
		.and_then(|entity| crate::services::entity_today(&entity.time_zone))
		.or_else(|| crate::services::entity_today("UTC"))
}

/// The product choice: the family first, then the product within it, so
/// the fields below follow what the account is.
pub(super) fn product_picker(
	selected: Product,
	busy: bool,
	choose: impl Fn(Product) + Clone + Send + Sync + 'static,
) -> Element {
	let group = debt::GROUPS
		.iter()
		.position(|(_, products)| products.contains(&selected))
		.unwrap_or(0);
	let families = calm_forms::choice_group(
		"Account type",
		debt::GROUPS
			.iter()
			.enumerate()
			.map(|(index, (name, products))| {
				let choose = choose.clone();
				let first = products[0];
				calm_forms::choice_disabled(name, index == group, busy)
					.on_press(move || choose(first))
			}),
	);
	let products = debt::GROUPS[group].1;
	View()
		.class("gap-2")
		.child(families)
		.children((products.len() > 1).then(|| {
			calm_forms::choice_group(
				"Which one",
				products.iter().map(|product| {
					let choose = choose.clone();
					let product = *product;
					calm_forms::choice_detail(
						debt::name(product),
						debt::detail(product),
						product == selected,
					)
					.on_press(move || choose(product))
				}),
			)
		}))
}

type Assign = fn(&mut TermsDraft, String);

fn input(
	label: &str,
	value: &str,
	busy: bool,
	draft: RwSignal<TermsDraft>,
	set: Assign,
) -> Element {
	labeled(
		label,
		field(label, value)
			.unavailable(busy.then_some(SAVING))
			.on_change(move |value| draft.update(|draft| set(draft, value.to_owned()))),
	)
}

fn amount(
	label: &str,
	value: &str,
	currency: &str,
	busy: bool,
	draft: RwSignal<TermsDraft>,
	set: Assign,
) -> Element {
	labeled(
		label,
		field(label, value)
			.keyboard(calm_forms::amount_keyboard(currency))
			.unavailable(busy.then_some(SAVING))
			.on_change(move |value| draft.update(|draft| set(draft, value.to_owned()))),
	)
}

fn tick(
	label: &str,
	checked: bool,
	draft: RwSignal<TermsDraft>,
	set: fn(&mut TermsDraft, bool),
) -> Element {
	View()
		.class("flex-row items-center gap-1")
		.child(calm_forms::check(label, checked, move |checked| {
			draft.update(|draft| set(draft, checked))
		}))
		.child(Text(label.to_owned()).class("min-w-0 flex-1 text-sm"))
}

/// The fields `product` asks for, in its order.
pub(super) fn fields(
	product: Product,
	currency: &str,
	draft: RwSignal<TermsDraft>,
	busy: bool,
) -> Element {
	let current = draft.get();
	let mut list = View().class("gap-3").test_id("account-terms-fields");
	for field in product.fields() {
		list = match field {
			Field::Lender => list.child(input("Lender", &current.lender, busy, draft, |d, v| {
				d.lender = v
			})),
			Field::Rate => list.child(input(
				debt::rate_label(product),
				&current.rate,
				busy,
				draft,
				|d, v| d.rate = v,
			)),
			Field::Promo => list
				.child(input(
					"Promotional rate (%)",
					&current.promo_rate,
					busy,
					draft,
					|d, v| d.promo_rate = v,
				))
				.child(input(
					"Promotion ends (YYYY-MM-DD)",
					&current.promo_ends,
					busy,
					draft,
					|d, v| d.promo_ends = v,
				)),
			Field::DeferredInterest => list.child(tick(
				"Interest is charged back if the promotion ends with a balance",
				current.deferred,
				draft,
				|d, v| d.deferred = v,
			)),
			Field::CreditLimit => list.child(amount(
				debt::limit_label(product),
				&current.credit_limit,
				currency,
				busy,
				draft,
				|d, v| d.credit_limit = v,
			)),
			Field::Minimum => list
				.child(input(
					"Minimum payment (% of the balance)",
					&current.minimum_percent,
					busy,
					draft,
					|d, v| d.minimum_percent = v,
				))
				.child(tick(
					"Plus that month’s interest",
					current.minimum_plus_interest,
					draft,
					|d, v| d.minimum_plus_interest = v,
				))
				.child(amount(
					"Smallest minimum payment",
					&current.minimum_floor,
					currency,
					busy,
					draft,
					|d, v| d.minimum_floor = v,
				)),
			Field::PaymentDay => list.child(input(
				"Payment day of the month",
				&current.payment_day,
				busy,
				draft,
				|d, v| d.payment_day = v,
			)),
			Field::StatementDay => list.child(input(
				"Statement day of the month",
				&current.statement_day,
				busy,
				draft,
				|d, v| d.statement_day = v,
			)),
			Field::ScheduledPayment => list.child(amount(
				"Monthly payment",
				&current.monthly,
				currency,
				busy,
				draft,
				|d, v| d.monthly = v,
			)),
			Field::Principal => list.child(amount(
				"Amount borrowed",
				&current.principal,
				currency,
				busy,
				draft,
				|d, v| d.principal = v,
			)),
			Field::Deposit => list.child(amount(
				"Deposit",
				&current.deposit,
				currency,
				busy,
				draft,
				|d, v| d.deposit = v,
			)),
			Field::Term => list.child(input(
				"Number of monthly payments",
				&current.term,
				busy,
				draft,
				|d, v| d.term = v,
			)),
			Field::FirstPayment => list.child(input(
				"First payment date (YYYY-MM-DD)",
				&current.first_payment,
				busy,
				draft,
				|d, v| d.first_payment = v,
			)),
			Field::FinalPayment => {
				let label = if product == Product::PersonalContractPurchase {
					"Optional final payment"
				} else {
					"Final payment"
				};
				list.child(amount(
					label,
					&current.final_payment,
					currency,
					busy,
					draft,
					|d, v| d.final_payment = v,
				))
			}
			Field::Mileage => mileage_fields(list, &current, currency, draft, busy),
		};
	}
	list
}

fn mileage_fields(
	list: Element,
	current: &TermsDraft,
	currency: &str,
	draft: RwSignal<TermsDraft>,
	busy: bool,
) -> Element {
	let unit = current.unit.unwrap_or(DistanceUnit::Miles);
	let per = match unit {
		DistanceUnit::Miles => "mile",
		DistanceUnit::Kilometres => "kilometre",
	};
	list.child(calm_forms::choice_group(
		"Distance in",
		[
			(DistanceUnit::Miles, "Miles"),
			(DistanceUnit::Kilometres, "Kilometres"),
		]
		.map(|(choice, name)| {
			calm_forms::choice_disabled(name, unit == choice, busy)
				.on_press(move || draft.update(|draft| draft.unit = Some(choice)))
		}),
	))
	.child(input(
		"Allowance a year",
		&current.annual,
		busy,
		draft,
		|d, v| d.annual = v,
	))
	.child(amount(
		&format!("Charge per {per} over"),
		&current.excess,
		currency,
		busy,
		draft,
		|d, v| d.excess = v,
	))
	.child(input(
		"Odometer at the start",
		&current.distance_start,
		busy,
		draft,
		|d, v| d.distance_start = v,
	))
	.child(input(
		"Odometer now",
		&current.distance_now,
		busy,
		draft,
		|d, v| d.distance_now = v,
	))
	.child(input(
		"Odometer read on (YYYY-MM-DD)",
		&current.distance_now_on,
		busy,
		draft,
		|d, v| d.distance_now_on = v,
	))
}

fn figure(fact: &Fact) -> Element {
	View()
		.role(Role::ListItem)
		.class("min-w-[9rem] max-w-full flex-1 gap-0.5")
		.child(
			Text(fact.label.clone())
				.class("text-xs")
				.class(tone_class("text", INK_3)),
		)
		.child(
			View()
				.class("flex-row items-start gap-1")
				.children(
					fact.warn
						.then(|| Icon::Alert.draw("size-4 shrink-0", OVERSPENT_PEN)),
				)
				.child(
					Text(fact.value.clone())
						.class("min-w-0 text-sm font-semibold")
						.class(tone_class(
							"text",
							if fact.warn { OVERSPENT_PEN } else { INK },
						)),
				),
		)
}

/// The account's product, what its terms mean today, and its actions.
/// Nothing until the terms have been read, so the register does not jump.
pub(super) fn panel(ctx: &Context, account: &Account, writable: bool) -> Option<Element> {
	let id = account.id.clone()?;
	if !matches!(ctx.terms.state(), TermsState::Ready(_) | TermsState::Failed) {
		return None;
	}
	let stored = ctx.terms.get(&id);
	let product = debt::product_of(account, stored.as_ref())?;
	let facts = today(ctx)
		.map(|today| {
			debt::facts(
				account,
				product,
				stored
					.as_ref()
					.map_or(&Terms::default(), |stored| &stored.terms),
				today,
			)
		})
		.unwrap_or_default();
	let details = ctx.clone();
	let details_route = ctx.route.clone().with_sheet("terms");
	let details_focus = leptoskit::native::FocusRequest::new();
	let fee = ctx.clone();
	let fee_route = ctx.route.clone().with_sheet("fee");
	let fee_focus = leptoskit::native::FocusRequest::new();
	let actions = writable.then(|| {
		View()
			.class("flex-row flex-wrap gap-x-2")
			.child(
				ledger_layout::quiet_action(
					if stored.is_some() {
						"Edit details"
					} else {
						"Add details"
					},
					Icon::Pen,
				)
				.test_id("account-details")
				.focus_on(details_focus)
				.on_press(move || details.open_sheet(details_route.clone(), details_focus)),
			)
			.child(
				ledger_layout::quiet_action("Add a fee", Icon::Add)
					.test_id("account-add-fee")
					.focus_on(fee_focus)
					.on_press(move || fee.open_sheet(fee_route.clone(), fee_focus)),
			)
	});
	Some(
		View()
			.test_id("account-panel")
			.class("gap-2")
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-3 gap-y-1")
					.child(
						View()
							.class("shrink-0 rounded-md px-2 py-1")
							.class(tone_class("bg", MIST_2))
							.child(Text(debt::name(product)).class("text-xs font-bold")),
					)
					.children(actions),
			)
			.children((!facts.is_empty()).then(|| {
				View()
					.role(Role::List)
					.aria_label(format!("{} details", debt::name(product)))
					.class("flex-row flex-wrap gap-x-4 gap-y-2")
					.children(facts.iter().map(figure))
			}))
			.children(papers::section(ctx, &id, &account.name, writable)),
	)
}

/// Puts the account's terms back as they were before a change.
pub(super) async fn restore(
	ctx: &Context,
	id: String,
	previous: Option<(Product, Terms)>,
) -> Result<(), crate::services::session::SessionError> {
	let saved = ctx
		.session
		.request(|client, token| {
			let (id, previous) = (id.clone(), previous.clone());
			async move {
				match previous {
					Some((product, terms)) => client
						.set_account_terms(&token, &id, &AccountTermsInput::new(product, terms))
						.await
						.map(Some),
					None => client.clear_account_terms(&token, &id).await.map(|()| None),
				}
			}
		})
		.await?;
	ctx.terms.put(&id, saved);
	Ok(())
}

/// The terms sheet: the product within the account's kind, and the fields
/// it asks for.
pub(super) fn terms_sheet(ctx: &Context, account: &Account) -> Element {
	let id = account.id.clone().unwrap_or_default();
	let stored = ctx.terms.get(&id);
	let scope = (ctx.session.generation(), &ctx.route.entity_id, &id, "terms");
	let kind = debt::debt_kind(&account.kind);
	let handed = ctx
		.memory
		.with_untracked(|state| state.account_hand_over.clone());
	let (handed_product, handed_terms, handed_original) = match handed {
		Some(AccountHandOver::Terms {
			product,
			terms,
			original,
		}) => (product, Some(terms), original),
		_ => (None, None, None),
	};
	let original = remember_keyed(&(&scope, "original"), || handed_original);
	let keep_original = remember_keyed(&(&scope, "keep"), || true);
	let currency = account.currency_code.clone();
	let draft = remember_keyed(&(&scope, "draft"), || {
		let base = stored
			.as_ref()
			.map(|stored| stored.terms.clone())
			.unwrap_or_default();
		let terms = handed_terms.map_or(base.clone(), |patch| overlay(&base, &patch));
		TermsDraft::from_terms(&terms, &currency)
	});
	let chosen = remember_keyed(&scope, || {
		ctx.memory
			.update_untracked(|state| state.account_hand_over = None);
		handed_product
			.filter(|product| Some(product.kind()) == kind)
			.or_else(|| stored.as_ref().map(|stored| stored.product))
			.or_else(|| kind.map(Product::default_for))
			.unwrap_or(Product::OtherDebt)
	});
	let busy = remember_keyed(&scope, || false);
	let error = remember_keyed(&scope, String::new);
	let current = chosen.get();
	let close = ctx.clone();
	let close_button = ctx.clone();
	let parsed = draft.get().parse(current, &currency);
	let reason = match (&parsed, busy.get()) {
		(_, true) => Some(SAVING.to_owned()),
		(Err(message), _) => Some(message.clone()),
		(Ok(_), _) => None,
	};
	let choices: Vec<Product> = Product::ALL
		.into_iter()
		.filter(|product| Some(product.kind()) == kind)
		.collect();
	let save_ctx = ctx.clone();
	let save_id = id.clone();
	let product = current;
	let name = account.name.clone();
	let previous = stored
		.as_ref()
		.map(|stored| Box::new((stored.product, stored.terms.clone())));
	let save = move || {
		let Ok(terms) = parsed.clone() else { return };
		if busy.get_untracked() {
			return;
		}
		let keeping = original
			.get_untracked()
			.filter(|_| keep_original.get_untracked());
		busy.set(true);
		error.set(String::new());
		let ctx = save_ctx.clone();
		let id = save_id.clone();
		let name = name.clone();
		let previous = previous.clone();
		tasks::spawn(async move {
			let generation = ctx.session.generation();
			let result = ctx
				.session
				.request(|client, token| {
					let (id, terms) = (id.clone(), terms.clone());
					async move {
						client
							.set_account_terms(&token, &id, &AccountTermsInput::new(product, terms))
							.await
					}
				})
				.await;
			if ctx.session.generation() != generation {
				return;
			}
			let Ok(saved) = result else {
				let _ = busy.try_set(false);
				let _ = error.try_set(
					"Could not save the details. Your changes are kept. Try again.".into(),
				);
				return;
			};
			ctx.terms.put(&id, Some(saved));
			let notice = match &keeping {
				Some(original) => {
					if papers::keep(&ctx, &id, original).await.is_ok() {
						format!("Saved the details of {name} and kept {}.", original.name)
					} else {
						format!(
							"Saved the details of {name}. Could not keep {}: attach it from the account.",
							original.name
						)
					}
				}
				None => format!("Saved the details of {name}."),
			};
			let _ = busy.try_set(false);
			ctx.memory.update(|state| {
				state.announce(notice);
				state.record_account_undo(
					super::account::Restore::Terms {
						id: id.clone(),
						previous,
					},
					format!("Restored the details of {name}."),
				);
			});
			if ctx.navigation.current() == ctx.route.clone().into() {
				ctx.close_sheet();
			}
		});
	};
	let save = std::sync::Arc::new(save);
	let mut form = View()
		.class("gap-3")
		.child(
			View()
				.class("flex-row items-center justify-between")
				.child(calm::sheet_title("Account details"))
				.child(
					ledger_layout::icon_button("Close account details", Icon::Close)
						.unavailable(busy.get().then_some(SAVING))
						.on_press(move || close_button.close_sheet()),
				),
		)
		.child(Text(format!(
			"What was agreed for {}. Every figure is optional; each one you add sharpens the panel and the payoff plan.",
			account.name
		)).class("text-sm"));
	if choices.len() > 1 {
		form = form.child(calm_forms::choice_group(
			"Account type",
			choices.into_iter().map(|choice| {
				calm_forms::choice_detail(
					debt::name(choice),
					debt::detail(choice),
					choice == current,
				)
				.on_press(move || chosen.set(choice))
			}),
		));
	}
	form = form
		.child(fields(current, &currency, draft, busy.get()))
		.children(
			original
				.get()
				.map(|original| papers::keep_tick(&original, keep_original)),
		)
		.child(calm::primary_with_reason(
			SketchPrimary("Save details")
				.test_id("account-details-save")
				.enabled(reason.is_none())
				.on_press({
					let save = save.clone();
					move || save()
				}),
			reason,
		))
		.children((!error.get().is_empty()).then(|| Text(error.get()).role(Role::Alert)));
	ledger_layout::sheet(
		"Account details",
		"account-details-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::titled(form),
		move || {
			if !busy.get_untracked() {
				close.close_sheet();
			}
		},
	)
}

#[derive(Clone)]
struct FeeDraft {
	charge: Charge,
	amount: String,
	day: String,
	memo: String,
}

/// Adds a fee or charge to the register's account, as a transaction that
/// takes from it, with Undo.
pub(super) fn fee_sheet(ledger: &super::table::Ledger) -> Element {
	let ctx = &ledger.ctx;
	let account = &ledger.account;
	let id = account.id.clone().unwrap_or_default();
	let stored = ctx.terms.get(&id);
	let product = debt::product_of(account, stored.as_ref()).unwrap_or(Product::OtherDebt);
	let charges = product.charges();
	let scope = (ctx.session.generation(), &ctx.route.entity_id, &id, "fee");
	let draft = remember_keyed(&scope, || {
		let handed = ctx
			.memory
			.with_untracked(|state| state.account_hand_over.clone());
		ctx.memory
			.update_untracked(|state| state.account_hand_over = None);
		match handed {
			Some(AccountHandOver::Fee {
				charge,
				amount,
				day,
			}) => FeeDraft {
				charge,
				amount,
				day: day.map_or_else(crate::services::initial_date, |day| day.to_string()),
				memo: String::new(),
			},
			_ => FeeDraft {
				charge: charges.first().copied().unwrap_or(Charge::Other),
				amount: String::new(),
				day: today(ctx).map_or_else(crate::services::initial_date, |day| day.to_string()),
				memo: String::new(),
			},
		}
	});
	let busy = remember_keyed(&scope, || false);
	let error = remember_keyed(&scope, String::new);
	let current = draft.get();
	let code = account.currency_code.clone();
	let minor = openbudget_money::parse_minor_units(
		&current.amount,
		openbudget_money::currency_decimals_for_code(&code),
	)
	.filter(|minor| *minor > 0);
	let date = table::date(&current.day);
	let reason = if busy.get() {
		Some(SAVING.to_owned())
	} else if minor.is_none() {
		Some("Enter the fee’s amount.".to_owned())
	} else if date.is_none() {
		Some("Enter the date in YYYY-MM-DD format.".to_owned())
	} else {
		None
	};
	let mut kinds: Vec<Charge> = charges.to_vec();
	if !kinds.contains(&current.charge) {
		kinds.insert(0, current.charge);
	}
	let close = ctx.clone();
	let close_button = ctx.clone();
	let save_ledger = ledger.clone();
	let save = std::sync::Arc::new(move || {
		let (Some(minor), Some(date)) = (minor, date) else {
			return;
		};
		if busy.get_untracked() {
			return;
		}
		busy.set(true);
		error.set(String::new());
		let ledger = save_ledger.clone();
		let current = draft.get_untracked();
		tasks::spawn(async move {
			let ctx = ledger.ctx.clone();
			let id = ledger.account.id.clone().unwrap_or_default();
			let generation = ctx.session.generation();
			let memo = current.memo.trim().to_owned();
			let result = ctx
				.session
				.request(|client, token| {
					let (id, memo) = (id.clone(), memo.clone());
					async move {
						client
							.add_account_charge(
								&token,
								&id,
								current.charge,
								minor,
								&table::wire_day(date),
								(!memo.is_empty()).then_some(memo.as_str()),
							)
							.await
					}
				})
				.await;
			if ctx.session.generation() != generation {
				return;
			}
			let _ = busy.try_set(false);
			let Ok(charge) = result else {
				let _ =
					error.try_set("Could not add the fee. Your entry is kept. Try again.".into());
				return;
			};
			ledger.load(false);
			ledger.refresh_balances();
			ctx.accounts.refresh(&ctx.session, &ctx.route.entity_id);
			let message = format!(
				"Added {} of {} to {}.",
				debt::charge_name(charge.kind).to_lowercase(),
				openbudget_money::format_minor_for_code(charge.amount_minor, &code_of(&ledger)),
				ledger.account.name,
			);
			ctx.memory.update(|state| {
				state.announce(message.clone());
				state.record_undo(
					super::changes::Mutation::Delete(charge.transaction_id.clone()),
					message,
				);
			});
			if ctx.navigation.current() == ctx.route.clone().into() {
				ctx.close_sheet();
			}
		});
	});
	let form = View()
		.class("gap-3")
		.child(
			View()
				.class("flex-row items-center justify-between")
				.child(calm::sheet_title("Add a fee"))
				.child(
					ledger_layout::icon_button("Close add a fee", Icon::Close)
						.unavailable(busy.get().then_some(SAVING))
						.on_press(move || close_button.close_sheet()),
				),
		)
		.child(
			Text(format!(
				"It is added to what {} owes, dated when it was charged.",
				account.name
			))
			.class("text-sm"),
		)
		.child(calm_forms::choice_group(
			"What for",
			kinds.into_iter().map(|kind| {
				calm_forms::choice_disabled(
					debt::charge_name(kind),
					kind == current.charge,
					busy.get(),
				)
				.on_press(move || draft.update(|draft| draft.charge = kind))
			}),
		))
		.child(labeled(
			"Amount",
			field("Amount", &current.amount)
				.keyboard(calm_forms::amount_keyboard(&code))
				.unavailable(busy.get().then_some(SAVING))
				.on_change(move |value| draft.update(|draft| draft.amount = value.to_owned())),
		))
		.child(labeled(
			"Date",
			field("Date", &current.day)
				.unavailable(busy.get().then_some(SAVING))
				.on_change(move |value| draft.update(|draft| draft.day = value.to_owned())),
		))
		.child(labeled(
			"Note",
			field("Note", &current.memo)
				.unavailable(busy.get().then_some(SAVING))
				.on_change(move |value| draft.update(|draft| draft.memo = value.to_owned())),
		))
		.child(calm::primary_with_reason(
			SketchPrimary("Add fee")
				.test_id("account-fee-save")
				.enabled(reason.is_none())
				.on_press({
					let save = save.clone();
					move || save()
				}),
			reason,
		))
		.children((!error.get().is_empty()).then(|| Text(error.get()).role(Role::Alert)));
	ledger_layout::sheet(
		"Add a fee",
		"account-fee-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::titled(form),
		move || {
			if !busy.get_untracked() {
				close.close_sheet();
			}
		},
	)
}

fn code_of(ledger: &super::table::Ledger) -> String {
	ledger.account.currency_code.clone()
}

/// The loans and other debts kept beside the budget, and the way into the
/// payoff planner.
pub(super) fn debts_section(ctx: &Context, accounts: &[Account]) -> Option<Element> {
	let terms = ctx.terms.ready();
	let tracked: Vec<&Account> = accounts
		.iter()
		.filter(|account| {
			!account.on_budget
				&& debt::is_debt(account, account.id.as_deref().and_then(|id| terms.get(id)))
		})
		.collect();
	let owing = accounts.iter().any(|account| {
		account.balance_minor < 0
			&& debt::is_debt(account, account.id.as_deref().and_then(|id| terms.get(id)))
	});
	if tracked.is_empty() && !owing {
		return None;
	}
	let mut list = View().role(Role::List).aria_label("Debts");
	for account in tracked {
		let Some(id) = &account.id else { continue };
		let product = debt::product_of(account, terms.get(id));
		let destination = Accounts::for_account(&ctx.route.entity_id, Some(id.clone()));
		let nav = ctx.navigation.clone();
		let owed = (-account.balance_minor).max(0);
		list = list.child(
			calm_forms::account_row(
				&account.name,
				&budget_amount(owed, &account.currency_code),
				None,
				Some(format!("{} · owed", product.map_or("Debt", debt::name))),
				false,
			)
			.class("relative min-h-16 min-w-0 px-2")
			.child(Icon::Right.draw("size-4", INK_3))
			.on_press(move || {
				if matches!(nav.current(), crate::routes::Route::Accounts(active) if active.sheet.is_some())
				{
					nav.replace(destination.clone());
				} else {
					nav.navigate(destination.clone());
				}
			}),
		);
	}
	let opener = leptoskit::native::FocusRequest::new();
	let planner = ctx.clone();
	let planner_route = ctx.route.clone().with_sheet("payoff");
	Some(
		View()
			.test_id("accounts-debts")
			.class("gap-1")
			.child(
				View()
					.class("flex-row flex-wrap items-center justify-between gap-x-3")
					.child(calm::section_heading("Debts"))
					.child(
						Text("Loans are tracked beside your budget")
							.class("text-sm")
							.class(tone_class("text", INK_3)),
					),
			)
			.children((!list.children.is_empty()).then_some(list))
			.children(owing.then(|| {
				ledger_layout::quiet_action("Plan paying them off", Icon::Plan)
					.test_id("accounts-plan-payoff")
					.focus_on(opener)
					.on_press(move || planner.open_sheet(planner_route.clone(), opener))
			})),
	)
}

/// The payoff planner: what the lenders ask, and three ways to spend a
/// monthly amount on the debts, in each currency apart.
pub(super) fn payoff_sheet(ctx: &Context, accounts: &[Account]) -> Element {
	let close = ctx.clone();
	let close_button = ctx.clone();
	let terms = ctx.terms.ready();
	let groups = today(ctx)
		.map(|today| debt::groups(accounts, &terms, today))
		.unwrap_or_default();
	let today = today(ctx);
	let recent = super::month::recent(ctx, today).get();
	let entity = ctx.session.budget_entity(&ctx.route.entity_id);
	let base_currency = entity
		.as_ref()
		.map_or_else(String::new, |entity| entity.base_currency_code.clone());
	let country = entity.map_or_else(String::new, |entity| entity.country_code);
	let mut form = View()
		.class("gap-4")
		.child(
			View()
				.class("flex-row items-center justify-between")
				.child(calm::sheet_title("Pay off debts"))
				.child(
					ledger_layout::icon_button("Close the payoff plan", Icon::Close)
						.on_press(move || close_button.close_sheet()),
				),
		)
		.child(
			Text(
				"Choose what to put towards your debts each month. Figures are estimates from the details you entered: lenders charge interest daily, so theirs will differ a little. This is guidance, not regulated financial advice.",
			)
			.class("text-sm"),
		);
	if groups.is_empty() {
		form = form.child(calm::empty("Nothing is owed on your debts.", None));
	}
	let mut signs = Vec::new();
	let mut sections = Vec::new();
	for group in groups {
		let (section, situation) = payoff_group(ctx, &group, today, &recent, &base_currency);
		if let Some(situation) = situation {
			for sign in openbudget_debt::help::signs(situation) {
				if !signs.contains(&sign) {
					signs.push(sign);
				}
			}
		}
		sections.push(section);
	}
	form = form
		.children(super::month::signposts(&country, &signs))
		.children(sections);
	ledger_layout::sheet(
		"Pay off debts",
		"accounts-payoff-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::titled(form),
		move || close.close_sheet(),
	)
}

fn payoff_group(
	ctx: &Context,
	group: &debt::Group,
	today: Option<NaiveDate>,
	recent: &super::month::Recent,
	base_currency: &str,
) -> (Element, Option<openbudget_debt::help::Situation>) {
	let code = group.currency.clone();
	let decimals = openbudget_money::currency_decimals_for_code(&code);
	let required = group.required();
	let typed = remember_keyed(
		&(
			ctx.session.generation(),
			&ctx.route.entity_id,
			"payoff",
			&code,
		),
		|| openbudget_money::format_minor_units(required.max(0), decimals),
	);
	let monthly = openbudget_money::parse_minor_units(&typed.get(), decimals);
	let amount = |minor: i64| openbudget_money::format_minor_for_code(minor, &code);
	let name = |id: &str| group.names.get(id).cloned().unwrap_or_default();
	let month = |month: u32| {
		today
			.and_then(|today| today.checked_add_months(chrono::Months::new(month)))
			.map_or_else(
				|| format!("{month} months"),
				|date| date.format("%B %Y").to_string(),
			)
	};
	let mut section = View()
		.test_id(format!("payoff-{code}"))
		.class("gap-3")
		.child(calm::section_heading(&format!("{code} debts")))
		.child(Text(format!(
			"The lenders ask for about {} next month.",
			amount(required)
		)));
	for (account, missing) in &group.missing {
		section = section.child(
			Text(match missing {
				debt::Missing::Rate => {
					format!("{account} has no interest rate yet, so it is counted at 0%.")
				}
				debt::Missing::Repayment => {
					format!(
						"{account} has no minimum or monthly payment yet, so only spare money goes to it."
					)
				}
			})
			.class("text-sm")
			.class(tone_class("text", NEEDS_MONEY_PEN)),
		);
	}
	section = section.child(labeled(
		&format!("Each month for debts ({code})"),
		field(&format!("Each month for debts ({code})"), &typed.get())
			.keyboard(calm_forms::amount_keyboard(&code))
			.on_change(move |value| typed.set(value.to_owned())),
	));
	let Some(monthly) = monthly else {
		return (
			section.child(Text("Enter an amount to see the plans.").class("text-sm")),
			None,
		);
	};
	let situation = super::month::situation(group, monthly, recent);
	section = section.children(super::month::this_month(
		group,
		monthly,
		recent,
		base_currency,
		&month,
	));
	let plans = openbudget_debt::plan::compare(&group.debts, monthly);
	let baseline = plans[0].interest_minor;
	let best = plans
		.iter()
		.skip(1)
		.min_by_key(|plan| (plan.interest_minor, plan.months.unwrap_or(u32::MAX)))
		.map(|plan| plan.strategy.clone());
	let mut list = View().role(Role::List).class("gap-3");
	for plan in &plans {
		let mut lines = Vec::new();
		lines.push(match plan.months {
			Some(months) => format!("Debt-free by {}", month(months)),
			None => "Not debt-free within 50 years".to_owned(),
		});
		lines.push(format!("Interest: about {}", amount(plan.interest_minor)));
		if plan.strategy != openbudget_debt::Strategy::Minimums && baseline > plan.interest_minor {
			lines.push(format!(
				"Saves about {} against the minimums",
				amount(baseline - plan.interest_minor)
			));
		}
		let order: Vec<String> = plan
			.outcomes
			.iter()
			.filter(|outcome| outcome.cleared.is_some())
			.map(|outcome| name(&outcome.id))
			.collect();
		if order.len() > 1 {
			lines.push(format!("Clears {}", order.join(", then ")));
		}
		let mut warnings = Vec::new();
		if plan.short_minor > 0 {
			warnings.push(format!(
				"{} short of what the lenders ask in the hardest month",
				amount(plan.short_minor)
			));
		}
		for outcome in &plan.outcomes {
			if let Some(lump) = outcome.lump {
				warnings.push(format!(
					"Set aside {} for {}’s final payment in {}",
					amount(lump.minor),
					name(&outcome.id),
					month(lump.month)
				));
			}
			if outcome.deferred_charged_minor > 0 {
				warnings.push(format!(
					"About {} of deferred interest charged back on {}",
					amount(outcome.deferred_charged_minor),
					name(&outcome.id)
				));
			}
		}
		let recommended = best.as_ref() == Some(&plan.strategy);
		list = list.child(
			View()
				.role(Role::ListItem)
				.test_id(format!(
					"payoff-plan-{}",
					debt::strategy_name(&plan.strategy)
				))
				.class("relative gap-1 py-2")
				.child(calm::row_rule(calm::Rule::Light))
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-x-2")
						.child(
							Text(debt::strategy_name(&plan.strategy))
								.class("text-base font-semibold"),
						)
						.children(recommended.then(|| {
							View()
								.class("rounded-md px-2 py-0.5")
								.class(tone_class("bg", FUNDED_MARKER))
								.child(Text("Costs least").class("text-xs font-bold"))
						})),
				)
				.child(
					Text(debt::strategy_detail(&plan.strategy))
						.class("text-xs")
						.class(tone_class("text", INK_3)),
				)
				.children(lines.into_iter().map(|line| Text(line).class("text-sm")))
				.children(warnings.into_iter().map(|line| {
					View()
						.class("flex-row items-start gap-1")
						.child(Icon::Alert.draw("size-4 shrink-0", OVERSPENT_PEN))
						.child(
							Text(line)
								.class("min-w-0 text-sm")
								.class(tone_class("text", OVERSPENT_PEN)),
						)
				})),
		);
	}
	(section.child(list), Some(situation))
}

/// Terms Jot read, as the sheets' terms. A promotion read as a number of
/// months ends that many months from `today`, and payments left on an
/// agreement of known length date its first payment.
pub(crate) fn from_intake(read: &openbudget_intake::Terms, today: NaiveDate) -> Terms {
	let day = |date: NaiveDate| format!("{date}T00:00:00.000Z");
	let minor = |money: Option<openbudget_intake::Money>| money.map(|money| money.minor);
	let promo_ends_on = read.promo_ends.map(|date| day(date.naive())).or_else(|| {
		read.promo_months
			.and_then(|months| today.checked_add_months(chrono::Months::new(months.into())))
			.map(day)
	});
	let first_payment_on = read
		.term_months
		.zip(read.payments_left)
		.filter(|(term, left)| left <= term)
		.and_then(|(term, left)| {
			let next = read
				.payment_day
				.and_then(|payment| debt::next_on_day(today, payment.into()))
				.unwrap_or(today);
			next.checked_sub_months(chrono::Months::new((term - left).into()))
		})
		.map(day);
	Terms {
		lender: read.lender.clone(),
		rate_bps: read.rate_bps.map(i64::from),
		promo_rate_bps: read.promo_rate_bps.map(i64::from),
		promo_ends_on,
		deferred_interest: read.deferred_interest.unwrap_or(false),
		credit_limit_minor: minor(read.credit_limit),
		minimum_percent_bps: read.minimum_percent_bps.map(i64::from),
		minimum_plus_interest: read.minimum_plus_interest.unwrap_or(false),
		minimum_floor_minor: minor(read.minimum_floor),
		payment_day: read.payment_day.map(i64::from),
		statement_day: None,
		scheduled_payment_minor: minor(read.monthly_payment),
		principal_minor: minor(read.principal),
		deposit_minor: minor(read.deposit),
		term_months: read.term_months.map(i64::from),
		first_payment_on,
		final_payment_minor: minor(read.final_payment),
		distance_unit: read.distance_unit.map(DistanceUnit::from),
		annual_distance: read.annual_distance.map(i64::from),
		excess_distance_milli_minor: read
			.excess_tenths_minor
			.map(|tenths| i64::from(tenths) * 100),
		distance_at_start: None,
		distance_now: None,
		distance_now_on: None,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn read_terms_become_stored_terms_with_dates_worked_out() {
		let read: openbudget_intake::Terms = serde_json::from_value(serde_json::json!({
			"lender": "Black Horse", "rate_bps": 990, "promo_rate_bps": 0, "promo_months": 6,
			"monthly_payment": {"minor": 28900, "currency": "GBP"}, "term_months": 48,
			"payments_left": 25, "payment_day": 15, "distance_unit": "miles",
			"annual_distance": 8000, "excess_tenths_minor": 72
		}))
		.unwrap();
		let today = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
		let terms = from_intake(&read, today);
		assert_eq!(
			terms.promo_ends_on.as_deref(),
			Some("2027-06-04T00:00:00.000Z")
		);
		// The next payment is 15 December, the 24th of 48.
		assert_eq!(
			terms.first_payment_on.as_deref(),
			Some("2025-01-15T00:00:00.000Z")
		);
		assert_eq!(terms.excess_distance_milli_minor, Some(7200));
		assert_eq!(terms.scheduled_payment_minor, Some(28_900));
		assert_eq!(
			debt::schedule(&terms, today).map(|schedule| schedule.left),
			Some(25)
		);
	}

	#[test]
	fn a_patch_replaces_only_what_it_states() {
		let base = Terms {
			rate_bps: Some(2490),
			credit_limit_minor: Some(500_000),
			..Terms::default()
		};
		let patch = Terms {
			credit_limit_minor: Some(750_000),
			..Terms::default()
		};
		let merged = overlay(&base, &patch);
		assert_eq!(merged.rate_bps, Some(2490));
		assert_eq!(merged.credit_limit_minor, Some(750_000));
	}
}
