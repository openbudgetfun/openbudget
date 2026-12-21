//! Drive the real phone controls with independently delayed admission and store replies.
use std::cell::Cell;
use std::rc::Rc;

use tokio::sync::oneshot;

use super::*;
use crate::admission;
use crate::admission::Permit;
use crate::routes::Navigation;

const BUY: &str = "Subscribe on Google Play";
const RESTORE: &str = "Restore purchases";
const CHECK: &str = "Check plan status";
const UNKNOWN: &str = "Store result unconfirmed. Check your subscriptions and plan status before making another purchase.";

async fn phone(api: &mut Fixture) -> (WidgetTester, Navigation) {
	TEST_PLATFORM.set(Platform::Android);
	let (mut tester, nav) = mount(api.session.clone(), Plans::new("home"));
	resize(&mut tester, 390.0, 3200.0);
	expect(api, "billing/getEntitlement", json!({}))
		.await
		.reply(Value::Null);
	answer_offer(api, EVERY_RAIL, true).await;
	wait_for_widget(&mut tester, &button(RESTORE)).await;
	(tester, nav)
}

fn completed() -> Stub {
	let customer = Customer {
		active_products: vec!["ob_plus_monthly:monthly".into()],
		..Customer::default()
	};
	Stub {
		purchase: Ok(Purchase {
			outcome: Outcome::Purchased,
			customer: customer.clone(),
		}),
		products: vec![
			product("ob_plus_monthly:monthly", 19_990_000, "GBP"),
			product("ob_private_monthly:monthly", 29_990_000, "GBP"),
		],
		restore: Ok(customer),
		..store()
	}
}

fn writes() -> Vec<String> {
	store_calls()
		.into_iter()
		.filter(|call| call.starts_with("purchase ") || call == "restore")
		.collect()
}

fn grant(count: &Rc<Cell<u32>>) -> Permit {
	let count = count.clone();
	admission::grant(async move { count.set(count.get() + 1) })
}

async fn settled(count: &Rc<Cell<u32>>, expected: u32) {
	tokio::time::timeout(WAIT, async {
		while Rc::strong_count(count) != 1 {
			tokio::task::yield_now().await;
		}
	})
	.await
	.unwrap();
	assert_eq!(count.get(), expected);
}

// Dispatch twice from one rendered control, before disabled state can redraw.
fn twice(tester: &WidgetTester, label: &str) {
	let target = tester.find(&button(label)).unwrap();
	let surface = tester.surface();
	let mut nodes: Vec<_> = surface.root().into_iter().collect();
	while let Some(id) = nodes.pop() {
		if surface.kind(id) == target.kind && surface.props(id) == &target.props {
			for _ in 0..2 {
				surface.dispatch_event(id, &leptoskit::native::NativeEvent::Press);
			}
			return;
		}
		nodes.extend(surface.children(id).iter().copied());
	}
	panic!("missing store control");
}

async fn checking(
	tester: &mut WidgetTester,
	label: &str,
) -> oneshot::Sender<Result<Permit, &'static str>> {
	let (started, wait) = oneshot::channel();
	let (reply, receive) = oneshot::channel();
	admission::next(async move {
		started.send(()).unwrap();
		receive.await.unwrap()
	});
	twice(tester, label);
	tester.pump();
	tokio::time::timeout(WAIT, wait).await.unwrap().unwrap();
	assert!(writes().is_empty());
	reply
}

async fn dispatched() {
	tokio::time::timeout(WAIT, async {
		while writes().is_empty() {
			tokio::task::yield_now().await;
		}
	})
	.await
	.unwrap();
	assert_eq!(writes().len(), 1);
}

