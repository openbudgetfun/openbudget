//! What the desk holds between builds, and what each press asks the server.

use leptoskit::prelude::*;
use openbudget_api::BudgetMonth;
use openbudget_api::Client;
use openbudget_api::Error;
use openbudget_api::FilePayments;
use openbudget_api::Sorted;
use openbudget_api::SortedPage;
use openbudget_api::SortedPile;
use openbudget_api::UnsortedPayee;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;

use crate::routes::Navigation;
use crate::routes::Post;
use crate::routes::Route;
use crate::routes::budgets::entity_id::more::rules::month_key;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;

/// How many letters are left before the next page is fetched, so turning to
/// one never waits.
const AHEAD: usize = 5;
/// How many more piles each press shows.
const PILES: i64 = 50;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Load {
	#[default]
	Pending,
	Ready,
	Failed,
}

/// An envelope a letter can go in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Envelope {
	pub(super) id: String,
	pub(super) name: String,
	/// The group it is in on the Plan.
	pub(super) group: String,
}

/// The visible envelopes, in the Plan's order.
fn envelopes(month: &BudgetMonth) -> Vec<Envelope> {
	month
		.categories
		.iter()
		.filter(|group| !group.is_hidden)
		.flat_map(|group| {
			month
				.envelopes
				.iter()
				.filter(|row| {
					!row.envelope.is_hidden && Some(&row.envelope.category_id) == group.id.as_ref()
				})
				.filter_map(|row| {
					Some(Envelope {
						id: row.envelope.id.clone()?,
						name: row.envelope.name.clone(),
						group: group.name.clone(),
					})
				})
		})
		.collect()
}

/// A press that has gone through, kept so it can be undone from where it was
/// made.
#[derive(Clone)]
pub(super) struct Done {
	pub(super) said: String,
	/// The envelope it went in, for the drawing.
	pub(super) envelope: Option<String>,
	count: i64,
	/// The letter that was filed. `None` for a whole pile at once, after
	/// which the post is fetched again.
	letter: Option<UnsortedPayee>,
	undo: Value,
}

/// The pile of what was sorted without asking.
#[derive(Clone, Default)]
pub(super) struct Pile {
	pub(super) open: bool,
	pub(super) load: Load,
	pub(super) page: Option<SortedPage>,
	limit: i64,
}

#[derive(Clone, Default)]
pub(super) struct Desk {
	pub(super) load: Load,
	pub(super) letters: Vec<UnsortedPayee>,
	/// The letter being looked at.
	pub(super) at: usize,
	/// How many letters there are, with those not fetched yet.
	pub(super) letter_count: i64,
	cursor: Option<String>,
	/// Counts the reads of the letters: only the latest one's answer counts.
	reads: u64,
	fetching: bool,
	/// Whether the read on its way is of the whole post, whose answer takes
	/// the place of every letter here.
	from_top: bool,
	/// Whether focus was last sent to the letter, so that it follows when
	/// new post takes the place of an empty desk.
	on_letter: bool,
	as_of: String,
	pub(super) ready_count: i64,
	pub(super) locked_count: i64,
	pub(super) other_count: i64,
	pub(super) filed_count: i64,
	/// The envelope chosen for this letter instead of the suggestion.
	pub(super) picked: Option<Envelope>,
	pub(super) envelopes: Vec<Envelope>,
	pub(super) envelopes_load: Load,
	/// Whether the list of envelopes is open over the page.
	pub(super) choosing: bool,
	pub(super) busy: bool,
	pub(super) problem: Option<&'static str>,
	/// What a screen reader is told.
	pub(super) said: String,
	pub(super) done: Vec<Done>,
	/// How many payments the person has put away since opening the page.
	pub(super) put_away: i64,
	pub(super) pile: Pile,
	/// Counts the letters turned to, so each one arrives afresh.
	pub(super) turn: u64,
}

impl Desk {
	pub(super) fn letter(&self) -> Option<&UnsortedPayee> {
		self.letters.get(self.at)
	}

	/// Where the letter for the same payee is.
	fn find(&self, letter: &UnsortedPayee) -> Option<usize> {
		self.letters.iter().position(|other| {
			other.payee_id == letter.payee_id && other.description == letter.description
		})
	}

	/// Turns to the letter at `at`, wrapping round.
	fn turn_to(&mut self, at: usize) {
		self.at = if self.letters.is_empty() {
			0
		} else {
			at % self.letters.len()
		};
		self.picked = None;
		self.turn += 1;
	}
}

/// Where a letter goes and how sure that is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Destination {
	pub(super) id: String,
	pub(super) name: String,
	pub(super) reason: String,
	/// Whether making a rule of it is the natural next step.
	pub(super) steady: bool,
	pub(super) picked: bool,
}

