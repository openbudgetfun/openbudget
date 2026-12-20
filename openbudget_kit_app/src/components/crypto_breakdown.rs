//! The Crypto section of Reflect: the budget's watched wallets split by
//! network or by asset, as one bar and a row per slice, with a switch
//! between the two groupings.
//!
//! Every figure comes from `report.cryptoBreakdown` in the budget's
//! currency; the app only draws it. Both groupings are asked for at once,
//! each on its own, so the switch is instant. The section shows nothing
//! while it loads and when the budget watches no wallet, so it never holds
//! up the rest of Reflect. Holdings whose currency has no exchange rate are
//! left out of the figure and named, never guessed.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::Shape;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::skribble_core::InkScaling;
use openbudget_api::CryptoBreakdownGrouping;
use openbudget_api::CryptoBreakdownRow;
use openbudget_api::CryptoBreakdownView;
use openbudget_api::WalletNetwork;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::charts;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::chip;
use crate::remember_keyed;
use crate::services::budget_accounts::AccountsState;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::register::is_watched_wallet;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

/// The name of one network, as people know it.
pub(crate) fn network_label(network: WalletNetwork) -> &'static str {
	match network {
		WalletNetwork::SolanaMainnet => "Solana",
		WalletNetwork::SolanaDevnet => "Solana Devnet",
		WalletNetwork::BitcoinMainnet => "Bitcoin",
		WalletNetwork::EthereumMainnet => "Ethereum",
		WalletNetwork::BaseMainnet => "Base",
		WalletNetwork::ArbitrumOne => "Arbitrum One",
		WalletNetwork::OpMainnet => "OP Mainnet",
		WalletNetwork::PolygonPos => "Polygon PoS",
		WalletNetwork::BnbSmartChain => "BNB Smart Chain",
		WalletNetwork::AvalancheCChain => "Avalanche C-Chain",
		WalletNetwork::TronMainnet => "Tron",
		WalletNetwork::XrplMainnet => "XRP Ledger",
		WalletNetwork::Hyperliquid => "Hyperliquid",
		WalletNetwork::DogecoinMainnet => "Dogecoin",
		WalletNetwork::LitecoinMainnet => "Litecoin",
		WalletNetwork::CardanoMainnet => "Cardano",
		WalletNetwork::TonMainnet => "TON",
		WalletNetwork::SuiMainnet => "Sui",
		WalletNetwork::AptosMainnet => "Aptos",
		WalletNetwork::Unknown => "Another network",
	}
}

#[derive(Clone, Debug, Default)]
enum Load {
	#[default]
	Loading,
	Failed,
	Ready(Box<CryptoBreakdownView>),
}

#[derive(Clone, Copy)]
struct State {
	by_chain: RwSignal<Load>,
	by_asset: RwSignal<Load>,
	grouping: RwSignal<CryptoBreakdownGrouping>,
}

impl State {
	fn of(self, grouping: CryptoBreakdownGrouping) -> RwSignal<Load> {
		match grouping {
			CryptoBreakdownGrouping::ByChain => self.by_chain,
			CryptoBreakdownGrouping::ByAsset => self.by_asset,
		}
	}
}

/// Asks for both groupings, each on its own.
fn load(session: &Session, entity_id: &str, currency: &str, state: State) {
	for grouping in [
		CryptoBreakdownGrouping::ByChain,
		CryptoBreakdownGrouping::ByAsset,
	] {
		let signal = state.of(grouping);
		signal.set(Load::Loading);
		let (session, entity_id, currency) =
			(session.clone(), entity_id.to_owned(), currency.to_owned());
		tasks::spawn(async move {
			let result = session
				.request(|client, token| {
					let (entity_id, currency) = (entity_id.clone(), currency.clone());
					async move {
						client
							.report_crypto_breakdown(&token, &entity_id, grouping, Some(&currency))
							.await
					}
				})
				.await;
			let next = match result {
				Ok(view) => Load::Ready(Box::new(view)),
				Err(crate::services::session::SessionError::SignedOut)
				| Err(crate::services::session::SessionError::Changed) => return,
				Err(_) => Load::Failed,
			};
			if signal.try_get_untracked().is_some() {
				signal.set(next);
			}
		});
	}
}

/// A share as people read it: whole percent, and "<1%" for a sliver.
pub(crate) fn share(basis_points: i32) -> String {
	if basis_points < 100 {
		return En.crypto_breakdown_share_under_one().to_owned();
	}
	format!("{}%", (basis_points + 50) / 100)
}

