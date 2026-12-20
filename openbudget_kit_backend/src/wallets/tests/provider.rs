//! Ported from `test/unit/wallets/wallet_provider_registry_test.dart` and
//! `test/unit/wallets/wallet_provider_test.dart`.
//!
//! The old registry read a family's key from the password file or the
//! process environment. Native settings have one source, `state.secret`, so
//! the "passwords" and "environment fallback" cases both supply the same
//! `HELIUS_API_KEY` setting.

use std::collections::HashMap;
use std::sync::Arc;

use num_bigint::BigInt;

use crate::wallets::network::ChainFamily;
use crate::wallets::network::Network;
use crate::wallets::provider::*;

fn settings(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
	let map: HashMap<String, String> = pairs
		.iter()
		.map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
		.collect();
	move |name| map.get(name).cloned()
}

#[test]
fn when_the_family_secret_is_missing_then_solana_is_unsupported() {
	assert!(!Registry::default_registry().is_supported(&settings(&[]), ChainFamily::Solana));
}

#[test]
fn when_xrpl_is_asked_for_then_it_is_supported_with_no_secret_at_all() {
	let registry = Registry::default_registry();
	assert!(registry.registration_for(ChainFamily::Xrpl).is_some());
	assert!(registry.is_supported(&settings(&[]), ChainFamily::Xrpl));
}

#[test]
fn when_the_family_secret_is_set_through_passwords_then_solana_is_supported() {
	let lookup = settings(&[("HELIUS_API_KEY", "test-helius-key")]);
	assert!(Registry::default_registry().is_supported(&lookup, ChainFamily::Solana));
}

#[test]
fn when_the_family_secret_is_set_through_the_environment_fallback_then_solana_is_supported() {
	// One settings source now: the setting is the old environment name.
	let lookup = settings(&[("HELIUS_API_KEY", "test-helius-key")]);
	assert!(Registry::default_registry().is_supported(&lookup, ChainFamily::Solana));
	let blank = |name: &str| (name == "HELIUS_API_KEY").then(String::new);
	// A blank value is trimmed away by `state.secret`; the probe sees none.
	let trimmed = move |name: &str| blank(name).filter(|value| !value.trim().is_empty());
	assert!(!Registry::default_registry().is_supported(&trimmed, ChainFamily::Solana));
}

#[test]
fn when_bitcoin_is_asked_for_then_it_is_supported_with_no_secret_at_all() {
	let registry = Registry::default_registry();
	assert!(registry.registration_for(ChainFamily::Bitcoin).is_some());
	assert!(registry.is_supported(&settings(&[]), ChainFamily::Bitcoin));
}

#[test]
fn when_a_family_has_no_registered_provider_then_it_stays_unsupported_whatever_its_secret() {
	let lookup = settings(&[("HELIUS_API_KEY", "test-helius-key")]);
	for family in ChainFamily::ALL {
		if matches!(
			family,
			ChainFamily::Solana | ChainFamily::Xrpl | ChainFamily::Bitcoin
		) {
			continue;
		}
		assert!(
			!Registry::default_registry().is_supported(&lookup, family),
			"{family:?} has no provider registered yet"
		);
	}
}

#[test]
fn when_asked_for_registrations_then_only_registered_families_resolve() {
	let registry = Registry::default_registry();
	assert!(registry.registration_for(ChainFamily::Solana).is_some());
	assert!(registry.registration_for(ChainFamily::Xrpl).is_some());
	assert!(registry.registration_for(ChainFamily::Evm).is_none());
}

#[test]
fn when_listing_supported_families_then_solana_appears_while_its_secret_is_present_and_xrpl_and_bitcoin_always()
 {
	let registry = Registry::default_registry();
	assert_eq!(
		registry.supported_families(&settings(&[("HELIUS_API_KEY", "test-helius-key")])),
		vec![ChainFamily::Solana, ChainFamily::Bitcoin, ChainFamily::Xrpl]
	);
	assert_eq!(
		registry.supported_families(&settings(&[])),
		vec![ChainFamily::Bitcoin, ChainFamily::Xrpl]
	);
}

#[test]
fn custom_registry_when_its_secret_probe_is_missing_then_the_family_is_unsupported() {
	let mut registry = Registry::default();
	registry.registrations.insert(
		ChainFamily::Evm,
		Registration {
			factory: Arc::new(|_, _| Err(ProviderError::new("unimplemented"))),
			has_secret: Arc::new(|lookup| lookup("ALCHEMY_API_KEY").is_some()),
		},
	);
	assert!(!registry.is_supported(&settings(&[]), ChainFamily::Evm));
	assert!(registry.is_supported(
		&settings(&[("ALCHEMY_API_KEY", "test-alchemy-key")]),
		ChainFamily::Evm
	));
}

#[test]
fn read_request_when_built_then_history_and_hd_fields_default_empty() {
	let request = ReadRequest::new(
		Network::SolanaMainnet,
		vec![Network::SolanaMainnet],
		"9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin",
	);
	assert!(request.history_cursors.is_empty());
	assert!(request.include_history);
	assert!(request.descriptor.is_none());
	assert!(request.until_signature.is_none());
}

#[test]
fn read_request_when_turned_into_a_string_then_it_never_carries_the_address_or_the_descriptor() {
	let address = "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin";
	let mut request = ReadRequest::new(
		Network::BitcoinMainnet,
		vec![Network::BitcoinMainnet],
		address,
	);
	request.descriptor = Some("wpkh(xpubDescriptorBody/<0;1>/*)".into());
	let text = format!("{request:?}");
	assert!(!text.contains(address));
	assert!(!text.contains("xpubDescriptorBody"));
	assert!(!text.contains("https://"));
}

#[test]
fn snapshot_when_built_then_failure_and_cursor_maps_default_empty() {
	let snapshot = Snapshot {
		read_networks: vec![Network::SolanaMainnet],
		..Snapshot::default()
	};
	assert!(snapshot.failed_networks.is_empty());
	assert!(snapshot.history_cursors.is_empty());
	assert!(snapshot.newest_signature.is_none());
}

#[test]
fn snapshot_when_turned_into_a_string_then_it_never_carries_a_plain_words_failure_reason_mapped_to_an_address()
 {
	let snapshot = Snapshot {
		read_networks: vec![Network::SolanaMainnet],
		holdings: vec![ProviderHolding::new(
			Network::SolanaMainnet,
			"native",
			9,
			BigInt::from(1_000_000_000u64),
		)],
		..Snapshot::default()
	};
	let text = format!("{snapshot:?}");
	assert!(!text.contains("9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin"));
	assert!(!text.contains("https://"));
}
