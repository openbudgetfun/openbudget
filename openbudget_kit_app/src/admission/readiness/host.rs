//! Offline rollout and purchase replies for the real picker controls.

use std::cell::Cell;
use std::cell::RefCell;

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::WidgetTester;
use tokio::task::LocalSet;

use super::*;
use crate::routes::Budgets;
use crate::test_api::*;

pub(super) struct Receipt(u32);

thread_local! {
	static MOBILE: Cell<bool> = const { Cell::new(false) };
	static PROBE: Cell<Result<bool, ()>> = const { Cell::new(Ok(true)) };
	static SAVED_LOGIN: Cell<bool> = const { Cell::new(true) };
	static EPOCH: Cell<u32> = const { Cell::new(0) };
	static OBSERVE: Cell<Result<(), Phase>> = const { Cell::new(Ok(())) };
	static LIVE_PERMIT: Cell<bool> = const { Cell::new(false) };
	static CLAIM: Cell<Result<bool, ()>> = const { Cell::new(Ok(false)) };
	static CALLS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
	static AT_SCAN: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

pub(super) fn mobile() -> bool {
	MOBILE.get()
}

pub(super) async fn available() -> bool {
	CALLS.with_borrow_mut(|calls| calls.push("running"));
	tokio::task::yield_now().await;
	PROBE.get() == Ok(true)
}

pub(super) fn saved(_: &Session) -> bool {
	SAVED_LOGIN.get()
}

pub(super) async fn held() -> Result<(), Phase> {
	CALLS.with_borrow_mut(|calls| calls.push("safe point"));
	OBSERVE.replace(Ok(()))
}

pub(super) async fn capture() -> Result<Receipt, Phase> {
	CALLS.with_borrow_mut(|calls| calls.push("capture"));
	if LIVE_PERMIT.get() {
		return Err(Phase::Idle(LIVE));
	}
	Ok(Receipt(EPOCH.get()))
}

pub(super) async fn purchases() -> Result<bool, ()> {
	CALLS.with_borrow_mut(|calls| calls.push("scan"));
	if let Some(change) = AT_SCAN.take() {
		change();
	}
	CLAIM.get()
}

pub(super) async fn acknowledge(receipt: Receipt) -> Result<(), Phase> {
	CALLS.with_borrow_mut(|calls| calls.push("ack"));
	if receipt.0 != EPOCH.get() {
		return Err(Phase::Idle(STALE));
	}
	EPOCH.set(receipt.0 + 1);
	Ok(())
}

async fn picker(mobile: bool) -> (Fixture, WidgetTester, Navigation) {
	MOBILE.set(mobile);
	let mut api = Fixture::new().await;
	let (mut t, nav) = mount(api.session.clone(), Budgets::new());
	absent(&t, &button(CHECK));
	resize(&mut t, 390., 1600.);
	let request = api.next().await;
	assert_eq!(request.path, "entity/list");
	t.pump();
	if !mobile || PROBE.get() != Ok(true) {
		absent(&t, &button(CHECK));
	}
	request.reply(serde_json::json!([]));
	wait_for(
		&mut t,
		"No budgets yet. Start one and give your money a job.",
	)
	.await;
	if mobile {
		assert_eq!(CALLS.take(), ["running"]);
	} else {
		assert!(CALLS.take().is_empty());
	}
	(api, t, nav)
}

async fn review(t: &mut WidgetTester) {
	press(t, &button(CHECK)).await;
	wait_enabled(t, &button(CONFIRM)).await;
	t.find(&Finder::aria_role(Role::Status, REVIEW)).unwrap();
	assert_eq!(CALLS.take(), ["safe point", "capture", "scan"]);
}

#[tokio::test]
async fn even_a_quiet_cold_start_requires_review_and_consumes_one_fresh_receipt() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut t, _) = picker(true).await;
			absent(&t, &button(CONFIRM));
			review(&mut t).await;
			// Another window started and completed work during review.
			EPOCH.set(1);
			press(&mut t, &button(CONFIRM)).await;
			wait_for(&mut t, STALE).await;
			absent(&t, &button(CONFIRM));
			assert_eq!(CALLS.take(), ["safe point", "scan", "ack"]);
			review(&mut t).await;
			press(&mut t, &button(CONFIRM)).await;
			wait_for(&mut t, SAVED).await;
			absent(&t, &button(CONFIRM));
			assert_eq!(CALLS.take(), ["safe point", "scan", "ack"]);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_slow_review_survives_only_unchanged_budget_polls() {
	use openbudget_api::BudgetChanges;
	use serde_json::json;

	LocalSet::new()
		.run_until(async {
			let (mut api, mut t, _) = picker(true).await;
			let session = api.session.clone();
			let counters = BudgetChanges::default();
			review(&mut t).await;
			for answer in [None, Some(counters), None] {
				let (poll, ()) =
					futures::join!(session.poll_budget_changes("home", Some(counters)), async {
						let request = api.next().await;
						assert!(session.quiescent_requests().is_none());
						request.reply(json!(answer));
					});
				assert_eq!(poll.unwrap(), answer);
				t.pump();
			}
			press(&mut t, &button(CONFIRM)).await;
			wait_for(&mut t, SAVED).await;
			assert_eq!(CALLS.take(), ["safe point", "scan", "ack"]);

			review(&mut t).await;
			let changed = BudgetChanges {
				register: 1,
				..counters
			};
			let (poll, ()) =
				futures::join!(session.poll_budget_changes("home", Some(counters)), async {
					api.next().await.reply(json!(changed))
				});
			assert_eq!(poll.unwrap(), Some(changed));
			press(&mut t, &button(CONFIRM)).await;
			wait_for(&mut t, CHANGED).await;
			assert!(CALLS.take().is_empty());
			assert_eq!(EPOCH.get(), 1);
		})
		.await;
}

