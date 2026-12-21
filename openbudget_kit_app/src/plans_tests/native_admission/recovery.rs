//! Method 6 is a local peek followed by a consuming, read-only verification.
use super::*;

const UNVERIFIED: &str =
	"Store purchase not confirmed. Check your subscriptions and plan status before paying again.";

fn verifications() -> Vec<String> {
	store_calls()
		.into_iter()
		.filter(|call| call.starts_with("verify "))
		.collect()
}

async fn interrupted(
	api: &mut Fixture,
	pending: bool,
) -> (WidgetTester, Navigation, Rc<Cell<u32>>) {
	TEST_STORE.set(Some(Stub {
		purchase: if pending {
			Ok(Purchase {
				outcome: Outcome::Pending,
				customer: Customer::default(),
			})
		} else {
			Err(StoreError::Store)
		},
		purchase_claim: Some((7, true)),
		verified: Ok(Some(7)),
		..store()
	}));
	let (mut tester, nav) = phone(api).await;
	let count = Rc::new(Cell::new(0));
	assert!(
		checking(&mut tester, BUY)
			.await
			.send(Ok(grant(&count)))
			.is_ok()
	);
	dispatched().await;
	wait_enabled(&mut tester, &button(CHECK)).await;
	off(&tester, BUY);
	on(&tester, RESTORE);
	assert_eq!(count.get(), 0);
	assert!(verifications().is_empty());
	(tester, nav, count)
}

async fn answer_check(api: &mut Fixture, tester: &mut WidgetTester, value: Value) {
	wait_enabled(tester, &button(CHECK)).await;
	twice(tester, CHECK);
	tester.pump();
	expect(api, "billing/getEntitlement", json!({}))
		.await
		.reply(value);
	wait_enabled(tester, &button(CHECK)).await;
}

