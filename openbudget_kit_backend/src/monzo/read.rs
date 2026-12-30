//! Reading a connection: waiting for the approval in the Monzo app, then
//! everything Monzo has, then what changed since.
//!
//! Monzo gives every transaction for five minutes after the person approves,
//! and only the last 90 days from then on. So a first read asks for the
//! oldest first and saves each page as it comes: one that is interrupted
//! goes on from the last page saved, whoever goes on with it.

use openbudget_db::Institution;
use serde::Deserialize;

use super::client::Accounts;
use super::client::Balance;
use super::client::Config;
use super::client::PAGE;
use super::client::Page;
use super::client::Pots;
use super::client::RemoteAccount;
use super::held::Held;
use super::held::Stop;
use super::*;
use crate::api::bank_feed::BankAccount;
use crate::api::bank_feed::Intake;
use crate::api::bank_feed::Link;
use crate::api::bank_feed::MONZO;
use crate::api::bank_feed::Movement;
use crate::api::bank_feed::PENDING;

type Step<T> = std::result::Result<T, Stop>;

/// How far back Monzo still answers once an approval is old, a day inside
/// its own 90.
const RECENT: chrono::Duration = chrono::Duration::days(89);

/// How far before the last read the next one starts, for what Monzo changed
/// about payments that were no longer pending.
const AGAIN: chrono::Duration = chrono::Duration::days(3);

/// Before Monzo had any customer.
const BEFORE_MONZO: Day = Day::from_timestamp(1_420_070_400, 0).unwrap();

/// How long an approval and the first read are waited for here.
const WATCH: std::time::Duration = std::time::Duration::from_secs(25 * 60);

/// How many times the balance is read again when payments keep arriving
/// while they are being listed.
const ROUNDS: u32 = 4;

/// How a read went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Read {
	/// Everything Monzo has now is saved.
	Done,
	/// The person has yet to approve it in the Monzo app.
	Waiting,
	/// Someone else is reading it, or it is gone.
	Busy,
	/// Monzo no longer lets it in.
	Ended,
	/// It is tried again later.
	Failed,
}

/// Reads the connection `id` once, or again when Monzo says something new
/// happened meanwhile.
///
/// # Errors
///
/// `ValidationException` for a reason the person can do something about,
/// such as an archived budget. Everything else is a [`Read`].
pub(super) async fn read(
	state: &BackendState,
	config: &Config,
	id: Id<MonzoConnection>,
) -> Result<Read> {
	for _ in 0..3 {
		let mut held = match Held::take(&state.db, id).await {
			Ok(Some(held)) => held,
			Ok(None) => return Ok(Read::Busy),
			Err(_) => return Ok(Read::Failed),
		};
		let began = leptoskit_db::now();
		let read = look(state, config, &mut held).await;
		let approving = held.row.status == APPROVING;
		let overdue = held
			.row
			.approve_until
			.is_none_or(|until| until < leptoskit_db::now());
		let answer = match read {
			Ok(partial) => {
				let read = held
					.release(&state.db, |row| {
						row.set(|c| c.status, LINKED.to_owned())
							.set(|c| c.last_synced_at, Some(began))
							.set(|c| c.partial, partial)
							.set(|c| c.failing, false)
					})
					.await;
				if read.is_err() {
					Read::Failed
				} else {
					Read::Done
				}
			}
			Err(Stop::Unapproved) if approving && !overdue => {
				let _ = held.release(&state.db, |row| row).await;
				Read::Waiting
			}
			Err(Stop::Unapproved | Stop::Ended | Stop::Forbidden) => {
				let _ = held.release(&state.db, ended).await;
				Read::Ended
			}
			Err(Stop::Lost) => Read::Busy,
			Err(Stop::Left) => {
				leave::abandon(state, &held.row).await;
				Read::Ended
			}
			Err(Stop::Later) => {
				let _ = held
					.release(&state.db, |row| row.set(|c| c.failing, true))
					.await;
				Read::Failed
			}
			Err(Stop::Refused(error)) => {
				let _ = held
					.release(&state.db, |row| row.set(|c| c.failing, true))
					.await;
				return Err(error);
			}
		};
		if answer != Read::Done || !asked_since(state, id, began).await {
			return Ok(answer);
		}
	}
	Ok(Read::Done)
}

