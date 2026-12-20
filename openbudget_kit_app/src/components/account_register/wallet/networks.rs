//! How each network of a wallet was last read: read, failed, never read,
//! or not set up on this server at all.
//!
//! The figures beside each network are the holdings that count on it, one
//! amount per currency. Different currencies are listed side by side and
//! never added together.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::PriceQuality;
use openbudget_api::Wallet;
use openbudget_api::WalletHolding;
use openbudget_api::WalletNetwork;
use openbudget_api::WalletNetworkState;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::ago;
use super::visible;
use crate::components::balances::named_amount;
use crate::components::calm;
use crate::components::intake::failure;
use crate::components::ledger_icons::Icon;
use crate::remember_keyed;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

/// Every network in the order the server's catalogue lists them, which is
/// the order rows are shown in.
pub(super) const ALL: [WalletNetwork; 19] = [
	WalletNetwork::SolanaMainnet,
	WalletNetwork::SolanaDevnet,
	WalletNetwork::BitcoinMainnet,
	WalletNetwork::EthereumMainnet,
	WalletNetwork::BaseMainnet,
	WalletNetwork::ArbitrumOne,
	WalletNetwork::OpMainnet,
	WalletNetwork::PolygonPos,
	WalletNetwork::BnbSmartChain,
	WalletNetwork::AvalancheCChain,
	WalletNetwork::TronMainnet,
	WalletNetwork::XrplMainnet,
	WalletNetwork::Hyperliquid,
	WalletNetwork::DogecoinMainnet,
	WalletNetwork::LitecoinMainnet,
	WalletNetwork::CardanoMainnet,
	WalletNetwork::TonMainnet,
	WalletNetwork::SuiMainnet,
	WalletNetwork::AptosMainnet,
];

/// Where `network` sits in [`ALL`]; unknown networks sort last.
pub(super) fn order(network: WalletNetwork) -> usize {
	ALL.iter()
		.position(|known| *known == network)
		.unwrap_or(ALL.len())
}

/// The networks that share one address with Ethereum, where one wallet can
/// read several.
pub(super) fn is_evm(network: WalletNetwork) -> bool {
	matches!(
		network,
		WalletNetwork::EthereumMainnet
			| WalletNetwork::BaseMainnet
			| WalletNetwork::ArbitrumOne
			| WalletNetwork::OpMainnet
			| WalletNetwork::PolygonPos
			| WalletNetwork::BnbSmartChain
			| WalletNetwork::AvalancheCChain
	)
}

/// The name of one network, as people know it.
pub(super) use crate::components::crypto_breakdown::network_label as label;

/// "Base", "Base and Arbitrum One", "Base, Arbitrum One and OP Mainnet".
pub(super) fn list(networks: &[WalletNetwork]) -> String {
	let names: Vec<&str> = networks.iter().map(|network| label(*network)).collect();
	match names.as_slice() {
		[] => String::new(),
		[one] => (*one).to_owned(),
		[head @ .., last] => format!("{} and {last}", head.join(", ")),
	}
}

/// The networks the wallet reads now: its scan list, or its home network.
pub(super) fn reading(wallet: &Wallet) -> Vec<WalletNetwork> {
	match &wallet.scan_networks {
		Some(scan) if !scan.is_empty() && is_evm(wallet.network) => scan.clone(),
		_ => vec![wallet.network],
	}
}

/// What counts toward the value on each network, per currency, in the
/// order currencies first appear. Hidden, suspected and unpriced holdings
/// are left out, as they are from the wallet's figure.
pub(super) fn subtotals(holdings: &[WalletHolding], network: WalletNetwork) -> Vec<(String, i64)> {
	let mut sums: Vec<(String, i64)> = Vec::new();
	for holding in holdings {
		if holding.network != network
			|| !visible(holding)
			|| holding.price_quality == PriceQuality::Unpriced
		{
			continue;
		}
		let (Some(minor), Some(code)) = (holding.value_minor, holding.price_currency_code.as_ref())
		else {
			continue;
		};
		match sums.iter_mut().find(|(seen, _)| seen == code) {
			Some((_, sum)) => *sum = sum.saturating_add(minor),
			None => sums.push((code.clone(), minor)),
		}
	}
	sums
}

