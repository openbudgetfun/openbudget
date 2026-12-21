//! The file door: one way in for a file, from anywhere in a budget.
//!
//! A file dropped on the window, pasted while no field has focus, or chosen
//! from the Add control arrives through [`arrive`]. The recogniser says what
//! it is, the door says so in one sentence, and its one action opens the
//! review that already exists for that kind of file: the import review for a
//! bank CSV, the receipt review for a receipt. Nothing is saved before that
//! review, and closing the door leaves no trace.
//!
//! A screen already asking for a kind of file, the import sheet waiting for
//! a CSV or the receipt page waiting for a receipt, takes that kind straight
//! from a drop or a paste; see [`wait_for_statement`] and
//! [`wait_for_receipt`]. Everything else goes through the door.

use std::cell::RefCell;
use std::rc::Rc;

use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::Canvas;
use leptoskit_skribble::skribble_core::Ink;
use leptoskit_skribble::skribble_core::InkShape;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_api::Entity;
use leptoskit::reactive::ArcRwSignal;
use leptoskit::reactive::UpdateUntracked;

use crate::components::budget_navigation::books_available;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::receipt_entry;
use crate::receipt_entry::SelectedFile;
use crate::routes::Accounts;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::budget_accounts::AccountsState;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::intake::Incoming;
use crate::services::intake::NotYet;
use crate::services::intake::Reading;
use crate::services::intake::Receipt;
use crate::services::intake::Recognition;
use crate::services::intake::Statement;
use crate::services::intake::Unusable;
use crate::services::intake::recognise;
use crate::services::intake::sentence;
use crate::services::reader::Material;
use crate::services::reader::MediaType;
use crate::services::register;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod browser;
#[cfg(all(target_arch = "wasm32", feature = "macos", not(feature = "web")))]
mod native;
#[cfg(test)]
mod tests;
mod wallet;

#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) use browser::copy_text;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) use browser::install;
#[cfg(all(target_arch = "wasm32", feature = "macos", not(feature = "web")))]
pub(crate) use native::install;
pub(crate) use wallet::Failure;
pub(crate) use wallet::failure;
pub(crate) use wallet::watch_wallet;

/// Has the door treat the device as offline, in tests.
#[cfg(test)]
pub(crate) fn wallet_test_offline(offline: bool) {
	wallet::TEST_OFFLINE.set(offline);
}

/// The test id of the drop overlay.
pub(crate) const OVERLAY: &str = "intake-overlay";

/// The door's state for the session: what is held over the window, and
/// what the door is offering to do with a file that arrived.
#[derive(Clone)]
pub(crate) struct Door {
	drag: ArcRwSignal<Drag>,
	offer: ArcRwSignal<Option<Offer>>,
}

impl Default for Door {
	fn default() -> Self {
		Self {
			drag: ArcRwSignal::new(Drag::Away),
			offer: ArcRwSignal::new(None),
		}
	}
}

/// What the window shows while a file is dragged over it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
	not(all(target_arch = "wasm32", any(feature = "web", feature = "macos"))),
	allow(dead_code)
)]
pub(crate) enum Drag {
	Away,
	/// Files are over the window.
	Over,
	/// A dropped file is being read, which is usually too quick to see.
	Reading(String),
}

impl Door {
	#[cfg(any(test, feature = "ios", feature = "android"))]
	pub(crate) fn has_unfinished_work(&self) -> bool {
		self.drag.with_untracked(|drag| *drag != Drag::Away)
			|| self.offer.with_untracked(Option::is_some)
	}

	/// Forgets everything, as when someone else signs in.
	pub(crate) fn clear(&self) {
		self.set_drag(Drag::Away);
		self.offer.set(None);
	}

	pub(crate) fn set_drag(&self, drag: Drag) {
		if self.drag.with_untracked(|current| *current != drag) {
			self.drag.set(drag);
		}
	}

	/// Closes the door and gives back the focus it was opened from.
	fn close(&self) {
		let opener = self
			.offer
			.with_untracked(|offer| offer.as_ref().and_then(|offer| offer.opener));
		self.offer.set(None);
		if let Some(opener) = opener {
			opener.request();
		}
	}

	fn change(&self, change: impl FnOnce(&mut Offer)) {
		self.offer.update(|offer| {
			if let Some(offer) = offer {
				change(offer);
			}
		});
	}

	#[cfg(test)]
	pub(crate) fn offer(&self) -> Option<Offer> {
		self.offer.get_untracked()
	}
}

impl crate::services::session::SessionSlot for Door {
	fn on_sign_out(&self) {
		self.clear();
	}

	fn on_accept(&self, _switched: bool, _reauthenticated: bool) {
		self.clear();
	}
}

impl Session {
	/// The file door: a file held over the window, and what it offers.
	pub(crate) fn door(&self) -> Door {
		self.slot()
	}
}

