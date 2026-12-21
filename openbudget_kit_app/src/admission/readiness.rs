//! A check requested from the account area. Only the host can invalidate a
//! receipt across windows. The person must review work that predates this guest.

use std::sync::Arc;

use leptoskit::prelude::*;

use crate::components::calm;
use crate::components::plans;
use crate::remember_keyed;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::session::RequestSnapshot;
use crate::services::session::Session;
use crate::services::tasks;

const CHECK: &str = "Check update readiness";
const CONFIRM: &str = "I reviewed and recovered all work";
const DEFER: &str = "Not now";
const REVIEW: &str = "Check saved entries, purchases, sign-ins and drafts in every window, including before any interruption. Confirm only when nothing is unresolved.";
const CHANGED: &str = "Activity changed. Wait for it to finish, then check again.";
const UNAVAILABLE: &str =
	"Readiness unavailable. You can still review entries, sign in and restore purchases.";
const LIVE: &str = "Work may still be open. Save drafts and finish pending actions. If interrupted, preserve your work before restarting, then review it again.";
const PURCHASE: &str = "Check subscriptions and plan status for each account. Don’t pay again.";
const SAVED: &str = "Recovery confirmed.";
const STALE: &str = "Couldn’t confirm recovery. Check all windows again.";
const NO_HOLD: &str = "No update is waiting for recovery.";
const SIGN_IN: &str = "Save your sign-in before confirming recovery.";
const JOURNAL: &str = "Check Entries for unconfirmed saves and finish any journal drafts.";

enum Phase {
	Idle(&'static str),
	Checking,
	Review(Arc<()>, Review),
	Hidden,
}

struct Review {
	requests: RequestSnapshot,
	receipt: host::Receipt,
}

#[derive(Clone)]
struct Screen {
	session: Session,
	account: String,
	generation: u64,
	navigation: Navigation,
	route: Route,
	phase: RwSignal<Phase>,
}

impl Screen {
	fn current(&self) -> bool {
		self.session.generation() == self.generation
			&& self.session.is_signed_in()
			&& self.session.is_account(&self.account)
			&& self.navigation.current() == self.route
			&& self.phase.try_with_untracked(|_| ()).is_some()
	}

	async fn probe(self) {
		if self.current() && host::available().await && self.current() {
			self.phase.set(Phase::Idle(""));
		}
	}

	fn quiet(&self, requests: &RequestSnapshot) -> Result<(), Phase> {
		let session = &self.session;
		if !self.current() || !session.requests_unchanged(requests) {
			return Err(Phase::Idle(CHANGED));
		}
		if !host::saved(session) || session.restoring() || session.expired() {
			return Err(Phase::Idle(SIGN_IN));
		}
		if plans::has_unfinished_purchase(session) {
			return Err(Phase::Idle(PURCHASE));
		}
		if crate::journal_editor::has_kept_draft(session)
			|| session
				.remembered_entity_ids()
				.iter()
				.any(|id| session.journal_create_blocked(self.generation, id))
		{
			return Err(Phase::Idle(JOURNAL));
		}
		if session.register_memory().has_unfinished_work(session) {
			return Err(Phase::Idle(
				"Review drafts, imports and pending bank connections in Accounts.",
			));
		}
		if session.jot().has_unfinished_work() || session.door().has_unfinished_work() {
			return Err(Phase::Idle("Finish or close Jot and any file review."));
		}
		let setup = session.setup();
		if setup.running.get_untracked() || setup.draft_untracked().is_some() {
			return Err(Phase::Idle("Finish setting up your budget first."));
		}
		Ok(())
	}

	async fn verify(&self, requests: &RequestSnapshot) -> Result<(), Phase> {
		self.quiet(requests)?;
		let result = host::purchases().await;
		self.quiet(requests)?;
		match result {
			Ok(false) => Ok(()),
			Ok(true) => Err(Phase::Idle(PURCHASE)),
			Err(()) => Err(Phase::Idle(UNAVAILABLE)),
		}
	}

	async fn check(&self, requests: RequestSnapshot) -> Result<Review, Phase> {
		self.quiet(&requests)?;
		host::held().await?;
		self.quiet(&requests)?;
		let receipt = host::capture().await?;
		self.verify(&requests).await?;
		Ok(Review { requests, receipt })
	}

	async fn confirm(&self, review: Review) -> Result<(), Phase> {
		self.quiet(&review.requests)?;
		host::held().await?;
		self.verify(&review.requests).await?;
		let result = host::acknowledge(review.receipt).await;
		self.quiet(&review.requests)?;
		result
	}

	fn defer(&self, expected: &Arc<()>) {
		if self.current() {
			self.phase.update(|phase| {
				if matches!(phase, Phase::Review(id, _) if Arc::ptr_eq(id, expected)) {
					*phase = Phase::Idle("");
				}
			});
		}
	}

