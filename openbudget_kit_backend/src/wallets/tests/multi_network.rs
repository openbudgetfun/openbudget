//! Port of `wallet_multi_network_sync_test.dart`: one EVM address is valid
//! on every EVM network, so one wallet reads several networks and a failed
//! network keeps its facts. The EVM reader here is a scripted fake; real
//! EVM readers are outside this port.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use openbudget_db::AccountValuation;
use openbudget_db::Id;
use openbudget_db::Wallet;
use openbudget_db::WalletHolding;
use openbudget_db::WalletNetworkState;

use super::support::*;
use crate::wallets::network::ChainFamily;
use crate::wallets::network::Network;
use crate::wallets::provider::ProviderHolding;
use crate::wallets::provider::ReadRequest;
use crate::wallets::provider::Registration;
use crate::wallets::provider::Registry;
use crate::wallets::provider::Snapshot;
use crate::wallets::provider::WalletProvider;
use crate::wallets::provider::quality;

const EVM_ADDRESS: &str = "0x1111111111111111111111111111111111111111";
const ETH_QUANTITY: &str = "1000000000000000000";
const TWO_NETWORKS: [Network; 2] = [Network::EthereumMainnet, Network::BaseMainnet];
const BASE_FAILURE: &str = "Base could not be reached.";
const ETH_FAILURE: &str = "Ethereum could not be reached.";

/// A reader scripted on the request and its 1-based call number.
fn recording(
	handler: impl Fn(&ReadRequest, usize) -> Snapshot + Send + Sync + 'static,
) -> Arc<Scripted> {
	let calls = Arc::new(AtomicUsize::new(0));
	let handler = Arc::new(handler);
	Scripted::new(move |request| {
		let call = calls.fetch_add(1, Ordering::SeqCst) + 1;
		let snapshot = handler(&request, call);
		async move { Ok(snapshot) }
	})
}

fn evm_snapshot(
	read: &[Network],
	failed: &[(Network, &str)],
	holdings: Vec<ProviderHolding>,
) -> Snapshot {
	Snapshot {
		read_networks: read.to_vec(),
		failed_networks: failed
			.iter()
			.map(|(network, reason)| (*network, (*reason).to_owned()))
			.collect::<BTreeMap<_, _>>(),
		holdings,
		..Snapshot::default()
	}
}

fn evm_holding(network: Network, quantity: &str, unit_price: Option<&str>) -> ProviderHolding {
	holding_on(network, "native", 18, quantity, unit_price)
}

async fn connect_evm(book: &Book, scan: Option<Vec<Network>>) -> Wallet {
	book.wallets
		.connect(
			book.caller(),
			book.entity.id,
			Network::EthereumMainnet,
			EVM_ADDRESS,
			Some("Vault"),
			None,
			scan,
		)
		.await
		.unwrap()
}

async fn holdings(book: &Book, wallet: &Wallet) -> Vec<WalletHolding> {
	WalletHolding::query()
		.filter(|h| h.wallet_id.eq(wallet.id))
		.all(&book.db)
		.await
		.unwrap()
}

async fn network_state(
	book: &Book,
	wallet: Id<Wallet>,
	network: Network,
) -> Option<WalletNetworkState> {
	WalletNetworkState::query()
		.filter(|s| s.wallet_id.eq(wallet) & s.network.eq(network.name().to_owned()))
		.first(&book.db)
		.await
		.unwrap()
}

async fn valuation(book: &Book, wallet: &Wallet) -> AccountValuation {
	book.today_valuation(wallet.account_id).await.unwrap()
}

fn names(networks: &[Network]) -> Vec<&'static str> {
	networks.iter().map(|n| n.name()).collect()
}

fn both_read() -> Snapshot {
	evm_snapshot(
		&TWO_NETWORKS,
		&[],
		vec![
			evm_holding(Network::EthereumMainnet, ETH_QUANTITY, Some("2000")),
			evm_holding(Network::BaseMainnet, "2000000000000000000", Some("100")),
		],
	)
}

// Given a two-network EVM wallet sync

