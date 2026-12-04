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
pub(crate) use openbudget_reader_client::AudioType;
pub(crate) use openbudget_reader_client::Intake;
pub(crate) use openbudget_reader_client::MediaType;
use openbudget_reader_client::ProblemCode;
use openbudget_reader_client::Progress;
use uuid::Uuid;

use crate::services::session::Session;
use crate::services::session::SessionError;

/// What is sent to be read: words, or a file.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Material {
	Text(String),
	File {
		name: String,
		mime: MediaType,
		bytes: Arc<Vec<u8>>,
	},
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
		MeteringUnavailable | SpeechUnavailable => Refusal::NotOn,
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

/// Writes down a spoken note recorded as `kind` in `entity_id`: the words
/// the provider heard, as it wrote them.
pub(crate) async fn transcribe(
	session: &Session,
	entity_id: &str,
	kind: AudioType,
	audio: Vec<u8>,
) -> Result<String, Refusal> {
	#[cfg(test)]
	if let Some(answer) = TEST_TRANSCRIPTS.with(|answers| answers.borrow_mut().pop_front()) {
		return answer;
	}
	let Ok(entity) = Uuid::parse_str(entity_id) else {
		return Err(Refusal::Failed);
	};
	if audio.len() > openbudget_reader_client::MAX_AUDIO_BYTES {
		return Err(Refusal::TooLarge);
	}
	let Some(client) = client() else {
		return Err(Refusal::NotOn);
	};
	let client = Arc::new(client);
	let audio = Arc::new(audio);
	let answer = session
		.request(move |_, token| {
			let client = client.clone();
			let audio = audio.clone();
			async move {
				signed_in(
					client
						.transcribe(&token, entity, kind, audio.as_ref().clone())
						.await,
				)
			}
		})
		.await;
	match answer {
		Ok(Ok(transcript)) => Ok(transcript.text),
		Ok(Err(error)) => Err(failed(error)),
		Err(error) => Err(session_failed(error)),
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
		Material::File { mime, bytes, .. } => Input::file(*mime, bytes).ok()?,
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
	/// The person's yes to sending recordings, as this device would
	/// remember it.
	pub(crate) static TEST_SPEECH_CONSENT: std::cell::Cell<bool> =
		const { std::cell::Cell::new(false) };
	/// What the next spoken notes are written down as, in place of the
	/// reader, while any are left.
	pub(crate) static TEST_TRANSCRIPTS: std::cell::RefCell<
		std::collections::VecDeque<Result<String, Refusal>>,
	> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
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

/// What the person said yes to on this device. Each has its own key, so a
/// yes to reading is not a yes to sending recordings.
#[derive(Clone, Copy)]
pub(crate) enum Consent {
	/// Sending words and files to be read by the model.
	Reading,
	/// Sending recordings of spoken notes to be written down.
	Speech,
}

impl Consent {
	/// The key the person's yes is kept under on this device.
	#[cfg_attr(
		not(any(
			all(target_arch = "wasm32", feature = "web"),
			all(target_arch = "wasm32", feature = "native")
		)),
		allow(dead_code, reason = "only devices that keep things use it")
	)]
	fn key(self) -> &'static str {
		match self {
			Self::Reading => "openbudget.ai-reading",
			Self::Speech => "openbudget.ai-speech",
		}
	}

	#[cfg(test)]
	fn cell(self) -> &'static std::thread::LocalKey<std::cell::Cell<bool>> {
		match self {
			Self::Reading => &TEST_CONSENT,
			Self::Speech => &TEST_SPEECH_CONSENT,
		}
	}
}

/// Whether the person said yes to reading with the model on this device.
pub(crate) async fn consented() -> bool {
	agreed(Consent::Reading).await
}

/// Remembers the person's yes to reading on this device.
pub(crate) async fn remember_consent() {
	agree(Consent::Reading).await;
}

/// Whether the person said yes to `consent` on this device.
pub(crate) async fn agreed(consent: Consent) -> bool {
	#[cfg(test)]
	return consent.cell().with(std::cell::Cell::get);
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	return web_storage("getItem")
		.and_then(|(storage, get)| get.call1(&storage, &consent.key().into()).ok())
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
			store.get(consent.key()).await,
			Ok(Some(serde_json::Value::Bool(true)))
		);
	}
	#[cfg(all(not(test), not(target_arch = "wasm32")))]
	{
		let _ = consent;
		false
	}
}

/// Remembers the person's yes to `consent` on this device. Where nothing
/// can be kept, they are asked again next time.
pub(crate) async fn agree(consent: Consent) {
	#[cfg(test)]
	consent.cell().with(|cell| cell.set(true));
	#[cfg(all(not(test), not(target_arch = "wasm32")))]
	let _ = consent;
	#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
	if let Some((storage, set)) = web_storage("setItem") {
		let _ = set.call2(&storage, &consent.key().into(), &"yes".into());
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
						consent.key().into(),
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
			(SpeechUnavailable, Refusal::NotOn),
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
		};
		assert!(submission(&large, &facts).is_none());
		let text = submission(&Material::Text("lunch with Sam".into()), &facts).unwrap();
		// Ids the reader could not check are left out rather than sent.
		assert!(text.context.accounts.is_empty());
	}
}
