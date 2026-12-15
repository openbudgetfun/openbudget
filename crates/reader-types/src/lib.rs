//! The shared reader wire contract. This crate has no HTTP transport.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
pub use openbudget_intake::CurrencyCode;
pub use openbudget_intake::Date;
pub use openbudget_intake::Intake;
use serde::Deserialize;
use serde::Serialize;
#[cfg(any(test, feature = "server"))]
use serde::de;
use uuid::Uuid;

/// Maximum decoded file size.
pub const MAX_FILE_BYTES: usize = 12 * 1024 * 1024;
/// Maximum reader response body.
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
/// Maximum number of distinct QR codes in one captured receipt.
pub const MAX_RECEIPT_CODES: usize = 4;
/// Maximum UTF-8 byte length of each receipt QR code.
pub const MAX_RECEIPT_CODE_BYTES: usize = 2048;
/// Maximum request body, including base64, context and JSON-escaped QR codes.
pub const MAX_REQUEST_BYTES: usize =
	MAX_FILE_BYTES.div_ceil(3) * 4 + 64 * 1024 + MAX_RECEIPT_CODES * MAX_RECEIPT_CODE_BYTES * 6;

/// Exact UTF-8 values decoded from a single receipt photo.
#[derive(Clone, Default, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ReceiptCodes(Vec<String>);

impl ReceiptCodes {
	/// Validates the count, byte lengths and uniqueness of the decoded values.
	pub fn new(codes: Vec<String>) -> Result<Self, &'static str> {
		if codes.len() > MAX_RECEIPT_CODES {
			return Err("too many receipt QR codes");
		}

		for (index, code) in codes.iter().enumerate() {
			if !(1..=MAX_RECEIPT_CODE_BYTES).contains(&code.len()) {
				return Err("invalid receipt QR code length");
			}
			if codes[..index].contains(code) {
				return Err("duplicate receipt QR code");
			}
		}

		Ok(Self(codes))
	}

	/// Whether the photo arrived without decoded codes.
	pub fn is_empty(&self) -> bool {
		self.0.is_empty()
	}
}

impl fmt::Debug for ReceiptCodes {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter
			.debug_tuple("ReceiptCodes")
			.field(&self.0.len())
			.finish()
	}
}

#[cfg(any(test, feature = "server"))]
impl<'de> Deserialize<'de> for ReceiptCodes {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		struct Codes;

		impl<'de> de::Visitor<'de> for Codes {
			type Value = ReceiptCodes;

			fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
				formatter.write_str("an array of up to four distinct receipt QR codes")
			}

			fn visit_seq<A: de::SeqAccess<'de>>(
				self,
				mut items: A,
			) -> Result<Self::Value, A::Error> {
				let mut codes = Vec::new();

				while codes.len() < MAX_RECEIPT_CODES {
					let Some(code) = items.next_element()? else {
						return ReceiptCodes::new(codes).map_err(de::Error::custom);
					};
					codes.push(code);
				}

				if items.next_element::<de::IgnoredAny>()?.is_some() {
					return Err(de::Error::custom("too many receipt QR codes"));
				}

				ReceiptCodes::new(codes).map_err(de::Error::custom)
			}
		}

		deserializer.deserialize_seq(Codes)
	}
}

#[derive(Serialize)]
#[cfg_attr(any(test, feature = "server"), derive(Deserialize))]
#[cfg_attr(any(test, feature = "server"), serde(deny_unknown_fields))]
pub struct Submission {
	pub input: Input,
	pub context: Context,
}

#[derive(Serialize)]
#[cfg_attr(any(test, feature = "server"), derive(Deserialize))]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(any(test, feature = "server"), serde(deny_unknown_fields))]
pub enum Input {
	Text {
		text: String,
	},
	File {
		mime: MediaType,
		data: String,
		#[serde(skip_serializing_if = "ReceiptCodes::is_empty")]
		#[cfg_attr(any(test, feature = "server"), serde(default))]
		receipt_qr_codes: ReceiptCodes,
		/// The back of a photographed letter, read with the front as one
		/// document. Both pages are photos, and together they fit
		/// [`MAX_FILE_BYTES`].
		#[serde(skip_serializing_if = "Option::is_none")]
		#[cfg_attr(any(test, feature = "server"), serde(default))]
		back: Option<Page>,
	},
	/// A receipt already kept in the budget's private inbox. The reader
	/// fetches the scan itself; no receipt bytes cross the device bridge.
	Receipt {
		receipt_id: Uuid,
		#[serde(skip_serializing_if = "ReceiptCodes::is_empty")]
		#[cfg_attr(any(test, feature = "server"), serde(default))]
		receipt_qr_codes: ReceiptCodes,
	},
}

