//! Writing spoken notes down. The app records a note and sends the audio;
//! this route checks the budget like the reader does, holds the allowance,
//! asks the transcription provider for the words, charges the seconds it
//! heard, and answers with the text. The text then goes through the app's
//! own sentence reader, so nothing here changes money.

use std::time::Duration;

use async_trait::async_trait;
use axum::Json;
use axum::body::Body;
use axum::body::Bytes;
use axum::body::to_bytes;
use axum::extract::Path;
use axum::extract::Request;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::header::CONTENT_TYPE;
use openbudget_reader_types::AudioType;
use openbudget_reader_types::MAX_AUDIO_BYTES;
use openbudget_reader_types::ProblemCode;
use openbudget_reader_types::ProblemCode::*;
use openbudget_reader_types::Transcript;
use reqwest::multipart::Form;
use reqwest::multipart::Part;
use serde::Deserialize;
use tokio::time::Instant;
use tokio::time::timeout;
use tokio::time::timeout_at;

use super::ApiError;
use super::BODY_TIMEOUT;
use super::Reader;
use super::before;
use super::caller;
use super::meter::MAX_REPORTED_SPEECH_SECONDS;
use super::meter::Purpose;
use super::meter::Settlement;
use super::peer;
use super::provider::CallFailure;
use super::read_body;

pub(super) const TRANSCRIPTIONS_PATH: &str = "/api/reader/v1/budgets/{entity}/transcriptions";
pub(super) const OPENAI_KEY: &str = "openaiApiKey";
const OPENAI_ENDPOINT: &str = "https://api.openai.com/v1/audio/transcriptions";
/// OpenAI's recommended model for recorded speech, billed by the minute.
const OPENAI_MODEL: &str = "gpt-transcribe";
/// A minute of audio is written down in a few seconds.
pub(super) const TRANSCRIPTION_TIMEOUT: Duration = Duration::from_secs(60);
const SPEECH_DEADLINE: Duration = Duration::from_secs(75);
const MAX_TRANSCRIPT_REPLY_BYTES: usize = 64 * 1024;
/// Shorter than any recording of a word.
const MIN_AUDIO_BYTES: usize = 256;

/// One spoken note as the app recorded it.
pub(super) struct Recording {
	pub(super) kind: AudioType,
	pub(super) audio: Bytes,
}

/// What the provider heard, and for how long it listened.
#[derive(Debug)]
pub(super) struct Heard {
	pub(super) text: String,
	pub(super) seconds: u32,
}

#[async_trait]
pub(super) trait Transcriber: Send + Sync {
	async fn transcribe(&self, recording: Recording) -> Result<Heard, CallFailure>;
}

pub(super) struct OpenAi {
	http: reqwest::Client,
	key: String,
	endpoint: String,
}

impl OpenAi {
	pub(super) fn new(http: reqwest::Client, key: String) -> Self {
		Self {
			http,
			key,
			endpoint: OPENAI_ENDPOINT.into(),
		}
	}
}

#[cfg(test)]
impl OpenAi {
	pub(super) fn at_stub(mut self, endpoint: String) -> Self {
		self.endpoint = endpoint;
		self
	}
}

#[async_trait]
impl Transcriber for OpenAi {
	async fn transcribe(&self, recording: Recording) -> Result<Heard, CallFailure> {
		let file = Part::stream(recording.audio)
			.file_name(format!("note.{}", recording.kind.extension()))
			.mime_str(recording.kind.mime())
			.map_err(|_| ServiceUnavailable)?;
		let form = Form::new()
			.text("model", OPENAI_MODEL)
			.text("response_format", "json")
			.part("file", file);
		let response = self
			.http
			.post(&self.endpoint)
			.bearer_auth(&self.key)
			.multipart(form)
			.send()
			.await
			.map_err(|error| {
				let code = if error.is_timeout() {
					TimedOut
				} else {
					ProviderUnavailable
				};
				if error.is_connect() {
					code.into()
				} else {
					CallFailure {
						code,
						settlement: Settlement::UnreportedUsage,
					}
				}
			})?;
		let status = response.status();
		if !status.is_success() {
			// A refused recording (too short, or not audio) is not billed.
			return Err(if status == reqwest::StatusCode::BAD_REQUEST {
				UnreadableDocument
			} else {
				ProviderUnavailable
			}
			.into());
		}
		let body = read_body(response, MAX_TRANSCRIPT_REPLY_BYTES)
			.await
			.ok_or_else(CallFailure::unreported)?;
		decode_transcript(&body)
	}
}

