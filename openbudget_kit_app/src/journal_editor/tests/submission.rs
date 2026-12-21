//! Pause admission independently of the editor's real request and response path.

mod detail;

use std::cell::Cell;
use std::rc::Rc;

use tokio::sync::oneshot;

use super::*;
use crate::admission::Permit;
use crate::admission::feedback;

async fn editor() -> (Fixture, WidgetTester, Navigation) {
	let fixture = Fixture::new().await;
	let (mut tester, navigation) = mount(fixture.session.clone(), NEW);
	fill(&mut tester, &fixture).await;
	(fixture, tester, navigation)
}

fn confirm(tester: &mut WidgetTester) {
	press(tester, "Post entry");
	press(tester, "Confirm post");
}

async fn pending(tester: &mut WidgetTester) -> oneshot::Sender<Result<Permit, &'static str>> {
	let (started, wait) = oneshot::channel();
	let (send, receive) = oneshot::channel();
	admission::next(async move {
		started.send(()).unwrap();
		receive.await.unwrap()
	});
	confirm(tester);
	timeout(WAIT, wait).await.unwrap().unwrap();
	assert!(tester.tap(&button("Confirm post")).is_err());
	assert!(tester.tap(&button("Save draft")).is_err());
	send
}

fn granted(count: &Rc<Cell<usize>>) -> Permit {
	let count = count.clone();
	admission::grant(async move { count.set(count.get() + 1) })
}

// Wait for the editor to consume or drop the checkpoint before inspecting
// its call count. The test holds the only other reference.
async fn finished(count: &Rc<Cell<usize>>, expected: usize) {
	timeout(WAIT, async {
		while Rc::strong_count(count) != 1 {
			tokio::task::yield_now().await;
		}
	})
	.await
	.unwrap();
	assert_eq!(count.get(), expected);
}

fn change_owner(fixture: &Fixture) {
	let mut changed = entity();
	changed["ownerId"] = json!("other");
	fixture
		.session
		.remember_entities([serde_json::from_value(changed).unwrap()]);
}

fn restore_access(fixture: &Fixture) {
	fixture
		.session
		.remember_entities([serde_json::from_value(entity()).unwrap()]);
}

async fn access_recovery(fixture: &Fixture, tester: &mut WidgetTester, navigation: &Navigation) {
	shown(tester, ACCESS_CHANGED).await;
	assert_eq!(navigation.current().href().as_str(), NEW);
	assert_ne!(
		tester
			.find(&button("Back to New entry"))
			.unwrap()
			.props
			.enabled,
		Some(false)
	);
	for label in ["Cancel", "Save draft", "Post entry", "Confirm post"] {
		assert!(tester.find(&button(label)).is_err());
	}
	for label in [
		"Checking whether this entry can be submitted…",
		"Saving draft…",
		"Posting book entry…",
	] {
		assert!(tester.find(&Finder::text(label)).is_err());
	}
	let state = fixture
		.session
		.books_memory()
		.for_budget("book")
		.get_untracked();
	assert_eq!(state.kept.unwrap().draft.reference.trim(), "J1");
	// Restoring access must not restart a cancelled submission.
	restore_access(fixture);
	tester.pump();
	tester.find(&Finder::text(ACCESS_CHANGED)).unwrap();
	fixture.quiet().await;
	assert_eq!(navigation.current().href().as_str(), NEW);
	assert!(
		!fixture
			.session
			.journal_create_blocked(fixture.session.generation(), "book")
	);
}

fn lines() -> Value {
	json!([input("cash", 12345, 0), input("sales", 0, 12345)])
}

async fn save(fixture: &Fixture) -> TcpStream {
	fixture
		.ledger(
			"saveDraftJournal",
			header(None, "manual", DATE, "J1", lines()),
		)
		.await
}

async fn post(fixture: &Fixture) -> TcpStream {
	fixture
		.ledger("postReviewedJournal", post_args("J1", lines()))
		.await
}

async fn opened(navigation: &Navigation) {
	timeout(WAIT, async {
		while navigation.current().href().as_str() != DETAIL {
			tokio::task::yield_now().await;
		}
	})
	.await
	.expect("the confirmed journal should open without waiting for the checkpoint");
}

