//! Cursor paging and the ruled register grid.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::Arc;

use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::NativeEvent;
use leptoskit::native::NativeEventSlot;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use crate::remember_keyed;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::Account;
use openbudget_api::RecurringReference;
use openbudget_api::TransactionKind;
use openbudget_api::TransactionQuery;
use openbudget_api::TransactionStatus;
use openbudget_api::TransactionView;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::Balances;
use super::Context;
use super::bank;
use super::changes::Mutation;
use super::load_balances;
use super::pencil;
use super::selection::Selected;
use super::selection::{self};
use super::view::ViewOptions;
use crate::components::balances::budget_amount;
use crate::components::calm;
use crate::components::calm::Line;
use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::routes::Accounts;
use crate::services::tasks;
use crate::theme::*;

pub(super) const ROW: &str =
	"min-w-0 flex-row items-center gap-2 px-4 min-[600px]:px-6 min-[900px]:pl-2 min-[900px]:pr-6";
pub(super) const DATE: &str = "w-[4.75rem] shrink-0";
pub(super) const PAYEE: &str = "min-w-0 flex-[5]";
pub(super) const CATEGORY: &str = "min-w-0 flex-[4]";
/// The balance after each row, on the table width. Figures take the width
/// they need, so a wide window gives its room to Payee and Category rather
/// than to air between them and the amounts.
pub(super) const BALANCE: &str = "min-w-0 flex-[2] max-w-[8.5rem] items-end";
pub(super) const MONEY: &str = "min-w-0 shrink-0 items-end min-[900px]:flex-[2] min-[900px]:max-w-[7.5rem]";
pub(super) const CHECK: &str = "hidden w-5 shrink-0 items-center min-[900px]:flex";
pub(super) const CLEARED: &str = "w-[3.5rem] shrink-0 items-center";
/// The inline add row's actions: Save, Save and add another (a plus), More
/// and Close, on the add row's second line.
pub(super) const ENTRY_ACTIONS: &str = "shrink-0 pl-2";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Filter {
	#[default]
	All,
	Uncleared,
	Uncategorised,
	Month,
	Transfers,
	Income,
	Spending,
	Flagged,
	Reconciled,
}

impl Filter {
	const ALL: [Self; 9] = [
		Self::All,
		Self::Uncleared,
		Self::Uncategorised,
		Self::Month,
		Self::Transfers,
		Self::Income,
		Self::Spending,
		Self::Flagged,
		Self::Reconciled,
	];

	fn from_address(address: Option<&str>) -> Self {
		Self::ALL
			.into_iter()
			.find(|filter| filter.address() == address)
			.unwrap_or_default()
	}

	fn address(self) -> Option<&'static str> {
		match self {
			Self::All => None,
			Self::Uncleared => Some("uncleared"),
			Self::Uncategorised => Some("uncategorised"),
			Self::Month => Some("month"),
			Self::Transfers => Some("transfers"),
			Self::Income => Some("income"),
			Self::Spending => Some("spending"),
			Self::Flagged => Some("flagged"),
			Self::Reconciled => Some("reconciled"),
		}
	}

	fn label(self) -> &'static str {
		match self {
			Self::All => "All",
			Self::Uncleared => "Uncleared",
			Self::Uncategorised => "Uncategorised",
			Self::Month => "This month",
			Self::Transfers => "Transfers",
			Self::Income => En.register_filter_income(),
			Self::Spending => En.register_filter_expense(),
			Self::Flagged => En.register_filter_flagged(),
			Self::Reconciled => En.register_filter_reconciled(),
		}
	}

	fn query(
		self,
		route: &Accounts,
		id: &str,
		search: &str,
		today: Option<NaiveDate>,
	) -> TransactionQuery {
		let mut query = TransactionQuery::new(&route.entity_id);
		query.account_id = Some(id.to_owned());
		query.search = (!search.is_empty()).then(|| search.to_owned());
		match self {
			Self::Uncleared => query.status = Some(TransactionStatus::Uncleared),
			Self::Reconciled => query.status = Some(TransactionStatus::Reconciled),
			Self::Uncategorised => query.uncategorized_only = true,
			Self::Month => {
				if let Some(first) = today.and_then(|today| today.with_day(1)) {
					query.from_date = Some(wire_day(first));
					query.to_date = first
						.checked_add_months(chrono::Months::new(1))
						.and_then(|next| next.pred_opt())
						.map(wire_day);
				}
			}
			Self::All | Self::Transfers | Self::Income | Self::Spending | Self::Flagged => {}
		}
		query
	}

	/// The filters the server cannot apply, kept to on the rows it returns.
	fn keeps(self, row: &TransactionView) -> bool {
		let amount = row.transaction.amount_minor;
		match self {
			Self::Transfers => row.transfer_peer.is_some(),
			Self::Income => row.transfer_peer.is_none() && amount > 0,
			Self::Spending => row.transfer_peer.is_none() && amount < 0,
			Self::Flagged => row.transaction.flag.is_some(),
			_ => true,
		}
	}
}

pub(super) fn wire_day(day: NaiveDate) -> String {
	format!("{day}T00:00:00.000Z")
}

pub(super) fn date(value: &str) -> Option<NaiveDate> {
	let bytes = value.as_bytes();
	if bytes.len() >= 10
		&& bytes[4] == b'-'
		&& bytes[7] == b'-'
		&& (bytes.len() == 10 || bytes[10] == b'T')
		&& bytes[..4].iter().all(u8::is_ascii_digit)
		&& bytes[5..7].iter().all(u8::is_ascii_digit)
		&& bytes[8..10].iter().all(u8::is_ascii_digit)
	{
		let year = (bytes[0] - b'0') as i32 * 1000
			+ (bytes[1] - b'0') as i32 * 100
			+ (bytes[2] - b'0') as i32 * 10
			+ (bytes[3] - b'0') as i32;
		let month = (bytes[5] - b'0') as u32 * 10 + (bytes[6] - b'0') as u32;
		let day = (bytes[8] - b'0') as u32 * 10 + (bytes[9] - b'0') as u32;
		return NaiveDate::from_ymd_opt(year, month, day);
	}
	NaiveDate::parse_from_str(value.split('T').next()?, "%Y-%m-%d").ok()
}