#[tokio::test]
async fn when_one_network_fails_then_its_holdings_keep_their_quantities_and_the_other_network_commits()
 {
	let mut book = Book::new().await;
	let provider = recording(|_, call| {
		if call <= 2 {
			return both_read();
		}
		evm_snapshot(
			&[Network::EthereumMainnet],
			&[(Network::BaseMainnet, BASE_FAILURE)],
			vec![evm_holding(
				Network::EthereumMainnet,
				"1500000000000000000",
				Some("2000"),
			)],
		)
	});
	book.register(ChainFamily::Evm, provider);
	let wallet = connect_evm(&book, Some(TWO_NETWORKS.to_vec())).await;
	let first = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(first.read_networks, names(&TWO_NETWORKS));
	assert!(first.failed_networks.is_empty());
	let second = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(second.read_networks, ["ethereumMainnet"]);
	assert_eq!(second.failed_networks, ["baseMainnet"]);
	let rows = holdings(&book, &wallet).await;
	let ethereum = rows
		.iter()
		.find(|r| r.network == "ethereumMainnet")
		.unwrap();
	let base = rows.iter().find(|r| r.network == "baseMainnet").unwrap();
	// The read network's quantity was replaced; the failed network's
	// quantity stands and was priced again from its cached price.
	assert_eq!(ethereum.quantity_raw, "1500000000000000000");
	assert_eq!(ethereum.value_minor, Some(300_000));
	assert_eq!(base.quantity_raw, "2000000000000000000");
	assert_eq!(base.value_minor, Some(20000));
	assert_eq!(base.price_quality, quality::CACHED);
	let wallet_row = book.wallet(wallet.id).await.unwrap();
	assert_eq!(wallet_row.sync_status, "synced");
	assert_eq!(wallet_row.last_sync_error, None);
	let ethereum_state = network_state(&book, wallet.id, Network::EthereumMainnet)
		.await
		.unwrap();
	assert!(ethereum_state.last_read_at.is_some());
	assert_eq!(ethereum_state.last_error, None);
	let base_state = network_state(&book, wallet.id, Network::BaseMainnet)
		.await
		.unwrap();
	// The failed network keeps its last successful read time.
	assert!(base_state.last_read_at.is_some());
	assert_eq!(base_state.last_error.as_deref(), Some(BASE_FAILURE));
	assert_eq!(valuation(&book, &wallet).await.value_minor, 320_000);
	assert_eq!(second.total_value_minor, Some(320_000));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_every_network_fails_then_every_fact_stands() {
	let mut book = Book::new().await;
	let provider = recording(|_, call| {
		if call <= 2 {
			return both_read();
		}
		evm_snapshot(
			&[],
			&[
				(Network::EthereumMainnet, ETH_FAILURE),
				(Network::BaseMainnet, BASE_FAILURE),
			],
			vec![],
		)
	});
	book.register(ChainFamily::Evm, provider);
	let wallet = connect_evm(&book, Some(TWO_NETWORKS.to_vec())).await;
	book.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	let valuation_before = valuation(&book, &wallet).await;
	let facts = |rows: Vec<WalletHolding>| {
		let mut facts: Vec<_> = rows
			.into_iter()
			.map(|r| {
				(
					r.network,
					r.asset_id,
					r.quantity_raw,
					r.value_minor,
					r.updated_at,
				)
			})
			.collect();
		facts.sort();
		facts
	};
	let holdings_before = facts(holdings(&book, &wallet).await);
	let eth_before = network_state(&book, wallet.id, Network::EthereumMainnet)
		.await
		.unwrap();
	let base_before = network_state(&book, wallet.id, Network::BaseMainnet)
		.await
		.unwrap();
	book.clear_events();
	let error = assert_code(
		book.wallets.sync(book.caller(), wallet.id, false).await,
		"WalletProviderException",
	);
	assert_eq!(error.message, format!("{ETH_FAILURE} {BASE_FAILURE}"));
	// Every fact stands, down to the row's updatedAt: nothing was rewritten.
	assert_eq!(facts(holdings(&book, &wallet).await), holdings_before);
	let valuation_after = valuation(&book, &wallet).await;
	assert_eq!(valuation_after.value_minor, valuation_before.value_minor);
	assert_eq!(
		valuation_after.valuation_date,
		valuation_before.valuation_date
	);
	assert!(book.events().is_empty(), "nothing committed, no event");
	let wallet_row = book.wallet(wallet.id).await.unwrap();
	assert_eq!(wallet_row.sync_status, "failed");
	assert_eq!(
		wallet_row.last_sync_error.as_deref(),
		Some(format!("{ETH_FAILURE} {BASE_FAILURE}").as_str())
	);
	let eth = network_state(&book, wallet.id, Network::EthereumMainnet)
		.await
		.unwrap();
	assert_eq!(eth.last_error.as_deref(), Some(ETH_FAILURE));
	assert_eq!(eth.last_read_at, eth_before.last_read_at);
	let base = network_state(&book, wallet.id, Network::BaseMainnet)
		.await
		.unwrap();
	assert_eq!(base.last_error.as_deref(), Some(BASE_FAILURE));
	assert_eq!(base.last_read_at, base_before.last_read_at);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_network_leaves_scan_networks_then_its_holdings_and_read_state_are_removed_and_the_valuation_drops()
 {
	let mut book = Book::new().await;
	let provider = recording(|request, call| {
		if call == 1 {
			return both_read();
		}
		evm_snapshot(
			&request.networks,
			&[],
			vec![evm_holding(
				Network::EthereumMainnet,
				ETH_QUANTITY,
				Some("2000"),
			)],
		)
	});
	book.register(ChainFamily::Evm, provider.clone());
	let wallet = connect_evm(&book, Some(TWO_NETWORKS.to_vec())).await;
	let mut networks: Vec<String> = holdings(&book, &wallet)
		.await
		.into_iter()
		.map(|r| r.network)
		.collect();
	networks.sort();
	assert_eq!(networks, ["baseMainnet", "ethereumMainnet"]);
	assert_eq!(valuation(&book, &wallet).await.value_minor, 220_000);
	assert!(
		network_state(&book, wallet.id, Network::BaseMainnet)
			.await
			.is_some()
	);
	let updated = book
		.wallets
		.set_scan_networks(
			book.caller(),
			wallet.id,
			Some(vec![Network::EthereumMainnet]),
		)
		.await
		.unwrap();
	assert_eq!(updated.scan_networks.unwrap().0, ["ethereumMainnet"]);
	// The change is read at once, without a separate sync.
	assert_eq!(
		provider.requests.lock().unwrap().last().unwrap().networks,
		[Network::EthereumMainnet]
	);
	let rows = holdings(&book, &wallet).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].network, "ethereumMainnet");
	assert_eq!(valuation(&book, &wallet).await.value_minor, 200_000);
	// A network that left the scan set loses its read state.
	assert!(
		network_state(&book, wallet.id, Network::BaseMainnet)
			.await
			.is_none()
	);
	let states = book
		.wallets
		.list_network_states(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(
		states
			.iter()
			.map(|s| s.network.as_str())
			.collect::<Vec<_>>(),
		["ethereumMainnet"]
	);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_network_joins_scan_networks_then_it_is_read_at_once_and_raises_the_valuation() {
	let mut book = Book::new().await;
	let provider = recording(|request, _| {
		let mut rows = vec![evm_holding(
			Network::EthereumMainnet,
			ETH_QUANTITY,
			Some("2000"),
		)];
		if request.networks.contains(&Network::BaseMainnet) {
			rows.push(evm_holding(
				Network::BaseMainnet,
				"2000000000000000000",
				Some("100"),
			));
		}
		evm_snapshot(&request.networks, &[], rows)
	});
	book.register(ChainFamily::Evm, provider.clone());
	let wallet = connect_evm(&book, Some(vec![Network::EthereumMainnet])).await;
	assert_eq!(provider.calls(), 1);
	let networks: Vec<String> = holdings(&book, &wallet)
		.await
		.into_iter()
		.map(|r| r.network)
		.collect();
	assert_eq!(networks, ["ethereumMainnet"]);
	assert_eq!(valuation(&book, &wallet).await.value_minor, 200_000);
	assert!(
		network_state(&book, wallet.id, Network::BaseMainnet)
			.await
			.is_none()
	);
	let updated = book
		.wallets
		.set_scan_networks(book.caller(), wallet.id, Some(TWO_NETWORKS.to_vec()))
		.await
		.unwrap();
	assert_eq!(updated.scan_networks.unwrap().0, names(&TWO_NETWORKS));
	assert_eq!(provider.calls(), 2);
	assert_eq!(
		provider.requests.lock().unwrap().last().unwrap().networks,
		TWO_NETWORKS
	);
	let mut networks: Vec<String> = holdings(&book, &wallet)
		.await
		.into_iter()
		.map(|r| r.network)
		.collect();
	networks.sort();
	assert_eq!(networks, ["baseMainnet", "ethereumMainnet"]);
	assert_eq!(valuation(&book, &wallet).await.value_minor, 220_000);
	let base = network_state(&book, wallet.id, Network::BaseMainnet)
		.await
		.unwrap();
	assert!(base.last_read_at.is_some());
	assert_eq!(base.last_error, None);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_same_networks_are_set_again_then_nothing_is_read_and_when_the_read_fails_the_change_still_stands()
 {
	let mut book = Book::new().await;
	let provider = recording(|_, call| {
		if call >= 2 {
			return evm_snapshot(
				&[],
				&[
					(Network::EthereumMainnet, ETH_FAILURE),
					(Network::BaseMainnet, BASE_FAILURE),
				],
				vec![],
			);
		}
		evm_snapshot(
			&[Network::EthereumMainnet],
			&[],
			vec![evm_holding(
				Network::EthereumMainnet,
				ETH_QUANTITY,
				Some("2000"),
			)],
		)
	});
	book.register(ChainFamily::Evm, provider.clone());
	let wallet = connect_evm(&book, Some(vec![Network::EthereumMainnet])).await;
	book.wallets
		.set_scan_networks(
			book.caller(),
			wallet.id,
			Some(vec![Network::EthereumMainnet]),
		)
		.await
		.unwrap();
	assert_eq!(provider.calls(), 1, "no change, no read");
	let updated = book
		.wallets
		.set_scan_networks(book.caller(), wallet.id, Some(TWO_NETWORKS.to_vec()))
		.await
		.unwrap();
	assert_eq!(updated.scan_networks.unwrap().0, names(&TWO_NETWORKS));
	assert_eq!(provider.calls(), 2);
	assert_eq!(
		network_state(&book, wallet.id, Network::BaseMainnet)
			.await
			.unwrap()
			.last_error
			.as_deref(),
		Some(BASE_FAILURE)
	);
	// A failed read keeps what was already read.
	let rows = holdings(&book, &wallet).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(rows[0].network, "ethereumMainnet");
	book.expect_balances_consistent().await;
}

// Given wallet.preview

#[tokio::test]
async fn when_one_network_fails_then_the_others_report_what_they_hold() {
	let mut book = Book::new().await;
	let provider = recording(|request, _| {
		let read: Vec<Network> = request
			.networks
			.iter()
			.copied()
			.filter(|n| *n != Network::ArbitrumOne)
			.collect();
		evm_snapshot(
			&read,
			&[(Network::ArbitrumOne, "Arbitrum could not be reached.")],
			vec![
				evm_holding(Network::EthereumMainnet, ETH_QUANTITY, Some("2000")),
				evm_holding(Network::BaseMainnet, "5000000000000000000", Some("2")),
				evm_holding(Network::BaseMainnet, ETH_QUANTITY, None),
			],
		)
	});
	book.register(ChainFamily::Evm, provider.clone());
	let preview = book
		.wallets
		.preview(book.user, book.entity.id, EVM_ADDRESS)
		.await
		.unwrap();
	assert_eq!(preview.address, EVM_ADDRESS);
	// A preview reads every supported network of the family.
	assert_eq!(
		provider.requests.lock().unwrap()[0].networks,
		[
			Network::EthereumMainnet,
			Network::BaseMainnet,
			Network::ArbitrumOne,
			Network::OpMainnet,
			Network::PolygonPos,
			Network::BnbSmartChain,
			Network::AvalancheCChain,
		]
	);
	assert_eq!(preview.networks.len(), 7);
	let ethereum = &preview.networks[0];
	assert_eq!(ethereum.network, "ethereumMainnet");
	assert_eq!(ethereum.holding_count, 1);
	assert_eq!(ethereum.priced_holding_count, 1);
	assert_eq!(ethereum.value_minor, Some(200_000));
	assert_eq!(ethereum.value_currency_code.as_deref(), Some("USD"));
	assert_eq!(ethereum.read_error, None);
	let base = &preview.networks[1];
	assert_eq!(base.holding_count, 2);
	assert_eq!(base.priced_holding_count, 1);
	assert_eq!(base.value_minor, Some(1000));
	assert_eq!(base.read_error, None);
	let arbitrum = &preview.networks[2];
	assert_eq!(
		arbitrum.read_error.as_deref(),
		Some("Arbitrum could not be reached.")
	);
	assert_eq!(arbitrum.holding_count, 0);
	// A preview writes nothing.
	let wallets = Wallet::query()
		.filter(|w| w.entity_id.eq(book.entity.id))
		.all(&book.db)
		.await
		.unwrap();
	assert!(wallets.is_empty());
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_input_is_refused_then_no_provider_is_reached() {
	let mut book = Book::new().await;
	let factory_calls = Arc::new(AtomicUsize::new(0));
	let counted = factory_calls.clone();
	let mut registry = Registry::default();
	registry.registrations.insert(
		ChainFamily::Evm,
		Registration {
			factory: Arc::new(move |_, _| {
				counted.fetch_add(1, Ordering::SeqCst);
				Ok(recording(|_, _| evm_snapshot(&[], &[], vec![])) as Arc<dyn WalletProvider>)
			}),
			has_secret: Arc::new(|_| true),
		},
	);
	book.wallets.registry = registry;
	book.wallets.factory = None;
	let refusal = "That's a private key. OpenBudget never needs it. Clear it, and don't share it with anyone.";
	let phrase = "turn signal road gauge warm season steel crowd note shine claim autumn";
	let error = assert_code(
		book.wallets
			.connect(
				book.caller(),
				book.entity.id,
				Network::EthereumMainnet,
				phrase,
				None,
				None,
				None,
			)
			.await,
		"ValidationException",
	);
	assert_eq!(error.message, refusal);
	assert_code(
		book.wallets
			.preview(book.user, book.entity.id, phrase)
			.await,
		"ValidationException",
	);
	assert_code(
		book.wallets
			.preview(book.user, book.entity.id, "not-an-address")
			.await,
		"ValidationException",
	);
	assert_eq!(
		factory_calls.load(Ordering::SeqCst),
		0,
		"a refused input never reaches a provider"
	);
	let wallets = Wallet::query()
		.filter(|w| w.entity_id.eq(book.entity.id))
		.all(&book.db)
		.await
		.unwrap();
	assert!(wallets.is_empty());
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_the_21st_preview_in_an_hour_is_asked_then_it_is_rejected() {
	let mut book = Book::new().await;
	let provider = recording(|_, _| {
		evm_snapshot(
			&[Network::EthereumMainnet],
			&[],
			vec![evm_holding(
				Network::EthereumMainnet,
				ETH_QUANTITY,
				Some("1"),
			)],
		)
	});
	book.register(ChainFamily::Evm, provider.clone());
	for _ in 1..=20 {
		let preview = book
			.wallets
			.preview(book.user, book.entity.id, EVM_ADDRESS)
			.await
			.unwrap();
		assert_eq!(preview.networks[0].value_minor, Some(100));
	}
	assert_code(
		book.wallets
			.preview(book.user, book.entity.id, EVM_ADDRESS)
			.await,
		"WalletPreviewRateLimitedException",
	);
	assert_eq!(
		provider.calls(),
		20,
		"the rejected preview never reaches the provider"
	);
	// Another person's hour is their own.
	let mut other = book.other().await;
	other.register(ChainFamily::Evm, provider);
	let preview = other
		.wallets
		.preview(other.user, other.entity.id, EVM_ADDRESS)
		.await
		.unwrap();
	assert_eq!(preview.networks[0].value_minor, Some(100));
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_no_reader_is_configured_for_the_family_then_the_preview_is_empty_and_no_read_happens()
{
	let mut book = Book::new().await;
	// Only the default readers are registered, and Helius has no key here,
	// so an EVM address has no supported network.
	book.wallets.registry = Registry::default_registry();
	book.wallets.factory = None;
	let preview = book
		.wallets
		.preview(book.user, book.entity.id, EVM_ADDRESS)
		.await
		.unwrap();
	assert!(preview.networks.is_empty());
	assert_eq!(
		preview.warnings,
		["No reader is set up for that chain yet."]
	);
	book.expect_balances_consistent().await;
}

// Given the new wallet endpoints

#[tokio::test]
async fn when_supported_networks_is_asked_then_it_lists_each_supported_familys_mainnets() {
	let mut book = Book::new().await;
	book.register(ChainFamily::Evm, recording(|_, _| Snapshot::default()));
	assert_eq!(
		book.wallets.supported_networks(),
		[
			Network::EthereumMainnet,
			Network::BaseMainnet,
			Network::ArbitrumOne,
			Network::OpMainnet,
			Network::PolygonPos,
			Network::BnbSmartChain,
			Network::AvalancheCChain,
		]
	);
	book.register(ChainFamily::Solana, recording(|_, _| Snapshot::default()));
	// The test network is never offered.
	assert_eq!(book.wallets.supported_networks(), [Network::SolanaMainnet]);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_set_scan_networks_replaces_the_list_then_the_next_read_covers_it_and_an_invalid_list_is_refused()
 {
	let mut book = Book::new().await;
	let provider = recording(|_, call| {
		if call == 1 {
			return evm_snapshot(
				&[Network::EthereumMainnet],
				&[],
				vec![evm_holding(
					Network::EthereumMainnet,
					ETH_QUANTITY,
					Some("2000"),
				)],
			);
		}
		evm_snapshot(&[Network::EthereumMainnet], &[], vec![])
	});
	book.register(ChainFamily::Evm, provider.clone());
	let wallet = connect_evm(&book, None).await;
	assert!(wallet.scan_networks.is_none());
	// No scan list reads the home network only.
	assert_eq!(
		provider.requests.lock().unwrap()[0].networks,
		[Network::EthereumMainnet]
	);
	let updated = book
		.wallets
		.set_scan_networks(book.caller(), wallet.id, Some(TWO_NETWORKS.to_vec()))
		.await
		.unwrap();
	assert_eq!(updated.scan_networks.unwrap().0, names(&TWO_NETWORKS));
	book.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(
		provider.requests.lock().unwrap().last().unwrap().networks,
		TWO_NETWORKS
	);
	for invalid in [
		vec![Network::BaseMainnet],
		vec![Network::EthereumMainnet, Network::EthereumMainnet],
		vec![Network::EthereumMainnet, Network::SolanaMainnet],
	] {
		assert_code(
			book.wallets
				.set_scan_networks(book.caller(), wallet.id, Some(invalid))
				.await,
			"ValidationException",
		);
	}
	// Only an EVM wallet reads more than one network.
	assert_code(
		book.wallets
			.connect(
				book.caller(),
				book.entity.id,
				Network::SolanaMainnet,
				WALLET_A,
				None,
				None,
				Some(TWO_NETWORKS.to_vec()),
			)
			.await,
		"ValidationException",
	);
	// An EVM wallet connects through Ethereum.
	assert_code(
		book.wallets
			.connect(
				book.caller(),
				book.entity.id,
				Network::BaseMainnet,
				EVM_ADDRESS,
				None,
				None,
				None,
			)
			.await,
		"ValidationException",
	);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_list_network_states_is_asked_then_every_read_network_answers_in_display_order() {
	let mut book = Book::new().await;
	let provider = recording(|_, call| {
		if call == 1 {
			return evm_snapshot(
				&TWO_NETWORKS,
				&[],
				vec![evm_holding(
					Network::EthereumMainnet,
					ETH_QUANTITY,
					Some("2000"),
				)],
			);
		}
		evm_snapshot(
			&[Network::EthereumMainnet],
			&[(Network::BaseMainnet, BASE_FAILURE)],
			vec![evm_holding(
				Network::EthereumMainnet,
				ETH_QUANTITY,
				Some("2000"),
			)],
		)
	});
	book.register(ChainFamily::Evm, provider);
	let wallet = connect_evm(&book, Some(TWO_NETWORKS.to_vec())).await;
	book.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	book.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	let states = book
		.wallets
		.list_network_states(book.caller(), wallet.id)
		.await
		.unwrap();
	assert_eq!(
		states
			.iter()
			.map(|s| s.network.as_str())
			.collect::<Vec<_>>(),
		names(&TWO_NETWORKS)
	);
	assert!(states[0].last_read_at.is_some());
	assert_eq!(states[0].last_error, None);
	assert_eq!(states[1].last_error.as_deref(), Some(BASE_FAILURE));
	assert!(states[1].last_read_at.is_some());
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_a_solana_wallet_connects_then_it_behaves_as_before() {
	let mut book = Book::new().await;
	book.script(Scripted::fixed(snapshot(None, vec![])));
	let wallet = book
		.wallets
		.connect(
			book.caller(),
			book.entity.id,
			Network::SolanaMainnet,
			WALLET_A,
			None,
			None,
			None,
		)
		.await
		.unwrap();
	assert_eq!(wallet.sync_status, "synced");
	assert!(wallet.scan_networks.is_none());
	assert_eq!(wallet.network, "solanaMainnet");
	let result = book
		.wallets
		.sync(book.caller(), wallet.id, false)
		.await
		.unwrap();
	assert_eq!(result.total_value_minor, Some(15000));
	assert_eq!(result.read_networks, ["solanaMainnet"]);
	assert!(result.failed_networks.is_empty());
	let state = network_state(&book, wallet.id, Network::SolanaMainnet)
		.await
		.unwrap();
	assert!(state.last_read_at.is_some());
	assert_eq!(state.last_error, None);
	book.expect_balances_consistent().await;
}
