//! Signing in from an AI assistant: the server is its own OAuth 2.1 authorization server for
//! `/mcp`, as the MCP authorization spec (2025-11-25) describes.
//!
//! - **Discovery.** `/.well-known/oauth-protected-resource[/mcp]` names this server as the
//!   authorization server of `/mcp`; `/.well-known/oauth-authorization-server` lists the
//!   endpoints below. A `401` from `/mcp` points at the first.
//! - **Who the assistant is.** It registers itself at `/oauth/register` (RFC 7591), or its
//!   client id is the https address of its own description ([`clients`]).
//! - **Consent.** `/oauth/authorize` sends a visitor who is not signed in through the usual
//!   sign-in with the OctopusOn SEO account, then shows [`page::consent`] every time. Only
//!   "Allow" there makes a one-time code (PKCE S256 required), sent back to an address the
//!   assistant registered; "Cancel" sends back `access_denied`. A request that is wrong before
//!   that gets a page of its own, so nobody can use the endpoint to send browsers elsewhere.
//! - **Tokens.** `/oauth/token` swaps the code for an access token (`opa_`, an hour) and a
//!   refresh token (`opr_`, 30 days, new at every use; one used twice ends the connection).
//!   Tokens are for `/mcp` only (RFC 8707) and work while the account is signed in to
//!   OctopusOn SEO on the server, like personal access tokens. `/oauth/revoke` (RFC 7009)
//!   and Settings → AI assistants end a connection.

pub mod clients;
pub mod page;
pub mod store;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use self::clients::{Known, Return};
use self::store::{NewGrant, Rotation, Tokens};
use crate::auth::{account_usable, csrf_matches};
use crate::config::Config;
use crate::store::session_hash;
use crate::{AppState, api, random_token, unix_now};

/// The one scope: the MCP tools, as a personal access token allows them.
pub const SCOPE: &str = "mcp";

/// How an access token starts.
pub const ACCESS_PREFIX: &str = "opa_";

/// How a refresh token starts.
const REFRESH_PREFIX: &str = "opr_";

/// Seconds an access token works.
pub const ACCESS_SECONDS: i64 = 3600;

/// Seconds a refresh token works.
pub const REFRESH_SECONDS: i64 = 30 * 24 * 3600;

/// How long the consent page waits for a choice.
const REQUEST_TTL: Duration = Duration::from_secs(600);

/// How long a code waits to be swapped.
const CODE_TTL: Duration = Duration::from_secs(300);

/// Consent pages and codes waiting at most (the oldest go first).
const MAX_WAITING: usize = 10_000;

/// Registrations a minute from one address, and from everyone.
const REGISTRATIONS_PER_ADDRESS: usize = 5;
const REGISTRATIONS_PER_MINUTE: usize = 30;

/// A consent page waiting for the visitor's choice.
#[derive(Debug, Clone)]
struct Waiting {
    user_id: String,
    client: Known,
    redirect_uri: String,
    challenge: String,
    state: Option<String>,
    resource: String,
    created: Instant,
}

/// A code waiting to be swapped for tokens.
#[derive(Debug, Clone)]
struct Code {
    user_id: String,
    /// The workspace the connection works in when not the account's own.
    workspace_id: Option<String>,
    client: Known,
    redirect_uri: String,
    challenge: String,
    resource: String,
    created: Instant,
}

/// Sign-ins of assistants in progress, in memory: a restart only makes the assistant start
/// again.
#[derive(Debug, Default)]
pub struct Flows {
    waiting: Mutex<HashMap<String, Waiting>>,
    codes: Mutex<HashMap<String, Code>>,
    /// Codes already swapped, with the connection they made: one coming back ends it.
    spent: Mutex<HashMap<String, (String, Instant)>>,
    registrations: Mutex<Vec<(Instant, String)>>,
}

/// Keeps `value` under `key`, dropping entries older than `ttl` and the oldest past the cap.
fn keep<T>(
    map: &Mutex<HashMap<String, T>>,
    key: String,
    value: T,
    ttl: Duration,
    created: impl Fn(&T) -> Instant,
) {
    let mut map = map.lock().unwrap_or_else(PoisonError::into_inner);
    map.retain(|_, entry| created(entry).elapsed() < ttl);
    if map.len() >= MAX_WAITING
        && let Some(oldest) = map
            .iter()
            .min_by_key(|(_, entry)| created(entry))
            .map(|(key, _)| key.clone())
    {
        map.remove(&oldest);
    }
    map.insert(key, value);
}

