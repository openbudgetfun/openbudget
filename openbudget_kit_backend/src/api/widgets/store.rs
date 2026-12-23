//! The widgets a person keeps and the dashboards they are on.
//!
//! Both belong to one person and one budget. Nobody else on the budget sees
//! them, and they hold no figures: those are read each time one opens.

use std::collections::HashMap;
use std::collections::HashSet;

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Dashboard;
use openbudget_db::Entity;
use openbudget_db::GalleryListing;
use openbudget_db::Id;
use openbudget_db::NewDashboard;
use openbudget_db::NewWidget;
use openbudget_db::NewWidgetRevision;
use openbudget_db::Widget;
use openbudget_db::WidgetRevision;
use openbudget_widgets::Choices;
use openbudget_widgets::GalleryUpdate;
use openbudget_widgets::OpenDashboards;
use openbudget_widgets::OpenWidget;
use openbudget_widgets::Permissions;
use openbudget_widgets::Placed;
use openbudget_widgets::SavedDashboard;
use openbudget_widgets::SavedWidget;
use openbudget_widgets::WidgetEntry;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::WidgetVersion;
use openbudget_widgets::limits;
use openbudget_widgets::server;
use uuid::Uuid;

use super::figures::Reader;
use super::gallery;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

type User = Id<AuthAccount>;
type Result<T> = std::result::Result<T, ApiError>;

/// The most widgets a person keeps for one budget.
const MOST_WIDGETS: usize = 100;
/// The most dashboards a person keeps for one budget.
const MOST_DASHBOARDS: usize = 20;
/// The most earlier versions kept of one widget.
const MOST_REVISIONS: usize = 20;

fn missing() -> ApiError {
	ApiError::not_found("Widget not found.")
}

