//! The gallery: widgets people share with everyone.
//!
//! What is shared is a widget's document, queries and settings, never a
//! figure, a name or an id of its author's budget, and never a setting they
//! chose. It passes the checks every widget passes and the stricter ones of
//! [`server::sharing_problems`]: no links, no contact details, no requests
//! for secrets, no words posing as OpenBudget, and no text for an AI.
//!
//! Someone else's words are data here. They are shown to people as plain
//! text and given to no AI that can read a budget or act on one.
//!
//! Adding one makes a copy. The person sends back the hash of what they
//! looked at, so what they get is what they saw, and a later version waits
//! for their yes.

use std::collections::BTreeSet;
use std::collections::HashSet;
use std::fmt::Write as _;

use chrono::Duration;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_core::budgeting::month_key_of;
use openbudget_db::Connection as _;
use openbudget_db::Dashboard;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::GalleryBlock;
use openbudget_db::GalleryListing;
use openbudget_db::GalleryReport;
use openbudget_db::Id;
use openbudget_db::NewGalleryBlock;
use openbudget_db::NewGalleryListing;
use openbudget_db::NewGalleryReport;
use openbudget_db::Payee;
use openbudget_db::Statement;
use openbudget_db::Widget;
use openbudget_widgets::Added;
use openbudget_widgets::Blocked;
use openbudget_widgets::Choices;
use openbudget_widgets::GalleryPage;
use openbudget_widgets::Listing;
use openbudget_widgets::ListingEntry;
use openbudget_widgets::ListingKind;
use openbudget_widgets::ListingStatus;
use openbudget_widgets::Permissions;
use openbudget_widgets::Placed;
use openbudget_widgets::ShareCheck;
use openbudget_widgets::SharedWidget;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::Width;
use openbudget_widgets::limits;
use openbudget_widgets::server;
use openbudget_widgets::server::STARTERS;
use openbudget_widgets::server::Starter;
use sha2::Digest;
use sha2::Sha256;

use super::figures::Reader;
use super::store;
use super::store::Origin;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

type User = Id<AuthAccount>;
type Result<T> = std::result::Result<T, ApiError>;

pub const LISTED: &str = "listed";
const HELD: &str = "held";
const WITHDRAWN: &str = "withdrawn";

/// Turns sharing on, off, or to where each entry waits to be looked at.
pub const SETTING: &str = "OPENBUDGET_GALLERY";

/// How many people have to report an entry before it waits to be looked at.
const REPORTS_TO_HOLD: u64 = 3;
/// The most entries one person shares.
const MOST_SHARED: usize = 30;
/// The most times one person shares in a day.
const MOST_A_DAY: usize = 10;
const PAGE: u64 = 24;
/// What an id of a widget that ships with OpenBudget starts with.
const STARTER: &str = "starter:";

/// Names of envelopes and accounts that nearly everyone has, so a widget that
/// says one gives nothing away.
const ORDINARY: &[&str] = &[
	"bank",
	"bills",
	"car",
	"card",
	"cash",
	"checking",
	"clothes",
	"clothing",
	"coffee",
	"credit card",
	"current",
	"current account",
	"debt",
	"dining",
	"eating out",
	"education",
	"emergency",
	"entertainment",
	"everyday",
	"food",
	"fuel",
	"fun",
	"gifts",
	"goals",
	"groceries",
	"health",
	"holiday",
	"holidays",
	"home",
	"household",
	"housing",
	"insurance",
	"internet",
	"joint",
	"joint account",
	"loan",
	"main",
	"medical",
	"mortgage",
	"needs",
	"phone",
	"rent",
	"savings",
	"savings account",
	"shopping",
	"spending",
	"subscriptions",
	"taxes",
	"transport",
	"travel",
	"utilities",
	"wants",
];

/// How sharing works on this server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sharing {
	/// An entry that passes the checks is live at once.
	Open,
	/// Each waits until someone at OpenBudget lists it.
	Reviewed,
	/// Nobody shares, and only OpenBudget's own widgets show.
	Off,
}

