//! Both entry points use the same real client against the loopback fixture.
use std::cell::Cell;
use std::rc::Rc;

use tokio::sync::oneshot;

use super::*;
use crate::admission;
use crate::admission::Permit;
use crate::services::register as writes;

#[derive(Clone, Copy)]
enum Surface {
	Jot,
	Register,
}

const BOTH: [Surface; 2] = [Surface::Jot, Surface::Register];
const CREATE: &str = "/transaction/create";

async fn feedback(tester: &mut WidgetTester, message: &str) {
	until(tester, message, |tester| {
		!tester.find_all(&Finder::text(message)).is_empty()
	})
	.await;
}

impl Surface {
	async fn open(self) -> (session::Session, Requests, Navigation, WidgetTester) {
		let (session, requests) = server().await;
		session.remember_entities([household()]);
		let (navigation, mut tester) = mount(register(), session.clone(), 1440.0);
		match self {
			Self::Jot => {
				write(&mut tester, "coffee 4.50").await;
				appeared(&mut tester, &Finder::test_id("jot-add")).await;
			}
			Self::Register => {
				appeared(&mut tester, &button("Add transaction")).await;
				tester.tap(&button("Add transaction")).unwrap();
				appeared(&mut tester, &Finder::label("Spent")).await;
				tester.enter_text(&Finder::label("Spent"), "4.50").unwrap();
			}
		}
		(session, requests, navigation, tester)
	}

	fn draft(self, tester: &WidgetTester) {
		let (field, expected) = match self {
			Self::Jot => (INPUT, "coffee 4.50"),
			Self::Register => ("Spent", "4.50"),
		};
		assert_eq!(
			tester
				.find(&Finder::label(field))
				.unwrap()
				.props
				.value
				.as_deref(),
			Some(expected)
		);
	}

	// Deliver two presses to a single rendered button before a redraw.
	fn twice(self, tester: &mut WidgetTester) {
		let finder = match self {
			Self::Jot => Finder::test_id("jot-primary"),
			Self::Register => button("Save and add another"),
		};
		let target = tester.find(&finder).unwrap();
		let surface = tester.surface();
		let mut pending: Vec<_> = surface.root().into_iter().collect();
		while let Some(id) = pending.pop() {
			if surface.kind(id) == target.kind && surface.props(id) == &target.props {
				for _ in 0..2 {
					surface.dispatch_event(id, &leptoskit::native::NativeEvent::Press);
				}
				tester.pump();
				return;
			}
			pending.extend(surface.children(id).iter().copied());
		}
		panic!("missing create control");
	}

	async fn checking(
		self,
		tester: &mut WidgetTester,
	) -> oneshot::Sender<Result<Permit, &'static str>> {
		let (started, wait) = oneshot::channel();
		let (send, receive) = oneshot::channel();
		admission::next(async move {
			started.send(()).unwrap();
			receive.await.unwrap()
		});
		self.twice(tester);
		tokio::time::timeout(Duration::from_secs(3), wait)
			.await
			.unwrap()
			.unwrap();
		send
	}
}

fn grant(count: &Rc<Cell<usize>>) -> Permit {
	let count = count.clone();
	admission::grant(async move { count.set(count.get() + 1) })
}

async fn settled(count: &Rc<Cell<usize>>, expected: usize) {
	tokio::time::timeout(Duration::from_secs(3), async {
		while Rc::strong_count(count) != 1 {
			tokio::task::yield_now().await;
		}
	})
	.await
	.unwrap();
	assert_eq!(count.get(), expected);
}

