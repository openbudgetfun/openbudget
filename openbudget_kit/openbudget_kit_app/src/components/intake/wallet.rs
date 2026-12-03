//! Watching a wallet through the door.
//!
//! A wallet address pasted anywhere, or typed after "Watch a wallet", is
//! checked locally first ([`crate::services::wallet_address`]). Only an
//! address that passes, on a chain this server can read, is sent: once to
//! see what it holds, and once more to watch it. A recovery phrase or a
//! private key is dropped the moment it is recognised and never sent.
//!
//! Watching makes an off-budget crypto account, so Ready to assign never
//! changes: the wallet is something the person owns, not money to budget.

use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::ConnectWallet;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::ServerException;
use openbudget_serverpod_client::Wallet;
use openbudget_serverpod_client::WalletPreview;

use super::Act;
use super::Door;
use super::Found;
use super::Offer;
use super::Place;
use super::Plan;
use super::Step;
use super::budget_here;
use crate::components::balances::named_amount;
use crate::components::calm;
use crate::routes::Accounts;
use crate::routes::Navigation;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::intake::Reading;
use crate::services::intake::Recognition;
use crate::services::intake::Unusable;
use crate::services::intake::sentence;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::services::wallet_address::Address;
use crate::services::wallet_address::Chain;
use crate::services::wallet_address::Check;
use crate::services::wallet_address::breakable;
use crate::services::wallet_address::check;
use crate::theme::*;

/// The door's title for every wallet.
pub(crate) const TITLE: &str = "Watch a wallet";

/// What the door says before an address is typed.
pub(crate) const PROMPT: &str = "Paste or type a wallet address to see what it holds.";

const NOT_AN_ADDRESS: &str =
	"That isn't a wallet address OpenBudget knows. Check it and try again.";

/// The one line that says what watching is, and what it is not.
pub(crate) const READ_ONLY: &str = "Kept outside your budget, so Ready to assign won't change. OpenBudget only reads this address: it can't move this money.";

/// The wallet part of an offer.
#[derive(Clone, Debug, Default)]
pub(crate) struct WalletDoor {
	/// The address field's text, when the door was opened to type one. A
	/// recovery phrase or private key typed or pasted here is cleared by
	/// the change that brought it.
	pub(crate) typed: Option<String>,
	pub(crate) lookup: Lookup,
	/// The account name the person typed; `None` keeps the suggestion.
	pub(crate) name: Option<String>,
	/// Counts lookups, so an answer to an earlier one is never shown.
	attempt: u64,
}

/// Where looking up an address stands.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Lookup {
	#[default]
	Looking,
	Found(Holdings),
	/// The budget watches this address already, in this account.
	Watched(String),
	/// The server has a reader for the chain but cannot use it: its key is
	/// not set up.
	NotSetUp,
	Failed(Failure),
	Adding(Holdings),
	AddFailed(Holdings, Failure),
}

/// What a preview found, summed over the networks it read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Holdings {
	pub(crate) assets: i64,
	pub(crate) priced: i64,
	/// The priced assets' value in minor units, and its currency.
	pub(crate) value: Option<(i64, String)>,
	/// Some networks could not be read.
	pub(crate) partial: bool,
}

/// Why a request about a wallet did not come back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
	/// The device has no network.
	Offline,
	/// The server could not be reached.
	Unreachable,
	/// More previews than the server allows in an hour.
	RateLimited,
	/// The server answered, but the chain could not be read.
	Unreadable,
}