#[tokio::test]
async fn absent_evidence_live_work_and_a_changed_hold_cannot_clear_recovery() {
	LocalSet::new()
		.run_until(async {
			let (api, mut t, _) = picker(true).await;
			SAVED_LOGIN.set(false);
			press(&mut t, &button(CHECK)).await;
			wait_for(&mut t, SIGN_IN).await;
			SAVED_LOGIN.set(true);
			LIVE_PERMIT.set(true);
			press(&mut t, &button(CHECK)).await;
			wait_for(&mut t, LIVE).await;
			LIVE_PERMIT.set(false);
			CLAIM.set(Err(()));
			press(&mut t, &button(CHECK)).await;
			wait_for(&mut t, UNAVAILABLE).await;
			assert!(!CALLS.take().contains(&"ack"));
			CLAIM.set(Ok(false));
			review(&mut t).await;
			CLAIM.set(Ok(true));
			press(&mut t, &button(CONFIRM)).await;
			wait_for(&mut t, PURCHASE).await;
			assert_eq!(CALLS.take(), ["safe point", "scan"]);
			CLAIM.set(Ok(false));
			review(&mut t).await;
			OBSERVE.set(Err(Phase::Idle(NO_HOLD)));
			press(&mut t, &button(CONFIRM)).await;
			wait_for(&mut t, NO_HOLD).await;
			assert_eq!(CALLS.take(), ["safe point"]);
			review(&mut t).await;
			api.session
				.register_memory()
				.hand_over_csv("other", "date,value".into(), false);
			press(&mut t, &button(CONFIRM)).await;
			wait_enabled(&mut t, &button(CHECK)).await;
			assert!(CALLS.take().is_empty());
			t.find(&button("Sign out")).unwrap();
		})
		.await;
}

#[tokio::test]
async fn completed_request_or_account_replacement_invalidates_the_review() {
	LocalSet::new()
		.run_until(async {
			let (api, mut t, _) = picker(true).await;
			review(&mut t).await;
			api.session
				.request_once(api.session.generation(), |_, _| async { Ok(()) })
				.await
				.unwrap();
			press(&mut t, &button(CONFIRM)).await;
			wait_for(&mut t, CHANGED).await;
			assert!(CALLS.take().is_empty());
			review(&mut t).await;
			let session = api.session.clone();
			let (changed, done) = tokio::sync::oneshot::channel();
			AT_SCAN.set(Some(Box::new(move || {
				let mut other = credentials("replacement");
				other.auth_user_id = "other".into();
				session.sign_in(other);
				changed.send(()).unwrap();
			})));
			press(&mut t, &button(CONFIRM)).await;
			tokio::time::timeout(WAIT, done).await.unwrap().unwrap();
			assert!(api.session.is_account("other"));
			assert_eq!(CALLS.take(), ["safe point", "scan"]);
		})
		.await;
}

#[tokio::test]
async fn leaving_during_the_last_scan_cannot_acknowledge() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut t, nav) = picker(true).await;
			review(&mut t).await;
			let (left, done) = tokio::sync::oneshot::channel();
			AT_SCAN.set(Some(Box::new(move || {
				nav.navigate(crate::routes::Login);
				left.send(()).unwrap();
			})));
			press(&mut t, &button(CONFIRM)).await;
			tokio::time::timeout(WAIT, done).await.unwrap().unwrap();
			assert_eq!(CALLS.take(), ["safe point", "scan"]);
		})
		.await;
}

