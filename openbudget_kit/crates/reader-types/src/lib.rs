//! The shared reader wire contract. This crate has no HTTP transport.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
pub use openbudget_intake::CurrencyCode;
pub use openbudget_intake::Date;
pub use openbudget_intake::Intake;
use serde::Deserialize;
use serde::Serialize;
use uuid::Uuid;

/// Maximum decoded file size.
pub const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
/// Maximum request body, including base64 overhead and context.
pub const MAX_REQUEST_BYTES: usize = MAX_FILE_BYTES.div_ceil(3) * 4 + 64 * 1024;
/// Maximum reader response body.
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

/// Largest recording of a spoken note. The app records at 32 kbit/s, so a
/// minute is about 240 KB; the rest is room for a browser that records
/// at a higher rate.
pub const MAX_AUDIO_BYTES: usize = 1024 * 1024;
/// The longest the app records one spoken note for.
pub const MAX_AUDIO_SECONDS: u32 = 60;

/// How a spoken note was recorded: what browsers' `MediaRecorder` makes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioType {
	/// Chrome, Edge and Firefox.
	Webm,
	/// Firefox, on request.
	Ogg,
	/// Safari.
	Mp4,
}

impl AudioType {
	pub const ALL: [Self; 3] = [Self::Webm, Self::Mp4, Self::Ogg];

	/// The media type sent as `content-type`.
	pub fn mime(self) -> &'static str {
		match self {
			Self::Webm => "audio/webm",
			Self::Ogg => "audio/ogg",
			Self::Mp4 => "audio/mp4",
		}
	}

	/// The extension the transcription provider reads the format from.
	pub fn extension(self) -> &'static str {
		match self {
			Self::Webm => "webm",
			Self::Ogg => "ogg",
			Self::Mp4 => "mp4",
		}
	}

	/// The type of a `content-type` value, ignoring its parameters, such as
	/// `audio/webm;codecs=opus`.
	pub fn from_mime(value: &str) -> Option<Self> {
		let mime = value.split(';').next()?.trim();
		Self::ALL
			.into_iter()
			.find(|kind| kind.mime().eq_ignore_ascii_case(mime))
	}

	/// Whether `bytes` start the way this format starts.
	pub fn matches(self, bytes: &[u8]) -> bool {
		match self {
			Self::Webm => bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]),
			Self::Ogg => bytes.starts_with(b"OggS"),
			Self::Mp4 => bytes.get(4..8) == Some(b"ftyp"),
		}
	}
}

/// What was heard in a spoken note, written as the provider wrote it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Transcript {
	pub text: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
	pub input: Input,
	pub context: Context,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Input {
	Text { text: String },
	File { mime: MediaType, data: String },
}

impl Input {
	/// Encode one source file without including its filename or local path.
	pub fn file(mime: MediaType, bytes: &[u8]) -> Result<Self, ProblemCode> {
		if bytes.len() > MAX_FILE_BYTES {
			return Err(ProblemCode::InputTooLarge);
		}
		Ok(Self::File {
			mime,
			data: STANDARD.encode(bytes),
		})
	}
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum MediaType {
	#[serde(rename = "text/plain")]
	Text,
	#[serde(rename = "application/pdf")]
	Pdf,
	#[serde(rename = "image/png")]
	Png,
	#[serde(rename = "image/jpeg")]
	Jpeg,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
	pub currency: CurrencyCode,
	pub locale: String,
	pub today: Date,
	#[serde(default)]
	pub accounts: Vec<Destination>,
	#[serde(default)]
	pub categories: Vec<Destination>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Destination {
	pub id: Uuid,
	pub name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Accepted {
	/// Present only when there is a job to poll.
	pub job_id: Option<Uuid>,
	pub expires_in_seconds: u64,
	pub progress: Progress,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Progress {
	Preparing,
	Reading,
	Complete { result: Box<Intake> },
	Failed { problem: Problem },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
	pub code: ProblemCode,
	pub message: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemCode {
	AuthenticationRequired,
	BudgetUnavailable,
	JobUnavailable,
	InvalidRequest,
	TypeMismatch,
	InputTooLarge,
	TooManyPages,
	BlankInput,
	UnreadableDocument,
	Busy,
	AllowanceExhausted,
	MeteringUnavailable,
	MeteringInvalidRequest,
	MeteringUnauthorized,
	MeteringNotFound,
	MeteringRequestTimeout,
	MeteringRequestTooLarge,
	MeteringUnsupportedMediaType,
	MeteringRateLimited,
	MeteringProtocolError,
	MeteringSettlementUnconfirmed,
	EntitlementRequired,
	ByoRequired,
	ReservationMissing,
	ReservationExpired,
	ReservationAlreadySettled,
	ReservationAlreadyReleased,
	AttemptConflict,
	MeteringAnomaly,
	ProviderUnavailable,
	/// Writing spoken notes down is not switched on for this server.
	SpeechUnavailable,
	InvalidModelOutput,
	TimedOut,
	ServiceUnavailable,
}

#[cfg(test)]
mod tests {
	use super::AudioType;

	#[test]
	fn a_recording_is_known_by_its_type_and_its_first_bytes() {
		assert_eq!(
			AudioType::from_mime("audio/webm;codecs=opus"),
			Some(AudioType::Webm)
		);
		assert_eq!(AudioType::from_mime(" Audio/MP4 "), Some(AudioType::Mp4));
		assert_eq!(AudioType::from_mime("audio/wav"), None);
		assert!(AudioType::Webm.matches(&[0x1a, 0x45, 0xdf, 0xa3, 0x9f]));
		assert!(AudioType::Ogg.matches(b"OggS\0\x02"));
		assert!(AudioType::Mp4.matches(b"\0\0\0\x1cftypM4A "));
		assert!(!AudioType::Mp4.matches(b"ftyp"));
		assert!(!AudioType::Webm.matches(b"OggS"));
	}
}
