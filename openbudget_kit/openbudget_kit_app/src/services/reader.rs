//! Reading with the model: the reader service, the person's yes to it on
//! this device, and what each of its answers means.
//!
//! Jot reads what it can on the device. What it cannot (a sentence it does
//! not know, a statement PDF, a photo, pasted email text) can go to the
//! reader service, which answers with an [`Intake`]: data, which Jot shows
//! only through its own note shapes. Nothing is sent before the person said
//! yes on this device ([`consented`]).

use std::sync::Arc;

use chrono::NaiveDate;
pub(crate) use openbudget_reader_client::Intake;
pub(crate) use openbudget_reader_client::MediaType;
use openbudget_reader_client::ProblemCode;
use openbudget_reader_client::Progress;
use openbudget_reader_client::ReceiptCodes;
use uuid::Uuid;

use crate::services::session::Session;
use crate::services::session::SessionError;

/// What is sent to be read: words, a file the device cannot hand over, or a
/// kept inbox receipt the reader fetches itself.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Material {
	Text(String),
	File {
		name: String,
		mime: MediaType,
		bytes: Arc<Vec<u8>>,
		receipt_qr_codes: ReceiptCodes,
		/// The back of a letter, read after the front as one document.
		back: Option<Back>,
	},
	/// Only the receipt id and the QR values decoded from its original
	/// capture cross the bridge; the durable scan stays in private storage.
	Receipt {
		receipt_id: Uuid,
		receipt_qr_codes: ReceiptCodes,
	},
}

/// The back of a letter: a second photo read with the front.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Back {
	pub(crate) mime: MediaType,
	pub(crate) bytes: Arc<Vec<u8>>,
}

/// A photo's bytes as a letter's back page: a JPEG or a PNG, by its first
/// bytes, within one file's limit.
pub(crate) fn photo(bytes: Arc<Vec<u8>>) -> Option<Back> {
	if bytes.len() > openbudget_reader_client::MAX_FILE_BYTES {
		return None;
	}
	let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
		MediaType::Png
	} else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
		MediaType::Jpeg
	} else {
		return None;
	};
	Some(Back { mime, bytes })
}

impl Material {
	/// Whether a back page can be added: a photo of one page, without a
	/// back yet and without receipt codes.
	pub(crate) fn takes_back(&self) -> bool {
		matches!(
			self,
			Self::File {
				mime,
				receipt_qr_codes,
				back: None,
				..
			} if mime.is_photo() && receipt_qr_codes.is_empty()
		)
	}

	/// This photo with `back` read after it, when both are photos that fit
	/// the reader's limit together.
	pub(crate) fn with_back(&self, back: Back) -> Option<Self> {
		let Self::File {
			name,
			mime,
			bytes,
			receipt_qr_codes,
			back: None,
		} = self
		else {
			return None;
		};
		if !self.takes_back()
			|| !back.mime.is_photo()
			|| bytes.len() + back.bytes.len() > openbudget_reader_client::MAX_FILE_BYTES
		{
			return None;
		}
		Some(Self::File {
			name: name.clone(),
			mime: *mime,
			bytes: bytes.clone(),
			receipt_qr_codes: receipt_qr_codes.clone(),
			back: Some(back),
		})
	}

	/// Whether this photo carries separately decoded QR values.
	pub(crate) fn has_receipt_codes(&self) -> bool {
		matches!(
			self,
			Self::File {
				receipt_qr_codes,
				..
			}
			| Self::Receipt {
				receipt_qr_codes,
				..
			} if !receipt_qr_codes.is_empty()
		)
	}
}

/// Why a read did not happen or did not finish. Every answer the reader can
/// give maps to exactly one, and each has one honest sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
	/// Reading with the model is not switched on where this app runs.
	NotOn,
	/// The person's plan does not include reading with the model.
	NoPlan,
	/// The person uses their own AI key, which the reader cannot use yet.
	OwnKey,
	/// This month's AI uses are used up.
	UsedUp,
	/// The file or text is larger than the reader takes.
	TooLarge,
	/// Nothing could be read in it.
	CantRead,
	/// The reader is busy, or this person already has a read under way.
	Busy,
	/// The read was forgotten: it expired, or the reader restarted.
	Expired,
	/// The person has to sign in again.
	SignedOut,
	/// Something went wrong on the way.
	Failed,
}

