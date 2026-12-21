//! Post and reverse from the entry page, including events queued before a redraw.

use super::*;

#[derive(Clone, Copy)]
enum Action {
	Post,
	Reverse,
}

const BOTH: [Action; 2] = [Action::Post, Action::Reverse];

fn rows() -> Value {
	json!([
		stored(&input("cash", 12345, 0), 0),
		stored(&input("sales", 0, 12345), 1),
	])
}

impl Action {
	fn buttons(self) -> (&'static str, &'static str) {
		match self {
			Self::Post => ("Post entry", "Confirm post"),
			Self::Reverse => ("Reverse entry", "Confirm reversal"),
		}
	}

	async fn open(self) -> (Fixture, WidgetTester, Navigation) {
		let fixture = Fixture::new().await;
		let (mut tester, navigation) = mount(fixture.session.clone(), DETAIL);
		tester.resize(390.0, TALL_VIEWPORT).unwrap();
		let status = match self {
			Self::Post => "draft",
			Self::Reverse => "posted",
		};
		fixture
			.detail(journal(status, "manual", DATE, "J1"), rows())
			.await;
		shown(&mut tester, "No receipt attached.").await;
		(fixture, tester, navigation)
	}

	async fn pending(
		self,
		tester: &mut WidgetTester,
	) -> oneshot::Sender<Result<Permit, &'static str>> {
		let (started, wait) = oneshot::channel();
		let (send, receive) = oneshot::channel();
		admission::next(async move {
			started.send(()).unwrap();
			receive.await.unwrap()
		});
		let (ask, confirm) = self.buttons();
		press(tester, ask);
		// All three events reach the old rendered controls. The queued
		// Cancel and duplicate confirmation must both be inert.
		for label in [confirm, "Cancel", confirm] {
			queued_press(tester, label);
		}
		tester.pump();
		timeout(WAIT, wait).await.unwrap().unwrap();
		tester
			.find(&Finder::text(
				"Checking whether this entry can be submitted…",
			))
			.unwrap();
		assert!(tester.find(&button(confirm)).is_err());
		send
	}

	async fn request(self, fixture: &Fixture) -> TcpStream {
		match self {
			Self::Post => {
				fixture
					.ledger(
						"postReviewedJournal",
						post_args(
							"J1",
							json!([
								loaded_input("cash", 12345, 0),
								loaded_input("sales", 0, 12345)
							]),
						),
					)
					.await
			}
			Self::Reverse => {
				fixture
					.ledger(
						"reverseJournal",
						json!({
							"journalId":"saved", "date":wire_date(entity_today("Europe/London").unwrap())
						}),
					)
					.await
			}
		}
	}

	fn success(self) -> Value {
		let mut posted = journal("posted", "manual", DATE, "J1");
		if matches!(self, Self::Reverse) {
			posted["id"] = json!("reversal");
			posted["reversalOfJournalId"] = json!("saved");
			posted["date"] = json!(wire_date(entity_today("Europe/London").unwrap()));
		}
		posted
	}
}

fn queued_press(tester: &WidgetTester, label: &str) {
	let target = tester.find(&button(label)).unwrap();
	let surface = tester.surface();
	let mut pending: Vec<_> = surface.root().into_iter().collect();
	while let Some(id) = pending.pop() {
		if surface.kind(id) == target.kind && surface.props(id) == &target.props {
			surface.dispatch_event(id, &leptoskit::native::NativeEvent::Press);
			return;
		}
		pending.extend(surface.children(id).iter().copied());
	}
	panic!("missing rendered control {label}");
}

