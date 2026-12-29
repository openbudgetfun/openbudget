//! One reader of a connection at a time, and its tokens.
//!
//! A refresh token works once. If two readers held the same one, the second
//! would be refused and the connection would end, so a reader first takes
//! the connection's lease, every write it makes checks that it still has
//! it, and it alone spends the refresh token. The lease is a row rather than
//! a lock, so nothing in the database waits while Monzo answers, and one
//! left behind by a server that stopped runs out by itself.

use leptoskit_db::Update;
use openbudget_db::Connection;
use openbudget_db::Db;
use serde::de::DeserializeOwned;

use super::client::Config;
use super::client::Fault;
use super::client::Granted;
use super::*;

/// How long a reader is presumed at work after it last wrote. Longer than
/// any one request to Monzo can take, waits included.
const LEASE: chrono::Duration = chrono::Duration::minutes(4);

/// A token this close to its end is replaced first.
const MARGIN: chrono::Duration = chrono::Duration::minutes(10);

/// How long the person has to approve in the Monzo app.
const APPROVAL: chrono::Duration = chrono::Duration::minutes(15);

/// Tries at saving new tokens: Monzo gives them once.
const SAVES: u32 = 5;

/// Why a read of a connection stopped.
#[derive(Debug)]
pub(super) enum Stop {
	/// Monzo will not give this to this token. What that means depends on
	/// what was asked for.
	Forbidden,
	/// The person has not approved it in the Monzo app yet.
	Unapproved,
	/// Monzo no longer lets it in. Only the person can connect it again.
	Ended,
	/// It is gone, or someone else reads it now.
	Lost,
	/// Whoever connected it can no longer edit the budget.
	Left,
	/// Something that may pass: Monzo or the database is not working.
	Later,
	/// It cannot be read as things are, for a reason the person can see.
	Refused(ApiError),
}