pub(super) fn title(row: &TransactionView) -> String {
	if row.transaction.kind == Some(TransactionKind::OpeningBalance) {
		return "Opening balance".into();
	}
	row.transaction
		.description
		.as_ref()
		.filter(|description| !description.trim().is_empty())
		.cloned()
		.or_else(|| {
			row.transfer_peer.as_ref().map(|peer| {
				let direction = if row.transaction.amount_minor < 0 {
					"to"
				} else {
					"from"
				};
				format!("Transfer {direction} {}", peer.account_name)
			})
		})
		.or_else(|| row.payee_name.clone())
		.unwrap_or_else(|| "No description".into())
}

#[derive(Clone, Default)]
struct Page {
	/// Only a reload started after an uncertain save counts toward review.
	review: Option<Arc<()>>,
	rows: Arc<Vec<TransactionView>>,
	cursor: Option<String>,
	loading: bool,
	failed: bool,
	loaded: bool,
	pages: usize,
	request: u64,
}

#[derive(Clone)]
pub(super) struct Ledger {
	pub(super) ctx: Context,
	pub(super) account: Arc<Account>,
	pub(super) wide: bool,
	pub(super) docked: bool,
	pub(super) selected: RwSignal<Selected>,
	pub(super) focus: FocusRequest,
	pub(super) bulk_focus: FocusRequest,
	pub(super) categories: RwSignal<Vec<RecurringReference>>,
	page: RwSignal<Page>,
	balances: RwSignal<Balances>,
	filter: Filter,
	search: String,
	search_lower: String,
	amount_search: Option<i64>,
	expanded: RwSignal<Vec<String>>,
	/// The account's sort, date range, flag colour and reconciled rows.
	pub(super) view: RwSignal<ViewOptions>,
	/// The CSV shown to copy where it cannot be downloaded.
	pub(super) exported: RwSignal<Option<String>>,
	/// Which of the checked rows' Flag and Delete choices is open.
	pub(super) bulk: RwSignal<Option<selection::Bulk>>,
}

impl Ledger {
	pub(super) fn new(
		ctx: &Context,
		account: &Account,
		id: &str,
		balances: RwSignal<Balances>,
		wide: bool,
	) -> Self {
		let scope = (ctx.session.generation(), &ctx.route.entity_id);
		let search = ctx.route.q.as_deref().unwrap_or_default().trim().to_owned();
		let search_lower = search.to_lowercase();
		let filter = Filter::from_address(ctx.route.f.as_deref());
		let view = remember_keyed(&(&scope, id, "view"), ViewOptions::default);
		let narrowing = view.with(ViewOptions::key);
		let key = (&scope, id, &search, ctx.route.f.as_deref(), narrowing);
		let ledger = Self {
			ctx: ctx.clone(),
			account: Arc::new(account.clone()),
			wide,
			docked: super::docked_register(),
			selected: remember_keyed(&(&scope, id), Selected::default),
			focus: FocusRequest::new(),
			bulk_focus: FocusRequest::new(),
			search: search.clone(),
			search_lower,
			filter,
			page: remember_keyed(&key, Page::default),
			balances,
			categories: remember_keyed(&scope, Vec::new),
			expanded: remember_keyed(&(&scope, id), Vec::new),
			view,
			exported: remember_keyed(&(&scope, id, "export"), || None),
			bulk: remember_keyed(&(&scope, id, "bulk"), || None),
			amount_search: openbudget_money::parse_minor_units(
				&search,
				openbudget_money::currency_decimals_for_code(&account.currency_code),
			),
		};
		remember_keyed(&key, || {
			ledger.load(false);
			true
		});
		// Jot added or took back a transaction: the rows and balances are
		// read again.
		let revision = ctx.session.jot().revision();
		let seen = remember_keyed(&key, || revision);
		let newer = live::observe(
			&ctx.route.entity_id,
			&key,
			Area::Register,
			bank::drafting(ctx) || ledger.busy() || ledger.page.with(|p| p.loading),
		);
		if seen.get_untracked() != revision || newer == LiveUpdate::Refresh {
			seen.set(revision);
			ledger.read(false, newer == LiveUpdate::Refresh);
			ledger.refresh_balances();
		}
		let categories_at = live::stamp(&ctx.route.entity_id, Area::Plan);
		remember_keyed(&(&scope, categories_at), || {
			let categories = ledger.categories;
			let session = ctx.session.clone();
			let entity = ctx.route.entity_id.clone();
			tasks::spawn(async move {
				let found = session
					.request(move |client, token| {
						let entity = entity.clone();
						async move { client.list_envelopes(&token, &entity).await }
					})
					.await;
				if let Ok(found) = found
					&& categories.try_with_untracked(|_| ()).is_some()
				{
					categories.set(found);
				}
			});
			true
		});
		ledger
	}

	pub(super) fn category(&self, id: &str) -> Option<String> {
		self.categories.with(|categories| {
			categories
				.iter()
				.find(|category| category.id.as_deref() == Some(id))
				.map(|category| category.name.clone())
		})
	}

	pub(super) fn category_label(&self, row: &TransactionView) -> String {
		if row.lines.len() > 1 {
			return format!("Split · {} categories", row.lines.len());
		}
		if row.transfer_peer.is_some() || row.transaction.amount_minor >= 0 {
			return String::new();
		}
		row.lines
			.first()
			.and_then(|line| line.envelope_id.as_deref())
			.map_or_else(
				|| "Uncategorised".into(),
				|id| {
					self.category(id)
						.unwrap_or_else(|| "Category unavailable".into())
				},
			)
	}