impl Destination {
	pub(super) fn of(desk: &Desk, letter: &UnsortedPayee) -> Option<Self> {
		if let Some(picked) = &desk.picked {
			return Some(Self {
				id: picked.id.clone(),
				name: picked.name.clone(),
				reason: En.post_picked().to_owned(),
				steady: true,
				picked: true,
			});
		}
		let suggestion = letter.suggestion.as_ref()?;
		Some(Self {
			id: suggestion.envelope_id.clone(),
			name: suggestion.envelope_name.clone(),
			reason: suggestion.reason.clone(),
			steady: suggestion.steady,
			picked: false,
		})
	}
}

#[derive(Clone)]
pub(super) struct Screen {
	pub(super) route: Post,
	pub(super) navigation: Navigation,
	pub(super) session: Session,
	pub(super) generation: u64,
	pub(super) desk: RwSignal<Desk>,
	/// The letter's own heading.
	pub(super) to_letter: FocusRequest,
	/// The letter's main press.
	pub(super) to_press: FocusRequest,
	/// The last press's undo.
	pub(super) to_undo: FocusRequest,
	/// The button that opens the list of envelopes.
	pub(super) to_choose: FocusRequest,
	/// The way into the envelopes beside the letter.
	pub(super) to_beside: FocusRequest,
	/// Whether there is room for the envelopes beside the letter.
	pub(super) wide: bool,
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.navigation.current() == Route::Post(self.route.clone())
			&& self.desk.try_with_untracked(|_| ()).is_some()
	}

	/// Fetches the post from the top and, once, the envelopes. A desk that
	/// already has something on it keeps it until the answer comes.
	pub(super) fn fetch(&self) {
		if !self.active() {
			return;
		}
		let read = self.reading(true);
		self.desk.update(|desk| {
			desk.problem = None;
			if desk.load == Load::Failed {
				desk.load = Load::Pending;
			}
		});
		if self
			.desk
			.with_untracked(|desk| desk.envelopes_load != Load::Ready)
		{
			self.fetch_envelopes();
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let page = screen.page(None).await;
			if !screen.latest(read) {
				return;
			}
			let follow = screen
				.desk
				.with_untracked(|desk| desk.on_letter && desk.letters.is_empty());
			screen.desk.update(|desk| {
				desk.fetching = false;
				let Ok(page) = page else {
					if desk.load == Load::Ready {
						desk.problem = Some(En.post_load_failed());
					} else {
						desk.load = Load::Failed;
					}
					return;
				};
				desk.load = Load::Ready;
				let here = desk.letter().cloned();
				desk.letters = page.items;
				desk.letter_count = page.group_count;
				desk.cursor = page.next_cursor;
				desk.as_of = page.as_of;
				desk.ready_count = page.ready_count;
				desk.locked_count = page.locked_count;
				desk.other_count = page.other_count;
				desk.filed_count = page.filed_count;
				// The letter in front of the person stays there if it can.
				match here.and_then(|here| desk.find(&here)) {
					Some(at) => desk.at = at,
					None => desk.turn_to(0),
				}
			});
			if follow {
				screen.to_letter.request();
			}
		});
	}

	/// Starts a read of the letters, in place of one still on its way.
	fn reading(&self, from_top: bool) -> u64 {
		self.desk.update(|desk| {
			desk.reads += 1;
			desk.fetching = true;
			desk.from_top = from_top;
		});
		self.desk.with_untracked(|desk| desk.reads)
	}

	fn latest(&self, read: u64) -> bool {
		self.active() && self.desk.with_untracked(|desk| desk.reads == read)
	}

	async fn page(
		&self,
		cursor: Option<String>,
	) -> Result<openbudget_api::UnsortedPage, SessionError> {
		let entity = self.route.entity_id.clone();
		self.session
			.request(move |client, token| {
				let (entity, cursor) = (entity.clone(), cursor.clone());
				async move {
					client
						.unsorted_payments(&token, &entity, cursor.as_deref())
						.await
				}
			})
			.await
	}

	pub(super) fn fetch_envelopes(&self) {
		let Some(month) = month_key(&self.session, &self.route.entity_id) else {
			return;
		};
		self.desk.update(|desk| desk.envelopes_load = Load::Pending);
		let screen = self.clone();
		tasks::spawn(async move {
			let entity = screen.route.entity_id.clone();
			let month = screen
				.session
				.request(move |client, token| {
					let entity = entity.clone();
					async move { client.budget_month(&token, &entity, month).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.desk.update(|desk| match month {
				Ok(month) => {
					desk.envelopes = envelopes(&month);
					desk.envelopes_load = Load::Ready;
				}
				Err(_) => desk.envelopes_load = Load::Failed,
			});
		});
	}

	/// Fetches the next page while a few letters are still in hand.
	fn look_ahead(&self) {
		let cursor = self.desk.with_untracked(|desk| {
			(!desk.fetching && desk.at + AHEAD >= desk.letters.len())
				.then(|| desk.cursor.clone())
				.flatten()
		});
		let Some(cursor) = cursor else {
			return;
		};
		let read = self.reading(false);
		let screen = self.clone();
		tasks::spawn(async move {
			let page = screen.page(Some(cursor)).await;
			if !screen.latest(read) {
				return;
			}
			screen.desk.update(|desk| {
				desk.fetching = false;
				if let Ok(page) = page {
					desk.cursor = page.next_cursor;
					desk.letters.extend(page.items);
				}
			});
		});
	}

	fn focus_letter(&self) {
		self.desk.update(|desk| desk.on_letter = true);
		self.to_letter.request();
	}

	/// Brings the letters up to date after one was filed or put back. A read
	/// of the whole post that is still on its way began before that press, so
	/// its answer could undo it here: it starts again.
	fn catch_up(&self) {
		let again = self
			.desk
			.with_untracked(|desk| desk.letters.is_empty() || (desk.fetching && desk.from_top));
		if again {
			self.fetch();
		} else {
			self.look_ahead();
		}
	}

	/// Turns one letter on or back.
	pub(super) fn turn(&self, on: bool) {
		if self
			.desk
			.with_untracked(|desk| desk.busy || desk.letters.len() < 2)
		{
			return;
		}
		self.desk.update(|desk| {
			let step = if on { 1 } else { desk.letters.len() - 1 };
			desk.turn_to(desk.at + step);
		});
		self.focus_letter();
		self.look_ahead();
	}

	/// Goes to the envelopes: beside the letter, or over the page where there
	/// is no room for them.
	pub(super) fn choose(&self) {
		if self.wide {
			self.to_beside.request();
		} else {
			self.desk.update(|desk| desk.choosing = true);
		}
	}

	/// Chooses an envelope for this letter. Nothing is filed until a press
	/// says so, and focus goes to that press.
	pub(super) fn pick(&self, envelope: Envelope) {
		self.desk.update(|desk| {
			desk.picked = Some(envelope);
			desk.choosing = false;
		});
		self.to_press.request();
	}

	/// Sends one change, and hands its answer to `then`.
	fn send<T, Fut>(
		&self,
		send: impl Fn(Client, String) -> Fut + Clone + Send + Sync + 'static,
		then: impl FnOnce(&Self, T) + 'static,
	) where
		T: 'static,
		Fut: Future<Output = Result<T, Error>>,
	{
		if !self.active() || self.desk.with_untracked(|desk| desk.busy) {
			return;
		}
		self.desk.update(|desk| {
			desk.busy = true;
			desk.problem = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let answer = screen.session.request(send).await;
			if !screen.active() {
				return;
			}
			screen.desk.update(|desk| {
				desk.busy = false;
				desk.problem = answer.as_ref().err().map(|error| match error {
					SessionError::Request(Error::Server { status: 403, .. }) => En.post_view_only(),
					_ => En.post_failed(),
				});
			});
			if let Ok(answer) = answer {
				then(&screen, answer);
			}
		});
	}

	/// Files this letter, and with `always` makes it the payee's rule.
	pub(super) fn file(&self, always: bool) {
		let found = self.desk.with_untracked(|desk| {
			let letter = desk.letter()?.clone();
			let to = Destination::of(desk, &letter)?;
			Some((letter, to, desk.as_of.clone()))
		});
		let Some((letter, to, as_of)) = found else {
			return;
		};
		let entity = self.route.entity_id.clone();
		let (sent, envelope) = (letter.clone(), to.id.clone());
		self.send(
			move |client, token| {
				let (entity, letter, envelope, as_of) = (
					entity.clone(),
					sent.clone(),
					envelope.clone(),
					as_of.clone(),
				);
				async move {
					let filing = FilePayments {
						payee_id: letter.payee_id.as_deref(),
						description: letter.description.as_deref(),
						envelope_id: &envelope,
						remember: always,
						as_of: &as_of,
					};
					client.file_payments(&token, &entity, &filing).await
				}
			},
			move |screen, sorted: Sorted| {
				let said = if always {
					En.post_filed_always(sorted.count, &letter.name, &to.name)
				} else {
					En.post_filed(sorted.count, &letter.name, &to.name)
				};
				screen.desk.update(|desk| {
					let gone = desk.find(&letter);
					if let Some(gone) = gone {
						desk.letters.remove(gone);
						desk.letter_count -= 1;
						desk.ready_count = (desk.ready_count - letter.ready_count).max(0);
					}
					desk.turn_to(gone.unwrap_or(desk.at));
					desk.put_away += sorted.count;
					desk.said.clone_from(&said);
					desk.done.push(Done {
						said,
						envelope: Some(to.name),
						count: sorted.count,
						letter: Some(letter),
						undo: sorted.undo,
					});
				});
				screen.focus_letter();
				// With none left, more may have come in the meantime.
				screen.catch_up();
			},
		);
	}

	/// Files everything the person's own rules and choices already place.
	pub(super) fn file_known(&self) {
		let entity = self.route.entity_id.clone();
		let as_of = self.desk.with_untracked(|desk| desk.as_of.clone());
		self.send(
			move |client, token| {
				let (entity, as_of) = (entity.clone(), as_of.clone());
				async move { client.file_known_payments(&token, &entity, &as_of).await }
			},
			|screen, sorted: Sorted| {
				screen.whole(En.post_put_away(sorted.count), sorted.count, sorted.undo);
			},
		);
	}

	/// Takes `pile` back out of its envelope, or with `None` everything.
	pub(super) fn take_back(&self, pile: Option<SortedPile>) {
		let entity = self.route.entity_id.clone();
		self.send(
			move |client, token| {
				let (entity, pile) = (entity.clone(), pile.clone());
				async move {
					client
						.take_back_payments(&token, &entity, pile.as_ref())
						.await
				}
			},
			|screen, sorted: Sorted| {
				screen.whole(En.post_taken_back(sorted.count), 0, sorted.undo);
			},
		);
	}

	/// After a press that moved more than one letter.
	fn whole(&self, said: String, count: i64, undo: Value) {
		self.desk.update(|desk| {
			desk.put_away += count;
			desk.said.clone_from(&said);
			desk.done.push(Done {
				said,
				envelope: None,
				count,
				letter: None,
				undo,
			});
		});
		// What was pressed may be gone, and the way back is here.
		self.desk.update(|desk| desk.on_letter = false);
		self.to_undo.request();
		self.fetch();
		self.read_pile();
	}

	/// Undoes the last press.
	pub(super) fn undo(&self) {
		let Some(done) = self.desk.with_untracked(|desk| desk.done.last().cloned()) else {
			return;
		};
		let entity = self.route.entity_id.clone();
		let undo = done.undo.clone();
		self.send(
			move |client, token| {
				let (entity, undo) = (entity.clone(), undo.clone());
				async move { client.restore_sorting(&token, &entity, &undo).await }
			},
			move |screen, restored: openbudget_api::Restored| {
				let one = done.letter.is_some();
				screen.desk.update(|desk| {
					desk.done.pop();
					desk.put_away = (desk.put_away - done.count).max(0);
					desk.said = En.post_undone(restored.restored_count);
					if restored.kept_count > 0 {
						desk.said.push(' ');
						desk.said.push_str(&En.post_kept(restored.kept_count));
					}
					if let Some(letter) = done.letter {
						// A read that answered during the undo may have it already.
						let at = desk.find(&letter).unwrap_or_else(|| {
							let at = desk.at.min(desk.letters.len());
							desk.ready_count += letter.ready_count;
							desk.letters.insert(at, letter);
							desk.letter_count += 1;
							at
						});
						desk.turn_to(at);
					}
				});
				screen.focus_letter();
				if one {
					screen.catch_up();
				} else {
					screen.fetch();
					screen.read_pile();
				}
			},
		);
	}

	/// Opens or closes the pile of what is already sorted.
	pub(super) fn toggle_pile(&self) {
		self.desk.update(|desk| {
			desk.pile.open = !desk.pile.open;
			desk.pile.limit = PILES;
		});
		self.read_pile();
	}

	pub(super) fn more_piles(&self) {
		self.desk.update(|desk| desk.pile.limit += PILES);
		self.read_pile();
	}

	/// Reads the pile when it is open.
	pub(super) fn read_pile(&self) {
		let Some(limit) = self
			.desk
			.with_untracked(|desk| desk.pile.open.then_some(desk.pile.limit))
		else {
			return;
		};
		self.desk.update(|desk| {
			if desk.pile.page.is_none() {
				desk.pile.load = Load::Pending;
			}
		});
		let screen = self.clone();
		let entity = self.route.entity_id.clone();
		tasks::spawn(async move {
			let page = screen
				.session
				.request(move |client, token| {
					let entity = entity.clone();
					async move { client.sorted_payments(&token, &entity, limit).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			screen.desk.update(|desk| match page {
				Ok(page) => {
					desk.filed_count = page.entry_count;
					desk.pile.page = Some(page);
					desk.pile.load = Load::Ready;
				}
				Err(_) => desk.pile.load = Load::Failed,
			});
		});
	}
}