#[cfg(test)]
thread_local! {
	/// Whether tests have the device offline.
	pub(crate) static TEST_OFFLINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn offline() -> bool {
	#[cfg(test)]
	if TEST_OFFLINE.get() {
		return true;
	}
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	if super::browser::offline() {
		return true;
	}
	false
}

/// Why `error` happened, or `None` when the session ended or changed and
/// the answer belongs to nobody now.
pub(crate) fn failure(error: &SessionError) -> Option<Failure> {
	match error {
		SessionError::SignedOut | SessionError::Changed => None,
		SessionError::Request(Error::Transport | Error::InvalidUrl) => {
			Some(if offline() {
				Failure::Offline
			} else {
				Failure::Unreachable
			})
		}
		SessionError::Request(Error::Server {
			exception: Some(ServerException::WalletPreviewRateLimited),
			..
		}) => Some(Failure::RateLimited),
		SessionError::Request(_) => Some(Failure::Unreadable),
	}
}

/// The address the offer is about, when it is about one.
fn address(offer: &Offer) -> Option<&Address> {
	match offer.reading()? {
		Reading::Wallet(address) => Some(address),
		_ => None,
	}
}

/// The door's plan for a wallet, or `None` when the offer is not one.
pub(super) fn plan(offer: &Offer, place: &Place) -> Option<Plan> {
	let typing = offer.wallet.typed.is_some();
	if let Some(address) = address(offer) {
		return Some(address_plan(offer, address, place));
	}
	let said = match &offer.found {
		Found::Typing => PROMPT.to_owned(),
		Found::Failed(message) if typing => (*message).to_owned(),
		Found::Ready(
			recognition @ (Recognition::Secret(_) | Recognition::Unusable(Unusable::Address(_))),
		) => sentence(recognition),
		_ => return None,
	};
	// Typing, the field and its Look it up stay for another try. A secret
	// or an address that can't be watched, pasted, offers nothing to add.
	let primary = typing.then(|| {
		let empty = offer
			.wallet
			.typed
			.as_deref()
			.is_none_or(|typed| typed.trim().is_empty());
		if empty {
			Step::new("Look it up", Act::NeedsAddress)
		} else {
			Step::new("Look it up", Act::LookUp)
		}
	});
	Some(Plan {
		sentence: said,
		primary,
		secondary: None,
		also: None,
		accounts: false,
	})
}

fn address_plan(offer: &Offer, address: &Address, place: &Place) -> Plan {
	let chain = address.chain;
	let plan = |sentence: String, primary: Option<Step>| {
		Plan {
			sentence,
			primary,
			secondary: None,
			also: None,
			accounts: false,
		}
	};
	if !chain.has_reader() {
		return plan(
			format!(
				"This is {} address. OpenBudget can't read {} wallets yet.",
				chain.a(),
				chain.name()
			),
			None,
		);
	}
	let watch = || Step::new("Watch this wallet", Act::Watch);
	let again = || Step::new("Try again", Act::LookUp);
	match &offer.wallet.lookup {
		Lookup::Looking => plan(format!("Looking up this {} wallet…", chain.name()), None),
		Lookup::Found(holdings) => plan(holdings_sentence(chain, holdings), Some(watch())),
		Lookup::Adding(_) => {
			plan(
				format!("Watching this {} wallet and reading it…", chain.name()),
				Some(Step::new("Watching…", Act::Busy)),
			)
		}
		Lookup::AddFailed(_, failure) => plan(add_failure_sentence(*failure), Some(watch())),
		Lookup::Watched(account_id) => {
			let name = place
				.wallets
				.iter()
				.find(|wallet| &wallet.id == account_id)
				.map(|wallet| wallet.name.clone());
			plan(
				match name {
					Some(name) => {
						format!(
							"This {} wallet is already watched in this budget, as {name}.",
							chain.name()
						)
					}
					None => {
						format!(
							"This {} wallet is already watched in this budget.",
							chain.name()
						)
					}
				},
				Some(Step::new("Open it", Act::Open(account_id.clone()))),
			)
		}
		Lookup::NotSetUp => {
			plan(
				format!(
					"This is {} address, but reading {} wallets isn't set up on this server yet.",
					chain.a(),
					chain.name()
				),
				None,
			)
		}
		Lookup::Failed(failure) => plan(lookup_failure_sentence(chain, *failure), Some(again())),
	}
}

/// One sentence for what a preview found.
pub(crate) fn holdings_sentence(chain: Chain, holdings: &Holdings) -> String {
	let name = chain.name();
	let assets = |count: i64| {
		if count == 1 {
			"1 asset".to_owned()
		} else {
			format!("{count} assets")
		}
	};
	let mut said = match (&holdings.value, holdings.assets) {
		(_, 0) => format!("This {name} wallet is empty right now. You can still watch it."),
		(Some((minor, code)), 1) => {
			format!(
				"This is {} wallet holding about {}.",
				chain.a(),
				named_amount(*minor, code)
			)
		}
		(Some((minor, code)), count) => {
			let mut said = format!(
				"This is {} wallet holding about {} in {}.",
				chain.a(),
				named_amount(*minor, code),
				assets(count)
			);
			let unpriced = count - holdings.priced;
			if unpriced > 0 {
				said.push_str(&format!(
					" {} without a price {} counted.",
					unpriced,
					if unpriced == 1 { "isn't" } else { "aren't" }
				));
			}
			said
		}
		(None, 1) => {
			format!(
				"This is {} wallet holding 1 asset. Its price isn't known yet.",
				chain.a()
			)
		}
		(None, count) => {
			format!(
				"This is {} wallet holding {}. Their prices aren't known yet.",
				chain.a(),
				assets(count)
			)
		}
	};
	if holdings.partial {
		said.push_str(" Some networks didn't answer, so there may be more.");
	}
	said
}

fn lookup_failure_sentence(chain: Chain, failure: Failure) -> String {
	match failure {
		Failure::Offline => {
			"You're offline, so this wallet can't be looked up. Try again once you're connected."
				.into()
		}
		Failure::Unreachable => {
			"OpenBudget couldn't reach its server to look up this wallet. Try again in a moment."
				.into()
		}
		Failure::RateLimited => {
			"That's a lot of wallet lookups in one hour. Wait a little, then try again.".into()
		}
		Failure::Unreadable => {
			format!(
				"The {} network didn't answer in time. Try again in a moment.",
				chain.name()
			)
		}
	}
}

fn add_failure_sentence(failure: Failure) -> String {
	match failure {
		Failure::Offline => {
			"You're offline, so this wallet isn't watched yet. Try again once you're connected."
		}
		_ => "OpenBudget couldn't watch this wallet just now. Try again in a moment.",
	}
	.into()
}

/// What a preview says, as the door shows it.
pub(crate) fn from_preview(preview: &WalletPreview) -> Lookup {
	if preview.networks.is_empty() {
		return Lookup::NotSetUp;
	}
	let read: Vec<_> = preview
		.networks
		.iter()
		.filter(|network| network.read_error.is_none())
		.collect();
	if read.is_empty() {
		return Lookup::Failed(Failure::Unreadable);
	}
	let currency = read
		.iter()
		.find_map(|network| network.value_minor.and(network.value_currency_code.clone()));
	let value = currency.map(|code| {
		let sum: i64 = read
			.iter()
			.filter(|network| network.value_currency_code.as_deref() == Some(code.as_str()))
			.filter_map(|network| network.value_minor)
			.fold(0, i64::saturating_add);
		(sum, code)
	});
	Lookup::Found(Holdings {
		assets: read.iter().map(|network| network.holding_count).sum(),
		priced: read
			.iter()
			.map(|network| network.priced_holding_count)
			.sum(),
		value,
		partial: read.len() < preview.networks.len(),
	})
}

/// The account name the door suggests: "Bitcoin wallet", or "Bitcoin
/// wallet 2" when the budget has one by that name.
pub(crate) fn suggested_name(chain: Chain, place: &Place) -> String {
	let base = format!("{} wallet", chain.name());
	let taken = |name: &str| place.wallets.iter().any(|wallet| wallet.name == name);
	if !taken(&base) {
		return base;
	}
	(2..)
		.map(|number| format!("{base} {number}"))
		.find(|name| !taken(name))
		.expect("a free name")
}

fn same_address(wallet: &Wallet, address: &Address) -> bool {
	wallet.address == address.canonical
}

/// Takes the field's new text. A secret in it is dropped now, before
/// anything else can read it; anything else waits for Look it up.
pub(super) fn edit(offer: &mut Offer, value: &str) {
	offer.wallet.attempt += 1;
	offer.wallet.lookup = Lookup::Looking;
	if let Some(Check::Secret(secret)) = check(value) {
		offer.wallet.typed = Some(String::new());
		offer.found = Found::Ready(Recognition::Secret(secret));
		return;
	}
	offer.wallet.typed = Some(value.to_owned());
	offer.found = Found::Typing;
}

/// Checks what was typed, and looks it up when it is an address.
pub(super) fn submit(door: &Door, session: &Session, navigation: &Navigation) {
	let Some(typed) = door
		.offer
		.with_untracked(|offer| offer.as_ref().and_then(|offer| offer.wallet.typed.clone()))
	else {
		return;
	};
	if typed.trim().is_empty() {
		return;
	}
	let found = match check(&typed) {
		Some(Check::Address(address)) => Found::Ready(Recognition::One(Reading::Wallet(address))),
		Some(Check::Secret(secret)) => Found::Ready(Recognition::Secret(secret)),
		Some(Check::Problem(problem)) => {
			Found::Ready(Recognition::Unusable(Unusable::Address(problem)))
		}
		None => Found::Failed(NOT_AN_ADDRESS),
	};
	let secret = matches!(found, Found::Ready(Recognition::Secret(_)));
	door.change(|offer| {
		offer.found = found;
		if secret {
			offer.wallet.typed = Some(String::new());
		}
	});
	look_up(door, session, navigation);
}

/// Opens the door to type an address, from "Watch a wallet".
pub(crate) fn watch_wallet(
	session: &Session,
	navigation: &Navigation,
	opener: Option<leptoskit::native::FocusRequest>,
) {
	let Some(entity_id) = budget_here(session, navigation) else {
		return;
	};
	let mut offer = Offer::new(TITLE, Found::Typing);
	offer.generation = session.generation();
	offer.entity_id = entity_id;
	offer.opener = opener;
	offer.wallet.typed = Some(String::new());
	session.door.offer.set(Some(offer));
}

/// Looks up the offer's address: whether this server can read its chain,
/// whether the budget watches it already, and then what it holds. Nothing
/// is sent for an address on a chain without a reader.
pub(super) fn look_up(door: &Door, session: &Session, navigation: &Navigation) {
	let Some((generation, entity_id, address)) = door.offer.with_untracked(|offer| {
		let offer = offer.as_ref()?;
		Some((
			offer.generation,
			offer.entity_id.clone(),
			address(offer)?.clone(),
		))
	}) else {
		return;
	};
	if !address.chain.has_reader() || budget_here(session, navigation).as_ref() != Some(&entity_id)
	{
		return;
	}
	let mut attempt = 0;
	door.change(|offer| {
		offer.wallet.attempt += 1;
		offer.wallet.lookup = Lookup::Looking;
		attempt = offer.wallet.attempt;
	});
	let door = door.clone();
	let session = session.clone();
	tasks::spawn(async move {
		let lookup = match find(&session, &entity_id, &address).await {
			Ok(lookup) => lookup,
			Err(error) => {
				match failure(&error) {
					Some(failure) => Lookup::Failed(failure),
					None => return,
				}
			}
		};
		settle(&door, generation, attempt, lookup);
	});
}

async fn find(
	session: &Session,
	entity_id: &str,
	address: &Address,
) -> Result<Lookup, SessionError> {
	let networks = session
		.request(|client, token| async move { client.wallet_supported_networks(&token).await })
		.await?;
	if !networks.contains(&address.chain.network()) {
		return Ok(Lookup::NotSetUp);
	}
	let wallets = session
		.request(|client, token| {
			let entity_id = entity_id.to_owned();
			async move { client.list_wallets(&token, &entity_id).await }
		})
		.await?;
	if let Some(wallet) = wallets.iter().find(|wallet| same_address(wallet, address)) {
		return Ok(Lookup::Watched(wallet.account_id.clone()));
	}
	let preview = session
		.request(|client, token| {
			let (entity_id, canonical) = (entity_id.to_owned(), address.canonical.clone());
			async move { client.preview_wallet(&token, &entity_id, &canonical).await }
		})
		.await?;
	Ok(from_preview(&preview))
}

/// Shows `lookup` when the door still shows the lookup it answers.
fn settle(door: &Door, generation: u64, attempt: u64, lookup: Lookup) {
	door.change(|offer| {
		if offer.generation == generation && offer.wallet.attempt == attempt {
			offer.wallet.lookup = lookup;
		}
	});
}

/// Watches the offer's address, then opens its new account.
pub(super) fn watch(
	door: &Door,
	session: &Session,
	navigation: &Navigation,
	place: &Place,
	accounts: BudgetAccounts,
) {
	let Some((generation, entity_id, address, holdings, name)) =
		door.offer.with_untracked(|offer| {
			let offer = offer.as_ref()?;
			let holdings = match &offer.wallet.lookup {
				Lookup::Found(holdings) | Lookup::AddFailed(holdings, _) => holdings.clone(),
				_ => return None,
			};
			let address = address(offer)?.clone();
			let name = offer
				.wallet
				.name
				.clone()
				.filter(|name| !name.trim().is_empty())
				.unwrap_or_else(|| suggested_name(address.chain, place));
			Some((
				offer.generation,
				offer.entity_id.clone(),
				address,
				holdings,
				name,
			))
		})
	else {
		return;
	};
	let mut attempt = 0;
	door.change(|offer| {
		offer.wallet.attempt += 1;
		offer.wallet.lookup = Lookup::Adding(holdings.clone());
		attempt = offer.wallet.attempt;
	});
	let door = door.clone();
	let session = session.clone();
	let navigation = navigation.clone();
	tasks::spawn(async move {
		let result = session
			.request_once(generation, |client, token| {
				let (entity_id, address, name) =
					(entity_id.clone(), address.clone(), name.trim().to_owned());
				async move {
					client
						.connect_wallet(
							&token,
							&ConnectWallet {
								entity_id: &entity_id,
								network: address.chain.network(),
								address: &address.canonical,
								label: None,
								account_name: Some(&name),
							},
						)
						.await
				}
			})
			.await;
		match result {
			Ok(wallet) => {
				let current = door.offer.with_untracked(|offer| {
					offer.as_ref().is_some_and(|offer| {
						offer.generation == generation && offer.wallet.attempt == attempt
					})
				});
				accounts.load(&session, &navigation, &entity_id);
				if current {
					door.offer.set(None);
					navigation.navigate(Accounts::for_account(&entity_id, Some(wallet.account_id)));
				}
			}
			Err(error) => {
				if let Some(failure) = failure(&error) {
					settle(
						&door,
						generation,
						attempt,
						Lookup::AddFailed(holdings, failure),
					);
				}
			}
		}
	});
}

/// The wallet's own parts of the door: the address field while typing, the
/// address it is about, and, once it can be watched, its name and what
/// watching means.
pub(super) fn parts(
	door: &Door,
	session: &Session,
	navigation: &Navigation,
	offer: &Offer,
	place: &Place,
	accounts: BudgetAccounts,
) -> (Option<Element>, Option<Element>) {
	let field = offer.wallet.typed.as_ref().map(|typed| {
		let changing = door.clone();
		let (pasting, pasted_session, pasted_navigation) =
			(door.clone(), session.clone(), navigation.clone());
		let previous = typed.clone();
		let submitting = (door.clone(), session.clone(), navigation.clone());
		let input = TextInput()
			.aria_label("Wallet address")
			.placeholder("Wallet address".to_owned())
			.value(typed.clone())
			.on_change(move |value| {
				changing.change(|offer| edit(offer, value));
				// A whole address pasted in one go is looked up at once, as
				// one pasted onto the window is.
				let pasted = value.trim().len() > previous.trim().len() + 1;
				if pasted && matches!(check(value), Some(Check::Address(_))) {
					submit(&pasting, &pasted_session, &pasted_navigation);
				}
			});
		let input = calm_forms_submits(input, move || {
			submit(&submitting.0, &submitting.1, &submitting.2);
		});
		labeled(
			"Wallet address",
			calm::arrives(
				input
					.test_id("intake-wallet-address")
					.class("min-h-11 min-w-0 rounded-md border px-2 text-base")
					.class(tone_class("border", CONTROL))
					.class(tone_class("bg", PAPER)),
			),
		)
	});
	let watching = match &offer.wallet.lookup {
		Lookup::Found(_) | Lookup::Adding(_) | Lookup::AddFailed(..) => address(offer),
		_ => None,
	}
	.filter(|address| address.chain.has_reader())
	.map(|address| {
		let naming = door.clone();
		let busy = matches!(offer.wallet.lookup, Lookup::Adding(_));
		let name = offer
			.wallet
			.name
			.clone()
			.unwrap_or_else(|| suggested_name(address.chain, place));
		let watching = (
			door.clone(),
			session.clone(),
			navigation.clone(),
			place.clone(),
			accounts,
		);
		let input = TextInput()
			.aria_label("Account name")
			.value(name)
			.on_change(move |value| {
				let value = value.to_owned();
				naming.change(|offer| offer.wallet.name = Some(value));
			});
		let input = calm_forms_submits(input, move || {
			watch(
				&watching.0,
				&watching.1,
				&watching.2,
				&watching.3,
				watching.4,
			);
		})
		.test_id("intake-wallet-name")
		.class("min-h-11 min-w-0 rounded-md border px-2 text-base")
		.class(tone_class("border", CONTROL))
		.class(tone_class("bg", PAPER));
		let input = if busy {
			input
				.enabled(false)
				.aria_description("Watching this wallet now.".to_owned())
		} else {
			input
		};
		View()
			.class("gap-2")
			.child(labeled("Account name", input))
			.child(
				Text(READ_ONLY)
					.test_id("intake-wallet-read-only")
					.class("text-sm")
					.class(tone_class("text", INK_3)),
			)
	});
	(field, watching)
}

fn calm_forms_submits(input: Element, submit: impl Fn() + Send + Sync + 'static) -> Element {
	crate::components::calm_forms::submits(input, submit)
}

fn labeled(label: &str, field: Element) -> Element {
	View()
		.class("min-w-0 gap-1")
		.child(
			Text(label.to_owned())
				.aria_hidden(true)
				.class("text-sm font-semibold"),
		)
		.child(field)
}

/// The address the door is about, in full, so it can be checked against
/// where it came from before anything is watched.
pub(super) fn address_preview(address: &Address) -> Element {
	View()
		.test_id("intake-preview")
		.class("gap-0.5 rounded-lg px-3 py-2")
		.class(tone_class("bg", MIST))
		.child(
			Text(format!("{} address", address.chain.name()))
				.class("text-xs font-semibold")
				.class(tone_class("text", INK_3)),
		)
		.child(
			Text(breakable(&address.display))
				.aria_label(format!("Address {}", address.display))
				.class(FIGURES)
				.class("text-sm")
				.class(tone_class("text", INK_2)),
		)
}

#[cfg(test)]
mod tests {
	use openbudget_serverpod_client::WalletNetwork;
	use openbudget_serverpod_client::WalletPreviewNetwork;

	use super::*;
	use crate::components::intake::Destination;
	use crate::services::wallet_address::Problem;
	use crate::services::wallet_address::Secret;

	const BITCOIN: &str = "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa";

	fn wallet_offer(text: &str, lookup: Lookup) -> Offer {
		let Some(Check::Address(address)) = check(text) else {
			panic!("{text} is an address");
		};
		let mut offer = Offer::new(
			TITLE,
			Found::Ready(Recognition::One(Reading::Wallet(address))),
		);
		offer.wallet.lookup = lookup;
		offer
	}

	fn place_with(wallets: &[(&str, &str)]) -> Place {
		Place {
			wallets: wallets
				.iter()
				.map(|(id, name)| {
					Destination {
						id: (*id).into(),
						name: (*name).into(),
						currency: "USD".into(),
					}
				})
				.collect(),
			..Place::default()
		}
	}

	fn holdings(assets: i64, priced: i64, value: Option<i64>) -> Holdings {
		Holdings {
			assets,
			priced,
			value: value.map(|minor| (minor, "USD".into())),
			partial: false,
		}
	}

	fn network(
		holdings: i64,
		priced: i64,
		value: Option<i64>,
		error: Option<&str>,
	) -> WalletPreviewNetwork {
		WalletPreviewNetwork {
			network: WalletNetwork::BitcoinMainnet,
			holding_count: holdings,
			priced_holding_count: priced,
			value_minor: value,
			value_currency_code: value.map(|_| "USD".into()),
			read_error: error.map(Into::into),
		}
	}

	fn preview(networks: Vec<WalletPreviewNetwork>) -> WalletPreview {
		WalletPreview {
			network: WalletNetwork::BitcoinMainnet,
			address: BITCOIN.into(),
			networks,
			warnings: Vec::new(),
		}
	}

	fn step(label: &str, act: Act) -> Option<Step> {
		Some(Step::new(label, act))
	}

	#[test]
	fn every_lookup_state_says_one_sentence_and_offers_at_most_one_step() {
		let place = place_with(&[("wallet-account", "Savings in Bitcoin")]);
		let cases = [
			(Lookup::Looking, "Looking up this Bitcoin wallet…", None),
			(
				Lookup::Found(holdings(6, 6, Some(124_000))),
				"This is a Bitcoin wallet holding about USD $1,240.00 in 6 assets.",
				step("Watch this wallet", Act::Watch),
			),
			(
				Lookup::Found(holdings(0, 0, None)),
				"This Bitcoin wallet is empty right now. You can still watch it.",
				step("Watch this wallet", Act::Watch),
			),
			(
				Lookup::Adding(holdings(1, 1, Some(5))),
				"Watching this Bitcoin wallet and reading it…",
				step("Watching…", Act::Busy),
			),
			(
				Lookup::AddFailed(holdings(1, 1, Some(5)), Failure::Unreachable),
				"OpenBudget couldn't watch this wallet just now. Try again in a moment.",
				step("Watch this wallet", Act::Watch),
			),
			(
				Lookup::AddFailed(holdings(1, 1, Some(5)), Failure::Offline),
				"You're offline, so this wallet isn't watched yet. Try again once you're connected.",
				step("Watch this wallet", Act::Watch),
			),
			(
				Lookup::Watched("wallet-account".into()),
				"This Bitcoin wallet is already watched in this budget, as Savings in Bitcoin.",
				step("Open it", Act::Open("wallet-account".into())),
			),
			(
				Lookup::NotSetUp,
				"This is a Bitcoin address, but reading Bitcoin wallets isn't set up on this server yet.",
				None,
			),
			(
				Lookup::Failed(Failure::Offline),
				"You're offline, so this wallet can't be looked up. Try again once you're connected.",
				step("Try again", Act::LookUp),
			),
			(
				Lookup::Failed(Failure::Unreachable),
				"OpenBudget couldn't reach its server to look up this wallet. Try again in a moment.",
				step("Try again", Act::LookUp),
			),
			(
				Lookup::Failed(Failure::RateLimited),
				"That's a lot of wallet lookups in one hour. Wait a little, then try again.",
				step("Try again", Act::LookUp),
			),
			(
				Lookup::Failed(Failure::Unreadable),
				"The Bitcoin network didn't answer in time. Try again in a moment.",
				step("Try again", Act::LookUp),
			),
		];
		for (lookup, said, primary) in cases {
			let plan = super::super::plan(&wallet_offer(BITCOIN, lookup.clone()), &place);
			assert_eq!(plan.sentence, said, "{lookup:?}");
			assert_eq!(plan.primary, primary, "{lookup:?}");
			assert_eq!(plan.secondary, None, "{lookup:?}");
			assert!(!plan.accounts);
		}
	}

	#[test]
	fn a_chain_without_a_reader_is_named_honestly_and_never_looked_up() {
		for (text, said) in [
			(
				"0xde0B295669a9FD93d5F28D9Ec85E40f4cb697BAe",
				"This is an Ethereum address. OpenBudget can't read Ethereum wallets yet.",
			),
			(
				"T9yD14Nj9j7xAB4dbGeiX9h8unkKHxuWwb",
				"This is a Tron address. OpenBudget can't read Tron wallets yet.",
			),
		] {
			// Whatever the lookup says, nothing is offered.
			let plan = super::super::plan(&wallet_offer(text, Lookup::Looking), &Place::default());
			assert_eq!(plan.sentence, said);
			assert_eq!(plan.primary, None);
		}
	}

	#[test]
	fn what_a_preview_held_is_said_plainly() {
		let sentence = |assets, priced, value| {
			holdings_sentence(Chain::Solana, &holdings(assets, priced, value))
		};
		assert_eq!(
			sentence(1, 1, Some(9_950)),
			"This is a Solana wallet holding about USD $99.50."
		);
		assert_eq!(
			sentence(6, 4, Some(124_000)),
			"This is a Solana wallet holding about USD $1,240.00 in 6 assets. 2 without a price aren't counted."
		);
		assert_eq!(
			sentence(2, 1, Some(100)),
			"This is a Solana wallet holding about USD $1.00 in 2 assets. 1 without a price isn't counted."
		);
		assert_eq!(
			sentence(1, 0, None),
			"This is a Solana wallet holding 1 asset. Its price isn't known yet."
		);
		assert_eq!(
			sentence(3, 0, None),
			"This is a Solana wallet holding 3 assets. Their prices aren't known yet."
		);
		assert_eq!(
			holdings_sentence(
				Chain::XrpLedger,
				&Holdings {
					partial: true,
					..holdings(2, 2, Some(1_000))
				}
			),
			"This is an XRP Ledger wallet holding about USD $10.00 in 2 assets. Some networks didn't answer, so there may be more."
		);
	}

	#[test]
	fn a_preview_becomes_a_lookup() {
		assert_eq!(from_preview(&preview(Vec::new())), Lookup::NotSetUp);
		assert_eq!(
			from_preview(&preview(vec![network(0, 0, None, Some("timed out"))])),
			Lookup::Failed(Failure::Unreadable)
		);
		assert_eq!(
			from_preview(&preview(vec![network(2, 1, Some(500), None)])),
			Lookup::Found(holdings(2, 1, Some(500)))
		);
		assert_eq!(
			from_preview(&preview(vec![
				network(2, 2, Some(500), None),
				network(1, 1, Some(250), None),
				network(0, 0, None, Some("timed out")),
			])),
			Lookup::Found(Holdings {
				partial: true,
				..holdings(3, 3, Some(750))
			})
		);
	}

	#[test]
	fn the_suggested_name_steps_past_names_the_budget_has() {
		assert_eq!(
			suggested_name(Chain::Bitcoin, &Place::default()),
			"Bitcoin wallet"
		);
		assert_eq!(
			suggested_name(
				Chain::Bitcoin,
				&place_with(&[("a", "Bitcoin wallet"), ("b", "Bitcoin wallet 2")])
			),
			"Bitcoin wallet 3"
		);
	}

	#[test]
	fn the_typing_door_asks_then_says_what_was_typed() {
		let mut offer = Offer::new(TITLE, Found::Typing);
		offer.wallet.typed = Some(String::new());
		let empty = super::super::plan(&offer, &Place::default());
		assert_eq!(empty.sentence, PROMPT);
		assert_eq!(empty.primary, step("Look it up", Act::NeedsAddress));

		edit(&mut offer, "1A1zP1eP5");
		assert_eq!(
			super::super::plan(&offer, &Place::default()).primary,
			step("Look it up", Act::LookUp)
		);

		// A typo keeps what was typed, so it can be fixed.
		edit(&mut offer, "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNb");
		offer.found = Found::Ready(Recognition::Unusable(Unusable::Address(Problem::Typo(
			Chain::Bitcoin,
		))));
		let typo = super::super::plan(&offer, &Place::default());
		assert_eq!(
			typo.sentence,
			"This looks like a Bitcoin address, but a character is wrong. Check it and try again."
		);
		assert_eq!(typo.primary, step("Look it up", Act::LookUp));

		offer.found = Found::Failed(NOT_AN_ADDRESS);
		assert_eq!(
			super::super::plan(&offer, &Place::default()).sentence,
			NOT_AN_ADDRESS
		);
	}

	#[test]
	fn a_secret_typed_or_pasted_into_the_field_is_dropped_at_once() {
		let mut offer = Offer::new(TITLE, Found::Typing);
		offer.wallet.typed = Some(String::new());
		edit(
			&mut offer,
			"abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
		);
		assert_eq!(offer.wallet.typed.as_deref(), Some(""));
		assert_eq!(
			offer.found,
			Found::Ready(Recognition::Secret(Secret::RecoveryPhrase))
		);
		let plan = super::super::plan(&offer, &Place::default());
		assert!(plan.sentence.contains("OpenBudget never needs it"));
		// Nothing to add: only another try, which waits for an address.
		assert_eq!(plan.primary, step("Look it up", Act::NeedsAddress));
	}

	#[test]
	fn a_pasted_secret_or_unwatchable_address_offers_nothing() {
		for recognition in [
			Recognition::Secret(Secret::PrivateKey),
			Recognition::Unusable(Unusable::Address(Problem::Testnet(Chain::Bitcoin))),
		] {
			let plan = super::super::plan(
				&Offer::new("Pasted text", Found::Ready(recognition)),
				&Place::default(),
			);
			assert_eq!(plan.primary, None);
			assert_eq!(plan.secondary, None);
		}
	}
}