fn missing_dashboard() -> ApiError {
	ApiError::not_found("Dashboard not found.")
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<String> {
	serde_json::to_string(value).map_err(|error| ApiError::internal(error.to_string()))
}

/// Checks a widget the way every widget is checked before it is kept,
/// whoever sent it.
///
/// # Errors
///
/// `ValidationException` with the first few problems.
pub fn checked(spec: &WidgetSpec) -> Result<Permissions> {
	let found = server::check(spec, None);
	if found.passes() {
		return Ok(found.permissions);
	}
	let first: Vec<&str> = found.problems.iter().take(6).map(String::as_str).collect();
	Err(ApiError::validation(format!(
		"This widget cannot be used: {}",
		first.join(" ")
	)))
}

/// The person's own widget, in a budget they can still open.
///
/// # Errors
///
/// `NotFoundException` for anyone else's.
pub async fn owned(state: &BackendState, user: User, id: Id<Widget>) -> Result<Widget> {
	let row = Widget::query()
		.filter(|w| w.id.eq(id) & w.user_id.eq(user))
		.first(&state.db)
		.await?
		.ok_or_else(missing)?;
	// Someone removed from a budget keeps nothing of it.
	state
		.require_entity(user, row.entity_id, RoleLevel::Viewer)
		.await?;
	Ok(row)
}

pub fn spec_of(row: &Widget) -> Result<WidgetSpec> {
	serde_json::from_str(&row.spec_json).map_err(|_| ApiError::internal("Invalid stored widget"))
}

fn choices_of(row: &Widget) -> Choices {
	serde_json::from_str(&row.settings_json).unwrap_or_default()
}

/// What someone chose, kept to the settings the widget has.
fn choices_for(spec: &WidgetSpec, chosen: Choices) -> Choices {
	chosen
		.into_iter()
		.filter(|(name, value)| {
			let short = value
				.as_str()
				.is_none_or(|text| text.chars().count() <= limits::SETTING_TEXT);
			spec.setting(name).is_some() && (value.is_number() || value.is_string()) && short
		})
		.collect()
}

fn update_for(
	row: &Widget,
	permissions: &Permissions,
	listing: Option<&GalleryListing>,
) -> Option<GalleryUpdate> {
	let listing =
		listing.filter(|listing| listing.status == gallery::LISTED && listing.kind == "widget")?;
	if row
		.listing_version
		.is_none_or(|version| version >= listing.version)
	{
		return None;
	}
	let theirs: Permissions = serde_json::from_str(&listing.permissions_json).ok()?;
	Some(GalleryUpdate {
		version: listing.version,
		hash: listing.content_hash.clone(),
		adds: theirs.beyond(permissions),
	})
}

fn saved(row: &Widget, spec: WidgetSpec, listing: Option<&GalleryListing>) -> SavedWidget {
	let permissions = server::permissions_of(&spec);
	SavedWidget {
		id: row.id.to_string(),
		entity_id: row.entity_id.to_string(),
		settings: choices_of(row),
		revision: row.revision,
		update: update_for(row, &permissions, listing),
		permissions,
		from_gallery: row.from_gallery,
		updated_at: row.updated_at.to_rfc3339(),
		spec,
	}
}

async fn listings(
	state: &BackendState,
	user: User,
	rows: &[Widget],
) -> Result<HashMap<Id<GalleryListing>, GalleryListing>> {
	let ids: Vec<Id<GalleryListing>> = rows.iter().filter_map(|row| row.listing_id).collect();
	if ids.is_empty() {
		return Ok(HashMap::new());
	}
	let hidden = gallery::blocked_by(state, user).await?;
	Ok(GalleryListing::query()
		.filter(|l| l.id.in_list(ids))
		.all(&state.db)
		.await?
		.into_iter()
		.filter(|listing| !hidden.contains(&listing.user_id))
		.map(|listing| (listing.id, listing))
		.collect())
}

/// A saved widget as the app reads it.
///
/// # Errors
///
/// When it cannot be read.
pub async fn view(state: &BackendState, user: User, row: &Widget) -> Result<SavedWidget> {
	let listings = listings(state, user, std::slice::from_ref(row)).await?;
	Ok(saved(
		row,
		spec_of(row)?,
		row.listing_id.and_then(|id| listings.get(&id)),
	))
}

/// `widgets`, each with its figures unless this app cannot draw it.
async fn opened(
	state: &BackendState,
	user: User,
	reader: &mut Reader<'_>,
	rows: &[Widget],
	capabilities: &str,
) -> Result<Vec<OpenWidget>> {
	let listings = listings(state, user, rows).await?;
	let mut out = Vec::with_capacity(rows.len());
	for row in rows {
		let spec = spec_of(row)?;
		let figures = if server::understood_by(&spec, capabilities) {
			Some(reader.figures(&spec, &choices_of(row)).await?)
		} else {
			None
		};
		out.push(OpenWidget {
			widget: saved(row, spec, row.listing_id.and_then(|id| listings.get(&id))),
			figures,
		});
	}
	Ok(out)
}

/// One widget with its figures.
///
/// # Errors
///
/// `NotFoundException` for anyone else's widget.
pub async fn open(
	state: &BackendState,
	user: User,
	id: Id<Widget>,
	capabilities: &str,
) -> Result<OpenWidget> {
	let row = owned(state, user, id).await?;
	let mut reader = Reader::open(state, user, row.entity_id).await?;
	opened(
		state,
		user,
		&mut reader,
		std::slice::from_ref(&row),
		capabilities,
	)
	.await?
	.pop()
	.ok_or_else(missing)
}

async fn rows(state: &BackendState, user: User, entity_id: Id<Entity>) -> Result<Vec<Widget>> {
	let mut rows = Widget::query()
		.filter(|w| w.user_id.eq(user) & w.entity_id.eq(entity_id))
		.all(&state.db)
		.await?;
	rows.sort_by(|a, b| {
		b.updated_at
			.cmp(&a.updated_at)
			.then_with(|| b.id.uuid().cmp(&a.id.uuid()))
	});
	Ok(rows)
}

fn entry(row: &Widget) -> WidgetEntry {
	WidgetEntry {
		id: row.id.to_string(),
		title: row.title.clone(),
		summary: spec_of(row).map(|spec| spec.summary).unwrap_or_default(),
		from_gallery: row.from_gallery,
		updated_at: row.updated_at.to_rfc3339(),
	}
}

/// Every widget the person keeps for a budget, newest first.
///
/// # Errors
///
/// The access errors of the budget.
pub async fn list(
	state: &BackendState,
	user: User,
	entity_id: Id<Entity>,
) -> Result<Vec<WidgetEntry>> {
	state
		.require_entity(user, entity_id, RoleLevel::Viewer)
		.await?;
	Ok(rows(state, user, entity_id)
		.await?
		.iter()
		.map(entry)
		.collect())
}

/// Where a kept widget came from.
#[derive(Clone, Copy, Debug)]
pub struct Origin {
	/// Nothing for one that ships with OpenBudget.
	pub listing: Option<(Id<GalleryListing>, i32)>,
	/// Whether it holds someone else's words.
	pub theirs: bool,
}

/// Keeps a new widget.
///
/// # Errors
///
/// The access errors of the budget, and `ValidationException` for a widget
/// that fails a check or one too many.
pub async fn create(
	state: &BackendState,
	user: User,
	entity_id: Id<Entity>,
	spec: &WidgetSpec,
	settings: Choices,
	request: Option<String>,
	origin: Option<Origin>,
) -> Result<Widget> {
	state
		.require_entity(user, entity_id, RoleLevel::Viewer)
		.await?;
	checked(spec)?;
	if rows(state, user, entity_id).await?.len() >= MOST_WIDGETS {
		return Err(ApiError::validation(format!(
			"You have {MOST_WIDGETS} widgets here. Delete one first."
		)));
	}
	let spec_json = to_json(spec)?;
	let tx = state.db.begin().await?;
	let row = NewWidget {
		user_id: user,
		entity_id,
		title: spec.title.trim().to_owned(),
		spec_json: spec_json.clone(),
		settings_json: to_json(&choices_for(spec, settings))?,
		revision: 1,
		listing_id: origin.and_then(|origin| origin.listing).map(|(id, _)| id),
		listing_version: origin
			.and_then(|origin| origin.listing)
			.map(|(_, version)| version),
		from_gallery: origin.is_some_and(|origin| origin.theirs),
	}
	.insert(&tx)
	.await?;
	NewWidgetRevision {
		widget_id: row.id,
		revision: 1,
		spec_json,
		request,
	}
	.insert(&tx)
	.await?;
	tx.commit().await?;
	Ok(row)
}

/// Changes what a widget is, keeping how it was.
///
/// `seen` is the revision the change was made to: when the widget has moved
/// on since, such as on another device, nothing is overwritten.
///
/// # Errors
///
/// `NotFoundException` for anyone else's widget, and `ValidationException`
/// for one that fails a check or changed meanwhile.
pub async fn change(
	state: &BackendState,
	user: User,
	id: Id<Widget>,
	spec: &WidgetSpec,
	settings: Option<Choices>,
	request: Option<String>,
	seen: Option<i32>,
	origin: Option<Origin>,
) -> Result<Widget> {
	let row = owned(state, user, id).await?;
	checked(spec)?;
	let elsewhere = || ApiError::validation("This widget changed somewhere else. Open it again.");
	if seen.is_some_and(|seen| seen != row.revision) {
		return Err(elsewhere());
	}
	let spec_json = to_json(spec)?;
	let settings = choices_for(spec, settings.unwrap_or_else(|| choices_of(&row)));
	let tx = state.db.begin().await?;
	let next = row.revision + 1;
	let changed = Widget::update()
		.filter(|w| w.id.eq(id) & w.revision.eq(row.revision))
		.set(|w| w.title, spec.title.trim().to_owned())
		.set(|w| w.spec_json, spec_json.clone())
		.set(|w| w.settings_json, to_json(&settings)?)
		.set(|w| w.revision, next)
		.set(|w| w.updated_at, Utc::now())
		.run(&tx)
		.await?;
	if changed == 0 {
		return Err(elsewhere());
	}
	if let Some(Origin {
		listing: Some((listing, version)),
		..
	}) = origin
	{
		Widget::update()
			.filter(|w| w.id.eq(id))
			.set(|w| w.listing_id, Some(listing))
			.set(|w| w.listing_version, Some(version))
			.set(|w| w.from_gallery, true)
			.run(&tx)
			.await?;
	}
	NewWidgetRevision {
		widget_id: id,
		revision: next,
		spec_json,
		request,
	}
	.insert(&tx)
	.await?;
	let oldest = next.saturating_sub(i32::try_from(MOST_REVISIONS).unwrap_or(i32::MAX));
	WidgetRevision::query()
		.filter(|r| r.widget_id.eq(id) & r.revision.lte(oldest))
		.delete(&tx)
		.await?;
	tx.commit().await?;
	owned(state, user, id).await
}

/// Keeps what the person chose for a widget's settings.
///
/// # Errors
///
/// `NotFoundException` for anyone else's widget.
pub async fn choose(
	state: &BackendState,
	user: User,
	id: Id<Widget>,
	chosen: Choices,
) -> Result<()> {
	let row = owned(state, user, id).await?;
	let settings = choices_for(&spec_of(&row)?, chosen);
	Widget::update()
		.filter(|w| w.id.eq(id))
		.set(|w| w.settings_json, to_json(&settings)?)
		.run(&state.db)
		.await?;
	Ok(())
}

/// Forgets a widget, and takes it off every dashboard.
///
/// # Errors
///
/// `NotFoundException` for anyone else's widget.
pub async fn delete(state: &BackendState, user: User, id: Id<Widget>) -> Result<()> {
	let row = owned(state, user, id).await?;
	let entity_id = row.entity_id;
	let key = id.to_string();
	let tx = state.db.begin().await?;
	for mut page in Dashboard::query()
		.filter(|d| d.user_id.eq(user) & d.entity_id.eq(entity_id))
		.all(&tx)
		.await?
	{
		let items = items_of(&page);
		let left: Vec<Placed> = items
			.iter()
			.filter(|item| item.widget_id != key)
			.cloned()
			.collect();
		if left.len() != items.len() {
			page.items_json = to_json(&left)?;
			page.save(&tx).await?;
		}
	}
	row.destroy(&tx).await?;
	tx.commit().await?;
	Ok(())
}

/// How a widget was, newest first.
///
/// # Errors
///
/// `NotFoundException` for anyone else's widget.
pub async fn versions(
	state: &BackendState,
	user: User,
	id: Id<Widget>,
) -> Result<Vec<WidgetVersion>> {
	owned(state, user, id).await?;
	let mut rows = WidgetRevision::query()
		.filter(|r| r.widget_id.eq(id))
		.all(&state.db)
		.await?;
	rows.sort_by_key(|row| std::cmp::Reverse(row.revision));
	Ok(rows
		.into_iter()
		.map(|row| WidgetVersion {
			revision: row.revision,
			title: serde_json::from_str::<WidgetSpec>(&row.spec_json)
				.map(|spec| spec.title)
				.unwrap_or_default(),
			request: row.request,
			created_at: row.created_at.to_rfc3339(),
		})
		.collect())
}

/// Puts a widget back to how it was, as a new version, so that going back
/// can be undone too.
///
/// # Errors
///
/// `NotFoundException` for anyone else's widget or a version not kept.
pub async fn restore(
	state: &BackendState,
	user: User,
	id: Id<Widget>,
	revision: i32,
) -> Result<Widget> {
	owned(state, user, id).await?;
	let row = WidgetRevision::query()
		.filter(|r| r.widget_id.eq(id) & r.revision.eq(revision))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("That version is no longer kept."))?;
	let spec: WidgetSpec = serde_json::from_str(&row.spec_json)
		.map_err(|_| ApiError::internal("Invalid stored widget"))?;
	change(state, user, id, &spec, None, row.request, None, None).await
}

