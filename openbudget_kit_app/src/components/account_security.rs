//! Personal security. Only an explicit action requests a setup key or
//! recovery codes. Neither is a saved preference or a reusable query.
use leptoskit::native::Color;
use leptoskit::native::Role;
use leptoskit::native::vector::PathData;
use leptoskit::native::vector::VectorPath;
use leptoskit::native::vector::ViewBox;
use leptoskit::prelude::*;
use leptoskit_auth::RecoveryCodes;
use leptoskit_auth::TotpSetup;
use openbudget_api::Error;
use openbudget_api::verification::Change;
use openbudget_api::verification::Changed;
use openbudget_api::verification::Proof;
use openbudget_api::verification::Security;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::entry_form;
use crate::components::passkeys;
use crate::components::sketch::SketchButton;
use crate::remember_keyed;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;

#[derive(Clone)]
enum Screen {
	Closed,
	Methods(Security),
	Setup(TotpSetup),
	Codes(RecoveryCodes),
	Confirm(Removal),
}

#[derive(Clone)]
enum Removal {
	Totp,
	Passkey(String),
	ReplaceCodes,
}

#[derive(Clone)]
struct Panel {
	session: Session,
	generation: u64,
	screen: RwSignal<Screen>,
	code: RwSignal<String>,
	busy: RwSignal<bool>,
	error: RwSignal<Option<&'static str>>,
}

pub(crate) fn panel(session: &Session) -> Element {
	let generation = session.generation();
	let key = ("personal-verification", generation);
	let panel = Panel {
		session: session.clone(),
		generation,
		screen: remember_keyed(&(key, "screen"), || Screen::Closed),
		code: remember_keyed(&(key, "code"), String::new),
		busy: remember_keyed(&(key, "busy"), || false),
		error: remember_keyed(&(key, "error"), || None),
	};
	View()
		.class("w-full gap-5")
		.child(panel.render())
		.child(other_sessions(session, generation))
}

#[derive(Clone, Copy, PartialEq)]
enum OtherSessions {
	Idle,
	Confirm,
	Pending,
	Ended(u64),
	Failed(&'static str),
}

fn other_sessions(session: &Session, generation: u64) -> Element {
	use OtherSessions::*;

	let state = remember_keyed(&("other-sessions", generation), || Idle);
	let section = View()
		.class("w-full gap-3")
		.role(Role::Group)
		.aria_label("Other sessions")
		.child(calm::section_heading("Other sessions"));
	let current = state.get();
	if current == Pending {
		return section.child(calm::status("Signing out other devices…"));
	}
	if current == Confirm {
		let session = session.clone();
		return section
			.child(Status(
				"This will end every other session on your account. You’ll stay signed in here.",
			))
			.child(SketchButton("Cancel sign-out").on_press(move || state.set(Idle)))
			.child(SketchButton("End other sessions").on_press(move || {
				if state.try_get_untracked() != Some(Confirm) || session.generation() != generation
				{
					return;
				}
				state.set(Pending);
				tasks::spawn(end_other_sessions(session.clone(), generation, state));
			}));
	}
	let section =
		section.child(SketchButton("Sign out other devices").on_press(move || state.set(Confirm)));
	match current {
		Ended(0) => section.child(Status("There were no other sessions to end.")),
		Ended(1) => {
			section.child(Status(
				"Ended 1 other session. You’re still signed in here.",
			))
		}
		Ended(n) => {
			section.child(Status(format!(
				"Ended {n} other sessions. You’re still signed in here."
			)))
		}
		Failed(message) => section.child(Alert(message)),
		_ => section,
	}
}

async fn end_other_sessions(session: Session, generation: u64, state: RwSignal<OtherSessions>) {
	let result = session
		.request_once(generation, |client, token| {
			async move { client.sign_out_other_devices(&token).await }
		})
		.await;
	if session.generation() != generation {
		return;
	}
	let _ = state.try_set(match result {
		Ok(count) => OtherSessions::Ended(count),
		Err(SessionError::Request(Error::Server { status: 401, .. })) => {
			OtherSessions::Failed("Sign in again to end other sessions.")
		}
		Err(_) => {
			OtherSessions::Failed(
				"Couldn’t confirm sign-out on other devices. Check your connection and try again.",
			)
		}
	});
}

fn qr(setup: &TotpSetup) -> Option<Element> {
	let qr = leptoskit_auth::client::qr_code(&setup.uri)?;
	let side = qr.side() as f32;
	Some(
		Vector(ViewBox::new(0., 0., side, side).ok()?)
			.class("h-48 w-48 self-center bg-white")
			.aria_label("Scan with your authenticator app")
			.path(
				VectorPath::new(PathData::parse(&qr.path()).ok()?).fill(Color::rgba(0, 0, 0, 255)),
			),
	)
}

impl Panel {
	fn current(&self) -> bool {
		self.session.generation() == self.generation && self.busy.try_get_untracked() == Some(true)
	}