/// Access has ended: the tokens are of no use to anyone, and everything
/// already imported stays.
fn ended(row: leptoskit_db::Update<MonzoConnection>) -> leptoskit_db::Update<MonzoConnection> {
	row.set(|c| c.status, ENDED.to_owned())
		.set(|c| c.tokens_ciphertext, None::<String>)
		.set(|c| c.tokens_nonce, None::<String>)
		.set(|c| c.access_until, None::<Day>)
		.set(|c| c.approve_until, None::<Day>)
		.set(|c| c.failing, false)
}

async fn asked_since(state: &BackendState, id: Id<MonzoConnection>, began: Day) -> bool {
	MonzoConnection::query()
		.filter(|c| c.id.eq(id) & c.asked_at.gt(Some(began)))
		.exists(&state.db)
		.await
		.unwrap_or(false)
}

/// Waits for the approval in the Monzo app and reads everything the moment
/// it comes. The scheduled read takes over if this server stops first.
pub(super) async fn watch(state: &BackendState, config: &Config, id: Id<MonzoConnection>) {
	let until = tokio::time::Instant::now() + WATCH;
	while tokio::time::Instant::now() < until {
		// Monzo's five minutes are running, so a first read that failed goes
		// on at once.
		match read(state, config, id).await {
			Ok(Read::Waiting | Read::Busy) => tokio::time::sleep(PAUSE * 2).await,
			Ok(Read::Failed) => tokio::time::sleep(PAUSE * 5).await,
			_ => return,
		}
	}
}

/// One look at everything the connection reaches. Answers whether there are
/// older transactions Monzo no longer gives.
async fn look(state: &BackendState, config: &Config, held: &mut Held) -> Step<bool> {
	let accounts = match held.get::<Accounts>(state, config, "/accounts", &[]).await {
		Err(Stop::Forbidden) if held.row.status == APPROVING => return Err(Stop::Unapproved),
		answer => answer?.accounts,
	};
	if held.row.status == APPROVING {
		held.change(&state.db, |row| {
			row.set(|c| c.status, READING.to_owned())
				.set(|c| c.approve_until, None::<Day>)
		})
		.await?;
		held.row.status = READING.into();
	}
	let first = held.row.status == READING;
	crate::api::institutions::ensure_catalog_seeded(&state.db).await?;
	let bank = Institution::query()
		.filter(|i| i.slug.eq("monzo".to_owned()))
		.first(&state.db)
		.await?
		.map(|i| i.id);
	let mut partial = false;
	let mut seen = Vec::new();
	for account in accounts {
		let Some(name) = name(&account) else {
			continue;
		};
		let mut one = One {
			state,
			config,
			held: &mut *held,
			account: &account,
			name,
			bank,
			first,
		};
		partial |= !one.read().await?;
		seen.push(account.id);
	}
	if let (true, Some(account)) = (first, held.row.account_id) {
		attach(state, held, account).await?;
	}
	if held.row.hook_hash.is_none() {
		hook(state, config, held, &seen).await?;
	}
	Ok(partial)
}

/// What a person calls an account of Monzo's, or none for one that is closed
/// or whose money is not in its transactions.
fn name(account: &RemoteAccount) -> Option<&'static str> {
	match account.kind.as_str() {
		_ if account.closed => None,
		"uk_retail" | "" => Some("Monzo"),
		"uk_retail_joint" => Some("Monzo joint account"),
		"uk_business" => Some("Monzo Business"),
		_ => None,
	}
}

/// Points Monzo at the account the person named while linking, when only one
/// of its accounts suits it. Otherwise they choose.
async fn attach(state: &BackendState, held: &mut Held, account: Id<Account>) -> Step<()> {
	let mut intake = begin(state, held).await?;
	let mut feeds = BankFeed::query()
		.filter(|f| f.connection_id.eq(Some(held.row.id.uuid())))
		.all(intake.tx())
		.await?;
	match intake.attach_only(&mut feeds, account).await {
		Ok(()) => {
			intake.finish(state).await?;
		}
		// It cannot take them after all, so the person chooses another.
		Err(error) if error.status.is_client_error() => drop(intake),
		Err(error) => return Err(error.into()),
	}
	held.change(&state.db, |row| {
		row.set(|c| c.account_id, None::<Id<Account>>)
	})
	.await
}

