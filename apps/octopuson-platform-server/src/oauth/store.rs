//! The OAuth side of the server's database: the assistants that registered, the connections
//! people allowed, and their access tokens. Tokens are kept as their SHA-256 only, like
//! sessions and personal access tokens.

use duckdb::params;

use crate::store::{ServerStore, StoreError, session_hash};

/// The tables, created when the database opens.
pub(crate) const TABLES: &str = "CREATE TABLE IF NOT EXISTS oauth_clients (
        id VARCHAR PRIMARY KEY,
        secret_hash VARCHAR,
        name VARCHAR NOT NULL,
        uri VARCHAR,
        redirect_uris VARCHAR NOT NULL,
        auth_method VARCHAR NOT NULL,
        created_at BIGINT NOT NULL,
        last_used_at BIGINT
    );
    CREATE TABLE IF NOT EXISTS oauth_grants (
        id VARCHAR PRIMARY KEY,
        user_id VARCHAR NOT NULL,
        client_id VARCHAR NOT NULL,
        client_name VARCHAR NOT NULL,
        client_host VARCHAR NOT NULL,
        verified BOOLEAN NOT NULL,
        scope VARCHAR NOT NULL,
        resource VARCHAR NOT NULL,
        refresh_hash VARCHAR NOT NULL,
        previous_refresh_hash VARCHAR,
        refresh_expires_at BIGINT NOT NULL,
        created_at BIGINT NOT NULL,
        last_used_at BIGINT
    );
    CREATE TABLE IF NOT EXISTS oauth_tokens (
        hash VARCHAR PRIMARY KEY,
        grant_id VARCHAR NOT NULL,
        expires_at BIGINT NOT NULL
    );";

/// Connections an account keeps at most; a new one pushes out the one used longest ago.
pub const MAX_GRANTS: usize = 20;

/// Seconds a registration nobody connected with is kept after it was last used.
const UNUSED_CLIENT: i64 = 90 * 24 * 3600;

/// An assistant that registered itself (RFC 7591).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    /// `opc_…`.
    pub id: String,
    /// SHA-256 of its secret; `None` for a public client (PKCE only).
    pub secret_hash: Option<String>,
    /// The name it gave; nobody checked it.
    pub name: String,
    /// Its home page, as it gave it.
    pub uri: Option<String>,
    /// Where it may be sent back.
    pub redirect_uris: Vec<String>,
    /// `none`, `client_secret_basic` or `client_secret_post`.
    pub auth_method: String,
    /// Unix seconds.
    pub created_at: i64,
}

/// What a connection is made of, as the consent page settled it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewGrant {
    /// Public id of the connection.
    pub id: String,
    /// The account that allowed it.
    pub user_id: String,
    /// The assistant.
    pub client_id: String,
    /// Its name as shown on the consent page.
    pub client_name: String,
    /// The address it returns to, or its verified address.
    pub client_host: String,
    /// Whether `client_host` was checked (a client id metadata document's address).
    pub verified: bool,
    /// Granted scope.
    pub scope: String,
    /// The resource the tokens are for.
    pub resource: String,
    /// The workspace it works in when not the account's own.
    pub workspace_id: Option<String>,
}

/// A connection as its account sees it under Settings (never a token).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ConnectedAssistant {
    /// Public id.
    pub id: String,
    /// The assistant's name.
    pub name: String,
    /// Where it returns, or its verified address.
    pub host: String,
    /// Whether `host` was checked.
    pub verified: bool,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub last_used_at: Option<i64>,
    /// The workspace it works in when not the account's own.
    pub workspace_id: Option<String>,
}

/// The connection behind a valid access token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bearer {
    /// The account.
    pub user_id: String,
    /// The connection.
    pub grant_id: String,
    /// The resource the token is for.
    pub resource: String,
    /// The workspace it works in when not the account's own.
    pub workspace_id: Option<String>,
}

/// What a refresh token did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rotation {
    /// New tokens were issued for the connection.
    Rotated {
        /// The account.
        user_id: String,
        /// Granted scope.
        scope: String,
    },
    /// A refresh token already used once came back: the connection was ended, since someone
    /// else may hold it.
    Reused,
    /// No such token for this assistant, or it expired.
    Unknown,
}

/// New tokens and how long they live (Unix seconds).
#[derive(Debug, Clone, Copy)]
pub struct Tokens<'a> {
    /// The access token.
    pub access: &'a str,
    /// When it stops working.
    pub access_until: i64,
    /// The refresh token.
    pub refresh: &'a str,
    /// When it stops working.
    pub refresh_until: i64,
}

fn uris_of(text: &str) -> Vec<String> {
    serde_json::from_str(text).unwrap_or_default()
}

const DELETE_GRANT: &str = "DELETE FROM oauth_tokens WHERE grant_id = ?;";

