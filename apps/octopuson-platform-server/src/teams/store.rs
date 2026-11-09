//! The teams side of the server's database: workspace names, members, invitations, and which
//! workspace each session, access token and assistant connection works in. Invitation links
//! are kept as their SHA-256 only.

use duckdb::params;
use serde::Serialize;

use super::permissions::Role;
use crate::store::{ServerStore, StoreError, session_hash};

/// The tables, and the workspace columns of the older ones, made when the database opens
/// (after the OAuth tables).
pub(crate) const TABLES: &str = "CREATE TABLE IF NOT EXISTS team_names (
        owner_id VARCHAR PRIMARY KEY,
        name VARCHAR NOT NULL
    );
    CREATE TABLE IF NOT EXISTS members (
        owner_id VARCHAR NOT NULL,
        user_id VARCHAR NOT NULL,
        email VARCHAR,
        role VARCHAR NOT NULL,
        projects VARCHAR NOT NULL,
        invited_by VARCHAR,
        joined_at BIGINT NOT NULL,
        PRIMARY KEY (owner_id, user_id)
    );
    CREATE TABLE IF NOT EXISTS invitations (
        hash VARCHAR PRIMARY KEY,
        id VARCHAR NOT NULL,
        owner_id VARCHAR NOT NULL,
        email VARCHAR NOT NULL,
        role VARCHAR NOT NULL,
        projects VARCHAR NOT NULL,
        invited_by VARCHAR NOT NULL,
        created_at BIGINT NOT NULL,
        expires_at BIGINT NOT NULL
    );
    ALTER TABLE sessions ADD COLUMN IF NOT EXISTS workspace_id VARCHAR;
    ALTER TABLE access_tokens ADD COLUMN IF NOT EXISTS workspace_id VARCHAR;
    ALTER TABLE oauth_grants ADD COLUMN IF NOT EXISTS workspace_id VARCHAR;";

/// A member of a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Member {
    /// The member's account.
    pub user_id: String,
    /// Their e-mail when they joined.
    pub email: Option<String>,
    /// Their role.
    pub role: Role,
    /// The projects a client sees.
    pub projects: Vec<i64>,
    /// Unix seconds.
    pub joined_at: i64,
}

/// A workspace someone can work in, as the switcher lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Membership {
    /// The workspace (its owner's account id).
    pub id: String,
    /// The team's name, if the owner gave one.
    pub name: Option<String>,
    /// The owner's e-mail.
    pub owner_email: Option<String>,
    /// The person's role there.
    pub role: Role,
    /// The projects a client sees.
    #[serde(skip)]
    pub projects: Vec<i64>,
}

/// An invitation waiting to be taken (never its link).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Invitation {
    /// Public id.
    pub id: String,
    /// The workspace.
    pub owner_id: String,
    /// Who may take it.
    pub email: String,
    /// The role it gives.
    pub role: Role,
    /// The projects it opens to a client.
    pub projects: Vec<i64>,
    /// The account that sent it.
    pub invited_by: String,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub expires_at: i64,
}

fn projects_of(text: &str) -> Vec<i64> {
    serde_json::from_str(text).unwrap_or_default()
}

fn projects_text(projects: &[i64]) -> String {
    serde_json::to_string(projects).unwrap_or_else(|_| "[]".to_owned())
}

fn role_of(text: &str) -> Role {
    // A role the program does not know reads as the narrowest one.
    Role::parse(text).unwrap_or(Role::Client)
}

