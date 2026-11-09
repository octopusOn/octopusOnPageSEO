//! Teams: commands' classes, roles, invitations, a client's projects, and assistants in a
//! shared workspace.

use std::sync::{Arc, Mutex};

use axum::http::{StatusCode, header};
use octopuson_core::http::testing::FakeTransport;
use octopuson_platform_app::mail::{Mail, Mailer};
use serde_json::{Value, json};

use super::oauth::{form, hidden, text_of};
use super::{config, get, header_of, json_of, mcp_post, post, send};
use crate::AppState;
use crate::teams::permissions::{Access, CLIENT, CLIENT_UNSCOPED, Class, Role, class_of};

#[derive(Default)]
struct Outbox(Mutex<Vec<Mail>>);

impl Mailer for Outbox {
    fn send(&self, mail: &Mail) -> Result<(), String> {
        self.0.lock().unwrap().push(mail.clone());
        Ok(())
    }
}

#[test]
fn every_command_has_a_class() {
    let router = octopuson_platform_app::modules::router();
    let missing: Vec<&str> = router
        .names()
        .filter(|name| class_of(name).is_none())
        .collect();
    assert_eq!(
        missing,
        Vec::<&str>::new(),
        "give these commands a class in teams/permissions.rs"
    );
    // A client only reads, and only commands that exist.
    for (name, _) in CLIENT {
        assert_eq!(class_of(name), Some(Class::Read), "{name}");
    }
    for name in CLIENT_UNSCOPED {
        assert_eq!(class_of(name), Some(Class::Read), "{name}");
    }
}