/// What the door is showing: one file, what it is, and what can be done
/// with it in the budget it arrived in.
#[derive(Clone)]
pub(crate) struct Offer {
	generation: u64,
	entity_id: String,
	/// The file's name, or what arrived when it has none.
	pub(crate) title: String,
	pub(crate) found: Found,
	/// Further files dropped at the same time, which the door leaves out.
	pub(crate) left_out: usize,
	/// Whether the person chose the second of two readings.
	pub(crate) other: bool,
	/// The account a CSV goes into, once the person chose one.
	pub(crate) target: Option<Target>,
	/// Ledger currency for a statement read by Jot.
	statement_currency: Option<&'static str>,
	pub(crate) choosing_account: bool,
	opener: Option<FocusRequest>,
	preview: Option<SelectedFile>,
	pub(crate) wallet: wallet::WalletDoor,
	/// What the model could read, when the device cannot: a statement PDF,
	/// a photo or screenshot, or pasted text.
	pub(crate) material: Option<Material>,
}

impl Offer {
	pub(crate) fn new(title: impl Into<String>, found: Found) -> Self {
		Self {
			generation: 0,
			entity_id: String::new(),
			title: title.into(),
			found,
			left_out: 0,
			other: false,
			target: None,
			statement_currency: None,
			choosing_account: false,
			opener: None,
			preview: None,
			wallet: wallet::WalletDoor::default(),
			material: None,
		}
	}

	/// The reading the door is acting on.
	pub(crate) fn reading(&self) -> Option<&Reading> {
		match &self.found {
			Found::Ready(Recognition::One(reading)) => Some(reading),
			Found::Ready(Recognition::Either(first, second)) => {
				Some(if self.other { second } else { first })
			}
			_ => None,
		}
	}
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Found {
	/// Opened from the Add control on a phone: the camera or a file.
	Choosing,
	/// Opened from "Watch a wallet": the address field, before Look it up.
	Typing,
	Ready(Recognition),
	/// The picker or camera could not give a file.
	Failed(&'static str),
}

/// Where a bank CSV goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
	Account(String),
	New,
}

/// An account a CSV can be imported into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Destination {
	pub(crate) id: String,
	pub(crate) name: String,
	pub(crate) currency: String,
}

/// What the budget a file arrived in can do with it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Place {
	/// Whether the budget keeps books, which is where receipts go.
	pub(crate) books: bool,
	/// Whether originals can be kept in this budget's receipt inbox.
	pub(crate) personal: bool,
	/// The accounts a CSV can go into, or `None` while they load.
	pub(crate) accounts: Option<Vec<Destination>>,
	/// The account whose register is open.
	pub(crate) open_account: Option<String>,
	/// Whether this host can take a photo.
	pub(crate) camera: bool,
	/// The budget's watched wallets' accounts.
	pub(crate) wallets: Vec<Destination>,
}

impl Place {
	pub(crate) fn new(
		entity: Option<&Entity>,
		accounts: &AccountsState,
		route: &Route,
		entity_id: &str,
	) -> Self {
		let wallets = match accounts {
			AccountsState::Ready(accounts) => {
				accounts
					.iter()
					.filter(|account| register::is_watched_wallet(account))
					.filter_map(|account| {
						Some(Destination {
							id: account.id.clone()?,
							name: account.name.clone(),
							currency: account.currency_code.clone(),
						})
					})
					.collect()
			}
			_ => Vec::new(),
		};
		let accounts = match accounts {
			AccountsState::Ready(accounts) => {
				Some(
					accounts
						.iter()
						.filter(|account| register::is_writable(account, entity_id))
						.filter_map(|account| {
							Some(Destination {
								id: account.id.clone()?,
								name: account.name.clone(),
								currency: account.currency_code.clone(),
							})
						})
						.collect(),
				)
			}
			_ => None,
		};
		Self {
			books: entity.is_some_and(books_available),
			personal: entity
				.is_some_and(crate::components::budget_navigation::receipt_inbox_available),
			accounts,
			open_account: match route {
				Route::Accounts(route) => route.initial_account_id.clone(),
				_ => None,
			},
			camera: receipt_entry::can_take_photo(),
			wallets,
		}
	}
}

/// Where a CSV goes when the person has not chosen: the open register's
/// account, else the only account, else a new one when there are none.
/// With several and none open, the person is asked.
pub(crate) fn default_target(place: &Place) -> Option<Target> {
	let accounts = place.accounts.as_ref()?;
	if let Some(open) = &place.open_account
		&& accounts.iter().any(|account| &account.id == open)
	{
		return Some(Target::Account(open.clone()));
	}
	match accounts.as_slice() {
		[] => Some(Target::New),
		[only] => Some(Target::Account(only.id.clone())),
		_ => None,
	}
}

/// What the door says and offers for one file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Plan {
	pub(crate) sentence: String,
	pub(crate) primary: Option<Step>,
	pub(crate) secondary: Option<Step>,
	/// A quiet way elsewhere, under the actions.
	pub(crate) also: Option<Step>,
	/// Whether the account choice shows.
	pub(crate) accounts: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Step {
	pub(crate) label: String,
	pub(crate) act: Act,
}