	pub(super) fn options(&self) -> ViewOptions {
		self.view.get()
	}

	/// Whether the list leaves rows out, so its count and its balances
	/// are not the account's.
	pub(super) fn narrowed(&self) -> bool {
		self.filter != Filter::All
			|| !self.search.is_empty()
			|| self.view.try_with_untracked(ViewOptions::narrows).unwrap_or(false)
	}

	fn matches(&self, row: &TransactionView) -> bool {
		if !self.filter.keeps(row) || !self.view.with_untracked(|view| view.keeps(row)) {
			return false;
		}
		let Some(amount) = self.amount_search else {
			return true;
		};
		row.transaction.amount_minor.unsigned_abs() == amount.unsigned_abs()
			|| row
				.payee_name
				.iter()
				.chain(row.transaction.description.iter())
				.chain(row.transaction.memo.iter())
				.any(|field| field.to_lowercase().contains(&self.search_lower))
	}

	pub(super) fn fresh_for(&self, epoch: &Arc<()>) -> bool {
		!self.narrowed()
			&& self.page.try_with_untracked(|page| {
				let current = page
					.review
					.as_ref()
					.is_some_and(|id| Arc::ptr_eq(id, epoch));
				current && !page.loading && !page.failed
			}) == Some(true)
	}

	pub(super) fn load(&self, append: bool) {
		self.read(append, false);
	}

	fn read(&self, append: bool, quiet: bool) {
		let Some(previous) = self.page.try_get_untracked() else {
			return;
		};
		let Some(id) = self.account.id.as_deref() else {
			return;
		};
		if append && (previous.loading || previous.cursor.is_none()) {
			return;
		}
		let today = crate::services::entity_today("UTC");
		let search = if self.amount_search.is_some() {
			""
		} else {
			&self.search
		};
		let mut query = self.filter.query(&self.ctx.route, id, search, today);
		if self.filter != Filter::Month {
			self.view.with_untracked(|view| view.narrow(&mut query));
		}
		if append {
			query.cursor = previous.cursor;
		}
		let request = previous.request + 1;
		let pages = if quiet { previous.pages.max(1) } else { 1 };
		let review = if append {
			previous.review
		} else if self.narrowed() {
			None
		} else {
			self.creates()
				.review()
				.filter(|(account, _)| account == id)
				.map(|(_, epoch)| epoch)
		};
		#[cfg(all(target_arch = "wasm32", feature = "web"))]
		let started = js_sys::Date::now();
		self.page.update(|page| {
			page.request = request;
			// A failed or in-flight quiet read cannot validate an earlier page.
			page.review = None;
			page.loading = !quiet;
			page.failed = false;
		});
		let ledger = self.clone();
		let generation = ledger.ctx.session.generation();
		tasks::spawn(async move {
			let result = ledger
				.ctx
				.session
				.request(move |client, token| {
					let mut query = query.clone();
					async move {
						let mut result = client.list_transactions(&token, &query).await?;
						let mut loaded = 1;
						while loaded < pages && result.next_cursor.is_some() {
							query.cursor = result.next_cursor.take();
							let next = client.list_transactions(&token, &query).await?;
							result.items.extend(next.items);
							result.next_cursor = next.next_cursor;
							loaded += 1;
						}
						Ok((result, loaded))
					}
				})
				.await;
			#[cfg(all(target_arch = "wasm32", feature = "web"))]
			keep_pencil(started).await;
			if ledger
				.page
				.try_get_untracked()
				.is_none_or(|page| page.request != request)
				|| ledger.ctx.session.generation() != generation
			{
				return;
			}
			match result {
				Ok((result, loaded)) => {
					let review = review.filter(|_| {
						result.items.iter().all(|row| {
							Some(&row.transaction.account_id) == ledger.account.id.as_ref()
								&& row
									.transaction
									.id
									.as_ref()
									.is_some_and(|id| !id.trim().is_empty())
						})
					});
					let rows: Vec<_> = result
						.items
						.into_iter()
						.filter(|row| ledger.matches(row))
						.collect();
					ledger.page.update(|page| {
						page.review = review;
						if !append {
							page.rows = Arc::new(rows);
						} else {
							Arc::make_mut(&mut page.rows).extend(rows);
						}
						page.pages = if append { page.pages + 1 } else { loaded };
						page.cursor = result.next_cursor;
						page.loading = false;
						page.loaded = true;
					});
				}
				Err(_) => {
					ledger.page.update(|page| {
						page.loading = false;
						page.failed = !quiet;
					})
				}
			}
		});
	}

	pub(super) fn apply(&self, mutation: &Mutation, result: Vec<TransactionView>) {
		if self.page.try_get_untracked().is_none() {
			return;
		}
		if let Mutation::Batch(parts) = mutation {
			for part in parts {
				self.apply(part, result.clone());
			}
			return;
		}
		self.page.update(|page| {
			// An earlier background read cannot overwrite this local edit.
			if !page.loading {
				page.request += 1;
			}
			let rows = Arc::make_mut(&mut page.rows);
			match mutation {
				Mutation::Account(_) | Mutation::Batch(_) => {}
				Mutation::Flag { ids, flag } => {
					super::changes::flag_rows(rows, ids, *flag);
					rows.retain(|row| self.matches(row));
				}
				Mutation::Create(_) | Mutation::Update { .. } | Mutation::Transfer { .. } => {
					for row in result.into_iter().filter(|row| {
						Some(&row.transaction.account_id) == self.account.id.as_ref()
							&& !self.narrowed()
					}) {
						rows.retain(|previous| previous.transaction.id != row.transaction.id);
						let position = rows.partition_point(|previous| {
							(&previous.transaction.date, &previous.transaction.id)
								> (&row.transaction.date, &row.transaction.id)
						});
						rows.insert(position, row);
					}
				}
				Mutation::Status { ids, status } => {
					for row in rows.iter_mut() {
						if row
							.transaction
							.id
							.as_ref()
							.is_some_and(|id| ids.contains(id))
						{
							row.transaction.status = Some(selection::status_value(*status));
						}
					}
					if self.filter == Filter::Uncleared {
						rows.retain(|row| {
							row.transaction.status != Some(TransactionStatus::Cleared)
						});
					}
					if self.filter == Filter::Reconciled {
						rows.retain(|row| {
							row.transaction.status == Some(TransactionStatus::Reconciled)
						});
					}
				}
				Mutation::Delete(id) => {
					rows.retain(|row| {
						row.transaction.id.as_ref() != Some(id)
							&& row
								.transfer_peer
								.as_ref()
								.and_then(|peer| peer.transaction_id.as_ref())
								!= Some(id)
					})
				}
			}
		});
	}