#[test]
fn roles_allow_what_they_should() {
    let access = |role| Access {
        role,
        projects: vec![7],
    };
    let none = json!({});
    let cases = [
        ("list_projects", [true, true, true, true]),
        ("track_keywords", [true, true, true, false]),
        ("fetch_keywords", [true, true, true, false]),
        ("set_key", [true, true, false, false]),
        ("delete_project", [true, true, false, false]),
        ("set_sync", [true, false, false, false]),
    ];
    for (command, allowed) in cases {
        for (role, allowed) in [Role::Owner, Role::Admin, Role::Editor, Role::Viewer]
            .into_iter()
            .zip(allowed)
        {
            assert_eq!(
                access(role).refusal(command, &none).is_none(),
                allowed,
                "{role:?} {command}"
            );
        }
    }
    // Only the owner may call a command nobody gave a class.
    assert!(
        access(Role::Owner)
            .refusal("not_a_command", &none)
            .is_none()
    );
    assert!(
        access(Role::Admin)
            .refusal("not_a_command", &none)
            .is_some()
    );
    // A client: its own projects, through the listed commands only.
    let client = access(Role::Client);
    assert!(
        client
            .refusal("rank_report", &json!({ "project_id": 7 }))
            .is_none()
    );
    assert!(
        client
            .refusal("rank_report", &json!({ "project_id": 8 }))
            .is_some()
    );
    assert!(client.refusal("rank_report", &json!({})).is_some());
    assert!(client.refusal("get_project", &json!({ "id": 7 })).is_none());
    assert!(
        client
            .refusal(
                "get_overview",
                &json!({ "project_id": 7, "domain": "other.example" })
            )
            .is_some()
    );
    assert!(
        client
            .refusal("content_brief", &json!({ "brief_id": 1 }))
            .is_some()
    );
    assert!(
        client
            .refusal("list_alerts", &json!({ "project_id": 7 }))
            .is_some()
    );
    assert!(client.refusal("list_projects", &none).is_none());
    let listed = client.filter("list_projects", json!([{ "id": 7 }, { "id": 8 }]));
    assert_eq!(listed, json!([{ "id": 7 }]));
    let jobs = client.filter(
        "list_jobs",
        json!([{ "id": "a", "project_id": 8 }, { "id": "b" }, { "id": "c", "project_id": 7 }]),
    );
    assert_eq!(jobs, json!([{ "id": "c", "project_id": 7 }]));
    assert!(client.sees_job(r#"{"id":"c","project_id":7}"#));
    assert!(!client.sees_job(r#"{"id":"b"}"#));
}

/// A development session: the first account, or the second with `two`.
async fn signed_in(state: &Arc<AppState>, two: bool) -> (String, String) {
    let uri = if two {
        "/auth/dev?as=2&next=/"
    } else {
        "/auth/dev?next=/"
    };
    let response = send(state, get(uri, None)).await;
    let cookie = header_of(&response, header::SET_COOKIE)
        .into_iter()
        .find(|cookie| cookie.starts_with("octopuson_session="))
        .unwrap();
    let cookie = cookie.split(';').next().unwrap().to_owned();
    let session = json_of(send(state, get("/api/session", Some(&cookie))).await).await;
    (cookie, session["csrf"].as_str().unwrap().to_owned())
}

async fn call(
    state: &Arc<AppState>,
    who: &(String, String),
    command: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = send(
        state,
        post(&format!("/api/call/{command}"), &who.0, Some(&who.1), &body),
    )
    .await;
    (response.status(), json_of(response).await)
}

fn invite_token(link: &str) -> String {
    link.rsplit('/').next().unwrap().to_owned()
}

/// Opens an invitation as `who` and answers it.
async fn answer(
    state: &Arc<AppState>,
    who: &(String, String),
    token: &str,
    decision: &str,
) -> axum::http::Response<axum::body::Body> {
    let page = send(state, get(&format!("/invite/{token}"), Some(&who.0))).await;
    assert_eq!(page.status(), StatusCode::OK);
    let csrf = hidden(&text_of(page).await, "csrf");
    send(
        state,
        form(
            &format!("/invite/{token}"),
            &[("csrf", &csrf), ("decision", decision)],
            &[(header::COOKIE, &who.0)],
        ),
    )
    .await
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // a team's whole life: invited, joined, roles changed, removed
async fn a_team_shares_the_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = Arc::new(Outbox::default());
    let state = {
        let gateway: Arc<dyn octopuson_core::http::HttpTransport> = Arc::new(FakeTransport::new());
        Arc::new(
            AppState::new(config(dir.path(), true), gateway)
                .unwrap()
                .with_mailer(outbox.clone()),
        )
    };
    let owner = signed_in(&state, false).await;
    let member = signed_in(&state, true).await;
    let (_, first) = call(
        &state,
        &owner,
        "create_project",
        json!({ "spec": { "domain": "ornekmagaza.com", "country": "tr", "language": "tr" } }),
    )
    .await;
    let (_, second) = call(
        &state,
        &owner,
        "create_project",
        json!({ "spec": { "domain": "ikinci.com", "country": "tr", "language": "tr" } }),
    )
    .await;
    let (first, second) = (
        first["id"].as_i64().unwrap(),
        second["id"].as_i64().unwrap(),
    );
    let (status, _) = call(
        &state,
        &owner,
        "rename_team",
        json!({ "name": "  Ajans   Bir " }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Invitations are checked, e-mailed and listed.
    for (body, wanted) in [
        (
            json!({ "email": "not an address", "role": "editor" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "email": "x@example.com", "role": "owner" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "email": "x@example.com", "role": "client" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "email": "x@example.com", "role": "client", "projects": [999] }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "email": "DEV@localhost", "role": "editor" }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        assert_eq!(
            call(&state, &owner, "invite_member", body.clone()).await.0,
            wanted,
            "{body}"
        );
    }
    let (status, made) = call(
        &state,
        &owner,
        "invite_member",
        json!({ "email": " Dev2@Localhost ", "role": "editor", "lang": "tr" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{made}");
    assert_eq!(made["mailed"], true);
    let link = made["link"].as_str().unwrap().to_owned();
    assert!(link.starts_with("http://localhost:8796/invite/"));
    let token = invite_token(&link);
    {
        let sent = outbox.0.lock().unwrap();
        assert_eq!(sent[0].to, ["dev2@localhost"]);
        assert!(
            sent[0].subject.contains("“Ajans Bir”")
                && sent[0].text.contains(&link)
                && sent[0].text.contains("Editör")
        );
    }
    let (_, team) = call(&state, &owner, "team", json!({})).await;
    assert_eq!(team["name"], "Ajans Bir");
    assert_eq!(team["invitations"][0]["email"], "dev2@localhost");
    assert!(
        !team.to_string().contains(&token),
        "only the link's hash is kept"
    );

    // The link signs the visitor in first, and only the invited address may take it.
    let response = send(&state, get(&format!("/invite/{token}"), None)).await;
    assert_eq!(
        header_of(&response, header::LOCATION),
        [format!("/auth/dev?next=%2Finvite%2F{token}")]
    );
    let response = send(&state, get(&format!("/invite/{token}"), Some(&owner.0))).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(text_of(response).await.contains("d•••@localhost"));
    let page = text_of(send(&state, get(&format!("/invite/{token}"), Some(&member.0))).await).await;
    assert!(
        page.contains("“<strong>Ajans Bir</strong>”") && page.contains("<strong>Editor</strong>"),
        "{page}"
    );
    let response = answer(&state, &member, &token, "accept").await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        send(&state, get(&format!("/invite/{token}"), Some(&member.0)))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );

    // The member now works in the owner's workspace as an editor.
    let session = json_of(send(&state, get("/api/session", Some(&member.0))).await).await;
    assert_eq!(session["workspace"]["id"], "dev-local");
    assert_eq!(session["workspace"]["role"], "editor");
    assert_eq!(session["workspace"]["name"], "Ajans Bir");
    assert_eq!(session["workspaces"].as_array().unwrap().len(), 2);
    assert!(
        !session["workspace"]["pages"]
            .to_string()
            .contains("sources")
    );
    let (_, projects) = call(&state, &member, "list_projects", json!({})).await;
    assert_eq!(projects.as_array().unwrap().len(), 2);
    let (status, refused) = call(
        &state,
        &member,
        "set_budget",
        json!({ "source": "dataforseo", "usd": 5 }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("forbidden"))
    );
    let (status, team) = call(&state, &member, "team", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert!(team.get("members").is_none());
    assert_eq!(
        call(
            &state,
            &member,
            "invite_member",
            json!({ "email": "y@example.com", "role": "viewer" })
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    // Switching to their own workspace and back.
    assert_eq!(
        call(
            &state,
            &member,
            "switch_workspace",
            json!({ "id": "dev-local-2" })
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(&state, &member, "list_projects", json!({})).await.1,
        json!([])
    );
    assert_eq!(
        call(
            &state,
            &member,
            "switch_workspace",
            json!({ "id": "someone-else" })
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &state,
            &member,
            "switch_workspace",
            json!({ "id": "dev-local" })
        )
        .await
        .0,
        StatusCode::OK
    );

    // A client sees the projects opened to them, and nothing else.
    let (_, team) = call(&state, &owner, "team", json!({})).await;
    assert_eq!(team["members"][0]["user_id"], "dev-local-2");
    let (status, _) = call(
        &state,
        &owner,
        "set_member_role",
        json!({ "user_id": "dev-local-2", "role": "client", "projects": [first] }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, projects) = call(&state, &member, "list_projects", json!({})).await;
    assert_eq!(projects.as_array().unwrap().len(), 1);
    assert_eq!(projects[0]["id"], first);
    assert_eq!(
        call(&state, &member, "get_project", json!({ "id": first }))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        call(&state, &member, "get_project", json!({ "id": second }))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &state,
            &member,
            "project_dashboard",
            json!({ "project_id": second })
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &state,
            &member,
            "get_overview",
            json!({ "project_id": first, "domain": "ikinci.com" })
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&state, &member, "get_settings", json!({})).await.0,
        StatusCode::FORBIDDEN
    );
    let session = json_of(send(&state, get("/api/session", Some(&member.0))).await).await;
    assert_eq!(session["workspace"]["role"], "client");

    // A viewer reads everything and buys nothing.
    call(
        &state,
        &owner,
        "set_member_role",
        json!({ "user_id": "dev-local-2", "role": "viewer" }),
    )
    .await;
    assert_eq!(
        call(&state, &member, "list_projects", json!({}))
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let (status, refused) = call(
        &state,
        &member,
        "fetch_overview",
        json!({ "project_id": first }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    // Their assistant works in the workspace with the same limits.
    let (status, made) = call(
        &state,
        &member,
        "create_access_token",
        json!({ "name": "Claude", "workspace_id": "dev-local" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let token = made["token"].as_str().unwrap().to_owned();
    let projects = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "list_projects", "arguments": {} } });
    let answer_of = |body: Value| {
        let state = Arc::clone(&state);
        let token = token.clone();
        async move { json_of(send(&state, mcp_post(Some(&token), None, &body)).await).await }
    };
    let listed = answer_of(projects.clone()).await;
    assert_eq!(
        listed["result"]["structuredContent"]["projects"]
            .as_array()
            .unwrap()
            .len(),
        2,
        "{listed}"
    );
    let change = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "track_keywords", "arguments": { "project_id": first, "keywords": ["kahve makinesi"] } } });
    let refused = answer_of(change).await;
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert!(
        refused
            .to_string()
            .contains("(viewer) cannot use `track_keywords`"),
        "{refused}"
    );
    assert_eq!(
        call(
            &state,
            &owner,
            "create_access_token",
            json!({ "name": "x", "workspace_id": "dev-local-2" })
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );

    // Only the owner touches an admin; taking a member out sends them home and ends their token.
    call(
        &state,
        &owner,
        "set_member_role",
        json!({ "user_id": "dev-local-2", "role": "admin" }),
    )
    .await;
    let (_, admin_team) = call(&state, &member, "team", json!({})).await;
    assert!(admin_team["members"].is_array());
    assert_eq!(
        call(
            &state,
            &member,
            "invite_member",
            json!({ "email": "z@example.com", "role": "admin" })
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let (status, invited) = call(
        &state,
        &member,
        "invite_member",
        json!({ "email": "z@example.com", "role": "viewer" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{invited}");
    let id = invited["invitation"]["id"].clone();
    assert_eq!(
        call(&state, &member, "revoke_invitation", json!({ "id": id }))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &state,
            &member,
            "remove_member",
            json!({ "user_id": "dev-local-2" })
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &state,
            &owner,
            "remove_member",
            json!({ "user_id": "dev-local-2" })
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        send(&state, mcp_post(Some(&token), None, &projects))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let session = json_of(send(&state, get("/api/session", Some(&member.0))).await).await;
    assert_eq!(session["workspace"]["id"], "dev-local-2");
    assert_eq!(session["workspaces"].as_array().unwrap().len(), 1);
    assert_eq!(
        call(&state, &member, "list_projects", json!({})).await.1,
        json!([])
    );
}

#[tokio::test]
async fn an_invitation_can_be_declined_and_a_member_can_leave() {
    let dir = tempfile::tempdir().unwrap();
    let gateway: Arc<dyn octopuson_core::http::HttpTransport> = Arc::new(FakeTransport::new());
    let state = Arc::new(AppState::new(config(dir.path(), true), gateway).unwrap());
    let owner = signed_in(&state, false).await;
    let member = signed_in(&state, true).await;
    let (_, made) = call(
        &state,
        &owner,
        "invite_member",
        json!({ "email": "dev2@localhost", "role": "viewer" }),
    )
    .await;
    assert_eq!(made["mailed"], false, "no e-mail without a mail server");
    let token = invite_token(made["link"].as_str().unwrap());
    let declined = answer(&state, &member, &token, "decline").await;
    assert_eq!(declined.status(), StatusCode::OK);
    assert_eq!(
        send(&state, get(&format!("/invite/{token}"), Some(&member.0)))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );

    let (_, made) = call(
        &state,
        &owner,
        "invite_member",
        json!({ "email": "dev2@localhost", "role": "viewer" }),
    )
    .await;
    let token = invite_token(made["link"].as_str().unwrap());
    // Without the page's token the answer is refused.
    let forged = form(
        &format!("/invite/{token}"),
        &[("decision", "accept")],
        &[(header::COOKIE, &member.0)],
    );
    assert_eq!(send(&state, forged).await.status(), StatusCode::FORBIDDEN);
    answer(&state, &member, &token, "accept").await;
    assert_eq!(
        call(&state, &member, "leave_team", json!({})).await.0,
        StatusCode::OK
    );
    let session = json_of(send(&state, get("/api/session", Some(&member.0))).await).await;
    assert_eq!(session["workspace"]["id"], "dev-local-2");
    assert_eq!(
        call(&state, &member, "leave_team", json!({})).await.0,
        StatusCode::BAD_REQUEST
    );
}