/// The refusal for each code the reader returns. The match has no catch-all,
/// so a new code cannot reach the screen without a sentence.
pub(crate) fn refusal(code: ProblemCode) -> Refusal {
	use ProblemCode::*;
	match code {
		MeteringUnavailable => Refusal::NotOn,
		EntitlementRequired => Refusal::NoPlan,
		ByoRequired => Refusal::OwnKey,
		AllowanceExhausted => Refusal::UsedUp,
		InputTooLarge | TooManyPages => Refusal::TooLarge,
		BlankInput | UnreadableDocument | TypeMismatch | InvalidModelOutput => Refusal::CantRead,
		Busy | MeteringRateLimited => Refusal::Busy,
		JobUnavailable => Refusal::Expired,
		AuthenticationRequired => Refusal::SignedOut,
		BudgetUnavailable
		| InvalidRequest
		| MeteringInvalidRequest
		| MeteringUnauthorized
		| MeteringNotFound
		| MeteringRequestTimeout
		| MeteringRequestTooLarge
		| MeteringUnsupportedMediaType
		| MeteringProtocolError
		| MeteringSettlementUnconfirmed
		| ReservationMissing
		| ReservationExpired
		| ReservationAlreadySettled
		| ReservationAlreadyReleased
		| AttemptConflict
		| MeteringAnomaly
		| ProviderUnavailable
		| TimedOut
		| ServiceUnavailable => Refusal::Failed,
	}
}

/// Where a read stands after one call to the reader.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Step {
	/// Still reading: ask again about this job.
	Reading(Uuid),
	Read(Box<Intake>),
	Refused(Refusal),
}

/// What the reader is told about the budget, beside what it reads.
pub(crate) struct Facts<'a> {
	pub(crate) currency: &'a str,
	pub(crate) today: NaiveDate,
	/// Accounts and categories, by id and name. Ids that are not UUIDs are
	/// left out.
	pub(crate) accounts: Vec<(&'a str, &'a str)>,
	pub(crate) categories: Vec<(&'a str, &'a str)>,
}

/// How long to wait between asking how a read is going.
pub(crate) const POLL_MS: u32 = 2_000;

/// Sends `material` to be read in `entity_id`.
pub(crate) async fn submit(
	session: &Session,
	entity_id: &str,
	material: &Material,
	facts: &Facts<'_>,
) -> Step {
	let Ok(entity) = Uuid::parse_str(entity_id) else {
		return Step::Refused(Refusal::Failed);
	};
	let Some(submission) = submission(material, facts) else {
		return Step::Refused(Refusal::TooLarge);
	};
	let Some(client) = client() else {
		return Step::Refused(Refusal::NotOn);
	};
	let client = Arc::new(client);
	let submission = Arc::new(submission);
	let answer = session
		.request(move |_, token| {
			let client = client.clone();
			let submission = submission.clone();
			async move { signed_in(client.submit(&token, entity, &submission).await) }
		})
		.await;
	match answer {
		Ok(Ok(accepted)) => {
			match (accepted.job_id, accepted.progress) {
				(_, Progress::Complete { result }) => Step::Read(result),
				(_, Progress::Failed { problem }) => Step::Refused(refusal(problem.code)),
				(Some(job), Progress::Preparing | Progress::Reading) => Step::Reading(job),
				(None, _) => Step::Refused(Refusal::Failed),
			}
		}
		Ok(Err(error)) => Step::Refused(failed(error)),
		Err(error) => Step::Refused(session_failed(error)),
	}
}

