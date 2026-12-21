//! The kept documents linked to one transaction or account, each with a
//! way to open its original. Shown in the register's transaction details
//! and under an account's header; the Documents screen is where links are
//! made and removed.
//!
//! The section reads on its own: while it loads, or when nothing is linked,
//! it shows nothing, and when its read fails it says so beside a retry
//! without touching the rest of the screen.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::receipt::InboxReceipt;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calendar::date_label;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::receipt_entry::open_link;
use crate::remember_keyed;
use crate::services::display;
use crate::services::entity_date_at;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::DISPLAY;
use crate::theme::INK_2;

/// What the documents are linked to.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) enum Owner {
	Transaction(String),
	Account(String),
}

#[derive(Clone, Default)]
enum Fetch {
	#[default]
	Pending,
	Ready(Vec<InboxReceipt>),
	Failed,
}

#[derive(Clone, Default)]
struct Linked {
	list: Fetch,
	/// The document whose original is being fetched.
	opening: Option<String>,
	/// The document whose original could not be opened.
	failed: Option<String>,
}

/// The section for `owner` in `entity_id`, or nothing while it loads and
/// when no document is linked.
pub(crate) fn section(session: &Session, entity_id: &str, owner: Owner) -> Option<Element> {
	let key = ("linked-documents", session.generation(), entity_id, &owner);
	let state = remember_keyed(&key, Linked::default);
	let first = (session.clone(), entity_id.to_owned(), owner.clone());
	// Read again when another device or member links or removes a document.
	let books = crate::services::live::stamp(entity_id, crate::services::live::Area::Books);
	remember_keyed(&("load", &key, books), move || {
		let (session, entity_id, owner) = first;
		load(session, entity_id, owner, state);
		true
	});
	let linked = state.get();
	let zone = session
		.budget_entity(entity_id)
		.map(|entity| entity.time_zone)
		.unwrap_or_else(|| "UTC".to_owned());
	let heading = Heading(3, En.linked_documents_title())
		.class(DISPLAY)
		.class("text-lg");
	match &linked.list {
		Fetch::Pending => None,
		Fetch::Ready(documents) if documents.is_empty() => None,
		Fetch::Failed => {
			let (session, entity_id) = (session.clone(), entity_id.to_owned());
			Some(
				View()
					.test_id("linked-documents")
					.class("gap-1")
					.child(heading)
					.child(calm::error_retry(
						match owner {
							Owner::Transaction(_) => En.linked_documents_transaction_failed(),
							Owner::Account(_) => En.linked_documents_account_failed(),
						},
						move || {
							state.update(|linked| linked.list = Fetch::Pending);
							load(session.clone(), entity_id.clone(), owner.clone(), state);
						},
					)),
			)
		}
		Fetch::Ready(documents) => {
			Some(
				View()
					.test_id("linked-documents")
					.class("gap-1")
					.child(heading)
					.children(display::originals_withheld().map(|reason| {
						Text(reason).class("text-sm").class(crate::theme::TEXT_INK_2)
					}))
					.child(
						View().role(Role::List).children(documents.iter().map(|document| {
							row(session, entity_id, document, &zone, &linked, state)
						})),
					),
			)
		}
	}
}

fn load(session: Session, entity_id: String, owner: Owner, state: RwSignal<Linked>) {
	tasks::spawn(async move {
		let read = session
			.request(move |client, token| {
				let (entity_id, owner) = (entity_id.clone(), owner.clone());
				async move {
					match owner {
						Owner::Transaction(id) => {
							client.transaction_documents(&token, &entity_id, &id).await
						}
						Owner::Account(id) => client.account_documents(&token, &entity_id, &id).await,
					}
				}
			})
			.await;
		let _ = state.try_update(|linked| {
			linked.list = match read {
				Ok(documents) => Fetch::Ready(documents),
				Err(_) if matches!(linked.list, Fetch::Ready(_)) => return,
				Err(_) => Fetch::Failed,
			};
		});
	});
}

fn row(
	session: &Session,
	entity_id: &str,
	document: &InboxReceipt,
	zone: &str,
	linked: &Linked,
	state: RwSignal<Linked>,
) -> Element {
	let name = document.name().to_owned();
	let opening = linked.opening.as_deref() == Some(document.id.as_str());
	let failed = linked.failed.as_deref() == Some(document.id.as_str());
	let date = chrono::DateTime::parse_from_rfc3339(&document.kept_at)
		.ok()
		.and_then(|time| entity_date_at(time.timestamp_millis(), zone))
		.map(date_label);
	let facts: Vec<String> = [
		date,
		document
			.page_count
			.map(|pages| En.documents_pages(i64::from(pages))),
	]
	.into_iter()
	.flatten()
	.collect();
	let (session, entity_id, id) = (session.clone(), entity_id.to_owned(), document.id.clone());
	View()
		.role(Role::ListItem)
		.class("relative flex-row flex-wrap items-center gap-x-3 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(
			Icon::Paperclip
				.draw("size-5 shrink-0", INK_2)
				.aria_hidden(true),
		)
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(Text(name.clone()).class("text-base"))
				.children((!facts.is_empty()).then(|| {
					Text(facts.join(" · "))
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2)
				})),
		)
		.child(
			View()
				.class("flex-row items-center gap-2")
				.children(opening.then(|| calm::status(En.receipt_inbox_opening())))
				.child(
					calm::action(En.linked_documents_open())
						.aria_label(En.linked_documents_open_named(&name))
						.enabled(linked.opening.is_none())
						.unavailable(display::originals_withheld())
						.on_press(move || open(session.clone(), entity_id.clone(), id.clone(), state)),
				),
		)
		.children(failed.then(|| Alert(En.receipt_inbox_open_failed()).class("w-full")))
}

/// Fetches a short-lived address for the original and hands it to the
/// platform, the same way the Documents screen opens one.
fn open(session: Session, entity_id: String, receipt_id: String, state: RwSignal<Linked>) {
	let started = state
		.try_update(|linked| {
			if linked.opening.is_some() {
				return false;
			}
			linked.opening = Some(receipt_id.clone());
			linked.failed = None;
			true
		})
		.unwrap_or(false);
	if !started {
		return;
	}
	if display::originals_withheld().is_some() {
		let _ = state.try_update(|linked| linked.opening = None);
		return;
	}
	tasks::spawn(async move {
		let id = receipt_id.clone();
		let url = session
			.request(move |client, token| {
				let (entity_id, receipt_id) = (entity_id.clone(), id.clone());
				async move {
					client
						.inbox_receipt_download_url(&token, &entity_id, &receipt_id)
						.await
				}
			})
			.await;
		let opened = match url {
			Ok(url) => open_link(&url).await.is_ok(),
			Err(_) => false,
		};
		let _ = state.try_update(|linked| {
			linked.opening = None;
			if !opened {
				linked.failed = Some(receipt_id);
			}
		});
	});
}
