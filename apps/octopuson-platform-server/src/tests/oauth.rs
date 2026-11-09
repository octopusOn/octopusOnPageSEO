//! Assistants signing in with OAuth: discovery, registration, consent, tokens, ending.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, Response, StatusCode, header};
use base64::Engine as _;
use http_body_util::BodyExt as _;
use octopuson_core::http::testing::FakeTransport;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{ME, get, header_of, json_of, mcp_post, post, send, sign_in, state};
use crate::AppState;

const VERIFIER: &str = "a-verifier-long-enough-for-pkce-0123456789-abcdef";
const BACK: &str = "https://assistant.example/callback";

fn challenge() -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER.as_bytes()))
}

pub(super) fn encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

pub(super) fn form(
    uri: &str,
    fields: &[(&str, &str)],
    headers: &[(header::HeaderName, &str)],
) -> Request<Body> {
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields)
        .finish();
    let mut request =
        Request::post(uri).header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    for (name, value) in headers {
        request = request.header(name, *value);
    }
    request.body(Body::from(body)).unwrap()
}

fn json_request(uri: &str, body: &Value, address: &str) -> Request<Body> {
    Request::post(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-real-ip", address)
        .body(Body::from(body.to_string()))
        .unwrap()
}

pub(super) async fn text_of(response: Response<Body>) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The value of a hidden field of the consent page.
pub(super) fn hidden(html: &str, name: &str) -> String {
    let start = html.find(&format!("name=\"{name}\" value=\"")).unwrap() + name.len() + 15;
    html[start..].split('"').next().unwrap().to_owned()
}

fn query_of(location: &str) -> HashMap<String, String> {
    url::Url::parse(location)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect()
}

async fn register(state: &Arc<AppState>, body: &Value, address: &str) -> (StatusCode, Value) {
    let response = send(state, json_request("/oauth/register", body, address)).await;
    (response.status(), json_of(response).await)
}

/// A public assistant returning to [`BACK`].
async fn public_client(state: &Arc<AppState>) -> String {
    let (status, client) = register(
        state,
        &json!({ "client_name": "Test Assistant", "redirect_uris": [BACK], "token_endpoint_auth_method": "none" }),
        "198.51.100.1",
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{client}");
    client["client_id"].as_str().unwrap().to_owned()
}

fn authorize_uri(client_id: &str, redirect: &str, extra: &str) -> String {
    format!(
        "/oauth/authorize?response_type=code&client_id={}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state=st-1{extra}",
        encode(client_id),
        encode(redirect),
        challenge()
    )
}

/// Opens the consent page as `cookie` and answers it with `decision`: the response.
async fn consent(
    state: &Arc<AppState>,
    cookie: &str,
    client_id: &str,
    decision: &str,
) -> Response<Body> {
    let page = send(
        state,
        get(
            &authorize_uri(
                client_id,
                BACK,
                "&resource=http%3A%2F%2Flocalhost%3A8796%2Fmcp",
            ),
            Some(cookie),
        ),
    )
    .await;
    assert_eq!(page.status(), StatusCode::OK);
    let html = text_of(page).await;
    let fields = [
        ("request", hidden(&html, "request")),
        ("csrf", hidden(&html, "csrf")),
        ("decision", decision.to_owned()),
    ];
    let fields: Vec<(&str, &str)> = fields
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    send(
        state,
        form("/oauth/authorize", &fields, &[(header::COOKIE, cookie)]),
    )
    .await
}

/// Allows a connection and returns its code.
async fn code(state: &Arc<AppState>, cookie: &str, client_id: &str) -> String {
    let response = consent(state, cookie, client_id, "allow").await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = header_of(&response, header::LOCATION).remove(0);
    assert!(location.starts_with(BACK), "{location}");
    let query = query_of(&location);
    assert_eq!(query["state"], "st-1");
    assert_eq!(query["iss"], "http://localhost:8796");
    query["code"].clone()
}

async fn token(
    state: &Arc<AppState>,
    fields: &[(&str, &str)],
    headers: &[(header::HeaderName, &str)],
) -> (StatusCode, Value) {
    let response = send(state, form("/oauth/token", fields, headers)).await;
    if response.status() == StatusCode::OK {
        assert_eq!(header_of(&response, header::CACHE_CONTROL), ["no-store"]);
    }
    (response.status(), json_of(response).await)
}

async fn swap(state: &Arc<AppState>, client_id: &str, code: &str) -> (StatusCode, Value) {
    token(
        state,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", client_id),
            ("redirect_uri", BACK),
            ("code_verifier", VERIFIER),
            ("resource", "http://localhost:8796/mcp"),
        ],
        &[],
    )
    .await
}

async fn renew(state: &Arc<AppState>, client_id: &str, refresh: &str) -> (StatusCode, Value) {
    token(
        state,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh),
            ("client_id", client_id),
        ],
        &[],
    )
    .await
}

