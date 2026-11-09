//! The MCP server of the web version (`POST /mcp`, Streamable HTTP with JSON answers) and the
//! personal access tokens AI assistants can use for it.
//!
//! An assistant comes with a personal access token (`opt_`, made under Settings) or with an
//! access token from signing in ([`crate::oauth`], `opa_`). Either stands for its account: the
//! assistant calls the same tools the desktop's `octopuson-platform mcp` offers, on the
//! account's workspace. The server keeps only each token's hash; a personal token is shown
//! once, when made. Tokens stop working when revoked, and with the account's OctopusOn SEO
//! token when that is revoked on the account site.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use octopuson_platform_app::mcp::{McpServer, NAME};
use serde_json::{Value, json};

use crate::auth::account_usable;
use crate::store::Session;
use crate::{AppState, oauth, random_token, teams, unix_now};

/// Tokens an account may have at once.
const MAX_TOKENS: usize = 10;

/// How a token starts (so leaked ones are recognisable).
const PREFIX: &str = "opt_";

/// Answers the token commands of the Settings page; `None` for any other command.
pub(crate) fn command(
    state: &AppState,
    session: &Session,
    command: &str,
    arguments: &Value,
) -> Option<Result<Value, (StatusCode, String)>> {
    let user_id = session.user_id.as_str();
    let failed =
        |error: crate::store::StoreError| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string());
    Some(match command {
        "list_access_tokens" => state
            .store
            .access_tokens(user_id)
            .map(|tokens| json!(tokens))
            .map_err(failed),
        "create_access_token" => {
            let name: String = arguments
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if name.is_empty() || name.chars().count() > 60 {
                return Some(Err((
                    StatusCode::BAD_REQUEST,
                    "name: 1 to 60 characters".to_owned(),
                )));
            }
            match state.store.access_tokens(user_id) {
                Ok(tokens) if tokens.len() >= MAX_TOKENS => {
                    return Some(Err((
                        StatusCode::CONFLICT,
                        format!("at most {MAX_TOKENS} tokens; revoke one first"),
                    )));
                }
                Err(error) => return Some(Err(failed(error))),
                Ok(_) => {}
            }
            let secret = random_token(32);
            if secret.is_empty() {
                return Some(Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "no randomness available".to_owned(),
                )));
            }
            // A token works in one workspace: the account's own, or one it is a member of.
            let workspace = arguments
                .get("workspace_id")
                .and_then(Value::as_str)
                .filter(|workspace| *workspace != user_id);
            if let Some(workspace) = workspace
                && teams::access_to(state, user_id, workspace).is_none()
            {
                return Some(Err((
                    StatusCode::FORBIDDEN,
                    "you are not a member of that workspace".to_owned(),
                )));
            }
            let token = format!("{PREFIX}{secret}");
            state
                .store
                .add_access_token(&token, user_id, &name, workspace, unix_now())
                .map(|row| json!({ "token": token, "access_token": row }))
                .map_err(failed)
        }
        "revoke_access_token" => {
            let id = arguments
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match state.store.revoke_access_token(user_id, id) {
                Ok(true) => Ok(Value::Null),
                Ok(false) => Err((StatusCode::NOT_FOUND, format!("token {id} not found"))),
                Err(error) => Err(failed(error)),
            }
        }
        _ => return None,
    })
}

/// Why a request is turned away; for a `401`, the `WWW-Authenticate` error (`invalid_token`
/// when a token came but cannot be used).
struct Refusal {
    status: StatusCode,
    message: String,
    error: Option<&'static str>,
}

fn refusal(status: StatusCode, message: &str) -> Refusal {
    Refusal {
        status,
        message: message.to_owned(),
        error: None,
    }
}

fn bad_token(message: &str) -> Refusal {
    Refusal {
        error: Some("invalid_token"),
        ..refusal(StatusCode::UNAUTHORIZED, message)
    }
}

fn refused(state: &AppState, refusal: &Refusal) -> Response {
    let mut response = (
        refusal.status,
        [(header::CONTENT_TYPE, "application/json")],
        json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32_001, "message": refusal.message } })
            .to_string(),
    )
        .into_response();
    if refusal.status == StatusCode::UNAUTHORIZED {
        // Where to find out how to sign in (RFC 9728), for assistants that can.
        response.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            oauth::challenge(&state.config, refusal.error),
        );
    }
    response
}

/// The account of the request's bearer token and the workspace it works in, while both can
/// still be used.
fn account_of(state: &AppState, headers: &HeaderMap) -> Result<(String, Option<String>), Refusal> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|token| token.starts_with(PREFIX) || token.starts_with(oauth::ACCESS_PREFIX))
        .ok_or_else(|| {
            refusal(
                StatusCode::UNAUTHORIZED,
                "sign in from the assistant, or send a personal access token: Authorization: Bearer opt_…",
            )
        })?;
    let (user_id, workspace) = if token.starts_with(PREFIX) {
        state
            .store
            .access_token_user(token, unix_now())
            .ok()
            .flatten()
            .ok_or_else(|| {
                bad_token("this access token is not valid; make a new one under Settings")
            })?
    } else {
        oauth::bearer_user(state, token)
            .ok_or_else(|| bad_token("this sign-in expired or was ended; sign in again"))?
    };
    if !account_usable(state, &user_id) {
        return Err(bad_token(
            "the OctopusOn SEO account of this token is signed out; sign in again",
        ));
    }
    Ok((user_id, workspace))
}

/// Answers MCP messages posted with a personal or a sign-in access token.
pub(crate) async fn post(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    // Browsers on other sites may not drive the server (DNS rebinding, cross-site requests).
    if let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        && origin != state.config.public_url
    {
        return refused(
            &state,
            &refusal(
                StatusCode::FORBIDDEN,
                "requests from other sites are refused",
            ),
        );
    }
    let Ok(text) = String::from_utf8(body.to_vec()) else {
        return refused(
            &state,
            &refusal(StatusCode::BAD_REQUEST, "the body is not UTF-8"),
        );
    };
    let worker = Arc::clone(&state);
    let answered = tokio::task::spawn_blocking(move || {
        let (user_id, workspace) = account_of(&worker, &headers)?;
        // A member's tools go through the gate of their role, checked again at every request.
        let (workspace, access) = teams::place_of(&worker, &user_id, workspace.as_deref())
            .map_err(|error| refusal(StatusCode::FORBIDDEN, &error.message))?;
        let account = worker
            .accounts
            .get(&workspace)
            .map_err(|message| refusal(StatusCode::FORBIDDEN, &message))?;
        let commands = teams::commands_for(Arc::clone(&account.platform), access);
        let server = McpServer::with_commands(commands, NAME);
        Ok::<_, Refusal>(server.handle_text(&text))
    })
    .await;
    match answered {
        Ok(Ok(Some(answer))) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            answer,
        )
            .into_response(),
        Ok(Ok(None)) => StatusCode::ACCEPTED.into_response(),
        Ok(Err(refusal)) => refused(&state, &refusal),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// This server sends no event stream and keeps no sessions.
pub(crate) async fn other() -> Response {
    (StatusCode::METHOD_NOT_ALLOWED, [(header::ALLOW, "POST")]).into_response()
}
