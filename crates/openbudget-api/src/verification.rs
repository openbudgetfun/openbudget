//! First-party bearer transport. A pending challenge belongs only to the
//! active form. Only a completed sign-in may be handed to session storage.
use leptoskit_auth::CreationChallengeResponse;
use leptoskit_auth::MfaStatus;
use leptoskit_auth::PasskeyInfo;
use leptoskit_auth::PasskeyOptions;
use leptoskit_auth::PublicKeyCredential;
use leptoskit_auth::RecoveryCodes;
use leptoskit_auth::RegisterPublicKeyCredential;
use leptoskit_auth::RequestChallengeResponse;
use leptoskit_auth::SecondFactorResponse;
use leptoskit_auth::TotpSetup;
use serde::Deserialize;
use serde::Serialize;

use crate::AuthSuccess;
use crate::Client;
use crate::Error;

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum LoginStep {
	Verify(SecondFactorResponse),
	SignedIn(AuthSuccess),
}

pub enum ResetStep {
	Verify(SecondFactorResponse),
	Changed,
}

impl ResetStep {
	// Only an explicit acknowledgement authorizes automatic sign-in. Serde
	// also accepts positional arrays for structs, so check both object shapes.
	fn decode(value: &serde_json::Value) -> Result<Self, Error> {
		let reply = value
			.as_object()
			.filter(|fields| fields.len() == 1)
			.ok_or(Error::InvalidPayload)?;
		if reply.get("ok").and_then(serde_json::Value::as_bool) == Some(true) {
			return Ok(Self::Changed);
		}
		let Some(fields) = reply
			.get("second_factor")
			.and_then(serde_json::Value::as_object)
		else {
			return Err(Error::InvalidPayload);
		};
		let response =
			SecondFactorResponse::deserialize(value).map_err(|_| Error::InvalidPayload)?;
		let step = &response.second_factor;
		if fields.len() != 3
			|| step.expires_in == 0
			|| step.factors.is_empty()
			|| step
				.factors
				.iter()
				.enumerate()
				.any(|(i, factor)| step.factors[..i].contains(factor))
			|| !step.token.as_deref().is_some_and(|token| {
				!token.is_empty()
					&& token
						.bytes()
						.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
			}) {
			return Err(Error::InvalidPayload);
		}
		Ok(Self::Verify(response))
	}
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Security {
	pub status: MfaStatus,
	pub passkeys: Vec<PasskeyInfo>,
	pub fresh: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Proof {
	Code {
		code: String,
	},
	Passkey {
		credential: Box<PublicKeyCredential>,
	},
}

/// These operations always require the caller's live bearer session.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "action")]
pub enum Change {
	Status,
	BeginTotp,
	ConfirmTotp {
		code: String,
	},
	RegisterOptions,
	Register {
		credential: Box<RegisterPublicKeyCredential>,
	},
	StepUpOptions,
	StepUp {
		proof: Proof,
	},
	DisableTotp,
	Remove {
		id: String,
	},
	ReplaceCodes,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "result")]
pub enum Changed {
	Status(Security),
	Setup(TotpSetup),
	RegisterOptions(CreationChallengeResponse),
	StepUpOptions(RequestChallengeResponse),
	Rotated {
		login: AuthSuccess,
		codes: Option<RecoveryCodes>,
	},
	Codes(RecoveryCodes),
	Removed,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "action")]
pub enum Challenge {
	SignInOptions,
	SignIn {
		token: String,
		credential: Box<PublicKeyCredential>,
	},
	SecondOptions {
		token: String,
	},
	Complete {
		token: String,
		proof: Proof,
	},
}

impl Client {
	pub async fn login_step(&self, email: &str, password: &str) -> Result<LoginStep, Error> {
		self.call(
			"emailIdp",
			"login",
			&serde_json::json!({"email":email, "password":password}),
			None,
		)
		.await
	}

	pub async fn reset_step(&self, token: &str, password: &str) -> Result<ResetStep, Error> {
		let reply = self
			.call_value(
				"emailIdp",
				"finishPasswordReset",
				&serde_json::json!({
					"finishPasswordResetToken":token, "newPassword":password
				}),
				None,
			)
			.await?;
		ResetStep::decode(&reply)
	}

	pub async fn passkey_options(&self, second: Option<String>) -> Result<PasskeyOptions, Error> {
		let action = match second {
			Some(token) => Challenge::SecondOptions { token },
			None => Challenge::SignInOptions,
		};
		self.call("auth", "challenge", &action, None).await
	}

	pub async fn passkey_login(
		&self,
		token: String,
		credential: PublicKeyCredential,
	) -> Result<AuthSuccess, Error> {
		self.call(
			"auth",
			"challenge",
			&Challenge::SignIn {
				token,
				credential: Box::new(credential),
			},
			None,
		)
		.await
	}

	pub async fn complete_login(&self, token: String, proof: Proof) -> Result<AuthSuccess, Error> {
		let request = serde_json::to_value(Challenge::Complete { token, proof })
			.map_err(|_| Error::InvalidPayload)?;
		let reply = self.call_value("auth", "challenge", &request, None).await?;
		// A deferred reset may have committed even if its response is unusable.
		if !reply.is_object() || reply.get("second_factor").is_some() || reply.get("ok").is_some() {
			return Err(Error::InvalidPayload);
		}
		let login = AuthSuccess::deserialize(&*reply).map_err(|_| Error::InvalidPayload)?;
		if login.token.trim().is_empty()
			|| login.auth_user_id.trim().is_empty()
			|| login.auth_strategy.trim().is_empty()
			|| login
				.refresh_token
				.as_deref()
				.is_none_or(|token| token.trim().is_empty())
		{
			return Err(Error::InvalidPayload);
		}
		Ok(login)
	}

	pub async fn verification(&self, token: &str, action: &Change) -> Result<Changed, Error> {
		self.call("auth", "verification", action, Some(token)).await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_pending_step_is_never_a_login_or_a_debuggable_secret() {
		let value = serde_json::json!({"second_factor":{
			"token":"private", "factors":["totp","recovery_code"], "expires_in":300
		}});
		let step: LoginStep = serde_json::from_value(value.clone()).unwrap();
		assert!(matches!(step, LoginStep::Verify(_)));
		assert!(!format!("{step:?}").contains("private"));
		assert!(serde_json::from_value::<AuthSuccess>(value).is_err());
	}
}
