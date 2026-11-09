//! Who an assistant is: one that registered itself here (RFC 7591), or one whose client id is
//! the https address of its own description (a client ID metadata document), read and kept
//! for an hour.
//!
//! An assistant may be sent back to an https address, to this computer's loopback address on
//! any port (RFC 8252), or to a program's own scheme (`cursor://…`). Nothing else.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use octopuson_core::http::{HttpRequest, HttpTransport};
use serde::Deserialize;
use serde_json::{Value, json};

use super::store::Client;
use crate::store::session_hash;
use crate::{AppState, random_token};

/// Redirect addresses one assistant may give.
const MAX_REDIRECTS: usize = 10;

/// Longest redirect address.
const MAX_URI: usize = 2_000;

/// Longest name shown on the consent page.
const MAX_NAME: usize = 80;

/// Registered assistants at most; registering waits for old ones to be tidied away.
pub const MAX_CLIENTS: usize = 10_000;

/// Largest description read from an assistant's address.
const MAX_DOCUMENT: usize = 16 * 1024;

/// How long a description is kept before it is read again.
const DOCUMENT_TTL: Duration = Duration::from_secs(3600);

/// Descriptions kept at most.
const MAX_DOCUMENTS: usize = 1_000;

/// Time limit of reading a description.
pub const DOCUMENT_TIMEOUT: Duration = Duration::from_secs(5);

/// Schemes no program may claim as its own.
const FORBIDDEN_SCHEMES: [&str; 12] = [
    "about",
    "blob",
    "chrome",
    "data",
    "file",
    "ftp",
    "javascript",
    "mailto",
    "tel",
    "vbscript",
    "ws",
    "wss",
];

/// Where a redirect address sends the browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Return {
    /// A web site, by its host.
    Web(String),
    /// A program on this computer listening on the loopback address.
    Loopback,
    /// A program on this computer, by its own scheme.
    App(String),
}

impl Return {
    /// What the consent page names.
    pub fn shown(&self) -> String {
        match self {
            Self::Web(host) => host.clone(),
            Self::Loopback => "localhost".to_owned(),
            Self::App(scheme) => format!("{scheme}://"),
        }
    }
}

/// Where `uri` sends the browser, when it is an address an assistant may register.
pub fn return_of(uri: &str) -> Option<Return> {
    if uri.len() > MAX_URI || uri.contains(['\r', '\n', ' ']) {
        return None;
    }
    let url = url::Url::parse(uri).ok()?;
    if url.fragment().is_some() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    match url.scheme() {
        "https" => url.host_str().map(|host| Return::Web(host.to_owned())),
        "http" => match url.host_str() {
            Some("localhost" | "127.0.0.1" | "[::1]") => Some(Return::Loopback),
            _ => None,
        },
        scheme if FORBIDDEN_SCHEMES.contains(&scheme) => None,
        scheme => Some(Return::App(scheme.to_owned())),
    }
}

/// Whether `given` is one of `registered`. A loopback address matches on any port, since a
/// program picks a free one each time (RFC 8252, 7.3); everything else must match exactly.
pub fn redirect_matches(registered: &[String], given: &str) -> bool {
    let loopback = |uri: &str| {
        url::Url::parse(uri)
            .ok()
            .filter(|url| url.scheme() == "http" && return_of(uri) == Some(Return::Loopback))
            .map(|mut url| {
                let _ = url.set_port(None);
                url.to_string()
            })
    };
    registered.iter().any(|uri| uri == given)
        || loopback(given).is_some_and(|given| {
            registered
                .iter()
                .any(|uri| loopback(uri).as_deref() == Some(&given))
        })
}

/// A name for the consent page: one line, at most [`MAX_NAME`] characters.
fn clean_name(name: Option<&str>) -> Option<String> {
    let name = name?
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!name.is_empty()).then(|| name.chars().take(MAX_NAME).collect())
}