fn sharing(state: &BackendState) -> Sharing {
	match state.secret(SETTING).as_deref() {
		Some("off") => Sharing::Off,
		Some("review") => Sharing::Reviewed,
		_ => Sharing::Open,
	}
}

fn missing() -> ApiError {
	ApiError::not_found("This is no longer in the gallery.")
}

fn hash(content: &str) -> String {
	Sha256::digest(content.as_bytes())
		.iter()
		.fold(String::with_capacity(64), |mut out, byte| {
			let _ = write!(out, "{byte:02x}");
			out
		})
}

fn status_of(row: &GalleryListing) -> ListingStatus {
	match row.status.as_str() {
		LISTED => ListingStatus::Listed,
		WITHDRAWN => ListingStatus::Withdrawn,
		_ => ListingStatus::Held,
	}
}

fn entry(row: &GalleryListing, user: User) -> ListingEntry {
	ListingEntry {
		id: row.id.to_string(),
		kind: if row.kind == "dashboard" {
			ListingKind::Dashboard
		} else {
			ListingKind::Widget
		},
		title: row.title.clone(),
		summary: row.summary.clone(),
		publisher: Some(row.publisher.clone()),
		permissions: serde_json::from_str(&row.permissions_json).unwrap_or_default(),
		added: row.added,
		mine: row.user_id == user,
		status: status_of(row),
	}
}

fn starter_entry(starter: &Starter) -> ListingEntry {
	let spec = starter.spec();
	ListingEntry {
		id: format!("{STARTER}{}", starter.slug),
		kind: ListingKind::Widget,
		permissions: server::permissions_of(&spec),
		title: spec.title,
		summary: spec.summary,
		publisher: None,
		added: 0,
		mine: false,
		status: ListingStatus::Listed,
	}
}

/// A card's look: `spec` drawn with made-up figures.
fn preview(spec: openbudget_widgets::WidgetSpec) -> openbudget_widgets::ListingPreview {
	let data = server::sample(&spec, server::Sample::Few);
	openbudget_widgets::ListingPreview { spec, data }
}

fn encode(widgets: &[SharedWidget]) -> Result<String> {
	serde_json::to_string(widgets).map_err(|error| ApiError::internal(error.to_string()))
}

/// The people whose widgets `user` does not want to see.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn blocked_by(state: &BackendState, user: User) -> Result<HashSet<User>> {
	Ok(GalleryBlock::query()
		.filter(|b| b.user_id.eq(user))
		.all(&state.db)
		.await?
		.into_iter()
		.map(|row| row.blocked_user_id)
		.collect())
}

/// `text` for a pattern in which only what is added around it is a wildcard.
fn literal(text: &str) -> String {
	text.chars()
		.filter(|c| !matches!(c, '%' | '_' | '\\'))
		.collect()
}

/// One page of the gallery, OpenBudget's own first, then those most people
/// added.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn list(
	state: &BackendState,
	user: User,
	search: &str,
	page: u32,
) -> Result<GalleryPage> {
	let search: String = search.trim().chars().take(60).collect();
	let needle = search.to_lowercase();
	let mut entries: Vec<ListingEntry> = if page == 0 {
		STARTERS
			.iter()
			.map(starter_entry)
			.filter(|entry| {
				format!("{} {}", entry.title, entry.summary)
					.to_lowercase()
					.contains(&needle)
			})
			.collect()
	} else {
		Vec::new()
	};
	let mut next = None;
	let mut rows_seen = Vec::new();
	let shares = sharing(state);
	if shares != Sharing::Off {
		let pattern = format!("%{}%", literal(&search));
		let rows = GalleryListing::query()
			.filter(|l| {
				l.status.eq(LISTED.to_owned())
					& (l.title.ilike(&pattern) | l.summary.ilike(&pattern))
			})
			.order_by(|l| l.added.desc())
			.order_by(|l| l.updated_at.desc())
			.order_by(|l| l.id.desc())
			.limit(PAGE + 1)
			.offset(u64::from(page) * PAGE)
			.all(&state.db)
			.await?;
		if rows.len() as u64 > PAGE {
			next = Some(page + 1);
		}
		let hidden = blocked_by(state, user).await?;
		let shown: Vec<_> = rows
			.into_iter()
			.take(usize::try_from(PAGE).unwrap_or(usize::MAX))
			.filter(|row| !hidden.contains(&row.user_id))
			.collect();
		entries.extend(shown.iter().map(|row| entry(row, user)));
		rows_seen = shown;
	}
	let mut previews = std::collections::BTreeMap::new();
	if page == 0 {
		for starter in STARTERS {
			previews.insert(format!("{STARTER}{}", starter.slug), preview(starter.spec()));
		}
	}
	for row in &rows_seen {
		let first = serde_json::from_str::<Vec<SharedWidget>>(&row.content_json)
			.ok()
			.and_then(|widgets| widgets.into_iter().next());
		if let Some(widget) = first {
			previews.insert(row.id.to_string(), preview(widget.spec));
		}
	}
	previews.retain(|id, _| entries.iter().any(|entry| entry.id == *id));
	Ok(GalleryPage {
		entries,
		previews,
		next,
		can_share: shares != Sharing::Off,
	})
}

