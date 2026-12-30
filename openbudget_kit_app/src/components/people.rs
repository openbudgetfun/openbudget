//! The people who share a budget, under Settings. The owner and admins
//! invite people by link or email with a role, change roles and remove
//! people; anyone else sees who has access and can leave.
//!
//! The lists are read only when the sheet opens, so Settings itself sends
//! nothing more. The server decides every right; this screen only hides
//! controls the person could not use.
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use crate::remember_keyed;
use leptoskit_skribble::ButtonVariant;
use openbudget_api::EntityInvite;
use openbudget_api::EntityMember;
use openbudget_api::EntityRole;

use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::calm::{self};
use crate::components::calm_forms;
use crate::components::entry_form;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::{self};
use crate::components::sketch::HandButton;
use crate::routes::Home;
use crate::routes::Navigation;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

/// What a role is called.
pub(crate) fn role_name(role: EntityRole) -> &'static str {
	match role {
		EntityRole::Owner => "Owner",
		EntityRole::Admin => "Admin",
		EntityRole::Editor => "Editor",
		EntityRole::Accountant => "Accountant",
		EntityRole::Viewer => "Viewer",
	}
}

/// What a role may do, in a sentence.
pub(crate) fn role_detail(role: EntityRole) -> &'static str {
	match role {
		EntityRole::Owner => "Can do everything, including deleting the budget.",
		EntityRole::Admin => "Can do everything except delete the budget, and can invite people.",
		EntityRole::Editor => "Can move money, add transactions and change envelopes.",
		EntityRole::Accountant => {
			"Can see everything and keep the books and tax records, but cannot move envelope money."
		}
		EntityRole::Viewer => "Can see the budget but cannot change anything.",
	}
}

#[derive(Clone, Debug, PartialEq)]
enum People {
	Loading,
	Failed,
	Ready {
		members: Vec<EntityMember>,
		invites: Vec<EntityInvite>,
	},
}

impl People {
	/// The caller's own role, once the list is read.
	fn mine(&self) -> Option<EntityRole> {
		match self {
			Self::Ready { members, .. } => members
				.iter()
				.find(|member| member.is_you)
				.map(|member| member.role),
			_ => None,
		}
	}
}

/// Everything the sheet keeps between frames.
#[derive(Clone)]
struct Sheet {
	session: Session,
	navigation: Navigation,
	entity_id: String,
	people: RwSignal<People>,
	busy: RwSignal<bool>,
	problem: RwSignal<Option<String>>,
	role: RwSignal<EntityRole>,
	email: RwSignal<String>,
	link: RwSignal<Option<String>>,
	editing: RwSignal<Option<String>>,
}