	fn send(&self, action: Change) {
		if self.busy.try_get_untracked() != Some(false)
			|| self.session.generation() != self.generation
		{
			return;
		}
		self.busy.set(true);
		self.error.set(None);
		let panel = self.clone();
		tasks::spawn(async move {
			let result = panel.run(action).await;
			if !panel.current() {
				return;
			}
			match result {
				Ok(screen) => {
					panel.code.set(String::new());
					panel.screen.set(screen);
				}
				Err(message) => panel.error.set(Some(message)),
			}
			panel.busy.set(false);
		});
	}

	async fn run(&self, mut action: Change) -> Result<Screen, &'static str> {
		loop {
			let answer = self
				.session
				.verification(self.generation, action)
				.await
				.map_err(|error| {
					match error {
						SessionError::Request(Error::Server { status: 403, .. }) => {
							"Confirmation expired. Close and reopen verification to confirm again."
						}
						SessionError::Request(Error::Server { status: 429, .. }) => {
							"Too many attempts. Try again later."
						}
						SessionError::Request(Error::Server { status: 400, .. }) => {
							"Verification failed. Try a fresh code or another passkey."
						}
						_ => {
							"Couldn’t update verification. Check your connection and sign in again if needed."
						}
					}
				})?;
			if !self.current() {
				return Err("Session changed.");
			}
			action = match answer {
				Changed::Status(status) => return Ok(Screen::Methods(status)),
				Changed::Setup(setup) => return Ok(Screen::Setup(setup)),
				Changed::Codes(codes)
				| Changed::Rotated {
					codes: Some(codes), ..
				} => return Ok(Screen::Codes(codes)),
				Changed::Rotated { codes: None, .. } | Changed::Removed => Change::Status,
				Changed::StepUpOptions(options) => {
					let credential = passkeys::get(options)
						.await
						.ok_or("Passkey cancelled or unavailable. Try another method.")?;
					Change::StepUp {
						proof: Proof::Passkey {
							credential: Box::new(credential),
						},
					}
				}
				Changed::RegisterOptions(options) => {
					let credential = passkeys::create(options)
						.await
						.ok_or("Passkey cancelled or unavailable. Try another device.")?;
					Change::Register {
						credential: Box::new(credential),
					}
				}
			};
			if !self.current() {
				return Err("Session changed.");
			}
		}
	}

	fn button(&self, label: &str, press: impl Fn(&Self) + Send + Sync + 'static) -> Element {
		let panel = self.clone();
		SketchButton(label)
			.enabled(!self.busy.get())
			.on_press(move || {
				if panel.busy.try_get_untracked() == Some(false) {
					panel.error.set(None);
					press(&panel);
				}
			})
	}

	fn render(&self) -> Element {
		let title = "Two-step verification";
		let mut view = View()
			.role(Role::Group)
			.aria_label(title)
			.class("w-full gap-3")
			.child(calm::section_heading(title));
		let screen = self.screen.get();
		let closed = matches!(screen, Screen::Closed);
		let saved = matches!(screen, Screen::Codes(_));
		view = match screen {
			Screen::Closed => view
				.child(Text("Add a passkey or authenticator app to protect your account after password, Google or Apple sign-in."))
				.child(self.button("Manage verification", |p| p.send(Change::Status))),
			Screen::Methods(security) => self.methods(view, security),
			Screen::Setup(setup) => {
				let manual_key = setup.secret.as_bytes().chunks(4)
					.map(String::from_utf8_lossy).collect::<Vec<_>>().join(" ");
				view.child(Text("Scan this QR code in your authenticator app, or enter the setup key below. Keep it private."))
					.children(qr(&setup))
					.child(Text(manual_key).class("text-base"))
					.child(self.code_form("Six-digit code", true))
			}
			Screen::Codes(codes) => view
				.child(calm::status("Save these recovery codes privately. You won’t see them again. Each works once, in place of your second step."))
				.children(codes.codes.into_iter().map(|code| Text(code).class(crate::theme::FIGURES))),
			Screen::Confirm(change) => self.confirm(view, change),
		};
		view.children(self.error.get().map(Alert))
			.children(self.busy.get().then(|| calm::status("Checking…")))
			.children((!closed).then(|| {
				self.button(
					if saved {
						"I’ve saved my codes"
					} else {
						"Close verification"
					},
					|p| {
						p.code.set(String::new());
						p.screen.set(Screen::Closed);
					},
				)
			}))
	}