impl Step {
	fn new(label: impl Into<String>, act: Act) -> Self {
		Self {
			label: label.into(),
			act,
		}
	}
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
	/// Opens the import review of the CSV, or with `review` false the
	/// import's column matching first.
	Csv {
		target: Target,
		review: bool,
	},
	/// Opens the receipt review with the file chosen.
	Receipt,
	/// Keeps the chosen original in the budget's inbox before reading it.
	SaveReceipt,
	/// Opens Add transaction.
	ByHand,
	/// Takes the other of two readings.
	Switch,
	/// Shows or hides the account choice.
	ChooseAccount,
	PickFile,
	TakePhoto,
	/// Waits for the person to choose an account.
	NeedsAccount,
	/// Opens the door to type a wallet address.
	WatchWallet,
	/// Looks up the wallet address, again after a failure.
	LookUp,
	/// Waits for an address to be typed.
	NeedsAddress,
	/// Watches the wallet as an off-budget account.
	Watch,
	/// Opens the account of a wallet the budget already watches.
	Open(String),
	/// Something is under way.
	Busy,
	/// Reads it with the model, in Jot.
	Read,
}

/// What the door says and offers for `offer` in `place`.
pub(crate) fn plan(offer: &Offer, place: &Place) -> Plan {
	if let Some(plan) = wallet::plan(offer, place) {
		return plan;
	}
	let pick = || Step::new("Choose another file", Act::PickFile);
	let says = |sentence: String, primary: Option<Step>| {
		Plan {
			sentence,
			primary,
			secondary: None,
			also: None,
			accounts: false,
		}
	};
	let recognition = match &offer.found {
		Found::Choosing => {
			let file = Step::new("Choose a file", Act::PickFile);
			return Plan {
				sentence: "Add a bank CSV, or a receipt as a photo or PDF.".into(),
				primary: Some(if place.camera {
					Step::new("Take a photo", Act::TakePhoto)
				} else {
					file.clone()
				}),
				secondary: place.camera.then_some(file),
				also: Some(Step::new(wallet::TITLE, Act::WatchWallet)),
				accounts: false,
			};
		}
		Found::Failed(message) => return says((*message).into(), Some(pick())),
		// Typing is a wallet's, which the wallet plan above answered.
		Found::Typing => return says(wallet::PROMPT.into(), None),
		Found::Ready(recognition) => recognition,
	};
	let read = || Step::new(En.jot_read_offer(), Act::Read);
	let readable = offer.material.is_some();
	let Some(reading) = offer.reading() else {
		if readable && matches!(recognition, Recognition::Unusable(Unusable::Text)) {
			return says(En.door_read_text().into(), Some(read()));
		}
		return says(sentence(recognition), Some(pick()));
	};
	let switch = match recognition {
		Recognition::Either(first, second) => {
			let to = if offer.other { first } else { second };
			Some(Step::new(switch_label(to), Act::Switch))
		}
		_ => None,
	};
	// Until the person picks one of two readings, the door names both.
	let unsure = matches!(recognition, Recognition::Either(..)) && !offer.other;
	let said = if unsure {
		sentence(recognition)
	} else {
		sentence(&Recognition::One(reading.clone()))
	};
	match reading {
		Reading::Statement(statement) => {
			if let Some(currency) = offer.statement_currency
				&& place.accounts.as_ref().is_some_and(Vec::is_empty)
			{
				return says(En.jot_no_account(currency), None);
			}

			let target = offer.target.clone().or_else(|| default_target(place));
			let primary = match &target {
				Some(target) => {
					Step::new(
						format!("Review and add to {}", target_name(target, place)),
						Act::Csv {
							target: target.clone(),
							review: statement.shape.named,
						},
					)
				}
				None => Step::new("Review and add", Act::NeedsAccount),
			};
			let choosing = offer.choosing_account || target.is_none();
			let others = place.accounts.as_ref().is_some_and(|accounts| {
				accounts.len() > usize::from(offer.statement_currency.is_some())
			});
			Plan {
				sentence: said,
				primary: Some(primary),
				secondary: (!choosing && others)
					.then(|| Step::new("Choose another account", Act::ChooseAccount)),
				also: None,
				accounts: choosing,
			}
		}
		Reading::Receipt(_) if place.books => {
			Plan {
				sentence: said,
				primary: Some(Step::new("Review and add to Books", Act::Receipt)),
				secondary: switch,
				also: None,
				accounts: false,
			}
		}
		Reading::Receipt(_) if place.personal => {
			Plan {
				sentence: if unsure {
					said
				} else {
					En.receipt_save_offer().into()
				},
				primary: Some(Step::new(En.receipt_save(), Act::SaveReceipt)),
				secondary: switch,
				also: Some(Step::new(En.jot_add_it_by_hand(), Act::ByHand)),
				accounts: false,
			}
		}
		Reading::Receipt(_) => {
			let by_hand = Step::new("Add the spending by hand", Act::ByHand);
			let (primary, secondary) = if readable {
				(read(), switch.or(Some(by_hand)))
			} else {
				(by_hand, switch)
			};
			Plan {
				sentence: said,
				primary: Some(primary),
				secondary,
				also: None,
				accounts: false,
			}
		}
		Reading::NotYet(not_yet @ (NotYet::StatementPdf | NotYet::Screenshot)) if readable => {
			let also = (place.personal && switch.is_none())
				.then(|| Step::new(En.receipt_save(), Act::SaveReceipt));
			Plan {
				sentence: if unsure {
					said
				} else if *not_yet == NotYet::StatementPdf {
					En.door_read_statement().into()
				} else {
					En.door_read_screenshot().into()
				},
				primary: Some(read()),
				secondary: switch.or_else(|| Some(pick())),
				also,
				accounts: false,
			}
		}
		Reading::NotYet(_) => {
			Plan {
				sentence: said,
				primary: Some(pick()),
				secondary: switch,
				also: None,
				accounts: false,
			}
		}
		// The wallet plan above answered.
		Reading::Wallet(_) => says(said, None),
	}
}