fn items_of(row: &Dashboard) -> Vec<Placed> {
	serde_json::from_str(&row.items_json).unwrap_or_default()
}

fn dashboard_view(row: &Dashboard) -> SavedDashboard {
	SavedDashboard {
		id: row.id.to_string(),
		title: row.title.clone(),
		items: items_of(row),
	}
}

async fn dashboards(
	state: &BackendState,
	user: User,
	entity_id: Id<Entity>,
) -> Result<Vec<Dashboard>> {
	let mut rows = Dashboard::query()
		.filter(|d| d.user_id.eq(user) & d.entity_id.eq(entity_id))
		.all(&state.db)
		.await?;
	rows.sort_by(|a, b| {
		a.sort_order
			.cmp(&b.sort_order)
			.then_with(|| a.id.uuid().cmp(&b.id.uuid()))
	});
	Ok(rows)
}

/// Everything the dashboards screen shows. Without a `wanted` one, or when
/// it is gone, the first opens.
///
/// # Errors
///
/// The access errors of the budget.
pub async fn open_dashboards(
	state: &BackendState,
	user: User,
	entity_id: Id<Entity>,
	wanted: Option<Id<Dashboard>>,
	capabilities: &str,
) -> Result<OpenDashboards> {
	let mut reader = Reader::open(state, user, entity_id).await?;
	let pages = dashboards(state, user, entity_id).await?;
	let library = rows(state, user, entity_id).await?;
	let page = pages
		.iter()
		.find(|page| Some(page.id) == wanted)
		.or_else(|| pages.first());
	let by_id: HashMap<String, &Widget> = library
		.iter()
		.map(|row| (row.id.to_string(), row))
		.collect();
	let shown: Vec<Widget> = page
		.map(items_of)
		.unwrap_or_default()
		.iter()
		.filter_map(|item| by_id.get(&item.widget_id).map(|row| (*row).clone()))
		.collect();
	Ok(OpenDashboards {
		open: page.map(|page| page.id.to_string()),
		dashboards: pages.iter().map(dashboard_view).collect(),
		widgets: opened(state, user, &mut reader, &shown, capabilities).await?,
		library: library.iter().map(entry).collect(),
		can_edit: reader.can_edit(),
	})
}