/// One more photographed page of the same document.
#[derive(Clone, Serialize)]
#[cfg_attr(any(test, feature = "server"), derive(Deserialize))]
#[cfg_attr(any(test, feature = "server"), serde(deny_unknown_fields))]
pub struct Page {
	pub mime: MediaType,
	pub data: String,
}

impl Input {
	/// Encode the front and back photos of one letter. Both are PNG or
	/// JPEG, and together they fit [`MAX_FILE_BYTES`].
	pub fn letter(
		front_mime: MediaType,
		front: &[u8],
		back_mime: MediaType,
		back: &[u8],
	) -> Result<Self, ProblemCode> {
		if !front_mime.is_photo() || !back_mime.is_photo() {
			return Err(ProblemCode::TypeMismatch);
		}
		if front.len() + back.len() > MAX_FILE_BYTES {
			return Err(ProblemCode::InputTooLarge);
		}
		Ok(Self::File {
			mime: front_mime,
			data: STANDARD.encode(front),
			receipt_qr_codes: ReceiptCodes::default(),
			back: Some(Page {
				mime: back_mime,
				data: STANDARD.encode(back),
			}),
		})
	}

	/// Encode one source file without including its filename or local path.
	pub fn file(mime: MediaType, bytes: &[u8]) -> Result<Self, ProblemCode> {
		Self::file_with_receipt_codes(mime, bytes, ReceiptCodes::default())
	}

	/// Encode a source file and the QR values decoded from that JPEG capture.
	pub fn file_with_receipt_codes(
		mime: MediaType,
		bytes: &[u8],
		receipt_qr_codes: ReceiptCodes,
	) -> Result<Self, ProblemCode> {
		if mime != MediaType::Jpeg && !receipt_qr_codes.is_empty() {
			return Err(ProblemCode::InvalidRequest);
		}
		if bytes.len() > MAX_FILE_BYTES {
			return Err(ProblemCode::InputTooLarge);
		}
		Ok(Self::File {
			mime,
			data: STANDARD.encode(bytes),
			receipt_qr_codes,
			back: None,
		})
	}

	/// Point at one kept inbox receipt and the QR values decoded from its
	/// original capture. Bytes stay in the budget's private storage.
	pub fn receipt(
		receipt_id: Uuid,
		receipt_qr_codes: ReceiptCodes,
	) -> Result<Self, ProblemCode> {
		if receipt_id.is_nil() {
			return Err(ProblemCode::InvalidRequest);
		}
		Ok(Self::Receipt {
			receipt_id,
			receipt_qr_codes,
		})
	}
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(any(test, feature = "server"), derive(Deserialize))]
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

impl MediaType {
	/// Whether this is a photo format: PNG or JPEG.
	pub const fn is_photo(self) -> bool {
		matches!(self, Self::Png | Self::Jpeg)
	}
}

#[derive(Serialize)]
#[cfg_attr(any(test, feature = "server"), derive(Deserialize))]
#[cfg_attr(any(test, feature = "server"), serde(deny_unknown_fields))]
pub struct Context {
	pub currency: CurrencyCode,
	pub locale: String,
	pub today: Date,
	#[cfg_attr(any(test, feature = "server"), serde(default))]
	pub accounts: Vec<Destination>,
	#[cfg_attr(any(test, feature = "server"), serde(default))]
	pub categories: Vec<Destination>,
}

#[derive(Serialize)]
#[cfg_attr(any(test, feature = "server"), derive(Deserialize))]
#[cfg_attr(any(test, feature = "server"), serde(deny_unknown_fields))]
pub struct Destination {
	pub id: Uuid,
	pub name: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[cfg_attr(any(test, feature = "server"), derive(Serialize))]
#[serde(deny_unknown_fields)]
pub struct Accepted {
	/// Present only when there is a job to poll.
	pub job_id: Option<Uuid>,
	pub expires_in_seconds: u64,
	pub progress: Progress,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[cfg_attr(any(test, feature = "server"), derive(Serialize))]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Progress {
	Preparing,
	Reading,
	Complete { result: Box<Intake> },
	Failed { problem: Problem },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[cfg_attr(any(test, feature = "server"), derive(Serialize))]
#[serde(deny_unknown_fields)]
pub struct Problem {
	pub code: ProblemCode,
	pub message: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[cfg_attr(any(test, feature = "server"), derive(Serialize))]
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
	InvalidModelOutput,
	TimedOut,
	ServiceUnavailable,
}
