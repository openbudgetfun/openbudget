//! Deleting the account: what goes, one confirmation with the account's
//! email typed out, and the server's answer in plain words.
//!
//! The server refuses while an OpenBudget Plus subscription renews or a
//! payment may still complete, and the page says so. It asks for a sign-in
//! from the last ten minutes: then the page offers to sign in again, and
//! the sign-in sheet returns here. When no answer comes back, the deletion
//! may still be running: the page asks a few times, a few seconds apart,
//! whether the account still exists, and never says it failed. On
//! success this device forgets the sign-in and opens the sign-in page; the
//! server has already ended every session.
//!
//! All of that only where the server allows self-serve deletion (its
//! sign-in says so). Elsewhere, or once the server refuses it, the page
//! offers [`account_deletion::request`] instead, which asks support. A
//! refusal also offers that request, so nobody is left without a way.

use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_api::AccountDeletionRefusal;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::account::AccountSettings;
use crate::components::account_deletion;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::navigation;
use crate::remember_keyed;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::GUTTER;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct DeleteAccount {
	pub entity_id: String,
}

impl DeleteAccount {
	pub fn new(entity_id: impl Into<String>) -> Self {
		Self {
			entity_id: entity_id.into(),
		}
	}
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Stage {
	#[default]
	Reading,
	Confirming,
	Deleting,
	/// No answer came back: asking whether the account still exists.
	Checking,
	/// The sign-in is too old to delete the account.
	SignInAgain,
	Refused(&'static str),
	/// The server does not let people delete their own account.
	Unavailable,
}

#[component]
pub fn Page(route: &DeleteAccount, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let stage = remember_keyed(&(&route.entity_id, generation, "delete-account"), Stage::default);
	let typed = remember_keyed(&(&route.entity_id, generation, "delete-account-typed"), String::new);
	// The account's email when this device knows it; otherwise a fixed word.
	let email = session.email();
	let (expected, prompt) = match &email {
		Some(email) => (email.clone(), En.account_life_confirm_type_email(email)),
		None => (
			En.account_life_confirm_word().to_owned(),
			En.account_life_confirm_type_word().to_owned(),
		),
	};

	let back = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::back_action(En.account_life_settings_title()).on_press(move || {
			navigation::return_to(&navigation, AccountSettings::new(entity_id.clone()))
		})
	};
	let header = View()
		.class("w-full gap-1.5")
		.child(back.class("self-start"))
		.child(calm::title(En.account_life_delete_title()));
	let page = move |body: Element| {
		View().class("h-full w-full").child(
			ScrollView().class("h-full w-full shrink-0").child(
				calm::column(if crate::navigation::full_sidebar_width() {
					"max-w-[68rem]"
				} else {
					"max-w-[44rem]"
				})
					.class("gap-6 pb-6")
					.child(header)
					.child(body),
			),
		)
	};
	// What goes is marked ✕; what stays with other people is marked →.
	let mark = |text: &str, kept: bool| {
		View()
			.role(Role::ListItem)
			.class("flex-row gap-2")
			.child(
				Text(if kept { "→" } else { "✕" })
					.aria_hidden(true)
					.class("text-base font-bold")
					.class(if kept {
						crate::theme::TEXT_INK_2
					} else {
						crate::theme::TEXT_OVERSPENT_PEN
					}),
			)
			.child(Text(text.to_owned()).class("min-w-0 flex-1 text-base"))
	};
	let point = |text: &str| mark(text, false);
	let removed_list = || {
		View()
			.role(Role::List)
			.aria_label(En.account_life_what_is_deleted_title())
			.class("w-full gap-2")
			.child(point(En.account_life_what_is_deleted_plans()))
			.child(mark(En.account_life_what_is_deleted_shared(), true))
			.child(point(En.account_life_what_is_deleted_links()))
			.child(point(En.account_life_what_is_deleted_profile()))
	};
	let deleted = View()
		.class("w-full gap-3 px-4 py-4")
		.child(
			Text(En.account_life_delete_notice())
				.class("w-full text-lg font-bold")
				.class(crate::theme::TEXT_OVERSPENT_PEN),
		)
		.child(Text(En.account_life_what_is_deleted_title()).class("text-base font-bold"))
		.child(removed_list());

	if !session.self_serve_deletion() || stage.get() == Stage::Unavailable {
		// Deletion goes through support here: what it removes, how the
		// request is handled, and the one button that sends it.
		let export = {
			let navigation = navigation.clone();
			let entity_id = route.entity_id.clone();
			crate::components::sketch::SketchButton("Download your data first")
				.class("w-auto px-4")
				.on_press(move || navigation.navigate(AccountSettings::new(entity_id.clone())))
		};
		let steps = calm::steps(
			&[
				(
					crate::components::ledger_icons::Icon::Nudge,
					crate::theme::SKY,
					"You send the request",
					"It goes to support from your signed-in account.",
				),
				(
					crate::components::ledger_icons::Icon::Lock,
					crate::theme::GRAPE,
					"Support checks it is you",
					"They reply to your sign-in email before anything changes.",
				),
				(
					crate::components::ledger_icons::Icon::Accounts,
					crate::theme::SUN,
					"Shared budgets are sorted",
					"People you share a budget with hear about it first.",
				),
			],
			false,
		);
		return page(
			View()
				.class("w-full gap-6")
				.child(crate::components::sketch::long_sticker(
					crate::theme::CORAL,
					44,
					View()
						.class("w-full gap-3 px-5 py-5")
						.child(
							Text("Ask support to delete your account")
								.role(Role::Heading)
								.class("text-lg font-bold")
								.class(crate::theme::TEXT_INK),
						)
						.child(Text(En.account_life_delete_unavailable()).class("text-base"))
						// Keeping a copy comes before asking to delete, side by
						// side, each as wide as its words.
						.child(
							View()
								.class("w-full flex-row flex-wrap items-center gap-3")
								.child(export)
								.child(account_deletion::request(&session)),
						),
				))
				.child(
					View()
						.class("w-full gap-6 min-[1100px]:flex-row min-[1100px]:items-start")
						.child(
							View()
								.class("w-full min-w-0 gap-3 min-[1100px]:flex-1 min-[1100px]:basis-0")
								.child(calm::section_heading("What happens next"))
								.child(steps),
						)
						.child(
							View()
								.class("w-full min-w-0 gap-3 min-[1100px]:flex-1 min-[1100px]:basis-0")
								.child(calm::section_heading(En.account_life_what_is_deleted_title()))
								.child(removed_list()),
						),
				),
		);
	}
	let current = stage.get();
	let delete = {
		let session = session.clone();
		let navigation = navigation.clone();
		move || {
			if stage.get_untracked() == Stage::Deleting {
				return;
			}
			stage.set(Stage::Deleting);
			let session = session.clone();
			let navigation = navigation.clone();
			tasks::spawn(async move {
				let result = session
					.request(|client, token| async move { client.delete_my_account(&token).await })
					.await;
				if session.generation() != generation {
					return;
				}
				let refusal = match result {
					Ok(()) => return session.forget_deleted_account(navigation).await,
					Err(SessionError::Request(error)) => AccountDeletionRefusal::of(&error),
					// The session ended or changed: the sign-in sheet or the
					// new session's screen takes over.
					Err(_) => return,
				};
				let next = match refusal {
					AccountDeletionRefusal::SubscriptionRenews => {
						Stage::Refused(En.account_life_subscription_active())
					}
					AccountDeletionRefusal::PaymentInProgress => {
						Stage::Refused(En.account_life_payment_in_progress())
					}
					AccountDeletionRefusal::SignInAgain => Stage::SignInAgain,
					AccountDeletionRefusal::Unavailable => Stage::Unavailable,
					AccountDeletionRefusal::Other => Stage::Refused(En.account_life_delete_failed()),
					AccountDeletionRefusal::NoAnswer => {
						stage.try_set(Stage::Checking);
						if gone_after_waiting(&session, generation).await {
							return session.forget_deleted_account(navigation).await;
						}
						// It may still be deleting: never say it failed.
						Stage::Refused(En.account_life_delete_unknown())
					}
				};
				if session.generation() == generation {
					stage.try_set(next);
				}
			});
		}
	};
	let action = match current {
		Stage::SignInAgain => {
			let session = session.clone();
			View()
				.role(Role::Group)
				.aria_label(En.account_life_sign_in_again_title())
				.class("w-full gap-3 rounded-lg p-3")
				.class(crate::theme::BG_MIST)
				.child(Text(En.account_life_sign_in_again_title()).class("text-lg font-semibold"))
				.child(Text(En.account_life_sign_in_again_body()).class("text-base"))
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-3")
						.child(
							SketchPrimary(En.account_life_sign_in_again_button())
								.class("min-[600px]:w-auto")
								.on_press(move || session.ask_to_sign_in_again()),
						)
						.child(calm::action(En.account_life_cancel()).on_press(move || stage.set(Stage::Reading))),
				)
		}
		Stage::Confirming | Stage::Deleting | Stage::Checking => {
			let keep = stage;
			let waiting = match current {
				Stage::Deleting => Some(En.account_life_deleting()),
				Stage::Checking => Some(En.account_life_delete_checking()),
				_ => None,
			};
			let matches = typed_matches(&typed.get(), &expected);
			let field = TextInput()
				.keyboard(Keyboard::Email)
				.value(typed.get())
				.placeholder(expected.clone())
				.on_change(move |text| typed.set(text.to_owned()));
			let reason = waiting.map(str::to_owned).or_else(|| (!matches).then(|| prompt.clone()));
			View()
				.role(Role::Group)
				.aria_label(En.account_life_confirm_title())
				.class("w-full gap-3 rounded-lg p-3")
				.class(crate::theme::BG_MIST)
				.child(Text(En.account_life_confirm_title()).class("text-lg font-semibold"))
				.child(Text(En.account_life_confirm_body()).class("text-base"))
				.child(labeled_editor(&prompt, field, 48))
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-3")
						.child(
							SketchPrimary(En.account_life_confirm_button())
								.class("min-[600px]:w-auto")
								.unavailable(reason)
								.on_press(delete),
						)
						.child(
							calm::action(En.account_life_cancel())
								.unavailable(waiting)
								.on_press(move || {
									typed.set(String::new());
									keep.set(Stage::Reading);
								}),
						),
				)
				.children(waiting.map(calm::status))
		}
		Stage::Reading | Stage::Refused(_) | Stage::Unavailable => {
			SketchButton(En.account_life_delete_button())
				.class("self-start min-[600px]:w-auto")
				.on_press(move || stage.set(Stage::Confirming))
		}
	};
	// A refusal keeps the request to support within reach.
	let refused = match current {
		Stage::Refused(message) => {
			Some(
				View()
					.class("w-full gap-3")
					.child(Alert(message).class("text-base"))
					.child(Text(En.account_life_ask_support_instead()).class("text-base"))
					.child(account_deletion::request(&session)),
			)
		}
		_ => None,
	};

	page(
		View()
			.class("w-full gap-6")
			.child(crate::components::sketch::long_sticker(crate::theme::CORAL, 43, deleted))
			.child(
				View()
					.class("w-full gap-2")
					.child(calm::section_heading(En.account_life_before_you_go()))
					.child(Text(En.account_life_export_first()).class("w-full text-base"))
					.child(Text(En.account_life_delete_emailed()).class("w-full text-base"))
					.child(
						Text(En.account_life_subscription_hint())
							.class("w-full text-base")
							.class(crate::theme::TEXT_INK_2),
					),
			)
			.children(refused)
			.child(action),
	)
}