/// The widgets of a dashboard, as they are placed on it.
///
/// # Errors
///
/// `NotFoundException` for anyone else's dashboard.
pub async fn placed(
	state: &BackendState,
	user: User,
	id: Id<Dashboard>,
) -> Result<(Dashboard, Vec<(Widget, Placed)>)> {
	let page = Dashboard::query()
		.filter(|d| d.id.eq(id) & d.user_id.eq(user))
		.first(&state.db)
		.await?
		.ok_or_else(missing_dashboard)?;
	state
		.require_entity(user, page.entity_id, RoleLevel::Viewer)
		.await?;
	let library = rows(state, user, page.entity_id).await?;
	let items = items_of(&page)
		.into_iter()
		.filter_map(|item| {
			Some((
				library
					.iter()
					.find(|row| row.id.to_string() == item.widget_id)?
					.clone(),
				item,
			))
		})
		.collect();
	Ok((page, items))
}

/// Makes a dashboard, or changes one. A new one goes last.
///
/// # Errors
///
/// The access errors of the budget, `NotFoundException` for anyone else's
/// dashboard or widget, and `ValidationException` for a bad title or too
/// many widgets.
pub async fn save_dashboard(
	state: &BackendState,
	user: User,
	entity_id: Id<Entity>,
	id: Option<Id<Dashboard>>,
	title: &str,
	items: &[Placed],
) -> Result<SavedDashboard> {
	state
		.require_entity(user, entity_id, RoleLevel::Viewer)
		.await?;
	let title = title.trim();
	if title.is_empty() || title.chars().count() > limits::TITLE || server::has_hidden(title) {
		return Err(ApiError::validation(format!(
			"A dashboard's name is 1 to {} characters.",
			limits::TITLE
		)));
	}
	if items.len() > limits::ON_DASHBOARD {
		return Err(ApiError::validation(format!(
			"A dashboard holds {} widgets.",
			limits::ON_DASHBOARD
		)));
	}
	let mine: HashSet<String> = rows(state, user, entity_id)
		.await?
		.iter()
		.map(|row| row.id.to_string())
		.collect();
	let mut seen = HashSet::new();
	if items
		.iter()
		.any(|item| !mine.contains(&item.widget_id) || !seen.insert(item.widget_id.as_str()))
	{
		return Err(missing());
	}
	let pages = dashboards(state, user, entity_id).await?;
	let items_json = to_json(&items)?;
	let row = if let Some(id) = id {
		let mut row = pages
			.into_iter()
			.find(|page| page.id == id)
			.ok_or_else(missing_dashboard)?;
		row.title = title.to_owned();
		row.items_json = items_json;
		row.save(&state.db).await?;
		row
	} else {
		if pages.len() >= MOST_DASHBOARDS {
			return Err(ApiError::validation(format!(
				"You have {MOST_DASHBOARDS} dashboards here. Delete one first."
			)));
		}
		NewDashboard {
			user_id: user,
			entity_id,
			title: title.to_owned(),
			items_json,
			sort_order: pages.last().map_or(0, |page| page.sort_order + 1),
		}
		.insert(&state.db)
		.await?
	};
	Ok(dashboard_view(&row))
}

