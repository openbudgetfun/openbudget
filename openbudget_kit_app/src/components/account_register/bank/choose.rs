//! Choosing a bank, and how to connect it.
//!
//! The server says which ways work for this person. A bank with no working
//! connection is still listed, with the file import that always works.

use leptoskit::reactive::UpdateUntracked as _;
use openbudget_api::BankChoice;
use openbudget_api::BankChoices;
use openbudget_api::BankWay;

use super::*;
use crate::components::account_register::entry::field;
use crate::theme::HOVER_BG_MIST_2;

/// How long typing pauses before the server is asked.
const TYPED_MS: u64 = 250;

/// What is searched for.
#[derive(Clone, Copy)]
struct Search {
	typed: RwSignal<String>,
	/// What the server was last asked for, once typing paused.
	asked: RwSignal<String>,
	/// The last answer, which stays up until the next one arrives.
	found: RwSignal<Option<BankChoices>>,
}

impl Search {
	fn input(self, text: &str) {
		let text = text.to_owned();
		self.typed.set(text.clone());
		tasks::spawn(async move {
			pause(TYPED_MS).await;
			let latest = self.typed.try_with_untracked(|typed| *typed == text) == Some(true);
			if latest && self.asked.try_with_untracked(|asked| *asked != text) == Some(true) {
				let _ = self.asked.try_set(text);
			}
		});
	}
}

/// What a bank's row says about how it can be connected. Someone whose bank
/// no token reaches still finds the way once they open it.
fn summary(bank: &BankChoice, token: Option<&token::Way>) -> &'static str {
	if automatic(bank) {
		En.bank_choose_auto()
	} else if token.is_some_and(|way| way.here) {
		En.bank_choose_token_or_file()
	} else {
		En.bank_choose_file()
	}
}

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
	let search = Search {
		typed: remember_keyed(&key, String::new),
		asked: remember_keyed(&key, String::new),
		found: remember_keyed(&key, || None),
	};
	let chosen = remember_keyed(&key, || None::<BankChoice>);
	let close = ctx.clone();
	let close_button = ctx.clone();
	let picked = chosen.get();
	let title = picked.as_ref().map_or_else(
		|| En.bank_choose_title().to_owned(),
		|bank| {
			// The bank that is not listed has no name to connect.
			if bank.id.is_empty() {
				bank.name.clone()
			} else {
				En.bank_choose_connect(&bank.name)
			}
		},
	);
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(calm::sheet_title(&title))
		.child(
			ledger_layout::icon_button(En.bank_choose_close(), Icon::Close)
				.on_press(move || close_button.close_sheet()),
		);
	let token = token::way(ctx);
	let body = match picked {
		Some(bank) => ways(ctx, &bank, chosen, token),
		None => list(ctx, search, chosen, token),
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

fn list(
	ctx: &Context,
	search: Search,
	chosen: RwSignal<Option<BankChoice>>,
	token: Option<token::Way>,
) -> Element {
	let (entity, query) = (
		ctx.route.entity_id.clone(),
		search.asked.get().trim().to_owned(),
	);
	let (rows, retry) = read(
		("bank-choices", entity.clone(), query.clone()),
		&ctx.session,
		async move |client, token| client.banks(&token, &entity, &query).await,
	);
	// In a box of its own: the focus ring goes around what holds a field.
	let body = View().class("gap-3").child(
		View().child(
			field(En.bank_choose_search(), &search.typed.get())
				.on_change(move |text| search.input(text)),
		),
	);
	let rows = match rows {
		Read::Loading => search
			.found
			.with_untracked(Clone::clone)
			.map_or(Read::Loading, Read::Ready),
		rows => rows,
	};
	let choices = match rows {
		Read::Loading => return body.child(calm::status(En.bank_choose_loading())),
		Read::Failed => {
			return body.child(calm::error_retry(En.bank_choose_error(), move || {
				retry.update(|n| *n += 1)
			}));
		}
		Read::Ready(choices) => choices,
	};
	search
		.found
		.update_untracked(|found| *found = Some(choices.clone()));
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
			let way = summary(&bank, token.as_ref());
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

fn ways(
	ctx: &Context,
	bank: &BankChoice,
	chosen: RwSignal<Option<BankChoice>>,
	token: Option<token::Way>,
) -> Element {
	let token = token.map(|way| {
		(
			Icon::Accounts,
			En.bank_choose_token(),
			En.bank_choose_token_about(&way.companies),
			CONNECT_TOKEN,
		)
	});
	let card = |way: &BankWay| {
		Some(match way {
			BankWay::Monzo => (
				Icon::Accounts,
				En.bank_choose_monzo(),
				En.bank_choose_monzo_about().to_owned(),
				CONNECT_MONZO,
			),
			BankWay::Plaid => (
				Icon::Accounts,
				En.bank_choose_plaid(),
				En.bank_choose_plaid_about().to_owned(),
				"banks",
			),
			BankWay::File => (
				Icon::Import,
				En.bank_choose_file_way(),
				En.bank_choose_file_about().to_owned(),
				// A file goes into an account, so one is made first.
				if ctx.route.initial_account_id.is_some() {
					"import"
				} else {
					"new-account"
				},
			),
			BankWay::Other => return None,
		})
	};
	// The bank's own ways come first, then a token, then a file.
	let (files, own) = bank
		.ways
		.iter()
		.partition::<Vec<_>, _>(|way| **way == BankWay::File);
	let cards = own
		.into_iter()
		.filter_map(card)
		.chain(token)
		.chain(files.into_iter().filter_map(card));
	View()
		.class("gap-3")
		.child(calm::back_action(En.bank_choose_back()).on_press(move || chosen.set(None)))
		.children(cards.enumerate().map(|(index, (icon, name, about, sheet))| {
			let (nav, route) = (ctx.navigation.clone(), ctx.route.clone().with_sheet(sheet));
			let hue = if index == 0 {
				crate::theme::MINT
			} else {
				crate::theme::SKY
			};
			calm::choice_card_in(hue, icon, name, &about, None, true, move || {
				nav.replace(route.clone())
			})
		}))
}