/// What a by-asset row is called: its symbol or name, "Other", or a short
/// form of its id for a token nobody has named.
pub(crate) fn asset_title(row: &CryptoBreakdownRow) -> String {
	if row.is_other {
		return En.crypto_breakdown_other().to_owned();
	}
	if let Some(label) = row
		.symbol
		.as_deref()
		.or(row.name.as_deref())
		.map(str::trim)
		.filter(|label| !label.is_empty())
	{
		return label.to_owned();
	}
	let Some(id) = row.asset_id.as_deref() else {
		return row.key.clone();
	};
	let characters: Vec<char> = id.chars().collect();
	if characters.len() <= 12 {
		return id.to_owned();
	}
	let head: String = characters[..6].iter().collect();
	let tail: String = characters[characters.len() - 4..].iter().collect();
	format!("{head}…{tail}")
}

/// "Ethereum", "Ethereum, Base", or "Ethereum, Base +3".
pub(crate) fn networks_line(networks: &[WalletNetwork]) -> String {
	let names: Vec<&str> = networks
		.iter()
		.map(|network| network_label(*network))
		.collect();
	if names.len() <= 2 {
		return names.join(", ");
	}
	En.crypto_breakdown_networks_more(
		&names[..2].join(", "),
		i64::try_from(names.len() - 2).unwrap_or(i64::MAX),
	)
}

/// One slice of the bar and its row, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Slice {
	pub(crate) key: String,
	pub(crate) title: String,
	pub(crate) subtitle: String,
	pub(crate) value: String,
	pub(crate) share: String,
	pub(crate) basis_points: i32,
	pub(crate) other: bool,
}

pub(crate) fn slices(view: &CryptoBreakdownView) -> Vec<Slice> {
	let by_chain = view.grouping == CryptoBreakdownGrouping::ByChain;
	view.rows
		.iter()
		.map(|row| {
			let count = i64::try_from(row.holding_count).unwrap_or(i64::MAX);
			Slice {
				key: row.key.clone(),
				title: if by_chain {
					row.networks.first().map_or_else(
						|| row.key.clone(),
						|network| network_label(*network).to_owned(),
					)
				} else {
					asset_title(row)
				},
				subtitle: if by_chain {
					En.crypto_breakdown_chain_holdings(count)
				} else if row.is_other {
					En.crypto_breakdown_other_holdings(count)
				} else {
					networks_line(&row.networks)
				},
				value: budget_amount(row.value_minor, &view.currency_code),
				share: share(row.share_basis_points),
				basis_points: row.share_basis_points,
				other: row.is_other,
			}
		})
		.collect()
}

fn grouping_label(grouping: CryptoBreakdownGrouping) -> String {
	match grouping {
		CryptoBreakdownGrouping::ByChain => En.crypto_breakdown_by_chain().to_owned(),
		CryptoBreakdownGrouping::ByAsset => En.crypto_breakdown_by_asset().to_owned(),
	}
}

/// The bar's words for a reader that can't see it.
pub(crate) fn bar_words(grouping: CryptoBreakdownGrouping, slices: &[Slice]) -> String {
	En.crypto_breakdown_bar_label(
		&grouping_label(grouping),
		&slices
			.iter()
			.map(|slice| format!("{} {}", slice.title, slice.share))
			.collect::<Vec<_>>()
			.join(", "),
	)
}

/// The slices side by side, each as wide as its share, in the category
/// hues; "Other" is slate.
fn bar(grouping: CryptoBreakdownGrouping, slices: &[Slice]) -> Element {
	let (width, height) = (320.0, 18.0);
	let mut drawing = InkDrawing::new(width, height, InkScaling::Stretch);
	let total: i64 = slices
		.iter()
		.map(|slice| i64::from(slice.basis_points.max(0)))
		.sum::<i64>()
		.max(1);
	let inner = width - 2.0;
	let mut start = 0_i64;
	for (index, slice) in slices.iter().enumerate() {
		let points = i64::from(slice.basis_points.max(0));
		// Geometry only: the figures beside the bar are the server's.
		#[allow(clippy::cast_precision_loss)]
		let (left, right) = (
			1.0 + inner * start as f64 / total as f64,
			1.0 + inner * (start + points) as f64 / total as f64,
		);
		start += points;
		if right - left < 0.5 {
			continue;
		}
		let hue = if slice.other {
			SLATE
		} else {
			CATEGORY_HUES[index % CATEGORY_HUES.len()]
		};
		drawing.paths.extend(charts::scribble(
			(width, height),
			vec![Shape::rectangle(left, 2.0, right - left, height - 4.0)],
			hue.pen,
			Some((FillStyle::Solid, hue.fill)),
			1.0,
			41 + i64::try_from(index).unwrap_or(0),
		));
	}
	drawing.paths.extend(charts::scribble(
		(width, height),
		vec![Shape::rectangle(1.0, 1.0, width - 2.0, height - 2.0)],
		CONTROL,
		None,
		1.2,
		40,
	));
	View()
		.role(Role::Img)
		.aria_label(bar_words(grouping, slices))
		.test_id(format!(
			"crypto-breakdown-bar-{}",
			match grouping {
				CryptoBreakdownGrouping::ByChain => "by-chain",
				CryptoBreakdownGrouping::ByAsset => "by-asset",
			}
		))
		.class("relative h-5 w-full")
		.child(
			View()
				.aria_hidden(true)
				.class("absolute inset-0")
				.child(layer(&drawing)),
		)
}