	pub(super) fn refresh_balances(&self) {
		if self.balances.try_get_untracked().is_some()
			&& let Some(id) = self.account.id.as_deref()
		{
			load_balances(&self.ctx, id, self.balances);
		}
	}

	pub(super) fn refresh_filter(&self) {
		if self.narrowed() {
			self.load(false);
		}
	}

	pub(super) fn rows(&self) -> Arc<Vec<TransactionView>> {
		self.page.with(|page| Arc::clone(&page.rows))
	}

	pub(super) fn row_ids(&self) -> Vec<String> {
		self.page.with(|page| {
			page.rows
				.iter()
				.filter_map(|row| row.transaction.id.clone())
				.collect()
		})
	}

	pub(super) fn toggle_split(&self, id: &str) {
		self.expanded.update(|expanded| {
			if let Some(index) = expanded.iter().position(|item| item == id) {
				expanded.remove(index);
			} else {
				expanded.push(id.to_owned());
			}
		});
	}

	pub(super) fn toolbar(&self) -> Element {
		let route = self.ctx.route.clone();
		let navigation = self.ctx.navigation.clone();
		let help_nav = navigation.clone();
		let help = route.clone().with_sheet("shortcuts");
		let focus_rows = self.focus;
		let label = "Search transactions";
		let need = self
			.page
			.with(|page| {
				if !page.loaded
					|| page.loading
					|| page.failed
					|| page.cursor.is_some()
					|| !self.search.is_empty()
					|| !self.account.on_budget
				{
					return None;
				}
				match self.filter {
					Filter::Uncategorised => Some(page.rows.len()),
					Filter::All if page.rows.iter().all(|row| row.transfer_peer.is_none()) => {
						Some(
							page.rows
								.iter()
								.filter(|row| {
									row.lines.iter().any(|line| {
										line.envelope_id.is_none()
											&& line.amount_minor.is_some_and(|minor| minor < 0)
									})
								})
								.count(),
						)
					}
					_ => None,
				}
			})
			.filter(|count| *count > 0);
		let uncleared_count = self
			.page
			.with(|page| {
				if !page.loaded
					|| page.loading
					|| page.failed
					|| page.cursor.is_some()
					|| !self.search.is_empty()
				{
					return None;
				}
				match self.filter {
					Filter::Uncleared => Some(page.rows.len()),
					Filter::All => Some(
						page.rows
							.iter()
							.filter(|row| {
								row.transaction
									.status
									.unwrap_or(TransactionStatus::Uncleared)
									== TransactionStatus::Uncleared
							})
							.count(),
					),
					_ => None,
				}
			})
			.filter(|count| *count > 0);
		View()
			.class("shrink-0 gap-1 px-4 pb-2 min-[600px]:px-6")
			.children(
				cfg!(any(test, all(target_arch = "wasm32", feature = "web"))).then(|| {
					Pressable("Skip to transactions")
						.role(Role::Link)
						.test_id("register-skip")
						.class("absolute size-px overflow-hidden")
						.child(Text("Skip to transactions"))
						.on_press(move || focus_rows.request())
				}),
			)
			.child(
				View()
					.class("flex-row items-center gap-2")
					.child(
						View()
							.class("min-w-0 flex-1 flex-row items-center gap-2 rounded-lg border px-3")
							.class(BORDER_CONTROL)
							.class(BG_PAPER)
							.child(Icon::Search.draw("size-5 shrink-0", INK_3))
							.child(
								TextInput()
									.id("register-search")
									.aria_label(label)
									.class("min-h-11 min-w-0 flex-1")
									.placeholder("Search payee, memo or amount")
									.value(route.q.as_deref().unwrap_or_default())
									.on_change(move |value| {
										let mut next = route.clone();
										next.q = (!value.is_empty()).then(|| value.to_owned());
										next.txn = None;
										navigation.replace(next);
									}),
							),
					)
					.children(
						cfg!(any(test, all(target_arch = "wasm32", feature = "web"))).then(|| {
							ledger_layout::icon_button("Keyboard shortcuts", Icon::Help)
								.on_press(move || help_nav.navigate(help.clone()))
						}),
					),
			)
			.child(
				View()
					.test_id("register-filters")
					// One row that scrolls sideways on a phone, so the list
					// starts high on the screen; wider screens wrap.
					.class("flex-row flex-wrap gap-x-2 gap-y-1.5 max-[600px]:flex-nowrap max-[600px]:overflow-x-scroll max-[600px]:pb-1")
					.children(Filter::ALL.map(|choice| {
						let ledger = self.clone();
						let label = match choice {
							Filter::Uncategorised => need.map_or_else(
								|| choice.label().to_owned(),
								|count| format!("Needs a category ({count})"),
							),
							Filter::Uncleared => uncleared_count.map_or_else(
								|| choice.label().to_owned(),
								|count| format!("Uncleared ({count})"),
							),
							_ => choice.label().to_owned(),
						};
						ledger_layout::chip(&label, label.clone(), choice == self.filter, None)
							.class("shrink-0")
							.on_press(move || {
								let mut next = ledger.ctx.route.clone();
								next.f = choice.address().map(str::to_owned);
								next.txn = None;
								ledger.ctx.navigation.replace(next);
							})
					})),
			)
			.child(
				View()
					.class("flex-row flex-wrap items-start gap-x-3")
					.child(self.view_options())
					.children(self.result_count())
					.children(self.to_the_post()),
			)
	}

