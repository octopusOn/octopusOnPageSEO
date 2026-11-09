# ADR 0089 — Assistants sign in to the web platform (OAuth for MCP)

- Status: accepted
- Date: 2026-11-09
- Builds on: ADR 0077 (the platform), the web MCP server (`apps/octopuson-platform-server/src/mcp.rs`) and the sign-in with the OctopusOn SEO account (`auth.rs`).

## Context
Assistants reach the web version at `https://app.octopuson.com/mcp` with a personal access token (`opt_…`). Each person makes it under Settings, copies it once, and pastes it into the assistant's settings as a header. That suits Claude Code or Cursor. It does not suit ChatGPT and Claude.ai, whose custom connectors take only an address and sign in with OAuth, as the MCP authorization spec (2025-11-25) describes.

The owner chose this on 2026-11-09 ("Web asistanı girişi"): assistants connect by signing in with the OctopusOn SEO account, without a token to copy.

## Decision
- **Where.** The platform server is its own authorization server for `/mcp`. Both sit on the same origin, so there is one issuer and no tokens cross services. The account site (my.octopuson.com) stays the place people sign in; the server's usual sign-in sends them there.
- **Discovery.**
  - `/.well-known/oauth-protected-resource` and `/.well-known/oauth-protected-resource/mcp` (RFC 9728) return the resource `<public>/mcp`, this server as its authorization server, and the scope `mcp`.
  - `/.well-known/oauth-authorization-server` (RFC 8414) lists:
    - the endpoints;
    - `S256` as the only PKCE method;
    - `client_id_metadata_document_supported`;
    - `authorization_response_iss_parameter_supported`.
  - A `401` from `/mcp` carries `WWW-Authenticate: Bearer resource_metadata="…", scope="mcp"`, plus `error="invalid_token"` when a token came but cannot be used.
- **Who the assistant is.**
  - **Registration.** An assistant registers at `/oauth/register` (RFC 7591).
    - Return addresses: https, `http://localhost`, `127.0.0.1` or `[::1]` on any port (RFC 8252), or a program's own scheme such as `cursor://`. `javascript:`, `data:`, `file:` and the like are refused.
    - A client asking for `none` gets no secret; otherwise, as RFC 7591 says, it gets an `ops_` secret.
    - Five registrations a minute per address and thirty in all. There are at most 10,000 registrations, and ones unused for 90 days with no connection are removed.
  - **Description.** An assistant may instead use the https address of its own description as its client id (a client ID metadata document). The server reads it:
    - public addresses only, 5 seconds, 16 KB;
    - its `client_id` must be its own address;
    - its `token_endpoint_auth_method` must be `none`.
    - It is kept for an hour. The consent page then shows its host as verified.
- **Consent, every time.**
  - **Signing in.** `/oauth/authorize` checks the client, the return address, `response_type`, PKCE and `resource` before anything is sent anywhere. A mistake gets a page that explains it, and the browser is not sent on: anyone can register a return address, so an automatic error redirect would make the endpoint an open redirector (RFC 9700, 4.11.2). Only the visitor's own choice goes back: the code, or `access_denied` for **Cancel**, both with `iss` (RFC 9207). A visitor who is not signed in goes through `/auth/login` and comes back to the same request.
  - **What the page shows.**
    - who asks (a registered name is marked as unchecked);
    - where the browser returns;
    - the account;
    - what the assistant may do: read, change what the tools allow, buy only after the price is approved in the conversation.
  - **Warning.** A local program or an unchecked name adds a warning to allow it only if the visitor started the connection.
  - **Protection.** The page has no script and is CSRF protected with the session's token. It cannot be framed (`frame-ancestors 'none'`).
  - **Why every time.** Connecting is rare, and a remembered consent would let a look-alike client skip the page.
- **Tokens.**
  - **Code.** One use, 5 minutes, bound to the client, the return address, the PKCE challenge and the resource. A code used twice ends the connection it made.
  - **Access token.** `opa_`, one hour.
  - **Refresh token.** `opr_`, 30 days.
    - **Renewal.** It is replaced at every use (OAuth 2.1 for public clients). A replaced one coming back ends the connection.
    - **Resource.** Tokens are for `<public>/mcp` only (RFC 8707); another `resource` is refused with `invalid_target`.
  - **Storage.** `server.duckdb` keeps SHA-256 hashes only, as for sessions and personal tokens. Consent pages and codes waiting live in memory.
- **Same rights as a personal token.** An access token stands for its account with the same tools. Paid tools still answer `needs_approval` until the user approves the price in the conversation. Like personal tokens, it stops when its account's OctopusOn SEO token is revoked on the account site.
  - **One scope (`mcp`).** Finer scopes (read only, spending) can come later. The spending rule already lives in the tools.
- **Ending a connection.**
  - **Settings.** Settings → AI assistants lists the connected assistants: name, address or verified address, when connected, when last used. **Disconnect** ends one at once.
  - **The assistant.** It can end its own at `/oauth/revoke` (RFC 7009).
  - **Limit.** An account keeps at most 20 connections; a new one pushes out the one used longest ago.
- **Personal access tokens stay** for assistants that cannot sign in.
- **Cleanup.** The server's minute tick also removes expired sessions, tokens and connections.

## Consequences
- **Adding an assistant.** ChatGPT and Claude.ai add the platform as a custom connector with only `https://app.octopuson.com/mcp`. Cursor, Codex and Claude Code discover the sign-in by themselves.
- **Before it works for real.** The server must be deployed (after approval), and Cloudflare must let the assistants' servers reach `/.well-known/*`, `/oauth/*` and `/mcp` (no bot challenge on these paths). nginx already passes every path to the server.
- **Restarts.** A restart drops consent pages and codes in progress; the assistant starts the sign-in again. Connections and tokens are kept.
- **Later.** The owner can add finer scopes, remembered consent for verified clients, or a list of trusted client hosts.