/// Amounts in several currencies, side by side: "USD $10.00 + EUR €4.00".
pub(super) fn amounts(sums: &[(String, i64)]) -> Option<String> {
	(!sums.is_empty()).then(|| {
		sums.iter()
			.map(|(code, minor)| named_amount(*minor, code))
			.collect::<Vec<_>>()
			.join(" + ")
	})
}

/// How a network's last read went.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Status {
	/// Read successfully at this time.
	Read(String),
	/// The wallet reads it, but it hasn't been read yet.
	NeverRead,
	/// The last read failed. `since` is the last good read, when there was
	/// one and amounts from it are still shown.
	Failed { since: Option<String> },
	/// This server has no reader, or no key for it, so it is never read.
	NotSetUp,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
	pub(super) network: WalletNetwork,
	pub(super) status: Status,
	pub(super) sums: Vec<(String, i64)>,
}

/// One row per network the wallet reads or has a read state for, in
/// catalogue order. `supported` is `None` when the server's list couldn't
/// be had: then no network is said to be missing.
pub(super) fn rows(
	wallet: &Wallet,
	holdings: &[WalletHolding],
	states: &[WalletNetworkState],
	supported: Option<&[WalletNetwork]>,
) -> Vec<Row> {
	let mut networks = reading(wallet);
	for state in states {
		if !networks.contains(&state.network) && state.network != WalletNetwork::Unknown {
			networks.push(state.network);
		}
	}
	networks.sort_by_key(|network| order(*network));
	networks
		.into_iter()
		.map(|network| {
			let state = states.iter().find(|state| state.network == network);
			let sums = subtotals(holdings, network);
			let held = holdings.iter().any(|holding| holding.network == network);
			let status = if supported.is_some_and(|supported| !supported.contains(&network)) {
				Status::NotSetUp
			} else {
				match state {
					Some(state) if state.last_error.is_some() => {
						Status::Failed {
							since: state.last_read_at.clone().filter(|_| held),
						}
					}
					Some(WalletNetworkState {
						last_read_at: Some(at),
						..
					}) => Status::Read(at.clone()),
					_ => Status::NeverRead,
				}
			};
			Row {
				network,
				status,
				sums,
			}
		})
		.collect()
}

/// Whether the rows say anything the page doesn't already: more than one
/// network, or a network that failed or can't be read here.
pub(super) fn worth_showing(rows: &[Row]) -> bool {
	rows.len() > 1
		|| rows
			.iter()
			.any(|row| matches!(row.status, Status::Failed { .. } | Status::NotSetUp))
}

/// A row's status in words.
pub(super) fn status_words(status: &Status, now: i64) -> String {
	match status {
		Status::Read(at) => {
			match ago(at, now) {
				Some(age) => En.wallet_network_read_ago(&age),
				None => En.wallet_network_never_read().to_owned(),
			}
		}
		Status::NeverRead => En.wallet_network_never_read().to_owned(),
		Status::Failed { since: Some(at) } => {
			match ago(at, now) {
				Some(age) => En.wallet_network_failed_with_amounts(age.trim_start_matches("on ")),
				None => En.wallet_network_failed_without_amounts().to_owned(),
			}
		}
		Status::Failed { since: None } => En.wallet_network_failed_without_amounts().to_owned(),
		Status::NotSetUp => En.wallet_network_not_set_up().to_owned(),
	}
}