impl From<openbudget_db::DbError> for Stop {
	fn from(_: openbudget_db::DbError) -> Self {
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

impl From<Fault> for Stop {
	fn from(fault: Fault) -> Self {
		match fault {
			Fault::Unauthorized => Self::Ended,
			Fault::Forbidden => Self::Forbidden,
			Fault::Refused | Fault::Down => Self::Later,
		}
	}
}

/// A connection only the holder may read or change.
pub(super) struct Held {
	pub(super) row: MonzoConnection,
	lease: Uuid,
}

impl Held {
	/// Takes the connection `id`, or none when it is gone or being read.
	pub(super) async fn take(
		db: &Db,
		id: Id<MonzoConnection>,
	) -> std::result::Result<Option<Self>, Stop> {
		let (lease, now) = (Uuid::new_v4(), leptoskit_db::now());
		let taken = MonzoConnection::update()
			.filter(|c| c.id.eq(id) & (c.lease_until.is_null() | c.lease_until.lt(Some(now))))
			.set(|c| c.lease, Some(lease))
			.set(|c| c.lease_until, Some(now + LEASE))
			.run(db)
			.await?;
		if taken == 0 {
			return Ok(None);
		}
		Self::with(db, lease).await
	}

	/// Takes the connection whose sign-in `hash` is, from whoever is reading
	/// it. The sign-in must be `user`'s own and recent, and it is spent:
	/// a second call with it finds nothing.
	pub(super) async fn sign_in(
		db: &Db,
		user: User,
		hash: &str,
	) -> std::result::Result<Option<Self>, Stop> {
		let (lease, now) = (Uuid::new_v4(), leptoskit_db::now());
		let taken = MonzoConnection::update()
			.filter(|c| {
				c.sign_in_hash.eq(Some(hash.to_owned()))
					& c.user_id.eq(user)
					& c.sign_in_until.gt(Some(now))
			})
			.set(|c| c.sign_in_hash, None::<String>)
			.set(|c| c.sign_in_until, None::<Day>)
			.set(|c| c.lease, Some(lease))
			.set(|c| c.lease_until, Some(now + LEASE))
			.run(db)
			.await?;
		if taken == 0 {
			return Ok(None);
		}
		Self::with(db, lease).await
	}

	async fn with(db: &Db, lease: Uuid) -> std::result::Result<Option<Self>, Stop> {
		let row = MonzoConnection::query()
			.filter(|c| c.lease.eq(Some(lease)))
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
		to: impl FnOnce(Update<MonzoConnection>) -> Update<MonzoConnection>,
	) -> std::result::Result<(), Stop> {
		let mine = MonzoConnection::update()
			.filter(|c| c.id.eq(self.row.id) & c.lease.eq(Some(self.lease)))
			.set(|c| c.lease_until, Some(leptoskit_db::now() + LEASE));
		if to(mine).run(conn).await? == 0 {
			return Err(Stop::Lost);
		}
		Ok(())
	}

	/// Changes the connection for the last time and lets it go.
	pub(super) async fn release(
		self,
		db: &Db,
		to: impl FnOnce(Update<MonzoConnection>) -> Update<MonzoConnection>,
	) -> std::result::Result<(), Stop> {
		let done = MonzoConnection::update()
			.filter(|c| c.id.eq(self.row.id) & c.lease.eq(Some(self.lease)))
			.set(|c| c.lease, None::<Uuid>)
			.set(|c| c.lease_until, None::<Day>);
		to(done).run(db).await?;
		Ok(())
	}

	/// The client's ID and secret.
	pub(super) fn client(&self, config: &Config) -> std::result::Result<(String, String), Stop> {
		Ok(unseal(
			&self.row.client_ciphertext,
			&self.row.client_nonce,
			&config.key,
		)?)
	}

	fn tokens(&self, config: &Config) -> std::result::Result<(String, String), Stop> {
		let (Some(cipher), Some(nonce)) = (&self.row.tokens_ciphertext, &self.row.tokens_nonce)
		else {
			return Err(Stop::Ended);
		};
		Ok(unseal(cipher, nonce, &config.key)?)
	}

	/// An access token that still works, as far as is known here.
	pub(super) async fn access(
		&mut self,
		state: &BackendState,
		config: &Config,
	) -> std::result::Result<String, Stop> {
		let access = self.tokens(config)?.0;
		if self
			.row
			.access_until
			.is_some_and(|until| until > leptoskit_db::now() + MARGIN)
		{
			return Ok(access);
		}
		self.refresh(state, config).await
	}

	/// Asks Monzo for something.
	pub(super) async fn get<T: DeserializeOwned>(
		&mut self,
		state: &BackendState,
		config: &Config,
		path: &str,
		query: &[(&str, String)],
	) -> std::result::Result<T, Stop> {
		let access = self.access(state, config).await?;
		match config.get(&access, path, query).await {
			// It can stop working before its time, as when the person signs
			// in to the same client elsewhere.
			Err(Fault::Unauthorized) => {
				let access = self.refresh(state, config).await?;
				Ok(config.get(&access, path, query).await?)
			}
			answer => Ok(answer?),
		}
	}

	/// Spends the refresh token, and saves what Monzo gives for it before
	/// anything uses it.
	async fn refresh(
		&mut self,
		state: &BackendState,
		config: &Config,
	) -> std::result::Result<String, Stop> {
		let refresh = self.tokens(config)?.1;
		let (client, secret) = self.client(config)?;
		// Nobody else may be about to spend it too.
		self.change(&state.db, |row| row).await?;
		let granted = config
			.grant(&[
				("grant_type", "refresh_token"),
				("client_id", &client),
				("client_secret", &secret),
				("refresh_token", &refresh),
			])
			.await
			.map_err(|fault| match fault {
				Fault::Unauthorized | Fault::Refused => Stop::Ended,
				Fault::Forbidden | Fault::Down => Stop::Later,
			})?;
		self.keep(state, config, granted, false).await
	}

	/// Saves `granted`, sealed, and answers its access token. `fresh` when
	/// the person just signed in, so an approval in the Monzo app comes next.
	///
	/// # Errors
	///
	/// [`Stop::Refused`] for tokens that cannot be renewed, and any other
	/// when they could not be saved. Either way they are ended at Monzo:
	/// nothing else knows them.
	pub(super) async fn keep(
		&mut self,
		state: &BackendState,
		config: &Config,
		granted: Granted,
		fresh: bool,
	) -> std::result::Result<String, Stop> {
		let access = granted.access_token.clone();
		let kept = self.save(&state.db, config, granted, fresh).await;
		if kept.is_err() {
			let _ = config.log_out(&access).await;
		}
		kept.map(|()| access)
	}

	async fn save(
		&mut self,
		db: &Db,
		config: &Config,
		granted: Granted,
		fresh: bool,
	) -> std::result::Result<(), Stop> {
		let now = leptoskit_db::now();
		let Some(refresh) = granted.refresh_token.filter(|token| !token.is_empty()) else {
			return Err(Stop::Refused(invalid(NOT_CONFIDENTIAL)));
		};
		let sealed = seal(&(granted.access_token, refresh), &config.key)?;
		let until = now + chrono::Duration::seconds(granted.expires_in.clamp(0, 30 * 24 * 60 * 60));
		let mut tries = 1;
		loop {
			let saved = self
				.change(db, |row| {
					let row = row
						.set(|c| c.tokens_ciphertext, Some(sealed.ciphertext.clone()))
						.set(|c| c.tokens_nonce, Some(sealed.nonce.clone()))
						.set(|c| c.access_until, Some(until));
					if !fresh {
						return row;
					}
					row.set(|c| c.status, APPROVING.to_owned())
						.set(|c| c.approve_until, Some(now + APPROVAL))
						.set(|c| c.failing, false)
						// What an earlier sign-in asked Monzo to call is
						// asked for again with this one.
						.set(|c| c.hook_hash, None::<String>)
				})
				.await;
			match saved {
				Err(Stop::Later) if tries < SAVES => tokio::time::sleep(PAUSE * tries).await,
				saved => {
					saved?;
					break;
				}
			}
			tries += 1;
		}
		(self.row.tokens_ciphertext, self.row.tokens_nonce) =
			(Some(sealed.ciphertext), Some(sealed.nonce));
		self.row.access_until = Some(until);
		Ok(())
	}
}

/// Two secrets sealed together, so that neither can be stored without the
/// other.
pub(super) fn seal(pair: &(String, String), key: &str) -> Result<secret_box::Sealed> {
	secret_box::seal(&json!(pair).to_string(), key)
		.map_err(|_| ApiError::internal("Unable to seal Monzo credentials."))
}

/// Opens what [`seal`] sealed.
///
/// # Errors
///
/// `ValidationException` when the server's key is not the one they were
/// sealed with. They are kept: the right key still opens them.
pub(super) fn unseal(cipher: &str, nonce: &str, key: &str) -> Result<(String, String)> {
	secret_box::open(cipher, nonce, key)
		.ok()
		.and_then(|pair| serde_json::from_str(&pair).ok())
		.ok_or_else(|| invalid("The stored Monzo credentials could not be opened."))
}
