//! Teams: an account shares its workspace with members (ADR 0090).
//!
//! A workspace is known by its owner's account id, so the owner's folder, keys, credits and
//! schedule stay where they are; members work in it with the owner's sources. A session works
//! in one workspace at a time (`sessions.workspace_id`, empty for the account's own), and every
//! request checks the membership again: a member taken out lands back in their own workspace.
//!
//! - **Roles** ([`permissions`]): owner, admin, editor, viewer and client, enforced by the
//!   [`gate::Gate`] in front of the platform for the web's commands and for the MCP tools.
//! - **Invitations**: an admin invites an e-mail address with a role; the link
//!   (`/invite/<token>`, 7 days, once) is copied or e-mailed, and only the OctopusOn SEO
//!   account with that address can take it on the invitation page ([`page`]).
//! - **Assistants**: an access token or an assistant connection is made for one workspace.

pub mod gate;
pub mod page;
pub mod permissions;
pub mod store;

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use octopuson_platform_app::mail::Mail;
use octopuson_platform_app::mcp::Commands;
use octopuson_platform_app::{CallError, Platform};
use serde_json::{Value, json};

use self::permissions::{Access, Role, pages_of};
use self::store::{Invitation, Member};
use crate::auth::csrf_matches;
use crate::store::Session;
use crate::{AppState, api, random_token, unix_now};

/// Members a workspace has at most.
pub const MAX_MEMBERS: usize = 20;

/// Invitations a workspace has waiting at most.
pub const MAX_INVITATIONS: usize = 20;

/// Seconds an invitation waits.
pub const INVITATION_SECONDS: i64 = 7 * 24 * 3600;

/// Longest workspace name.
const MAX_NAME: usize = 60;

/// Length of an invitation link's token.
const LINK_LENGTH: usize = 43;

/// How a person may use a workspace: always their own, otherwise as a member.
pub fn access_to(state: &AppState, user_id: &str, workspace_id: &str) -> Option<Access> {
    if workspace_id == user_id {
        return Some(Access::owner());
    }
    let member = state.store.member(workspace_id, user_id).ok().flatten()?;
    Some(Access {
        role: member.role,
        projects: member.projects,
    })
}

/// The workspace an account works in through a session or a token (`None`: its own), and how.
///
/// # Errors
/// A forbidden error when the membership ended.
pub fn place_of(
    state: &AppState,
    user_id: &str,
    workspace_id: Option<&str>,
) -> Result<(String, Access), CallError> {
    let workspace = workspace_id.unwrap_or(user_id);
    access_to(state, user_id, workspace)
        .map(|access| (workspace.to_owned(), access))
        .ok_or_else(|| gate::forbidden("you are no longer a member of that workspace".to_owned()))
}

/// The workspace a session works in, and how. A membership that ended sends the session back
/// to the account's own workspace (the request is still refused, so the page reloads).
///
/// # Errors
/// A forbidden error when the membership ended.
pub fn active(
    state: &AppState,
    cookie: &str,
    session: &Session,
) -> Result<(String, Access), CallError> {
    let placed = place_of(state, &session.user_id, session.workspace_id.as_deref());
    if placed.is_err() {
        let _ = state.store.set_session_workspace(cookie, None);
    }
    placed
}

/// A platform as `access` lets its holder use it: the platform itself for its owner,
/// otherwise behind the gate.
pub fn commands_for(platform: Arc<Platform>, access: Access) -> Arc<dyn Commands> {
    if access.role == Role::Owner {
        platform
    } else {
        Arc::new(gate::Gate::new(platform, access))
    }
}

/// One workspace as the switcher and the page shell know it.
fn workspace_json(
    id: &str,
    name: Option<&str>,
    owner_email: Option<&str>,
    role: Role,
    personal: bool,
) -> Value {
    json!({
        "id": id,
        "name": name,
        "owner_email": owner_email,
        "role": role,
        "personal": personal,
        "pages": pages_of(role),
    })
}

/// The workspace a session works in and every one it may switch to, for `/api/session`.
pub fn session_info(state: &AppState, session: &Session) -> Value {
    let user = &session.user_id;
    let own_name = state.store.team_name(user).ok().flatten();
    let mut workspaces = vec![workspace_json(
        user,
        own_name.as_deref(),
        session.email.as_deref(),
        Role::Owner,
        true,
    )];
    for membership in state.store.memberships(user).unwrap_or_default() {
        workspaces.push(workspace_json(
            &membership.id,
            membership.name.as_deref(),
            membership.owner_email.as_deref(),
            membership.role,
            false,
        ));
    }
    let current = session.workspace_id.as_deref().unwrap_or(user);
    let workspace = workspaces
        .iter()
        .find(|workspace| workspace["id"] == current)
        .unwrap_or(&workspaces[0])
        .clone();
    json!({ "workspace": workspace, "workspaces": workspaces })
}

