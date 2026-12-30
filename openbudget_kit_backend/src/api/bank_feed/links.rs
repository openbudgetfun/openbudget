//! Which of the person's accounts each bank account feeds.

use openbudget_db::AccountValuation;
use openbudget_db::Connection as _;
use openbudget_db::Dialect;
use openbudget_db::HISTORY;
use openbudget_db::NewAccountValuation;
use openbudget_db::Statement;
use openbudget_db::Value as Sql;

use super::super::budget::household_writes as creators;
use super::record::midnight;
use super::*;

impl Intake {
	/// Makes a new account for `feed`, holding what the bank says it holds,
	/// and adds what the bank reported to it.
	///
	/// # Errors
	///
	/// `ValidationException` when it already feeds an account, also through
	/// someone else's connection.
	pub(crate) async fn open(&mut self, feed: &mut BankFeed) -> Result<()> {
		self.require_loose(feed).await?;
		let account = creators::create_account(
			self.tx(),
			&self.entity,
			self.user,
			creators::NewMoneyAccount {
				name: feed.name.clone(),
				kind: feed.kind.clone(),
				currency_code: feed.currency_code.clone(),
				balance_source: None,
				on_budget: matches!(feed.kind.as_str(), "checking" | "savings" | "creditCard"),
				institution_id: feed.institution_id,
				note: Some(format!("Imported from {}", label(&feed.provider))),
			},
		)
		.await?;
		self.start_from_balance(feed, &account)?;
		self.link(feed, &account).await?;
		self.settle(feed).await
	}

	/// Makes sure the person knows that `to`, which they already have, will
	/// be updated by `feed`, whose provider does not say what each bank
	/// account is. What the account is then says it.
	///
	/// # Errors
	///
	/// `ValidationException` with the reason `confirm` until they have, and
	/// `NotFoundException` for an account outside the budget.
	pub(super) async fn confirm(
		&self,
		feed: &mut BankFeed,
		to: Id<Account>,
		args: &Value,
	) -> Result<()> {
		let account = self.account(to).await?;
		if args["confirmed"] != true {
			return Err(ApiError {
				reason: Some("confirm"),
				..invalid(format!(
					"This bank account will add its transactions to {}. Confirm it first.",
					account.name
				))
			});
		}
		feed.kind = account.kind;
		Ok(())
	}

	/// Points `feed` at an account the person already has. What they typed
	/// there stands for the bank's own transactions where the two match, and
	/// the rest is added. An account with nothing in it starts from the
	/// bank's balance.
	///
	/// # Errors
	///
	/// `NotFoundException` for an account outside the budget, and
	/// `ValidationException` when either side is linked elsewhere, the
	/// currencies differ, or the account is closed or takes no transactions.
	pub(crate) async fn attach(&mut self, feed: &mut BankFeed, to: Id<Account>) -> Result<()> {
		let account = self.account(to).await?;
		if feed.account_id == Some(account.id) {
			return Ok(());
		}
		self.require_loose(feed).await?;
		if account.closed_at.is_some() {
			return Err(invalid("A closed account rejects imported transactions"));
		}
		if account.currency_code != feed.currency_code {
			return Err(invalid(format!(
				"{} is in {} and this bank account is in {}.",
				account.name, account.currency_code, feed.currency_code
			)));
		}
		if !takes_transactions(&account)
			&& !matches!(feed.kind.as_str(), "investment" | "otherAsset")
		{
			return Err(invalid(format!(
				"{} keeps a value rather than transactions, so this bank account cannot update it.",
				account.name
			)));
		}
		self.displace(&account).await?;
		self.release(feed, &account).await?;
		match self.register.opening_day(account.id).await? {
			Some(day) => self.start_on(feed, Some(day)),
			None => match self.first_day(&account).await? {
				Some(day) => self.start_on(feed, Some(day)),
				None => self.start_from_balance(feed, &account)?,
			},
		}
		self.link(feed, &account).await?;
		self.settle(feed).await
	}

