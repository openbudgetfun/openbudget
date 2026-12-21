//! Only an explicit status check can reconcile a pending purchase. Read the
//! backend first: native verification consumes the claim on a positive match.
use std::sync::MutexGuard;

use futures::channel::oneshot;
use leptoskit::prelude::*;
use openbudget_api::Entitlement;
use openbudget_api::EntitlementSource;
use openbudget_api::EntitlementStatus;
#[cfg(not(test))]
use openbudget_plugin_purchases::Attempt as Claim;
#[cfg(not(test))]
use openbudget_plugin_purchases::Reconciliation;
#[cfg(not(test))]
use openbudget_plugin_purchases::reconcile;

use super::Action;
use super::Arc;
use super::Billing;
use super::Configure;
use super::En;
use super::Error;
use super::Messages;
use super::Mode;
use super::Offering;
use super::Page;
use super::Phase;
use super::Plan;
use super::Platform;
use super::Session;
use super::admission;
use super::busy;
#[cfg(test)]
use super::callback;
use super::configure;
use super::key;
use super::phase;
#[cfg(test)]
use super::scripted;
use super::tasks;
use crate::components::plans::platform;
use crate::components::plans::read_plan;

#[cfg(test)]
type Claim = u32;

pub(super) const UNVERIFIED: &str =
	"Store purchase not confirmed. Check your subscriptions and plan status before paying again.";

pub(super) struct Pending {
	plan: Option<Plan>,
	id: Option<Claim>,
	complete: Option<oneshot::Sender<()>>,
}

impl Pending {
	pub(super) fn live(plan: Plan, permit: admission::Permit) -> Self {
		// Permit belongs to the local guest executor. The Send + Sync session
		// slot holds only its single-use completion signal, across page changes.
		let (send, receive) = oneshot::channel();
		tasks::spawn(async move {
			if receive.await.is_ok() {
				permit.settle().await;
			}
		});
		Self {
			plan: Some(plan),
			id: None,
			complete: Some(send),
		}
	}

	pub(super) fn inherited(id: Claim) -> Self {
		Self {
			plan: None,
			id: Some(id),
			complete: None,
		}
	}

	pub(super) fn bind(&mut self, id: Claim) {
		self.id.get_or_insert(id);
	}

	pub(super) fn complete(&mut self) {
		if let Some(send) = self.complete.take() {
			// A terminated guest cannot settle a live token. No replay or
			// acknowledgement of the host's durable hold.
			let _ = send.send(());
		}
	}
}

impl Billing {
	pub(super) fn pending(&self) -> MutexGuard<'_, Option<Pending>> {
		self.pending
			.lock()
			.unwrap_or_else(std::sync::PoisonError::into_inner)
	}
}

pub(super) async fn peek(user: &str) -> Result<Option<(Claim, bool)>, Error> {
	#[cfg(test)]
	return scripted(|store| {
		store.calls.push("peek".into());
		assert_eq!(user, "test-user");
		store.claim
	});
	#[cfg(not(test))]
	match reconcile(user, None).await? {
		Reconciliation::NoClaim => Ok(None),
		Reconciliation::Unresolved {
			attempt,
			from_caller,
		} => Ok(Some((attempt, from_caller))),
		Reconciliation::Settled(_) => Err(Error::Store),
	}
}

async fn verify(user: &str, expected: &Claim) -> bool {
	#[cfg(test)]
	return {
		let result = callback(scripted(|store| {
			store.calls.push(format!("verify {expected}"));
			assert_eq!(user, "test-user");
			store.verified
		}))
		.await;
		if !matches!(result, Ok(Some(id)) if id == *expected) {
			return false;
		}
		scripted(|store| {
			if !matches!(store.claim, Ok(Some((id, _))) if id == *expected) {
				return Err(Error::Store);
			}
			store.claim = Ok(None);
			Ok(())
		})
		.is_ok()
	};
	#[cfg(not(test))]
	matches!(reconcile(user, Some(expected)).await, Ok(Reconciliation::Settled(id)) if &id == expected)
}

struct Check {
	session: Session,
	page: Page,
	billing: Billing,
	epoch: Arc<Phase>,
	platform: Platform,
}

impl Check {
	fn current(&self) -> bool {
		self.page.current(&self.session)
			&& self.platform == platform()
			&& self
				.billing
				.phase
				.with_untracked(|p| Arc::ptr_eq(p, &self.epoch))
	}