/// Reads the provider's answer. Usage arrives as the seconds of audio it
/// heard; an answer without it cannot be charged, so it is an anomaly.
pub(super) fn decode_transcript(body: &[u8]) -> Result<Heard, CallFailure> {
	#[derive(Deserialize)]
	struct Reply {
		text: String,
		usage: Option<Usage>,
	}

	#[derive(Deserialize)]
	#[serde(tag = "type", rename_all = "snake_case")]
	enum Usage {
		Duration {
			seconds: f64,
		},
		#[serde(other)]
		Other,
	}

	let reply: Reply = serde_json::from_slice(body).map_err(|_| CallFailure::unreported())?;
	let seconds = match reply.usage {
		Some(Usage::Duration { seconds })
			if seconds.is_finite()
				&& (0.0..=f64::from(MAX_REPORTED_SPEECH_SECONDS)).contains(&seconds) =>
		{
			// Whole seconds, rounded up, so a short note is never free.
			(seconds.ceil() as u32).max(1)
		}
		_ => return Err(CallFailure::unreported()),
	};
	Ok(Heard {
		text: reply.text,
		seconds,
	})
}

pub(super) async fn transcribe(
	State(reader): State<Reader>,
	Path(entity): Path<String>,
	request: Request,
) -> Result<Json<Transcript>, ApiError> {
	let service = &reader.0;
	let (token, entity) = caller(request.headers(), &entity)?;
	let _peer_slot = service.speech.peer(peer(&request)?.ip())?;
	let budget = service.auth.check(token, entity).await?;
	let _owner_slot = service.speech.owner(budget.owner_id)?;
	let kind = audio_type(request.headers())?;
	let transcriber = service.transcriber.clone().ok_or(SpeechUnavailable)?;
	let audio = read_audio(request.into_body()).await?;
	if !kind.matches(&audio) {
		return Err(TypeMismatch.into());
	}
	if audio.len() < MIN_AUDIO_BYTES {
		return Err(BlankInput.into());
	}

	let deadline = Instant::now() + SPEECH_DEADLINE;
	let _slot = before(deadline, async {
		service
			.inference
			.acquire()
			.await
			.map_err(|_| ServiceUnavailable)
	})
	.await?;
	let reservation = service
		.reserve(budget.owner_id, Purpose::Speech, deadline)
		.await?;
	if reservation.expired() {
		service
			.finish_attempt(reservation.attempt, Settlement::Released)
			.await?;
		return Err(ReservationExpired.into());
	}
	let heard = timeout_at(
		deadline.min(Instant::now() + TRANSCRIPTION_TIMEOUT),
		transcriber.transcribe(Recording { kind, audio }),
	)
	.await
	.unwrap_or_else(|_| Err(CallFailure::unreported()));
	let settlement = match &heard {
		Ok(heard) => {
			Settlement::Heard {
				seconds: heard.seconds,
			}
		}
		Err(failure) => failure.settlement,
	};
	service
		.finish_attempt(reservation.attempt, settlement)
		.await?;
	if matches!(settlement, Settlement::UnreportedUsage) {
		return Err(MeteringAnomaly.into());
	}
	let text = heard.map_err(|failure| failure.code)?.text;
	let text = text.trim();
	if text.is_empty() {
		return Err(BlankInput.into());
	}
	Ok(Json(Transcript { text: text.into() }))
}

fn audio_type(headers: &HeaderMap) -> Result<AudioType, ProblemCode> {
	let mut values = headers.get_all(CONTENT_TYPE).iter();
	let kind = values
		.next()
		.and_then(|value| value.to_str().ok())
		.and_then(AudioType::from_mime);
	match kind {
		Some(kind) if values.next().is_none() => Ok(kind),
		_ => Err(InvalidRequest),
	}
}

async fn read_audio(body: Body) -> Result<Bytes, ProblemCode> {
	timeout(BODY_TIMEOUT, to_bytes(body, MAX_AUDIO_BYTES))
		.await
		.map_err(|_| TimedOut)?
		.map_err(|error| {
			if std::error::Error::source(&error)
				.is_some_and(|error| error.is::<http_body_util::LengthLimitError>())
			{
				InputTooLarge
			} else {
				InvalidRequest
			}
		})
}

/// The optional transcription key. Without one, speaking is not switched on
/// and the route answers that the provider is unavailable.
pub(super) fn openai_key() -> Result<Option<String>, super::StartupError> {
	match std::env::var(OPENAI_KEY) {
		Ok(key) => {
			let key = key.trim();
			if key.is_empty() {
				return Ok(None);
			}
			if !key.bytes().all(|byte| byte.is_ascii_graphic()) {
				return Err(super::StartupError::InvalidConfiguration(OPENAI_KEY));
			}
			Ok(Some(key.to_owned()))
		}
		Err(std::env::VarError::NotPresent) => Ok(None),
		Err(_) => Err(super::StartupError::InvalidConfiguration(OPENAI_KEY)),
	}
}