#[tokio::test]
async fn positive_store_and_server_evidence_retire_only_the_original_permit_once() {
	LocalSet::new()
		.run_until(async {
			for pending in [false, true] {
				let mut api = Fixture::new().await;
				let (mut tester, _, count) = interrupted(&mut api, pending).await;
				answer_check(&mut api, &mut tester, Value::Null).await;
				wait_for(&mut tester, UNVERIFIED).await;
				off(&tester, BUY);
				on(&tester, RESTORE);
				assert!(verifications().is_empty());
				assert_eq!(count.get(), 0);
				drop(tester);
				let (mut tester, _) = phone(&mut api).await;
				answer_check(
					&mut api,
					&mut tester,
					entitlement("playStore", "active", PLUS),
				)
				.await;
				wait_for(&mut tester, "Your plan is active.").await;
				settled(&count, 1).await;
				answer_check(
					&mut api,
					&mut tester,
					entitlement("playStore", "active", PLUS),
				)
				.await;
				assert_eq!(count.get(), 1);
				assert_eq!(verifications(), ["verify 7"]);
				assert_eq!(writes(), ["purchase ob_plus_monthly"]);
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn stale_attempt_other_window_and_unavailable_or_mismatched_proof_never_settle() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _, count) = interrupted(&mut api, false).await;
			let wrong = entitlement("playStore", "active", PLUS);
			let mut other = wrong.clone();
			other["userId"] = json!("someone-else");
			answer_check(&mut api, &mut tester, other).await;
			off(&tester, BUY);
			for held in [
				entitlement("appStore", "active", PLUS),
				entitlement("playStore", "active", PRIVATE),
				entitlement("playStore", "expired", PLUS),
			] {
				answer_check(&mut api, &mut tester, held).await;
				assert_eq!(count.get(), 0);
			}
			for claim in [
				Ok(None),
				Err(StoreError::Unavailable),
				Ok(Some((7, false))),
				Ok(Some((8, true))),
			] {
				TEST_STORE.with_borrow_mut(|store| store.as_mut().unwrap().claim = claim);
				answer_check(&mut api, &mut tester, wrong.clone()).await;
				wait_for(&mut tester, UNVERIFIED).await;
			}
			assert!(verifications().is_empty());
			for result in [
				Ok(None),
				Ok(Some(8)),
				Err(StoreError::Store),
				Err(StoreError::Cancelled),
			] {
				TEST_STORE.with_borrow_mut(|store| {
					let store = store.as_mut().unwrap();
					store.claim = Ok(Some((7, true)));
					store.verified = result;
				});
				answer_check(&mut api, &mut tester, wrong.clone()).await;
				wait_for(&mut tester, UNVERIFIED).await;
			}
			assert_eq!(verifications(), ["verify 7"; 4]);
			assert_eq!(count.get(), 0);
			assert_eq!(writes().len(), 1);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn cold_start_can_check_inherited_claim_with_or_without_a_plan_already_on_screen() {
	LocalSet::new()
		.run_until(async {
			for held in [false, true] {
				TEST_STORE.set(Some(Stub {
					claim: Ok(Some((42, false))),
					verified: Ok(Some(42)),
					..store()
				}));
				let mut api = Fixture::new().await;
				let active = entitlement("playStore", "active", PLUS);
				let mut tester = if held {
					opened(&mut api, Platform::Android, active.clone()).await
				} else {
					let (tester, _) = phone(&mut api).await;
					off(&tester, BUY);
					on(&tester, RESTORE);
					tester
				};
				assert!(verifications().is_empty());
				press(&mut tester, &button(CHECK)).await;
				expect(&mut api, "billing/getEntitlement", json!({}))
					.await
					.reply(active);
				if held {
					expect(&mut api, "billing/getOffer", json!({}))
						.await
						.reply(offer(EVERY_RAIL));
				}
				wait_for(&mut tester, "Your plan is active.").await;
				assert_eq!(verifications(), ["verify 42"]);
				assert!(writes().is_empty());
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn late_verification_cannot_complete_after_departure_or_session_replacement() {
	LocalSet::new()
		.run_until(async {
			for change in ["route", "generation", "owner"] {
				let mut api = Fixture::new().await;
				let (mut tester, nav, count) = interrupted(&mut api, true).await;
				let (finish, callback) = oneshot::channel();
				TEST_CALLBACK.set(Some(callback));
				press(&mut tester, &button(CHECK)).await;
				expect(&mut api, "billing/getEntitlement", json!({}))
					.await
					.reply(entitlement("playStore", "active", PLUS));
				tokio::time::timeout(WAIT, async {
					while verifications().is_empty() {
						tokio::task::yield_now().await;
					}
				})
				.await
				.unwrap();
				if change == "route" {
					nav.navigate(Plans::new("elsewhere"));
				} else {
					let mut auth = credentials("replacement");
					if change == "owner" {
						auth.auth_user_id = "other".into();
					}
					api.session.sign_in(auth);
				}
				finish.send(()).unwrap();
				api.quiet().await;
				assert_eq!(count.get(), 0);
				assert_eq!(writes().len(), 1);
				assert_eq!(verifications(), ["verify 7"]);
			}
		})
		.await;
}

#[tokio::test]
async fn explicit_restore_does_not_resolve_an_ambiguous_purchase() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _, count) = interrupted(&mut api, true).await;
			press(&mut tester, &button(RESTORE)).await;
			wait_for(
				&mut tester,
				"No purchases to restore on this store account.",
			)
			.await;
			off(&tester, BUY);
			on(&tester, CHECK);
			assert_eq!(writes(), ["purchase ob_plus_monthly", "restore"]);
			assert_eq!(count.get(), 0);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn pre_dispatch_peek_catches_another_window_and_unsupported_hosts() {
	LocalSet::new()
		.run_until(async {
			for claim in [Ok(Some((91, false))), Err(StoreError::Unavailable)] {
				TEST_STORE.set(Some(store()));
				let mut api = Fixture::new().await;
				let (mut tester, _) = phone(&mut api).await;
				let grant_reply = checking(&mut tester, BUY).await;
				TEST_STORE.with_borrow_mut(|store| store.as_mut().unwrap().claim = claim);
				let unused = Rc::new(Cell::new(0));
				assert!(grant_reply.send(Ok(grant(&unused))).is_ok());
				settled(&unused, 1).await;
				wait_enabled(&mut tester, &button(CHECK)).await;
				if claim.is_ok() {
					off(&tester, BUY);
				} else {
					wait_for(&mut tester, UNVERIFIED).await;
				}
				on(&tester, RESTORE);
				assert!(writes().is_empty() && verifications().is_empty());
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn lost_apple_callback_can_be_checked_without_a_second_sheet() {
	LocalSet::new()
		.run_until(async {
			TEST_STORE.set(Some(Stub {
				purchase_claim: Some((11, true)),
				verified: Ok(Some(11)),
				..completed()
			}));
			let mut api = Fixture::new().await;
			let mut tester = offered(&mut api, Platform::Ios, EVERY_RAIL, true).await;
			let buy = "Subscribe in the App Store";
			wait_enabled(&mut tester, &button(buy)).await;
			let (finish, callback) = oneshot::channel();
			TEST_CALLBACK.set(Some(callback));
			let count = Rc::new(Cell::new(0));
			assert!(
				checking(&mut tester, buy)
					.await
					.send(Ok(grant(&count)))
					.is_ok()
			);
			dispatched().await;
			drop(finish);
			wait_for(&mut tester, UNKNOWN).await;
			assert_eq!(count.get(), 0);
			answer_check(
				&mut api,
				&mut tester,
				entitlement("appStore", "active", PLUS),
			)
			.await;
			settled(&count, 1).await;
			assert_eq!(verifications(), ["verify 11"]);
			assert_eq!(writes(), ["purchase ob_plus_monthly:monthly"]);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn awaiting_plan_keeps_check_available_without_settling_a_completed_grant_twice() {
	LocalSet::new()
		.run_until(async {
			TEST_STORE.set(Some(Stub {
				purchase_claim: Some((13, true)),
				verified: Ok(Some(13)),
				..completed()
			}));
			let mut api = Fixture::new().await;
			let (mut tester, _) = phone(&mut api).await;
			let count = Rc::new(Cell::new(0));
			assert!(
				checking(&mut tester, BUY)
					.await
					.send(Ok(grant(&count)))
					.is_ok()
			);
			settled(&count, 1).await;
			let active = entitlement("playStore", "active", PLUS);
			expect(&mut api, "billing/getEntitlement", json!({}))
				.await
				.reply(active.clone());
			wait_for(&mut tester, "Paid with Google Play").await;
			assert!(verifications().is_empty());
			answer_check(&mut api, &mut tester, active).await;
			assert_eq!(verifications(), ["verify 13"]);
			assert_eq!(writes().len(), 1);
			assert_eq!(count.get(), 1);
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn manage_does_not_consume_cold_start_evidence_via_legacy_customer() {
	LocalSet::new()
		.run_until(async {
			TEST_STORE.set(Some(Stub {
				claim: Ok(Some((21, false))),
				..store()
			}));
			let mut api = Fixture::new().await;
			let mut tester = opened(
				&mut api,
				Platform::Ios,
				entitlement("appStore", "active", PLUS),
			)
			.await;
			crate::receipt_entry::TEST_OPENED.set(Some(Vec::new()));
			press(&mut tester, &button("Manage")).await;
			assert_eq!(
				opened_pages(&mut tester).await,
				["https://apps.apple.com/account/subscriptions"]
			);
			assert_eq!(store_calls(), ["peek"]);
			api.quiet().await;
		})
		.await;
}
