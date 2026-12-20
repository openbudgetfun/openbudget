//! At-rest encryption for server-held secrets: Plaid access tokens, wallet
//! descriptors and AI provider keys.
//!
//! AES-256-GCM authenticates the ciphertext as well as hiding it, so a
//! tampered row fails to open instead of yielding a wrong secret. The stored
//! shape is the one the earlier server wrote, so recovered rows still open
//! with the same key: base64 of `ciphertext || 16-byte tag`, beside the base64
//! of a 12-byte nonce that is never reused with the same key.

use aes_gcm::Aes256Gcm;
use aes_gcm::Nonce;
use aes_gcm::aead::Aead;
use aes_gcm::aead::AeadCore;
use aes_gcm::aead::KeyInit;
use aes_gcm::aead::OsRng;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

const KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 12;
const TAG_BYTES: usize = 16;

/// A sealed secret and the nonce that produced it, both base64. A caller
/// that stores one must always store the other with it.
#[derive(Clone, PartialEq, Eq)]
pub struct Sealed {
	pub ciphertext: String,
	pub nonce: String,
}

impl std::fmt::Debug for Sealed {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("Sealed([redacted])")
	}
}

/// Why a secret could not be sealed or opened. Never repeats key or secret
/// material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SecretBoxError {
	#[error("the secret encryption key must be base64 of 32 bytes")]
	InvalidKey,
	#[error("the stored secret is unreadable")]
	Malformed,
	#[error("the stored secret could not be decrypted")]
	Rejected,
}

/// Encrypts `plaintext` under the base64 32-byte `base64_key` with a fresh
/// random nonce.
///
/// # Errors
///
/// When the key is not base64 of exactly 32 bytes.
pub fn seal(plaintext: &str, base64_key: &str) -> Result<Sealed, SecretBoxError> {
	let cipher = cipher(base64_key)?;
	let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
	let ciphertext = cipher
		.encrypt(&nonce, plaintext.as_bytes())
		.map_err(|_| SecretBoxError::Rejected)?;
	Ok(Sealed {
		ciphertext: STANDARD.encode(ciphertext),
		nonce: STANDARD.encode(nonce),
	})
}

/// Decrypts a sealed secret.
///
/// # Errors
///
/// When the key is invalid, the stored fields are not base64 of the expected
/// sizes, or authentication fails (wrong key or tampered data).
pub fn open(ciphertext: &str, nonce: &str, base64_key: &str) -> Result<String, SecretBoxError> {
	let cipher = cipher(base64_key)?;
	let bytes = STANDARD
		.decode(ciphertext.trim())
		.map_err(|_| SecretBoxError::Malformed)?;
	let nonce = STANDARD
		.decode(nonce.trim())
		.map_err(|_| SecretBoxError::Malformed)?;
	let nonce: [u8; NONCE_BYTES] = nonce.try_into().map_err(|_| SecretBoxError::Malformed)?;
	if bytes.len() <= TAG_BYTES {
		return Err(SecretBoxError::Malformed);
	}
	let clear = cipher
		.decrypt(&Nonce::from(nonce), bytes.as_slice())
		.map_err(|_| SecretBoxError::Rejected)?;
	String::from_utf8(clear).map_err(|_| SecretBoxError::Malformed)
}

fn cipher(base64_key: &str) -> Result<Aes256Gcm, SecretBoxError> {
	let key: [u8; KEY_BYTES] = STANDARD
		.decode(base64_key.trim())
		.ok()
		.and_then(|bytes| bytes.try_into().ok())
		.ok_or(SecretBoxError::InvalidKey)?;
	Ok(Aes256Gcm::new(&key.into()))
}

#[cfg(test)]
mod tests {
	use super::*;

	const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
	const OTHER: &str = "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8=";

	#[test]
	fn a_sealed_secret_opens_with_its_key_and_only_its_key() {
		let sealed = seal("access-sandbox-token", KEY).unwrap();
		assert_ne!(sealed.ciphertext, "access-sandbox-token");
		assert_eq!(
			open(&sealed.ciphertext, &sealed.nonce, KEY).unwrap(),
			"access-sandbox-token"
		);
		assert_eq!(
			open(&sealed.ciphertext, &sealed.nonce, OTHER),
			Err(SecretBoxError::Rejected)
		);
	}

	#[test]
	fn every_seal_uses_a_fresh_nonce() {
		let first = seal("same", KEY).unwrap();
		let second = seal("same", KEY).unwrap();
		assert_ne!(first.nonce, second.nonce);
		assert_ne!(first.ciphertext, second.ciphertext);
	}

	#[test]
	fn tampered_or_malformed_rows_are_refused() {
		let sealed = seal("secret", KEY).unwrap();
		let mut bytes = STANDARD.decode(&sealed.ciphertext).unwrap();
		bytes[0] ^= 1;
		assert_eq!(
			open(&STANDARD.encode(&bytes), &sealed.nonce, KEY),
			Err(SecretBoxError::Rejected)
		);
		assert_eq!(
			open("not base64!", &sealed.nonce, KEY),
			Err(SecretBoxError::Malformed)
		);
		assert_eq!(
			open(&sealed.ciphertext, "AAAA", KEY),
			Err(SecretBoxError::Malformed)
		);
		assert_eq!(
			open(&STANDARD.encode([0u8; 16]), &sealed.nonce, KEY),
			Err(SecretBoxError::Malformed)
		);
	}

	#[test]
	fn keys_must_be_base64_of_32_bytes() {
		for key in ["", "short", "AAECAwQFBgcICQoLDA0ODw==", "not base64 at all!"] {
			assert_eq!(seal("secret", key), Err(SecretBoxError::InvalidKey), "{key}");
		}
	}

	/// A row written by the earlier server (Dart `cryptography` AES-256-GCM:
	/// ciphertext then tag, 12-byte nonce) still opens.
	#[test]
	fn the_stored_shape_is_ciphertext_then_tag_with_a_twelve_byte_nonce() {
		let sealed = seal("hello", KEY).unwrap();
		assert_eq!(STANDARD.decode(&sealed.nonce).unwrap().len(), NONCE_BYTES);
		assert_eq!(
			STANDARD.decode(&sealed.ciphertext).unwrap().len(),
			"hello".len() + TAG_BYTES
		);
	}

	#[test]
	fn debug_output_never_shows_the_sealed_fields() {
		let sealed = seal("secret", KEY).unwrap();
		let shown = format!("{sealed:?}");
		assert!(!shown.contains(&sealed.ciphertext) && !shown.contains(&sealed.nonce));
	}
}