	/// Attaches the one of `feeds` that suits `to`, a person's own account
	/// named while linking the bank. None or several suit it when the bank
	/// has no such account or more than one, and then the person chooses. An
	/// account that is already linked stays as it is.
	///
	/// # Errors
	///
	/// As [`Intake::attach`].
	pub(crate) async fn attach_only(
		&mut self,
		feeds: &mut [BankFeed],
		to: Id<Account>,
	) -> Result<()> {
		let account = self.account(to).await?;
		if self.live(&account).await?.0 {
			return Ok(());
		}
		let owed =
			|kind: &str| matches!(kind, "creditCard" | "loan" | "mortgage" | "otherLiability");
		let all = self.feeds().await?;
		let mut suits = feeds.iter_mut().filter(|feed| {
			feed.account_id.is_none()
				&& already(&all, feed).is_none()
				&& feed.currency_code == account.currency_code
				&& owed(&feed.kind) == owed(&account.kind)
				&& takes_transactions(&account)
					!= matches!(feed.kind.as_str(), "investment" | "otherAsset")
		});
		match (suits.next(), suits.next()) {
			(Some(feed), None) => self.attach(feed, to).await,
			_ => Ok(()),
		}
	}

	/// Stops `feed` from updating its account. Everything already added
	/// stays, and linking it again picks up from there.
	pub(crate) async fn unlink(&mut self, feed: &mut BankFeed) -> Result<()> {
		if let Some(account) = feed.account_id {
			// Entries whose row is gone were deleted by the person, and stay
			// deleted if the bank account is linked again.
			BankEntry::update()
				.filter(|b| {
					b.feed_id.eq(feed.id)
						& b.state
							.in_list(vec!["done".to_owned(), "changed".to_owned()])
						& b.transaction_id.is_null()
				})
				.set(|b| b.state, "ignored".to_owned())
				.run(self.tx())
				.await?;
			if feed.provider == PLAID {
				Account::update()
					.filter(|a| a.id.eq(account))
					.set(
						|a| a.plaid_connection_id,
						None::<Id<openbudget_db::PlaidConnection>>,
					)
					.set(|a| a.plaid_account_id, None::<String>)
					.run(self.tx())
					.await?;
			}
		}
		feed.account_id = None;
		feed.opens_on = None;
		feed.state = "ignored".into();
		feed.save(self.tx()).await?;
		Ok(())
	}

	/// Lets go of `connection`, which is ending.
	pub(crate) async fn disconnect(&mut self, connection: Uuid) -> Result<()> {
		Ok(release_connection(self.tx(), connection).await?)
	}

	/// Takes on an account that was linked before bank feeds were kept, with
	/// the transactions its link had already added.
	pub(crate) async fn adopt(&mut self, feed: &mut BankFeed, account: &Account) -> Result<()> {
		let rows = Transaction::query()
			.filter(|t| {
				t.account_id.eq(account.id)
					& t.kind.eq("standard".to_owned())
					& t.external_id.is_not_null()
			})
			.all(self.tx())
			.await?;
		let entries = rows
			.into_iter()
			.filter_map(|t| {
				// Rows from an imported file have an id of their own kind.
				let external_id = t.external_id.clone().filter(|id| !id.starts_with("csv:"))?;
				// The bank's figures were not kept, so a row changed since
				// it was added is taken to be as the person wants it.
				let untouched = (t.updated_at - t.created_at).abs() < chrono::Duration::seconds(1);
				Some(
					openbudget_db::NewBankEntry {
						entity_id: self.entity.id,
						feed_id: feed.id,
						external_id,
						transaction_id: Some(t.id),
						state: "done".into(),
						reason: None,
						joined: false,
						date: t.date,
						amount_minor: t.amount_minor,
						description: t.description.clone(),
						merchant: None,
						category: None,
						original_amount_minor: None,
						original_currency_code: None,
						pending: false,
						removed: false,
						seen_date: untouched.then_some(t.date),
						seen_amount_minor: untouched.then_some(t.amount_minor),
						seen_description: untouched.then_some(t.description),
					}
					.into_row(),
				)
			})
			.collect::<Vec<_>>();
		if !entries.is_empty() {
			openbudget_db::insert_many_fast(self.tx(), entries).await?;
		}
		let opens = self.register.opening_day(account.id).await?;
		self.start_on(feed, opens);
		self.link(feed, account).await?;
		// The link it had was up to date.
		feed.caught_up_at = Some(leptoskit_db::now());
		feed.save(self.tx()).await?;
		Ok(())
	}