/// A registration refused, as RFC 7591 words it.
pub type Refusal = (StatusCode, &'static str, String);

fn invalid(error: &'static str, description: impl Into<String>) -> Refusal {
    (StatusCode::BAD_REQUEST, error, description.into())
}

/// Checks a list of redirect addresses.
fn checked_redirects(uris: Option<&Vec<String>>) -> Result<Vec<String>, Refusal> {
    let uris = uris.filter(|uris| !uris.is_empty()).ok_or_else(|| {
        invalid(
            "invalid_redirect_uri",
            "redirect_uris: give at least one address",
        )
    })?;
    if uris.len() > MAX_REDIRECTS {
        return Err(invalid(
            "invalid_redirect_uri",
            format!("redirect_uris: at most {MAX_REDIRECTS}"),
        ));
    }
    for uri in uris {
        if return_of(uri).is_none() {
            return Err(invalid(
                "invalid_redirect_uri",
                format!("{uri}: an https address, http://localhost or a program's own scheme"),
            ));
        }
    }
    Ok(uris.clone())
}

#[derive(Debug, Deserialize)]
struct Registration {
    redirect_uris: Option<Vec<String>>,
    client_name: Option<String>,
    client_uri: Option<String>,
    token_endpoint_auth_method: Option<String>,
}

/// Registers an assistant from its RFC 7591 request; the answer to send back.
///
/// # Errors
/// A refusal with its RFC 7591 error code.
pub fn register(state: &AppState, body: &[u8], now: i64) -> Result<Value, Refusal> {
    let request: Registration = serde_json::from_slice(body)
        .map_err(|error| invalid("invalid_client_metadata", format!("not JSON: {error}")))?;
    let redirect_uris = checked_redirects(request.redirect_uris.as_ref())?;
    let method = request
        .token_endpoint_auth_method
        .as_deref()
        .unwrap_or("client_secret_basic");
    if !matches!(
        method,
        "none" | "client_secret_basic" | "client_secret_post"
    ) {
        return Err(invalid(
            "invalid_client_metadata",
            "token_endpoint_auth_method: none, client_secret_basic or client_secret_post",
        ));
    }
    let uri = request
        .client_uri
        .filter(|uri| uri.len() <= MAX_URI && uri.starts_with("https://"));
    let name = clean_name(request.client_name.as_deref()).unwrap_or_else(|| {
        return_of(&redirect_uris[0]).map_or_else(|| "?".to_owned(), |to| to.shown())
    });
    let failed = |error: crate::store::StoreError| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "server_error",
            error.to_string(),
        )
    };
    if state.store.oauth_client_count().map_err(failed)? >= MAX_CLIENTS {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "temporarily_unavailable",
            "too many registrations; try again tomorrow".to_owned(),
        ));
    }
    let id = format!("opc_{}", random_token(16));
    let secret = (method != "none").then(|| format!("ops_{}", random_token(32)));
    if id.len() < 10 || secret.as_ref().is_some_and(|secret| secret.len() < 10) {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "server_error",
            "no randomness available".to_owned(),
        ));
    }
    let client = Client {
        id: id.clone(),
        secret_hash: secret.as_deref().map(session_hash),
        name: name.clone(),
        uri: uri.clone(),
        redirect_uris: redirect_uris.clone(),
        auth_method: method.to_owned(),
        created_at: now,
    };
    state.store.add_oauth_client(&client).map_err(failed)?;
    let mut answer = json!({
        "client_id": id,
        "client_id_issued_at": now,
        "client_name": name,
        "redirect_uris": redirect_uris,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": method,
        "scope": super::SCOPE,
    });
    if let Some(uri) = uri {
        answer["client_uri"] = json!(uri);
    }
    if let Some(secret) = secret {
        answer["client_secret"] = json!(secret);
        answer["client_secret_expires_at"] = json!(0);
    }
    Ok(answer)
}

/// An assistant as the consent page and the token endpoint know it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    /// Its client id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Where it may be sent back.
    pub redirect_uris: Vec<String>,
    /// SHA-256 of its secret, for a confidential client.
    pub secret_hash: Option<String>,
    /// The host of its description's address, which vouches for it.
    pub verified_host: Option<String>,
}