impl Flows {
    /// Whether `address` may register an assistant now (and notes that it did).
    fn may_register(&self, address: &str) -> bool {
        let mut seen = self
            .registrations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        seen.retain(|(at, _)| at.elapsed() < Duration::from_secs(60));
        let mine = seen.iter().filter(|(_, from)| from == address).count();
        if mine >= REGISTRATIONS_PER_ADDRESS || seen.len() >= REGISTRATIONS_PER_MINUTE {
            return false;
        }
        seen.push((Instant::now(), address.to_owned()));
        true
    }

    fn take_waiting(&self, id: &str) -> Option<Waiting> {
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id)
            .filter(|waiting| waiting.created.elapsed() < REQUEST_TTL)
    }

    fn take_code(&self, hash: &str) -> Option<Code> {
        self.codes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(hash)
            .filter(|code| code.created.elapsed() < CODE_TTL)
    }

    fn spend(&self, hash: String, grant_id: String) {
        keep(
            &self.spent,
            hash,
            (grant_id, Instant::now()),
            REQUEST_TTL,
            |(_, at)| *at,
        );
    }

    fn spent(&self, hash: &str) -> Option<String> {
        self.spent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(hash)
            .map(|(grant, _)| grant.clone())
    }
}

/// The address of `/mcp`, which tokens are for.
pub fn resource_url(config: &Config) -> String {
    format!("{}/mcp", config.public_url)
}

/// Whether an assistant named this server's `/mcp` (or the server itself) as the resource.
fn resource_ok(config: &Config, given: &str) -> bool {
    let given = given.trim_end_matches('/');
    given == resource_url(config) || given == config.public_url
}

/// The `WWW-Authenticate` value of a `401` from `/mcp`: where to find out how to sign in.
pub fn challenge(config: &Config, error: Option<&str>) -> HeaderValue {
    let error = error.map_or_else(String::new, |error| format!(", error=\"{error}\""));
    HeaderValue::from_str(&format!(
        "Bearer realm=\"octopuson-platform\", resource_metadata=\"{}/.well-known/oauth-protected-resource/mcp\", scope=\"{SCOPE}\"{error}",
        config.public_url
    ))
    .unwrap_or_else(|_| HeaderValue::from_static("Bearer realm=\"octopuson-platform\""))
}

/// The account of a valid access token for `/mcp`, and the workspace it works in (`None`:
/// the account's own).
pub(crate) fn bearer_user(state: &AppState, token: &str) -> Option<(String, Option<String>)> {
    let bearer = state.store.oauth_bearer(token, unix_now()).ok().flatten()?;
    resource_ok(&state.config, &bearer.resource).then_some((bearer.user_id, bearer.workspace_id))
}

/// Lets pages and programs on any site read the answer: these endpoints take no cookies.
fn open_to_all(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("authorization, content-type, mcp-protocol-version"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("86400"),
    );
    response
}

fn json_answer(status: StatusCode, body: &Value) -> Response {
    open_to_all(
        (
            status,
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store"),
                (header::PRAGMA, "no-cache"),
            ],
            body.to_string(),
        )
            .into_response(),
    )
}

/// An OAuth error answer.
fn oauth_error(status: StatusCode, error: &str, description: &str) -> Response {
    json_answer(
        status,
        &json!({ "error": error, "error_description": description }),
    )
}

/// Answers a browser's preflight for the open endpoints.
pub(crate) async fn preflight() -> Response {
    open_to_all(StatusCode::NO_CONTENT.into_response())
}

/// RFC 9728: who signs people in for `/mcp`.
pub(crate) async fn resource_metadata(State(state): State<Arc<AppState>>) -> Response {
    let config = &state.config;
    json_answer(
        StatusCode::OK,
        &json!({
            "resource": resource_url(config),
            "authorization_servers": [config.public_url],
            "scopes_supported": [SCOPE],
            "bearer_methods_supported": ["header"],
            "resource_name": "OctopusOn GEO-SEO Platform",
        }),
    )
}

