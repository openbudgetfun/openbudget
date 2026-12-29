//! Choosing a bank, and how to connect it.
//!
//! The server says which ways work for this person. A bank with no working
//! connection is still listed, with the file import that always works.

use openbudget_api::BankChoice;
use openbudget_api::BankWay;

use super::*;
use crate::components::account_register::entry::field;
use crate::theme::HOVER_BG_MIST_2;

fn automatic(bank: &BankChoice) -> bool {
	bank.ways
		.iter()
		.any(|way| matches!(way, BankWay::Monzo | BankWay::Plaid))
}

pub(in crate::components::account_register) fn sheet(ctx: &Context) -> Element {
	let key = (
		ctx.session.generation(),
		&ctx.route.entity_id,
		"choose-bank",
	);
	let query = remember_keyed(&key, String::new);
	let chosen = remember_keyed(&key, || None::<BankChoice>);
	let close = ctx.clone();
	let close_button = ctx.clone();
	let picked = chosen.get();
	let title = picked.as_ref().map_or_else(
		|| En.bank_choose_title().to_owned(),
		|bank| En.bank_choose_connect(&bank.name),
	);
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(calm::sheet_title(&title))
		.child(
			ledger_layout::icon_button(En.bank_choose_close(), Icon::Close)
				.on_press(move || close_button.close_sheet()),
		);
	let body = match picked {
		Some(bank) => ways(ctx, &bank, chosen),
		None => list(ctx, query, chosen),
	};
	ledger_layout::sheet(
		En.bank_choose_title(),
		"choose-bank-sheet",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body))
			.header(header)
			.back(move || {
				let open = chosen.with_untracked(Option::is_some);
				if open {
					chosen.set(None);
				}
				open
			}),
		move || close.close_sheet(),
	)
}

fn list(ctx: &Context, query: RwSignal<String>, chosen: RwSignal<Option<BankChoice>>) -> Element {
	let text = query.get();
	let (entity, search) = (ctx.route.entity_id.clone(), text.trim().to_owned());
	let (rows, retry) = read(
		("bank-choices", entity.clone(), search.clone()),
		&ctx.session,
		async move |client, token| client.banks(&token, &entity, &search).await,
	);
	let body = View().class("gap-3").child(
		field(En.bank_choose_search(), &text).on_change(move |text| query.set(text.to_owned())),
	);
	let choices = match rows {
		Read::Loading => return body.child(calm::status(En.bank_choose_loading())),
		Read::Failed => {
			return body.child(calm::error_retry(En.bank_choose_error(), move || {
				retry.update(|n| *n += 1)
			}));
		}
		Read::Ready(choices) => choices,
	};
	let mut other = vec![BankWay::File];
	if choices.plaid {
		other.insert(0, BankWay::Plaid);
	}
	let unlisted = BankChoice {
		id: String::new(),
		name: En.bank_choose_unlisted().into(),
		website: None,
		ways: other,
	};
	body.children(
		choices
			.banks
			.is_empty()
			.then(|| Text(En.bank_choose_none()).class("text-base")),
	)
	.child(View().role(leptoskit::native::Role::List).children(
		choices.banks.into_iter().chain([unlisted]).map(|bank| {
			let way = if automatic(&bank) {
				En.bank_choose_auto()
			} else {
				En.bank_choose_file()
			};
			Pressable(bank.name.clone())
				.aria_description(way)
				.class("relative min-h-14 w-full flex-row items-center gap-3 px-2 py-2")
				.class(HOVER_BG_MIST_2)
				.child(calm::row_rule(calm::Rule::Light))
				.child(
					View()
						.class("min-w-0 flex-1")
						.child(Text(bank.name.clone()).class("text-base font-semibold"))
						.child(Text(way).class("text-sm").class(TEXT_INK_2)),
				)
				.child(calm::chevron())
				.on_press(move || chosen.set(Some(bank.clone())))
		}),
	))
}

fn ways(ctx: &Context, bank: &BankChoice, chosen: RwSignal<Option<BankChoice>>) -> Element {
	View()
		.class("gap-3")
		.child(calm::back_action(En.bank_choose_back()).on_press(move || chosen.set(None)))
		.children(bank.ways.iter().enumerate().filter_map(|(index, way)| {
			let (icon, name, about, sheet) = match way {
				BankWay::Monzo => (
					Icon::Accounts,
					En.bank_choose_monzo(),
					En.bank_choose_monzo_about(),
					CONNECT_MONZO,
				),
				BankWay::Plaid => (
					Icon::Accounts,
					En.bank_choose_plaid(),
					En.bank_choose_plaid_about(),
					"banks",
				),
				BankWay::File => (
					Icon::Import,
					En.bank_choose_file_way(),
					En.bank_choose_file_about(),
					// A file goes into an account, so one is made first.
					if ctx.route.initial_account_id.is_some() {
						"import"
					} else {
						"new-account"
					},
				),
				BankWay::Other => return None,
			};
			let (nav, route) = (ctx.navigation.clone(), ctx.route.clone().with_sheet(sheet));
			let hue = if index == 0 {
				crate::theme::MINT
			} else {
				crate::theme::SKY
			};
			Some(calm::choice_card_in(
				hue,
				icon,
				name,
				about,
				None,
				true,
				move || nav.replace(route.clone()),
			))
		}))
}