/// What the person has shared, whatever its status.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn mine(state: &BackendState, user: User) -> Result<Vec<ListingEntry>> {
	let mut rows = GalleryListing::query()
		.filter(|l| l.user_id.eq(user))
		.all(&state.db)
		.await?;
	rows.retain(|row| row.status != WITHDRAWN);
	rows.sort_by(|a, b| {
		b.updated_at
			.cmp(&a.updated_at)
			.then_with(|| b.id.uuid().cmp(&a.id.uuid()))
	});
	Ok(rows.iter().map(|row| entry(row, user)).collect())
}

/// An entry someone may look at: one that is listed, or their own.
async fn visible(state: &BackendState, user: User, id: &str) -> Result<GalleryListing> {
	let id: Id<GalleryListing> = parse_id(id, "listingId")?;
	let row = GalleryListing::query()
		.filter(|l| l.id.eq(id))
		.first(&state.db)
		.await?
		.ok_or_else(missing)?;
	let shown = row.status == LISTED && sharing(state) != Sharing::Off;
	if row.user_id == user || shown {
		Ok(row)
	} else {
		Err(missing())
	}
}

/// One entry in full.
///
/// # Errors
///
/// `NotFoundException` when it is not in the gallery.
pub async fn get(state: &BackendState, user: User, id: &str) -> Result<Listing> {
	if let Some(slug) = id.strip_prefix(STARTER) {
		let starter = Starter::find(slug).ok_or_else(missing)?;
		let widgets = vec![SharedWidget {
			spec: starter.spec(),
			width: Width::Half,
		}];
		return Ok(Listing {
			entry: starter_entry(starter),
			version: 1,
			hash: hash(&encode(&widgets)?),
			widgets,
		});
	}
	let row = visible(state, user, id).await?;
	Ok(Listing {
		entry: entry(&row, user),
		version: row.version,
		hash: row.content_hash.clone(),
		widgets: serde_json::from_str(&row.content_json)
			.map_err(|_| ApiError::internal("Invalid stored entry"))?,
	})
}

/// What a person wants to share.
#[derive(Clone, Copy, Debug)]
pub enum Subject {
	Widget(Id<Widget>),
	Dashboard(Id<Dashboard>),
}

/// Something to share, read from what its author keeps.
struct Draft {
	entity_id: Id<Entity>,
	kind: ListingKind,
	title: String,
	summary: String,
	widgets: Vec<SharedWidget>,
	/// Whether any of it is someone else's.
	theirs: bool,
}

/// Whether this is a widget that comes with OpenBudget, as it comes.
fn is_starter(spec: &WidgetSpec) -> bool {
	STARTERS.iter().any(|starter| {
		let comes = starter.spec();
		comes.source.trim() == spec.source.trim() && comes.queries == spec.queries
	})
}