/// RFC 8414: the endpoints of this authorization server.
pub(crate) async fn server_metadata(State(state): State<Arc<AppState>>) -> Response {
    let base = &state.config.public_url;
    let methods = ["none", "client_secret_basic", "client_secret_post"];
    json_answer(
        StatusCode::OK,
        &json!({
            "issuer": base,
            "authorization_endpoint": format!("{base}/oauth/authorize"),
            "token_endpoint": format!("{base}/oauth/token"),
            "registration_endpoint": format!("{base}/oauth/register"),
            "revocation_endpoint": format!("{base}/oauth/revoke"),
            "scopes_supported": [SCOPE],
            "response_types_supported": ["code"],
            "response_modes_supported": ["query"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "token_endpoint_auth_methods_supported": methods,
            "revocation_endpoint_auth_methods_supported": methods,
            "code_challenge_methods_supported": ["S256"],
            "client_id_metadata_document_supported": true,
            "authorization_response_iss_parameter_supported": true,
        }),
    )
}

/// The visitor's address as nginx passes it on.
fn address_of(headers: &HeaderMap) -> String {
    headers
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("local")
        .to_owned()
}

/// RFC 7591: an assistant registers itself.
pub(crate) async fn register(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !state.flows.may_register(&address_of(&headers)) {
        return oauth_error(
            StatusCode::TOO_MANY_REQUESTS,
            "temporarily_unavailable",
            "too many registrations; wait a minute",
        );
    }
    let worker = Arc::clone(&state);
    let registered =
        tokio::task::spawn_blocking(move || clients::register(&worker, &body, unix_now())).await;
    match registered {
        Ok(Ok(answer)) => json_answer(StatusCode::CREATED, &answer),
        Ok(Err((status, error, description))) => oauth_error(status, error, &description),
        Err(error) => oauth_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "server_error",
            &error.to_string(),
        ),
    }
}

fn see_other(location: &str) -> Response {
    let mut response = StatusCode::SEE_OTHER.into_response();
    match HeaderValue::from_str(location) {
        Ok(value) => {
            response.headers_mut().insert(header::LOCATION, value);
            response
        }
        Err(_) => StatusCode::BAD_REQUEST.into_response(),
    }
}

/// The assistant's return address with `pairs` (and `iss`, RFC 9207) added.
fn back_to(config: &Config, redirect_uri: &str, pairs: &[(&str, &str)]) -> Response {
    let Ok(mut url) = url::Url::parse(redirect_uri) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in pairs {
            query.append_pair(key, value);
        }
        query.append_pair("iss", &config.public_url);
    }
    see_other(url.as_str())
}

/// The return address with an error, as RFC 6749 4.1.2.1 sends it.
fn refuse_back(
    config: &Config,
    redirect_uri: &str,
    state: Option<&str>,
    error: &str,
    description: &str,
) -> Response {
    let mut pairs = vec![("error", error), ("error_description", description)];
    if let Some(state) = state {
        pairs.push(("state", state));
    }
    back_to(config, redirect_uri, &pairs)
}

/// Whether `text` is a PKCE verifier or S256 challenge (RFC 7636: 43–128 unreserved
/// characters).
fn pkce_shaped(text: &str) -> bool {
    (43..=128).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}