#[tokio::test]
async fn late_probes_and_deferred_review_callbacks_are_ignored() {
	let api = Fixture::new().await;
	let session = api.session.clone();
	let owner = leptoskit::reactive::Owner::new();
	let phase = owner.with(|| RwSignal::new(Phase::Hidden));
	let route = Route::Budgets(Budgets::new());
	let screen = Screen {
		account: session.account_id().unwrap(),
		generation: session.generation(),
		session: session.clone(),
		navigation: Navigation::new(route.clone()),
		route: route.clone(),
		phase,
	};
	let mut probe = std::pin::pin!(screen.clone().probe());
	assert!(futures::poll!(&mut probe).is_pending());
	screen.navigation.navigate(crate::routes::Login);
	probe.await;
	assert!(phase.with_untracked(|p| matches!(p, Phase::Hidden)));
	screen.navigation.replace(route);

	let review = |id| {
		Phase::Review(
			id,
			Review {
				requests: session.quiescent_requests().unwrap(),
				receipt: Receipt(EPOCH.get()),
			},
		)
	};
	let old = Arc::new(());
	phase.set(review(old.clone()));
	screen.defer(&old);
	screen.run(Some(&old));
	assert!(phase.with_untracked(|p| matches!(p, Phase::Idle(""))));
	let next = Arc::new(());
	phase.set(review(next.clone()));
	screen.run(Some(&old));
	screen.defer(&old);
	assert!(phase.with_untracked(|p| matches!(p, Phase::Review(id, _) if Arc::ptr_eq(id, &next))));
	screen.defer(&next);

	phase.set(Phase::Hidden);
	let mut probe = std::pin::pin!(screen.probe());
	assert!(futures::poll!(&mut probe).is_pending());
	session.sign_in(credentials("replacement"));
	probe.await;
	assert!(phase.with_untracked(|p| matches!(p, Phase::Hidden)));
	assert_eq!(CALLS.take(), ["running", "running"]);
}

#[tokio::test]
async fn deferring_discards_only_this_review_and_never_acknowledges_or_reprompts() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut t, _) = picker(true).await;
			review(&mut t).await;
			press(&mut t, &button(DEFER)).await;
			wait_enabled(&mut t, &button(CHECK)).await;
			resize(&mut t, 400., 1600.);
			api.quiet().await;
			t.pump();
			absent(&t, &button(CONFIRM));
			absent(&t, &button(DEFER));
			absent(&t, &Finder::aria_role(Role::Status, REVIEW));
			assert_eq!(EPOCH.get(), 0);
			assert!(CALLS.take().is_empty());
			// Only another explicit check may capture a new receipt.
			review(&mut t).await;
		})
		.await;
}

#[tokio::test]
async fn nonmobile_and_disabled_hide_the_control_and_unavailable_never_prompts() {
	LocalSet::new()
		.run_until(async {
			let (_api, t, _) = picker(false).await;
			absent(&t, &button(CHECK));
			SAVED_LOGIN.set(false);
			LIVE_PERMIT.set(true);
			for answer in [Ok(false), Err(())] {
				PROBE.set(answer);
				let (mut api, mut t, _) = picker(true).await;
				resize(&mut t, 400., 1600.);
				api.quiet().await;
				t.pump();
				absent(&t, &button(CHECK));
				absent(&t, &button(CONFIRM));
				absent(&t, &Finder::text(SIGN_IN));
				absent(&t, &Finder::text(LIVE));
				t.find(&button("Sign out")).unwrap();
				assert!(CALLS.take().is_empty());
			}
			PROBE.set(Ok(true));
			LIVE_PERMIT.set(false);
			SAVED_LOGIN.set(true);
			let (_api, mut t, _) = picker(true).await;
			OBSERVE.set(Err(Phase::Idle(UNAVAILABLE)));
			press(&mut t, &button(CHECK)).await;
			wait_for(&mut t, UNAVAILABLE).await;
			t.find(&button("Sign out")).unwrap();
			absent(&t, &button(CONFIRM));
			OBSERVE.set(Err(Phase::Hidden));
			press(&mut t, &button(CHECK)).await;
			wait_gone(&mut t, &button(CHECK)).await;
			tokio::task::yield_now().await;
			t.pump();
			absent(&t, &button(CHECK));
			assert_eq!(CALLS.take(), ["safe point", "safe point"]);
		})
		.await;
}