thread_local! {
	/// Whether Settings opens with the sheet up, once.
	static OPEN_NEXT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Opens the sheet over Settings the next time that screen opens.
pub(crate) fn open_next() {
	OPEN_NEXT.set(true);
}

pub(crate) fn take_open() -> bool {
	OPEN_NEXT.take()
}

/// The Settings section that opens the sheet.
pub(crate) fn section(open: RwSignal<bool>) -> Element {
	View()
		.class("w-full gap-1")
		.child(calm::section_heading("People"))
		.child(
			Text(
				"Share this budget with a partner, family or your accountant, and choose what \
				 each person can do.",
			)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
		.child(
			Pressable("People and invites")
				.class("relative min-h-11 flex-row items-center justify-between gap-2 py-2")
				.class(crate::theme::HOVER_BG_MIST)
				.child(calm::row_rule(Rule::Light))
				.child(Text("People and invites").class("min-w-0 flex-1 text-base"))
				.child(Icon::Right.draw("size-4", INK_2))
				.on_press(move || open.set(true)),
		)
}

/// The join link for an invite token, on this app's own origin.
pub(crate) fn join_link(token: &str) -> String {
	format!("{}/join?invite={token}", app_origin())
}

/// This app's own web address, which its server answers at.
pub(crate) fn app_origin() -> String {
	#[cfg(test)]
	return "https://openbudget.test".to_owned();
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	return web_sys::window()
		.and_then(|window| window.location().origin().ok())
		.unwrap_or_default();
	#[cfg(all(not(test), not(all(target_arch = "wasm32", feature = "web"))))]
	return crate::services::web_origin(option_env!("OPENBUDGET_KIT_URL"));
}

impl Sheet {
	fn load(&self) {
		self.read(false);
	}

	/// Reads the people again. A quiet read that fails keeps the list on
	/// screen.
	fn read(&self, quiet: bool) {
		let sheet = self.clone();
		let failed = move || {
			let keep = quiet && matches!(sheet.people.try_get_untracked(), Some(People::Ready { .. }));
			if !keep && sheet.people.try_get_untracked().is_some() {
				sheet.people.set(People::Failed);
			}
		};
		let sheet = self.clone();
		if !matches!(sheet.people.get_untracked(), People::Ready { .. }) {
			sheet.people.set(People::Loading);
		}
		tasks::spawn(async move {
			let entity_id = sheet.entity_id.clone();
			let members = sheet
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move { client.entity_members(&token, &entity_id).await }
				})
				.await;
			let Ok(members) = members else {
				failed();
				return;
			};
			let manages = members
				.iter()
				.any(|member| member.is_you && member.role.can_manage(EntityRole::Viewer));
			let invites = if manages {
				let entity_id = entity_id.clone();
				match sheet
					.session
					.request(|client, token| {
						let entity_id = entity_id.clone();
						async move { client.entity_invites(&token, &entity_id).await }
					})
					.await
				{
					Ok(invites) => invites,
					Err(_) => {
						failed();
						return;
					}
				}
			} else {
				Vec::new()
			};
			if sheet.people.try_get_untracked().is_none() {
				return;
			}
			sheet.people.set(People::Ready { members, invites });
		});
	}

	/// Runs one change, then reads the lists again. `failure` is what the
	/// person is told if it does not go through.
	fn change<F, Fut>(&self, failure: &'static str, run: F)
	where
		F: Fn(openbudget_api::Client, String) -> Fut + Clone + 'static,
		Fut: std::future::Future<Output = Result<(), openbudget_api::Error>> + 'static,
	{
		if self.busy.get_untracked() {
			return;
		}
		self.busy.set(true);
		self.problem.set(None);
		let sheet = self.clone();
		tasks::spawn(async move {
			let result = sheet
				.session
				.request(move |client, token| run.clone()(client, token))
				.await;
			if sheet.busy.try_get_untracked().is_none() {
				return;
			}
			sheet.busy.set(false);
			match result {
				Ok(()) => sheet.load(),
				Err(_) => sheet.problem.set(Some(failure.to_owned())),
			}
		});
	}

	fn invite(&self) {
		if self.busy.get_untracked() {
			return;
		}
		let email = self.email.get_untracked().trim().to_owned();
		if !email.is_empty() && !email.contains('@') {
			self.problem.set(Some(
				"Enter an email address, or leave it empty to make a link.".into(),
			));
			return;
		}
		self.busy.set(true);
		self.problem.set(None);
		self.link.set(None);
		let sheet = self.clone();
		let role = self.role.get_untracked();
		tasks::spawn(async move {
			let entity_id = sheet.entity_id.clone();
			let result = sheet
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					let email = email.clone();
					async move {
						let email = (!email.is_empty()).then_some(email.as_str());
						client.invite_member(&token, &entity_id, role, email).await
					}
				})
				.await;
			if sheet.busy.try_get_untracked().is_none() {
				return;
			}
			sheet.busy.set(false);
			match result {
				Ok(created) => {
					sheet.email.set(String::new());
					sheet.link.set(Some(join_link(&created.token)));
					sheet.load();
				}
				Err(_) => sheet.problem.set(Some(
					"Could not create the invite. Check your connection and try again.".into(),
				)),
			}
		});
	}

	fn leave(&self, user_id: String) {
		if self.busy.get_untracked() {
			return;
		}
		self.busy.set(true);
		self.problem.set(None);
		let sheet = self.clone();
		tasks::spawn(async move {
			let entity_id = sheet.entity_id.clone();
			let result = sheet
				.session
				.request(|client, token| {
					let (entity_id, user_id) = (entity_id.clone(), user_id.clone());
					async move { client.remove_member(&token, &entity_id, &user_id).await }
				})
				.await;
			if sheet.busy.try_get_untracked().is_none() {
				return;
			}
			sheet.busy.set(false);
			match result {
				Ok(()) => sheet.navigation.replace(Home),
				Err(_) => sheet.problem.set(Some(
					"Could not leave this budget. Check your connection and try again.".into(),
				)),
			}
		});
	}
}