#[tokio::test]
async fn one_grant_one_sheet_one_settlement_then_only_entitlement_reads() {
	LocalSet::new()
		.run_until(async {
			for label in [BUY, RESTORE] {
				TEST_STORE.set(Some(completed()));
				let mut api = Fixture::new().await;
				let (mut tester, _) = phone(&mut api).await;
				let reply = checking(&mut tester, label).await;
				let count = Rc::new(Cell::new(0));
				assert!(reply.send(Ok(grant(&count))).is_ok());
				settled(&count, 1).await;
				assert_eq!(
					writes(),
					[if label == BUY {
						"purchase ob_plus_monthly:monthly"
					} else {
						"restore"
					}]
				);
				expect(&mut api, "billing/getEntitlement", json!({}))
					.await
					.reply(entitlement("playStore", "active", PLUS));
				wait_for(&mut tester, "Your plan is active.").await;
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn denied_and_unavailable_never_open_a_sheet_or_gate_read_only_refresh() {
	LocalSet::new()
		.run_until(async {
			for label in [BUY, RESTORE] {
				for reason in [
					admission::feedback::DENIED,
					admission::feedback::UNAVAILABLE,
				] {
					TEST_STORE.set(Some(completed()));
					let mut api = Fixture::new().await;
					let (mut tester, _) = phone(&mut api).await;
					assert!(checking(&mut tester, label).await.send(Err(reason)).is_ok());
					wait_for(
						&mut tester,
						"Store not opened. Check for an app update or check your plan status.",
					)
					.await;
					press(&mut tester, &button(CHECK)).await;
					expect(&mut api, "billing/getEntitlement", json!({}))
						.await
						.reply(Value::Null);
					wait_enabled(&mut tester, &button(label)).await;
					assert!(writes().is_empty());
				}
			}
		})
		.await;
}

#[tokio::test]
async fn late_grant_is_unused_after_navigation_account_generation_or_product_change() {
	LocalSet::new()
		.run_until(async {
			for change in ["route", "account", "generation", "choice"] {
				TEST_STORE.set(Some(completed()));
				let mut api = Fixture::new().await;
				let (mut tester, nav) = phone(&mut api).await;
				let reply =
					checking(&mut tester, if change == "account" { RESTORE } else { BUY }).await;
				match change {
					"route" => nav.navigate(Plans::new("other")),
					"choice" => {
						press(&mut tester, &button("Private")).await;
						press(&mut tester, &button("Plus")).await;
					}
					_ => {
						let mut next = credentials("replacement");
						if change == "account" {
							next.auth_user_id = "other".into();
						}
						api.session.sign_in(next);
					}
				}
				let count = Rc::new(Cell::new(0));
				assert!(reply.send(Ok(grant(&count))).is_ok());
				settled(&count, 1).await;
				assert!(writes().is_empty());
				api.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn only_known_refusals_release_the_grant_and_allow_a_new_intent() {
	LocalSet::new()
		.run_until(async {
			for label in [BUY, RESTORE] {
				for error in [StoreError::Cancelled, StoreError::NotAllowed] {
					TEST_STORE.set(Some(Stub {
						purchase: Err(error),
						restore: Err(error),
						..store()
					}));
					let mut api = Fixture::new().await;
					let (mut tester, _) = phone(&mut api).await;
					let count = Rc::new(Cell::new(0));
					assert!(
						checking(&mut tester, label)
							.await
							.send(Ok(grant(&count)))
							.is_ok()
					);
					settled(&count, 1).await;
					wait_enabled(&mut tester, &button(label)).await;
					assert_eq!(writes().len(), 1);
					api.quiet().await;
				}
			}
		})
		.await;
}

#[tokio::test]
async fn pending_or_unconfirmed_survives_reopening_and_offline_reads_without_resending() {
	LocalSet::new()
		.run_until(async {
			for (label, reply) in [
				(
					BUY,
					Ok(Purchase {
						outcome: Outcome::Pending,
						customer: Customer::default(),
					}),
				),
				(
					BUY,
					Ok(Purchase {
						outcome: Outcome::Purchased,
						customer: Customer {
							active_products: vec!["other".into()],
							..Customer::default()
						},
					}),
				),
				(RESTORE, Err(StoreError::Store)),
			] {
				TEST_STORE.set(Some(Stub {
					purchase: reply,
					restore: Err(StoreError::Store),
					..store()
				}));
				let mut api = Fixture::new().await;
				let (mut tester, _) = phone(&mut api).await;
				let count = Rc::new(Cell::new(0));
				assert!(
					checking(&mut tester, label)
						.await
						.send(Ok(grant(&count)))
						.is_ok()
				);
				wait_enabled(&mut tester, &button(CHECK)).await;
				assert_eq!(count.get(), 0);
				drop(tester);
				let (mut tester, _) = phone(&mut api).await;
				off(&tester, BUY);
				on(&tester, RESTORE);
				press(&mut tester, &button(CHECK)).await;
				expect(&mut api, "billing/getEntitlement", json!({}))
					.await
					.hang_up();
				wait_enabled(&mut tester, &button(CHECK)).await;
				off(&tester, BUY);
				on(&tester, RESTORE);
				press(&mut tester, &button(CHECK)).await;
				expect(&mut api, "billing/getEntitlement", json!({}))
					.await
					.reply(entitlement("playStore", "active", PLUS));
				wait_for(&mut tester, "Paid with Google Play").await;
				assert_eq!(count.get(), 0);
				assert_eq!(writes().len(), 1);
			}
		})
		.await;
}

#[tokio::test]
async fn a_late_store_callback_never_polls_on_a_new_screen_or_account() {
	LocalSet::new()
		.run_until(async {
			for switched in [false, true] {
				TEST_STORE.set(Some(completed()));
				let mut api = Fixture::new().await;
				let (mut tester, nav) = phone(&mut api).await;
				let (done, callback) = oneshot::channel();
				TEST_CALLBACK.set(Some(callback));
				let count = Rc::new(Cell::new(0));
				assert!(
					checking(&mut tester, BUY)
						.await
						.send(Ok(grant(&count)))
						.is_ok()
				);
				dispatched().await;
				if switched {
					let mut next = credentials("replacement");
					next.auth_user_id = "other".into();
					api.session.sign_in(next);
				} else {
					nav.navigate(Plans::new("other"));
				}
				done.send(()).unwrap();
				settled(&count, if switched { 0 } else { 1 }).await;
				api.quiet().await;
				assert_eq!(writes().len(), 1);
			}
		})
		.await;
}

#[tokio::test]
async fn dropping_an_inflight_store_call_keeps_the_guard_on_reopen() {
	let mut api = Fixture::new().await;
	TEST_STORE.set(Some(completed()));
	let (done, callback) = oneshot::channel();
	TEST_CALLBACK.set(Some(callback));
	let count = Rc::new(Cell::new(0));
	LocalSet::new()
		.run_until(async {
			let (mut tester, _) = phone(&mut api).await;
			assert!(
				checking(&mut tester, RESTORE)
					.await
					.send(Ok(grant(&count)))
					.is_ok()
			);
			dispatched().await;
		})
		.await;
	assert!(done.is_closed());
	settled(&count, 0).await;
	LocalSet::new()
		.run_until(async {
			let (mut tester, _) = phone(&mut api).await;
			wait_for(&mut tester, UNKNOWN).await;
			off(&tester, BUY);
			on(&tester, RESTORE);
			on(&tester, CHECK);
			assert_eq!(writes(), ["restore"]);
		})
		.await;
}

mod recovery;