/// Asks how the read `job` is going.
pub(crate) async fn poll(session: &Session, entity_id: &str, job: Uuid) -> Step {
	let Ok(entity) = Uuid::parse_str(entity_id) else {
		return Step::Refused(Refusal::Failed);
	};
	let Some(client) = client() else {
		return Step::Refused(Refusal::NotOn);
	};
	let client = Arc::new(client);
	let answer = session
		.request(move |_, token| {
			let client = client.clone();
			async move { signed_in(client.poll(&token, entity, job).await) }
		})
		.await;
	match answer {
		Ok(Ok(Progress::Complete { result })) => Step::Read(result),
		Ok(Ok(Progress::Failed { problem })) => Step::Refused(refusal(problem.code)),
		Ok(Ok(Progress::Preparing | Progress::Reading)) => Step::Reading(job),
		Ok(Err(error)) => Step::Refused(failed(error)),
		Err(error) => Step::Refused(session_failed(error)),
	}
}

/// Why a saved view could not be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewProblem {
	/// Not this person's, expired or deleted.
	Missing,
	SignedOut,
	/// This build has no server to draw views, such as a native app.
	NotOn,
	Failed,
}

/// Draws the saved agent view `view` with the person's `inputs`. The answer
/// holds its `title` and a `result` for the view's widget.
pub(crate) async fn render_view(
	session: &Session,
	view: Uuid,
	inputs: serde_json::Value,
) -> Result<serde_json::Value, ViewProblem> {
	let Some(client) = client() else {
		return Err(ViewProblem::NotOn);
	};
	let client = Arc::new(client);
	let inputs = Arc::new(inputs);
	let answer = session
		.request(move |_, token| {
			let client = client.clone();
			let inputs = inputs.clone();
			async move { signed_in(client.render_view(&token, view, &inputs).await) }
		})
		.await;
	match answer {
		Ok(Ok(drawn)) => Ok(drawn),
		Ok(Err(openbudget_reader_client::Error::Rejected { status: 404, .. })) => {
			Err(ViewProblem::Missing)
		}
		Ok(Err(
			openbudget_reader_client::Error::InvalidOrigin
			| openbudget_reader_client::Error::InvalidResponse(404),
		)) => Err(ViewProblem::NotOn),
		Ok(Err(_)) => Err(ViewProblem::Failed),
		Err(SessionError::SignedOut) => Err(ViewProblem::SignedOut),
		Err(_) => Err(ViewProblem::Failed),
	}
}

/// Hands an expired sign-in to the session, which renews it once and asks
/// again, as it does for the budget's own calls.
fn signed_in<T>(
	result: Result<T, openbudget_reader_client::Error>,
) -> Result<Result<T, openbudget_reader_client::Error>, openbudget_serverpod_client::Error> {
	match result {
		Err(openbudget_reader_client::Error::Rejected { status: 401, .. }) => {
			Err(openbudget_serverpod_client::Error::Server {
				status: 401,
				exception: None,
			})
		}
		result => Ok(result),
	}
}

fn failed(error: openbudget_reader_client::Error) -> Refusal {
	use openbudget_reader_client::Error;
	match error {
		Error::Rejected { problem, .. } => refusal(problem.code),
		Error::InputTooLarge => Refusal::TooLarge,
		// An app served without the reader answers its path with a page.
		Error::InvalidOrigin | Error::InvalidResponse(404) => Refusal::NotOn,
		Error::Transport | Error::InvalidResponse(_) => Refusal::Failed,
	}
}

fn session_failed(error: SessionError) -> Refusal {
	match error {
		SessionError::SignedOut => Refusal::SignedOut,
		SessionError::Changed | SessionError::Request(_) => Refusal::Failed,
	}
}