async fn draft(
	state: &BackendState,
	user: User,
	subject: Subject,
	summary: Option<&str>,
) -> Result<Draft> {
	match subject {
		Subject::Widget(id) => {
			let row = store::owned(state, user, id).await?;
			let spec = store::spec_of(&row)?;
			Ok(Draft {
				entity_id: row.entity_id,
				kind: ListingKind::Widget,
				title: spec.title.trim().to_owned(),
				summary: spec.summary.trim().to_owned(),
				theirs: row.from_gallery,
				widgets: vec![SharedWidget {
					spec,
					width: Width::Half,
				}],
			})
		}
		Subject::Dashboard(id) => {
			let (page, items) = store::placed(state, user, id).await?;
			let mut widgets = Vec::with_capacity(items.len());
			let mut theirs = false;
			for (row, item) in items {
				theirs |= row.from_gallery;
				widgets.push(SharedWidget {
					spec: store::spec_of(&row)?,
					width: item.width,
				});
			}
			Ok(Draft {
				entity_id: page.entity_id,
				kind: ListingKind::Dashboard,
				title: page.title.trim().to_owned(),
				summary: summary.unwrap_or_default().trim().to_owned(),
				widgets,
				theirs,
			})
		}
	}
}

fn problems(draft: &Draft, publisher: &str) -> (Vec<String>, Permissions) {
	let mut problems: Vec<String> = server::publisher_problem(publisher).into_iter().collect();
	let mut permissions = Permissions::default();
	if draft.kind == ListingKind::Dashboard {
		if draft.widgets.is_empty() {
			problems.push("Put a widget on this dashboard first.".to_owned());
		}
		if draft.summary.is_empty() {
			problems.push("Add a line on what the dashboard shows.".to_owned());
		}
		if draft.summary.chars().count() > limits::SUMMARY {
			problems.push(format!("Keep that line to {} characters.", limits::SUMMARY));
		}
		problems.extend(server::word_problems([
			draft.title.as_str(),
			draft.summary.as_str(),
		]));
	}
	if draft.theirs {
		problems
			.push("Some of this came from the gallery, so it is not yours to share.".to_owned());
	}
	// A dashboard can still put them together in a new way.
	if draft.kind == ListingKind::Widget
		&& draft.widgets.iter().any(|widget| is_starter(&widget.spec))
	{
		problems.push(
			"This one comes with OpenBudget, so everybody has it. Change what it shows first to share your own."
				.to_owned(),
		);
	}
	for widget in &draft.widgets {
		let found = server::check(&widget.spec, None);
		permissions = permissions.and(&found.permissions);
		for problem in found
			.problems
			.into_iter()
			.chain(server::sharing_problems(&widget.spec))
		{
			let problem = if draft.kind == ListingKind::Dashboard {
				format!("{}: {problem}", widget.spec.title)
			} else {
				problem
			};
			if !problems.contains(&problem) {
				problems.push(problem);
			}
		}
	}
	(problems, permissions)
}

/// The names from the author's own budget that what they share would show.
async fn mentioned(state: &BackendState, user: User, draft: &Draft) -> Result<Vec<String>> {
	let mut reader = Reader::open(state, user, draft.entity_id).await?;
	let month = month_key_of(reader.today());
	let mut names: BTreeSet<String> = {
		let month = reader.month(month).await?;
		month
			.envelopes
			.iter()
			.map(|row| row.envelope.name.clone())
			.chain(month.categories.iter().map(|group| group.name.clone()))
			.collect()
	};
	names.insert(reader.entity().name.clone());
	names.extend(
		reader
			.accounts()
			.await?
			.iter()
			.map(|account| account.name.clone()),
	);
	let entity = draft.entity_id;
	names.extend(
		Payee::query()
			.filter(|p| p.entity_id.eq(entity))
			.all(&state.db)
			.await?
			.into_iter()
			.map(|payee| payee.name),
	);
	names.retain(|name| !ORDINARY.contains(&name.trim().to_lowercase().as_str()));
	let said: Vec<String> = [draft.title.clone(), draft.summary.clone()]
		.into_iter()
		.chain(
			draft
				.widgets
				.iter()
				.flat_map(|widget| server::everything_said(&widget.spec)),
		)
		.collect();
	Ok(server::mentions(said.iter().map(String::as_str), names))
}