	/// From the payments here with no envelope to all of them, payee by
	/// payee.
	fn to_the_post(&self) -> Option<Element> {
		(self.filter == Filter::Uncategorised && self.account.on_budget).then(|| {
			let navigation = self.ctx.navigation.clone();
			let post = crate::routes::Post::new(&self.ctx.route.entity_id);
			calm::forward_action(En.post_from_filter())
				.role(Role::Link)
				.test_id("register-to-post")
				.on_press(move || navigation.navigate(post.clone()))
		})
	}

	/// How many rows a narrowed list shows, once all of them are read.
	fn result_count(&self) -> Option<Element> {
		if !self.narrowed() {
			return None;
		}
		let count = self.page.with(|page| {
			(page.loaded && !page.loading && !page.failed && page.cursor.is_none())
				.then(|| page.rows.len())
		})?;
		Some(
			Text(En.register_result_count(count as i64))
				.test_id("register-result-count")
				.class("min-h-11 text-sm")
				.class(TEXT_INK_3),
		)
	}

	pub(super) fn table(&self, entry: Option<Element>) -> Element {
		#[cfg(all(target_arch = "wasm32", feature = "web"))]
		super::touch::install(self);
		let (rows, has_cursor, loading, failed, loaded) = self.page.with(|page| {
			(
				Arc::clone(&page.rows),
				page.cursor.is_some(),
				page.loading,
				page.failed,
				page.loaded,
			)
		});
		let rows_empty = rows.is_empty();
		// The add row puts its memo and actions on a line of their own, so
		// the columns keep their widths whether or not a row is being added.
		let clearance_column = CLEARED;
		let mut list = View().role(Role::RowGroup).test_id("register-rows");
		let mut last_date = None;
		let display = self.visible();
		let by_date = self.view.with(|view| view.sort.by_date());
		// The balance after each row, counted back from the working balance.
		// Only the whole, unfiltered list adds up to it.
		let mut running = match self.balances.get() {
			Balances::Ready(value)
				if !self.narrowed()
					&& self.amount_search.is_none()
					&& self.view.with(|view| view.sort) == super::view::Sort::DateDesc =>
			{
				Some(value.balance_minor)
			}
			_ => None,
		};
		let tab_stop = self
			.ctx
			.route
			.txn
			.as_ref()
			.filter(|id| {
				display
					.iter()
					.any(|row| row.transaction.id.as_ref() == Some(id))
			})
			.or_else(|| display.first()?.transaction.id.as_ref())
			.map(String::as_str);
		// The newest row's year goes without saying; an older year is named.
		let newest_year = display
			.first()
			.and_then(|row| date(&row.transaction.date))
			.map(|day| day.year());
		let categories = (!display.is_empty())
			.then(|| self.categories.with(|categories| CategoryLookup::new(categories)));
		for row in display.iter() {
			let day = date(&row.transaction.date);
			if by_date && day != last_date {
				last_date = day;
				list = list.children(day.map(|day| {
					let format = if Some(day.year()) == newest_year { "%a %-d %b" } else { "%a %-d %b %Y" };
					Heading(3, day.format(format).to_string())
						.class(
							"px-4 py-2 text-[0.8125rem] font-bold min-[600px]:px-6 min-[900px]:hidden",
						)
						.class(BG_MIST)
				}));
			}
			list = list
				.child(
					if self.wide
						&& self.ctx.route.sheet.as_deref() == Some("edit")
						&& self.ctx.route.txn == row.transaction.id
					{
						selection::editor(self, row, true)
					} else {
						self.row(
							row,
							tab_stop,
							clearance_column,
							running.filter(|_| !row.transaction.history),
							categories.as_ref().expect("non-empty display"),
						)
					},
				)
				.children(
					row.transaction
						.id
						.as_deref()
						.and_then(|id| self.pending_feedback(id)),
				);
			// History is from before the opening balance and moved none of it.
			if !row.transaction.history {
				running =
					running.map(|balance| balance.saturating_sub(row.transaction.amount_minor));
			}
		}
		if failed {
			let ledger = self.clone();
			let append = loaded;
			list = list.child(
				calm::error_retry(
					"Could not load transactions. Your entries are safe.",
					move || ledger.load(append),
				)
				.class("px-4 py-3"),
			);
		} else if loading {
			list = list.child(pencil(
				"Loading transactions",
				if loaded { 2 } else { 6 },
			));
		} else if rows_empty && !has_cursor && loaded {
			let route = Accounts {
				f: None,
				q: None,
				..self.ctx.route.clone()
			};
			let navigation = self.ctx.navigation.clone();
			let view = self.view;
			let empty = if !self.narrowed() {
				View()
					.class("gap-2 self-start")
					.child(
						View()
							.class("size-11 items-center justify-center rounded-xl")
							.class(BG_SELECT)
							.child(Icon::Accounts.draw("size-6", BALLPOINT)),
					)
					.child(calm::empty("No transactions yet.", None))
			} else {
				let message = if self.search.is_empty() {
					"No transactions match this filter.".into()
				} else {
					format!("No transactions match “{}”.", self.search)
				};
				calm::empty(
					message,
					Some(calm::action("Clear search and filters").on_press(move || {
						view.update(|view| {
							*view = ViewOptions {
								sort: view.sort,
								..ViewOptions::default()
							}
						});
						navigation.replace(route.clone())
					})),
				)
			};
			list = list.child(empty.class("px-4 py-4"));
		}
		if has_cursor && !loading && !failed {
			let ledger = self.clone();
			list = list.child(
				calm::action("Load more")
					.class("self-center")
					.on_press(move || ledger.load(true)),
			);
		}
		let ledger = self.clone();
		View()
			.role(Role::Table)
			.test_id("register-grid")
			.aria_label("Transactions")
			.class("flex-1 min-h-0 min-w-0")
			.child(header(clearance_column))
			.children(entry)
			.child(
				ScrollView()
					.id("register-scroll")
					.class("flex-1 min-h-0")
					.on(NativeEventSlot::Scroll, move |event| {
						if let NativeEvent::Scroll { offset_y, .. } = event
							&& near_end(
								*offset_y,
								ledger.page.with_untracked(|page| page.rows.len()),
							) {
							ledger.load(true);
						}
						EventOutcome::Unhandled
					})
					.child(list),
			)
	}

