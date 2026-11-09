//! The platform's commands over HTTP, and job changes as an event stream.

use std::convert::Infallible;
use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use octopuson_platform_app::{CallError, ErrorCode};
use serde_json::{Value, json};
use tokio_stream::StreamExt as _;
use tokio_stream::wrappers::BroadcastStream;

use crate::auth::{csrf_matches, current, is_dev_user};
use crate::store::Session;

use crate::{AppState, mcp, oauth, schedule, shares, teams};

/// The HTTP status of a failed command.
pub fn status_of(code: ErrorCode) -> StatusCode {
    match code {
        ErrorCode::Invalid => StatusCode::BAD_REQUEST,
        ErrorCode::NotFound => StatusCode::NOT_FOUND,
        ErrorCode::Busy | ErrorCode::NoSource | ErrorCode::Budget => StatusCode::CONFLICT,
        ErrorCode::Auth | ErrorCode::Account => StatusCode::UNAUTHORIZED,
        ErrorCode::Quota => StatusCode::PAYMENT_REQUIRED,
        ErrorCode::RateLimited => StatusCode::TOO_MANY_REQUESTS,
        ErrorCode::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        ErrorCode::Provider => StatusCode::BAD_GATEWAY,
        ErrorCode::Unsupported | ErrorCode::Forbidden => StatusCode::FORBIDDEN,
        ErrorCode::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// The answer without a session: where to sign in (the development sign-in when offered).
fn signed_out(state: &AppState) -> Response {
    let login_url = if state.config.dev_login {
        "/auth/dev"
    } else {
        "/auth/login"
    };
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "signed_in": false, "login_url": login_url })),
    )
        .into_response()
}

/// The session and its cookie value, when its account still has a token (the development
/// accounts need none). A token revoked on the account site ends every session of the account.
pub(crate) fn signed_in_with_cookie(
    state: &AppState,
    headers: &HeaderMap,
) -> Option<(String, Session)> {
    let (cookie, session) = current(state, headers)?;
    if is_dev_user(&session.user_id) && state.config.dev_login {
        return Some((cookie, session));
    }
    let account = state.accounts.get(&session.user_id).ok()?;
    if account.platform.workspace().account_token().is_none() {
        let _ = state.store.close_sessions_of(&session.user_id);
        return None;
    }
    Some((cookie, session))
}

/// The session, when its account still has a token.
pub(crate) fn signed_in(state: &AppState, headers: &HeaderMap) -> Option<Session> {
    signed_in_with_cookie(state, headers).map(|(_, session)| session)
}

/// Who is signed in, the token pages send with every change, and the workspace the session
/// works in with the ones it may switch to.
pub(crate) async fn session(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let worker = Arc::clone(&state);
    let found = tokio::task::spawn_blocking(move || {
        let session = signed_in(&worker, &headers)?;
        let workspaces = teams::session_info(&worker, &session);
        Some((session, workspaces))
    })
    .await
    .ok()
    .flatten();
    match found {
        Some((session, workspaces)) => Json(json!({
            "signed_in": true,
            "email": session.email,
            "csrf": session.csrf,
            "portal_url": state.config.portal_url,
            "workspace": workspaces["workspace"],
            "workspaces": workspaces["workspaces"],
        }))
        .into_response(),
        None => signed_out(&state),
    }
}

/// The status of a server-handled command's refusal, as a call error.
fn call_error((status, message): (StatusCode, String)) -> CallError {
    CallError {
        code: if status == StatusCode::NOT_FOUND {
            ErrorCode::NotFound
        } else if status == StatusCode::FORBIDDEN {
            ErrorCode::Forbidden
        } else if status == StatusCode::BAD_REQUEST || status == StatusCode::CONFLICT {
            ErrorCode::Invalid
        } else {
            ErrorCode::Internal
        },
        message,
        retry_after: None,
    }
}

/// Calls a command with the JSON body as its arguments.
pub(crate) async fn call(
    State(state): State<Arc<AppState>>,
    Path(command): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let given = headers
        .get("x-csrf-token")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let arguments: Value = if body.is_empty() {
        Value::Null
    } else {
        match serde_json::from_slice(&body) {
            Ok(arguments) => arguments,
            Err(error) => {
                return failure(&CallError {
                    code: ErrorCode::Invalid,
                    message: format!("the arguments are not JSON: {error}"),
                    retry_after: None,
                });
            }
        }
    };
    let worker = Arc::clone(&state);
    let outcome = tokio::task::spawn_blocking(move || {
        let Some((cookie, session)) = signed_in_with_cookie(&worker, &headers) else {
            return Err(None);
        };
        if !csrf_matches(&session, given.as_deref()) {
            return Err(Some(StatusCode::FORBIDDEN));
        }
        // The account's own: its tokens, assistant connections and teams.
        let handled = mcp::command(&worker, &session, &command, &arguments)
            .or_else(|| oauth::command(&worker, &session.user_id, &command, &arguments))
            .or_else(|| teams::command(&worker, &cookie, &session, &command, &arguments));
        if let Some(handled) = handled {
            return Ok(handled.map_err(call_error));
        }
        // Everything else runs in the session's workspace, as the person's role there allows.
        let (workspace, access) = match teams::active(&worker, &cookie, &session) {
            Ok(place) => place,
            Err(error) => return Ok(Err(error)),
        };
        let account = worker
            .accounts
            .get(&workspace)
            .map_err(|_| Some(StatusCode::FORBIDDEN))?;
        let commands = teams::commands_for(Arc::clone(&account.platform), access);
        let answer = commands.call(&command, arguments);
        if let Ok(value) = &answer {
            schedule::after_call(&worker, &workspace, &account.platform, &command);
            shares::after_call(&worker, &workspace, &command, value);
        }
        Ok(answer)
    })
    .await;
    match outcome {
        Ok(Ok(Ok(answer))) => Json(answer).into_response(),
        Ok(Ok(Err(error))) => failure(&error),
        Ok(Err(None)) => signed_out(&state),
        Ok(Err(Some(status))) => status.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn failure(error: &CallError) -> Response {
    let mut response = (status_of(error.code), Json(error)).into_response();
    if let Some(seconds) = error.retry_after
        && let Ok(value) = seconds.to_string().parse()
    {
        response.headers_mut().insert("retry-after", value);
    }
    response
}

/// Job changes of the session's workspace, as server-sent `job` events (a client sees only
/// the jobs of the projects opened to them).
pub(crate) async fn events(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let worker = Arc::clone(&state);
    let account = tokio::task::spawn_blocking(move || {
        let (cookie, session) = signed_in_with_cookie(&worker, &headers)?;
        let (workspace, access) = teams::active(&worker, &cookie, &session).ok()?;
        Some((worker.accounts.get(&workspace).ok()?, access))
    })
    .await
    .ok()
    .flatten();
    let Some((account, access)) = account else {
        return signed_out(&state);
    };
    let stream = BroadcastStream::new(account.subscribe()).filter_map(move |item| {
        item.ok()
            .filter(|text| access.sees_job(text))
            .map(|text| Ok::<_, Infallible>(Event::default().event("job").data(&*text)))
    });
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}