/// Puts a widget on a dashboard: the one named, unless it is full, else the
/// first with room, else a new one. The answer is the dashboard it is on.
///
/// # Errors
///
/// `NotFoundException` when `id` is nobody's or anyone else's, or when it
/// cannot be written.
pub async fn place(
	state: &BackendState,
	user: User,
	entity_id: Id<Entity>,
	id: Option<Id<Dashboard>>,
	item: Placed,
) -> Result<SavedDashboard> {
	let pages = dashboards(state, user, entity_id).await?;
	let named = id
		.map(|id| {
			pages
				.iter()
				.find(|page| page.id == id)
				.ok_or_else(missing_dashboard)
		})
		.transpose()?;
	let takes = |page: &&Dashboard| {
		let items = items_of(page);
		items.len() < limits::ON_DASHBOARD
			|| items.iter().any(|there| there.widget_id == item.widget_id)
	};
	let Some(page) = named.filter(takes).or_else(|| pages.iter().find(takes)) else {
		let title = if pages.is_empty() {
			"My dashboard".to_owned()
		} else {
			format!("Dashboard {}", pages.len() + 1)
		};
		return save_dashboard(state, user, entity_id, None, &title, &[item]).await;
	};
	let mut items = items_of(page);
	if items.iter().any(|there| there.widget_id == item.widget_id) {
		return Ok(dashboard_view(page));
	}
	items.push(item);
	save_dashboard(state, user, entity_id, Some(page.id), &page.title, &items).await
}