fn submission(
	material: &Material,
	facts: &Facts<'_>,
) -> Option<openbudget_reader_client::Submission> {
	use openbudget_reader_client::Context;
	use openbudget_reader_client::Date;
	use openbudget_reader_client::Destination;
	use openbudget_reader_client::Input;

	let input = match material {
		Material::Text(text) => Input::Text { text: text.clone() },
		Material::File {
			mime,
			bytes,
			back: Some(back),
			..
		} => Input::letter(*mime, bytes, back.mime, &back.bytes).ok()?,
		Material::File {
			mime,
			bytes,
			receipt_qr_codes,
			back: None,
			..
		} => Input::file_with_receipt_codes(*mime, bytes, receipt_qr_codes.clone()).ok()?,
		Material::Receipt {
			receipt_id,
			receipt_qr_codes,
		} => Input::receipt(*receipt_id, receipt_qr_codes.clone()).ok()?,
	};
	let destinations = |names: &[(&str, &str)]| {
		names
			.iter()
			.filter_map(|(id, name)| {
				Some(Destination {
					id: Uuid::parse_str(id).ok()?,
					name: (*name).to_owned(),
				})
			})
			.collect()
	};
	Some(openbudget_reader_client::Submission {
		input,
		context: Context {
			currency: serde_json::from_value(serde_json::Value::from(facts.currency)).ok()?,
			locale: "en-GB".into(),
			today: Date::new(facts.today)?,
			accounts: destinations(&facts.accounts),
			categories: destinations(&facts.categories),
		},
	})
}

#[cfg(test)]
thread_local! {
	/// The reader the tests stand up, in place of the app's own origin.
	pub(crate) static TEST_ORIGIN: std::cell::RefCell<Option<String>> =
		const { std::cell::RefCell::new(None) };
	/// The person's yes, as this device would remember it.
	pub(crate) static TEST_CONSENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The reader's origin: the web app's own, or the one a native build was
/// given in `OPENBUDGET_KIT_URL`. Without one, reading is not switched on.
fn origin() -> Option<String> {
	#[cfg(test)]
	return TEST_ORIGIN.with(|origin| origin.borrow().clone());
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	return web_sys::window()
		.and_then(|window| window.location().origin().ok())
		.map(|origin| format!("{origin}/"));
	#[cfg(all(not(test), not(all(target_arch = "wasm32", feature = "web"))))]
	return option_env!("OPENBUDGET_KIT_URL")
		.map(str::trim)
		.filter(|url| !url.is_empty())
		.map(|url| format!("{}/", url.trim_end_matches('/')));
}

/// Only a typed view on the configured reader origin can leave the app.
/// The browser signs in separately. Never forward the render request's token.
#[cfg(any(
	test,
	all(target_arch = "wasm32", feature = "native", not(feature = "web"))
))]
pub(crate) fn saved_view_url(view: Uuid) -> Option<String> {
	use leptoskit_router::Routable;

	let origin = origin()?;
	openbudget_reader_client::Client::new(&origin).ok()?;
	let path = crate::routes::Route::SavedView(crate::routes::SavedView {
		view_id: view.to_string(),
	})
	.href();
	Some(format!("{}{}", origin.trim_end_matches('/'), path.as_str()))
}

fn client() -> Option<openbudget_reader_client::Client> {
	let origin = origin()?;
	#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
	return openbudget_reader_client::Client::new_guest(&origin).ok();
	#[cfg(not(all(target_arch = "wasm32", feature = "native", not(feature = "web"))))]
	return openbudget_reader_client::Client::new(&origin).ok();
}

/// Waits `milliseconds` before the next question to the reader.
pub(crate) async fn wait(milliseconds: u32) {
	#[cfg(test)]
	{
		let _ = milliseconds;
		tokio::task::yield_now().await;
	}
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	{
		let Some(window) = web_sys::window() else {
			return;
		};
		let promise = js_sys::Promise::new(&mut |resolve, _| {
			let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
				&resolve,
				milliseconds as i32,
			);
		});
		let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
	}
	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		feature = "native",
		not(feature = "web")
	))]
	{
		let _ =
			leptoskit_bridge::guest::sleep(std::time::Duration::from_millis(milliseconds.into()))
				.await;
	}
	#[cfg(all(not(test), not(target_arch = "wasm32")))]
	{
		let _ = milliseconds;
		tokio::task::yield_now().await;
	}
}