fn switch_label(reading: &Reading) -> &'static str {
	use crate::services::intake::NotYet;
	match reading {
		Reading::Receipt(_) => "It's a receipt",
		Reading::NotYet(NotYet::StatementPdf) => "It's a bank statement",
		Reading::NotYet(NotYet::Screenshot) => "It's a list of transactions",
		Reading::Wallet(_) => "It's a wallet address",
		Reading::Statement(_) | Reading::NotYet(_) => "It's something else",
	}
}

fn target_name(target: &Target, place: &Place) -> String {
	match target {
		Target::New => "a new account".into(),
		Target::Account(id) => {
			place
				.accounts
				.iter()
				.flatten()
				.find(|account| &account.id == id)
				.map_or_else(|| "this account".into(), |account| account.name.clone())
		}
	}
}

/// The budget the person is in, if they are signed in and in one.
fn budget_here(session: &Session, navigation: &Navigation) -> Option<String> {
	if !session.is_signed_in() {
		return None;
	}
	crate::navigation::entity_id(&navigation.current())
}

/// Takes what arrived: hands it to a screen waiting for that kind of file,
/// or opens the door with what it is. Outside a budget nothing happens; the
/// overlay already said why.
pub(crate) fn arrive(
	session: &Session,
	navigation: &Navigation,
	incoming: Incoming,
	left_out: usize,
	opener: Option<FocusRequest>,
) {
	let door = session.door();
	door.set_drag(Drag::Away);
	let Some(entity_id) = budget_here(session, navigation) else {
		return;
	};
	let recognition = recognise(&incoming);
	if left_out == 0 && hand_to_waiting(&recognition) {
		door.offer.set(None);
		return;
	}
	let title = match &incoming {
		Incoming::File(file) if !file.name.trim().is_empty() => file.name.trim().to_owned(),
		Incoming::File(_) => "A file".into(),
		Incoming::Text(_) if matches!(recognition, Recognition::One(Reading::Wallet(_))) => {
			wallet::TITLE.into()
		}
		Incoming::Text(_) => "Pasted text".into(),
	};
	let preview = match recognition.likely() {
		Some(Reading::Receipt(receipt)) => SelectedFile::from_receipt(receipt).ok(),
		_ => None,
	};
	// A file that replaces another in the open door keeps where the door
	// was opened from.
	let opener = opener.or_else(|| {
		door.offer
			.with_untracked(|offer| offer.as_ref().and_then(|offer| offer.opener))
	});
	let material = material(&incoming, &recognition);
	door.offer.set(Some(Offer {
		generation: session.generation(),
		entity_id,
		left_out,
		opener,
		preview,
		material,
		..Offer::new(title, Found::Ready(recognition))
	}));
	wallet::look_up(&door, session, navigation);
}

/// A statement read by Jot needs an account in its ledger currency, even
/// when another import sheet is already open.
pub(crate) fn review_statement(
	session: &Session,
	navigation: &Navigation,
	csv: String,
	currency: &'static str,
	opener: Option<FocusRequest>,
) {
	let Some(entity_id) = budget_here(session, navigation) else {
		return;
	};
	let recognition @ Recognition::One(Reading::Statement(_)) = recognise(&Incoming::Text(csv))
	else {
		return;
	};
	session.door().offer.set(Some(Offer {
		generation: session.generation(),
		entity_id,
		statement_currency: Some(currency),
		opener,
		..Offer::new(En.jot_read_statement_name(), Found::Ready(recognition))
	}));
}

/// Shows that a dropped file is being read, which ends when it arrives.
#[cfg_attr(
	not(all(target_arch = "wasm32", any(feature = "web", feature = "macos"))),
	allow(dead_code)
)]
pub(crate) fn reading(session: &Session, name: &str) {
	session.door().set_drag(Drag::Reading(name.to_owned()));
}

/// Opens the door from the Add control. On a phone it offers the camera
/// and the file picker; elsewhere it goes straight to the picker.
pub(crate) fn add_from_file(session: &Session, navigation: &Navigation, opener: FocusRequest) {
	if crate::navigation::table_width() {
		pick(session, navigation, Source::File, Some(opener));
		return;
	}
	let Some(entity_id) = budget_here(session, navigation) else {
		return;
	};
	session.door().offer.set(Some(Offer {
		generation: session.generation(),
		entity_id,
		opener: Some(opener),
		..Offer::new("Add from a file or photo", Found::Choosing)
	}));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
	File,
	Camera,
}