	async fn configure(&self, user: &str) -> Result<(), Error> {
		// A cold start with an active entitlement skips the sales catalogue.
		// Fetch just the public key, without checking prices or payment capability.
		let offer = match self.page.offering.try_get_untracked() {
			Some(Offering::Ready(offer)) => offer,
			_ => self
				.session
				.request(|client, token| async move { client.billing_offer(&token).await })
				.await
				.map_err(|_| Error::Unavailable)?,
		};
		if !self.current() {
			return Err(Error::Unavailable);
		}
		let api_key = key(&offer, self.platform).ok_or(Error::Unavailable)?;
		configure(&Configure {
			api_key: api_key.into(),
			app_user_id: user.into(),
		})
		.await
	}

	async fn confirm(&self) -> Result<(), Error> {
		let user = self.session.account_id().ok_or(Error::Unavailable)?;
		let _lock = self.billing.plugin.try_lock().ok_or(Error::Busy)?;
		self.configure(&user).await?;
		if !self.current() {
			return Err(Error::Unavailable);
		}
		let claim = peek(&user).await?;
		if !self.current() {
			return Err(Error::Unavailable);
		}
		let Some((id, from_caller)) = claim else {
			return Err(Error::Unavailable);
		};
		{
			let mut slot = self.billing.pending();
			let payment = slot.get_or_insert_with(|| Pending::inherited(id.clone()));
			if (payment.plan.is_some() && !from_caller)
				|| payment.id.as_ref().is_some_and(|old| old != &id)
			{
				return Err(Error::Unavailable);
			}
			payment.bind(id.clone());
		}
		if !verify(&user, &id).await || !self.current() {
			return Err(Error::Unavailable);
		}
		let mut slot = self.billing.pending();
		if !slot.as_ref().is_some_and(|p| p.id.as_ref() == Some(&id)) {
			return Err(Error::Unavailable);
		}
		if let Some(mut payment) = slot.take() {
			payment.complete();
		}
		Ok(())
	}

	async fn run(self) {
		if !self.current() {
			return;
		}
		let result = read_plan(&self.session).await;
		if !self.current() {
			return;
		}
		let Ok(held) = result else {
			self.page.problem.try_set(Some(En.plan_load_error().into()));
			return;
		};
		let eligible = held
			.as_ref()
			.is_some_and(|plan| matches_plan(&self.session, plan));
		let needs_offer = held.is_none()
			&& !matches!(
				self.page.offering.try_get_untracked(),
				Some(Offering::Ready(_))
			);
		let confirmed = eligible && self.confirm().await.is_ok();
		if !self.current() {
			return;
		}
		// The server controls access independently from proof of a particular charge.
		self.page.mode.try_set(Mode::Ready(held));
		self.page.notice.try_set(Some(if confirmed {
			En.plan_now_active().into()
		} else {
			UNVERIFIED.into()
		}));
		if confirmed {
			self.billing.phase.set(Arc::default());
		} else {
			if matches!(*self.epoch, Phase::Open) && self.billing.pending().is_some() {
				self.billing.phase.set(Arc::new(Phase::Pending));
			}
			if needs_offer {
				crate::components::plans::read_offer(&self.session, self.page).await;
			}
		}
	}
}

impl Drop for Check {
	fn drop(&mut self) {
		if self.page.current(&self.session)
			&& self.page.running.try_get_untracked() == Some(Some(Action::Refresh))
		{
			self.page.running.try_set(None);
		}
	}
}

pub(in crate::components::plans) fn matches_plan(session: &Session, held: &Entitlement) -> bool {
	held.status == EntitlementStatus::Active
		&& matches!(
			(platform(), held.source),
			(Platform::Ios, EntitlementSource::AppStore)
				| (Platform::Android, EntitlementSource::PlayStore)
		) && held.plan_id.as_deref() == Some(held.plan().id())
		&& session
			.slot::<Billing>()
			.pending()
			.as_ref()
			.and_then(|p| p.plan)
			.is_none_or(|plan| plan == held.plan())
}

pub(in crate::components::plans) fn check_status(session: Session, page: Page) {
	if !page.current(&session) || page.running.try_get_untracked() != Some(None) || busy(&session) {
		return;
	}
	let check = Check {
		epoch: phase(&session),
		billing: session.slot::<Billing>(),
		platform: platform(),
		session,
		page,
	};
	page.problem.set(None);
	page.notice.set(None);
	page.running.set(Some(Action::Refresh));
	tasks::spawn(check.run());
}
