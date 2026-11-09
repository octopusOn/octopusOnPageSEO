# ADR 0090 — Teams: a workspace shared with members

- Status: accepted
- Date: 2026-11-10
- Builds on: ADR 0077 (the platform), the web server (`apps/octopuson-platform-server`) and its assistant sign-in (ADR 0089).

## Context
On the web every account has one workspace: its folder (`users/<user_id>/`) holds the projects, the sealed own keys and the OctopusOn SEO token that pays credits. An agency cannot let its staff or its clients work in it without sharing one sign-in.

The owner chose on 2026-11-10:
- **Model:** share the workspace. Members work in the owner's projects with the owner's sources; payments do not change.
- **Roles:** owner, admin, editor, viewer and client (a client sees only the projects opened to them, and their reports).
- **Invitations:** a link bound to an e-mail address.
- **Scope:** the web and AI assistants. The desktop keeps syncing with the account's own workspace.

## Decision
- **A workspace is known by its owner's account id.** Nothing moves: its folder, keys, credits, schedule and report links stay the owner's.
  - **Members.** Kept in `server.duckdb` (`members`, `team_names`, `invitations`).
  - **Sessions.** A session works in one workspace at a time (`sessions.workspace_id`; empty is the account's own).
  - **Checks.** Every request checks the membership again. When it ended, the session goes back to the account's own workspace and the request gets `403 forbidden`.
  - **What runs in the session's workspace.**
    - commands and their job events;
    - schedule notes;
    - report links;
    - Google's return, which needs a role that may connect it.
- **Every command has a class** (`teams/permissions.rs`), and a test keeps every command of the router in one:
  - **read**: reading, exports and prices;
  - **work**: free changes;
  - **spend**: buying data, starting paid work, e-mailing reports, the AI writer and the assistant chat;
  - **admin**: sources, keys, budgets, Google, the writing server, settings, deleting a project;
  - **personal**: the owner's own OctopusOn SEO account and desktop sync.

  A command without a class is open to the owner only.
- **Roles.**

  | Role | May |
  |---|---|
  | Owner | everything; only the owner makes or changes admins |
  | Admin | read, work, spend, admin; manages members other than admins |
  | Editor | read, work, spend (within the workspace's monthly budgets) |
  | Viewer | read, on every project |
  | Client | the commands of `CLIENT`, on the projects opened to them |
- **The client list is checked against the code.** A survey of every read command (file and line) found three ways to read outside a project, and the client list leaves them all out:
  1. **Research reads by a domain or keyword.** The kept answers' key has no project (`fetch.rs:46`, `cache.rs:111`), so another project's domain would read its data.
  2. **Some ids are not checked against the project:** `content_brief`, `content_writing_estimate`, `list_keywords`, `cluster_keyword_list`.
  3. **Some reads span every project:** `list_alerts` and its counts, `snapshot_progress`, `google_properties`.

  **What a client gets.**
  - **Project-scoped commands.** Every command on the list takes the project. Every other id it takes is checked by the command itself (`WHERE project_id = ? AND id = ?`). The gate requires the project argument to be one of the client's.
  - **Filtered lists.** `list_projects`, `list_jobs` and the event stream are cut down to the client's projects.
  - **Internal work stays hidden:** project memory, opportunities, report recipients.
- **Exceptions and corrections found by the survey.**
  - **`report_pdf` stays open to viewers and clients.** On the web it uses the month's free PDFs, then credits. Downloading a report is the point of those roles, so this is an exception on purpose.
  - **`check_alerts` is work**, since it adds alerts and sends notifications.
  - **`score_content` is work**, since it saves a score.
  - **`draft_review_reply` is spend**, since it uses the AI key.
- **One gate.** `teams::gate::Gate` wraps the platform as a `mcp::Commands`, and both the web's `/api/call` and the MCP tools go through it. `McpServer::with_commands` takes it, so an assistant has exactly its person's role.
  - **Refusals.** They are `ErrorCode::Forbidden` (HTTP 403).
  - **Interface.** It hides what a role would be refused:
    - pages by role;
    - Sources for editors and below;
    - paid buttons (a note instead);
    - the assistant chat for viewers and clients;
    - alerts and search for clients.

    The server decides either way.
- **Invitations.**
  - **Making one.** An admin or the owner gives an e-mail address, a role and, for a client, projects. Limits: 20 members and 20 waiting invitations per workspace.
  - **The link.** It is `/invite/<token>`: 7 days, once, stored as a hash. It is shown to copy and e-mailed in the inviter's language when the server has SMTP.
  - **The invitation page.**
    - It signs the visitor in first.
    - It is in Turkish, English, German or Spanish, has no script and is CSRF protected.
    - It accepts only an account whose e-mail is the invited one. Otherwise it shows the invited address masked.
  - **After accepting.** The session moves to the workspace.
  - **Taking back and leaving.** An admin can take an invitation back. A member can leave, and an admin can remove them.
- **Removing a member ends everything that let them in.**
  - their sessions there go back to their own workspace;
  - their access tokens and assistant connections made for that workspace are deleted.
- **Assistants.**
  - **Workspace choice.** An access token (`access_tokens.workspace_id`) and an assistant connection (`oauth_grants.workspace_id`) are made for one workspace. Settings and the consent page offer the choice when there is more than one.
  - **Checks.** The MCP endpoint checks the membership and role at every request.
- **Development.** `/auth/dev?as=2` signs in as a second development account (loopback only), to try teams locally.

## Consequences
- **No migration.** Columns are added with `ADD COLUMN IF NOT EXISTS`, and existing accounts are owners of their workspaces.
- **Who pays.** The owner's credits and keys pay for members, within the workspace's monthly budgets. There are no per-member budgets yet.
- **The desktop.** It does not see shared workspaces.
- **Later.** Per-member budgets, an activity log ("who did what"), and the desktop choosing a shared workspace.
