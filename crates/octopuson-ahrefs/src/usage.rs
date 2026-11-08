//! The API units of an Ahrefs key: the plan, the month's limit and what is used. Asking costs
//! nothing.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{AhrefsError, Client, text, whole};

/// Endpoint of the plan and units (free).
pub const LIMITS: &str = "subscription-info/limits-and-usage";

/// The units of a key this billing month.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// The Ahrefs plan (`Lite`, `Standard` …).
    pub subscription: Option<String>,
    /// Units the month allows: the key's own limit, else the workspace's.
    pub units_limit: Option<u64>,
    /// Units used this month: by the key when it has its own limit, else by the workspace.
    pub units_used: u64,
    /// When the month's units start again (`yyyy-mm-dd`).
    pub resets_on: Option<String>,
    /// When the key stops working.
    pub key_expires_on: Option<String>,
}

impl Usage {
    /// Units left this month, when there is a limit.
    pub fn units_left(&self) -> Option<u64> {
        self.units_limit
            .map(|limit| limit.saturating_sub(self.units_used))
    }
}

/// Reads a `limits-and-usage` answer.
pub fn usage_from_value(value: &Value) -> Usage {
    let usage = value.get("limits_and_usage").unwrap_or(&Value::Null);
    let key_limit = whole(usage, "units_limit_api_key");
    let (units_limit, units_used) = match key_limit {
        Some(limit) => (Some(limit), whole(usage, "units_usage_api_key")),
        None => (
            whole(usage, "units_limit_workspace"),
            whole(usage, "units_usage_workspace").or_else(|| whole(usage, "units_usage_api_key")),
        ),
    };
    let day = |field: &str| text(usage, field).map(|date| date.chars().take(10).collect());
    Usage {
        subscription: text(usage, "subscription"),
        units_limit,
        units_used: units_used.unwrap_or_default(),
        resets_on: day("usage_reset_date"),
        key_expires_on: day("api_key_expiration_date"),
    }
}

/// The plan and units of the client's key.
///
/// # Errors
/// [`AhrefsError`] when Ahrefs cannot be asked.
pub fn usage(client: &Client<'_>) -> Result<Usage, AhrefsError> {
    let answer = client.get(LIMITS, &json!({}))?;
    Ok(usage_from_value(&answer.value))
}
