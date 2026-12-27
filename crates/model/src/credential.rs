//! The names a credential goes by: an importer never writes one's value into a file, and a
//! `source.headers` entry so named takes a template, not a literal (D314). Every header the
//! redactor always masks is one. The web Client's kept tabs read names the same way (D1787):
//! `tests/fixtures/credential-names.json` pins both.

/// The words in a header, query or body field name that mark its value as a credential.
const MARKS: [&str; 14] = [
    "token",
    "secret",
    "password",
    "passwd",
    "apikey",
    "accesskey",
    "privatekey",
    "signature",
    "credential",
    "authoriz",
    "session",
    "cookie",
    "jwt",
    "bearer",
];

/// The words that name a credential when one is a whole word of the name (`auth`, `X-Auth`,
/// `x_sig`), never when it is part of a word (`author`, `signal`, `side`).
const WORDS: [&str; 4] = ["auth", "sig", "pwd", "sid"];

/// The name that is a credential when it is the whole name, or the last word of one
/// (`Ocp-Apim-Subscription-Key`, `x-functions-key`), but for [`PLAIN_KEYS`] (D1797).
const WHOLE: &str = "key";

/// The words before a last word `key` that name data, not a credential: `sortKey`,
/// `primaryKey`, `partitionKey`, `idempotency-key`, `cache-key`, `foreignKey`.
const PLAIN_KEYS: [&str; 6] = ["sort", "primary", "partition", "idempotency", "cache", "foreign"];

/// Whether a field called `name` holds a credential: `authorization`, `x-api-key`,
/// `access_token`, `client_secret`, `Cookie`, `X-Auth`, `client-key`, ….
pub fn credential(name: &str) -> bool {
    let bare = name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    let words = words(name);
    MARKS.iter().any(|mark| bare.contains(mark))
        || bare == WHOLE
        || words.iter().any(|word| WORDS.contains(&word.as_str()))
        || last_key(&words)
}

/// Whether the last word of `words` (empty ones aside) is `key` and the one before it, if any,
/// is not one of [`PLAIN_KEYS`].
fn last_key(words: &[String]) -> bool {
    let mut named = words.iter().rev().filter(|word| !word.is_empty());
    named.next().is_some_and(|last| last == WHOLE)
        && named.next().is_none_or(|before| !PLAIN_KEYS.contains(&before.as_str()))
}

/// The words of `name`, lower-cased: split at every character that is not an ASCII letter or
/// digit, and where a lower-case letter is followed by a capital (`xAuth` is `x`, `auth`).
fn words(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut after_lower = false;
    for c in name.chars() {
        if !c.is_ascii_alphanumeric() || (after_lower && c.is_ascii_uppercase()) {
            words.push(String::new());
        }
        after_lower = c.is_ascii_lowercase();
        if let Some(word) = words.last_mut().filter(|_| c.is_ascii_alphanumeric()) {
            word.push(c.to_ascii_lowercase());
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::credential;

    #[test]
    fn credential_names_are_found_however_they_are_written() {
        let named =
            ["Authorization", "x-api-key", "X-Auth-Token", "access_token", "client_secret", "Cookie", "key", "auth"];
        assert!(named.iter().all(|name| credential(name)), "{named:?}");
        let plain = ["accept", "content-type", "author", "sortKey", "q", "x-request-id"];
        assert!(plain.iter().all(|name| !credential(name)), "{plain:?}");
    }

    #[test]
    fn a_name_whose_last_word_is_key_is_a_credential_but_for_data_keys() {
        let named = ["Ocp-Apim-Subscription-Key", "x-functions-key", "client-key", "X-KEY", "xKey", "Key", "key-"];
        assert_eq!(named.map(credential), [true; 7], "{named:?}");
        let plain = ["sortKey", "primaryKey", "partition_key", "Idempotency-Key", "cache-key", "foreignKey", "keyword"];
        assert_eq!(plain.map(credential), [false; 7], "{plain:?}");
        assert_eq!(["keyId", "monkey", "hotkey", "key-name", "sort"].map(credential), [false; 5]);
        assert!(super::last_key(&[String::new(), "key".into(), String::new()]) && !super::last_key(&[]));
    }

    #[test]
    fn a_name_splits_into_words_at_separators_and_capitals() {
        assert_eq!(super::words("X-Auth_tokenID"), ["x", "auth", "token", "id"]);
        assert_eq!(super::words("xAuthSig"), ["x", "auth", "sig"]);
        assert_eq!(super::words("aBC9d"), ["a", "bc9d"]);
        assert_eq!(super::words("--a"), ["", "", "a"]);
        assert_eq!(super::words("\u{212a}ey sid"), ["", "ey", "sid"]);
        assert_eq!(super::words(""), [""]);
    }

    #[test]
    fn the_names_the_web_client_reads_are_read_the_same() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/credential-names.json")).unwrap_or_default();
        let list = |key: &str| -> Vec<String> {
            let names = fixture.get(key).and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
            names.iter().filter_map(serde_json::Value::as_str).map(str::to_owned).collect()
        };
        let (named, plain) = (list("credential"), list("plain"));
        assert_eq!((named.len(), plain.len()), (41, 22), "the fixture reads");
        assert!(named.iter().all(|name| credential(name)), "{named:?}");
        assert!(plain.iter().all(|name| !credential(name)), "{plain:?}");
    }

    #[test]
    fn every_header_the_redactor_always_masks_is_a_credential() {
        let masked = ["authorization", "Proxy-Authorization", "cookie", "Set-Cookie"];
        assert!(masked.iter().all(|name| credential(name)), "{masked:?}");
    }
}