type Answer = Result<Value, (StatusCode, String)>;

fn refused(status: StatusCode, message: impl Into<String>) -> Answer {
    Err((status, message.into()))
}

fn store_failed(error: &crate::store::StoreError) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

/// A cleaned e-mail address, lowercase; `None` when it is not one.
fn email_of(text: &str) -> Option<String> {
    let email = text.trim().to_lowercase();
    let (name, domain) = email.split_once('@')?;
    let fine = !name.is_empty()
        && !domain.is_empty()
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && email.len() <= 254
        && !email.contains(char::is_whitespace)
        && email.matches('@').count() == 1;
    fine.then_some(email)
}

/// The projects of a workspace, as (id, name).
fn projects_of(
    state: &AppState,
    workspace: &str,
) -> Result<Vec<(i64, String)>, (StatusCode, String)> {
    let account = state
        .accounts
        .get(workspace)
        .map_err(|message| (StatusCode::INTERNAL_SERVER_ERROR, message))?;
    let listed = account
        .platform
        .call("list_projects", json!({}))
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.message))?;
    Ok(listed
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some((
                        row.get("id")?.as_i64()?,
                        row.get("name")
                            .and_then(Value::as_str)
                            .or_else(|| row.get("domain").and_then(Value::as_str))
                            .unwrap_or_default()
                            .to_owned(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default())
}

/// The role and projects an admin asked for, checked against what the admin may give.
fn wanted(
    state: &AppState,
    workspace: &str,
    giver: Role,
    arguments: &Value,
) -> Result<(Role, Vec<i64>), (StatusCode, String)> {
    let role = arguments
        .get("role")
        .and_then(Value::as_str)
        .and_then(Role::parse)
        .filter(|role| *role != Role::Owner)
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                "role: admin, editor, viewer or client".to_owned(),
            )
        })?;
    if role == Role::Admin && giver != Role::Owner {
        return Err((
            StatusCode::FORBIDDEN,
            "only the owner can make someone an admin".to_owned(),
        ));
    }
    let mut projects: Vec<i64> = if role == Role::Client {
        arguments
            .get("projects")
            .and_then(Value::as_array)
            .map(|ids| ids.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    projects.sort_unstable();
    projects.dedup();
    if role == Role::Client {
        if projects.is_empty() {
            return Err((
                StatusCode::BAD_REQUEST,
                "projects: open at least one project to a client".to_owned(),
            ));
        }
        let known: Vec<i64> = projects_of(state, workspace)?
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        if let Some(missing) = projects.iter().find(|id| !known.contains(id)) {
            return Err((
                StatusCode::BAD_REQUEST,
                format!("project {missing} is not in this workspace"),
            ));
        }
    }
    Ok((role, projects))
}

/// The address of an invitation link.
fn link_of(state: &AppState, token: &str) -> String {
    format!("{}/invite/{token}", state.config.public_url)
}

/// Makes an invitation, e-mails it when the server sends e-mail, and answers with its link.
fn invite(
    state: &AppState,
    session: &Session,
    workspace: &str,
    access: &Access,
    arguments: &Value,
) -> Answer {
    let Some(email) = arguments
        .get("email")
        .and_then(Value::as_str)
        .and_then(email_of)
    else {
        return refused(StatusCode::BAD_REQUEST, "email: an e-mail address");
    };
    let (role, projects) = wanted(state, workspace, access.role, arguments)?;
    let now = unix_now();
    let members = state
        .store
        .members(workspace)
        .map_err(|e| store_failed(&e))?;
    let owner_email = state
        .store
        .user_email(workspace)
        .map_err(|e| store_failed(&e))?;
    if owner_email.as_deref().map(str::to_lowercase).as_deref() == Some(email.as_str())
        || members.iter().any(|member| {
            member.email.as_deref().map(str::to_lowercase).as_deref() == Some(email.as_str())
        })
    {
        return refused(
            StatusCode::CONFLICT,
            "this address is already in the workspace; change their role instead",
        );
    }
    if members.len() >= MAX_MEMBERS {
        return refused(
            StatusCode::CONFLICT,
            format!("a workspace has at most {MAX_MEMBERS} members"),
        );
    }
    let waiting = state
        .store
        .invitations(workspace, now)
        .map_err(|e| store_failed(&e))?;
    if waiting.len() >= MAX_INVITATIONS {
        return refused(
            StatusCode::CONFLICT,
            format!("at most {MAX_INVITATIONS} invitations can wait; take one back first"),
        );
    }
    let (token, id) = (random_token(32), random_token(9));
    if token.len() != LINK_LENGTH || id.is_empty() {
        return refused(StatusCode::INTERNAL_SERVER_ERROR, "no randomness available");
    }
    let invitation = Invitation {
        id,
        owner_id: workspace.to_owned(),
        email: email.clone(),
        role,
        projects: projects.clone(),
        invited_by: session.user_id.clone(),
        created_at: now,
        expires_at: now + INVITATION_SECONDS,
    };
    state
        .store
        .add_invitation(&token, &invitation)
        .map_err(|e| store_failed(&e))?;
    let link = link_of(state, &token);
    let texts = page::texts_of(
        arguments
            .get("lang")
            .and_then(Value::as_str)
            .unwrap_or("en"),
    );
    let name = state.store.team_name(workspace).ok().flatten();
    let team = texts.team(name.as_deref(), owner_email.as_deref());
    let inviter = session.email.clone().unwrap_or_else(|| "?".to_owned());
    let names: Vec<String> = Vec::new();
    let (subject, text) = texts.mail(
        &page::Invite {
            inviter: &inviter,
            team: &team,
            role,
            email: &email,
            projects: &names,
        },
        &link,
    );
    let mailed = state.mailer.as_ref().is_some_and(|mailer| {
        let sent = mailer.send(&Mail {
            to: vec![email.clone()],
            reply_to: session.email.clone(),
            subject,
            text,
            attachment: None,
        });
        if let Err(error) = &sent {
            tracing::warn!(%error, "an invitation e-mail was not sent");
        }
        sent.is_ok()
    });
    Ok(json!({ "invitation": invitation, "link": link, "mailed": mailed }))
}

/// The workspace page of Settings: its name and, for those who manage it, members and
/// invitations.
fn team(state: &AppState, session: &Session, workspace: &str, access: &Access) -> Answer {
    let name = state
        .store
        .team_name(workspace)
        .map_err(|e| store_failed(&e))?;
    let owner_email = state
        .store
        .user_email(workspace)
        .map_err(|e| store_failed(&e))?;
    let mut answer = json!({
        "id": workspace,
        "name": name,
        "owner_email": owner_email,
        "role": access.role,
        "personal": workspace == session.user_id,
        "max_members": MAX_MEMBERS,
    });
    if access.role.manages() {
        let members = state
            .store
            .members(workspace)
            .map_err(|e| store_failed(&e))?;
        let invitations = state
            .store
            .invitations(workspace, unix_now())
            .map_err(|e| store_failed(&e))?;
        answer["members"] = json!(members);
        answer["invitations"] = json!(invitations);
        answer["projects"] = json!(
            projects_of(state, workspace)?
                .into_iter()
                .map(|(id, name)| json!({ "id": id, "name": name }))
                .collect::<Vec<_>>()
        );
    }
    Ok(answer)
}

/// A member another member wants to change: they must exist, and only the owner touches an
/// admin.
fn target(
    state: &AppState,
    workspace: &str,
    access: &Access,
    arguments: &Value,
) -> Result<Member, (StatusCode, String)> {
    let user_id = arguments
        .get("user_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let member = state
        .store
        .member(workspace, user_id)
        .map_err(|e| store_failed(&e))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, format!("member {user_id} not found")))?;
    if member.role == Role::Admin && access.role != Role::Owner {
        return Err((
            StatusCode::FORBIDDEN,
            "only the owner can change an admin".to_owned(),
        ));
    }
    Ok(member)
}