/// Asks Monzo to say when there is something new, at an address nobody else
/// can guess. Without it the scheduled read still finds everything, so a
/// refusal is only tried again next time.
async fn hook(
	state: &BackendState,
	config: &Config,
	held: &mut Held,
	accounts: &[String],
) -> Step<()> {
	let Some(address) = &config.hooks else {
		return Ok(());
	};
	let access = held.access(state, config).await?;
	let key = random();
	held.change(&state.db, |row| {
		row.set(|c| c.hook_hash, Some(digest(&key)))
	})
	.await?;
	for account in accounts {
		let asked = match config.unhook(&access, account).await {
			Ok(()) => {
				config
					.hook(&access, account, &format!("{address}{key}"))
					.await
			}
			refused => refused,
		};
		if asked.is_err() {
			return held
				.change(&state.db, |row| row.set(|c| c.hook_hash, None::<String>))
				.await;
		}
	}
	Ok(())
}

/// The budget, held for writing by the connection's reader. Whoever
/// connected it must still be able to edit the budget.
async fn begin(state: &BackendState, held: &Held) -> Step<Intake> {
	let intake = Intake::begin(state, held.row.user_id, held.row.entity_id).await?;
	intake.require_active()?;
	held.change(intake.tx(), |row| row).await?;
	Ok(intake)
}

/// What an account holds outside its pots, and in them.
#[derive(Clone, PartialEq, Eq)]
struct Holding {
	available: i64,
	pots: i64,
	currency: String,
}

/// How far a read of one account has got.
struct Reach {
	/// Where the next request starts.
	from: Day,
	/// Whether everything before `from` is saved too.
	whole: bool,
}

/// Reading one account.
struct One<'a> {
	state: &'a BackendState,
	config: &'a Config,
	held: &'a mut Held,
	account: &'a RemoteAccount,
	name: &'static str,
	bank: Option<Id<Institution>>,
	first: bool,
}