/// The Networks section, or nothing when there is one network and it reads
/// fine. `failed` says the read states couldn't be loaded.
pub(super) fn section(rows: &[Row], failed: bool, now: i64) -> Option<Element> {
	if failed {
		return Some(
			View()
				.class("gap-1")
				.child(calm::section_heading(
					&En.wallet_networks_title().to_owned(),
				))
				.child(
					Text(En.wallet_network_states_failed().to_owned())
						.test_id("wallet-network-states-failed")
						.class("text-sm")
						.class(TEXT_INK_2),
				),
		);
	}
	if !worth_showing(rows) {
		return None;
	}
	let list = View()
		.role(Role::List)
		.aria_label(En.wallet_networks_title().to_owned())
		.test_id("wallet-networks")
		.children(rows.iter().map(|row| row_view(row, now)));
	Some(
		View()
			.class("gap-1")
			.child(calm::section_heading(
				&En.wallet_networks_title().to_owned(),
			))
			.child(list),
	)
}

fn row_view(row: &Row, now: i64) -> Element {
	let name = label(row.network);
	let status = status_words(&row.status, now);
	let figure = amounts(&row.sums);
	let warn = matches!(row.status, Status::Failed { .. } | Status::NotSetUp);
	let mut phrase = En.wallet_network_row(name, &status);
	if let Some(figure) = &figure {
		phrase = format!("{phrase} {figure}");
	}
	let view = View()
		.role(Role::ListItem)
		.test_id(format!("wallet-network-{}", order(row.network)))
		.class("relative min-h-14 flex-row items-center justify-between gap-3 py-2")
		.child(calm::row_rule(calm::Rule::Light))
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(Text(name.to_owned()).class("text-base font-semibold"))
				.child(
					View()
						.class("flex-row items-center gap-1")
						.children(warn.then(|| Icon::Alert.draw("size-3.5", NEEDS_MONEY_PEN)))
						.child(
							Text(status)
								.class("min-w-0 shrink text-sm")
								.class(TEXT_INK_2),
						),
				),
		)
		.children(figure.map(|figure| Text(figure).class(FIGURES).class("shrink-0 text-base")));
	calm::spoken(view, phrase)
}

/// The read states of a wallet's networks, as far as they have loaded.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum States {
	#[default]
	Loading,
	Failed,
	Ready(Vec<WalletNetworkState>),
}

/// Reads when each network was last read, and which networks this server
/// can read, once per `revision`. Either failing costs only its own lines:
/// the wallet's figure and holdings stay.
pub(super) fn load(
	session: &Session,
	wallet_id: &str,
	revision: u64,
) -> (RwSignal<States>, RwSignal<Option<Vec<WalletNetwork>>>) {
	let key = (session.generation(), wallet_id, revision);
	let states = remember_keyed(&(key, "wallet-network-states"), States::default);
	let supported = remember_keyed(&(key, "wallet-supported"), || None::<Vec<WalletNetwork>>);
	remember_keyed(&(key, "wallet-network-load"), || {
		let (reader, wallet_id) = (session.clone(), wallet_id.to_owned());
		tasks::spawn(async move {
			let result = reader
				.request(|client, token| {
					let wallet_id = wallet_id.clone();
					async move { client.list_wallet_network_states(&token, &wallet_id).await }
				})
				.await;
			let next = match result {
				Ok(rows) => States::Ready(rows),
				Err(error) => {
					if failure(&error).is_none() {
						return;
					}
					States::Failed
				}
			};
			if states.try_get_untracked().is_some() {
				states.set(next);
			}
		});
		let session = session.clone();
		tasks::spawn(async move {
			if let Ok(list) = session
				.request(
					|client, token| async move { client.wallet_supported_networks(&token).await },
				)
				.await
				&& supported.try_get_untracked().is_some()
			{
				supported.set(Some(list));
			}
		});
		true
	});
	(states, supported)
}

#[cfg(test)]
mod tests {
	use openbudget_api::HoldingPosition;
	use openbudget_api::SpamVerdict;
	use openbudget_api::SyncStatus;

	use super::*;

	const NOW: &str = "2026-12-03T12:00:00Z";

	fn now() -> i64 {
		chrono::DateTime::parse_from_rfc3339(NOW)
			.unwrap()
			.timestamp_millis()
	}