/// Forgets a dashboard. Its widgets stay.
///
/// # Errors
///
/// `NotFoundException` for anyone else's dashboard.
pub async fn delete_dashboard(state: &BackendState, user: User, id: Id<Dashboard>) -> Result<()> {
	let (page, _) = placed(state, user, id).await?;
	page.destroy(&state.db).await?;
	Ok(())
}

/// Whether the person has a dashboard `id` in this budget, for a caller that
/// is about to make something to put on it.
///
/// # Errors
///
/// `NotFoundException` for a dashboard of anyone else's or of another
/// budget.
pub async fn has_dashboard(
	state: &BackendState,
	user: User,
	entity_id: Id<Entity>,
	id: Id<Dashboard>,
) -> Result<()> {
	let pages = dashboards(state, user, entity_id).await?;
	if pages.iter().any(|page| page.id == id) {
		return Ok(());
	}
	Err(missing_dashboard())
}

/// Puts the dashboards of a budget in the order of `ids`.
///
/// # Errors
///
/// `NotFoundException` when `ids` names anyone else's.
pub async fn order_dashboards(
	state: &BackendState,
	user: User,
	entity_id: Id<Entity>,
	ids: &[Uuid],
) -> Result<()> {
	state
		.require_entity(user, entity_id, RoleLevel::Viewer)
		.await?;
	let pages = dashboards(state, user, entity_id).await?;
	if ids
		.iter()
		.any(|id| !pages.iter().any(|page| page.id.uuid() == *id))
	{
		return Err(missing_dashboard());
	}
	let place = |page: &Dashboard| {
		ids.iter()
			.position(|id| *id == page.id.uuid())
			.unwrap_or(ids.len())
	};
	let mut pages = pages;
	pages.sort_by_key(place);
	let tx = state.db.begin().await?;
	for (order, mut page) in pages.into_iter().enumerate() {
		let order = i32::try_from(order).unwrap_or(i32::MAX);
		if page.sort_order != order {
			page.sort_order = order;
			page.save(&tx).await?;
		}
	}
	tx.commit().await?;
	Ok(())
}
