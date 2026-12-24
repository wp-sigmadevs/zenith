//! The encrypted envelope stored in the gist (plan UI-56 §4.2, threat T2/T5/T7).
//!
//! Everything but the ciphertext is plain JSON. The header is bound to the ciphertext as AEAD
//! additional data, so editing the generation, sync id, salt, nonce or KDF cost makes `open`
//! fail. AES-256-GCM cannot tell a wrong key from an edited header, so both are `Decrypt`.

use std::num::NonZeroU32;

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use ring::{
    aead::{self, Aad, LessSafeKey, Nonce, UnboundKey},
    pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization as _;
use zeroize::Zeroizing;

pub const MAGIC: &str = "zenith-settings-sync";
pub const FORMAT: u32 = 1;
pub const KDF_ALG: &str = "pbkdf2-hmac-sha256";
pub const CIPHER: &str = "aes-256-gcm";
/// OWASP 2023 figure for PBKDF2-HMAC-SHA256. Never lower: a tampered header cannot weaken the
/// check, and `derive_key` refuses it too.
pub const MIN_ITERATIONS: u32 = 600_000;
/// A higher value in a tampered header cannot make us hang.
pub const MAX_ITERATIONS: u32 = 5_000_000;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 12;
pub const KEY_LEN: usize = 32;
const TAG_LEN: usize = 16;
/// Gist file content cap, checked before any JSON parse. GitHub truncates a gist file at 1 MB.
pub const MAX_ENVELOPE_BYTES: usize = 1_000_000;
/// Plaintext cap (720 KiB). Its tag, base64 and the header stay under `MAX_ENVELOPE_BYTES`.
pub const MAX_PLAINTEXT_BYTES: usize = 737_280;
/// Characters (not bytes) a new passphrase needs.
pub const MIN_PASSPHRASE_CHARS: usize = 12;
/// A hyphenated UUID v4 is 36 characters.
const SYNC_ID_LEN: usize = 36;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SyncError {
    #[error("Synced data is too large")]
    TooLarge,
    /// The position only: the parser's own message can quote remote text.
    #[error("Synced data is not a valid settings sync file (line {line}, column {column})")]
    Malformed { line: usize, column: usize },
    #[error("Use at least {} characters", MIN_PASSPHRASE_CHARS)]
    PassphraseTooShort,
    #[error("Update Zenith to sync")]
    UnsupportedFormat(u64),
    #[error("Not a Zenith settings sync file")]
    BadMagic,
    #[error("Unsupported key derivation or cipher")]
    BadAlgorithm,
    #[error("Key derivation cost {} is outside {} to {}", .0, MIN_ITERATIONS, MAX_ITERATIONS)]
    BadIterations(u32),
    #[error("Invalid {0} in the settings sync header")]
    BadField(&'static str),
    #[error("Wrong passphrase, or the synced data failed its integrity check")]
    Decrypt,
    #[error("The data to encrypt is too large")]
    PayloadTooLarge,
    #[error("The system random source failed")]
    Random,
    #[error("Encryption failed")]
    Encrypt,
}

impl SyncError {
    fn malformed(err: &serde_json::Error) -> Self {
        Self::Malformed {
            line: err.line(),
            column: err.column(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kdf {
    pub alg: String,
    pub iterations: u32,
    /// Base64 of `SALT_LEN` bytes.
    pub salt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub magic: String,
    pub format: u32,
    pub kdf: Kdf,
    pub cipher: String,
    pub sync_id: String,
    pub generation: u64,
    /// Base64 of `NONCE_LEN` bytes, fresh for every `seal`.
    pub nonce: String,
    /// Base64 of the ciphertext with the GCM tag appended.
    pub ciphertext: String,
}

/// The authenticated, plain-text part of an envelope that the caller chooses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub iterations: u32,
    pub salt: [u8; SALT_LEN],
    pub sync_id: String,
    pub generation: u64,
}

struct Decoded {
    nonce: [u8; NONCE_LEN],
    ciphertext: Vec<u8>,
}

fn check_iterations(iterations: u32) -> Result<NonZeroU32, SyncError> {
    if !(MIN_ITERATIONS..=MAX_ITERATIONS).contains(&iterations) {
        return Err(SyncError::BadIterations(iterations));
    }
    NonZeroU32::new(iterations).ok_or(SyncError::BadIterations(iterations))
}

/// The id goes into the AAD between `|` separators, so it is held to the UUID alphabet.
pub(crate) fn is_valid_sync_id(id: &str) -> bool {
    id.len() == SYNC_ID_LEN && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// The passphrase as hashed and length-checked (decided 2026-12-05): every Unicode space
/// separator (category Zs) becomes U+0020, then NFC. So the same visible text typed with a
/// no-break or ideographic space, composed or decomposed, derives the same key (RFC 8265
/// OpaqueString). No trimming, no collapsing, no other characters mapped. The list is explicit:
/// `char::is_whitespace` also matches non-Zs U+0085 and U+2028.
fn normalized_chars(passphrase: &str) -> impl Iterator<Item = char> + '_ {
    passphrase
        .chars()
        .map(|c| match c {
            '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}' => ' ',
            c => c,
        })
        .nfc()
}

/// `normalized_chars` collected into a buffer that is zeroized like the key.
fn normalized(passphrase: &str) -> Zeroizing<String> {
    // Reserve first: a growing `String` would leave freed, unzeroized copies of a prefix behind.
    // A mapped space only shrinks (2-3 bytes to 1), so the NFC bound still holds.
    let mut text = String::with_capacity(passphrase.len().saturating_mul(3));
    text.extend(normalized_chars(passphrase));
    Zeroizing::new(text)
}

/// PBKDF2-HMAC-SHA256 over the normalised form of the passphrase (spaces mapped, then NFC). Iterations outside 600000..=5000000
/// are refused.
pub fn derive_key(
    passphrase: &str,
    salt: &[u8; SALT_LEN],
    iterations: u32,
) -> Result<Zeroizing<[u8; KEY_LEN]>, SyncError> {
    let iterations = check_iterations(iterations)?;
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    let passphrase = normalized(passphrase);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iterations,
        salt,
        passphrase.as_bytes(),
        &mut *key,
    );
    Ok(key)
}

/// For the "choose" and "change" passphrase flows only; `derive_key` must accept what was
/// already chosen. Counts characters of the normalised form, so four CJK characters (12 bytes) and six
/// decomposed "é" (12 code points, 6 characters) are too short.
pub fn check_new_passphrase(passphrase: &str) -> Result<(), SyncError> {
    if normalized_chars(passphrase).count() < MIN_PASSPHRASE_CHARS {
        return Err(SyncError::PassphraseTooShort);
    }
    Ok(())
}

/// A fresh random salt for a new passphrase.
pub fn random_salt() -> Result<[u8; SALT_LEN], SyncError> {
    let mut salt = [0u8; SALT_LEN];
    SystemRandom::new()
        .fill(&mut salt)
        .map_err(|_| SyncError::Random)?;
    Ok(salt)
}

impl Envelope {
    /// The additional data the tag covers: every header field, as it appears in the envelope.
    fn aad(&self) -> Vec<u8> {
        format!(
            "{MAGIC}|{}|{KDF_ALG}|{}|{}|{CIPHER}|{}|{}",
            self.format, self.kdf.iterations, self.kdf.salt, self.sync_id, self.generation
        )
        .into_bytes()
    }

    /// Checks every header field and decodes the binary ones.
    fn decode(&self) -> Result<Decoded, SyncError> {
        if self.magic != MAGIC {
            return Err(SyncError::BadMagic);
        }
        if self.format > FORMAT {
            return Err(SyncError::UnsupportedFormat(u64::from(self.format)));
        }
        if self.format != FORMAT {
            return Err(SyncError::BadField("format"));
        }
        if self.kdf.alg != KDF_ALG || self.cipher != CIPHER {
            return Err(SyncError::BadAlgorithm);
        }
        check_iterations(self.kdf.iterations)?;
        if !is_valid_sync_id(&self.sync_id) {
            return Err(SyncError::BadField("sync_id"));
        }
        let salt = B64
            .decode(&self.kdf.salt)
            .map_err(|_| SyncError::BadField("salt"))?;
        if salt.len() != SALT_LEN {
            return Err(SyncError::BadField("salt"));
        }
        let nonce: [u8; NONCE_LEN] = B64
            .decode(&self.nonce)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(SyncError::BadField("nonce"))?;
        let ciphertext = B64
            .decode(&self.ciphertext)
            .map_err(|_| SyncError::BadField("ciphertext"))?;
        if !(TAG_LEN..=MAX_PLAINTEXT_BYTES + TAG_LEN).contains(&ciphertext.len()) {
            return Err(SyncError::BadField("ciphertext"));
        }
        Ok(Decoded { nonce, ciphertext })
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, SyncError> {
        serde_json::to_vec(self).map_err(|err| SyncError::malformed(&err))
    }

    /// The header of this envelope as `seal` takes it: the salt decoded, the rest copied. A run
    /// seals its next envelope with the same salt and cost, so the key derived from the passphrase
    /// still opens it.
    pub(crate) fn header(&self) -> Result<Header, SyncError> {
        let salt = B64
            .decode(&self.kdf.salt)
            .ok()
            .and_then(|bytes| bytes.try_into().ok())
            .ok_or(SyncError::BadField("salt"))?;
        Ok(Header {
            iterations: self.kdf.iterations,
            salt,
            sync_id: self.sync_id.clone(),
            generation: self.generation,
        })
    }
}

/// Encrypts `payload` under `key`, binding `header` as AAD. A fresh random nonce per call.
pub fn seal(key: &[u8; KEY_LEN], header: &Header, payload: &[u8]) -> Result<Envelope, SyncError> {
    if payload.len() > MAX_PLAINTEXT_BYTES {
        return Err(SyncError::PayloadTooLarge);
    }
    check_iterations(header.iterations)?;
    if !is_valid_sync_id(&header.sync_id) {
        return Err(SyncError::BadField("sync_id"));
    }
    let mut nonce = [0u8; NONCE_LEN];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| SyncError::Random)?;

    let mut envelope = Envelope {
        magic: MAGIC.to_string(),
        format: FORMAT,
        kdf: Kdf {
            alg: KDF_ALG.to_string(),
            iterations: header.iterations,
            salt: B64.encode(header.salt),
        },
        cipher: CIPHER.to_string(),
        sync_id: header.sync_id.clone(),
        generation: header.generation,
        nonce: B64.encode(nonce),
        ciphertext: String::new(),
    };
    let aad = envelope.aad();
    let unbound = UnboundKey::new(&aead::AES_256_GCM, key).map_err(|_| SyncError::Encrypt)?;
    let mut buffer = payload.to_vec();
    LessSafeKey::new(unbound)
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(aad),
            &mut buffer,
        )
        .map_err(|_| SyncError::Encrypt)?;
    envelope.ciphertext = B64.encode(buffer);
    // Never write what `parse_envelope` would refuse to read back.
    if envelope.to_bytes()?.len() > MAX_ENVELOPE_BYTES {
        return Err(SyncError::TooLarge);
    }
    Ok(envelope)
}

/// Decrypts and authenticates an envelope. A wrong key and an edited header both give
/// `Decrypt`.
pub fn open(key: &[u8; KEY_LEN], envelope: &Envelope) -> Result<Vec<u8>, SyncError> {
    let Decoded {
        nonce,
        mut ciphertext,
    } = envelope.decode()?;
    let unbound = UnboundKey::new(&aead::AES_256_GCM, key).map_err(|_| SyncError::Decrypt)?;
    let plaintext_len = LessSafeKey::new(unbound)
        .open_in_place(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(envelope.aad()),
            &mut ciphertext,
        )
        .map_err(|_| SyncError::Decrypt)?
        .len();
    ciphertext.truncate(plaintext_len);
    Ok(ciphertext)
}

/// Parses untrusted gist content. The size cap is checked before any JSON parse; unknown
/// fields, a higher `format`, an out-of-range KDF cost and wrong salt/nonce lengths are errors.
pub fn parse_envelope(bytes: &[u8]) -> Result<Envelope, SyncError> {
    if bytes.len() > MAX_ENVELOPE_BYTES {
        return Err(SyncError::TooLarge);
    }
    let envelope: Envelope = match serde_json::from_slice(bytes) {
        Ok(envelope) => envelope,
        Err(err) => {
            // A newer format may add fields; report it as "update", not as garbage.
            #[derive(Deserialize)]
            struct FormatProbe {
                format: u64,
            }
            return Err(match serde_json::from_slice::<FormatProbe>(bytes) {
                Ok(probe) if probe.format > u64::from(FORMAT) => {
                    SyncError::UnsupportedFormat(probe.format)
                }
                _ => SyncError::malformed(&err),
            });
        }
    };
    envelope.decode()?;
    Ok(envelope)
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use super::*;

    const SYNC_ID: &str = "123e4567-e89b-42d3-a456-426614174000";
    const OTHER_SYNC_ID: &str = "123e4567-e89b-42d3-a456-426614174001";

    // PBKDF2 at 600k is slow in debug builds: derive each key once for the whole test run.
    fn key_a() -> &'static [u8; KEY_LEN] {
        static KEY: OnceLock<Zeroizing<[u8; KEY_LEN]>> = OnceLock::new();
        KEY.get_or_init(|| derive_key("correct horse", &[0; SALT_LEN], MIN_ITERATIONS).unwrap())
    }

    fn key_b() -> &'static [u8; KEY_LEN] {
        static KEY: OnceLock<Zeroizing<[u8; KEY_LEN]>> = OnceLock::new();
        KEY.get_or_init(|| derive_key("battery staple", &[0; SALT_LEN], MIN_ITERATIONS).unwrap())
    }

    fn header(generation: u64) -> Header {
        Header {
            iterations: MIN_ITERATIONS,
            salt: [7; SALT_LEN],
            sync_id: SYNC_ID.to_string(),
            generation,
        }
    }

    fn sealed(generation: u64) -> Envelope {
        seal(key_a(), &header(generation), b"{\"files\":{}}").unwrap()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn derive_key_is_deterministic_and_matches_known_answer() {
        // Literals from Python's hashlib.pbkdf2_hmac('sha256', pass, bytes(16), 600000, 32).
        assert_eq!(
            hex(key_a()),
            "d4a33cdd8ff2436bb3565c2e7f8f5a81fd3549872db80d6ff6d3d53f1ec15bc3"
        );
        let again = derive_key("correct horse", &[0; SALT_LEN], 600_000).unwrap();
        assert_eq!(&*again, key_a());
        let other = derive_key("correct horsf", &[0; SALT_LEN], 600_000).unwrap();
        assert_eq!(
            hex(&*other),
            "98070d3a7f5deb7358bec0d99fbb7cb354638fe87785d334274aafdef5d340e8"
        );
    }

    #[test]
    fn derive_key_refuses_a_cost_outside_the_range() {
        for iterations in [0, 1000, 599_999, 5_000_001] {
            assert_eq!(
                derive_key("correct horse", &[0; SALT_LEN], iterations).unwrap_err(),
                SyncError::BadIterations(iterations)
            );
        }
    }

    #[test]
    fn seal_then_open_returns_the_payload() {
        let envelope = seal(key_a(), &header(42), b"hello \xe2\x9c\x93 settings").unwrap();
        assert_eq!(envelope.format, 1);
        assert_eq!(envelope.generation, 42);
        assert_eq!(
            open(key_a(), &envelope).unwrap(),
            b"hello \xe2\x9c\x93 settings"
        );
        let empty = seal(key_a(), &header(1), b"").unwrap();
        assert_eq!(open(key_a(), &empty).unwrap(), b"");
    }

    #[test]
    fn open_with_another_passphrase_key_fails() {
        let err = open(key_b(), &sealed(1)).unwrap_err();
        assert_eq!(err, SyncError::Decrypt);
        assert!(err.to_string().contains("Wrong passphrase"));
    }

    #[test]
    fn tampered_generation_fails_integrity() {
        let mut envelope = sealed(42);
        envelope.generation = 43;
        assert_eq!(open(key_a(), &envelope).unwrap_err(), SyncError::Decrypt);
    }

    #[test]
    fn tampered_sync_id_salt_and_ciphertext_fail_integrity() {
        let mut envelope = sealed(1);
        envelope.sync_id = OTHER_SYNC_ID.to_string();
        assert_eq!(open(key_a(), &envelope).unwrap_err(), SyncError::Decrypt);

        let mut envelope = sealed(1);
        envelope.kdf.salt = B64.encode([8u8; SALT_LEN]);
        assert_eq!(open(key_a(), &envelope).unwrap_err(), SyncError::Decrypt);

        let mut envelope = sealed(1);
        let mut bytes = B64.decode(&envelope.ciphertext).unwrap();
        bytes[0] ^= 1;
        envelope.ciphertext = B64.encode(bytes);
        assert_eq!(open(key_a(), &envelope).unwrap_err(), SyncError::Decrypt);
    }

    #[test]
    fn tampered_nonce_and_kdf_cost_fail_integrity() {
        let mut envelope = sealed(1);
        envelope.nonce = B64.encode([9u8; NONCE_LEN]);
        assert_eq!(open(key_a(), &envelope).unwrap_err(), SyncError::Decrypt);

        let mut envelope = sealed(1);
        envelope.kdf.iterations = MIN_ITERATIONS + 1;
        assert_eq!(open(key_a(), &envelope).unwrap_err(), SyncError::Decrypt);
    }

    #[test]
    fn two_seals_of_one_payload_differ() {
        let first = sealed(1);
        let second = sealed(1);
        assert_ne!(first.nonce, second.nonce);
        assert_ne!(first.ciphertext, second.ciphertext);
    }

    #[test]
    fn aad_is_the_documented_header_string() {
        let envelope = Envelope {
            magic: MAGIC.to_string(),
            format: 1,
            kdf: Kdf {
                alg: KDF_ALG.to_string(),
                iterations: 600_000,
                salt: "AAAAAAAAAAAAAAAAAAAAAA==".to_string(),
            },
            cipher: CIPHER.to_string(),
            sync_id: SYNC_ID.to_string(),
            generation: 42,
            nonce: String::new(),
            ciphertext: String::new(),
        };
        assert_eq!(
            String::from_utf8(envelope.aad()).unwrap(),
            "zenith-settings-sync|1|pbkdf2-hmac-sha256|600000|AAAAAAAAAAAAAAAAAAAAAA==|aes-256-gcm|123e4567-e89b-42d3-a456-426614174000|42"
        );
    }

    #[test]
    fn seal_refuses_a_payload_over_the_cap_and_a_bad_header() {
        assert_eq!(
            seal(key_a(), &header(1), &vec![b'a'; MAX_PLAINTEXT_BYTES + 1]).unwrap_err(),
            SyncError::PayloadTooLarge
        );
        assert_eq!(MAX_PLAINTEXT_BYTES, 737_280);
        assert_eq!(MAX_ENVELOPE_BYTES, 1_000_000);
        // GitHub truncates a gist file at 1 MB: the largest envelope must stay under it.
        let at_limit = seal(key_a(), &header(1), &vec![b'a'; MAX_PLAINTEXT_BYTES]).unwrap();
        assert!(at_limit.to_bytes().unwrap().len() <= 1_000_000);
        parse_envelope(&at_limit.to_bytes().unwrap()).unwrap();

        let mut cheap = header(1);
        cheap.iterations = 1000;
        assert_eq!(
            seal(key_a(), &cheap, b"x").unwrap_err(),
            SyncError::BadIterations(1000)
        );
        let mut bad_id = header(1);
        bad_id.sync_id = "a|b".to_string();
        assert_eq!(
            seal(key_a(), &bad_id, b"x").unwrap_err(),
            SyncError::BadField("sync_id")
        );
    }

    fn with_json(edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
        let mut value = serde_json::to_value(sealed(1)).unwrap();
        edit(&mut value);
        serde_json::to_vec(&value).unwrap()
    }

    #[test]
    fn parse_round_trips_a_sealed_envelope() {
        let envelope = sealed(5);
        let parsed = parse_envelope(&envelope.to_bytes().unwrap()).unwrap();
        assert_eq!(parsed, envelope);
        assert_eq!(open(key_a(), &parsed).unwrap(), b"{\"files\":{}}");
    }

    #[test]
    fn parse_rejects_an_unknown_field() {
        let top = with_json(|v| v["x"] = 1.into());
        assert!(matches!(
            parse_envelope(&top).unwrap_err(),
            SyncError::Malformed { .. }
        ));
        let nested = with_json(|v| v["kdf"]["x"] = 1.into());
        assert!(matches!(
            parse_envelope(&nested).unwrap_err(),
            SyncError::Malformed { .. }
        ));
    }

    #[test]
    fn parse_rejects_a_newer_format_with_an_update_message() {
        let err = parse_envelope(&with_json(|v| v["format"] = 2.into())).unwrap_err();
        assert_eq!(err, SyncError::UnsupportedFormat(2));
        assert_eq!(err.to_string(), "Update Zenith to sync");
        // A newer format may carry fields this one does not know.
        let err = parse_envelope(&with_json(|v| {
            v["format"] = 2.into();
            v["new_field"] = true.into();
        }))
        .unwrap_err();
        assert_eq!(err, SyncError::UnsupportedFormat(2));
        assert!(matches!(
            parse_envelope(&with_json(|v| v["format"] = 0.into())).unwrap_err(),
            SyncError::BadField("format")
        ));
    }

    #[test]
    fn parse_rejects_a_wrong_magic_and_wrong_algorithms() {
        assert_eq!(
            parse_envelope(&with_json(|v| v["magic"] = "other".into())).unwrap_err(),
            SyncError::BadMagic
        );
        assert_eq!(
            parse_envelope(&with_json(|v| v["cipher"] = "aes-128-gcm".into())).unwrap_err(),
            SyncError::BadAlgorithm
        );
        assert_eq!(
            parse_envelope(&with_json(|v| v["kdf"]["alg"] = "md5".into())).unwrap_err(),
            SyncError::BadAlgorithm
        );
    }

    #[test]
    fn parse_enforces_the_iteration_range() {
        for iterations in [1000u32, 599_999, 5_000_001, 10_000_000] {
            assert_eq!(
                parse_envelope(&with_json(|v| v["kdf"]["iterations"] = iterations.into()))
                    .unwrap_err(),
                SyncError::BadIterations(iterations)
            );
        }
        for iterations in [600_000u32, 5_000_000] {
            parse_envelope(&with_json(|v| v["kdf"]["iterations"] = iterations.into())).unwrap();
        }
    }

    #[test]
    fn parse_enforces_salt_nonce_and_sync_id_shapes() {
        assert_eq!(
            parse_envelope(&with_json(|v| v["nonce"] = B64.encode([0u8; 11]).into())).unwrap_err(),
            SyncError::BadField("nonce")
        );
        assert_eq!(
            parse_envelope(&with_json(
                |v| v["kdf"]["salt"] = B64.encode([0u8; 8]).into()
            ))
            .unwrap_err(),
            SyncError::BadField("salt")
        );
        assert_eq!(
            parse_envelope(&with_json(|v| v["nonce"] = "!!!!".into())).unwrap_err(),
            SyncError::BadField("nonce")
        );
        assert_eq!(
            parse_envelope(&with_json(|v| v["sync_id"] = "not-a-uuid".into())).unwrap_err(),
            SyncError::BadField("sync_id")
        );
        assert_eq!(
            parse_envelope(&with_json(
                |v| v["ciphertext"] = B64.encode([0u8; 15]).into()
            ))
            .unwrap_err(),
            SyncError::BadField("ciphertext")
        );
    }

    #[test]
    fn parse_enforces_the_read_side_plaintext_cap() {
        let with_ciphertext_len =
            |len: usize| with_json(|v| v["ciphertext"] = B64.encode(vec![0u8; len]).into());
        assert_eq!(
            parse_envelope(&with_ciphertext_len(MAX_PLAINTEXT_BYTES + TAG_LEN + 1)).unwrap_err(),
            SyncError::BadField("ciphertext")
        );
        // Exactly the cap plus the tag is accepted, and fits the envelope cap.
        let at_cap = with_ciphertext_len(MAX_PLAINTEXT_BYTES + TAG_LEN);
        assert!(at_cap.len() <= MAX_ENVELOPE_BYTES);
        parse_envelope(&at_cap).unwrap();
        // The tag alone (empty plaintext) is the minimum.
        parse_envelope(&with_ciphertext_len(TAG_LEN)).unwrap();
    }

    #[test]
    fn parse_checks_the_size_before_parsing_json() {
        // 1.6 MiB of non-JSON: `TooLarge` (not `Malformed`) proves the cap runs first.
        let too_big = vec![b'x'; 1_677_722];
        assert_eq!(parse_envelope(&too_big).unwrap_err(), SyncError::TooLarge);
        let just_over = vec![b'x'; 1_000_001];
        assert_eq!(parse_envelope(&just_over).unwrap_err(), SyncError::TooLarge);
        let at_cap = vec![b'x'; MAX_ENVELOPE_BYTES];
        assert!(matches!(
            parse_envelope(&at_cap).unwrap_err(),
            SyncError::Malformed { .. }
        ));
    }

    #[test]
    fn malformed_error_carries_no_remote_text() {
        let bytes = with_json(|v| v["\nvisit https://evil.example"] = 0.into());
        let err = parse_envelope(&bytes).unwrap_err();
        assert!(matches!(err, SyncError::Malformed { .. }));
        for text in [err.to_string(), format!("{err:?}")] {
            assert!(!text.contains("evil"), "{text}");
            assert!(!text.contains('\n'), "{text}");
        }
        let err = parse_envelope(b"{\"magic\":").unwrap_err();
        assert!(matches!(err, SyncError::Malformed { .. }));
    }

    #[test]
    fn new_passphrase_needs_twelve_characters_not_bytes() {
        assert_eq!(
            check_new_passphrase("elevenchars").unwrap_err(),
            SyncError::PassphraseTooShort
        );
        assert_eq!(
            check_new_passphrase("elevenchars").unwrap_err().to_string(),
            "Use at least 12 characters"
        );
        assert_eq!(check_new_passphrase("twelve chars"), Ok(()));
        assert_eq!(
            check_new_passphrase("").unwrap_err(),
            SyncError::PassphraseTooShort
        );
        // 4 CJK characters are 12 bytes but 4 characters.
        assert_eq!(
            check_new_passphrase("\u{5bc6}\u{7801}\u{77ed}\u{4e86}").unwrap_err(),
            SyncError::PassphraseTooShort
        );
        assert_eq!(
            check_new_passphrase(&"\u{5bc6}".repeat(11)),
            Err(SyncError::PassphraseTooShort)
        );
        assert_eq!(check_new_passphrase(&"\u{5bc6}".repeat(12)), Ok(()));
    }

    #[test]
    fn nfc_and_nfd_passphrases_derive_the_same_key() {
        let nfc = "caf\u{e9} au lait";
        let nfd = "cafe\u{301} au lait";
        assert_ne!(nfc.as_bytes(), nfd.as_bytes());
        let a = derive_key(nfc, &[3; SALT_LEN], MIN_ITERATIONS).unwrap();
        let b = derive_key(nfd, &[3; SALT_LEN], MIN_ITERATIONS).unwrap();
        assert_eq!(*a, *b);
        // Normalising must not make unrelated passphrases collide.
        let c = derive_key("cafe au lait!", &[3; SALT_LEN], MIN_ITERATIONS).unwrap();
        assert_ne!(*a, *c);
        // An envelope sealed under one form opens with the other.
        let envelope = seal(&a, &header(1), b"{}").unwrap();
        assert_eq!(open(&b, &envelope).unwrap(), b"{}");
    }

    #[test]
    fn passphrase_length_counts_the_normalised_form() {
        // Six e-acute: 6 composed characters, 12 once decomposed. Both are 6 characters.
        let composed = "\u{e9}".repeat(6);
        let decomposed = "e\u{301}".repeat(6);
        assert_eq!(decomposed.chars().count(), 12);
        for p in [&composed, &decomposed] {
            assert_eq!(check_new_passphrase(p), Err(SyncError::PassphraseTooShort));
        }
        // Twelve composed characters pass in both forms.
        assert_eq!(check_new_passphrase(&"\u{e9}".repeat(12)), Ok(()));
        assert_eq!(check_new_passphrase(&"e\u{301}".repeat(12)), Ok(()));
    }

    /// Every code point of Unicode category Zs (Unicode 15 and later: no others).
    const ZS: [char; 17] = [
        '\u{20}', '\u{a0}', '\u{1680}', '\u{2000}', '\u{2001}', '\u{2002}', '\u{2003}', '\u{2004}',
        '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200a}', '\u{202f}',
        '\u{205f}', '\u{3000}',
    ];

    #[test]
    fn every_space_separator_derives_the_ascii_space_key() {
        let salt = [4; SALT_LEN];
        let ascii = derive_key("correct horse", &salt, MIN_ITERATIONS).unwrap();
        for space in ZS {
            let typed = format!("correct{space}horse");
            let key = derive_key(&typed, &salt, MIN_ITERATIONS).unwrap();
            assert_eq!(*key, *ascii, "U+{:04X}", space as u32);
        }
    }

    #[test]
    fn envelopes_open_across_space_variants() {
        let salt = [5; SALT_LEN];
        let ascii = derive_key("correct horse", &salt, MIN_ITERATIONS).unwrap();
        let nbsp = derive_key("correct\u{a0}horse", &salt, MIN_ITERATIONS).unwrap();
        let ideographic = derive_key("correct\u{3000}horse", &salt, MIN_ITERATIONS).unwrap();
        let thin = derive_key("correct\u{2009}horse", &salt, MIN_ITERATIONS).unwrap();
        let sealed_ascii = seal(&ascii, &header(1), b"{}").unwrap();
        let sealed_thin = seal(&thin, &header(2), b"{}").unwrap();
        assert_eq!(open(&nbsp, &sealed_ascii).unwrap(), b"{}");
        assert_eq!(open(&ideographic, &sealed_thin).unwrap(), b"{}");
        assert_eq!(open(&ascii, &sealed_thin).unwrap(), b"{}");
    }

    #[test]
    fn other_whitespace_is_not_mapped_trimmed_or_collapsed() {
        let salt = [6; SALT_LEN];
        let ascii = derive_key("correct horse", &salt, MIN_ITERATIONS).unwrap();
        // NEL (Cc) and LINE SEPARATOR (Zl) are `char::is_whitespace` but not Zs.
        for other in [
            '\u{85}', '\u{2028}', '\u{2029}', '\t', '\u{200b}', '\u{180e}',
        ] {
            let typed = format!("correct{other}horse");
            let key = derive_key(&typed, &salt, MIN_ITERATIONS).unwrap();
            assert_ne!(*key, *ascii, "U+{:04X}", other as u32);
        }
        let trailing = derive_key("correct horse ", &salt, MIN_ITERATIONS).unwrap();
        let doubled = derive_key("correct  horse", &salt, MIN_ITERATIONS).unwrap();
        assert_ne!(*trailing, *ascii);
        assert_ne!(*doubled, *ascii);
        assert_eq!(&*normalized("a\u{a0}\u{3000}b"), "a  b");
    }

    #[test]
    fn passphrase_length_counts_mapped_spaces() {
        // 11 letters + 1 NBSP = 12 characters; 11 letters + nothing is 11.
        assert_eq!(check_new_passphrase("elevenchars\u{a0}"), Ok(()));
        assert_eq!(check_new_passphrase(&"\u{3000}".repeat(12)), Ok(()));
        assert_eq!(
            check_new_passphrase(&"\u{3000}".repeat(11)),
            Err(SyncError::PassphraseTooShort)
        );
    }

    #[test]
    fn ascii_passphrase_key_is_unchanged_by_the_space_mapping() {
        // Cross-checked with Python hashlib.pbkdf2_hmac('sha256', ...); ASCII keys never change.
        let key = derive_key(
            "correct horse battery staple",
            &[7; SALT_LEN],
            MIN_ITERATIONS,
        )
        .unwrap();
        assert_eq!(
            hex(&*key),
            "3539ea12607741b887c5f7f0057aaa12bea64ed67dbaeb27cdb7b7f761cce4e8"
        );
    }

    #[test]
    fn the_normalised_passphrase_is_built_without_reallocating() {
        for text in [
            "plain ascii 12",
            "cafe\u{301} au lait",
            "\u{344}\u{344}\u{344}",
            "",
        ] {
            let out = normalized(text);
            assert_eq!(*out, text.nfc().collect::<String>());
            assert!(out.capacity() >= text.len() * 3, "{text}");
        }
    }

    #[test]
    fn random_salts_differ() {
        assert_ne!(random_salt().unwrap(), random_salt().unwrap());
    }
}