#[cfg(test)]
thread_local! {
	/// What the next pick gives, in tests.
	pub(crate) static TEST_PICKED: RefCell<Option<Result<Option<Incoming>, &'static str>>> =
		const { RefCell::new(None) };
}

/// Asks the host for a file or a photo, then takes it as a drop. The
/// picker opens before this returns, as a browser requires.
pub(crate) fn pick(
	session: &Session,
	navigation: &Navigation,
	source: Source,
	opener: Option<FocusRequest>,
) {
	let Some(entity_id) = budget_here(session, navigation) else {
		return;
	};
	let generation = session.generation();
	let picked = pick_source(source);
	let session = session.clone();
	let navigation = navigation.clone();
	tasks::spawn(async move {
		let picked = picked.await;
		if session.generation() != generation
			|| budget_here(&session, &navigation).as_deref() != Some(&entity_id)
		{
			return;
		}
		match picked {
			Ok(Some(incoming)) => arrive(&session, &navigation, incoming, 0, opener),
			// Cancelling leaves the door as it was.
			Ok(None) => {}
			Err(message) => {
				session.door().offer.set(Some(Offer {
					generation,
					entity_id,
					opener,
					..Offer::new("Add from a file or photo", Found::Failed(message))
				}));
			}
		}
	});
}

/// Begins the same picker for Jot's explicit receipt capture.
pub(crate) fn pick_source(
	source: Source,
) -> impl Future<Output = Result<Option<Incoming>, &'static str>> {
	sources::pick(source)
}

mod sources {
	use super::*;

	pub(super) fn pick(
		source: Source,
	) -> impl Future<Output = Result<Option<Incoming>, &'static str>> {
		#[cfg(all(target_arch = "wasm32", feature = "web"))]
		let started = match source {
			Source::File => Some(super::browser::pick_file()),
			Source::Camera => None,
		};
		let photo = matches!(source, Source::Camera).then(receipt_entry::take_photo);
		async move {
			#[cfg(test)]
			if let Some(picked) = TEST_PICKED.with(|picked| picked.borrow_mut().take()) {
				return picked;
			}
			if let Some(photo) = photo {
				return photo
					.await
					.map(|selected| selected.map(SelectedFile::into_incoming));
			}
			#[cfg(all(target_arch = "wasm32", feature = "web"))]
			if let Some(started) = started {
				return started.await;
			}
			#[cfg(all(
				target_arch = "wasm32",
				feature = "native",
				any(feature = "ios", feature = "android"),
				not(feature = "web")
			))]
			{
				return crate::receipt_entry::pick_file_for_intake().await;
			}
			#[cfg(all(
				target_arch = "wasm32",
				feature = "native",
				not(any(feature = "ios", feature = "android")),
				not(feature = "web")
			))]
			{
				use leptoskit_bridge::Error;
				use leptoskit_plugin_document_picker::Options;
				let options = Options::new(leptoskit_plugin_document_picker::MAX_BYTES)
					.expect("the document picker's own limit is valid");
				return match leptoskit_plugin_document_picker::pick(options).await {
					Ok(document) => {
						Ok(Some(Incoming::File(
							crate::services::intake::IncomingFile {
								name: document.name,
								mime: document.mime_type,
								size: document.bytes.len() as u64,
								bytes: Some(std::sync::Arc::new(document.bytes.to_vec())),
								staged: None,
								receipt_qr_codes: Default::default(),
							},
						)))
					}
					Err(Error::Cancelled) => Ok(None),
					Err(Error::TooLarge) => {
						Err("This file is over 4 MB, the most this picker can read.")
					}
					Err(Error::PermissionDenied) => {
						Err("Access was blocked. Check permissions or choose a file.")
					}
					Err(_) => Err("Could not open the file. Try again or choose a different one."),
				};
			}
			#[allow(unreachable_code)]
			Err("Choosing a file is unavailable here.")
		}
	}
}

/// A screen asking for one kind of file.
enum Taker {
	Statement(Rc<dyn Fn(Statement)>),
	Receipt(Rc<dyn Fn(Receipt)>),
}

struct Waiting {
	line: String,
	here: Rc<dyn Fn() -> bool>,
	take: Taker,
}

thread_local! {
	static WAITING: RefCell<Option<Waiting>> = const { RefCell::new(None) };
}

fn wait(line: String, here: impl Fn() -> bool + 'static, take: Taker) {
	WAITING.set(Some(Waiting {
		line,
		here: Rc::new(here),
		take,
	}));
}

/// Marks the screen being built as asking for a bank CSV while `here`
/// holds: one dropped or pasted then goes to `take`, and the overlay says
/// `line`.
pub(crate) fn wait_for_statement(
	line: String,
	here: impl Fn() -> bool + 'static,
	take: impl Fn(Statement) + 'static,
) {
	wait(line, here, Taker::Statement(Rc::new(take)));
}