/// What stands between a widget or dashboard and the gallery.
///
/// # Errors
///
/// `NotFoundException` for anyone else's.
pub async fn check(
	state: &BackendState,
	user: User,
	subject: Subject,
	publisher: &str,
	summary: Option<&str>,
) -> Result<ShareCheck> {
	let draft = draft(state, user, subject, summary).await?;
	let (mut problems, permissions) = problems(&draft, publisher);
	if sharing(state) == Sharing::Off {
		problems.insert(0, "Sharing is turned off here.".to_owned());
	}
	Ok(ShareCheck {
		problems,
		mentions: mentioned(state, user, &draft).await?,
		permissions,
		reviewed: sharing(state) == Sharing::Reviewed,
	})
}

/// Whether enough people reported one of `listings` to hold it.
async fn was_reported(state: &BackendState, listings: &[GalleryListing]) -> Result<bool> {
	for listing in listings {
		let id = listing.id;
		if GalleryReport::query()
			.filter(|r| r.listing_id.eq(id))
			.count(&state.db)
			.await? >= REPORTS_TO_HOLD
		{
			return Ok(true);
		}
	}
	Ok(false)
}

/// Shares a widget or dashboard, or a new version of one shared before.
///
/// # Errors
///
/// `NotFoundException` for anyone else's, and `ValidationException` with
/// what has to change first.
pub async fn share(
	state: &BackendState,
	user: User,
	subject: Subject,
	publisher: &str,
	summary: Option<&str>,
	replaces: Option<&str>,
) -> Result<ListingEntry> {
	let shares = sharing(state);
	if shares == Sharing::Off {
		return Err(ApiError::validation("Sharing is turned off here."));
	}
	let draft = draft(state, user, subject, summary).await?;
	let (problems, permissions) = problems(&draft, publisher);
	if !problems.is_empty() {
		return Err(ApiError::validation(problems.join(" ")));
	}
	let content = encode(&draft.widgets)?;
	let content_hash = hash(&content);
	let mine = GalleryListing::query()
		.filter(|l| l.user_id.eq(user))
		.all(&state.db)
		.await?;
	let today = Utc::now() - Duration::days(1);
	if mine.iter().filter(|row| row.updated_at > today).count() >= MOST_A_DAY {
		return Err(ApiError::validation(
			"You have shared a lot today. Try again tomorrow.",
		));
	}
	let copied = GalleryListing::query()
		.filter(|l| l.content_hash.eq(content_hash.clone()) & l.user_id.ne(user))
		.first(&state.db)
		.await?
		.is_some();
	if copied {
		return Err(ApiError::validation("Someone already shares exactly this."));
	}
	let permissions_json = serde_json::to_string(&permissions)
		.map_err(|error| ApiError::internal(error.to_string()))?;
	let publisher = publisher.trim().to_owned();
	// Someone whose entry was reported cannot take it back and share it anew.
	let waits = shares == Sharing::Reviewed || was_reported(state, &mine).await?;
	let status = if waits { HELD } else { LISTED };
	let row = if let Some(id) = replaces {
		let id: Id<GalleryListing> = parse_id(id, "listingId")?;
		let mut row = mine
			.into_iter()
			.find(|row| row.id == id)
			.ok_or_else(missing)?;
		// One that waits stays out of sight until someone has looked.
		row.status = if row.status == HELD { HELD } else { status }.to_owned();
		row.version += i32::from(row.content_hash != content_hash);
		row.title = draft.title;
		row.summary = draft.summary;
		row.publisher = publisher;
		row.content_json = content;
		row.content_hash = content_hash;
		row.permissions_json = permissions_json;
		row.updated_at = Utc::now();
		row.save(&state.db).await?;
		row
	} else {
		if mine.iter().filter(|row| row.status != WITHDRAWN).count() >= MOST_SHARED {
			return Err(ApiError::validation(format!(
				"You share {MOST_SHARED} already. Take one back first."
			)));
		}
		NewGalleryListing {
			user_id: user,
			kind: if draft.kind == ListingKind::Dashboard {
				"dashboard"
			} else {
				"widget"
			}
			.to_owned(),
			title: draft.title,
			summary: draft.summary,
			publisher,
			content_json: content,
			content_hash,
			permissions_json,
			version: 1,
			status: status.to_owned(),
			added: 0,
		}
		.insert(&state.db)
		.await?
	};
	Ok(entry(&row, user))
}