	/// Puts the bank's own balance on the account `feed` updates: as what
	/// the bank reported, or as today's value of one that keeps values.
	pub(super) async fn show_balance(&self, feed: &BankFeed) -> Result<()> {
		let (Some(account), Some(balance), Some(at)) =
			(feed.account_id, feed.balance_minor, feed.balance_at)
		else {
			return Ok(());
		};
		let account = self.account(account).await?;
		if takes_transactions(&account) {
			Account::update()
				.filter(|a| a.id.eq(account.id))
				.set(|a| a.reported_balance_minor, Some(balance))
				.set(|a| a.reported_balance_at, Some(at))
				.run(self.tx())
				.await?;
			return Ok(());
		}
		let day = local_day(&self.entity, at)?;
		let today = AccountValuation::query()
			.filter(|v| v.account_id.eq(account.id) & v.valuation_date.eq(day))
			.first(self.tx())
			.await?;
		if let Some(mut value) = today {
			value.value_minor = balance;
			value.source = feed.provider.clone();
			value.save(self.tx()).await?;
		} else {
			NewAccountValuation {
				account_id: account.id,
				valuation_date: day,
				value_minor: balance,
				source: feed.provider.clone(),
				note: None,
			}
			.insert(self.tx())
			.await?;
		}
		creators::refresh_valuation(self.tx(), account.id).await
	}

	/// Every bank account of the budget.
	async fn feeds(&self) -> Result<Vec<BankFeed>> {
		Ok(BankFeed::query()
			.filter(|f| f.entity_id.eq(self.entity.id))
			.all(self.tx())
			.await?)
	}

	/// Refuses a bank account that already updates one of the person's, or
	/// does through someone else's connection.
	async fn require_loose(&self, feed: &BankFeed) -> Result<()> {
		let Some(current) = feed.account_id else {
			let Some(already) = already(&self.feeds().await?, feed) else {
				return Ok(());
			};
			let account = self.account(already).await?;
			return Err(invalid(format!(
				"This bank account already updates {}, through another person's connection.",
				account.name
			)));
		};
		let current = self.account(current).await?;
		Err(invalid(format!(
			"This bank account already updates {}. Unlink it there first.",
			current.name
		)))
	}

	/// Whether `account` has a link that still works, and its bank account.
	async fn live(&self, account: &Account) -> Result<(bool, Option<BankFeed>)> {
		let feed = BankFeed::query()
			.filter(|f| f.account_id.eq(Some(account.id)))
			.first(self.tx())
			.await?;
		// One linked before bank feeds were kept has only its own columns.
		let live = feed
			.as_ref()
			.map_or(account.plaid_connection_id.is_some(), |f| {
				f.connection_id.is_some()
			});
		Ok((live, feed))
	}

	/// Frees `account` from a link that has ended, and refuses one that has
	/// not.
	async fn displace(&self, account: &Account) -> Result<()> {
		let (live, old) = self.live(account).await?;
		if live {
			return Err(invalid(format!(
				"{} is already linked to a bank account. Unlink it first.",
				account.name
			)));
		}
		if let Some(mut old) = old {
			old.account_id = None;
			old.state = "ignored".into();
			old.save(self.tx()).await?;
		}
		Ok(())
	}

	/// Frees the entries of `feed` that are rows of some other account, or
	/// of one that was deleted, so that they can be added to `account`.
	async fn release(&self, feed: &BankFeed, account: &Account) -> Result<()> {
		let sql = "UPDATE bank_entry SET state='new', reason=NULL, transaction_id=NULL, joined=FALSE, \
			seen_date=NULL, seen_amount_minor=NULL, seen_description=NULL \
			WHERE feed_id=$1 AND state IN ('done','changed') AND (transaction_id IS NULL OR NOT EXISTS \
			(SELECT 1 FROM \"transaction\" t WHERE t.id=bank_entry.transaction_id AND t.account_id=$2))";
		self.tx()
			.execute(Statement {
				sql: dialect(self.tx().dialect(), sql),
				args: vec![Sql::Uuid(feed.id.uuid()), Sql::Uuid(account.id.uuid())],
			})
			.await?;
		Ok(())
	}