/// As [`wait_for_statement`], for a receipt.
pub(crate) fn wait_for_receipt(
	line: String,
	here: impl Fn() -> bool + 'static,
	take: impl Fn(Receipt) + 'static,
) {
	wait(line, here, Taker::Receipt(Rc::new(take)));
}

/// What the screen in front is asking for, if it is.
fn waiting_line() -> Option<String> {
	WAITING.with_borrow(|waiting| {
		waiting
			.as_ref()
			.filter(|waiting| (waiting.here)())
			.map(|waiting| waiting.line.clone())
	})
}

/// Gives `recognition` to the screen in front when it is asking for that
/// kind of file.
fn hand_to_waiting(recognition: &Recognition) -> bool {
	let taker = WAITING.with_borrow(|waiting| {
		let waiting = waiting.as_ref().filter(|waiting| (waiting.here)())?;
		Some(match &waiting.take {
			Taker::Statement(take) => Taker::Statement(take.clone()),
			Taker::Receipt(take) => Taker::Receipt(take.clone()),
		})
	});
	match (taker, recognition) {
		(Some(Taker::Statement(take)), Recognition::One(Reading::Statement(statement))) => {
			take(statement.clone());
			true
		}
		(Some(Taker::Receipt(take)), recognition) => {
			let Some(Reading::Receipt(receipt)) = recognition.likely() else {
				return false;
			};
			take(receipt.clone());
			true
		}
		_ => false,
	}
}

/// The line the overlay shows while files are held over the window.
fn drop_line(session: &Session, navigation: &Navigation) -> String {
	if !session.is_signed_in() {
		return "Sign in to add files".into();
	}
	let Some(entity_id) = crate::navigation::entity_id(&navigation.current()) else {
		return "Open a budget to add files".into();
	};
	if let Some(line) = waiting_line() {
		return line;
	}
	match session.budget_entity(&entity_id) {
		Some(entity) => format!("Drop to add it to {}", entity.name),
		None => "Drop to add it to this budget".into(),
	}
}

/// The calm, drawn drop state over the whole window, shown while files are
/// held over it. It appears and goes once per drag, however many elements
/// the files cross.
pub(crate) fn overlay(session: &Session, navigation: &Navigation) -> Option<Element> {
	let line = match session.door().drag.get() {
		Drag::Away => return None,
		Drag::Reading(name) => format!("Reading {name}…"),
		Drag::Over => drop_line(session, navigation),
	};
	Some(overlay_view(&line))
}

fn overlay_view(line: &str) -> Element {
	// The frame is drawn near the window's proportions, so the hand-drawn
	// wobble stretches evenly when it covers it.
	let canvas = if crate::navigation::table_width() {
		Canvas::new(480.0, 300.0)
	} else {
		Canvas::new(220.0, 400.0)
	};
	let frame = Ink::outline(InkShape::Rectangle, canvas, 23, OPENBUDGET).outlined(BALLPOINT);
	View()
		.test_id(OVERLAY)
		.class("absolute inset-0 p-3")
		.class(tone_class("bg", DROP_WASH))
		.child(
			View()
				.class("relative h-full w-full items-center justify-center gap-3 p-6")
				.child(layer(&frame.drawing()))
				.child(
					// An opaque plate keeps the faded page from reading
					// through, or running into, the line.
					View()
						.class("max-w-full items-center gap-3 rounded-3xl px-10 py-8")
						.class(crate::theme::BG_PAPER)
						.child(Icon::Import.draw("size-10", BALLPOINT).aria_hidden(true))
						.child(
							Text(line.to_owned())
								.role(Role::Status)
								.class(DISPLAY)
								.class("text-center text-2xl")
								.class(crate::theme::TEXT_INK),
						),
				),
		)
}