fn member_row(sheet: &Sheet, member: EntityMember, mine: EntityRole) -> Element {
	let name = match (&member.label, member.is_you) {
		(Some(label), true) => format!("{label} (you)"),
		(None, true) => "You".to_owned(),
		(Some(label), false) => label.clone(),
		(None, false) => "Someone without a name".to_owned(),
	};
	let waiting = sheet.busy.get().then_some("Saving the last change…");
	let manages = !member.is_you && mine.can_manage(member.role);
	let editing = sheet.editing.get().as_deref() == Some(member.user_id.as_str());
	let mut actions = View().class("flex-row flex-wrap items-center gap-x-3");
	if manages {
		let open = sheet.editing;
		let id = member.user_id.clone();
		actions = actions.child(
			calm_forms::disclosure("Change role", editing)
				.aria_label(format!("Change {name}'s role"))
				.unavailable(waiting)
				.on_press(move || {
					open.update(|open| {
						*open = if open.as_deref() == Some(id.as_str()) {
							None
						} else {
							Some(id.clone())
						};
					})
				}),
		);
		let sheet_for_remove = sheet.clone();
		let id = member.user_id.clone();
		actions = actions.child(
			calm::action("Remove")
				.aria_label(format!("Remove {name}"))
				.unavailable(waiting)
				.on_press(move || {
					let (entity_id, id) = (sheet_for_remove.entity_id.clone(), id.clone());
					sheet_for_remove.change(
						"Could not remove them. Check your connection and try again.",
						move |client, token| {
							let (entity_id, id) = (entity_id.clone(), id.clone());
							async move { client.remove_member(&token, &entity_id, &id).await }
						},
					)
				}),
		);
	} else if member.is_you && member.role != EntityRole::Owner {
		let sheet_for_leave = sheet.clone();
		let id = member.user_id.clone();
		actions = actions.child(
			calm::action("Leave this budget")
				.unavailable(waiting)
				.on_press(move || sheet_for_leave.leave(id.clone())),
		);
	}
	let roles = editing.then(|| {
		let options = EntityRole::INVITABLE
			.into_iter()
			.filter(|role| mine.can_manage(*role))
			.map(|role| {
				let sheet = sheet.clone();
				let id = member.user_id.clone();
				calm_forms::choice_detail(role_name(role), role_detail(role), role == member.role)
					.on_press(move || {
						let (entity_id, id) = (sheet.entity_id.clone(), id.clone());
						sheet.editing.set(None);
						sheet.change(
							"Could not change the role. Check your connection and try again.",
							move |client, token| {
								let (entity_id, id) = (entity_id.clone(), id.clone());
								async move {
									client
										.change_member_role(&token, &entity_id, &id, role)
										.await
										.map(|_| ())
								}
							},
						)
					})
			});
		calm_forms::radio_group(&format!("{name}'s role"), "gap-1", options)
	});
	View()
		.role(Role::ListItem)
		.class("relative gap-1 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(
			View()
				.class("min-h-11 flex-row flex-wrap items-center justify-between gap-x-3")
				.child(
					View()
						.class("min-w-0 shrink grow gap-0.5")
						.child(Text(name.clone()).class("text-base"))
						.child(
							Text(role_name(member.role))
								.class("text-sm")
								.class(crate::theme::TEXT_INK_2),
						),
				)
				.child(actions),
		)
		.children(roles)
}

fn invite_row(sheet: &Sheet, invite: EntityInvite) -> Element {
	let who = invite
		.email
		.clone()
		.unwrap_or_else(|| "Anyone with the link".to_owned());
	let detail = format!(
		"{}, expires {}",
		role_name(invite.role),
		calm_forms::display_date(&invite.expires_at)
	);
	let waiting = sheet.busy.get().then_some("Saving the last change…");
	let cancel = {
		let sheet = sheet.clone();
		let id = invite.id.clone();
		move || {
			let id = id.clone();
			sheet.change(
				"Could not cancel the invite. Check your connection and try again.",
				move |client, token| {
					let id = id.clone();
					async move { client.revoke_invite(&token, &id).await }
				},
			)
		}
	};
	View()
		.role(Role::ListItem)
		.class("relative min-h-11 flex-row flex-wrap items-center justify-between gap-x-3 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(
			View()
				.class("min-w-0 shrink grow gap-0.5")
				.child(Text(who.clone()).class("text-base"))
				.child(
					Text(detail)
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				),
		)
		.child(
			calm::action("Cancel invite")
				.aria_label(format!("Cancel the invite for {who}"))
				.unavailable(waiting)
				.on_press(cancel),
		)
}

