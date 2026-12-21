//! Privacy mode, under Settings: what it keeps private, what it doesn't,
//! and the switch. The status is read only when the sheet opens, so
//! Settings itself sends nothing more.
//!
//! Turning it on first checks the enclave from this device, so a browser
//! that cannot seal requests finds out here rather than mid-question.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::Error;
use openbudget_api::PrivateAiStatus;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm::Unavailable;
use crate::components::calm::{self};
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::icon_button;
use crate::components::ledger_layout::{self};
use crate::components::plans;
use crate::components::sketch::SketchPrimary;
use crate::routes::Navigation;
use crate::services::private_ai;
use crate::services::private_ai::Attested;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::*;

#[derive(Clone, Debug, PartialEq)]
enum Mode {
	Loading,
	Failed,
	Ready(PrivateAiStatus),
}

#[derive(Clone, Debug, PartialEq)]
enum Check {
	Idle,
	Checking,
	Verified(Attested),
}

#[derive(Clone, Copy)]
struct Sheet {
	mode: RwSignal<Mode>,
	check: RwSignal<Check>,
	busy: RwSignal<bool>,
	problem: RwSignal<Option<String>>,
}

/// The Settings section that opens the sheet.
pub(crate) fn section(open: RwSignal<bool>) -> Element {
	View()
		.class("w-full gap-1")
		.child(calm::section_heading("Privacy mode"))
		.child(
			Text(
				"Seal your Money Guide conversations on this device, so only you can read \
				 them.",
			)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
		.child(calm::navigation_row("Privacy mode").on_press(move || open.set(true)))
}

fn load(session: Session, sheet: Sheet) {
	sheet.mode.set(Mode::Loading);
	tasks::spawn(async move {
		let result = session
			.request(|client, token| async move { client.private_ai_status(&token).await })
			.await;
		sheet.mode.try_set(match result {
			Ok(status) => Mode::Ready(status),
			Err(_) => Mode::Failed,
		});
	});
}

/// Checks the enclave from this device. Turning on goes ahead only once it
/// is verified.
fn check(session: Session, sheet: Sheet, status: PrivateAiStatus, then_enable: bool) {
	if sheet.busy.get_untracked() {
		return;
	}
	sheet.busy.set(true);
	sheet.problem.set(None);
	sheet.check.set(Check::Checking);
	tasks::spawn(async move {
		let verified = private_ai::verify(&status).await;
		if sheet.busy.try_get_untracked().is_none() {
			return;
		}
		match verified {
			Ok(attested) => {
				sheet.check.set(Check::Verified(attested));
				if then_enable {
					switch(session, sheet, true).await;
				} else {
					sheet.busy.set(false);
				}
			}
			Err(problem) => {
				sheet.check.set(Check::Idle);
				sheet.busy.set(false);
				sheet.problem.set(Some(problem.message()));
			}
		}
	});
}

async fn switch(session: Session, sheet: Sheet, enabled: bool) {
	let result = session
		.request(|client, token| async move { client.set_private_ai(&token, enabled).await })
		.await;
	if sheet.busy.try_get_untracked().is_none() {
		return;
	}
	sheet.busy.set(false);
	match result {
		Ok(status) => sheet.mode.set(Mode::Ready(status)),
		// The server refused to turn it on: the plan does not include
		// privacy mode (the sheet then leads to the plans), or the server
		// has no enclave provider.
		Err(SessionError::Request(Error::Server { status: 403, .. })) if enabled => {
			if let Mode::Ready(status) = sheet.mode.get_untracked() {
				sheet.mode.set(Mode::Ready(PrivateAiStatus {
					entitled: false,
					..status
				}));
			}
		}
		Err(SessionError::Request(Error::Server { status: 400, .. })) if enabled => {
			sheet.problem.set(Some(En.private_mode_unavailable().to_string()));
		}
		Err(_) => sheet.problem.set(Some(if enabled {
			"Could not turn on privacy mode. Check your connection and try again.".into()
		} else {
			"Could not turn off privacy mode. Check your connection and try again.".into()
		})),
	}
}

fn turn_off(session: Session, sheet: Sheet) {
	if sheet.busy.get_untracked() {
		return;
	}
	sheet.busy.set(true);
	sheet.problem.set(None);
	tasks::spawn(switch(session, sheet, false));
}

/// A list of short lines, each behind a mark.
fn lines(label: &str, icon: Icon, pen: leptoskit_skribble::Tone, items: &[&str]) -> Element {
	View()
		.class("w-full gap-2")
		.child(Heading(3, label).class(DISPLAY).class("text-base"))
		.child(
			View()
				.role(Role::List)
				.aria_label(label)
				.class("w-full gap-2")
				.children(items.iter().map(|line| {
					View()
						.role(Role::ListItem)
						.class("w-full flex-row items-start gap-2")
						.child(
							View()
								.aria_hidden(true)
								.class("pt-0.5")
								.child(icon.draw("size-4", pen)),
						)
						.child(Text(*line).class("min-w-0 flex-1 text-sm"))
				})),
		)
}

/// The first characters of a fingerprint, enough to compare by eye.
fn short(fingerprint: &str) -> String {
	fingerprint.chars().take(12).collect()
}

fn verified(attested: &Attested) -> Element {
	let host = attested
		.enclave
		.trim_start_matches("https://")
		.trim_end_matches('/')
		.to_owned();
	let mut block = View()
		.test_id("private-mode-verified")
		.class("w-full gap-1 rounded-lg px-3 py-2")
		.class(tone_class("bg", MINT.wash))
		.child(Text(format!("Verified on this device: {host}")).class("text-sm font-semibold"));
	if let Some(code) = &attested.code {
		let matches = attested.hardware.as_deref() == Some(code.as_str());
		block = block.child(
			Text(if matches {
				format!(
					"It runs Tinfoil's published code (fingerprint {}…), as its hardware reports.",
					short(code)
				)
			} else {
				format!("Published code fingerprint {}…", short(code))
			})
			.class("text-sm"),
		);
	}
	block
}

struct Place<'a> {
	navigation: &'a Navigation,
	entity_id: &'a str,
}