fn projects() -> Value {
    json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "list_projects", "arguments": {} } })
}

async fn mcp_status(state: &Arc<AppState>, token: &str) -> StatusCode {
    send(state, mcp_post(Some(token), None, &projects()))
        .await
        .status()
}

/// A development session's cookie.
pub(super) async fn dev_cookie(state: &Arc<AppState>) -> String {
    let response = send(state, get("/auth/dev?next=/", None)).await;
    let cookie = header_of(&response, header::SET_COOKIE)
        .into_iter()
        .find(|cookie| cookie.starts_with("octopuson_session="))
        .unwrap();
    cookie.split(';').next().unwrap().to_owned()
}

#[tokio::test]
async fn discovery_points_assistants_at_the_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path(), &Arc::new(FakeTransport::new()), false);
    for path in [
        "/.well-known/oauth-protected-resource",
        "/.well-known/oauth-protected-resource/mcp",
    ] {
        let response = send(&state, get(path, None)).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            header_of(&response, header::ACCESS_CONTROL_ALLOW_ORIGIN),
            ["*"]
        );
        let metadata = json_of(response).await;
        assert_eq!(metadata["resource"], "http://localhost:8796/mcp");
        assert_eq!(
            metadata["authorization_servers"],
            json!(["http://localhost:8796"])
        );
        assert_eq!(metadata["scopes_supported"], json!(["mcp"]));
    }
    let metadata =
        json_of(send(&state, get("/.well-known/oauth-authorization-server", None)).await).await;
    assert_eq!(metadata["issuer"], "http://localhost:8796");
    assert_eq!(
        metadata["authorization_endpoint"],
        "http://localhost:8796/oauth/authorize"
    );
    assert_eq!(
        metadata["token_endpoint"],
        "http://localhost:8796/oauth/token"
    );
    assert_eq!(
        metadata["registration_endpoint"],
        "http://localhost:8796/oauth/register"
    );
    assert_eq!(
        metadata["code_challenge_methods_supported"],
        json!(["S256"])
    );
    assert_eq!(metadata["client_id_metadata_document_supported"], true);
    assert_eq!(
        metadata["authorization_response_iss_parameter_supported"],
        true
    );
    let preflight = send(
        &state,
        Request::options("/oauth/token")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(preflight.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        header_of(&preflight, header::ACCESS_CONTROL_ALLOW_ORIGIN),
        ["*"]
    );

    // A 401 from /mcp says where to sign in; a token that cannot be used says so too.
    let response = send(&state, mcp_post(None, None, &projects())).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let challenge = header_of(&response, header::WWW_AUTHENTICATE).remove(0);
    assert!(
        challenge.contains(
            "resource_metadata=\"http://localhost:8796/.well-known/oauth-protected-resource/mcp\""
        ),
        "{challenge}"
    );
    assert!(
        challenge.contains("scope=\"mcp\"") && !challenge.contains("error="),
        "{challenge}"
    );
    let response = send(&state, mcp_post(Some("opa_not-a-token"), None, &projects())).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(header_of(&response, header::WWW_AUTHENTICATE)[0].contains("error=\"invalid_token\""));
}