fn slice_row(slice: &Slice, index: usize) -> Element {
	let hue = if slice.other {
		SLATE
	} else {
		CATEGORY_HUES[index % CATEGORY_HUES.len()]
	};
	let row = View()
		.role(Role::ListItem)
		.test_id(format!("crypto-breakdown-row-{}", slice.key))
		.class("relative min-h-14 flex-row items-center gap-3 py-2")
		.child(calm::row_rule(calm::Rule::Light))
		.child(
			View()
				.class("size-4 shrink-0 rounded-sm border")
				.class(leptoskit_skribble::ink::tone_class("bg", hue.fill))
				.class(leptoskit_skribble::ink::tone_class("border", INK)),
		)
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(Text(slice.title.clone()).class("truncate text-base font-semibold"))
				.child(
					Text(slice.subtitle.clone())
						.class("truncate text-sm")
						.class(TEXT_INK_2),
				),
		)
		.child(
			View()
				.class("shrink-0 items-end gap-0.5")
				.child(Text(slice.value.clone()).class(FIGURES).class("text-base"))
				.child(
					Text(slice.share.clone())
						.class(FIGURES)
						.class("text-sm")
						.class(TEXT_INK_2),
				),
		);
	calm::spoken(
		row,
		En.crypto_breakdown_row(
			&format!("{}, {}", slice.title, slice.subtitle),
			&slice.value,
			&slice.share,
		),
	)
}

fn card(view: &CryptoBreakdownView, state: State) -> Element {
	let grouping = view.grouping;
	let toggle = View()
		.role(Role::Group)
		.aria_label(En.crypto_breakdown_title().to_owned())
		.class("flex-row flex-wrap items-center gap-2")
		.children(
			[
				CryptoBreakdownGrouping::ByChain,
				CryptoBreakdownGrouping::ByAsset,
			]
			.map(|choice| {
				let label = grouping_label(choice);
				chip(&label, label.clone(), choice == grouping, None)
					.test_id(match choice {
						CryptoBreakdownGrouping::ByChain => "crypto-breakdown-by-chain",
						CryptoBreakdownGrouping::ByAsset => "crypto-breakdown-by-asset",
					})
					.on_press(move || state.grouping.set(choice))
			}),
		);
	let slices = slices(view);
	let count = i64::try_from(view.wallet_count).unwrap_or(i64::MAX);
	let body = if slices.is_empty() {
		Text(En.crypto_breakdown_empty().to_owned())
			.test_id("crypto-breakdown-empty")
			.class("text-sm")
			.class(TEXT_INK_2)
	} else {
		View().class("gap-2").child(bar(grouping, &slices)).child(
			View()
				.role(Role::List)
				.aria_label(grouping_label(grouping))
				.children(
					slices
						.iter()
						.enumerate()
						.map(|(index, slice)| slice_row(slice, index)),
				),
		)
	};
	let warning = |text: String, id: &str| {
		View()
			.test_id(id.to_owned())
			.class("flex-row items-start gap-1")
			.child(Icon::Alert.draw("mt-0.5 size-3.5 shrink-0", NEEDS_MONEY_PEN))
			.child(Text(text).class("min-w-0 shrink text-sm font-semibold"))
	};
	View()
		.test_id("crypto-breakdown")
		.class("w-full gap-3")
		.child(
			View()
				.class("flex-row flex-wrap items-center justify-between gap-x-3 gap-y-1")
				.child(calm::section_heading(
					&En.crypto_breakdown_title().to_owned(),
				))
				.child(toggle),
		)
		.child(
			View()
				.class("flex-row flex-wrap items-center gap-x-2")
				.child(
					Text(budget_amount(view.total_minor, &view.currency_code))
						.test_id("crypto-breakdown-total")
						.class(FIGURES)
						.class("text-2xl font-bold"),
				)
				.child(
					Text(En.crypto_breakdown_wallets(count))
						.class("text-sm")
						.class(TEXT_INK_2),
				),
		)
		.child(body)
		.child(
			Text(En.crypto_breakdown_footnote().to_owned())
				.class("text-sm")
				.class(TEXT_INK_3),
		)
		.children(
			(!view.is_complete || !view.missing_currency_codes.is_empty()).then(|| {
				warning(
					En.crypto_breakdown_missing_rates(&view.missing_currency_codes.join(", ")),
					"crypto-breakdown-missing-rates",
				)
			}),
		)
		.children(view.has_stale_rates.then(|| {
			warning(
				En.crypto_breakdown_stale_rates().to_owned(),
				"crypto-breakdown-stale-rates",
			)
		}))
}

