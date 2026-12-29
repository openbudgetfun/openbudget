//! One reader of a connection at a time, the requests it has left today, and
//! the sealed address.
//!
//! As for a Monzo connection, the lease is a row rather than a lock: nothing
//! in the database waits while the provider answers, every write checks that
//! the reader still has it, and one left behind by a server that stopped runs
//! out by itself. Here it also keeps the count of requests true, since only
//! whoever has the lease makes any.

use leptoskit_db::Update;
use openbudget_db::Connection;
use openbudget_db::Db;
use openbudget_db::DbError;
use openbudget_db::Json;
use openbudget_db::NewSimplefinConnection;

use super::super::address::AccessAddress;
use super::super::history::Walk;
use super::*;

/// How long a reader is presumed at work after it last wrote. Longer than
/// any one request can take.
const LEASE: chrono::Duration = chrono::Duration::minutes(4);

/// Tries at saving a new address: the provider gives it once.
const SAVES: u32 = 5;

/// Why a read of a connection stopped.
#[derive(Debug)]
pub(super) enum Stop {
	/// The provider no longer lets it in. Only a new token can.
	Ended,
	/// The person's subscription with the provider is unpaid.
	Lapsed,
	/// It is gone, or someone else reads it now.
	Lost,
	/// Whoever connected it can no longer edit the budget.
	Left,
	/// Something that may pass: the provider or the database is not working.
	Later,
	/// It cannot be read as things are, for a reason the person can see.
	Refused(ApiError),
}

impl From<DbError> for Stop {
	fn from(_: DbError) -> Self {
		Self::Later
	}
}

impl From<ApiError> for Stop {
	fn from(error: ApiError) -> Self {
		if error.status == axum::http::StatusCode::FORBIDDEN {
			Self::Left
		} else if error.status.is_client_error() {
			Self::Refused(error)
		} else {
			Self::Later
		}
	}
}

impl From<SimplefinError> for Stop {
	fn from(error: SimplefinError) -> Self {
		match error {
			SimplefinError::Reconnect => Self::Ended,
			SimplefinError::SubscriptionLapsed => Self::Lapsed,
			// The server stopped allowing the host, and may allow it again.
			SimplefinError::UnsupportedProvider => Self::Refused(error.into()),
			_ => Self::Later,
		}
	}
}

/// How many requests the connection has made on the day it is at `now`.
pub(super) fn made(row: &SimplefinConnection, now: Day) -> u32 {
	if row.requests_on == Some(midnight(now)) {
		row.requests_made.unsigned_abs()
	} else {
		0
	}
}

/// The start of the day, in UTC, that `at` is in.
pub(super) fn midnight(at: Day) -> Day {
	at.date_naive().and_time(chrono::NaiveTime::MIN).and_utc()
}

/// The status of a connection that works.
fn working(row: &SimplefinConnection) -> String {
	if row.last_synced_at.is_some() {
		LINKED
	} else {
		READING
	}
	.to_owned()
}

/// A connection only the holder may read or change.
pub(super) struct Held {
	pub(super) row: SimplefinConnection,
	lease: Uuid,
}

impl Held {
	/// Makes a connection for the token `hash` is of, which is about to be
	/// claimed.
	///
	/// # Errors
	///
	/// The database's, as when another connection has the same token.
	pub(super) async fn reserve(
		db: &Db,
		entity: Id<Entity>,
		user: User,
		hash: String,
	) -> std::result::Result<Self, DbError> {
		let lease = Uuid::new_v4();
		let row = NewSimplefinConnection {
			entity_id: entity,
			user_id: user,
			host: String::new(),
			access_ciphertext: None,
			access_nonce: None,
			token_hash: hash,
			status: CLAIMING.into(),
			walk_began_at: None,
			walk_reached_at: None,
			walk_empty: 0,
			requests_on: None,
			requests_made: 0,
			problems: Json(Vec::new()),
			lease: Some(lease),
			lease_until: Some(leptoskit_db::now() + LEASE),
			next_at: None,
			last_synced_at: None,
			failing: false,
		}
		.insert(db)
		.await?;
		Ok(Self { row, lease })
	}

	/// Takes the connection `id`, or none when it is gone or being read.
	pub(super) async fn take(
		db: &Db,
		id: Id<SimplefinConnection>,
	) -> std::result::Result<Option<Self>, Stop> {
		let (lease, now) = (Uuid::new_v4(), leptoskit_db::now());
		let taken = SimplefinConnection::update()
			.filter(|c| c.id.eq(id) & (c.lease_until.is_null() | c.lease_until.lt(Some(now))))
			.set(|c| c.lease, Some(lease))
			.set(|c| c.lease_until, Some(now + LEASE))
			.run(db)
			.await?;
		if taken == 0 {
			return Ok(None);
		}
		let row = SimplefinConnection::query()
			.filter(|c| c.id.eq(id) & c.lease.eq(Some(lease)))
			.first(db)
			.await?;
		Ok(row.map(|row| Self { row, lease }))
	}

	/// Changes the connection, and holds it a while longer.
	///
	/// # Errors
	///
	/// [`Stop::Lost`] when it is no longer this holder's.
	pub(super) async fn change(
		&self,
		conn: &impl Connection,
		to: impl FnOnce(Update<SimplefinConnection>) -> Update<SimplefinConnection>,
	) -> std::result::Result<(), Stop> {
		self.write(conn, Some(leptoskit_db::now() + LEASE), to)
			.await
	}

