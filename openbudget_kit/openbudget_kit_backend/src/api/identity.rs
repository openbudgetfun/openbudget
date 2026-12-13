//! Translate the existing multi-step client flow to Kit email proof, Argon2
//! and rotating bearer sessions. No passwords or verification codes are stored here.
use super::*;
use axum::http::HeaderMap;
use leptoskit_auth::{RequestInfo, SessionToken, SignIn, Transport};
const REJECT: StatusCode = StatusCode::UNAUTHORIZED;
pub(super) fn routes(auth: Auth) -> Router {
	Router::new()
		.route("/emailIdp/{method}", post(handle))
		.route("/session/{method}", post(handle))
		.with_state(auth)
}
fn credentials(session: SignIn) -> Result<V> {
	let tokens = session.tokens().ok_or(REJECT)?;
	Ok(
		json!({"authStrategy":"email","token":tokens.access_token,"refreshToken":tokens.refresh_token,
 "authUserId":session.signed_in().account.uuid(),"scopeNames":[],
 "tokenExpiresAt":(Utc::now()+chrono::Duration::seconds(tokens.expires_in as i64)).to_rfc3339()}),
	)
}
async fn handle(
	State(auth): State<Auth>,
	Path(method): Path<String>,
	mut req: RequestInfo,
	headers: HeaderMap,
	Json(a): Json<V>,
) -> Result<Json<V>> {
	req.transport = Transport::Bearer;
	let result = match method.as_str() {
		"startRegistration" | "startPasswordReset" => {
			let email = text(&a["email"])?;
			auth.send_email_code(email, &req)
				.await
				.map_err(|_| INVALID)?;
			json!(email)
		}
		"verifyRegistrationCode" | "verifyPasswordResetCode" => {
			let field = if method == "verifyRegistrationCode" {
				"accountRequestId"
			} else {
				"passwordResetRequestId"
			};
			let session = auth
				.verify_email_code(text(&a[field])?, text(&a["verificationCode"])?, &req)
				.await
				.map_err(|_| INVALID)?
				.signed_in()
				.ok_or(REJECT)?;
			json!(session.tokens().ok_or(REJECT)?.refresh_token)
		}
		"finishRegistration" | "finishPasswordReset" => {
			let reset = method == "finishPasswordReset";
			let (key, pwd) = if reset {
				("finishPasswordResetToken", "newPassword")
			} else {
				("registrationToken", "password")
			};
			let session = auth
				.refresh(&SessionToken::new(text(&a[key])?), &req)
				.await
				.map_err(|_| REJECT)?;
			let me = session.signed_in();
			auth.set_password(&me, text(&a[pwd])?, &req)
				.await
				.map_err(|_| INVALID)?;
			if reset {
				auth.revoke_others(&me, &req).await.map_err(|_| INTERNAL)?;
				auth.sign_out(&session.token, &req)
					.await
					.map_err(|_| INTERNAL)?;
				V::Null
			} else {
				credentials(session)?
			}
		}
		"login" => credentials(
			auth.sign_in_with_password(text(&a["email"])?, text(&a["password"])?, &req)
				.await
				.map_err(|_| REJECT)?
				.signed_in()
				.ok_or(REJECT)?,
		)?,
		"refreshAccessToken" => credentials(
			auth.refresh(&SessionToken::new(text(&a["refreshToken"])?), &req)
				.await
				.map_err(|_| REJECT)?,
		)?,
		"signOutDevice" => {
			let bearer = headers
				.get("authorization")
				.and_then(|h| h.to_str().ok())
				.and_then(|s| s.strip_prefix("Bearer "))
				.ok_or(REJECT)?;
			auth.sign_out(&SessionToken::new(bearer), &req)
				.await
				.map_err(|_| INTERNAL)?;
			V::Null
		}
		_ => return Err(MISSING),
	};
	Ok(Json(result))
}