impl ServerStore {
    /// The name the owner gave the workspace.
    ///
    /// # Errors
    /// Database errors.
    pub fn team_name(&self, owner_id: &str) -> Result<Option<String>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare("SELECT name FROM team_names WHERE owner_id = ?")?;
        let mut rows = statement.query_map(params![owner_id], |row| row.get(0))?;
        Ok(rows.next().transpose()?)
    }

    /// Names the workspace; an empty name forgets it.
    ///
    /// # Errors
    /// Database errors.
    pub fn set_team_name(&self, owner_id: &str, name: &str) -> Result<(), StoreError> {
        let connection = self.connection();
        if name.is_empty() {
            connection.execute(
                "DELETE FROM team_names WHERE owner_id = ?",
                params![owner_id],
            )?;
        } else {
            connection.execute(
                "INSERT INTO team_names (owner_id, name) VALUES (?, ?)
                 ON CONFLICT (owner_id) DO UPDATE SET name = excluded.name",
                params![owner_id, name],
            )?;
        }
        Ok(())
    }

    /// A workspace's members, in the order they joined.
    ///
    /// # Errors
    /// Database errors.
    pub fn members(&self, owner_id: &str) -> Result<Vec<Member>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(
            "SELECT user_id, email, role, projects, joined_at FROM members WHERE owner_id = ?
             ORDER BY joined_at, user_id",
        )?;
        let rows = statement.query_map(params![owner_id], |row| {
            Ok(Member {
                user_id: row.get(0)?,
                email: row.get(1)?,
                role: role_of(&row.get::<_, String>(2)?),
                projects: projects_of(&row.get::<_, String>(3)?),
                joined_at: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// One member of a workspace.
    ///
    /// # Errors
    /// Database errors.
    pub fn member(&self, owner_id: &str, user_id: &str) -> Result<Option<Member>, StoreError> {
        Ok(self
            .members(owner_id)?
            .into_iter()
            .find(|member| member.user_id == user_id))
    }

    /// The workspaces an account is a member of (not its own).
    ///
    /// # Errors
    /// Database errors.
    pub fn memberships(&self, user_id: &str) -> Result<Vec<Membership>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(
            "SELECT m.owner_id, t.name, u.email, m.role, m.projects FROM members m
             LEFT JOIN team_names t ON t.owner_id = m.owner_id
             LEFT JOIN users u ON u.id = m.owner_id
             WHERE m.user_id = ? ORDER BY m.joined_at, m.owner_id",
        )?;
        let rows = statement.query_map(params![user_id], |row| {
            Ok(Membership {
                id: row.get(0)?,
                name: row.get(1)?,
                owner_email: row.get(2)?,
                role: role_of(&row.get::<_, String>(3)?),
                projects: projects_of(&row.get::<_, String>(4)?),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Adds a member, or gives an existing one the new role and projects.
    ///
    /// # Errors
    /// Database errors.
    pub fn add_member(
        &self,
        owner_id: &str,
        member: &Member,
        invited_by: &str,
    ) -> Result<(), StoreError> {
        self.connection().execute(
            "INSERT INTO members (owner_id, user_id, email, role, projects, invited_by, joined_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (owner_id, user_id) DO UPDATE SET email = excluded.email,
                role = excluded.role, projects = excluded.projects",
            params![
                owner_id,
                member.user_id,
                member.email,
                member.role.as_str(),
                projects_text(&member.projects),
                invited_by,
                member.joined_at
            ],
        )?;
        Ok(())
    }

    /// Changes a member's role and projects; whether they are a member.
    ///
    /// # Errors
    /// Database errors.
    pub fn set_member(
        &self,
        owner_id: &str,
        user_id: &str,
        role: Role,
        projects: &[i64],
    ) -> Result<bool, StoreError> {
        Ok(self.connection().execute(
            "UPDATE members SET role = ?, projects = ? WHERE owner_id = ? AND user_id = ?",
            params![role.as_str(), projects_text(projects), owner_id, user_id],
        )? > 0)
    }

    /// Takes a member out of a workspace with everything that let them in: their sessions
    /// there go back to their own workspace, and their access tokens and assistant
    /// connections for it end. Whether they were a member.
    ///
    /// # Errors
    /// Database errors.
    pub fn remove_member(&self, owner_id: &str, user_id: &str) -> Result<bool, StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction()?;
        let gone = transaction.execute(
            "DELETE FROM members WHERE owner_id = ? AND user_id = ?",
            params![owner_id, user_id],
        )?;
        transaction.execute(
            "UPDATE sessions SET workspace_id = NULL WHERE user_id = ? AND workspace_id = ?",
            params![user_id, owner_id],
        )?;
        transaction.execute(
            "DELETE FROM access_tokens WHERE user_id = ? AND workspace_id = ?",
            params![user_id, owner_id],
        )?;
        transaction.execute(
            "DELETE FROM oauth_tokens WHERE grant_id IN
                (SELECT id FROM oauth_grants WHERE user_id = ? AND workspace_id = ?)",
            params![user_id, owner_id],
        )?;
        transaction.execute(
            "DELETE FROM oauth_grants WHERE user_id = ? AND workspace_id = ?",
            params![user_id, owner_id],
        )?;
        transaction.commit()?;
        Ok(gone > 0)
    }

    /// Keeps an invitation under its link's hash.
    ///
    /// # Errors
    /// Database errors.
    pub fn add_invitation(&self, link: &str, invitation: &Invitation) -> Result<(), StoreError> {
        self.connection().execute(
            "INSERT INTO invitations (hash, id, owner_id, email, role, projects, invited_by,
                created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                session_hash(link),
                invitation.id,
                invitation.owner_id,
                invitation.email,
                invitation.role.as_str(),
                projects_text(&invitation.projects),
                invitation.invited_by,
                invitation.created_at,
                invitation.expires_at
            ],
        )?;
        Ok(())
    }

    fn invitations_where(
        &self,
        condition: &str,
        value: &str,
        now: i64,
    ) -> Result<Vec<Invitation>, StoreError> {
        let connection = self.connection();
        let mut statement = connection.prepare(&format!(
            "SELECT id, owner_id, email, role, projects, invited_by, created_at, expires_at
             FROM invitations WHERE {condition} = ? AND expires_at > ? ORDER BY created_at, id"
        ))?;
        let rows = statement.query_map(params![value, now], |row| {
            Ok(Invitation {
                id: row.get(0)?,
                owner_id: row.get(1)?,
                email: row.get(2)?,
                role: role_of(&row.get::<_, String>(3)?),
                projects: projects_of(&row.get::<_, String>(4)?),
                invited_by: row.get(5)?,
                created_at: row.get(6)?,
                expires_at: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// A workspace's invitations still waiting at `now`.
    ///
    /// # Errors
    /// Database errors.
    pub fn invitations(&self, owner_id: &str, now: i64) -> Result<Vec<Invitation>, StoreError> {
        self.invitations_where("owner_id", owner_id, now)
    }

    /// The invitation of a link while it waits.
    ///
    /// # Errors
    /// Database errors.
    pub fn invitation(&self, link: &str, now: i64) -> Result<Option<Invitation>, StoreError> {
        Ok(self
            .invitations_where("hash", &session_hash(link), now)?
            .into_iter()
            .next())
    }

    /// Takes the invitation of a link (it works once); `None` when it is gone or expired.
    ///
    /// # Errors
    /// Database errors.
    pub fn take_invitation(&self, link: &str, now: i64) -> Result<Option<Invitation>, StoreError> {
        let found = self.invitation(link, now)?;
        if found.is_some() {
            self.connection().execute(
                "DELETE FROM invitations WHERE hash = ?",
                params![session_hash(link)],
            )?;
        }
        Ok(found)
    }

    /// Takes back one of a workspace's invitations; whether it was there.
    ///
    /// # Errors
    /// Database errors.
    pub fn revoke_invitation(&self, owner_id: &str, id: &str) -> Result<bool, StoreError> {
        Ok(self.connection().execute(
            "DELETE FROM invitations WHERE owner_id = ? AND id = ?",
            params![owner_id, id],
        )? > 0)
    }

    /// Removes expired invitations; how many went.
    ///
    /// # Errors
    /// Database errors.
    pub fn drop_expired_invitations(&self, now: i64) -> Result<usize, StoreError> {
        Ok(self.connection().execute(
            "DELETE FROM invitations WHERE expires_at <= ?",
            params![now],
        )?)
    }

    /// Makes a session work in `workspace` (`None`: the account's own).
    ///
    /// # Errors
    /// Database errors.
    pub fn set_session_workspace(
        &self,
        cookie: &str,
        workspace: Option<&str>,
    ) -> Result<(), StoreError> {
        self.connection().execute(
            "UPDATE sessions SET workspace_id = ? WHERE hash = ?",
            params![workspace, session_hash(cookie)],
        )?;
        Ok(())
    }
}