	/// The first day `account` has anything that counts.
	async fn first_day(&self, account: &Account) -> Result<Option<Day>> {
		Ok(Transaction::query()
			.filter(|t| t.account_id.eq(account.id) & t.kind.ne(HISTORY.to_owned()))
			.order_by(|t| t.date.asc())
			.first(self.tx())
			.await?
			.map(|t| t.date))
	}

	fn start_on(&self, feed: &mut BankFeed, day: Option<Day>) {
		feed.opens_on = day;
		feed.state = "linked".into();
	}

	/// Starts an empty account from what the bank says it holds. The entry
	/// for it waits for [`Intake::settle`], which knows what the bank has
	/// listed since.
	fn start_from_balance(&self, feed: &mut BankFeed, account: &Account) -> Result<()> {
		if feed.balance_minor.is_some() && takes_transactions(account) {
			let at = feed.balance_at.unwrap_or_else(leptoskit_db::now);
			let day = local_day(&self.entity, at)?;
			feed.opens_on = Some(match feed.provider.as_str() {
				// Monzo dates a payment by London's day, which can still be
				// the one before the budget's. What is paid until that day
				// ends is not in this balance, and has to count.
				MONZO => day.min(midnight(crate::monzo::day_in_london(at))),
				_ => day,
			});
			feed.state = "opening".into();
		} else {
			self.start_on(feed, None);
		}
		Ok(())
	}

	async fn link(&self, feed: &mut BankFeed, account: &Account) -> Result<()> {
		feed.account_id = Some(account.id);
		feed.caught_up_at = None;
		feed.save(self.tx()).await?;
		if account.institution_id.is_none() && feed.institution_id.is_some() {
			Account::update()
				.filter(|a| a.id.eq(account.id))
				.set(|a| a.institution_id, feed.institution_id)
				.run(self.tx())
				.await?;
		}
		if feed.provider == PLAID {
			Account::update()
				.filter(|a| a.id.eq(account.id))
				.set(
					|a| a.plaid_connection_id,
					feed.connection_id
						.map(Id::<openbudget_db::PlaidConnection>::from_uuid),
				)
				.set(|a| a.plaid_account_id, Some(feed.external_id.clone()))
				.run(self.tx())
				.await?;
		}
		self.show_balance(feed).await
	}
}

/// The account that the bank account behind `feed` already updates through
/// another connection, among `all` of the budget's. Two people who share a
/// joint account each see it through their own, and adding it twice would
/// count its money twice.
pub(super) fn already(all: &[BankFeed], feed: &BankFeed) -> Option<Id<Account>> {
	// Elsewhere an account has an id of its own in each connection, which
	// says nothing about another's.
	if feed.provider != MONZO || feed.account_id.is_some() {
		return None;
	}
	all.iter()
		.filter(|other| {
			other.id != feed.id
				&& other.provider == feed.provider
				&& other.external_id == feed.external_id
				&& other.connection_id.is_some()
		})
		.find_map(|other| other.account_id)
}

/// Lets go of `connection`, which is ending. The accounts it fed keep
/// everything; what it said about bank accounts that fed none goes. The
/// caller holds the budget.
pub(crate) async fn release_connection(
	tx: &Tx,
	connection: Uuid,
) -> std::result::Result<(), openbudget_db::DbError> {
	BankFeed::query()
		.filter(|f| f.connection_id.eq(Some(connection)) & f.account_id.is_null())
		.delete(tx)
		.await?;
	BankFeed::update()
		.filter(|f| f.connection_id.eq(Some(connection)))
		.set(|f| f.connection_id, None::<Uuid>)
		.run(tx)
		.await?;
	Ok(())
}

/// `sql` with its placeholders as `dialect` writes them.
pub(super) fn dialect(dialect: Dialect, sql: &str) -> String {
	if dialect == Dialect::Sqlite {
		sql.replace("::uuid", "").replace('$', "?")
	} else {
		sql.to_owned()
	}
}