/// Whether what was typed confirms: the email ignoring case and spaces
/// around it, or the fixed word exactly.
fn typed_matches(typed: &str, expected: &str) -> bool {
	let typed = typed.trim();
	if expected.contains('@') {
		typed.eq_ignore_ascii_case(expected)
	} else {
		typed == expected
	}
}

/// How many times, and how far apart, the page asks after a lost reply.
const CHECKS: u32 = 4;
const BETWEEN_CHECKS_MS: u32 = 3_000;

/// Whether the account turned out to be gone, asking up to [`CHECKS`]
/// times: a deletion that waited on a lock can commit after its reply was
/// lost, so one "still there" settles nothing.
async fn gone_after_waiting(session: &session::Session, generation: u64) -> bool {
	for check in 0..CHECKS {
		if session.generation() != generation {
			return false;
		}
		if still_exists(session).await == Some(false) {
			return true;
		}
		if check + 1 < CHECKS {
			crate::services::reader::wait(BETWEEN_CHECKS_MS).await;
		}
	}
	false
}

/// Whether the account still exists, asked after a deletion got no answer:
/// `Some(false)` when the server no longer knows the session, `None` when
/// it could not be asked.
async fn still_exists(session: &session::Session) -> Option<bool> {
	match session
		.request(|client, token| async move { client.list_entities(&token, None).await })
		.await
	{
		Ok(_) => Some(true),
		Err(SessionError::SignedOut) => Some(false),
		Err(_) => None,
	}
}