/// The door's panel, when it has something to show in this budget.
pub(crate) fn panel(
	session: &Session,
	navigation: &Navigation,
	entity_id: &str,
	mut place: Place,
) -> Option<Element> {
	let door = session.door();
	let offer = door.offer.get()?;
	if offer.generation != session.generation() || offer.entity_id != entity_id {
		// A door left open in another budget or session closes quietly.
		door.offer.update_untracked(|offer| *offer = None);
		return None;
	}
	let accounts = BudgetAccounts::for_budget(session, entity_id);
	if let Some(currency) = offer.statement_currency
		&& let Some(accounts) = &mut place.accounts
	{
		accounts.retain(|account| account.currency == currency);
	}

	let is_wallet =
		matches!(offer.reading(), Some(Reading::Wallet(_))) || offer.wallet.typed.is_some();
	if (matches!(offer.reading(), Some(Reading::Statement(_))) && place.accounts.is_none())
		|| is_wallet
	{
		accounts.ensure(session, navigation, entity_id);
	}
	let plan = plan(&offer, &place);
	let (field, watching) = wallet::parts(&door, session, navigation, &offer, &place, accounts);
	let icon = if is_wallet {
		Icon::Wallet
	} else {
		Icon::Import
	};
	let closing = door.clone();
	let header = View()
		.class("flex-row items-center gap-3")
		.child(icon.draw("size-6 shrink-0", BALLPOINT).aria_hidden(true))
		.child(
			Heading(2, offer.title.clone())
				.test_id("intake-title")
				.class(DISPLAY)
				.class("min-w-0 flex-1 text-xl")
				.class("truncate"),
		)
		.child(ledger_layout::icon_button("Close", Icon::Close).on_press(move || closing.close()));
	let mut body = View()
		.class("gap-3")
		.child(header)
		.children(field)
		.children(preview(&offer))
		.children(
			offer
				.material
				.as_ref()
				.filter(|material| material.has_receipt_codes())
				.map(|_| Text(En.jot_receipt_qr_detected()).class("text-sm")),
		)
		.child(
			if matches!(plan.primary, Some(Step { act: Act::Busy, .. }))
				|| (is_wallet
					&& matches!(offer.wallet.lookup, wallet::Lookup::Looking)
					&& matches!(offer.reading(), Some(Reading::Wallet(address)) if address.chain.has_reader()))
			{
				// Something is under way: the line says so with a moving pen.
				calm::status(plan.sentence.clone()).test_id("intake-sentence")
			} else {
				Status(plan.sentence.clone())
					.test_id("intake-sentence")
					.class("text-base")
			},
		)
		.children(watching);
	if offer.left_out > 0 {
		let files = if offer.left_out == 1 { "file" } else { "files" };
		body = body.child(
			Text(format!(
				"{} other {files} left out. Add them one at a time.",
				offer.left_out
			))
			.class("text-sm")
			.class(crate::theme::TEXT_INK_3),
		);
	}
	if plan.accounts {
		body = body.child(account_choice(&door, &offer, &place));
	}
	let run = |act: Act| {
		let door = door.clone();
		let session = session.clone();
		let navigation = navigation.clone();
		let offer = offer.clone();
		let place = place.clone();
		move || {
			run(
				&door,
				&session,
				&navigation,
				&offer,
				&place,
				accounts,
				act.clone(),
			)
		}
	};
	let primary = plan.primary.clone().map(|step| {
		match step.act {
			Act::NeedsAccount => {
				calm::primary_with_reason(
					SketchPrimary(step.label).enabled(false),
					Some("Choose an account first.".into()),
				)
			}
			Act::NeedsAddress => {
				SketchPrimary(step.label).unavailable(Some("Paste or type an address first."))
			}
			Act::Busy => SketchPrimary(step.label).unavailable(Some("Watching this wallet now.")),
			act => SketchPrimary(step.label).on_press(run(act)),
		}
	});
	let secondary = plan
		.secondary
		.clone()
		.map(|step| calm::action(step.label).on_press(run(step.act)));
	let also = plan.also.clone().map(|step| {
		let icon = match step.act {
			Act::SaveReceipt => Icon::Paperclip,
			Act::ByHand => Icon::Pen,
			_ => Icon::Wallet,
		};
		ledger_layout::quiet_action(&step.label, icon).on_press(run(step.act))
	});
	let footer = (primary.is_some() || secondary.is_some() || also.is_some()).then(|| {
		View()
			.class("gap-1")
			.children(primary)
			.children(secondary)
			.children(also)
	});
	let mut parts = ledger_layout::Parts::titled(body);
	if let Some(footer) = footer {
		parts = parts.footer(footer);
	}
	let closing = door.clone();
	Some(ledger_layout::sheet(
		&format!("{}: {}", offer.title, plan.sentence),
		"intake",
		ledger_layout::Form::Dialog,
		parts,
		move || closing.close(),
	))
}

/// A small look at what arrived, where that is cheap: a CSV's first rows,
/// or a receipt photo.
fn preview(offer: &Offer) -> Option<Element> {
	match offer.reading()? {
		Reading::Statement(statement) => {
			let rows = statement.shape.sample.iter().map(|row| {
				Text(row.join("  ·  "))
					.class("text-sm")
					.class("truncate")
					.class(crate::theme::TEXT_INK_2)
			});
			Some(
				View()
					.test_id("intake-preview")
					.aria_hidden(true)
					.class("gap-1 rounded-lg px-3 py-2")
					.class(crate::theme::BG_MIST)
					.children(rows),
			)
		}
		Reading::Receipt(_) => {
			let source = offer.preview.as_ref()?.preview()?;
			Some(
				Image(source.to_owned())
					.test_id("intake-preview")
					.aria_label("The receipt")
					.class("h-40 w-full rounded-lg"),
			)
		}
		Reading::NotYet(_) => None,
		Reading::Wallet(address) => Some(wallet::address_preview(address)),
	}
}