/// Takes an entry back. Copies people already added stay theirs.
///
/// # Errors
///
/// `NotFoundException` for anyone else's entry.
pub async fn withdraw(state: &BackendState, user: User, id: &str) -> Result<()> {
	let id: Id<GalleryListing> = parse_id(id, "listingId")?;
	let changed = GalleryListing::update()
		.filter(|l| l.id.eq(id) & l.user_id.eq(user))
		.set(|l| l.status, WITHDRAWN.to_owned())
		.run(&state.db)
		.await?;
	if changed == 0 { Err(missing()) } else { Ok(()) }
}

/// Copies an entry into one of the person's budgets, on a dashboard.
///
/// # Errors
///
/// `NotFoundException` when it is no longer there, and
/// `ValidationException` when it is no longer what they looked at.
pub async fn add(
	state: &BackendState,
	user: User,
	id: &str,
	seen: &str,
	entity_id: Id<Entity>,
	dashboard: Option<Id<Dashboard>>,
	settings: Choices,
) -> Result<Added> {
	state
		.require_entity(user, entity_id, RoleLevel::Viewer)
		.await?;
	let listing = get(state, user, id).await?;
	if listing.hash != seen {
		return Err(ApiError::validation(
			"Its author changed this since you looked. Look at it again.",
		));
	}
	let shared: Option<Id<GalleryListing>> = if id.starts_with(STARTER) {
		None
	} else {
		Some(parse_id(id, "listingId")?)
	};
	let origin = Origin {
		listing: shared.map(|id| (id, listing.version)),
		theirs: shared.is_some() && !listing.entry.mine,
	};
	let before = match shared {
		Some(id) => {
			Widget::query()
				.filter(|w| w.user_id.eq(user) & w.listing_id.eq(Some(id)))
				.count(&state.db)
				.await?
		}
		None => 0,
	};
	// Before anything is copied, so that a dashboard deleted meanwhile leaves
	// no widget behind.
	if let Some(id) = dashboard
		&& listing.entry.kind == ListingKind::Widget
	{
		store::has_dashboard(state, user, entity_id, id).await?;
	}
	let mut widget_ids = Vec::new();
	let mut items = Vec::new();
	for widget in &listing.widgets {
		let row = store::create(
			state,
			user,
			entity_id,
			&widget.spec,
			settings.clone(),
			None,
			Some(origin),
		)
		.await?;
		widget_ids.push(row.id.to_string());
		items.push(Placed {
			widget_id: row.id.to_string(),
			width: widget.width,
		});
	}
	let page = if listing.entry.kind == ListingKind::Dashboard {
		store::save_dashboard(state, user, entity_id, None, &listing.entry.title, &items).await?
	} else {
		let item = items.pop().ok_or_else(missing)?;
		store::place(state, user, entity_id, dashboard, item).await?
	};
	// Counted once a person, and never for its author.
	if let Some(id) = shared
		&& before == 0
		&& !listing.entry.mine
	{
		let mark = if state.db.dialect() == Dialect::Sqlite {
			"?1"
		} else {
			"$1"
		};
		state
			.db
			.execute(Statement {
				sql: format!("UPDATE gallery_listing SET added=added+1 WHERE id={mark}"),
				args: vec![openbudget_db::Value::Uuid(id.uuid())],
			})
			.await?;
	}
	Ok(Added {
		widget_ids,
		dashboard_id: page.id,
	})
}

/// Moves a copy to the version its author shares now.
///
/// # Errors
///
/// `NotFoundException` when there is none, and `ValidationException` when it
/// is not the one the person looked at.
pub async fn update(
	state: &BackendState,
	user: User,
	widget: Id<Widget>,
	seen: &str,
) -> Result<Widget> {
	let row = store::owned(state, user, widget).await?;
	let id = row.listing_id.ok_or_else(missing)?;
	let listing = get(state, user, &id.to_string()).await?;
	if listing.hash != seen {
		return Err(ApiError::validation(
			"Its author changed this since you looked. Look at it again.",
		));
	}
	let shared = listing
		.widgets
		.first()
		.filter(|_| listing.entry.kind == ListingKind::Widget)
		.ok_or_else(missing)?;
	let origin = Origin {
		listing: Some((id, listing.version)),
		theirs: true,
	};
	store::change(
		state,
		user,
		widget,
		&shared.spec,
		None,
		None,
		Some(row.revision),
		Some(origin),
	)
	.await
}