/// Answers the team commands of the web interface; `None` for any other command.
#[allow(clippy::too_many_lines)] // one arm per command, each a few lines
pub(crate) fn command(
    state: &AppState,
    cookie: &str,
    session: &Session,
    command: &str,
    arguments: &Value,
) -> Option<Answer> {
    if !matches!(
        command,
        "team"
            | "rename_team"
            | "invite_member"
            | "revoke_invitation"
            | "set_member_role"
            | "remove_member"
            | "leave_team"
            | "switch_workspace"
    ) {
        return None;
    }
    if command == "switch_workspace" {
        let id = arguments
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if access_to(state, &session.user_id, id).is_none() {
            return Some(refused(
                StatusCode::FORBIDDEN,
                "you are not a member of that workspace",
            ));
        }
        let workspace = (id != session.user_id).then_some(id);
        if let Err(error) = state.store.set_session_workspace(cookie, workspace) {
            return Some(Err(store_failed(&error)));
        }
        let switched = Session {
            workspace_id: workspace.map(str::to_owned),
            ..session.clone()
        };
        return Some(Ok(session_info(state, &switched)));
    }
    let (workspace, access) = match active(state, cookie, session) {
        Ok(place) => place,
        Err(error) => return Some(refused(StatusCode::FORBIDDEN, error.message)),
    };
    let manages = access.role.manages();
    Some(match command {
        "team" => team(state, session, &workspace, &access),
        "leave_team" => {
            if workspace == session.user_id {
                return Some(refused(
                    StatusCode::BAD_REQUEST,
                    "this is your own workspace",
                ));
            }
            state
                .store
                .remove_member(&workspace, &session.user_id)
                .map(|_| Value::Null)
                .map_err(|e| store_failed(&e))
        }
        _ if !manages => refused(
            StatusCode::FORBIDDEN,
            "only the owner and admins manage the team",
        ),
        "rename_team" => {
            let name: String = arguments
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if name.chars().count() > MAX_NAME {
                return Some(refused(
                    StatusCode::BAD_REQUEST,
                    format!("name: at most {MAX_NAME} characters"),
                ));
            }
            state
                .store
                .set_team_name(&workspace, &name)
                .map(|()| json!({ "name": (!name.is_empty()).then_some(name) }))
                .map_err(|e| store_failed(&e))
        }
        "invite_member" => invite(state, session, &workspace, &access, arguments),
        "revoke_invitation" => {
            let id = arguments
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            match state.store.revoke_invitation(&workspace, id) {
                Ok(true) => Ok(Value::Null),
                Ok(false) => refused(StatusCode::NOT_FOUND, format!("invitation {id} not found")),
                Err(error) => Err(store_failed(&error)),
            }
        }
        "set_member_role" => target(state, &workspace, &access, arguments).and_then(|member| {
            let (role, projects) = wanted(state, &workspace, access.role, arguments)?;
            state
                .store
                .set_member(&workspace, &member.user_id, role, &projects)
                .map(|_| Value::Null)
                .map_err(|e| store_failed(&e))
        }),
        "remove_member" => target(state, &workspace, &access, arguments).and_then(|member| {
            state
                .store
                .remove_member(&workspace, &member.user_id)
                .map(|_| Value::Null)
                .map_err(|e| store_failed(&e))
        }),
        _ => return None,
    })
}