/// The key the person's yes is kept under on this device.
#[cfg(any(
	all(target_arch = "wasm32", feature = "web"),
	all(target_arch = "wasm32", feature = "native")
))]
const CONSENT_KEY: &str = "openbudget.ai-reading";

/// Whether the person said yes to reading with the model on this device.
pub(crate) async fn consented() -> bool {
	#[cfg(test)]
	return TEST_CONSENT.with(std::cell::Cell::get);
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	return web_storage("getItem")
		.and_then(|(storage, get)| get.call1(&storage, &CONSENT_KEY.into()).ok())
		.and_then(|value| value.as_string())
		.is_some_and(|value| value == "yes");
	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		feature = "native",
		not(feature = "web")
	))]
	{
		use leptoskit_plugin_store::guest::Store;
		let Ok(store) = Store::new() else {
			return false;
		};
		if store.load().await.is_err() {
			return false;
		}
		return matches!(
			store.get(CONSENT_KEY).await,
			Ok(Some(serde_json::Value::Bool(true)))
		);
	}
	#[cfg(all(not(test), not(target_arch = "wasm32")))]
	false
}

/// Remembers the person's yes on this device. Where nothing can be kept,
/// they are asked again next time.
pub(crate) async fn remember_consent() {
	#[cfg(test)]
	TEST_CONSENT.with(|consent| consent.set(true));
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	if let Some((storage, set)) = web_storage("setItem") {
		let _ = set.call2(&storage, &CONSENT_KEY.into(), &"yes".into());
	}
	#[cfg(all(
		not(test),
		target_arch = "wasm32",
		feature = "native",
		not(feature = "web")
	))]
	{
		use leptoskit_plugin_store::Change;
		use leptoskit_plugin_store::Save;
		use leptoskit_plugin_store::guest::Store;
		if let Ok(store) = Store::new() {
			let _ = store
				.apply(
					&[Change::Set(
						CONSENT_KEY.into(),
						serde_json::Value::Bool(true),
					)],
					Save::Commit,
				)
				.await;
		}
	}
}