impl ServerStore {
    /// Keeps a registered assistant.
    ///
    /// # Errors
    /// Database errors.
    pub fn add_oauth_client(&self, client: &Client) -> Result<(), StoreError> {
        let uris = serde_json::to_string(&client.redirect_uris).unwrap_or_else(|_| "[]".into());
        self.connection().execute(
            "INSERT INTO oauth_clients (id, secret_hash, name, uri, redirect_uris, auth_method, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![
                client.id,
                client.secret_hash,
                client.name,
                client.uri,
                uris,
                client.auth_method,
                client.created_at
            ],
        )?;
        Ok(())
    }

    /// A registered assistant by its id.
    ///
    /// # Errors
    /// Database errors.
    pub fn oauth_client(&self, id: &str) -> Result<Option<Client>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(
            "SELECT id, secret_hash, name, uri, redirect_uris, auth_method, created_at
             FROM oauth_clients WHERE id = ?",
        )?;
        let mut rows = statement.query_map(params![id], |row| {
            Ok(Client {
                id: row.get(0)?,
                secret_hash: row.get(1)?,
                name: row.get(2)?,
                uri: row.get(3)?,
                redirect_uris: uris_of(&row.get::<_, String>(4)?),
                auth_method: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;
        Ok(rows.next().transpose()?)
    }

    /// Notes that a registered assistant asked to connect at `now`.
    ///
    /// # Errors
    /// Database errors.
    pub fn touch_oauth_client(&self, id: &str, now: i64) -> Result<(), StoreError> {
        self.connection().execute(
            "UPDATE oauth_clients SET last_used_at = ? WHERE id = ?",
            params![now, id],
        )?;
        Ok(())
    }

    /// How many assistants are registered.
    ///
    /// # Errors
    /// Database errors.
    pub fn oauth_client_count(&self) -> Result<usize, StoreError> {
        let count: i64 =
            self.connection()
                .query_row("SELECT count(*) FROM oauth_clients", [], |row| row.get(0))?;
        Ok(usize::try_from(count).unwrap_or(usize::MAX))
    }

    /// Keeps a connection an account allowed, with its first tokens. An account keeps at most
    /// [`MAX_GRANTS`]; the ones used longest ago go first.
    ///
    /// # Errors
    /// Database errors.
    pub fn add_oauth_grant(
        &self,
        grant: &NewGrant,
        tokens: Tokens<'_>,
        now: i64,
    ) -> Result<(), StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        transaction.execute(
            "INSERT INTO oauth_grants (id, user_id, client_id, client_name, client_host, verified,
                scope, resource, refresh_hash, refresh_expires_at, created_at, workspace_id)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                grant.id,
                grant.user_id,
                grant.client_id,
                grant.client_name,
                grant.client_host,
                grant.verified,
                grant.scope,
                grant.resource,
                session_hash(tokens.refresh),
                tokens.refresh_until,
                now,
                grant.workspace_id
            ],
        )?;
        transaction.execute(
            "INSERT INTO oauth_tokens (hash, grant_id, expires_at) VALUES (?, ?, ?)",
            params![session_hash(tokens.access), grant.id, tokens.access_until],
        )?;
        let surplus = "SELECT id FROM oauth_grants WHERE user_id = ?
             ORDER BY coalesce(last_used_at, created_at) DESC, created_at DESC, id OFFSET ?";
        let limit = i64::try_from(MAX_GRANTS).unwrap_or(i64::MAX);
        transaction.execute(
            &format!("DELETE FROM oauth_tokens WHERE grant_id IN ({surplus})"),
            params![grant.user_id, limit],
        )?;
        transaction.execute(
            &format!("DELETE FROM oauth_grants WHERE id IN ({surplus})"),
            params![grant.user_id, limit],
        )?;
        transaction.commit()?;
        Ok(())
    }

    /// The connection of an access token while it is valid at `now`, noting its use.
    ///
    /// # Errors
    /// Database errors.
    pub fn oauth_bearer(&self, token: &str, now: i64) -> Result<Option<Bearer>, StoreError> {
        let connection = self.connection();
        let bearer = {
            let mut statement = connection.prepare(
                "SELECT g.user_id, g.id, g.resource, g.workspace_id FROM oauth_tokens t
                 JOIN oauth_grants g ON g.id = t.grant_id
                 WHERE t.hash = ? AND t.expires_at > ?",
            )?;
            let mut rows = statement.query_map(params![session_hash(token), now], |row| {
                Ok(Bearer {
                    user_id: row.get(0)?,
                    grant_id: row.get(1)?,
                    resource: row.get(2)?,
                    workspace_id: row.get(3)?,
                })
            })?;
            rows.next().transpose()?
        };
        if let Some(bearer) = &bearer {
            // Once a minute is enough for "last used".
            connection.execute(
                "UPDATE oauth_grants SET last_used_at = ?
                 WHERE id = ? AND (last_used_at IS NULL OR last_used_at < ?)",
                params![now, bearer.grant_id, now - 60],
            )?;
        }
        Ok(bearer)
    }

    /// Swaps a refresh token of `client_id` for new tokens. The old refresh token stops; if it
    /// ever comes back, the connection ends.
    ///
    /// # Errors
    /// Database errors.
    pub fn rotate_oauth_refresh(
        &self,
        client_id: &str,
        refresh: &str,
        tokens: Tokens<'_>,
        now: i64,
    ) -> Result<Rotation, StoreError> {
        let hash = session_hash(refresh);
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let found: Option<(String, String, String, i64, bool)> = {
            let mut statement = transaction.prepare(
                "SELECT id, user_id, scope, refresh_expires_at, refresh_hash = ? FROM oauth_grants
                 WHERE client_id = ? AND (refresh_hash = ? OR previous_refresh_hash = ?)",
            )?;
            let mut rows = statement.query_map(params![hash, client_id, hash, hash], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })?;
            rows.next().transpose()?
        };
        let Some((id, user_id, scope, expires_at, current)) = found else {
            return Ok(Rotation::Unknown);
        };
        if !current || expires_at <= now {
            transaction.execute(DELETE_GRANT, params![id])?;
            transaction.execute("DELETE FROM oauth_grants WHERE id = ?", params![id])?;
            transaction.commit()?;
            return Ok(if current {
                Rotation::Unknown
            } else {
                Rotation::Reused
            });
        }
        transaction.execute(
            "UPDATE oauth_grants SET refresh_hash = ?, previous_refresh_hash = ?,
                refresh_expires_at = ?, last_used_at = ? WHERE id = ?",
            params![
                session_hash(tokens.refresh),
                hash,
                tokens.refresh_until,
                now,
                id
            ],
        )?;
        transaction.execute(
            "INSERT INTO oauth_tokens (hash, grant_id, expires_at) VALUES (?, ?, ?)",
            params![session_hash(tokens.access), id, tokens.access_until],
        )?;
        transaction.commit()?;
        Ok(Rotation::Rotated { user_id, scope })
    }

    /// Ends the connection an access or refresh token of `client_id` belongs to; whether one
    /// went.
    ///
    /// # Errors
    /// Database errors.
    pub fn revoke_oauth_token(&self, client_id: &str, token: &str) -> Result<bool, StoreError> {
        let hash = session_hash(token);
        let id: Option<String> = {
            let connection = self.connection();
            let mut statement = connection.prepare(
                "SELECT id FROM oauth_grants WHERE client_id = ? AND (refresh_hash = ? OR id IN
                    (SELECT grant_id FROM oauth_tokens WHERE hash = ?))",
            )?;
            let mut rows = statement.query_map(params![client_id, hash, hash], |row| row.get(0))?;
            rows.next().transpose()?
        };
        match id {
            Some(id) => self.drop_oauth_grant(&id),
            None => Ok(false),
        }
    }

    /// Ends a connection by its id; whether it existed.
    ///
    /// # Errors
    /// Database errors.
    pub fn drop_oauth_grant(&self, id: &str) -> Result<bool, StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        transaction.execute(DELETE_GRANT, params![id])?;
        let gone = transaction.execute("DELETE FROM oauth_grants WHERE id = ?", params![id])?;
        transaction.commit()?;
        Ok(gone > 0)
    }

    /// Ends one of an account's connections; whether it existed.
    ///
    /// # Errors
    /// Database errors.
    pub fn revoke_oauth_grant(&self, user_id: &str, id: &str) -> Result<bool, StoreError> {
        let owned: i64 = self.connection().query_row(
            "SELECT count(*) FROM oauth_grants WHERE user_id = ? AND id = ?",
            params![user_id, id],
            |row| row.get(0),
        )?;
        if owned == 0 {
            return Ok(false);
        }
        self.drop_oauth_grant(id)
    }

    /// An account's connections, newest first.
    ///
    /// # Errors
    /// Database errors.
    pub fn oauth_grants(&self, user_id: &str) -> Result<Vec<ConnectedAssistant>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(
            "SELECT id, client_name, client_host, verified, created_at, last_used_at, workspace_id
             FROM oauth_grants WHERE user_id = ? ORDER BY created_at DESC, id",
        )?;
        let rows = statement.query_map(params![user_id], |row| {
            Ok(ConnectedAssistant {
                id: row.get(0)?,
                name: row.get(1)?,
                host: row.get(2)?,
                verified: row.get(3)?,
                created_at: row.get(4)?,
                last_used_at: row.get(5)?,
                workspace_id: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Removes expired tokens and connections, and registrations unused for 90 days with no
    /// connection; how many rows went.
    ///
    /// # Errors
    /// Database errors.
    pub fn drop_expired_oauth(&self, now: i64) -> Result<usize, StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let mut gone = transaction.execute(
            "DELETE FROM oauth_tokens WHERE expires_at <= ?
                OR grant_id IN (SELECT id FROM oauth_grants WHERE refresh_expires_at <= ?)",
            params![now, now],
        )?;
        gone += transaction.execute(
            "DELETE FROM oauth_grants WHERE refresh_expires_at <= ?",
            params![now],
        )?;
        gone += transaction.execute(
            "DELETE FROM oauth_clients WHERE coalesce(last_used_at, created_at) <= ?
                AND id NOT IN (SELECT client_id FROM oauth_grants)",
            params![now - UNUSED_CLIENT],
        )?;
        transaction.commit()?;
        Ok(gone)
    }
}