/// The S256 challenge of a verifier.
fn challenge_of(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct AuthorizeQuery {
    response_type: Option<String>,
    client_id: Option<String>,
    redirect_uri: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    state: Option<String>,
    resource: Option<String>,
}

/// Starts an assistant's sign-in: checks the request, signs the visitor in if needed, and
/// shows the consent page.
#[allow(clippy::too_many_lines)] // every check before the consent page, in order
pub(crate) async fn authorize(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    uri: Uri,
    Query(query): Query<AuthorizeQuery>,
) -> Response {
    let texts = page::texts_for(&headers);
    let Some(client_id) = query.client_id.clone() else {
        return page::failed(texts, StatusCode::BAD_REQUEST, texts.unknown, "");
    };
    let worker = Arc::clone(&state);
    let asked = client_id.clone();
    let found = tokio::task::spawn_blocking(move || {
        let found = clients::find(&worker, &asked);
        if found.is_ok() && !clients::is_document(&asked) {
            let _ = worker.store.touch_oauth_client(&asked, unix_now());
        }
        let session = api::signed_in(&worker, &headers);
        let memberships = session
            .as_ref()
            .and_then(|session| worker.store.memberships(&session.user_id).ok())
            .unwrap_or_default();
        (found, session, memberships)
    })
    .await;
    let Ok((found, session, memberships)) = found else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let client = match found {
        Ok(client) => client,
        Err(reason) if clients::is_document(&client_id) => {
            return page::failed(texts, StatusCode::BAD_REQUEST, texts.document, &reason);
        }
        Err(_) => return page::failed(texts, StatusCode::BAD_REQUEST, texts.unknown, ""),
    };
    // Until the return address is known to be the assistant's, nothing is sent there.
    let redirect_uri = match (&query.redirect_uri, client.redirect_uris.as_slice()) {
        (Some(uri), _) => uri.clone(),
        (None, [only]) => only.clone(),
        (None, _) => {
            return page::failed(texts, StatusCode::BAD_REQUEST, texts.bad_redirect, "");
        }
    };
    if !clients::redirect_matches(&client.redirect_uris, &redirect_uri) {
        return page::failed(texts, StatusCode::BAD_REQUEST, texts.bad_redirect, "");
    }
    // Anyone can register a return address, so a request that is wrong before the visitor
    // chose anything is answered here, never by sending the browser on (RFC 9700 4.11.2).
    let config = &state.config;
    let challenge = query.code_challenge.clone().unwrap_or_default();
    let mistake = if query.response_type.as_deref() != Some("code") {
        Some("unsupported_response_type: response_type must be code")
    } else if query.code_challenge_method.as_deref() != Some("S256") || !pkce_shaped(&challenge) {
        Some("invalid_request: PKCE with code_challenge_method S256 is required")
    } else if query
        .resource
        .as_deref()
        .is_some_and(|resource| !resource_ok(config, resource))
    {
        Some("invalid_target: this server signs in for its own /mcp only")
    } else {
        None
    };
    if let Some(mistake) = mistake {
        return page::failed(texts, StatusCode::BAD_REQUEST, texts.invalid, mistake);
    }
    let Some(session) = session else {
        let login = if config.dev_login {
            "/auth/dev"
        } else {
            "/auth/login"
        };
        let next = uri
            .path_and_query()
            .map_or("/oauth/authorize", |path| path.as_str());
        let next: String = url::form_urlencoded::byte_serialize(next.as_bytes()).collect();
        return see_other(&format!("{login}?next={next}"));
    };
    let id = random_token(24);
    if id.is_empty() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let returns = clients::return_of(&redirect_uri);
    let returns_to = match &returns {
        Some(Return::Web(host)) => Some(host.clone()),
        _ => None,
    };
    let local = returns.as_ref().map(Return::shown).unwrap_or_default();
    // With teams, the visitor chooses the workspace the assistant works in.
    let team_texts = crate::teams::page::texts_of(texts.lang());
    let mut workspaces = vec![(session.user_id.clone(), texts.own_workspace.to_owned())];
    workspaces.extend(memberships.iter().map(|membership| {
        (
            membership.id.clone(),
            format!(
                "{} · {}",
                team_texts.team(
                    membership.name.as_deref(),
                    membership.owner_email.as_deref()
                ),
                team_texts.role(membership.role)
            ),
        )
    }));
    let shown = page::consent(
        texts,
        &page::Consent {
            name: &client.name,
            verified_host: client.verified_host.as_deref(),
            returns_to: returns_to.as_deref(),
            local: &local,
            email: session.email.as_deref(),
            request: &id,
            csrf: &session.csrf,
            workspaces: &workspaces,
        },
    );
    keep(
        &state.flows.waiting,
        id,
        Waiting {
            user_id: session.user_id,
            client,
            redirect_uri,
            challenge,
            state: query.state,
            resource: resource_url(config),
            created: Instant::now(),
        },
        REQUEST_TTL,
        |waiting| waiting.created,
    );
    shown
}

fn form_of(body: &[u8]) -> HashMap<String, String> {
    url::form_urlencoded::parse(body).into_owned().collect()
}

/// The visitor's choice on the consent page.
pub(crate) async fn decide(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let texts = page::texts_for(&headers);
    let form = form_of(&body);
    let worker = Arc::clone(&state);
    let session = tokio::task::spawn_blocking(move || api::signed_in(&worker, &headers))
        .await
        .ok()
        .flatten();
    let Some(session) = session else {
        return page::failed(texts, StatusCode::UNAUTHORIZED, texts.signed_out, "");
    };
    if !csrf_matches(&session, form.get("csrf").map(String::as_str)) {
        return page::failed(texts, StatusCode::FORBIDDEN, texts.expired, "");
    }
    let waiting = form
        .get("request")
        .and_then(|id| state.flows.take_waiting(id))
        .filter(|waiting| waiting.user_id == session.user_id);
    let Some(waiting) = waiting else {
        return page::failed(texts, StatusCode::BAD_REQUEST, texts.expired, "");
    };
    let config = &state.config;
    if form.get("decision").map(String::as_str) != Some("allow") {
        return refuse_back(
            config,
            &waiting.redirect_uri,
            waiting.state.as_deref(),
            "access_denied",
            "the account owner did not allow the connection",
        );
    }
    let workspace_id = form
        .get("workspace")
        .filter(|workspace| **workspace != session.user_id)
        .cloned();
    if let Some(workspace) = &workspace_id
        && crate::teams::access_to(&state, &session.user_id, workspace).is_none()
    {
        return page::failed(texts, StatusCode::FORBIDDEN, texts.expired, "");
    }
    let code = random_token(32);
    if code.is_empty() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    keep(
        &state.flows.codes,
        session_hash(&code),
        Code {
            user_id: waiting.user_id,
            workspace_id,
            client: waiting.client,
            redirect_uri: waiting.redirect_uri.clone(),
            challenge: waiting.challenge,
            resource: waiting.resource,
            created: Instant::now(),
        },
        CODE_TTL,
        |code| code.created,
    );
    let mut pairs = vec![("code", code.as_str())];
    if let Some(state) = waiting.state.as_deref() {
        pairs.push(("state", state));
    }
    back_to(config, &waiting.redirect_uri, &pairs)
}

/// `%XX` and `+` decoded, as `application/x-www-form-urlencoded` (RFC 6749 2.3.1).
fn form_decoded(text: &str) -> String {
    url::form_urlencoded::parse(format!("v={text}").as_bytes())
        .next()
        .map(|(_, value)| value.into_owned())
        .unwrap_or_default()
}

/// Whether two secrets' hashes are the same, compared in constant time.
fn same(left: &str, right: &str) -> bool {
    left.len() == right.len()
        && left
            .bytes()
            .zip(right.bytes())
            .fold(0_u8, |difference, (a, b)| difference | (a ^ b))
            == 0
}

/// The assistant calling the token or revocation endpoint, once its secret (if it has one)
/// is checked.
fn caller(
    state: &AppState,
    headers: &HeaderMap,
    form: &HashMap<String, String>,
) -> Result<String, Box<Response>> {
    let refused = |basic: bool| {
        let mut response = oauth_error(
            StatusCode::UNAUTHORIZED,
            "invalid_client",
            "the client is not known or its secret is wrong",
        );
        if basic {
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                HeaderValue::from_static("Basic realm=\"octopuson-platform\""),
            );
        }
        Box::new(response)
    };
    let basic = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Basic "))
        .map(|encoded| {
            base64::engine::general_purpose::STANDARD
                .decode(encoded.trim())
                .ok()
                .and_then(|bytes| String::from_utf8(bytes).ok())
                .and_then(|pair| {
                    pair.split_once(':')
                        .map(|(id, secret)| (form_decoded(id), form_decoded(secret)))
                })
        });
    let by_basic = basic.is_some();
    let (id, secret) = match basic {
        Some(Some((id, secret))) => {
            if form.get("client_id").is_some_and(|given| *given != id) {
                return Err(Box::new(oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    "two different client ids",
                )));
            }
            (id, Some(secret))
        }
        Some(None) => return Err(refused(true)),
        None => match form.get("client_id") {
            Some(id) => (id.clone(), form.get("client_secret").cloned()),
            None => return Err(refused(false)),
        },
    };
    if clients::is_document(&id) {
        return Ok(id);
    }
    let client = state
        .store
        .oauth_client(&id)
        .ok()
        .flatten()
        .ok_or_else(|| refused(by_basic))?;
    match (client.secret_hash, secret) {
        (None, _) => Ok(id),
        (Some(expected), Some(secret)) if same(&expected, &session_hash(&secret)) => Ok(id),
        (Some(_), _) => Err(refused(by_basic)),
    }
}

