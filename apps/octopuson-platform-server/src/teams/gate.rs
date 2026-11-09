//! The gate in front of a shared workspace's platform: the web's commands and the MCP tools
//! of a member both pass through it, so a role's limits hold the same way everywhere.

use std::sync::Arc;

use octopuson_platform_app::mcp::Commands;
use octopuson_platform_app::{CallError, ErrorCode, Platform};
use serde_json::Value;

use super::permissions::Access;

/// A platform as a member may use it.
pub struct Gate {
    platform: Arc<Platform>,
    access: Access,
}

impl std::fmt::Debug for Gate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gate")
            .field("access", &self.access)
            .finish_non_exhaustive()
    }
}

/// A refusal as pages and assistants get it.
pub fn forbidden(message: String) -> CallError {
    CallError {
        code: ErrorCode::Forbidden,
        message,
        retry_after: None,
    }
}

impl Gate {
    /// `platform` as `access` allows it.
    pub fn new(platform: Arc<Platform>, access: Access) -> Self {
        Self { platform, access }
    }
}

impl Commands for Gate {
    fn call(&self, command: &str, arguments: Value) -> Result<Value, CallError> {
        if let Some(message) = self.access.refusal(command, &arguments) {
            return Err(forbidden(message));
        }
        let answer = self.platform.call(command, arguments)?;
        Ok(self.access.filter(command, answer))
    }
}
