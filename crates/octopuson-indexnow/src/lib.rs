//! IndexNow: telling search engines that pages were added, changed or removed, so they crawl
//! them soon. One request to the shared endpoint reaches every engine taking part (Bing, Yandex,
//! Seznam, Naver …); Google does not take part.
//!
//! A site proves it owns its key by serving it in a text file (`https://example.com/{key}.txt`,
//! the key as its content). Requests carry up to [`MAX_URLS`] addresses of one host; it costs
//! nothing.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use octopuson_core::http::{HttpRequest, HttpTransport};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The shared endpoint, which passes submissions on to every engine taking part.
pub const ENDPOINT: &str = "https://api.indexnow.org/indexnow";

/// Most addresses one request takes.
pub const MAX_URLS: usize = 10_000;

/// Fewest and most characters of a key.
const KEY_LENGTH: (usize, usize) = (8, 128);

/// Why a submission did not go through.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IndexNowError {
    /// The key is not 8–128 letters, digits or dashes, or nothing can be sent.
    #[error("{0}")]
    Invalid(String),
    /// The key file was not found on the site, or does not hold the key (403).
    #[error("the key file was not found or does not hold the key")]
    KeyNotValid,
    /// An address does not belong to the host, or the key does not match the protocol (422).
    #[error("an address does not belong to the site, or the key does not match")]
    NotOfHost,
    /// Too many submissions (429), seen as possible spam.
    #[error("too many submissions; try again later")]
    RateLimited,
    /// IndexNow refused the request (400 or another status).
    #[error("refused: {0}")]
    Rejected(String),
    /// No answer arrived.
    #[error("cannot reach IndexNow: {0}")]
    Transport(String),
}

/// What a submission did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submitted {
    /// Addresses sent.
    pub sent: usize,
    /// Requests made (one per host and per [`MAX_URLS`] addresses).
    pub requests: usize,
    /// At least one answer said the key is still being checked (202).
    pub pending: bool,
}

/// A new key: 32 random hexadecimal characters.
///
/// # Errors
/// [`IndexNowError::Invalid`] when the system has no randomness to give.
pub fn new_key() -> Result<String, IndexNowError> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| IndexNowError::Invalid(format!("no random key: {error}")))?;
    let mut key = String::with_capacity(32);
    for byte in bytes {
        let _ = write!(key, "{byte:02x}");
    }
    Ok(key)
}

/// Whether a key has the form IndexNow takes: 8–128 letters, digits or dashes.
pub fn valid_key(key: &str) -> bool {
    (KEY_LENGTH.0..=KEY_LENGTH.1).contains(&key.len())
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// Where a host serves its key: `https://{host}/{key}.txt`.
pub fn key_location(host: &str, key: &str) -> String {
    format!("https://{host}/{key}.txt")
}

/// The host of an address, lowercase, when it is an http(s) address.
fn host_of(address: &str) -> Option<String> {
    let url = url::Url::parse(address.trim()).ok()?;
    matches!(url.scheme(), "http" | "https")
        .then(|| url.host_str().map(str::to_ascii_lowercase))
        .flatten()
}

/// The addresses of `domain` and its subdomains grouped by host, without repeats, and those
/// left out (another site, or not an http(s) address).
pub fn by_host(domain: &str, addresses: &[String]) -> (BTreeMap<String, Vec<String>>, Vec<String>) {
    let domain = domain
        .trim()
        .trim_start_matches("www.")
        .to_ascii_lowercase();
    let mut hosts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut refused = Vec::new();
    for address in addresses {
        let address = address.trim();
        if address.is_empty() {
            continue;
        }
        match host_of(address) {
            Some(host) if host == domain || host.ends_with(&format!(".{domain}")) => {
                let urls = hosts.entry(host).or_default();
                if !urls.iter().any(|kept| kept == address) {
                    urls.push(address.to_owned());
                }
            }
            _ => refused.push(address.to_owned()),
        }
    }
    (hosts, refused)
}

/// Tells IndexNow that `urls` of `host` changed, with the key served at the host's root.
///
/// # Errors
/// [`IndexNowError`] for an invalid key, nothing to send, or what IndexNow answers.
pub fn submit(
    transport: &dyn HttpTransport,
    host: &str,
    key: &str,
    urls: &[String],
) -> Result<Submitted, IndexNowError> {
    if !valid_key(key) {
        return Err(IndexNowError::Invalid(
            "the key is 8–128 letters, digits or dashes".to_owned(),
        ));
    }
    if urls.is_empty() {
        return Err(IndexNowError::Invalid("no address to send".to_owned()));
    }
    let mut submitted = Submitted {
        sent: 0,
        requests: 0,
        pending: false,
    };
    for chunk in urls.chunks(MAX_URLS) {
        let body = json!({
            "host": host,
            "key": key,
            "keyLocation": key_location(host, key),
            "urlList": chunk,
        });
        let request = HttpRequest::post(ENDPOINT, body.to_string().into_bytes())
            .header("Content-Type", "application/json; charset=utf-8");
        let response = transport
            .send(&request)
            .map_err(|error| IndexNowError::Transport(error.to_string()))?;
        match response.status {
            200 => {}
            202 => submitted.pending = true,
            403 => return Err(IndexNowError::KeyNotValid),
            422 => return Err(IndexNowError::NotOfHost),
            429 => return Err(IndexNowError::RateLimited),
            400 => return Err(IndexNowError::Rejected("invalid format".to_owned())),
            status => {
                let text: String = response.text().chars().take(200).collect();
                return Err(IndexNowError::Rejected(format!("HTTP {status}: {text}")));
            }
        }
        submitted.sent += chunk.len();
        submitted.requests += 1;
    }
    Ok(submitted)
}

/// What the site serves at its key's address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum KeyFile {
    /// The file holds the key.
    Found,
    /// The file answers but holds something else.
    Wrong,
    /// The file is missing (its status code, or none when the site did not answer).
    Missing {
        /// The status the site answered with.
        status: Option<u16>,
    },
}