	pub(super) fn wallet(network: WalletNetwork, scan: Option<Vec<WalletNetwork>>) -> Wallet {
		Wallet {
			id: Some("w".into()),
			entity_id: "home".into(),
			account_id: "a".into(),
			network,
			address: "0xde0B295669a9FD93d5F28D9Ec85E40f4cb697BAe".into(),
			label: None,
			sync_status: SyncStatus::Synced,
			last_synced_at: Some(NOW.into()),
			scan_networks: scan,
			last_sync_error: None,
		}
	}

	pub(super) fn holding(network: WalletNetwork, value: Option<i64>, code: &str) -> WalletHolding {
		WalletHolding {
			id: Some(format!("h-{network:?}-{value:?}")),
			wallet_id: "w".into(),
			network,
			asset_id: "native".into(),
			position: HoldingPosition::Available,
			symbol: Some("ETH".into()),
			name: Some("Ether".into()),
			decimals: 18,
			quantity_raw: "1000000000000000000".into(),
			is_nft: false,
			spam_verdict: SpamVerdict::Clean,
			price_currency_code: value.map(|_| code.into()),
			value_minor: value,
			price_quality: if value.is_some() {
				PriceQuality::Live
			} else {
				PriceQuality::Unpriced
			},
			price_as_of: Some(NOW.into()),
			unit_price: None,
			price_source: None,
			cost_basis_minor: None,
			realized_pnl_minor: None,
			metadata_json: None,
		}
	}

	fn state(
		network: WalletNetwork,
		read: Option<&str>,
		error: Option<&str>,
	) -> WalletNetworkState {
		WalletNetworkState {
			id: format!("s-{network:?}"),
			wallet_id: "w".into(),
			network,
			last_read_at: read.map(Into::into),
			last_error: error.map(Into::into),
		}
	}

	// Ported from the earlier app's `buildWalletHoldingsView` tests.

	#[test]
	fn makes_one_row_per_network_with_the_counted_subtotal() {
		let wallet = wallet(
			WalletNetwork::EthereumMainnet,
			Some(vec![
				WalletNetwork::EthereumMainnet,
				WalletNetwork::BaseMainnet,
			]),
		);
		let holdings = [
			holding(WalletNetwork::EthereumMainnet, Some(10_000), "USD"),
			holding(WalletNetwork::EthereumMainnet, Some(2_500), "USD"),
			holding(WalletNetwork::BaseMainnet, Some(700), "USD"),
		];
		let rows = rows(&wallet, &holdings, &[], None);
		assert_eq!(
			rows.iter().map(|row| row.network).collect::<Vec<_>>(),
			[WalletNetwork::EthereumMainnet, WalletNetwork::BaseMainnet]
		);
		assert_eq!(rows[0].sums, [("USD".to_owned(), 12_500)]);
		assert_eq!(rows[1].sums, [("USD".to_owned(), 700)]);
	}

	#[test]
	fn suspected_hidden_and_unpriced_holdings_are_not_counted() {
		let mut spam = holding(WalletNetwork::BitcoinMainnet, Some(9_999), "USD");
		spam.spam_verdict = SpamVerdict::Suspected;
		let mut hidden = holding(WalletNetwork::BitcoinMainnet, Some(5), "USD");
		hidden.spam_verdict = SpamVerdict::HiddenByUser;
		let mut allowed = holding(WalletNetwork::BitcoinMainnet, Some(40), "USD");
		allowed.spam_verdict = SpamVerdict::AllowedByUser;
		let holdings = [
			spam,
			hidden,
			allowed,
			holding(WalletNetwork::BitcoinMainnet, None, "USD"),
		];
		// An allowed holding counts again.
		assert_eq!(
			subtotals(&holdings, WalletNetwork::BitcoinMainnet),
			[("USD".to_owned(), 40)]
		);
	}

	#[test]
	fn currencies_are_listed_apart_and_never_added() {
		let holdings = [
			holding(WalletNetwork::BaseMainnet, Some(1_000), "USD"),
			holding(WalletNetwork::BaseMainnet, Some(400), "EUR"),
			holding(WalletNetwork::BaseMainnet, Some(1), "USD"),
		];
		let sums = subtotals(&holdings, WalletNetwork::BaseMainnet);
		assert_eq!(sums, [("USD".to_owned(), 1_001), ("EUR".to_owned(), 400)]);
		assert_eq!(amounts(&sums).as_deref(), Some("USD $10.01 + EUR €4.00"));
	}

