//! Secret-name rule (plan UI-56 §4.4, R0 R5).
//!
//! shortcut: a copy of `zenith_http/src/history.rs` `is_secret_name` (plan 15: move it to
//! `zenith_core` when a third crate needs it), with `licence` added to the key prefixes (R0 R5)
//! and the segment split exposed for the executable-name rule.

#[cfg(test)]
mod tests;

/// Names whose values history never keeps: header names, JSON keys, form, query and fragment
/// fields. A name is percent-decoded and split into lowercase segments on anything that is not a
/// letter or digit and on camelCase humps; trailing digits of a segment are dropped
/// (`password1`). So `X-Api-Key`, `XApiKey`, `user[password]`, `user%5Bpassword%5D`,
/// `new_password1` and `aws_secret_access_key` are caught. `token` counts only as the last
/// segment (`access_token`, not `total_tokens`), and the words below only as a whole segment
/// or its ending (`userpassword`, not `secretary`). Weak words (`key`, `policy`, `session`,
/// `tokens`, `refresh`) count only as the whole name; bare `access` is never a secret.
// shortcut: a descriptor ending (`password_min_length`, `forgot_password_url`) or a paging
// token (`next_token`) stays readable, so a secret hidden behind such a name is not caught;
// drop the exemptions if that bites.
pub fn is_secret_name(name: &str) -> bool {
    const ENDINGS: [&str; 7] = [
        "password",
        "passwd",
        "pwd",
        "secret",
        "secrets",
        "authorization",
        "cookie",
    ];
    // The word before `key` that makes it a credential: `api_key`, `X-Auth-Key`, `XApiKey`.
    const KEY_PREFIXES: [&str; 17] = [
        "api",
        "app",
        "application",
        "session",
        "client",
        "master",
        "license",
        "licence",
        "subscription",
        "functions",
        "access",
        "secret",
        "private",
        "auth",
        "account",
        "signing",
        "write",
    ];
    const WHOLE_NAMES: [&str; 14] = [
        "key",
        "sig",
        "policy",
        "auth",
        "session",
        "sessionid",
        "idtokenhint",
        "tokens",
        "refresh",
        "cardnumber",
        "creditcardnumber",
        "mfacode",
        "otpcode",
        "pincode",
    ];
    const LAST_SEGMENTS: [&str; 18] = [
        "pass",
        "pw",
        "signature",
        "credential",
        "credentials",
        "phpsessid",
        "jsessionid",
        "sessionid",
        "passphrase",
        "passcode",
        "authentication",
        "jwt",
        "ssn",
        "cvv",
        "cvc",
        "otp",
        "totp",
        "pin",
    ];
    const DESCRIPTORS: [&str; 8] = [
        "url", "uri", "endpoint", "length", "type", "min", "max", "required",
    ];
    const PAGING: [&str; 3] = ["next", "continuation", "page"];

    let segments = name_segments(name);
    let Some(last) = segments.last() else {
        return false;
    };
    if segments.len() > 1 && DESCRIPTORS.contains(&last.as_str()) {
        return false;
    }

    WHOLE_NAMES.contains(&segments.concat().as_str())
        || LAST_SEGMENTS.contains(&last.as_str())
        || segments
            .iter()
            .any(|segment| ENDINGS.iter().any(|word| segment.ends_with(word)))
        || (last.ends_with("token") && {
            // Only a name made of paging words before `token` is a paging token.
            let before = segments.get(..segments.len() - 1).unwrap_or_default();
            before.is_empty() || !before.iter().all(|word| PAGING.contains(&word.as_str()))
        })
        || segments.iter().enumerate().any(|(ix, segment)| {
            let word = match segment.strip_suffix("key") {
                Some("") => ix.checked_sub(1).and_then(|before| segments.get(before)),
                Some(_) => Some(segment),
                None => None,
            };
            let Some(word) = word else { return false };
            let word = word.strip_suffix("key").unwrap_or(word);
            KEY_PREFIXES.iter().any(|prefix| word.ends_with(prefix))
        })
}

/// Decodes `%XX` escapes; anything malformed is kept as written.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut ix = 0;
    while ix < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16);
        match (
            bytes[ix],
            bytes.get(ix + 1).and_then(|b| hex(*b)),
            bytes.get(ix + 2).and_then(|b| hex(*b)),
        ) {
            (b'%', Some(high), Some(low)) => {
                decoded.push((high * 16 + low) as u8);
                ix += 3;
            }
            (byte, ..) => {
                decoded.push(byte);
                ix += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The lowercase words of a name: percent-decoded, split on anything that is not a letter or
/// digit and on camelCase humps, with trailing digits of a word dropped.
pub(crate) fn name_segments(name: &str) -> Vec<String> {
    let name = percent_decode(name);
    let mut segments: Vec<String> = Vec::new();
    let mut previous_lower = false;
    for character in name.chars() {
        if !character.is_alphanumeric() {
            segments.push(String::new());
            previous_lower = false;
            continue;
        }
        if character.is_uppercase() && previous_lower {
            segments.push(String::new());
        }
        previous_lower = character.is_lowercase() || character.is_ascii_digit();
        if segments.is_empty() {
            segments.push(String::new());
        }
        if let Some(segment) = segments.last_mut() {
            segment.extend(character.to_lowercase());
        }
    }
    for segment in &mut segments {
        segment.truncate(segment.trim_end_matches(|c: char| c.is_ascii_digit()).len());
    }
    segments.retain(|segment| !segment.is_empty());
    segments
}