fn controls(session: &Session, place: &Place<'_>, sheet: Sheet, status: &PrivateAiStatus) -> Element {
	if !status.available {
		return calm::empty(En.private_mode_unavailable(), None);
	}
	let device = private_ai::relay(status).err();
	let busy = sheet.busy.get();
	let waiting = busy.then_some("Wait for the current check to finish.");
	let mut block = View().class("w-full gap-3").child(
		Text(if status.enabled {
			"Privacy mode is on. New Money Guide questions are sealed on this device."
		} else {
			"Privacy mode is off."
		})
		.test_id("private-mode-state")
		.class("text-base font-semibold"),
	);
	if !status.entitled {
		block = block.child(plans::needs_plan(
			place.navigation,
			place.entity_id,
			En.plan_needs_plan_privacy(),
		));
	}
	if let Some(problem) = &device {
		block = block.child(
			Text(problem.message())
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		);
	}
	if status.enabled {
		let off_session = session.clone();
		block = block.child(
			SketchPrimary("Turn off privacy mode")
				.class("max-w-[16rem]")
				.unavailable(waiting)
				.on_press(move || turn_off(off_session.clone(), sheet)),
		);
	} else if status.entitled {
		let on_session = session.clone();
		let on_status = status.clone();
		let blocked = waiting.or(device
			.is_some()
			.then_some("This app can't seal requests yet."));
		block = block.child(
			SketchPrimary("Turn on privacy mode")
				.class("max-w-[16rem]")
				.unavailable(blocked)
				.on_press(move || check(on_session.clone(), sheet, on_status.clone(), true)),
		);
	}
	if device.is_none() && (status.enabled || status.entitled) {
		let check_session = session.clone();
		let check_status = status.clone();
		block = block.child(
			calm::action("Check the enclave")
				.unavailable(waiting)
				.on_press(move || check(check_session.clone(), sheet, check_status.clone(), false)),
		);
	}
	match sheet.check.get() {
		Check::Idle => {}
		Check::Checking => block = block.child(calm::status("Checking the enclave…")),
		Check::Verified(attested) => block = block.child(verified(&attested)),
	}
	block
}

/// The sheet: what stays private, what doesn't, and the switch.
pub(crate) fn sheet(
	session: &Session,
	navigation: &Navigation,
	entity_id: &str,
	open: RwSignal<bool>,
) -> Element {
	let generation = session.generation();
	let sheet = Sheet {
		mode: remember_keyed(&(generation, "private-mode"), || Mode::Loading),
		check: remember_keyed(&(generation, "private-mode-check"), || Check::Idle),
		busy: remember_keyed(&(generation, "private-mode-busy"), || false),
		problem: remember_keyed(&(generation, "private-mode-problem"), || None::<String>),
	};
	{
		let session = session.clone();
		remember_keyed(&(generation, "private-mode-load"), move || {
			load(session, sheet);
			true
		});
	}
	let header = View()
		.class("flex-row items-center justify-between gap-2")
		.child(Heading(2, "Privacy mode").class(DISPLAY).class("text-xl"))
		.child(icon_button("Close privacy mode", Icon::Close).on_press(move || open.set(false)));
	let state = match sheet.mode.get() {
		Mode::Loading => calm::status("Reading privacy mode…"),
		Mode::Failed => {
			let session = session.clone();
			calm::error_retry("Could not read privacy mode.", move || {
				load(session.clone(), sheet)
			})
		}
		Mode::Ready(status) => controls(
			session,
			&Place {
				navigation,
				entity_id,
			},
			sheet,
			&status,
		),
	};
	let body = View()
		.class("gap-5")
		.child(
			Text(
				"Your questions to the Money Guide are sealed on this device for a verified \
				 enclave: a locked computer whose hardware proves it runs published code. \
				 OpenBudget passes them on but can't open them.",
			)
			.class("text-sm"),
		)
		.child(lines(
			"What stays private",
			Icon::Check,
			MINT.pen,
			&[
				"Your questions and the guide's answers.",
				"The conversation itself. It stays in this page and is gone when you close it \
				 or start a new one.",
			],
		))
		.child(lines(
			"What OpenBudget still sees",
			Icon::Right,
			INK_2,
			&[
				"Your budget, as always.",
				En.private_mode_sees_brief(),
				En.private_mode_sees_tools(),
				En.private_mode_sees_suggestions(),
				"What each answer cost, to count it against your plan's AI allowance.",
			],
		))
		.child(
			Text(En.private_mode_no_preferences())
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.child(
			Text("Web search is off in privacy mode.")
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.children(sheet.problem.get().map(|message| {
			Alert(message)
				.class("text-sm")
				.class(crate::theme::TEXT_OVERSPENT_PEN)
		}))
		.child(state);
	ledger_layout::sheet(
		"Privacy mode",
		"settings-private-mode",
		ledger_layout::Form::Full,
		ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
		move || open.set(false),
	)
}