fn account_choice(door: &Door, offer: &Offer, place: &Place) -> Element {
	let Some(accounts) = &place.accounts else {
		return calm::status("Loading accounts…");
	};
	let chosen = offer.target.clone().or_else(|| {
		offer
			.choosing_account
			.then(|| default_target(place))
			.flatten()
	});
	let choose = |target: Target| {
		let door = door.clone();
		move || {
			door.change(|offer| {
				offer.target = Some(target.clone());
				offer.choosing_account = false;
			});
		}
	};
	let accounts = accounts.iter().map(|account| {
		let target = Target::Account(account.id.clone());
		calm_forms::choice_detail(
			&account.name,
			&account.currency,
			chosen.as_ref() == Some(&target),
		)
		.on_press(choose(target))
	});
	let new = (offer.statement_currency.is_none()).then(|| {
		calm_forms::choice("A new account", chosen == Some(Target::New))
			.on_press(choose(Target::New))
	});
	calm_forms::choice_group("Add to", accounts.chain(new))
}

/// Does what the person chose.
fn run(
	door: &Door,
	session: &Session,
	navigation: &Navigation,
	offer: &Offer,
	place: &Place,
	accounts: BudgetAccounts,
	act: Act,
) {
	let entity_id = &offer.entity_id;
	let open_account = place.open_account.clone();
	match act {
		Act::Csv { target, review } => {
			let Some(Reading::Statement(statement)) = offer.reading() else {
				return;
			};
			session
				.register_memory()
				.hand_over_csv(entity_id, statement.csv.to_string(), review);
			door.offer.set(None);
			navigation.navigate(match target {
				Target::Account(id) => {
					Accounts::for_account(entity_id, Some(id)).with_sheet("import")
				}
				Target::New => Accounts::new(entity_id).with_sheet("new-account"),
			});
		}
		Act::Receipt => {
			let Some(Reading::Receipt(receipt)) = offer.reading() else {
				return;
			};
			door.offer.set(None);
			receipt_entry::hand_over(navigation, entity_id, offer.generation, receipt.clone());
		}
		Act::SaveReceipt => {
			let Some(file) = offer.preview.clone() else {
				return;
			};
			if !place.personal
				|| offer.generation != session.generation()
				|| budget_here(session, navigation).as_deref() != Some(entity_id)
			{
				return;
			}
			// Only the offer holding this pick can start the upload. A stale
			// press after the door closes or another pick arrives has no effect.
			let chosen = door
				.offer
				.try_update(|current| {
					current
						.take_if(|current| {
							current
								.preview
								.as_ref()
								.is_some_and(|picked| picked.same_choice(&file))
						})
						.is_some()
				})
				.unwrap_or(false);
			if chosen {
				crate::components::jot::save_file(session, navigation, file, offer.opener);
			}
		}
		Act::ByHand => {
			door.offer.set(None);
			navigation.navigate(Accounts::for_account(entity_id, open_account).with_sheet("add"));
		}
		Act::Switch => door.change(|offer| offer.other = !offer.other),
		Act::ChooseAccount => {
			door.change(|offer| offer.choosing_account = !offer.choosing_account);
		}
		Act::PickFile => pick(session, navigation, Source::File, None),
		Act::TakePhoto => pick(session, navigation, Source::Camera, None),
		Act::WatchWallet => {
			let opener = offer.opener;
			watch_wallet(session, navigation, opener);
		}
		Act::LookUp if offer.wallet.typed.is_some() && address_typed_changed(offer) => {
			wallet::submit(door, session, navigation);
		}
		Act::LookUp => wallet::look_up(door, session, navigation),
		Act::Watch => wallet::watch(door, session, navigation, place, accounts),
		Act::Open(account_id) => {
			door.offer.set(None);
			navigation.navigate(Accounts::for_account(entity_id, Some(account_id)));
		}
		Act::Read => {
			let Some(material) = offer.material.clone() else {
				return;
			};
			door.offer.set(None);
			crate::components::jot::read(session, navigation, material, offer.opener);
		}
		Act::NeedsAccount | Act::NeedsAddress | Act::Busy => {}
	}
}

/// What the model could read in what arrived, when the device cannot read
/// it: a PDF, a PNG or a JPEG within the reader's limit, or pasted text
/// that is not a CSV or an address.
fn material(incoming: &Incoming, recognition: &Recognition) -> Option<Material> {
	match incoming {
		Incoming::File(file) => {
			let bytes = file.bytes.clone()?;
			if bytes.len() > openbudget_reader_client::MAX_FILE_BYTES {
				return None;
			}
			let mime = if bytes.starts_with(b"%PDF-") {
				MediaType::Pdf
			} else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
				MediaType::Png
			} else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
				MediaType::Jpeg
			} else {
				return None;
			};
			Some(Material::File {
				name: file.name.clone(),
				mime,
				bytes,
				receipt_qr_codes: if mime == MediaType::Jpeg {
					file.receipt_qr_codes.clone()
				} else {
					Default::default()
				},
				back: None,
			})
		}
		Incoming::Text(text) if matches!(recognition, Recognition::Unusable(Unusable::Text)) => {
			Some(Material::Text(text.trim().to_owned()))
		}
		Incoming::Text(_) => None,
	}
}

/// Whether the typed address still needs checking: it was edited since the
/// last Look it up, or that one found it was not an address.
fn address_typed_changed(offer: &Offer) -> bool {
	!matches!(offer.reading(), Some(Reading::Wallet(_)))
}