impl From<Client> for Known {
    fn from(client: Client) -> Self {
        Self {
            id: client.id,
            name: client.name,
            redirect_uris: client.redirect_uris,
            secret_hash: client.secret_hash,
            verified_host: None,
        }
    }
}

/// Whether a client id is the address of a description.
pub fn is_document(id: &str) -> bool {
    id.starts_with("https://")
}

/// Descriptions read from assistants' addresses, kept for an hour.
pub struct Documents {
    transport: Arc<dyn HttpTransport>,
    kept: Mutex<HashMap<String, (Known, Instant)>>,
}

impl std::fmt::Debug for Documents {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Documents").finish_non_exhaustive()
    }
}

#[derive(Debug, Deserialize)]
struct Document {
    client_id: Option<String>,
    client_name: Option<String>,
    redirect_uris: Option<Vec<String>>,
    token_endpoint_auth_method: Option<String>,
}

impl Documents {
    /// Reads descriptions through `transport` (public addresses only in production).
    pub fn new(transport: Arc<dyn HttpTransport>) -> Self {
        Self {
            transport,
            kept: Mutex::new(HashMap::new()),
        }
    }

    /// The assistant described at `id`.
    ///
    /// # Errors
    /// Why the description cannot be used.
    pub fn read(&self, id: &str) -> Result<Known, String> {
        if let Some((known, at)) = self
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            && at.elapsed() < DOCUMENT_TTL
        {
            return Ok(known.clone());
        }
        let url = url::Url::parse(id).map_err(|error| format!("{id}: {error}"))?;
        let host = match url.host() {
            Some(url::Host::Domain(host)) if host.contains('.') => host.to_owned(),
            _ => return Err(format!("{id}: the address must name a public host")),
        };
        if url.scheme() != "https"
            || url.path() == "/"
            || url.fragment().is_some()
            || !url.username().is_empty()
            || id.len() > MAX_URI
        {
            return Err(format!("{id}: an https address with a path"));
        }
        let request = HttpRequest {
            timeout: Some(DOCUMENT_TIMEOUT),
            ..HttpRequest::get(id).header("accept", "application/json")
        };
        let response = self
            .transport
            .send(&request)
            .map_err(|error| format!("{host}: {error}"))?;
        if response.status != 200 {
            return Err(format!("{host}: answered {}", response.status));
        }
        if response.body.len() > MAX_DOCUMENT {
            return Err(format!("{host}: the description is too large"));
        }
        let document: Document = serde_json::from_slice(&response.body)
            .map_err(|error| format!("{host}: not a client description: {error}"))?;
        if document.client_id.as_deref() != Some(id) {
            return Err(format!("{host}: its client_id is not its own address"));
        }
        if document
            .token_endpoint_auth_method
            .as_deref()
            .is_some_and(|method| method != "none")
        {
            return Err(format!(
                "{host}: only token_endpoint_auth_method \"none\" is supported"
            ));
        }
        let redirect_uris = checked_redirects(document.redirect_uris.as_ref())
            .map_err(|(_, _, description)| format!("{host}: {description}"))?;
        let name = clean_name(document.client_name.as_deref())
            .ok_or_else(|| format!("{host}: the description has no client_name"))?;
        let known = Known {
            id: id.to_owned(),
            name,
            redirect_uris,
            secret_hash: None,
            verified_host: Some(host),
        };
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|_, (_, at)| at.elapsed() < DOCUMENT_TTL);
        if kept.len() >= MAX_DOCUMENTS {
            kept.clear();
        }
        kept.insert(id.to_owned(), (known.clone(), Instant::now()));
        Ok(known)
    }
}

/// The assistant of a client id: registered here, or described at its address.
///
/// # Errors
/// Why it is not known (a message for the consent page).
pub fn find(state: &AppState, id: &str) -> Result<Known, String> {
    if is_document(id) {
        return state.documents.read(id);
    }
    match state.store.oauth_client(id) {
        Ok(Some(client)) => Ok(client.into()),
        Ok(None) => Err(String::new()),
        Err(error) => Err(error.to_string()),
    }
}