/// New tokens for a connection.
fn new_tokens() -> Option<(String, String)> {
    let (access, refresh) = (random_token(32), random_token(32));
    (!access.is_empty() && !refresh.is_empty()).then(|| {
        (
            format!("{ACCESS_PREFIX}{access}"),
            format!("{REFRESH_PREFIX}{refresh}"),
        )
    })
}

fn issued(access: &str, refresh: &str, scope: &str) -> Response {
    json_answer(
        StatusCode::OK,
        &json!({
            "access_token": access,
            "token_type": "Bearer",
            "expires_in": ACCESS_SECONDS,
            "refresh_token": refresh,
            "scope": scope,
        }),
    )
}

fn invalid_grant(description: &str) -> Response {
    oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", description)
}

fn server_error(error: &impl std::fmt::Display) -> Response {
    oauth_error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "server_error",
        &error.to_string(),
    )
}

/// Swaps a code for the connection's first tokens.
fn exchange(state: &AppState, client_id: &str, form: &HashMap<String, String>) -> Response {
    let Some(code) = form.get("code") else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "code is missing",
        );
    };
    let hash = session_hash(code);
    let Some(found) = state.flows.take_code(&hash) else {
        // A code used twice may have been stolen: the connection it made ends.
        if let Some(grant) = state.flows.spent(&hash) {
            let _ = state.store.drop_oauth_grant(&grant);
        }
        return invalid_grant("the code is not valid, expired or was used already");
    };
    if found.client.id != client_id {
        return invalid_grant("the code was made for another client");
    }
    if form
        .get("redirect_uri")
        .is_some_and(|uri| *uri != found.redirect_uri)
    {
        return invalid_grant("redirect_uri is not the one the code was sent to");
    }
    let verifier = form.get("code_verifier").map_or("", String::as_str);
    if !pkce_shaped(verifier) || !same(&challenge_of(verifier), &found.challenge) {
        return invalid_grant("code_verifier does not match the code challenge");
    }
    if form
        .get("resource")
        .is_some_and(|resource| !resource_ok(&state.config, resource))
    {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_target",
            "this server issues tokens for its own /mcp only",
        );
    }
    if !account_usable(state, &found.user_id) {
        return invalid_grant("the account is signed out of OctopusOn SEO on this server");
    }
    let id = random_token(9);
    let Some((access, refresh)) = new_tokens().filter(|_| !id.is_empty()) else {
        return server_error(&"no randomness available");
    };
    let returns = clients::return_of(&found.redirect_uri);
    let (host, verified) = match (&found.client.verified_host, returns) {
        (Some(host), _) => (host.clone(), true),
        (None, Some(returns)) => (returns.shown(), false),
        (None, None) => (String::new(), false),
    };
    let now = unix_now();
    let grant = NewGrant {
        id: id.clone(),
        user_id: found.user_id,
        client_id: client_id.to_owned(),
        client_name: found.client.name,
        client_host: host,
        verified,
        scope: SCOPE.to_owned(),
        resource: found.resource,
        workspace_id: found.workspace_id,
    };
    let tokens = Tokens {
        access: &access,
        access_until: now + ACCESS_SECONDS,
        refresh: &refresh,
        refresh_until: now + REFRESH_SECONDS,
    };
    if let Err(error) = state.store.add_oauth_grant(&grant, tokens, now) {
        return server_error(&error);
    }
    state.flows.spend(hash, id);
    issued(&access, &refresh, SCOPE)
}