fn invite_form(sheet: &Sheet, mine: EntityRole) -> Element {
	let chosen = sheet.role.get();
	let options = EntityRole::INVITABLE
		.into_iter()
		.filter(|role| mine.can_manage(*role))
		.map(|role| {
			let pick = sheet.role;
			calm_forms::choice_detail(role_name(role), role_detail(role), role == chosen)
				.on_press(move || pick.set(role))
		});
	let email = sheet.email;
	let input = TextInput()
		.keyboard(Keyboard::Email)
		.autocomplete("off")
		.value(email.get())
		.on_change(move |value| email.set(value.to_owned()));
	let submit = {
		let sheet = sheet.clone();
		move || sheet.invite()
	};
	let busy = sheet.busy.get();
	let link = sheet.link.get().map(|link| {
		View()
			.class("gap-1")
			.child(
				Status(
					"Invite ready. Send this link to the person you invited. It works once and \
					 expires in 7 days.",
				)
				.class("text-sm"),
			)
			.child(
				View()
					.class("flex-row items-center gap-2")
					.child(
						Text(link.clone())
							.class("min-w-0 flex-1 text-sm")
							.test_id("invite-link"),
					)
					.children(copy_button("Copy the invite link", &link)),
			)
	});
	View()
		.class("gap-3")
		.child(calm::section_heading("Invite someone"))
		.child(calm_forms::radio_group("Their role", "gap-1", options))
		.child(entry_form::field(
			"Email (optional)",
			calm_forms::submits(input, submit.clone()),
			None,
			7,
		))
		.child(
			Text(
				"With an email, only that person can use the invite. Without one, anyone who \
				 opens the link first can join.",
			)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
		.child(
			HandButton::builder()
				.label(if busy { "Creating…" } else { "Create invite" })
				.theme(OPENBUDGET)
				.variant(ButtonVariant::Primary)
				.disabled(busy)
				.class(format!("{BODY} min-h-11 w-full md:w-auto md:px-10"))
				.on_press(submit)
				.build(),
		)
		.children(link)
}

/// Copies `text`, where the host gives the app a clipboard.
pub(crate) fn copy_button(label: &str, text: &str) -> Option<Element> {
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		let text = text.to_owned();
		Some(
			icon_button(label, Icon::Copy)
				.on_press(move || crate::components::intake::copy_text(&text)),
		)
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	{
		let _ = (label, text);
		None
	}
}

/// The sheet: who has access, open invites, and a way to invite someone.
pub(crate) fn sheet(
	session: &Session,
	navigation: &Navigation,
	entity_id: &str,
	open: RwSignal<bool>,
) -> Element {
	let generation = session.generation();
	let key = (generation, entity_id.to_owned());
	let sheet = Sheet {
		session: session.clone(),
		navigation: navigation.clone(),
		entity_id: entity_id.to_owned(),
		people: remember_keyed(&(key.clone(), "people"), || People::Loading),
		busy: remember_keyed(&(key.clone(), "people-busy"), || false),
		problem: remember_keyed(&(key.clone(), "people-problem"), || None),
		role: remember_keyed(&(key.clone(), "people-role"), || EntityRole::Viewer),
		email: remember_keyed(&(key.clone(), "people-email"), String::new),
		link: remember_keyed(&(key.clone(), "people-link"), || None),
		editing: remember_keyed(&(key.clone(), "people-editing"), || None),
	};
	{
		let sheet = sheet.clone();
		remember_keyed(&(key, "people-load"), move || {
			sheet.load();
			true
		});
	}
	let newer = live::observe(
		entity_id,
		&generation,
		Area::Members,
		sheet.busy.get()
			|| sheet.editing.get().is_some()
			|| !sheet.email.get().is_empty()
			|| matches!(sheet.people.get(), People::Loading),
	);
	if newer == LiveUpdate::Refresh {
		sheet.read(true);
	}
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(Heading(2, "People").class(DISPLAY).class("text-xl"))
		.child(icon_button("Close people", Icon::Close).on_press(move || open.set(false)));
	let people = sheet.people.get();
	let mine = people.mine();
	let list = match &people {
		People::Loading => calm::status("Reading who has access…"),
		People::Failed => {
			let sheet = sheet.clone();
			calm::error_retry("Could not read who has access.", move || sheet.load())
		}
		People::Ready { members, invites } => {
			let mine = mine.unwrap_or(EntityRole::Viewer);
			View()
				.class("gap-6")
				.child(
					View()
						.role(Role::List)
						.aria_label("People with access")
						.class("gap-0")
						.children(
							members
								.iter()
								.cloned()
								.map(|member| member_row(&sheet, member, mine)),
						),
				)
				.children((!invites.is_empty()).then(|| {
					View()
						.class("gap-1")
						.child(calm::section_heading("Open invites"))
						.child(
							View()
								.role(Role::List)
								.aria_label("Open invites")
								.class("gap-0")
								.children(
									invites
										.iter()
										.cloned()
										.map(|invite| invite_row(&sheet, invite)),
								),
						)
				}))
				.children(
					mine.can_manage(EntityRole::Viewer)
						.then(|| invite_form(&sheet, mine)),
				)
		}
	};
	let body = View()
		.class("gap-4")
		.child(
			Text(
				"Everyone here sees this budget and nothing else of yours. Each person's \
				 conversations with the Money Guide stay their own.",
			)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
		.children(newer.notice())
		.children(sheet.problem.get().map(entry_form::error_text))
		.child(list);
	ledger_layout::sheet(
		"People",
		"settings-people",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		move || open.set(false),
	)
}