/// The browser's local storage and one of its methods. Storage can be
/// missing or refused (a private window), and then nothing is kept.
#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
fn web_storage(method: &str) -> Option<(wasm_bindgen::JsValue, js_sys::Function)> {
	use wasm_bindgen::JsCast;

	let storage = js_sys::Reflect::get(&js_sys::global(), &"localStorage".into())
		.ok()
		.filter(|storage| storage.is_object())?;
	let method = js_sys::Reflect::get(&storage, &method.into())
		.ok()?
		.dyn_into::<js_sys::Function>()
		.ok()?;
	Some((storage, method))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_code_the_reader_returns_has_a_refusal() {
		use ProblemCode::*;
		for (code, expected) in [
			(MeteringUnavailable, Refusal::NotOn),
			(EntitlementRequired, Refusal::NoPlan),
			(ByoRequired, Refusal::OwnKey),
			(AllowanceExhausted, Refusal::UsedUp),
			(InputTooLarge, Refusal::TooLarge),
			(TooManyPages, Refusal::TooLarge),
			(BlankInput, Refusal::CantRead),
			(UnreadableDocument, Refusal::CantRead),
			(TypeMismatch, Refusal::CantRead),
			(InvalidModelOutput, Refusal::CantRead),
			(Busy, Refusal::Busy),
			(MeteringRateLimited, Refusal::Busy),
			(JobUnavailable, Refusal::Expired),
			(AuthenticationRequired, Refusal::SignedOut),
			(ProviderUnavailable, Refusal::Failed),
			(TimedOut, Refusal::Failed),
			(ServiceUnavailable, Refusal::Failed),
			(MeteringSettlementUnconfirmed, Refusal::Failed),
		] {
			assert_eq!(refusal(code), expected, "{code:?}");
		}
	}

	#[test]
	fn a_kept_receipt_is_a_reference_and_keeps_its_qr_codes() {
		let facts = Facts {
			currency: "GBP",
			today: NaiveDate::from_ymd_opt(2026, 12, 3).unwrap(),
			accounts: Vec::new(),
			categories: Vec::new(),
		};
		let id = Uuid::from_u128(0x42);
		let codes = ReceiptCodes::new(vec!["Receipt £23.80".into()]).unwrap();
		let material = Material::Receipt {
			receipt_id: id,
			receipt_qr_codes: codes.clone(),
		};
		assert!(material.has_receipt_codes());
		let submission = submission(&material, &facts).unwrap();
		assert_eq!(
			serde_json::to_value(&submission.input).unwrap(),
			serde_json::json!({"type": "receipt", "receipt_id": id, "receipt_qr_codes": codes})
		);
	}

	#[test]
	fn a_file_too_large_for_the_reader_is_refused_before_it_is_sent() {
		let facts = Facts {
			currency: "GBP",
			today: NaiveDate::from_ymd_opt(2026, 12, 3).unwrap(),
			accounts: vec![("not-a-uuid", "Everyday")],
			categories: Vec::new(),
		};
		let large = Material::File {
			name: "Statement.pdf".into(),
			mime: MediaType::Pdf,
			bytes: Arc::new(vec![0; openbudget_reader_client::MAX_FILE_BYTES + 1]),
			receipt_qr_codes: ReceiptCodes::default(),
			back: None,
		};
		assert!(submission(&large, &facts).is_none());
		let text = submission(&Material::Text("lunch with Sam".into()), &facts).unwrap();
		// Ids the reader could not check are left out rather than sent.
		assert!(text.context.accounts.is_empty());
	}

	#[test]
	fn a_letter_photo_takes_one_back_page_and_sends_both() {
		let facts = Facts {
			currency: "GBP",
			today: NaiveDate::from_ymd_opt(2026, 12, 6).unwrap(),
			accounts: Vec::new(),
			categories: Vec::new(),
		};
		let front = Material::File {
			name: "Letter.jpg".into(),
			mime: MediaType::Jpeg,
			bytes: Arc::new(vec![0xff, 0xd8, 0xff, 1]),
			receipt_qr_codes: ReceiptCodes::default(),
			back: None,
		};
		assert!(front.takes_back());
		let back = photo(Arc::new(b"\x89PNG\r\n\x1a\n".to_vec())).unwrap();
		assert_eq!(back.mime, MediaType::Png);
		assert!(photo(Arc::new(b"%PDF-".to_vec())).is_none());
		let letter = front.with_back(back.clone()).unwrap();
		assert!(!letter.takes_back());
		assert!(letter.with_back(back.clone()).is_none());
		let wire = serde_json::to_value(&submission(&letter, &facts).unwrap().input).unwrap();
		assert_eq!(wire["mime"], "image/jpeg");
		assert_eq!(wire["back"]["mime"], "image/png");

		// A PDF, or a photo whose codes were read as a receipt, takes no back.
		let pdf = Material::File {
			name: "Letter.pdf".into(),
			mime: MediaType::Pdf,
			bytes: Arc::new(b"%PDF-".to_vec()),
			receipt_qr_codes: ReceiptCodes::default(),
			back: None,
		};
		assert!(!pdf.takes_back());
		assert!(pdf.with_back(back.clone()).is_none());
		let receipt = Material::File {
			name: "Receipt.jpg".into(),
			mime: MediaType::Jpeg,
			bytes: Arc::new(vec![0xff, 0xd8, 0xff]),
			receipt_qr_codes: ReceiptCodes::new(vec!["Receipt".into()]).unwrap(),
			back: None,
		};
		assert!(receipt.with_back(back).is_none());

		// Together the pages stay within one file's limit.
		let half = Arc::new(vec![0; openbudget_reader_client::MAX_FILE_BYTES / 2 + 1]);
		let big = Material::File {
			name: "Letter.jpg".into(),
			mime: MediaType::Jpeg,
			bytes: half.clone(),
			receipt_qr_codes: ReceiptCodes::default(),
			back: None,
		};
		assert!(big.with_back(Back { mime: MediaType::Jpeg, bytes: half }).is_none());
	}
}