/// The Crypto section for `entity_id` in `currency`, or nothing while it
/// loads and when the budget watches no wallet.
pub(crate) fn section(session: &Session, entity_id: &str, currency: &str) -> Option<Element> {
	// Only a budget that watches a wallet is asked, once its accounts are
	// known, so every other budget's Reflect costs nothing more.
	let watches = match BudgetAccounts::for_budget(session, entity_id).state() {
		AccountsState::Ready(accounts) => {
			accounts
				.iter()
				.any(|account| is_watched_wallet(account) && account.closed_at.is_none())
		}
		_ => false,
	};
	if !watches {
		return None;
	}
	let key = (
		session.generation(),
		entity_id,
		currency,
		"crypto-breakdown",
	);
	let state = State {
		by_chain: remember_keyed(&(key, "by-chain"), Load::default),
		by_asset: remember_keyed(&(key, "by-asset"), Load::default),
		grouping: remember_keyed(&(key, "grouping"), || CryptoBreakdownGrouping::ByChain),
	};
	remember_keyed(&(key, "load"), || {
		load(session, entity_id, currency, state);
		true
	});
	match state.of(state.grouping.get()).get() {
		Load::Loading => None,
		Load::Failed => {
			let (session, entity_id, currency) =
				(session.clone(), entity_id.to_owned(), currency.to_owned());
			Some(
				View()
					.test_id("crypto-breakdown-failed")
					.class("w-full gap-2")
					.child(calm::section_heading(
						&En.crypto_breakdown_title().to_owned(),
					))
					.child(
						View()
							.class("flex-row flex-wrap items-center gap-x-3")
							.child(
								Alert(En.crypto_breakdown_load_error().to_owned())
									.class("min-w-0 shrink text-base"),
							)
							.child(
								calm::action(En.crypto_breakdown_retry().to_owned())
									.on_press(move || load(&session, &entity_id, &currency, state)),
							),
					),
			)
		}
		Load::Ready(view) if view.wallet_count == 0 => None,
		Load::Ready(view) => Some(card(&view, state)),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn row(
		key: &str,
		value_minor: i64,
		share_basis_points: i32,
		networks: &[WalletNetwork],
		symbol: Option<&str>,
		is_other: bool,
		holding_count: usize,
	) -> CryptoBreakdownRow {
		CryptoBreakdownRow {
			key: key.into(),
			networks: networks.to_vec(),
			symbol: symbol.map(Into::into),
			name: None,
			asset_id: None,
			is_other,
			holding_count,
			value_minor,
			share_basis_points,
		}
	}

	/// What the server answers for a budget with two wallets, in GBP:
	/// £200.00 across Ethereum, Solana and Base, or the same money by asset.
	pub(crate) fn view(grouping: CryptoBreakdownGrouping) -> CryptoBreakdownView {
		let rows = match grouping {
			CryptoBreakdownGrouping::ByChain => {
				vec![
					row(
						"ethereumMainnet",
						10_000,
						5_000,
						&[WalletNetwork::EthereumMainnet],
						None,
						false,
						4,
					),
					row(
						"solanaMainnet",
						7_000,
						3_500,
						&[WalletNetwork::SolanaMainnet],
						None,
						false,
						2,
					),
					row(
						"baseMainnet",
						3_000,
						1_500,
						&[WalletNetwork::BaseMainnet],
						None,
						false,
						1,
					),
				]
			}
			CryptoBreakdownGrouping::ByAsset => {
				vec![
					row(
						"asset:USDC",
						8_000,
						4_000,
						&[
							WalletNetwork::EthereumMainnet,
							WalletNetwork::BaseMainnet,
							WalletNetwork::SolanaMainnet,
						],
						Some("USDC"),
						false,
						3,
					),
					row(
						"asset:ETH",
						6_000,
						3_000,
						&[WalletNetwork::EthereumMainnet, WalletNetwork::BaseMainnet],
						Some("ETH"),
						false,
						2,
					),
					row(
						"asset:SOL",
						4_000,
						2_000,
						&[WalletNetwork::SolanaMainnet],
						Some("SOL"),
						false,
						1,
					),
					row(
						"other",
						2_000,
						1_000,
						&[WalletNetwork::BaseMainnet],
						None,
						true,
						3,
					),
				]
			}
		};
		CryptoBreakdownView {
			currency_code: "GBP".into(),
			as_of: "2026-09-05T00:00:00.000Z".into(),
			grouping,
			total_minor: rows.iter().map(|row| row.value_minor).sum(),
			wallet_count: 2,
			is_complete: true,
			missing_currency_codes: Vec::new(),
			has_stale_rates: false,
			rows,
		}
	}

	// Ported from the earlier app's crypto breakdown section tests.

	#[test]
	fn shows_a_row_per_chain_with_its_value_share_and_holdings() {
		let slices = slices(&view(CryptoBreakdownGrouping::ByChain));
		assert_eq!(
			slices
				.iter()
				.map(|slice| {
					(
						slice.key.as_str(),
						slice.title.as_str(),
						slice.value.as_str(),
						slice.share.as_str(),
						slice.subtitle.as_str(),
					)
				})
				.collect::<Vec<_>>(),
			[
				(
					"ethereumMainnet",
					"Ethereum",
					"£100.00",
					"50%",
					"4 holdings"
				),
				("solanaMainnet", "Solana", "£70.00", "35%", "2 holdings"),
				("baseMainnet", "Base", "£30.00", "15%", "1 holding"),
			]
		);
	}

	#[test]
	fn the_bar_has_a_text_alternative_listing_the_shares() {
		let by_chain = view(CryptoBreakdownGrouping::ByChain);
		assert_eq!(
			bar_words(CryptoBreakdownGrouping::ByChain, &slices(&by_chain)),
			"By network: Ethereum 50%, Solana 35%, Base 15%"
		);
		let by_asset = view(CryptoBreakdownGrouping::ByAsset);
		assert_eq!(
			bar_words(CryptoBreakdownGrouping::ByAsset, &slices(&by_asset)),
			"By asset: USDC 40%, ETH 30%, SOL 20%, Other 10%"
		);
	}

	#[test]
	fn by_asset_merges_networks_and_folds_the_rest_into_other() {
		let slices = slices(&view(CryptoBreakdownGrouping::ByAsset));
		assert_eq!(slices[0].title, "USDC");
		assert_eq!(slices[0].subtitle, "Ethereum, Base +1");
		assert_eq!(slices[0].value, "£80.00");
		assert_eq!(slices[1].subtitle, "Ethereum, Base");
		assert_eq!(slices[3].title, "Other");
		assert_eq!(slices[3].subtitle, "3 smaller holdings");
	}

	#[test]
	fn a_slice_under_one_percent_reads_less_than_one() {
		assert_eq!(share(25), "<1%");
		assert_eq!(share(99), "<1%");
		assert_eq!(share(100), "1%");
		assert_eq!(share(9_975), "100%");
		assert_eq!(share(3_350), "34%");
	}

	#[test]
	fn an_unlisted_token_without_a_symbol_shows_a_short_id() {
		let mut token = row("baseMainnet:0xabc", 1_000, 10_000, &[], None, false, 1);
		token.asset_id = Some("0xabcdef0123456789abcdef0123456789abcdef01".into());
		assert_eq!(asset_title(&token), "0xabcd…ef01");
		token.asset_id = Some("short-id".into());
		assert_eq!(asset_title(&token), "short-id");
		token.asset_id = None;
		assert_eq!(asset_title(&token), "baseMainnet:0xabc");
		token.name = Some("Wrapped thing".into());
		assert_eq!(asset_title(&token), "Wrapped thing");
	}
}
