//! A challenge lives only while this form is mounted. A new interaction
//! owns each attempt, with the same admission and navigation checks as login.
use leptoskit_auth::Factor;
use leptoskit_auth::SecondFactor;
use leptoskit_auth::SecondFactorResponse;
use openbudget_api::verification::Proof;

use super::*;
use crate::components::passkeys;

#[derive(Clone)]
struct Pending {
	step: SecondFactor,
	email: Option<String>,
	// A deferred reset changes the password on completion. A challenge
	// from the login after a confirmed reset is an ordinary sign-in.
	deferred_reset: Option<RwSignal<EmailCodeStep>>,
}

#[derive(Clone, Copy)]
pub(super) struct Verification {
	pending: RwSignal<Option<Pending>>,
	code: RwSignal<String>,
}

impl Verification {
	pub(super) fn remembered(key: &impl std::hash::Hash) -> Self {
		Self {
			pending: remember_keyed(&(key, "second-factor"), || None),
			code: remember_keyed(&(key, "second-code"), String::new),
		}
	}

	#[cfg(test)]
	pub(super) fn new_for_test() -> Self {
		Self {
			pending: RwSignal::new(None),
			code: RwSignal::new(String::new()),
		}
	}

	fn clear(self) {
		self.pending.set(None);
		self.code.set(String::new());
	}
}

impl Interaction {
	pub(super) fn pending(&mut self, step: SecondFactorResponse, email: Option<String>) {
		self.challenge(step, email, None);
	}

	pub(super) fn challenge(
		&mut self,
		step: SecondFactorResponse,
		email: Option<String>,
		deferred_reset: Option<RwSignal<EmailCodeStep>>,
	) {
		self.finish();
		self.entry.verification.code.set(String::new());
		self.entry.verification.pending.set(Some(Pending {
			step: step.second_factor,
			email,
			deferred_reset,
		}));
	}
}

enum Attempt {
	SignIn(RwSignal<String>),
	Passkey,
	Code,
}

impl Entry {
	pub(super) fn passkey_button(
		&self,
		after: After,
		password: RwSignal<String>,
	) -> Option<Element> {
		if self.session.restoring() || !passkeys::available() {
			return None;
		}
		let entry = self.clone();
		Some(
			SketchButton("Sign in with a passkey")
				.enabled(self.busy.get().is_none())
				.on_press(move || entry.verify(after.clone(), Attempt::SignIn(password))),
		)
	}

	pub(super) fn second_step(&self, after: After) -> Option<Element> {
		let verification = self.verification;
		let pending = verification.pending.get()?;
		let factors = &pending.step.factors;
		let totp = factors.contains(&Factor::Totp);
		let recovery = factors.contains(&Factor::RecoveryCode);
		let busy = self.busy.get().is_some();
		let mut form = View()
			.class("gap-4")
			.child(calm::section_heading("Two-step verification"))
			.child(calm::status("Confirm it’s you within five minutes."));
		if factors.contains(&Factor::Passkey) {
			let entry = self.clone();
			let after = after.clone();
			form = form.child(if passkeys::available() {
				SketchButton("Use a passkey")
					.enabled(!busy)
					.on_press(move || entry.verify(after.clone(), Attempt::Passkey))
			} else {
				Text(
					"Passkeys aren’t available here. You can use a supported browser on another device.",
				)
			});
		}
		if totp || recovery {
			let label = match (totp, recovery) {
				(true, true) => "Authenticator or recovery code",
				(true, _) => "Authenticator code",
				_ => "Recovery code",
			};
			let entry = self.clone();
			let submit = move || entry.verify(after.clone(), Attempt::Code);
			let problem = self.problem;
			let input = TextInput()
				.class(FIGURES)
				.autocomplete("one-time-code")
				.value(verification.code.get())
				.on_change(move |text| {
					verification.code.set(text.to_owned());
					problem.set(None);
				});
			form = form
				.child(field(
					label,
					calm_forms::submits(input, submit.clone()),
					error_for(&problem.get(), Part::Code),
					4,
				))
				.child(primary("Verify", "Verifying…", busy, submit));
		}
		let problem = self.problem;
		Some(
			form.children(error_for(&problem.get(), Part::Form).map(error_text))
				.child(
					SketchButton("Start again")
						.enabled(!busy)
						.on_press(move || {
							verification.clear();
							problem.set(None);
						}),
				),
		)
	}

	fn verify(&self, after: After, attempt: Attempt) {
		let Some(mut interaction) = self.start() else {
			return;
		};
		let session = self.session.clone();
		let verification = self.verification;
		let pending = verification.pending.get_untracked();
		let problem = self.problem;
		let code = verification.code.get_untracked();
		let by_code = matches!(attempt, Attempt::Code);
		if by_code && code.trim().is_empty() {
			problem.set(Some((Part::Code, "Enter a code to continue.".into())));
			return;
		}
		tasks::spawn(async move {
			if !interaction.admit(false).await {
				return;
			}
			let client = session.client();
			let token = pending.as_ref().and_then(|p| p.step.token.clone());
			let reset = pending.as_ref().and_then(|p| p.deferred_reset);
			let mut completing = false;
			let result = async {
				let proof = if by_code {
					Proof::Code {
						code: code.trim().to_owned(),
					}
				} else {
					let options = client.passkey_options(token.clone()).await?;
					if !interaction.current() {
						return Ok(None);
					}
					let Some(credential) = passkeys::get(options.options).await else {
						return Ok(None);
					};
					if !interaction.current() {
						return Ok(None);
					}
					if matches!(attempt, Attempt::SignIn(_)) {
						return client
							.passkey_login(options.token.ok_or(Error::InvalidPayload)?, credential)
							.await
							.map(Some);
					}
					Proof::Passkey {
						credential: Box::new(credential),
					}
				};
				// Fetching passkey options cannot complete the reset.
				completing = true;
				client
					.complete_login(token.ok_or(Error::InvalidPayload)?, proof)
					.await
					.map(Some)
			}
			.await;
			if !interaction.received(&result) {
				return;
			}
			if let (Some(step), Err(error)) = (reset, &result) {
				let expired = matches!(error, Error::Server { status: 410, .. });
				if expired || (completing && !definitely_refused(error)) {
					verification.clear();
					let message = if expired {
						step.set(EmailCodeStep::Restart);
						"Verification expired. Start a new password reset."
					} else {
						step.set(EmailCodeStep::Recover);
						RESET_UNCONFIRMED
					};
					problem.set(Some((Part::Form, message.into())));
					return;
				}
			}
			let message = match result {
				Ok(Some(login)) => {
					if let Some(step) = reset {
						step.set(EmailCodeStep::Changed);
					}
					if let Attempt::SignIn(password) = attempt {
						password.set(String::new());
					}
					verification.clear();
					interaction
						.open(login, after, pending.and_then(|p| p.email), None)
						.await;
					return;
				}
				Ok(None) => {
					interaction.finish();
					"Passkey request cancelled or unavailable. Try again or choose another way."
				}
				Err(Error::Server { status: 410, .. }) => {
					verification.clear();
					"Verification expired. Start again."
				}
				Err(Error::Server { status: 429, .. }) => "Too many attempts. Try again later.",
				Err(error) => {
					match failure(&error) {
						Failure::Away(message) => message,
						Failure::Refused(_) if by_code => {
							problem.set(Some((
								Part::Code,
								"That code didn’t work. Try a new or unused code.".into(),
							)));
							return;
						}
						Failure::Refused(_) => {
							"That passkey didn’t work. Try again or choose another way."
						}
					}
				}
			};
			problem.set(Some((Part::Form, message.into())));
		});
	}
}