/// Swaps a refresh token for new tokens.
fn refresh(state: &AppState, client_id: &str, form: &HashMap<String, String>) -> Response {
    let Some(given) = form.get("refresh_token") else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "refresh_token is missing",
        );
    };
    if form
        .get("resource")
        .is_some_and(|resource| !resource_ok(&state.config, resource))
    {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_target",
            "this server issues tokens for its own /mcp only",
        );
    }
    if !given.starts_with(REFRESH_PREFIX) {
        return invalid_grant("not a refresh token of this server");
    }
    let Some((access, refresh)) = new_tokens() else {
        return server_error(&"no randomness available");
    };
    let now = unix_now();
    let tokens = Tokens {
        access: &access,
        access_until: now + ACCESS_SECONDS,
        refresh: &refresh,
        refresh_until: now + REFRESH_SECONDS,
    };
    match state
        .store
        .rotate_oauth_refresh(client_id, given, tokens, now)
    {
        Ok(Rotation::Rotated { user_id, scope }) => {
            if account_usable(state, &user_id) {
                issued(&access, &refresh, &scope)
            } else {
                let _ = state.store.revoke_oauth_token(client_id, &refresh);
                invalid_grant("the account is signed out of OctopusOn SEO on this server")
            }
        }
        Ok(Rotation::Reused) => {
            invalid_grant("this refresh token was used already; the connection was ended")
        }
        Ok(Rotation::Unknown) => invalid_grant("the refresh token is not valid or expired"),
        Err(error) => server_error(&error),
    }
}