/// Whether a path piece can be an invitation link's token.
fn token_shaped(token: &str) -> bool {
    token.len() == LINK_LENGTH
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn see_other(location: &str) -> Response {
    let mut response = StatusCode::SEE_OTHER.into_response();
    if let Ok(value) = HeaderValue::from_str(location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    response
}

/// What the invitation page shows about an invitation.
struct Shown {
    inviter: String,
    team: String,
    projects: Vec<String>,
}

fn shown(state: &AppState, texts: &page::Texts, invitation: &Invitation) -> Shown {
    let owner_email = state.store.user_email(&invitation.owner_id).ok().flatten();
    let name = state.store.team_name(&invitation.owner_id).ok().flatten();
    let inviter = state
        .store
        .user_email(&invitation.invited_by)
        .ok()
        .flatten()
        .unwrap_or_else(|| "?".to_owned());
    let projects = if invitation.role == Role::Client {
        projects_of(state, &invitation.owner_id)
            .unwrap_or_default()
            .into_iter()
            .filter(|(id, _)| invitation.projects.contains(id))
            .map(|(_, name)| name)
            .collect()
    } else {
        Vec::new()
    };
    Shown {
        inviter,
        team: texts.team(name.as_deref(), owner_email.as_deref()),
        projects,
    }
}

/// Whether the signed-in account is the one invited.
fn same_address(session: &Session, invitation: &Invitation) -> bool {
    session
        .email
        .as_deref()
        .is_some_and(|email| email.trim().to_lowercase() == invitation.email)
}

/// Opens an invitation link: signs the visitor in first, then shows what it offers.
pub(crate) async fn invitation_page(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> Response {
    let texts = page::texts_for(&headers);
    if !token_shaped(&token) {
        return page::failed(texts, StatusCode::NOT_FOUND, texts.gone, &[]);
    }
    let worker = Arc::clone(&state);
    let link = token.clone();
    let found = tokio::task::spawn_blocking(move || {
        let invitation = worker.store.invitation(&link, unix_now()).ok().flatten();
        let session = api::signed_in(&worker, &headers);
        let shown = invitation
            .as_ref()
            .map(|invitation| shown(&worker, texts, invitation));
        (invitation, session, shown)
    })
    .await;
    let Ok((invitation, session, shown)) = found else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let (Some(invitation), Some(shown)) = (invitation, shown) else {
        return page::failed(texts, StatusCode::NOT_FOUND, texts.gone, &[]);
    };
    let Some(session) = session else {
        let login = if state.config.dev_login {
            "/auth/dev"
        } else {
            "/auth/login"
        };
        return see_other(&format!("{login}?next=%2Finvite%2F{token}"));
    };
    let email = session.email.clone().unwrap_or_default();
    if !same_address(&session, &invitation) {
        let invited = page::masked(&invitation.email);
        return page::failed(
            texts,
            StatusCode::FORBIDDEN,
            texts.wrong_email,
            &[("invited", &invited), ("email", &email)],
        );
    }
    page::invitation(
        texts,
        &page::Invite {
            inviter: &shown.inviter,
            team: &shown.team,
            role: invitation.role,
            email: &invitation.email,
            projects: &shown.projects,
        },
        &email,
        &token,
        &session.csrf,
    )
}

/// Takes or declines an invitation from its page.
pub(crate) async fn invitation_answer(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(token): Path<String>,
    body: Bytes,
) -> Response {
    let texts = page::texts_for(&headers);
    if !token_shaped(&token) {
        return page::failed(texts, StatusCode::NOT_FOUND, texts.gone, &[]);
    }
    let form: std::collections::HashMap<String, String> =
        url::form_urlencoded::parse(&body).into_owned().collect();
    let worker = Arc::clone(&state);
    tokio::task::spawn_blocking(move || {
        let Some((cookie, session)) = api::signed_in_with_cookie(&worker, &headers) else {
            return page::failed(texts, StatusCode::UNAUTHORIZED, texts.expired, &[]);
        };
        if !csrf_matches(&session, form.get("csrf").map(String::as_str)) {
            return page::failed(texts, StatusCode::FORBIDDEN, texts.expired, &[]);
        }
        let now = unix_now();
        let Ok(Some(invitation)) = worker.store.invitation(&token, now) else {
            return page::failed(texts, StatusCode::NOT_FOUND, texts.gone, &[]);
        };
        if !same_address(&session, &invitation) {
            let invited = page::masked(&invitation.email);
            let email = session.email.clone().unwrap_or_default();
            return page::failed(
                texts,
                StatusCode::FORBIDDEN,
                texts.wrong_email,
                &[("invited", &invited), ("email", &email)],
            );
        }
        if form.get("decision").map(String::as_str) != Some("accept") {
            let _ = worker.store.take_invitation(&token, now);
            return page::declined(texts);
        }
        let members = worker
            .store
            .members(&invitation.owner_id)
            .unwrap_or_default();
        let already = members
            .iter()
            .any(|member| member.user_id == session.user_id);
        if !already && members.len() >= MAX_MEMBERS {
            return page::failed(texts, StatusCode::CONFLICT, texts.full, &[]);
        }
        let Ok(Some(invitation)) = worker.store.take_invitation(&token, now) else {
            return page::failed(texts, StatusCode::NOT_FOUND, texts.gone, &[]);
        };
        if invitation.owner_id == session.user_id {
            return see_other("/");
        }
        let member = Member {
            user_id: session.user_id.clone(),
            email: session.email.clone(),
            role: invitation.role,
            projects: invitation.projects.clone(),
            joined_at: now,
        };
        let joined = worker
            .store
            .add_member(&invitation.owner_id, &member, &invitation.invited_by)
            .and_then(|()| {
                worker
                    .store
                    .set_session_workspace(&cookie, Some(&invitation.owner_id))
            });
        match joined {
            Ok(()) => see_other("/"),
            Err(error) => page::failed(
                texts,
                StatusCode::INTERNAL_SERVER_ERROR,
                "{reason}",
                &[("reason", &error.to_string())],
            ),
        }
    })
    .await
    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

/// Removes expired invitations.
pub fn tidy(state: &AppState, now: i64) {
    if let Err(error) = state.store.drop_expired_invitations(now) {
        tracing::warn!(%error, "expired invitations were not removed");
    }
}