#[tokio::test]
async fn assistants_register_with_safe_return_addresses() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path(), &Arc::new(FakeTransport::new()), false);
    let (status, client) = register(
        &state,
        &json!({ "client_name": "  Cursor\n  ", "token_endpoint_auth_method": "none",
            "redirect_uris": ["cursor://anysphere.cursor-retrieval/oauth/callback", "http://127.0.0.1/callback", "https://chat.example/back"] }),
        "198.51.100.1",
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(client["client_id"].as_str().unwrap().starts_with("opc_"));
    assert_eq!(client["client_name"], "Cursor");
    assert_eq!(client["token_endpoint_auth_method"], "none");
    assert!(client.get("client_secret").is_none());
    // Without a method the client is confidential (RFC 7591's default) and gets a secret.
    let (_, confidential) =
        register(&state, &json!({ "redirect_uris": [BACK] }), "198.51.100.1").await;
    assert_eq!(
        confidential["token_endpoint_auth_method"],
        "client_secret_basic"
    );
    assert!(
        confidential["client_secret"]
            .as_str()
            .unwrap()
            .starts_with("ops_")
    );
    assert_eq!(confidential["client_name"], "assistant.example");

    // Refused registrations count against the address too, so each comes from its own.
    for (n, (body, error)) in [
        (
            json!({ "redirect_uris": ["http://chat.example/back"] }),
            "invalid_redirect_uri",
        ),
        (
            json!({ "redirect_uris": ["javascript:alert(1)"] }),
            "invalid_redirect_uri",
        ),
        (
            json!({ "redirect_uris": ["https://chat.example/back#part"] }),
            "invalid_redirect_uri",
        ),
        (json!({ "redirect_uris": [] }), "invalid_redirect_uri"),
        (
            json!({ "redirect_uris": vec![BACK; 11] }),
            "invalid_redirect_uri",
        ),
        (
            json!({ "redirect_uris": [BACK], "token_endpoint_auth_method": "private_key_jwt" }),
            "invalid_client_metadata",
        ),
        (json!("not an object"), "invalid_client_metadata"),
    ]
    .into_iter()
    .enumerate()
    {
        let (status, answer) = register(&state, &body, &format!("203.0.113.{n}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(answer["error"], error, "{body}");
    }
    // Five registrations a minute from one address.
    for _ in 0..3 {
        assert_eq!(
            register(&state, &json!({ "redirect_uris": [BACK] }), "198.51.100.1")
                .await
                .0,
            StatusCode::CREATED
        );
    }
    let (status, answer) =
        register(&state, &json!({ "redirect_uris": [BACK] }), "198.51.100.1").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(answer["error"], "temporarily_unavailable");
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // every refusal of the consent page, then its answers
async fn the_consent_page_refuses_what_it_cannot_trust() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path(), &Arc::new(FakeTransport::new()), true);
    let client_id = public_client(&state).await;

    // Unknown assistants and return addresses get a page, and nothing is sent anywhere.
    for uri in [
        authorize_uri("opc_nobody", BACK, ""),
        authorize_uri(&client_id, "https://evil.example/callback", ""),
    ] {
        let response = send(&state, get(&uri, None)).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{uri}");
        assert_eq!(header_of(&response, header::LOCATION), Vec::<String>::new());
        assert!(
            text_of(response)
                .await
                .contains("<h1>This connection cannot go on</h1>")
        );
    }
    // Other mistakes are explained here too: anyone can register a return address, so the
    // browser is never sent there before the visitor chose.
    let plain = authorize_uri(&client_id, BACK, "").replace("method=S256", "method=plain");
    let other_server = authorize_uri(
        &client_id,
        BACK,
        "&resource=https%3A%2F%2Fother.example%2Fmcp",
    );
    let no_pkce = format!(
        "/oauth/authorize?response_type=code&client_id={client_id}&redirect_uri={}&state=s",
        encode(BACK)
    );
    let token_flow =
        authorize_uri(&client_id, BACK, "").replace("response_type=code", "response_type=token");
    for (uri, error) in [
        (plain, "invalid_request"),
        (no_pkce, "invalid_request"),
        (other_server, "invalid_target"),
        (token_flow, "unsupported_response_type"),
    ] {
        let response = send(&state, get(&uri, None)).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{uri}");
        assert_eq!(header_of(&response, header::LOCATION), Vec::<String>::new());
        assert!(
            text_of(response)
                .await
                .contains(&format!("(<strong>{error}: ")),
            "{uri}"
        );
    }

    // A visitor who is not signed in signs in first and comes back to the same request.
    let uri = authorize_uri(&client_id, BACK, "");
    let response = send(&state, get(&uri, None)).await;
    let location = header_of(&response, header::LOCATION).remove(0);
    assert!(location.starts_with("/auth/dev?next="), "{location}");
    let next = query_of(&format!("http://localhost{location}"))["next"].clone();
    assert_eq!(next, uri);

    // Names are shown as text; a program on this computer gets a warning.
    let (_, local) = register(
        &state,
        &json!({ "client_name": "<script>alert(1)</script>", "token_endpoint_auth_method": "none", "redirect_uris": ["http://127.0.0.1/callback"] }),
        "198.51.100.3",
    )
    .await;
    let cookie = dev_cookie(&state).await;
    let local_id = local["client_id"].as_str().unwrap();
    let page = send(
        &state,
        get(
            &authorize_uri(local_id, "http://127.0.0.1:53682/callback", ""),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(page.status(), StatusCode::OK);
    let html = text_of(page).await;
    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("a program on this computer (<strong>localhost</strong>)"));
    assert!(html.contains("class=\"warn\""));
    let turkish = Request::get(authorize_uri(&client_id, BACK, ""))
        .header(header::COOKIE, &cookie)
        .header(header::ACCEPT_LANGUAGE, "de;q=0.5, tr-TR")
        .body(Body::empty())
        .unwrap();
    let html = text_of(send(&state, turkish).await).await;
    assert!(html.contains("<html lang=\"tr\">") && html.contains("İzin ver"));

    // Saying no goes back with access_denied; the page works once, for its own account only.
    let response = consent(&state, &cookie, &client_id, "deny").await;
    let query = query_of(&header_of(&response, header::LOCATION)[0]);
    assert_eq!(query["error"], "access_denied");
    assert_eq!(query["state"], "st-1");
    let page = text_of(
        send(
            &state,
            get(&authorize_uri(&client_id, BACK, ""), Some(&cookie)),
        )
        .await,
    )
    .await;
    let request = hidden(&page, "request");
    let missing_csrf = form(
        "/oauth/authorize",
        &[("request", &request), ("decision", "allow")],
        &[(header::COOKIE, &cookie)],
    );
    assert_eq!(
        send(&state, missing_csrf).await.status(),
        StatusCode::FORBIDDEN
    );
    let csrf = hidden(&page, "csrf");
    let allowed = form(
        "/oauth/authorize",
        &[
            ("request", &request),
            ("csrf", &csrf),
            ("decision", "allow"),
        ],
        &[(header::COOKIE, &cookie)],
    );
    assert_eq!(send(&state, allowed).await.status(), StatusCode::SEE_OTHER);
    let again = form(
        "/oauth/authorize",
        &[
            ("request", &request),
            ("csrf", &csrf),
            ("decision", "allow"),
        ],
        &[(header::COOKIE, &cookie)],
    );
    assert_eq!(send(&state, again).await.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // a connection's whole life: allowed, used, renewed, ended
async fn an_assistant_signs_in_and_uses_the_tools() {
    let dir = tempfile::tempdir().unwrap();
    let gateway = Arc::new(
        FakeTransport::new()
            .reply(
                200,
                r#"{"access_token":"oct_web_token","token_type":"Bearer"}"#,
            )
            .reply(200, ME),
    );
    let state = state(dir.path(), &gateway, false);
    let cookie = sign_in(&state).await;
    let session = json_of(send(&state, get("/api/session", Some(&cookie))).await).await;
    let csrf = session["csrf"].as_str().unwrap().to_owned();
    let call = |command: &str, body: Value| {
        let state = Arc::clone(&state);
        let request = post(&format!("/api/call/{command}"), &cookie, Some(&csrf), &body);
        async move {
            let response = send(&state, request).await;
            (response.status(), json_of(response).await)
        }
    };
    let client_id = public_client(&state).await;

    // The page shows who asks and where it returns.
    let page = text_of(
        send(
            &state,
            get(&authorize_uri(&client_id, BACK, ""), Some(&cookie)),
        )
        .await,
    )
    .await;
    assert!(
        page.contains("<strong>Test Assistant</strong> wants to use your GEO-SEO Platform account")
    );
    assert!(page.contains("you go back to <strong>assistant.example</strong>"));
    assert!(page.contains("<strong>a@example.com</strong>"));

    // A wrong verifier spends the code.
    let first = code(&state, &cookie, &client_id).await;
    let (status, answer) = token(
        &state,
        &[
            ("grant_type", "authorization_code"),
            ("code", &first),
            ("client_id", &client_id),
            ("code_verifier", &"b".repeat(43)),
        ],
        &[],
    )
    .await;
    assert_eq!(
        (status, answer["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_grant"))
    );
    assert_eq!(
        swap(&state, &client_id, &first).await.1["error"],
        "invalid_grant"
    );

    // The right one gets tokens for /mcp, which call the tools.
    let second = code(&state, &cookie, &client_id).await;
    let (status, tokens) = swap(&state, &client_id, &second).await;
    assert_eq!(status, StatusCode::OK, "{tokens}");
    let access = tokens["access_token"].as_str().unwrap().to_owned();
    let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();
    assert!(access.starts_with("opa_") && refresh.starts_with("opr_"));
    assert_eq!(tokens["token_type"], "Bearer");
    assert_eq!(tokens["expires_in"], 3600);
    assert_eq!(tokens["scope"], "mcp");
    let answer = json_of(send(&state, mcp_post(Some(&access), None, &projects())).await).await;
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    let (_, listed) = call("list_connected_assistants", json!({})).await;
    assert_eq!(listed.as_array().unwrap().len(), 1);
    assert_eq!(listed[0]["name"], "Test Assistant");
    assert_eq!(listed[0]["host"], "assistant.example");
    assert_eq!(listed[0]["verified"], false);
    assert!(listed[0]["last_used_at"].is_i64());
    assert!(!listed.to_string().contains("opa_"));

    // A code used twice ends the connection it made.
    assert_eq!(
        swap(&state, &client_id, &second).await.1["error"],
        "invalid_grant"
    );
    assert_eq!(mcp_status(&state, &access).await, StatusCode::UNAUTHORIZED);

    // Refresh tokens are new at every use; an old one coming back ends the connection.
    let (_, tokens) = swap(&state, &client_id, &code(&state, &cookie, &client_id).await).await;
    let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();
    let (status, renewed) = renew(&state, &client_id, &refresh).await;
    assert_eq!(status, StatusCode::OK, "{renewed}");
    let renewed_access = renewed["access_token"].as_str().unwrap().to_owned();
    assert_ne!(renewed["refresh_token"], tokens["refresh_token"]);
    assert_eq!(mcp_status(&state, &renewed_access).await, StatusCode::OK);
    assert_eq!(
        renew(
            &state,
            "opc_someone_else",
            renewed["refresh_token"].as_str().unwrap()
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let (status, reused) = renew(&state, &client_id, &refresh).await;
    assert_eq!(
        (status, reused["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_grant"))
    );
    assert_eq!(
        mcp_status(&state, &renewed_access).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        renew(
            &state,
            &client_id,
            renewed["refresh_token"].as_str().unwrap()
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    // Settings and the assistant itself can end a connection.
    let (_, tokens) = swap(&state, &client_id, &code(&state, &cookie, &client_id).await).await;
    let (_, listed) = call("list_connected_assistants", json!({})).await;
    let (status, _) = call("disconnect_assistant", json!({ "id": "nothing" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call("disconnect_assistant", json!({ "id": listed[0]["id"] })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        mcp_status(&state, tokens["access_token"].as_str().unwrap()).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        renew(
            &state,
            &client_id,
            tokens["refresh_token"].as_str().unwrap()
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (_, tokens) = swap(&state, &client_id, &code(&state, &cookie, &client_id).await).await;
    let revoked = send(
        &state,
        form(
            "/oauth/revoke",
            &[
                ("token", tokens["refresh_token"].as_str().unwrap()),
                ("client_id", &client_id),
            ],
            &[],
        ),
    )
    .await;
    assert_eq!(revoked.status(), StatusCode::OK);
    assert_eq!(
        mcp_status(&state, tokens["access_token"].as_str().unwrap()).await,
        StatusCode::UNAUTHORIZED
    );

    // The database keeps hashes only; signing the account out stops its connections.
    let (_, tokens) = swap(&state, &client_id, &code(&state, &cookie, &client_id).await).await;
    let access = tokens["access_token"].as_str().unwrap().to_owned();
    assert_eq!(mcp_status(&state, &access).await, StatusCode::OK);
    let stored = std::fs::read(dir.path().join("server.duckdb")).unwrap_or_default();
    let stored = String::from_utf8_lossy(&stored);
    assert!(
        !stored.contains(&access) && !stored.contains(tokens["refresh_token"].as_str().unwrap())
    );
    state
        .accounts
        .get("u_123")
        .unwrap()
        .platform
        .workspace()
        .set_account_token(None)
        .unwrap();
    assert_eq!(mcp_status(&state, &access).await, StatusCode::UNAUTHORIZED);
    let (status, answer) = renew(
        &state,
        &client_id,
        tokens["refresh_token"].as_str().unwrap(),
    )
    .await;
    assert_eq!(
        (status, answer["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_grant"))
    );
}

#[tokio::test]
async fn confidential_assistants_prove_their_secret() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path(), &Arc::new(FakeTransport::new()), true);
    let (_, client) = register(
        &state,
        &json!({ "client_name": "Chat", "redirect_uris": [BACK] }),
        "198.51.100.1",
    )
    .await;
    let id = client["client_id"].as_str().unwrap().to_owned();
    let secret = client["client_secret"].as_str().unwrap().to_owned();
    let cookie = dev_cookie(&state).await;
    let fields = |code: &str| {
        vec![
            ("grant_type", "authorization_code".to_owned()),
            ("code", code.to_owned()),
            ("redirect_uri", BACK.to_owned()),
            ("code_verifier", VERIFIER.to_owned()),
        ]
    };
    let code_one = code(&state, &cookie, &id).await;
    let mut without = fields(&code_one);
    without.push(("client_id", id.clone()));
    let without: Vec<(&str, &str)> = without
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    let (status, answer) = token(&state, &without, &[]).await;
    assert_eq!(
        (status, answer["error"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("invalid_client"))
    );
    let basic = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!(
            "{}:{}",
            encode(&id),
            encode("ops_wrong")
        ))
    );
    let code_two = code(&state, &cookie, &id).await;
    let plain = fields(&code_two);
    let plain: Vec<(&str, &str)> = plain
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    let response = send(
        &state,
        form("/oauth/token", &plain, &[(header::AUTHORIZATION, &basic)]),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(header_of(&response, header::WWW_AUTHENTICATE)[0].starts_with("Basic"));
    // The failed attempts did not spend the codes.
    let basic = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!(
            "{}:{}",
            encode(&id),
            encode(&secret)
        ))
    );
    assert_eq!(
        token(&state, &plain, &[(header::AUTHORIZATION, &basic)])
            .await
            .0,
        StatusCode::OK
    );
    let mut posted = fields(&code_one);
    posted.push(("client_id", id.clone()));
    posted.push(("client_secret", secret.clone()));
    let posted: Vec<(&str, &str)> = posted
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    assert_eq!(token(&state, &posted, &[]).await.0, StatusCode::OK);
}

#[tokio::test]
async fn assistants_described_at_their_own_address() {
    let dir = tempfile::tempdir().unwrap();
    let document = "https://claude.example/oauth/client.json";
    let documents = Arc::new(
        FakeTransport::new()
            .reply(200, json!({ "client_id": document, "client_name": "Claude", "redirect_uris": [BACK], "token_endpoint_auth_method": "none" }).to_string())
            .reply(200, json!({ "client_id": "https://elsewhere.example/c.json", "client_name": "Fake", "redirect_uris": [BACK] }).to_string()),
    );
    let state = {
        let gateway: Arc<dyn octopuson_core::http::HttpTransport> = Arc::new(FakeTransport::new());
        let built = AppState::new(super::config(dir.path(), true), gateway).unwrap();
        Arc::new(built.with_documents(documents.clone()))
    };
    let cookie = dev_cookie(&state).await;
    let page = text_of(
        send(
            &state,
            get(&authorize_uri(document, BACK, ""), Some(&cookie)),
        )
        .await,
    )
    .await;
    assert!(
        page.contains("Verified address: <strong>claude.example</strong>"),
        "{page}"
    );
    assert!(!page.contains("class=\"warn\""));
    let code = code(&state, &cookie, document).await;
    let (status, tokens) = swap(&state, document, &code).await;
    assert_eq!(status, StatusCode::OK, "{tokens}");
    // The description was read once and kept.
    assert_eq!(documents.requests().len(), 1);
    assert_eq!(documents.requests()[0].url, document);
    let connected = state.store.oauth_grants("dev-local").unwrap();
    assert_eq!(
        (
            connected[0].name.as_str(),
            connected[0].host.as_str(),
            connected[0].verified
        ),
        ("Claude", "claude.example", true)
    );

    // A description that is not its own address's is refused.
    let other = "https://other.example/client.json";
    let response = send(&state, get(&authorize_uri(other, BACK, ""), Some(&cookie))).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(
        text_of(response)
            .await
            .contains("its client_id is not its own address")
    );
    for bad in [
        "https://192.0.2.1/client.json",
        "https://claude.example/",
        "http://claude.example/client.json",
    ] {
        let response = send(&state, get(&authorize_uri(bad, BACK, ""), Some(&cookie))).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(documents.requests().len(), 2);
}

#[test]
fn connections_are_capped_and_tidied_away() {
    use crate::oauth::store::{Client, MAX_GRANTS, NewGrant, Tokens};
    use crate::store::ServerStore;

    let dir = tempfile::tempdir().unwrap();
    let store = ServerStore::open(dir.path()).unwrap();
    let client = Client {
        id: "opc_one".to_owned(),
        secret_hash: None,
        name: "One".to_owned(),
        uri: None,
        redirect_uris: vec![BACK.to_owned()],
        auth_method: "none".to_owned(),
        created_at: 1_000,
    };
    store.add_oauth_client(&client).unwrap();
    assert_eq!(store.oauth_client("opc_one").unwrap(), Some(client));
    let grant = |n: usize| NewGrant {
        id: format!("g{n:02}"),
        user_id: "u".to_owned(),
        client_id: "opc_one".to_owned(),
        client_name: "One".to_owned(),
        client_host: "assistant.example".to_owned(),
        verified: false,
        scope: "mcp".to_owned(),
        resource: "http://localhost:8796/mcp".to_owned(),
        workspace_id: None,
    };
    for n in 0..=MAX_GRANTS {
        let (access, refresh) = (format!("opa_{n}"), format!("opr_{n}"));
        let now = 2_000 + i64::try_from(n).unwrap();
        let tokens = Tokens {
            access: &access,
            access_until: now + 3_600,
            refresh: &refresh,
            refresh_until: now + 86_400,
        };
        store.add_oauth_grant(&grant(n), tokens, now).unwrap();
    }
    // The one used longest ago went, with its token.
    let kept = store.oauth_grants("u").unwrap();
    assert_eq!(kept.len(), MAX_GRANTS);
    assert!(kept.iter().all(|grant| grant.id != "g00"));
    assert_eq!(store.oauth_bearer("opa_0", 2_100).unwrap(), None);
    assert_eq!(
        store
            .oauth_bearer("opa_1", 2_100)
            .unwrap()
            .unwrap()
            .grant_id,
        "g01"
    );

    // Access tokens expire first, connections when their refresh token does; then the
    // registration goes once unused for 90 days.
    assert!(store.drop_expired_oauth(10_000).unwrap() > 0);
    assert_eq!(store.oauth_bearer("opa_1", 2_100).unwrap(), None);
    assert_eq!(store.oauth_grants("u").unwrap().len(), MAX_GRANTS);
    store.drop_expired_oauth(100_000).unwrap();
    assert_eq!(store.oauth_grants("u").unwrap(), Vec::new());
    assert!(store.oauth_client("opc_one").unwrap().is_some());
    store.drop_expired_oauth(1_000 + 90 * 24 * 3_600).unwrap();
    assert_eq!(store.oauth_client("opc_one").unwrap(), None);
}

#[tokio::test]
async fn a_member_connects_an_assistant_to_a_shared_workspace() {
    use crate::teams::permissions::Role;
    use crate::teams::store::Member;

    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path(), &Arc::new(FakeTransport::new()), true);
    // The development account is an editor in another account's workspace with one project.
    let owner = state.accounts.get("u_owner").unwrap();
    owner
        .platform
        .call(
            "create_project",
            json!({ "spec": { "domain": "ornekmagaza.com", "country": "tr", "language": "tr" } }),
        )
        .unwrap();
    state.store.set_team_name("u_owner", "Ajans").unwrap();
    let member = Member {
        user_id: "dev-local".to_owned(),
        email: Some("dev@localhost".to_owned()),
        role: Role::Editor,
        projects: Vec::new(),
        joined_at: 1,
    };
    state
        .store
        .add_member("u_owner", &member, "u_owner")
        .unwrap();
    let cookie = dev_cookie(&state).await;
    let client_id = public_client(&state).await;

    let page = text_of(
        send(
            &state,
            get(&authorize_uri(&client_id, BACK, ""), Some(&cookie)),
        )
        .await,
    )
    .await;
    assert!(page.contains("Which workspace should it use?"), "{page}");
    assert!(page.contains("value=\"dev-local\" checked> My own workspace"));
    assert!(page.contains("value=\"u_owner\"> Ajans · Editor"));
    let fields = [
        ("request", hidden(&page, "request")),
        ("csrf", hidden(&page, "csrf")),
        ("workspace", "u_owner".to_owned()),
        ("decision", "allow".to_owned()),
    ];
    let fields: Vec<(&str, &str)> = fields
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    let response = send(
        &state,
        form("/oauth/authorize", &fields, &[(header::COOKIE, &cookie)]),
    )
    .await;
    let code = query_of(&header_of(&response, header::LOCATION)[0])["code"].clone();
    let (_, tokens) = swap(&state, &client_id, &code).await;
    let access = tokens["access_token"].as_str().unwrap();
    let answer = json_of(send(&state, mcp_post(Some(access), None, &projects())).await).await;
    assert_eq!(
        answer["result"]["structuredContent"]["projects"][0]["domain"], "ornekmagaza.com",
        "{answer}"
    );
    assert_eq!(
        state.store.oauth_grants("dev-local").unwrap()[0]
            .workspace_id
            .as_deref(),
        Some("u_owner")
    );

    // Leaving the team ends the connection made for it.
    state.store.remove_member("u_owner", "dev-local").unwrap();
    assert_eq!(mcp_status(&state, access).await, StatusCode::UNAUTHORIZED);
}