	fn row(
		&self,
		row: &TransactionView,
		tab_stop: Option<&str>,
		clearance_column: &str,
		balance: Option<i64>,
		categories: &CategoryLookup,
	) -> Element {
		let txn = &row.transaction;
		let id = txn.id.as_deref().unwrap_or_default();
		let currency = &row.account_currency_code;
		let date = date(&txn.date)
			.map(|day| crate::components::calendar::day_month(day))
			.unwrap_or_default();
		let category = categories.label(row);
		let memo = txn.memo.as_deref().unwrap_or_default();
		let label = title(row);
		let amount = budget_amount(txn.amount_minor.saturating_abs(), currency);
		let status = txn.status.unwrap_or(TransactionStatus::Uncleared);
		let status_label = match status {
			TransactionStatus::Uncleared => "uncleared",
			TransactionStatus::Cleared => "cleared",
			TransactionStatus::Reconciled => "reconciled",
		};
		let mut parts = vec![date.clone(), label.clone()];
		if !category.is_empty() {
			parts.push(category.clone());
		}
		parts.push(format!(
			"{amount} {}",
			if txn.amount_minor < 0 { "out" } else { "in" }
		));
		parts.push(status_label.into());
		if let Some(flag) = txn.flag {
			parts.push(
				En.register_flag_named(super::view::flag_label(flag))
					.to_lowercase(),
			);
		}
		let phrase = parts.join(", ");
		let selected = txn.id.is_some() && self.ctx.route.txn == txn.id;
		let payee = View()
			.role(Role::Cell)
			.test_id("register-cell-payee")
			.class(PAYEE)
			.class("overflow-hidden gap-0.5")
			.child(
				View()
					.class("min-w-0 flex-row items-center gap-1")
					.children(txn.flag.map(super::view::flag_mark))
					.children(
						row.transfer_peer
							.as_ref()
							.map(|_| Icon::Transfer.draw("size-4 shrink-0", BALLPOINT)),
					)
					.child(cell_text(&label, Line::Body, "font-semibold", "flex-1")),
			)
			.children((!category.is_empty() || !memo.is_empty()).then(|| {
				let details = [category.as_str(), memo]
					.into_iter()
					.filter(|text| !text.is_empty())
					.collect::<Vec<_>>()
					.join(" · ");
				cell_text(&details, Line::Small, TEXT_INK_3, "min-[900px]:hidden")
			}))
			.children((!memo.is_empty()).then(|| {
				cell_text(memo, Line::Small, TEXT_INK_3, "hidden min-[900px]:flex")
			}));
		let expanded = self
			.expanded
			.with(|expanded| expanded.iter().any(|item| item == id));
		let detail = if row.lines.len() > 1 {
			let ledger = self.clone();
			let row_id = id.to_owned();
			Pressable(category.clone())
				.aria_expanded(expanded)
				.tab_index(-1)
				.class("min-w-0 justify-center")
				.child(cell_text(&category, Line::Small, TEXT_BALLPOINT, "w-full"))
				.on_press(move || ledger.toggle_split(&row_id))
		} else if category.is_empty() {
			// Money in with no category goes to Ready to assign; a transfer
			// moves money between accounts and needs none.
			let (words, pen) = if row.transfer_peer.is_some() {
				("Transfer", TEXT_INK_3)
			} else if txn.amount_minor > 0 {
				("Ready to assign", TEXT_FUNDED_PEN)
			} else {
				("", TEXT_INK_3)
			};
			cell_text(words, Line::Small, pen, "w-full")
		} else {
			// A category is written in ink beside a mark in the hue it wears
			// on Plan and Reflect, so every name reads alike and the colour
			// still says which it is.
			View()
				.class("w-full min-w-0 flex-row items-center gap-1.5")
				.child(
					View()
						.aria_hidden(true)
						.class("size-2 shrink-0 rounded-sm")
						.class(tone_class("bg", categories.hue(&category).pen)),
				)
				.child(cell_text(&category, Line::Small, crate::theme::TEXT_INK_2, "min-w-0 flex-1"))
		};
		let wide = crate::navigation::table_width();
		let outflow_text = if wide {
			amount.clone()
		} else {
			format!("−{amount}")
		};
		let inflow_text = if wide {
			amount.clone()
		} else {
			format!("+{amount}")
		};
		let outflow = figure(&outflow_text, txn.amount_minor < 0, "");
		let inflow = figure(&inflow_text, txn.amount_minor >= 0, TEXT_FUNDED_PEN);
		let ledger = self.clone();
		let row_id = id.to_owned();
		let keys = self.clone();
		let key_id = row_id.clone();
		let clear = self.clone();
		let transaction = row.clone();
		let action = Pressable(match status {
			TransactionStatus::Uncleared => "Mark cleared",
			TransactionStatus::Cleared => "Mark uncleared",
			TransactionStatus::Reconciled => "Reconciled",
		})
		.class("min-h-11 min-w-11 min-[900px]:min-h-10 min-[900px]:min-w-10 items-center justify-center")
		.tab_index(-1)
		.unavailable(if status == TransactionStatus::Reconciled {
			Some("This is reconciled and locked.")
		} else if self.busy() {
			Some("Wait for the current change to finish.")
		} else if !self.writable() {
			Some("This account's transactions are read-only here.")
		} else if id == "new-entry" {
			Some("Save the transaction first.")
		} else {
			None
		})
		.child(clearance_mark(status))
		.on_press(move || clear.toggle_clear(&transaction));
		let toggle = self.clone();
		let checkbox_id = id.to_owned();
		let checked = self.is_checked(id);
		let content = View()
			.aria_label(phrase)
			.role(Role::Row)
			.aria_selected(selected)
			.test_id(format!("register-row-{id}"))
			.id(format!("register-row-{id}"))
			.tab_index(if Some(id) == tab_stop { 0 } else { -1 })
			.focus_on(if Some(id) == tab_stop {
				self.focus
			} else {
				FocusRequest::new()
			})
			.class(ROW)
			.class("relative min-h-[64px] py-2 min-[900px]:min-h-[44px] min-[900px]:py-0.5")
			.class(if selected {
				crate::theme::HOVER_BG_SELECT
			} else {
				HOVER_BG_MIST
			})
			.class(if selected { BG_SELECT } else { "" })
			.child(calm::row_rule(calm::Rule::Light))
			.child(
				View().class(CHECK).child(
					Checkbox(checked)
						.tab_index(-1)
						.aria_label("Select transaction")
						.test_id(if self.any_checked() {
							"register-checked"
						} else {
							"register-check"
						})
						.on_toggle(move |_| {
							toggle.check(&checkbox_id, selection::click_modifiers().0)
						}),
				),
			)
			.child(text_cell(&date, DATE).class("hidden min-[900px]:flex"))
			.child(payee)
			.child(
				View()
					.role(Role::Cell)
					.class(CATEGORY)
					.class("hidden overflow-hidden min-[900px]:flex")
					.child(detail.clone()),
			)
			.child(outflow.class(if txn.amount_minor < 0 {
				""
			} else {
				"hidden min-[900px]:flex"
			}))
			.child(inflow.class(if txn.amount_minor >= 0 {
				""
			} else {
				"hidden min-[900px]:flex"
			}))
			.child(
				View()
					.role(Role::Cell)
					.class(BALANCE)
					.class("hidden overflow-hidden pr-1 min-[900px]:flex")
					.children(balance.map(|minor| {
						cell_text(
							&budget_amount(minor, currency),
							Line::Small,
							&format!("text-end {FIGURES} {TEXT_INK_2}"),
							"w-full items-end",
						)
					})),
			)
			.child(
				View()
					.role(Role::Cell)
					.class(clearance_column)
					.class("items-center")
					.child(action),
			)
			.on_key(move |key| {
				if selection::focused_transaction().as_deref() == Some(&key_id) {
					keys.keyboard(key)
				} else {
					EventOutcome::Unhandled
				}
			})
			.on_press(move || {
				if !row_id.is_empty() && row_id != "new-entry" {
					ledger.row_pressed(&row_id);
				}
			});
		View()
			.child(content)
			// Below the table width the row's own subtitle already says it is
			// split, so the disclosure under it reads as an action with a
			// chevron, not a second copy of that label.
			.children((row.lines.len() > 1).then(|| {
				let ledger = self.clone();
				let row_id = id.to_owned();
				Pressable(category.clone())
					.aria_expanded(expanded)
					.tab_index(-1)
					.class(
						"min-h-11 flex-row items-center gap-1 self-start px-4 min-[600px]:px-6 min-[900px]:hidden",
					)
					.child(
						if expanded { Icon::Down } else { Icon::Right }.draw("size-4", BALLPOINT),
					)
					.child(
						Text(if expanded {
							"Hide the split lines".to_owned()
						} else {
							format!("Show the {} split lines", row.lines.len())
						})
						.class("text-sm")
						.class(TEXT_BALLPOINT),
					)
					.on_press(move || ledger.toggle_split(&row_id))
			}))
			.children(expanded.then(|| {
				View()
					.class("gap-1 px-6 py-2")
					.class(BG_MIST)
					.children(row.lines.iter().map(|line| {
						let name = line
							.envelope_id
							.as_deref()
							.and_then(|id| categories.name(id))
							.unwrap_or("Uncategorised");
						calm::data_row(
							name,
							line.memo.clone().map(Text),
							&line
								.amount_minor
								.map(|minor| budget_amount(minor, currency))
								.unwrap_or_default(),
						)
					}))
			}))
	}
}