	fn confirm(&self, view: Element, change: Removal) -> Element {
		let (question, label) = match &change {
			Removal::Totp => ("Remove your authenticator app?", "Remove authenticator"),
			Removal::Passkey(_) => ("Remove this passkey from OpenBudget?", "Remove passkey"),
			Removal::ReplaceCodes => ("Replace your recovery codes?", "Replace recovery codes"),
		};
		let warning = if matches!(change, Removal::ReplaceCodes) {
			"All your old recovery codes will stop working immediately."
		} else {
			"This signs out other devices. Removing your last method turns off two-step verification and deletes your recovery codes."
		};
		view.child(Text(question))
			.child(Text(warning))
			.child(self.button(label, move |p| {
				p.send(match &change {
					Removal::Totp => Change::DisableTotp,
					Removal::Passkey(id) => Change::Remove { id: id.clone() },
					Removal::ReplaceCodes => Change::ReplaceCodes,
				})
			}))
			.child(self.button("Cancel", |p| p.send(Change::Status)))
	}

	fn methods(&self, view: Element, security: Security) -> Element {
		let status = security.status;
		let mut view = view.child(calm::status(if status.enrolled() {
			let mut methods = Vec::new();
			if status.totp {
				methods.push("Authenticator app".to_owned());
			}
			if status.passkeys > 0 {
				methods.push(match status.passkeys {
					1 => "1 passkey".into(),
					n => format!("{n} passkeys"),
				});
			}
			let remaining = match status.recovery_codes {
				1 => "1 recovery code left".into(),
				n => format!("{n} recovery codes left"),
			};
			format!("On · {} · {remaining}", methods.join(" and "))
		} else {
			"Off · Choose a method to turn it on.".into()
		}));
		if !security.fresh {
			if !status.enrolled() {
				return view.child(Text(
					"For your security, sign out and sign in again before adding a method.",
				));
			}
			view = view.child(Text("Confirm it’s you to make changes."));
			if status.passkeys > 0 && passkeys::available() {
				view = view.child(
					self.button("Confirm with a passkey", |p| p.send(Change::StepUpOptions)),
				);
			}
			if status.totp || status.recovery_codes > 0 {
				let label = match (status.totp, status.recovery_codes) {
					(true, 0) => "Authenticator code",
					(false, _) => "Recovery code",
					_ => "Authenticator or recovery code",
				};
				view = view.child(self.code_form(label, false));
			} else if !passkeys::available() {
				view = view.child(Text("Use a device with your passkey to confirm."));
			}
			return view;
		}
		for key in security.passkeys {
			let id = key.id.to_string();
			view = view.child(self.button(
				&format!(
					"Remove {} · {}",
					key.name,
					key.created_at.format("%d %b %Y")
				),
				move |p| p.screen.set(Screen::Confirm(Removal::Passkey(id.clone()))),
			));
		}
		if passkeys::available() {
			view = view
				.child(Text(
					"A passkey can also sign you in directly with your device’s screen lock.",
				))
				.child(self.button("Add a passkey", |p| p.send(Change::RegisterOptions)));
		} else {
			view = view.child(Text(
				"Passkeys aren’t available here. Use a supported browser or device to add one.",
			));
		}
		view = if status.totp {
			view.child(self.button("Remove authenticator app", |p| {
				p.screen.set(Screen::Confirm(Removal::Totp))
			}))
		} else {
			view.child(self.button("Set up authenticator app", |p| p.send(Change::BeginTotp)))
		};
		if status.enrolled() {
			view = view.child(self.button("Get new recovery codes", |p| {
				p.screen.set(Screen::Confirm(Removal::ReplaceCodes))
			}));
		}
		view
	}

	fn code_form(&self, label: &str, setup: bool) -> Element {
		let panel = self.clone();
		let confirm = move || {
			let code = panel.code.get_untracked().trim().to_owned();
			if code.is_empty() {
				panel.error.set(Some("Enter a code to continue."));
				return;
			}
			panel.send(if setup {
				Change::ConfirmTotp { code }
			} else {
				Change::StepUp {
					proof: Proof::Code { code },
				}
			});
		};
		let value = self.code;
		let input = TextInput()
			.autocomplete("one-time-code")
			.value(value.get())
			.on_change(move |text| value.set(text.to_owned()));
		View()
			.class("gap-3")
			.child(entry_form::field(
				label,
				calm_forms::submits(input, confirm.clone()),
				None,
				77,
			))
			.child(entry_form::primary(
				if setup {
					"Turn on verification"
				} else {
					"Confirm"
				},
				"Checking…",
				self.busy.get(),
				confirm,
			))
	}
}