/// Says an entry is not right. Once enough people have, it waits until
/// someone at OpenBudget has looked.
///
/// # Errors
///
/// `NotFoundException` when it is not in the gallery, and
/// `ValidationException` for a reason nobody offers.
pub async fn report(
	state: &BackendState,
	user: User,
	id: &str,
	reason: &str,
	note: Option<&str>,
) -> Result<()> {
	if !["misleading", "offensive", "broken", "other"].contains(&reason) {
		return Err(ApiError::validation("Pick a reason."));
	}
	let row = visible(state, user, id).await?;
	if row.user_id == user {
		return Err(ApiError::validation(
			"This one is yours. You can take it back instead.",
		));
	}
	let note = note
		.map(str::trim)
		.filter(|note| !note.is_empty())
		.map(|note| note.chars().take(500).collect::<String>());
	let listing = row.id;
	let existing = GalleryReport::query()
		.filter(|r| r.listing_id.eq(listing) & r.user_id.eq(user))
		.first(&state.db)
		.await?;
	if existing.is_some() {
		return Ok(());
	}
	NewGalleryReport {
		listing_id: listing,
		user_id: user,
		reason: reason.to_owned(),
		note,
	}
	.insert(&state.db)
	.await?;
	let reports = GalleryReport::query()
		.filter(|r| r.listing_id.eq(listing))
		.count(&state.db)
		.await?;
	if reports >= REPORTS_TO_HOLD {
		let held = GalleryListing::update()
			.filter(|l| l.id.eq(listing) & l.status.eq(LISTED.to_owned()))
			.set(|l| l.status, HELD.to_owned())
			.run(&state.db)
			.await?;
		if held > 0 {
			// An id and a count only: never what was shared or written.
			eprintln!("gallery: listing {listing} is held after {reports} reports");
		}
	}
	Ok(())
}

/// Hides everything the author of an entry shares, now and later.
///
/// # Errors
///
/// `NotFoundException` when the entry is not in the gallery.
pub async fn block(state: &BackendState, user: User, id: &str) -> Result<()> {
	let row = visible(state, user, id).await?;
	if row.user_id == user {
		return Err(ApiError::validation("This one is yours."));
	}
	if blocked_by(state, user).await?.contains(&row.user_id) {
		return Ok(());
	}
	NewGalleryBlock {
		user_id: user,
		blocked_user_id: row.user_id,
	}
	.insert(&state.db)
	.await?;
	Ok(())
}

/// Whom the person hides, under the name each last shared by.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn blocked(state: &BackendState, user: User) -> Result<Vec<Blocked>> {
	let rows = GalleryBlock::query()
		.filter(|b| b.user_id.eq(user))
		.all(&state.db)
		.await?;
	let mut out = Vec::with_capacity(rows.len());
	for row in rows {
		let author = row.blocked_user_id;
		let last = GalleryListing::query()
			.filter(|l| l.user_id.eq(author))
			.order_by(|l| l.updated_at.desc())
			.first(&state.db)
			.await?;
		out.push(Blocked {
			id: row.id.to_string(),
			publisher: last.map_or_else(|| "Someone".to_owned(), |listing| listing.publisher),
		});
	}
	Ok(out)
}

/// Shows someone's widgets again.
///
/// # Errors
///
/// `NotFoundException` when the person hides nobody by that id.
pub async fn unblock(state: &BackendState, user: User, id: Id<GalleryBlock>) -> Result<()> {
	let row = GalleryBlock::query()
		.filter(|b| b.id.eq(id) & b.user_id.eq(user))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Already shown again."))?;
	row.destroy(&state.db).await?;
	Ok(())
}