#[tokio::test(flavor = "current_thread")]
async fn disabled_and_granted_save_once_despite_duplicate_events() {
	tokio::task::LocalSet::new()
		.run_until(async {
			for surface in BOTH {
				for enabled in [false, true] {
					let (_, requests, _, mut tester) = surface.open().await;
					let reply = surface.checking(&mut tester).await;
					assert!(requests_for(&requests, CREATE).is_empty());
					let count = Rc::new(Cell::new(0));
					let permit = if enabled {
						grant(&count)
					} else {
						Permit::disabled()
					};
					assert!(reply.send(Ok(permit)).is_ok());
					appeared(
						&mut tester,
						&Finder::test_id(match surface {
							Surface::Jot => "jot-toast",
							Surface::Register => "register-row-jotted",
						}),
					)
					.await;
					settled(&count, usize::from(enabled)).await;
					assert_eq!(requests_for(&requests, CREATE).len(), 1);
				}
			}
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn denial_or_bridge_failure_keeps_the_entry_without_sending() {
	tokio::task::LocalSet::new()
		.run_until(async {
			for surface in BOTH {
				for reason in [
					admission::feedback::DENIED,
					admission::feedback::UNAVAILABLE,
				] {
					let (_, requests, _, mut tester) = surface.open().await;
					let reply = surface.checking(&mut tester).await;
					assert!(reply.send(Err(reason)).is_ok());
					feedback(&mut tester, reason).await;
					tester.pump();
					surface.draft(&tester);
					assert!(requests_for(&requests, CREATE).is_empty());
				}
			}
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn late_grant_after_navigation_owner_or_generation_change_is_unused() {
	tokio::task::LocalSet::new()
		.run_until(async {
			for surface in BOTH {
				for change in ["route", "owner", "generation"] {
					let (session, requests, navigation, mut tester) = surface.open().await;
					let reply = surface.checking(&mut tester).await;
					if change == "route" {
						navigation.navigate(Accounts::new(HOME));
					} else if change == "generation" {
						session.sign_in(
							serde_json::from_value(json!({
								"authStrategy":"jwt","token":"replacement","authUserId":"user","scopeNames":[]
							}))
							.unwrap(),
						);
					} else {
						let mut changed = household();
						changed.owner_id = "replacement".into();
						session.remember_entities([changed]);
					}
					let count = Rc::new(Cell::new(0));
					assert!(reply.send(Ok(grant(&count))).is_ok());
					settled(&count, 1).await;
					if change == "owner" {
						feedback(&mut tester, writes::CHANGED).await;
						surface.draft(&tester);
					}
					assert!(requests_for(&requests, CREATE).is_empty());
				}
			}
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn closing_the_pad_during_admission_cannot_reopen_a_second_editable_copy() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (_, requests, _, mut tester) = Surface::Jot.open().await;
			let reply = Surface::Jot.checking(&mut tester).await;
			tester.tap(&button("Close Jot")).unwrap();
			tester.tap(&button("Jot anything")).unwrap();
			assert!(tester.query(&Finder::test_id("jot-pad")).unwrap().is_none());
			let count = Rc::new(Cell::new(0));
			assert!(reply.send(Ok(grant(&count))).is_ok());
			settled(&count, 1).await;
			tester.tap(&button("Jot anything")).unwrap();
			Surface::Jot.draft(&tester);
			assert!(requests_for(&requests, CREATE).is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_refused_register_row_requires_new_admission_on_explicit_retry() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (_, requests, _, mut tester) = Surface::Register.open().await;
			requests.lock().unwrap().create_reply = Some(("422 Unprocessable Entity", Value::Null));
			let reply = Surface::Register.checking(&mut tester).await;
			let count = Rc::new(Cell::new(0));
			assert!(reply.send(Ok(grant(&count))).is_ok());
			appeared(&mut tester, &button("Try again")).await;
			settled(&count, 1).await;
			admission::next(async { Err(admission::feedback::DENIED) });
			tester.tap(&button("Try again")).unwrap();
			feedback(&mut tester, admission::feedback::DENIED).await;
			assert_eq!(requests_for(&requests, CREATE).len(), 1);
			Surface::Register.draft(&tester);
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn unauthorized_is_final_without_refresh_or_replay() {
	tokio::task::LocalSet::new()
		.run_until(async {
			for surface in BOTH {
				let (session, requests, _, mut tester) = surface.open().await;
				requests.lock().unwrap().create_reply = Some(("401 Unauthorized", Value::Null));
				let reply = surface.checking(&mut tester).await;
				let count = Rc::new(Cell::new(0));
				assert!(reply.send(Ok(grant(&count))).is_ok());
				feedback(
					&mut tester,
					"Not saved. Sign in again and review your draft.",
				)
				.await;
				settled(&count, 1).await;
				assert!(session.is_signed_in());
				assert_eq!(requests_for(&requests, CREATE).len(), 1);
				assert!(
					!requests
						.lock()
						.unwrap()
						.requests
						.iter()
						.any(|(path, _)| path.to_lowercase().contains("refresh"))
				);
				surface.draft(&tester);
			}
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn jot_keeps_its_controlled_note_while_another_save_is_pending() {
	tokio::task::LocalSet::new()
		.run_until(async {
			let (session, requests, _, mut tester) = Surface::Jot.open().await;
			let gate = session.register_memory().creates(HOME);
			let attempt = gate.intent(&session, HOME).claim(&session).unwrap();
			feedback(
				&mut tester,
				"A transaction is being saved. Keep this draft until it finishes.",
			)
			.await;
			tester.get(&Finder::test_id("jot-note")).unwrap();
			assert!(
				tester
					.query(&Finder::test_id("jot-primary"))
					.unwrap()
					.is_none()
			);
			Surface::Jot.draft(&tester);
			drop(attempt);
			appeared(&mut tester, &Finder::test_id("jot-primary")).await;
			Surface::Jot.draft(&tester);
			assert!(requests_for(&requests, CREATE).is_empty());
		})
		.await;
}

#[tokio::test(flavor = "current_thread")]
async fn ambiguous_save_requires_a_fresh_register_and_explicit_review_without_resending() {
	tokio::task::LocalSet::new()
		.run_until(async {
			for surface in BOTH {
				for status in ["500 Internal Server Error", "200 OK"] {
					let (session, requests, _, mut tester) = surface.open().await;
					requests.lock().unwrap().create_reply = Some((status, Value::Null));
					let reply = surface.checking(&mut tester).await;
					let count = Rc::new(Cell::new(0));
					assert!(reply.send(Ok(grant(&count))).is_ok());
					feedback(&mut tester, writes::UNKNOWN).await;
					settled(&count, 0).await;
					surface.draft(&tester);
					let gate = session.register_memory().creates(HOME);
					assert!(gate.intent(&session, HOME).claim(&session).is_none());
					assert!(tester.query(&button("Try again")).unwrap().is_none());
					match surface {
						Surface::Jot => {
							tester.get(&Finder::test_id("jot-note")).unwrap();
							tester.tap(&button("Check register")).unwrap()
						}
						Surface::Register => tester.tap(&button("Close add transaction")).unwrap(),
					};
					let checked = button("I checked the latest entries");
					assert!(tester.query(&checked).unwrap().is_none());
					let reads = requests_for(&requests, "/transaction/list").len();
					tester.tap(&button("Reload register")).unwrap();
					appeared(&mut tester, &checked).await;
					assert!(requests_for(&requests, "/transaction/list").len() > reads);
					assert!(gate.blocked().is_some());
					tester.tap(&checked).unwrap();
					assert!(gate.blocked().is_none());
					match surface {
						Surface::Jot => tester.tap(&button("Jot anything")).unwrap(),
						Surface::Register => tester.tap(&button("Add transaction")).unwrap(),
					};
					tester.pump();
					surface.draft(&tester);
					assert_eq!(requests_for(&requests, CREATE).len(), 1);
				}
			}
		})
		.await;
}