	#[test]
	fn a_failed_network_with_nothing_to_count_still_gets_a_row() {
		let wallet = wallet(WalletNetwork::EthereumMainnet, None);
		let states = [
			state(WalletNetwork::EthereumMainnet, Some(NOW), None),
			state(
				WalletNetwork::PolygonPos,
				None,
				Some("The Polygon service could not be reached."),
			),
		];
		let rows = rows(&wallet, &[], &states, None);
		assert_eq!(rows.len(), 2);
		assert_eq!(rows[1].network, WalletNetwork::PolygonPos);
		assert_eq!(rows[1].status, Status::Failed { since: None });
		assert!(worth_showing(&rows));
		assert_eq!(
			status_words(&rows[1].status, now()),
			"Couldn't be read yet, so there are no amounts to show."
		);
	}

	#[test]
	fn a_wallet_on_one_network_that_reads_fine_shows_no_section() {
		let wallet = wallet(WalletNetwork::BitcoinMainnet, None);
		let states = [state(WalletNetwork::BitcoinMainnet, Some(NOW), None)];
		let rows = rows(
			&wallet,
			&[],
			&states,
			Some(&[WalletNetwork::BitcoinMainnet]),
		);
		assert!(!worth_showing(&rows));
		assert!(section(&rows, false, now()).is_none());
	}

	#[test]
	fn carries_each_networks_read_state_onto_its_row() {
		let wallet = wallet(
			WalletNetwork::EthereumMainnet,
			Some(vec![
				WalletNetwork::EthereumMainnet,
				WalletNetwork::BaseMainnet,
				WalletNetwork::ArbitrumOne,
			]),
		);
		let holdings = [holding(WalletNetwork::BaseMainnet, Some(700), "USD")];
		let states = [
			state(
				WalletNetwork::EthereumMainnet,
				Some("2026-12-03T10:00:00Z"),
				None,
			),
			state(
				WalletNetwork::BaseMainnet,
				Some("2026-12-02T12:00:00Z"),
				Some("timeout"),
			),
		];
		let rows = rows(&wallet, &holdings, &states, None);
		assert_eq!(
			rows.iter()
				.map(|row| status_words(&row.status, now()))
				.collect::<Vec<_>>(),
			[
				"Read 2 hours ago.",
				"Couldn't be read. Showing amounts from 1 day ago.",
				"Not read yet.",
			]
		);
	}

	#[test]
	fn a_network_this_server_cannot_read_says_so_plainly() {
		let wallet = wallet(
			WalletNetwork::EthereumMainnet,
			Some(vec![
				WalletNetwork::EthereumMainnet,
				WalletNetwork::BaseMainnet,
			]),
		);
		let rows = rows(&wallet, &[], &[], Some(&[WalletNetwork::EthereumMainnet]));
		assert_eq!(rows[1].status, Status::NotSetUp);
		assert_eq!(
			status_words(&rows[1].status, now()),
			"Not set up on this server, so it isn't read."
		);
		// Without the server's list nothing is said to be missing.
		assert_eq!(rows_without_list(&wallet)[1].status, Status::NeverRead);
	}

	fn rows_without_list(wallet: &Wallet) -> Vec<Row> {
		rows(wallet, &[], &[], None)
	}

	#[test]
	fn network_lists_read_as_a_sentence() {
		assert_eq!(list(&[WalletNetwork::BaseMainnet]), "Base");
		assert_eq!(
			list(&[WalletNetwork::BaseMainnet, WalletNetwork::ArbitrumOne]),
			"Base and Arbitrum One"
		);
		assert_eq!(
			list(&[
				WalletNetwork::BaseMainnet,
				WalletNetwork::ArbitrumOne,
				WalletNetwork::OpMainnet
			]),
			"Base, Arbitrum One and OP Mainnet"
		);
	}
}