impl One<'_> {
	/// Saves what is new, and answers whether everything Monzo ever had for
	/// this account is now saved.
	async fn read(&mut self) -> Step<bool> {
		let began = leptoskit_db::now();
		let mut holding = self.holding().await?;
		let feed = self.feed(&holding).await?;
		let from = self.start(&feed).await?;
		let mut reach = Reach {
			from,
			whole: feed.read_to.is_none_or(|read_to| from <= read_to),
		};
		// The balance is read on both sides of the list. When it did not
		// move, it includes what was listed and nothing else.
		let mut steady_at = None;
		for _ in 0..ROUNDS {
			self.list(&feed, &mut reach).await?;
			let asked = leptoskit_db::now();
			let again = self.holding().await?;
			steady_at = (again == holding).then_some(asked);
			holding = again;
			if steady_at.is_some() {
				break;
			}
			reach.from -= chrono::Duration::minutes(1);
		}
		self.settle(&holding, steady_at, reach.whole.then_some(began))
			.await?;
		Ok(reach.whole)
	}

	async fn holding(&mut self) -> Step<Holding> {
		let account = self.account.id.clone();
		let balance = self
			.held
			.get::<Balance>(
				self.state,
				self.config,
				"/balance",
				&[("account_id", account.clone())],
			)
			.await?;
		let pots = match self
			.held
			.get::<Pots>(
				self.state,
				self.config,
				"/pots",
				&[("current_account_id", account)],
			)
			.await
		{
			// Monzo's own total can include the pots of the person's other
			// accounts, so this account's are added up instead.
			Ok(pots) => pots
				.pots
				.iter()
				.filter(|pot| !pot.deleted && pot.currency == balance.currency)
				.map(|pot| pot.balance)
				.sum(),
			Err(Stop::Forbidden) => balance.total_balance - balance.balance,
			Err(stop) => return Err(stop),
		};
		Ok(Holding {
			available: balance.balance,
			pots,
			currency: balance.currency,
		})
	}

	fn link(&self) -> Link {
		Link {
			provider: MONZO,
			connection: self.held.row.id.uuid(),
			// Monzo's ids are the same whichever client asks.
			lasting: true,
		}
	}

	/// The account as Monzo has it, with a balance when that is known to
	/// include exactly what was listed. That is since `steady_at`, the moment
	/// before Monzo was asked for it, so a payment it does not include is
	/// never from before it.
	fn seen(&self, holding: &Holding, steady_at: Option<Day>) -> BankAccount {
		BankAccount {
			external_id: self.account.id.clone(),
			name: self.name.into(),
			kind: "checking",
			currency_code: holding.currency.clone(),
			institution: self.bank,
			// Money put in a pot is still the person's, and moving it there
			// is not spending, so pots are part of the balance.
			balance: steady_at.map(|at| (holding.available + holding.pots, at)),
			aside_minor: steady_at.map(|_| holding.pots),
		}
	}

	async fn feed(&mut self, holding: &Holding) -> Step<BankFeed> {
		let mut intake = begin(self.state, self.held).await?;
		let (feed, _) = intake
			.bank_account(&self.link(), &self.seen(holding, None))
			.await?;
		intake.finish(self.state).await?;
		Ok(feed)
	}

	/// Where to start: after everything saved, but early enough to meet the
	/// payments Monzo may have changed since.
	async fn start(&self, feed: &BankFeed) -> Step<Day> {
		let now = leptoskit_db::now();
		let Some(read_to) = feed.read_to else {
			return Ok(self.account.created.unwrap_or(BEFORE_MONZO) - chrono::Duration::days(1));
		};
		let pending = BankEntry::query()
			.filter(|b| {
				b.feed_id.eq(feed.id)
					& b.pending.eq(true)
					& b.removed.eq(false)
					& b.date.gt(now - PENDING)
			})
			.order_by(|b| b.date.asc())
			.first(&self.state.db)
			.await?
			.map_or(now, |b| b.date - chrono::Duration::days(1));
		let last = self.held.row.last_synced_at.unwrap_or(read_to);
		Ok(if self.first {
			(last.min(read_to) - AGAIN).min(pending)
		} else {
			(last - AGAIN).min(pending).max(now - RECENT)
		})
	}

	/// Saves every transaction from `reach.from` on, a page at a time.
	async fn list(&mut self, feed: &BankFeed, reach: &mut Reach) -> Step<()> {
		let (mut after, mut before) = (None::<String>, None::<Day>);
		loop {
			let mut query = vec![
				("account_id", self.account.id.clone()),
				("expand[]", "merchant".to_owned()),
				("limit", PAGE.to_string()),
				("since", after.clone().unwrap_or_else(|| iso(reach.from))),
			];
			query.extend(before.map(|before| ("before", iso(before))));
			let page = match self
				.held
				.get::<Page>(self.state, self.config, "/transactions", &query)
				.await
			{
				// The five minutes are over. What is older stays at Monzo
				// until the person connects again.
				Err(Stop::Forbidden) if reach.from < leptoskit_db::now() - RECENT => {
					(after, before) = (None, None);
					reach.from = leptoskit_db::now() - RECENT + chrono::Duration::hours(1);
					reach.whole = false;
					continue;
				}
				page => page?.transactions,
			};
			let said = page
				.iter()
				.map(|raw| Said::read(raw.get(), &feed.currency_code))
				.collect::<Vec<_>>();
			let mut made = said.iter().filter_map(Said::made);
			let first = made.next();
			let last = made.next_back().or(first);
			let newest = first.max(last).map(|(at, _)| at);
			// Monzo lists the oldest first. It does not promise to, so the
			// other order is read backwards, and counts once it is complete.
			let forwards = first.map(|(at, _)| at) <= last.map(|(at, _)| at) && before.is_none();
			let next = last.map(|(at, id)| (at, id.to_owned()));
			let full = page.len() >= PAGE;
			let read_to = newest.filter(|_| reach.whole && forwards);
			self.save(feed, said, read_to).await?;
			if !full {
				return Ok(());
			}
			let Some((at, id)) = next else {
				return Err(Stop::Later);
			};
			if forwards {
				if after.as_ref() == Some(&id) {
					return Err(Stop::Later);
				}
				reach.from = reach.from.max(at);
				after = Some(id);
			} else {
				if before.is_some_and(|before| at >= before) {
					return Err(Stop::Later);
				}
				before = Some(at);
			}
		}
	}

	async fn save(&mut self, feed: &BankFeed, said: Vec<Said>, read_to: Option<Day>) -> Step<()> {
		let mut intake = begin(self.state, self.held).await?;
		let (mut movements, mut nothing) = (Vec::new(), Vec::new());
		for one in said {
			match one {
				Said::Money(_, movement) => movements.push(movement),
				Said::Nothing(_, id) => nothing.push(id),
				Said::Unread => intake.skip(),
			}
		}
		intake.record(feed, movements).await?;
		intake.withdraw(&[feed.id], &nothing).await?;
		if let Some(at) = read_to {
			// Not from the feed as it was read before this list began: the
			// person may have pointed it at an account since.
			BankFeed::update()
				.filter(|f| f.id.eq(feed.id) & (f.read_to.is_null() | f.read_to.lt(Some(at))))
				.set(|f| f.read_to, Some(at))
				.run(intake.tx())
				.await?;
		}
		intake.finish(self.state).await?;
		Ok(())
	}

	/// Brings the person's account up to date with everything saved, which
	/// is all Monzo had at `read_to`.
	async fn settle(
		&mut self,
		holding: &Holding,
		steady_at: Option<Day>,
		read_to: Option<Day>,
	) -> Step<()> {
		for settling in [true, false] {
			let mut intake = begin(self.state, self.held).await?;
			let (mut feed, _) = intake
				.bank_account(&self.link(), &self.seen(holding, steady_at))
				.await?;
			feed.read_to = feed.read_to.max(read_to);
			feed.save(intake.tx()).await?;
			intake.listed(&mut feed).await?;
			if settling {
				match intake.settle(&mut feed).await {
					// Such as when the person closed the account. What Monzo
					// said is kept, and the other accounts go on.
					Err(error) if error.status.is_client_error() => continue,
					settled => settled?,
				}
			}
			intake.finish(self.state).await?;
			break;
		}
		Ok(())
	}
}