/// What a key file's answer says: its status (none when the site did not answer) and body.
pub fn key_file_of(status: Option<u16>, body: &str, key: &str) -> KeyFile {
    match status {
        Some(200..=299) if body.trim().trim_start_matches('\u{feff}').trim() == key => {
            KeyFile::Found
        }
        Some(200..=299) => KeyFile::Wrong,
        status => KeyFile::Missing { status },
    }
}

/// Reads `https://{host}/{key}.txt` and says whether it holds the key.
pub fn check_key_file(transport: &dyn HttpTransport, host: &str, key: &str) -> KeyFile {
    let request = HttpRequest::get(key_location(host, key));
    match transport.send(&request) {
        Ok(response) => key_file_of(Some(response.status), &response.text(), key),
        Err(_) => key_file_of(None, "", key),
    }
}

#[cfg(test)]
mod tests {
    use octopuson_core::http::testing::FakeTransport;
    use serde_json::Value;

    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn keys_are_long_hexadecimal_and_checked() {
        let key = new_key().unwrap();
        assert_eq!(key.len(), 32);
        assert!(valid_key(&key));
        assert_ne!(key, new_key().unwrap());
        assert!(valid_key("abcd-EFGH-1234"));
        for invalid in ["short", "has space here", "under_score1", &"a".repeat(129)] {
            assert!(!valid_key(invalid), "{invalid}");
        }
        assert_eq!(
            key_location("www.example.com", KEY),
            format!("https://www.example.com/{KEY}.txt")
        );
    }

    #[test]
    fn addresses_are_grouped_by_host_of_the_site() {
        let addresses: Vec<String> = [
            "https://www.example.com/a",
            "https://www.example.com/a",
            "http://example.com/b",
            "https://blog.example.com/c",
            "https://other.com/d",
            "ftp://example.com/e",
            "not an address",
            "",
        ]
        .map(str::to_owned)
        .to_vec();
        let (hosts, refused) = by_host("www.Example.com", &addresses);
        assert_eq!(hosts.len(), 3);
        assert_eq!(
            hosts["www.example.com"],
            vec!["https://www.example.com/a".to_owned()]
        );
        assert_eq!(
            hosts["example.com"],
            vec!["http://example.com/b".to_owned()]
        );
        assert_eq!(
            refused,
            vec![
                "https://other.com/d",
                "ftp://example.com/e",
                "not an address"
            ]
        );
    }

    #[test]
    fn submissions_post_the_key_and_its_location_in_batches() {
        let transport = FakeTransport::new().reply(200, "").reply(202, "");
        let urls: Vec<String> = (0..MAX_URLS + 5)
            .map(|index| format!("https://example.com/p/{index}"))
            .collect();
        let submitted = submit(&transport, "example.com", KEY, &urls).unwrap();
        assert_eq!(
            submitted,
            Submitted {
                sent: MAX_URLS + 5,
                requests: 2,
                pending: true
            }
        );
        let request = &transport.requests()[0];
        assert_eq!(request.url, ENDPOINT);
        let body: Value = serde_json::from_slice(request.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["host"], "example.com");
        assert_eq!(body["key"], KEY);
        assert_eq!(
            body["keyLocation"],
            format!("https://example.com/{KEY}.txt")
        );
        assert_eq!(body["urlList"].as_array().unwrap().len(), MAX_URLS);
        let second: Value =
            serde_json::from_slice(transport.requests()[1].body.as_deref().unwrap()).unwrap();
        assert_eq!(second["urlList"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn refusals_say_why() {
        let urls = vec!["https://example.com/".to_owned()];
        for (status, expected) in [
            (403, IndexNowError::KeyNotValid),
            (422, IndexNowError::NotOfHost),
            (429, IndexNowError::RateLimited),
            (400, IndexNowError::Rejected("invalid format".to_owned())),
        ] {
            let transport = FakeTransport::new().reply(status, "");
            assert_eq!(
                submit(&transport, "example.com", KEY, &urls).unwrap_err(),
                expected
            );
        }
        let transport = FakeTransport::new();
        assert!(matches!(
            submit(&transport, "example.com", "bad key", &urls),
            Err(IndexNowError::Invalid(_))
        ));
        assert!(matches!(
            submit(&transport, "example.com", KEY, &[]),
            Err(IndexNowError::Invalid(_))
        ));
        assert_eq!(transport.requests().len(), 0);
    }

    #[test]
    fn the_key_file_is_read_from_the_site() {
        let transport = FakeTransport::new()
            .reply(200, format!("{KEY}\n"))
            .reply(200, "something else")
            .reply(404, "not found");
        assert_eq!(
            check_key_file(&transport, "example.com", KEY),
            KeyFile::Found
        );
        assert_eq!(
            check_key_file(&transport, "example.com", KEY),
            KeyFile::Wrong
        );
        assert_eq!(
            check_key_file(&transport, "example.com", KEY),
            KeyFile::Missing { status: Some(404) }
        );
        assert_eq!(
            transport.requests()[0].url,
            format!("https://example.com/{KEY}.txt")
        );
    }
}