	/// Changes the connection for the last time and lets it go.
	pub(super) async fn release(
		self,
		db: &Db,
		to: impl FnOnce(Update<SimplefinConnection>) -> Update<SimplefinConnection>,
	) -> std::result::Result<(), Stop> {
		self.write(db, None, to).await
	}

	/// Changes the connection, and holds it until `until` or lets it go. `to`
	/// leaves the lease alone: PostgreSQL refuses a column that is set twice.
	async fn write(
		&self,
		conn: &impl Connection,
		until: Option<Day>,
		to: impl FnOnce(Update<SimplefinConnection>) -> Update<SimplefinConnection>,
	) -> std::result::Result<(), Stop> {
		let mine = SimplefinConnection::update()
			.filter(|c| c.id.eq(self.row.id) & c.lease.eq(Some(self.lease)))
			.set(|c| c.lease, until.map(|_| self.lease))
			.set(|c| c.lease_until, until);
		if to(mine).run(conn).await? == 0 {
			return Err(Stop::Lost);
		}
		Ok(())
	}

	/// Seals `access` and saves it, in place of any address the connection
	/// had, and lets the connection go. It is due to be read at once.
	///
	/// # Errors
	///
	/// When it could not be saved, or the connection went meanwhile. Nothing
	/// else knows the address, and then nothing does.
	pub(super) async fn keep(
		self,
		db: &Db,
		config: &Config,
		access: &AccessAddress,
		hash: String,
	) -> std::result::Result<(), Stop> {
		let sealed =
			secret_box::seal(access.expose_for_sealing(), &config.key).map_err(|_| Stop::Later)?;
		let mut tries = 1;
		loop {
			let saved = self
				.write(db, None, |row| {
					row.set(|c| c.access_ciphertext, Some(sealed.ciphertext.clone()))
						.set(|c| c.access_nonce, Some(sealed.nonce.clone()))
						.set(|c| c.token_hash, hash.clone())
						.set(|c| c.host, access.host().to_owned())
						.set(|c| c.status, working(&self.row))
						.set(|c| c.walk_began_at, None::<Day>)
						.set(|c| c.walk_reached_at, None::<Day>)
						.set(|c| c.walk_empty, 0)
						.set(|c| c.next_at, Some(leptoskit_db::now()))
						.set(|c| c.failing, false)
				})
				.await;
			match saved {
				Err(Stop::Later) if tries < SAVES => tokio::time::sleep(PAUSE * tries).await,
				Err(stop) => {
					self.give_up(db).await;
					return Err(stop);
				}
				Ok(()) => return Ok(()),
			}
			tries += 1;
		}
	}

	/// Lets go of a connection whose token could not be claimed: a new one
	/// goes, and one that was there stays as it was.
	pub(super) async fn give_up(self, db: &Db) {
		if self.row.status == CLAIMING {
			let _ = SimplefinConnection::query()
				.filter(|c| c.id.eq(self.row.id) & c.lease.eq(Some(self.lease)))
				.delete(db)
				.await;
		} else {
			let _ = self.release(db, |row| row).await;
		}
	}

	/// The address the banks are read at.
	pub(super) fn access(&self, config: &Config) -> std::result::Result<AccessAddress, Stop> {
		let (Some(cipher), Some(nonce)) = (&self.row.access_ciphertext, &self.row.access_nonce)
		else {
			return Err(Stop::Ended);
		};
		// Kept when it does not open: the right key still opens it.
		let address = secret_box::open(cipher, nonce, &config.key)
			.map_err(|_| invalid("The stored bank connection could not be opened."))?;
		Ok(config.client.reopen(&address)?)
	}

	/// Counts one request. It is counted before it is made, so one that was
	/// cut off still counts.
	pub(super) async fn count(&mut self, db: &Db, now: Day) -> std::result::Result<(), Stop> {
		let (day, made) = (midnight(now), made(&self.row, now) as i32 + 1);
		self.change(db, |row| {
			row.set(|c| c.requests_on, Some(day))
				.set(|c| c.requests_made, made)
		})
		.await?;
		(self.row.requests_on, self.row.requests_made) = (Some(day), made);
		Ok(())
	}

	/// The read under way, or a new one.
	pub(super) fn walk(&self, now: Day) -> Walk {
		match (self.row.walk_began_at, self.row.walk_reached_at) {
			(Some(began), Some(reached)) => {
				Walk::resume(began, reached, self.row.walk_empty.unsigned_abs())
			}
			_ => Walk::begin(now),
		}
	}

	/// Notes how far `walk` has got, and what stood in its way.
	pub(super) async fn note(
		&mut self,
		db: &Db,
		walk: Walk,
		troubles: Vec<SimplefinTrouble>,
	) -> std::result::Result<(), Stop> {
		self.change(db, |row| {
			row.set(|c| c.walk_began_at, Some(walk.began()))
				.set(|c| c.walk_reached_at, walk.reached())
				.set(|c| c.walk_empty, walk.empty_in_a_row() as i32)
				.set(|c| c.problems, Json(troubles.clone()))
				// It answers, so a subscription that had lapsed is paid.
				.set(|c| c.status, working(&self.row))
				.set(|c| c.failing, false)
		})
		.await?;
		self.row.problems = Json(troubles);
		Ok(())
	}
}