/// Precomputed category name and hue lookup built once per register render.
struct CategoryLookup {
	names: HashMap<String, String>,
	hues: BTreeMap<String, Hue>,
}

impl CategoryLookup {
	fn new(categories: &[RecurringReference]) -> Self {
		let mut names = HashMap::with_capacity(categories.len());
		for category in categories {
			if let Some(id) = &category.id {
				names.insert(id.clone(), category.name.clone());
			}
		}
		let hues = crate::theme::category_hues(
			categories.iter().map(|category| category.name.as_str()),
		);
		Self { names, hues }
	}

	fn name(&self, id: &str) -> Option<&str> {
		self.names.get(id).map(String::as_str)
	}

	fn hue(&self, name: &str) -> Hue {
		self.hues.get(name).copied().unwrap_or_else(|| hue_for(name))
	}

	fn label(&self, row: &TransactionView) -> String {
		if row.lines.len() > 1 {
			return format!("Split · {} categories", row.lines.len());
		}
		if row.transfer_peer.is_some() || row.transaction.amount_minor >= 0 {
			return String::new();
		}
		row.lines
			.first()
			.and_then(|line| line.envelope_id.as_deref())
			.map_or_else(
				|| "Uncategorised".into(),
				|id| {
					self.name(id)
						.map_or_else(|| "Category unavailable".into(), str::to_owned)
				},
			)
	}
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
async fn keep_pencil(started: f64) {
	use wasm_bindgen::JsCast;
	use wasm_bindgen::closure::Closure;

	let elapsed = js_sys::Date::now() - started;
	if !(150.0..450.0).contains(&elapsed) {
		return;
	}
	let Some(window) = web_sys::window() else {
		return;
	};
	let (send, receive) = futures::channel::oneshot::channel();
	let timeout = Closure::once_into_js(move || {
		let _ = send.send(());
	});
	let remaining = (450.0 - elapsed).ceil() as i32;
	if window
		.set_timeout_with_callback_and_timeout_and_arguments_0(timeout.unchecked_ref(), remaining)
		.is_ok()
	{
		let _ = receive.await;
	}
}

fn near_end(offset: f32, rows: usize) -> bool {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	if let Some(scroll) = web_sys::window()
		.and_then(|window| window.document())
		.and_then(|doc| doc.get_element_by_id("register-scroll"))
	{
		return scroll.scroll_height() - scroll.client_height() - scroll.scroll_top() <= 360;
	}
	offset > (rows.saturating_sub(9) * 38) as f32
}

fn header(clearance_column: &str) -> Element {
	View()
		.class("hidden shrink-0 min-[900px]:flex")
		.class(BG_MIST)
		.child(
			View()
				.role(Role::Row)
				.test_id("register-columns")
				.class(ROW)
				.class("min-h-[38px]")
				.child(View().class(CHECK))
				.child(ledger_layout::column("Date", DATE, false))
				.child(ledger_layout::column("Payee", PAYEE, false))
				.child(ledger_layout::column("Category", CATEGORY, false))
				.child(ledger_layout::column("Spent", MONEY, true))
				.child(ledger_layout::column("Received", MONEY, true))
				.child(ledger_layout::column("Balance", BALANCE, true))
				.child(
					ledger_layout::column("Cleared", clearance_column, false).class("items-center"),
				),
		)
		.child(calm::rule(calm::Rule::Light))
}

fn text_cell(value: &str, class: &str) -> Element {
	View()
		.role(Role::Cell)
		.class(class)
		.class("overflow-hidden")
		.child(cell_text(value, Line::Small, TEXT_INK_3, "w-full"))
}

/// A cell's text on one line: an ellipsis on the web, the first line and
/// never a part-drawn second on native hosts (`calm::one_line`).
fn cell_text(value: &str, size: Line, style: &str, place: &str) -> Element {
	let mut text = calm::one_line(value, size, style).class(place);
	if let Some(label) = text.children.first_mut() {
		*label = label.clone().test_id("register-cell-text");
	}
	text
}

fn figure(value: &str, present: bool, pen: &str) -> Element {
	View()
		.role(Role::Cell)
		.class(MONEY)
		.class("overflow-hidden pr-1")
		.children(present.then(|| {
			cell_text(
				value,
				Line::Body,
				&format!("text-end {FIGURES} {pen}"),
				"w-full items-end",
			)
		}))
}

pub(super) fn clearance_mark(status: TransactionStatus) -> Element {
	match status {
		TransactionStatus::Uncleared => Icon::Circle.draw("size-4", INK_3),
		TransactionStatus::Cleared => Icon::Check.draw("size-4", FUNDED_PEN),
		TransactionStatus::Reconciled => Icon::Lock.draw("size-4", INK_3),
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	#[test]
	fn title_keeps_description_transfer_payee_and_fallback_precedence() {
		let row: TransactionView = serde_json::from_value(json!({
			"transaction":{"id":"t","accountId":"bank","date":"2026-12-02","amountMinor":-400,"description":"Memo title"},
			"accountCurrencyCode":"GBP","accountName":"Bank","payeeName":"Corner Fresh",
			"transferPeer":{"accountName":"Savings"}
		})).unwrap();
		assert_eq!(title(&row), "Memo title");
		let mut row = row;
		row.transaction.description = Some(" ".into());
		assert_eq!(title(&row), "Transfer to Savings");
		row.transaction.amount_minor = 400;
		assert_eq!(title(&row), "Transfer from Savings");
		row.transfer_peer = None;
		assert_eq!(title(&row), "Corner Fresh");
		row.payee_name = None;
		assert_eq!(title(&row), "No description");
	}

	#[test]
	fn opening_balance_label_uses_the_server_kind() {
		let mut row: TransactionView = serde_json::from_value(json!({
			"transaction":{"id":"t","accountId":"bank","date":"2026-12-02","amountMinor":400,"kind":"openingBalance"},
			"accountCurrencyCode":"GBP","accountName":"Bank"
		})).unwrap();
		assert_eq!(title(&row), "Opening balance");
		row.transaction.kind = None;
		assert_eq!(title(&row), "No description");
	}

	#[test]
	fn register_filters_send_the_supported_server_fields() {
		let route = Accounts::new("budget");
		let day = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
		let query = |filter: Filter| filter.query(&route, "bank", "corner", Some(day));
		assert_eq!(
			query(Filter::Uncleared).status,
			Some(TransactionStatus::Uncleared)
		);
		assert!(query(Filter::Uncategorised).uncategorized_only);
		assert_eq!(
			query(Filter::Month).from_date.as_deref(),
			Some("2026-12-01T00:00:00.000Z")
		);
		assert_eq!(
			query(Filter::Month).to_date.as_deref(),
			Some("2026-12-31T00:00:00.000Z")
		);
		assert_eq!(query(Filter::Transfers).search.as_deref(), Some("corner"));
	}

	#[test]
	fn date_fast_path_matches_chrono_parser() {
		let cases = [
			"2026-12-02",
			"2026-12-02T00:00:00.000Z",
			"2024-02-29",
			"2025-02-29",
			"2026-13-01",
			"2026-00-10",
			"2026-1-2",
			"not-a-date",
			"",
			"2026-12-02 extra",
		];
		for case in cases {
			let expected = case
				.split('T')
				.next()
				.and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
			assert_eq!(date(case), expected, "mismatch for {case:?}");
		}
	}
}