fn iso(at: Day) -> String {
	at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[derive(Deserialize)]
struct Row {
	id: String,
	created: Day,
	amount: i64,
	currency: String,
	description: Option<String>,
	/// Its id, or all of it when asked for.
	merchant: Option<Value>,
	/// The person or business a transfer is with.
	counterparty: Option<Value>,
	category: Option<String>,
	/// Empty until the payment settles.
	settled: Option<String>,
	/// Only on a payment that was refused.
	decline_reason: Option<String>,
	/// What was charged where it was spent.
	local_amount: Option<i64>,
	local_currency: Option<String>,
	scheme: Option<String>,
}

/// What a transaction of Monzo's is to a budget, and when it was made.
#[derive(Debug)]
enum Said {
	Money(Day, Movement),
	/// Nothing left or came in: it was declined, it moved between the
	/// account and one of its pots, or it was for nothing.
	Nothing(Day, String),
	/// Not something this can read.
	Unread,
}

impl Said {
	fn read(raw: &str, currency: &str) -> Self {
		let Ok(row) = serde_json::from_str::<Row>(raw) else {
			return Self::Unread;
		};
		if row.currency != currency {
			return Self::Unread;
		}
		let text = |text: Option<String>| {
			text.map(|text| text.trim().to_owned())
				.filter(|text| !text.is_empty())
		};
		let description = text(row.description).unwrap_or_default();
		let declined = text(row.decline_reason).is_some();
		// A move to or from a pot is described by the pot's id, and nothing
		// else is.
		let pot = row.scheme.as_deref() == Some("uk_retail_pot") || description.starts_with("pot_");
		if declined || pot || row.amount == 0 {
			return Self::Nothing(row.created, row.id);
		}
		let named = |value: Option<Value>| text(value?.get("name")?.as_str().map(str::to_owned));
		let original = row
			.local_amount
			.zip(text(row.local_currency))
			.filter(|(_, code)| code != currency)
			.and_then(|(minor, code)| {
				Some((
					minor,
					openbudget_money::currency_for_code(&code)?.code.to_owned(),
				))
			});
		Self::Money(
			row.created,
			Movement {
				external_id: row.id,
				date: day_in_london(row.created),
				amount_minor: row.amount,
				description,
				merchant: named(row.merchant).or_else(|| named(row.counterparty)),
				category: text(row.category),
				pending: text(row.settled).is_none(),
				original,
			},
		)
	}

	fn made(&self) -> Option<(Day, &str)> {
		match self {
			Self::Money(at, movement) => Some((*at, &movement.external_id)),
			Self::Nothing(at, id) => Some((*at, id)),
			Self::Unread => None,
		}
	}
}

/// The day it was where Monzo's customers bank, as its app shows it.
pub(crate) fn day_in_london(at: Day) -> chrono::NaiveDate {
	jiff::Timestamp::from_second(at.timestamp())
		.and_then(|at| at.in_tz("Europe/London"))
		.ok()
		.and_then(|at| {
			chrono::NaiveDate::from_ymd_opt(
				at.year().into(),
				at.month().unsigned_abs().into(),
				at.day().unsigned_abs().into(),
			)
		})
		.unwrap_or_else(|| at.date_naive())
}