#[tokio::test]
async fn blocked_or_unavailable_preserves_draft_for_a_later_explicit_save() {
	LocalSet::new()
		.run_until(async {
			let (fixture, mut tester, navigation) = editor().await;
			for message in [feedback::DENIED, feedback::UNAVAILABLE] {
				assert!(crate::journal_editor::has_kept_draft(&fixture.session));
				let answer = pending(&mut tester).await;
				assert!(answer.send(Err(message)).is_ok());
				shown(&mut tester, message).await;
				tester.find(&button("Save draft")).unwrap();
				assert!(
					!fixture
						.session
						.journal_create_blocked(fixture.session.generation(), "book")
				);
				assert!(
					fixture
						.session
						.books_memory()
						.for_budget("book")
						.get_untracked()
						.kept
						.is_some()
				);
				fixture.quiet().await;
			}
			// The ordinary non-mobile path has no checkpoint and must only save.
			press(&mut tester, "Save draft");
			tester.find(&Finder::text("Saving draft…")).unwrap();
			assert!(tester.find(&button("Cancel")).is_err());
			reply(
				save(&fixture).await,
				200,
				journal("draft", "manual", DATE, "J1"),
			)
			.await;
			opened(&navigation).await;
			assert!(!crate::journal_editor::has_kept_draft(&fixture.session));
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn cancelled_grant_cannot_authorize_the_next_confirmation() {
	LocalSet::new()
		.run_until(async {
			let (fixture, mut tester, _) = editor().await;
			let count = Rc::new(Cell::new(0));
			let first = pending(&mut tester).await;
			fixture.quiet().await;
			press(&mut tester, "Cancel");
			shown(&mut tester, "Balanced").await;
			let second = pending(&mut tester).await;
			// A stale grant must not put the newer confirmation into recovery.
			change_owner(&fixture);
			assert!(first.send(Ok(granted(&count))).is_ok());
			finished(&count, 1).await;
			restore_access(&fixture);
			fixture.quiet().await;
			assert!(second.send(Err(feedback::DENIED)).is_ok());
			shown(&mut tester, feedback::DENIED).await;
			assert_eq!(count.get(), 1);
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn owner_change_before_first_poll_recovers_without_checking_or_saving() {
	LocalSet::new()
		.run_until(async {
			for mobile in [false, true] {
				let (fixture, mut tester, navigation) = editor().await;
				let polled = Rc::new(Cell::new(false));
				if mobile {
					let started = polled.clone();
					admission::next(async move {
						started.set(true);
						Err(feedback::UNAVAILABLE)
					});
				}
				press(&mut tester, "Save draft");
				change_owner(&fixture);
				tokio::task::yield_now().await;
				access_recovery(&fixture, &mut tester, &navigation).await;
				assert!(!polled.get());
			}
		})
		.await;
}

#[tokio::test]
async fn late_grant_recovers_only_the_current_editor_and_settles_the_unused_token() {
	LocalSet::new()
		.run_until(async {
			for change in ["session", "route", "owner", "archived"] {
				let (fixture, mut tester, navigation) = editor().await;
				let count = Rc::new(Cell::new(0));
				let answer = pending(&mut tester).await;
				match change {
					"session" => fixture.session.sign_in(credentials("different-token")),
					"route" => navigation.replace(Route::parse(LIST).unwrap()),
					"owner" => change_owner(&fixture),
					"archived" => {
						let mut archived = entity();
						archived["archivedAt"] = json!(DATE);
						fixture
							.session
							.remember_entities([serde_json::from_value(archived).unwrap()]);
						// A redraw can observe the change before the grant arrives.
						tester.pump();
						tester.find(&Finder::text(ACCESS_CHANGED)).unwrap();
					}
					_ => unreachable!(),
				}
				let route = navigation.current();
				assert!(answer.send(Ok(granted(&count))).is_ok());
				finished(&count, 1).await;
				if matches!(change, "owner" | "archived") {
					access_recovery(&fixture, &mut tester, &navigation).await;
					continue;
				}
				fixture.quiet().await;
				assert_eq!(navigation.current(), route);
				assert!(
					!fixture
						.session
						.journal_create_blocked(fixture.session.generation(), "book")
				);
			}
		})
		.await;
}

#[tokio::test]
async fn create_slot_taken_during_admission_settles_only_the_unused_grant() {
	LocalSet::new()
		.run_until(async {
			let (fixture, mut tester, _) = editor().await;
			let count = Rc::new(Cell::new(0));
			let answer = pending(&mut tester).await;
			let generation = fixture.session.generation();
			assert!(fixture.session.begin_journal_create(generation, "book"));
			assert!(answer.send(Ok(granted(&count))).is_ok());
			finished(&count, 1).await;
			shown(&mut tester, UNKNOWN_CREATE).await;
			assert!(fixture.session.journal_create_blocked(generation, "book"));
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn owner_changed_during_save_never_posts_or_settles() {
	LocalSet::new()
		.run_until(async {
			let (fixture, mut tester, _) = editor().await;
			let count = Rc::new(Cell::new(0));
			let answer = pending(&mut tester).await;
			assert!(answer.send(Ok(granted(&count))).is_ok());
			let socket = save(&fixture).await;
			change_owner(&fixture);
			reply(socket, 200, journal("draft", "manual", DATE, "J1")).await;
			finished(&count, 0).await;
			assert!(
				fixture
					.session
					.journal_create_blocked(fixture.session.generation(), "book")
			);
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn one_grant_covers_both_writes_and_only_settles_definitive_outcomes() {
	LocalSet::new()
		.run_until(async {
			for status in [200, 409, 500] {
				let (fixture, mut tester, navigation) = editor().await;
				let count = Rc::new(Cell::new(0));
				let answer = pending(&mut tester).await;
				fixture.quiet().await;
				assert!(answer.send(Ok(granted(&count))).is_ok());
				reply(
					save(&fixture).await,
					200,
					journal("draft", "manual", DATE, "J1"),
				)
				.await;
				let socket = post(&fixture).await;
				assert_eq!(count.get(), 0);
				match status {
					200 => {
						reply(socket, status, journal("posted", "manual", DATE, "J1")).await;
						opened(&navigation).await;
					}
					409 => {
						reply(
							socket,
							status,
							json!({"code":"JournalDraftChangedException"}),
						)
						.await;
						shown(&mut tester, DRAFT_CHANGED).await;
					}
					_ => {
						reply(
							socket,
							status,
							json!({"code":"ValidationException","message":"Books are locked."}),
						)
						.await;
						shown(
							&mut tester,
							"Posting could not be confirmed. Open the journal to check its status.",
						)
						.await;
					}
				}
				fixture.quiet().await;
				assert_eq!(count.get(), usize::from(status != 500));
			}
		})
		.await;
}

#[tokio::test]
async fn uncertain_create_keeps_both_holds_but_known_refusal_settles() {
	LocalSet::new()
		.run_until(async {
			for status in [200, 400] {
				let (fixture, mut tester, _) = editor().await;
				let count = Rc::new(Cell::new(0));
				let permit = granted(&count);
				admission::next(async move { Ok(permit) });
				press(&mut tester, "Save draft");
				if status == 200 {
					reply(save(&fixture).await, status, json!({"id":"saved"})).await;
					shown(&mut tester, UNKNOWN_CREATE).await;
				} else {
					reply(
						save(&fixture).await,
						status,
						json!({"code":"ValidationException"}),
					)
					.await;
					shown(
						&mut tester,
						"The server refused to save the draft. Review the date, period lock and journal lines.",
					)
					.await;
				}
				assert_eq!(
					fixture
						.session
						.journal_create_blocked(fixture.session.generation(), "book"),
					status == 200
				);
				assert_eq!(count.get(), usize::from(status == 400));
				fixture.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn interrupted_checkpoint_cannot_hide_a_saved_draft_or_replay_a_write() {
	LocalSet::new()
		.run_until(async {
			let (fixture, mut tester, navigation) = editor().await;
			let (started, wait) = oneshot::channel();
			admission::next(async move {
				Ok(admission::grant(async move {
					started.send(()).unwrap();
					std::future::pending().await
				}))
			});
			press(&mut tester, "Save draft");
			reply(
				save(&fixture).await,
				200,
				journal("draft", "manual", DATE, "J1"),
			)
			.await;
			timeout(WAIT, wait).await.unwrap().unwrap();
			opened(&navigation).await;
			fixture.quiet().await;
		})
		.await;
}
