//! Sharing a widget or a dashboard with everyone who uses OpenBudget.

use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::ListingEntry;
use openbudget_widgets::ListingKind;
use openbudget_widgets::ListingStatus;
use openbudget_widgets::ShareCheck;
use openbudget_widgets::limits;
use serde_json::Value;
use serde_json::json;

use super::Desk;
use super::Refusal;
use super::call;
use super::words;
use crate::components::calm;
use crate::components::calm::Unavailable as _;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::Form;
use crate::components::ledger_layout::Parts;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::pane;
use crate::components::ledger_layout::sheet;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::remember_keyed;
use crate::services::tasks;
use crate::theme::*;

/// A name nobody would share under, to ask what else stands in the way
/// before the person has typed theirs.
const NOBODY: &str = "Someone";

/// What is being shared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shared {
	pub(crate) kind: ListingKind,
	pub(crate) id: String,
	pub(crate) title: String,
	pub(crate) summary: String,
}

impl Shared {
	fn args(&self) -> Value {
		match self.kind {
			ListingKind::Widget => json!({"widgetId": self.id}),
			ListingKind::Dashboard => json!({"dashboardId": self.id}),
		}
	}
}

#[derive(Clone, Default)]
struct State {
	publisher: String,
	summary: String,
	/// What the person has been told the listing shows and does.
	check: Option<ShareCheck>,
	/// One of theirs with the same title, which this can take the place of.
	earlier: Option<String>,
	replace: bool,
	busy: bool,
	problem: Option<String>,
	done: Option<ListingStatus>,
}

#[derive(Clone)]
struct Sheet {
	desk: Desk,
	shared: Shared,
	state: RwSignal<State>,
}

impl Sheet {
	/// Reads what the listing would show, and the name last shared under.
	fn open(&self) {
		let sheet = self.clone();
		tasks::spawn(async move {
			let mut args = sheet.shared.args();
			args["publisher"] = json!(NOBODY);
			args["summary"] = json!(sheet.shared.summary);
			let check = call::<ShareCheck>(&sheet.desk.session, "gallery", "check", args).await;
			let mine =
				call::<Vec<ListingEntry>>(&sheet.desk.session, "gallery", "listMine", json!({}))
					.await
					.unwrap_or_default();
			sheet.state.try_update(|state| {
				match check {
					Ok(check) => {
						// A line nobody has written yet is not a mistake; it is
						// asked for when they press Share.
						state.problem = (!check.problems.is_empty()
							&& !sheet.shared.summary.trim().is_empty())
						.then(|| check.problems.join(" "));
						state.check = Some(check);
					}
					Err(refusal) => state.problem = Some(refusal.words()),
				}
				if state.publisher.is_empty()
					&& let Some(name) = mine.iter().find_map(|entry| entry.publisher.clone())
				{
					state.publisher = name;
				}
				state.earlier = mine
					.iter()
					.find(|entry| {
						entry.kind == sheet.shared.kind && entry.title == sheet.shared.title
					})
					.map(|entry| entry.id.clone());
				state.replace = state.earlier.is_some();
			});
		});
	}

	fn share(&self) {
		let Some(now) = self
			.state
			.with_untracked(|state| (!state.busy).then(|| state.clone()))
		else {
			return;
		};
		if now.publisher.trim().is_empty() {
			self.state.update(|state| {
				state.problem = Some(En.gallery_name_missing().to_owned());
			});
			return;
		}
		self.state.update(|state| {
			state.busy = true;
			state.problem = None;
		});
		let sheet = self.clone();
		tasks::spawn(async move {
			let mut args = sheet.shared.args();
			args["publisher"] = json!(now.publisher.trim());
			args["summary"] = json!(now.summary.trim());
			let answer = sheet.send(args, &now).await;
			sheet.state.try_update(|state| {
				state.busy = false;
				match answer {
					Ok(Outcome::Shared(status)) => state.done = Some(status),
					Ok(Outcome::Look(check)) => {
						state.problem = (!check.problems.is_empty())
							.then(|| check.problems.join(" "))
							.or_else(|| Some(En.gallery_look_again().to_owned()));
						state.check = Some(check);
					}
					Err(Refusal::Gone) => {}
					Err(refusal) => state.problem = Some(refusal.words()),
				}
			});
		});
	}

	/// Shares, unless the words typed since the last look would show
	/// everyone something the person has not been told about.
	async fn send(&self, mut args: Value, now: &State) -> Result<Outcome, Refusal> {
		let session = &self.desk.session;
		let check = call::<ShareCheck>(session, "gallery", "check", args.clone()).await?;
		let told = now.check.as_ref().is_some_and(|before| {
			check
				.mentions
				.iter()
				.all(|name| before.mentions.contains(name))
		});
		if !check.problems.is_empty() || !told {
			return Ok(Outcome::Look(check));
		}
		if now.replace
			&& let Some(earlier) = &now.earlier
		{
			args["listingId"] = json!(earlier);
		}
		let entry = call::<ListingEntry>(session, "gallery", "share", args).await?;
		Ok(Outcome::Shared(entry.status))
	}
}