/// RFC 6749 token endpoint: codes and refresh tokens become tokens.
pub(crate) async fn token(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let worker = Arc::clone(&state);
    tokio::task::spawn_blocking(move || {
        let form = form_of(&body);
        let client_id = match caller(&worker, &headers, &form) {
            Ok(id) => id,
            Err(response) => return *response,
        };
        match form.get("grant_type").map(String::as_str) {
            Some("authorization_code") => exchange(&worker, &client_id, &form),
            Some("refresh_token") => refresh(&worker, &client_id, &form),
            _ => oauth_error(
                StatusCode::BAD_REQUEST,
                "unsupported_grant_type",
                "grant_type: authorization_code or refresh_token",
            ),
        }
    })
    .await
    .unwrap_or_else(|error| server_error(&error))
}

/// RFC 7009: an assistant ends its connection.
pub(crate) async fn revoke(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let worker = Arc::clone(&state);
    tokio::task::spawn_blocking(move || {
        let form = form_of(&body);
        let client_id = match caller(&worker, &headers, &form) {
            Ok(id) => id,
            Err(response) => return *response,
        };
        if let Some(token) = form.get("token")
            && let Err(error) = worker.store.revoke_oauth_token(&client_id, token)
        {
            return server_error(&error);
        }
        open_to_all(StatusCode::OK.into_response())
    })
    .await
    .unwrap_or_else(|error| server_error(&error))
}

/// Answers the connection commands of the Settings page; `None` for any other command.
pub(crate) fn command(
    state: &AppState,
    user_id: &str,
    command: &str,
    arguments: &Value,
) -> Option<Result<Value, (StatusCode, String)>> {
    let failed =
        |error: crate::store::StoreError| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string());
    Some(match command {
        "list_connected_assistants" => state
            .store
            .oauth_grants(user_id)
            .map(|grants| json!(grants))
            .map_err(failed),
        "disconnect_assistant" => {
            let id = arguments
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match state.store.revoke_oauth_grant(user_id, id) {
                Ok(true) => Ok(Value::Null),
                Ok(false) => Err((StatusCode::NOT_FOUND, format!("connection {id} not found"))),
                Err(error) => Err(failed(error)),
            }
        }
        _ => return None,
    })
}

/// Removes expired sessions, tokens and connections.
pub fn tidy(state: &AppState, now: i64) {
    let dropped = state
        .store
        .drop_expired(now)
        .and_then(|sessions| Ok(sessions + state.store.drop_expired_oauth(now)?));
    if let Err(error) = dropped {
        tracing::warn!(%error, "expired sessions and tokens were not removed");
    }
}