	fn run(&self, confirmation: Option<&Arc<()>>) {
		if !self.current() {
			return;
		}
		let Some(before) = self
			.phase
			.try_update(|phase| {
				match (&*phase, confirmation) {
					(Phase::Idle(_), None) => {}
					(Phase::Review(id, _), Some(expected)) if Arc::ptr_eq(id, expected) => {}
					_ => return None,
				}
				Some(std::mem::replace(phase, Phase::Checking))
			})
			.flatten()
		else {
			return;
		};
		let requests = self.session.quiescent_requests();
		let screen = self.clone();
		tasks::spawn(async move {
			if !screen.current() {
				return;
			}
			let next = match (before, requests) {
				(Phase::Review(_, review), Some(_)) => match screen.confirm(review).await {
					Ok(()) => Phase::Idle(SAVED),
					Err(blocked) => blocked,
				},
				(Phase::Idle(_), Some(requests)) => match screen.check(requests).await {
					Ok(review) => Phase::Review(Arc::new(()), review),
					Err(blocked) => blocked,
				},
				_ => Phase::Idle(CHANGED),
			};
			if screen.current() {
				screen.phase.set(next);
			}
		});
	}
}

pub(crate) fn section(session: &Session, navigation: &Navigation) -> Option<Element> {
	#[cfg(test)]
	if !host::mobile() {
		return None;
	}
	let route = navigation.current();
	let Route::Budgets(budgets) = &route else {
		return None;
	};
	let generation = session.generation();
	let account = session.account_id().filter(|id| !id.trim().is_empty())?;
	let key = (generation, &budgets.from, &budgets.to);
	let phase = remember_keyed(&key, || Phase::Hidden);
	let screen = Screen {
		session: session.clone(),
		account,
		generation,
		navigation: navigation.clone(),
		route: route.clone(),
		phase,
	};
	// Probe once per picker entry, independently of the budget reads. Running
	// can tell us whether rollout exists, never whether a hold needs review.
	remember_keyed(&key, || {
		tasks::spawn(screen.clone().probe());
	});
	phase.with(|state| {
		let panel = View().class("gap-2 items-start");
		Some(match state {
			Phase::Hidden => return None,
			Phase::Checking => Status("Checking update readiness…"),
			Phase::Idle(message) => panel
				.child(calm::action(CHECK).on_press(move || screen.run(None)))
				.children((!message.is_empty()).then(|| Status(*message))),
			Phase::Review(id, _) => {
				let later = screen.clone();
				let deferred = id.clone();
				let id = id.clone();
				panel
					.child(Status(REVIEW))
					.child(calm::action(CONFIRM).on_press(move || screen.run(Some(&id))))
					.child(calm::action(DEFER).on_press(move || later.defer(&deferred)))
			}
		})
	})
}

#[cfg(not(test))]
mod host {
	use leptoskit_bridge::guest::rollout::Action;
	use leptoskit_bridge::guest::rollout::Connectivity;
	use leptoskit_bridge::guest::rollout::Observation;
	use leptoskit_bridge::guest::rollout::Point;
	use leptoskit_bridge::guest::rollout::RecoveryCapture;
	use leptoskit_bridge::guest::rollout::{self};

	use super::*;

	pub(super) type Receipt = rollout::RecoveryReceipt;

	pub(super) async fn available() -> bool {
		matches!(
			rollout::observe(Point::Running, Connectivity::Offline).await,
			Ok(Observation::Enabled(_))
		)
	}

	pub(super) fn saved(session: &Session) -> bool {
		!session.memory_only()
	}

	pub(super) async fn held() -> Result<(), Phase> {
		match rollout::observe(Point::SafePoint, Connectivity::Offline).await {
			Ok(Observation::Disabled) => Err(Phase::Hidden),
			Ok(Observation::Enabled(Some(d))) if d.action == Action::SaveOrRecover => Ok(()),
			Ok(_) => Err(Phase::Idle(NO_HOLD)),
			Err(_) => Err(Phase::Idle(UNAVAILABLE)),
		}
	}

	pub(super) async fn capture() -> Result<Receipt, Phase> {
		match rollout::capture_recovery().await {
			Ok(RecoveryCapture::Captured(receipt)) => Ok(receipt),
			Ok(RecoveryCapture::Disabled) => Err(Phase::Hidden),
			Err(_) => Err(Phase::Idle(LIVE)),
		}
	}

	pub(super) async fn purchases() -> Result<bool, ()> {
		openbudget_plugin_purchases::has_pending_purchases()
			.await
			.map_err(|_| ())
	}

	pub(super) async fn acknowledge(receipt: Receipt) -> Result<(), Phase> {
		match rollout::saved_or_recovered_with(receipt, Connectivity::Offline).await {
			Ok(Observation::Disabled) => Err(Phase::Hidden),
			Ok(Observation::Enabled(Some(d))) if d.action == Action::SaveOrRecover => {
				Err(Phase::Idle(STALE))
			}
			Ok(Observation::Enabled(_)) => Ok(()),
			Err(_) => Err(Phase::Idle(STALE)),
		}
	}
}

#[cfg(test)]
mod host;