enum Outcome {
	Shared(ListingStatus),
	Look(ShareCheck),
}

/// The sheet that shares `shared`; `close` closes it, and is told whether
/// anything was shared.
#[track_caller]
pub(crate) fn share_sheet(
	desk: &Desk,
	shared: &Shared,
	close: impl Fn(bool) + Send + Sync + Clone + 'static,
) -> Element {
	let key = (&shared.id, desk.session.generation());
	let this = Sheet {
		desk: desk.clone(),
		shared: shared.clone(),
		state: remember_keyed(&key, || State {
			summary: shared.summary.clone(),
			..State::default()
		}),
	};
	{
		let this = this.clone();
		remember_keyed(&(key, "open"), move || this.open());
	}
	let state = this.state.get();
	let signal = this.state;
	let shared_now = state.done.is_some();
	let close = move || {
		if !signal.with_untracked(|state| state.busy) {
			close(shared_now);
		}
	};
	let title = match shared.kind {
		ListingKind::Widget => En.gallery_share_widget(),
		ListingKind::Dashboard => En.gallery_share_dashboard(),
	};
	let header = View()
		.class("w-full flex-row items-start justify-between gap-2 px-4 pt-3")
		.child(
			Heading(2, title)
				.class(DISPLAY)
				.class("min-w-0 flex-1")
				.class(SHEET_TITLE),
		)
		.child(icon_button(En.widgets_close(), Icon::Close).on_press(close.clone()));
	if let Some(status) = state.done {
		let words = if status == ListingStatus::Held {
			En.gallery_shared_held()
		} else {
			En.gallery_shared()
		};
		return sheet(
			title,
			"gallery-share",
			Form::Dialog,
			Parts::new(pane(Status(words).class("text-base").class(LARGE_LEADING)))
				.header(header)
				.footer(
					View().class("w-full px-4 pt-2 pb-4").child(
						SketchPrimary(En.widgets_done())
							.class("w-full")
							.on_press(close.clone()),
					),
				),
			close,
		);
	}
	let name = labeled_editor(
		En.gallery_name(),
		TextInput()
			.placeholder(En.gallery_name_hint())
			.value(state.publisher.clone())
			.on_change(move |text| {
				let text = text.to_owned();
				signal.update(|state| {
					state.publisher = text;
					state.problem = None;
				});
			}),
		811,
	);
	let summary = labeled_editor(
		En.gallery_summary(),
		TextArea()
			.class("h-32 min-[600px]:h-20")
			.value(state.summary.clone())
			.on_change(move |text| {
				let text: String = text.chars().take(limits::SUMMARY).collect();
				signal.update(|state| {
					state.summary = text;
					state.problem = None;
				});
			}),
		812,
	);
	let told = match &state.check {
		None if state.problem.is_none() => Some(calm::status(En.gallery_checking())),
		None => None,
		Some(check) => Some(
			View()
				.class("w-full gap-3")
				.children((!check.mentions.is_empty()).then(|| {
					View()
						.test_id("gallery-mentions")
						.class("w-full gap-1 rounded-lg border-2 px-3 py-2")
						.class(BG_SUN_WASH)
						.class(BORDER_SUN_PEN)
						.child(
							Text(En.gallery_mentions(&check.mentions.join(", ")))
								.class("text-base")
								.class(LARGE_LEADING),
						)
				}))
				.child(words::list(En.gallery_people_see(), &check.permissions))
				.children(check.reviewed.then(|| {
					Text(En.gallery_reviewed())
						.class("text-sm")
						.class(TEXT_INK_2)
				})),
		),
	};
	let body = View()
		.class("w-full gap-4")
		.child(
			Text(En.gallery_share_about())
				.class("text-base")
				.class(LARGE_LEADING),
		)
		.child(name)
		.child(summary)
		.children(state.earlier.is_some().then(|| {
			View()
				.class("w-full flex-row items-center gap-1")
				.child(calm_forms::check(
					En.gallery_replace(),
					state.replace,
					move |replace| signal.update(|state| state.replace = replace),
				))
				.child(
					Text(En.gallery_replace())
						.aria_hidden(true)
						.class("min-w-0 flex-1 text-base"),
				)
		}))
		.children(told)
		.children(
			state
				.problem
				.clone()
				.map(|problem| Alert(problem).class("text-base").class(TEXT_OVERSPENT_PEN)),
		);
	let blocked = if state.busy {
		Some(En.gallery_sharing())
	} else if state.check.is_none() {
		Some(En.gallery_checking())
	} else {
		None
	};
	let go = {
		let this = this.clone();
		SketchPrimary(En.gallery_share())
			.test_id("gallery-share-go")
			.class("w-full")
			.unavailable(blocked)
			.on_press(move || this.share())
	};
	sheet(
		title,
		"gallery-share",
		Form::Full,
		Parts::new(pane(body))
			.header(header)
			.footer(View().class("w-full px-4 pt-2 pb-4").child(go)),
		close,
	)
}