#[tokio::test]
async fn grant_dispatches_once_then_settles_and_refreshes_or_opens_the_mirror() {
	LocalSet::new()
		.run_until(async {
			for action in BOTH {
				let (fixture, mut tester, navigation) = action.open().await;
				let count = Rc::new(Cell::new(0));
				let answer = action.pending(&mut tester).await;
				fixture.quiet().await;
				assert!(answer.send(Ok(granted(&count))).is_ok());
				let socket = action.request(&fixture).await;
				tester.pump();
				assert!(tester.find(&button("Cancel")).is_err());
				assert!(tester.find(&button(action.buttons().1)).is_err());
				assert_eq!(count.get(), 0);
				fixture.quiet().await;
				reply(socket, 200, action.success()).await;
				finished(&count, 1).await;
				match action {
					Action::Post => {
						fixture.detail(action.success(), rows()).await;
						shown(&mut tester, "Posted").await;
						assert_eq!(navigation.current().href().as_str(), DETAIL);
					}
					Action::Reverse => assert_eq!(
						navigation.current().href().as_str(),
						"/budgets/book/books/journals/reversal"
					),
				}
				fixture.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn cancellation_then_denied_or_unavailable_never_authorizes_a_new_confirmation() {
	LocalSet::new()
		.run_until(async {
			for action in BOTH {
				let (fixture, mut tester, navigation) = action.open().await;
				let count = Rc::new(Cell::new(0));
				let old = action.pending(&mut tester).await;
				press(&mut tester, "Cancel");
				let current = action.pending(&mut tester).await;
				assert!(old.send(Ok(granted(&count))).is_ok());
				finished(&count, 1).await;
				let (error, message) = match action {
					Action::Post => (feedback::DENIED, feedback::DENIED),
					Action::Reverse => (
						feedback::UNAVAILABLE,
						"Reversal paused. Nothing was sent. Check for an app update before trying again.",
					),
				};
				assert!(current.send(Err(error)).is_ok());
				shown(&mut tester, message).await;
				tester.find(&button(action.buttons().0)).unwrap();
				assert_eq!(navigation.current().href().as_str(), DETAIL);
				fixture.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn stale_grants_settle_without_writes_or_navigation() {
	LocalSet::new()
		.run_until(async {
			for action in BOTH {
				for stale in ["route", "session", "account", "owner", "archived"] {
					let (fixture, mut tester, navigation) = action.open().await;
					let count = Rc::new(Cell::new(0));
					let answer = action.pending(&mut tester).await;
					match stale {
						"route" => navigation.replace(Route::parse(LIST).unwrap()),
						"session" => fixture.session.sign_in(credentials("replacement")),
						"account" => {
							let mut other = credentials("replacement");
							other.auth_user_id = "other".into();
							fixture.session.sign_in(other);
						}
						"owner" => change_owner(&fixture),
						"archived" => {
							let mut archived = entity();
							archived["archivedAt"] = json!(DATE);
							fixture
								.session
								.remember_entities([serde_json::from_value(archived).unwrap()]);
							tester.pump();
							restore_access(&fixture);
						}
						_ => unreachable!(),
					}
					let route = navigation.current();
					assert!(answer.send(Ok(granted(&count))).is_ok());
					finished(&count, 1).await;
					if matches!(stale, "owner" | "archived") {
						shown(
							&mut tester,
							"Budget access changed. Return to Entries and check the journal’s status.",
						)
						.await;
						tester.find(&button("Back to Entries")).unwrap();
						assert!(tester.find(&button(action.buttons().0)).is_err());
					}
					fixture.quiet().await;
					assert_eq!(navigation.current(), route);
				}
			}
		})
		.await;
}

#[tokio::test]
async fn explicit_disabled_dispatches_once_and_a_stale_draft_requires_a_read() {
	LocalSet::new()
		.run_until(async {
			let (fixture, mut tester, navigation) = Action::Post.open().await;
			let answer = Action::Post.pending(&mut tester).await;
			assert!(answer.send(Ok(Permit::disabled())).is_ok());
			reply(
				Action::Post.request(&fixture).await,
				409,
				json!({"code":"JournalDraftChangedException"}),
			)
			.await;
			shown(
				&mut tester,
				"This draft changed since it was opened. Reload it to review the latest version.",
			)
			.await;
			assert!(tester.find(&button("Post entry")).is_err());
			assert_eq!(navigation.current().href().as_str(), DETAIL);
			fixture.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn leaving_after_dispatch_does_not_redirect_reload_or_settle_an_unknown_write() {
	LocalSet::new()
		.run_until(async {
			for action in BOTH {
				let (fixture, mut tester, navigation) = action.open().await;
				let count = Rc::new(Cell::new(0));
				let answer = action.pending(&mut tester).await;
				assert!(answer.send(Ok(granted(&count))).is_ok());
				let socket = action.request(&fixture).await;
				navigation.replace(Route::parse(LIST).unwrap());
				drop(socket);
				finished(&count, 0).await;
				assert_eq!(navigation.current().href().as_str(), LIST);
				fixture.quiet().await;
			}
		})
		.await;
}

#[tokio::test]
async fn leaving_after_dispatch_settles_known_results_without_updating_the_old_entry() {
	LocalSet::new()
		.run_until(async {
			for action in BOTH {
				for status in [200, 400] {
					let (fixture, mut tester, navigation) = action.open().await;
					let count = Rc::new(Cell::new(0));
					let answer = action.pending(&mut tester).await;
					assert!(answer.send(Ok(granted(&count))).is_ok());
					let socket = action.request(&fixture).await;
					navigation.replace(Route::parse(CHOOSER).unwrap());
					// Exercise both a disposed view and departure before the next frame.
					if status == 200 {
						tester.pump();
					}
					let body = if status == 200 {
						action.success()
					} else {
						json!({"code":"ValidationException","message":"locked"})
					};
					reply(socket, status, body).await;
					finished(&count, 1).await;
					fixture.quiet().await;
					assert_eq!(navigation.current().href().as_str(), CHOOSER);
					let state = fixture
						.session
						.books_memory()
						.for_budget("book")
						.get_untracked();
					assert_eq!(state.journals.len(), 1);
					assert_eq!(state.journals[0].id.as_deref(), Some("saved"));
					assert_eq!(
						state.journals[0].status,
						match action {
							Action::Post => "draft",
							Action::Reverse => "posted",
						}
					);
				}
			}
		})
		.await;
}

#[tokio::test]
async fn leaving_after_dispatch_keeps_the_hold_when_access_or_generation_changed() {
	LocalSet::new()
		.run_until(async {
			for action in BOTH {
				for stale in ["owner", "restored", "generation"] {
					let (fixture, mut tester, navigation) = action.open().await;
					let count = Rc::new(Cell::new(0));
					let answer = action.pending(&mut tester).await;
					assert!(answer.send(Ok(granted(&count))).is_ok());
					let socket = action.request(&fixture).await;
					match stale {
						"owner" => change_owner(&fixture),
						"restored" => {
							change_owner(&fixture);
							tester.pump();
							restore_access(&fixture);
						}
						"generation" => fixture.session.sign_in(credentials("replacement")),
						_ => unreachable!(),
					}
					navigation.replace(Route::parse(CHOOSER).unwrap());
					if stale == "restored" {
						tester.pump();
					}
					reply(socket, 200, action.success()).await;
					finished(&count, 0).await;
					fixture.quiet().await;
					assert_eq!(navigation.current().href().as_str(), CHOOSER);
				}
			}
		})
		.await;
}

#[tokio::test]
async fn definitive_refusal_settles_but_ambiguous_effects_require_a_read() {
	LocalSet::new()
		.run_until(async {
			for action in BOTH {
				for status in [400, 500, 200, 0] {
					let (fixture, mut tester, navigation) = action.open().await;
					let count = Rc::new(Cell::new(0));
					let answer = action.pending(&mut tester).await;
					assert!(answer.send(Ok(granted(&count))).is_ok());
					let socket = action.request(&fixture).await;
					match status {
						0 => drop(socket),
						200 => {
							let mut unrelated = action.success();
							unrelated["entityId"] = json!("another-book");
							reply(socket, status, unrelated).await;
						}
						_ => {
							reply(
								socket,
								status,
								json!({"code":"ValidationException","message":"locked"}),
							)
							.await
						}
					}
					finished(&count, usize::from(status == 400)).await;
					let message = match (action, status) {
						(Action::Post, 400) => {
							"The server refused to post this entry. Review it and try again."
						}
						(Action::Reverse, 400) => {
							"The server refused to reverse this entry. Review it and try again."
						}
						(Action::Post, _) => {
							"Posting could not be confirmed. Return to Entries and check the journal’s status."
						}
						(Action::Reverse, _) => {
							"Reversal could not be confirmed. Return to Entries and check for a reversal."
						}
					};
					shown(&mut tester, message).await;
					tester.pump();
					assert_eq!(
						tester.find(&button(action.buttons().0)).is_ok(),
						status == 400
					);
					assert!(tester.find(&button(action.buttons().1)).is_err());
					fixture.quiet().await;
					assert_eq!(navigation.current().href().as_str(), DETAIL);
				}
			}
		})
		.await;
}
