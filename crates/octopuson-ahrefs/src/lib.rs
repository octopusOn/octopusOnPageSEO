//! Ahrefs API v3 for the OctopusOn GEO-SEO Platform.
//!
//! One [`Client`] reads Ahrefs reports with the user's API key (`Authorization: Bearer`) and
//! returns each answer with the API units it spent (`x-api-units-cost-total-actual`). Reports are
//! read into the platform's own report types (those of `octopuson-dataforseo`), so pages show
//! Ahrefs data the way they show DataForSEO's: [`site`] for the Site Explorer (overview,
//! history, keywords, pages, competitors), [`keywords`] for the Keywords Explorer and result
//! pages, [`backlinks`] for link profiles, [`query`] for filters and order, and [`usage`] for the
//! units left this month.
//!
//! A task is the query of a request. Its dates may be relative (`today`, `today-30`), so the key a
//! kept answer is found by stays the same from day to day; the client writes them out when it
//! sends the request.
//!
//! Ahrefs licenses its data for the subscriber's own use: answers are kept on this copy only,
//! never shared through the gateway, and Domain Rating is shown as "Domain Rating by Ahrefs".

pub mod backlinks;
pub mod keywords;
pub mod query;
pub mod site;
pub mod usage;

use std::fmt::Write as _;

use octopuson_core::Date;
use octopuson_core::http::{HttpRequest, HttpResponse, HttpTransport};
use serde_json::Value;

/// Source id, as the secret store and the gateway know it.
pub const ID: &str = "ahrefs";

/// Address the key is bound to and requests go to.
pub const ORIGIN: &str = "https://api.ahrefs.com";

/// Name of the secret holding the API key.
pub const SECRET: &str = "api_key";

/// Fewest units a request costs.
pub const BASE_UNITS: u64 = 50;

/// Most rows a list asks for.
pub const MAX_ROWS: u32 = 1_000;

/// Domains Ahrefs answers Site Explorer questions about for free (its test queries).
pub const FREE_TARGETS: &[&str] = &["ahrefs.com", "yep.com", "firehose.com"];

/// Keywords Ahrefs answers Keywords Explorer and SERP questions about for free.
pub const FREE_KEYWORDS: &[&str] = &["ahrefs", "yep", "firehose"];

/// Why Ahrefs gave no answer.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AhrefsError {
    /// The request cannot be made as configured (no key, empty domain).
    #[error("{0}")]
    Config(String),
    /// Ahrefs does not offer this report.
    #[error("{0}")]
    Unsupported(String),
    /// The key was refused, or the plan has no API access.
    #[error("not authorised: {0}")]
    Auth(String),
    /// No units left this month, or no credits.
    #[error("no units left: {0}")]
    Quota(String),
    /// Too many requests (60 a minute by default); try again after the given seconds.
    #[error("too many requests")]
    RateLimited {
        /// Seconds to wait, when the answer said.
        retry_after: Option<u64>,
    },
    /// Ahrefs is unavailable.
    #[error("the service is unavailable: {0}")]
    Unavailable(String),
    /// Ahrefs refused the request (invalid field or filter).
    #[error("refused: {0}")]
    Rejected(String),
    /// The answer could not be read.
    #[error("invalid answer: {0}")]
    Invalid(String),
    /// No answer arrived.
    #[error("cannot reach Ahrefs: {0}")]
    Transport(String),
}

/// One answered request.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// The JSON body.
    pub value: Value,
    /// API units the request spent, when Ahrefs said.
    pub units: Option<u64>,
    /// What the OctopusOn SEO gateway charged in credits, US dollars, when it went through it.
    pub charged_usd: Option<f64>,
}

impl Answer {
    /// The answer as the platform keeps it: a result list of one element.
    pub fn into_result(self) -> Vec<Value> {
        vec![self.value]
    }

    /// What the units cost at `usd_per_thousand` US dollars for 1,000 units.
    pub fn cost_usd(&self, usd_per_thousand: f64) -> f64 {
        units_usd(self.units.unwrap_or_default(), usd_per_thousand)
    }
}

/// What `units` cost at `usd_per_thousand` US dollars for 1,000 units.
#[allow(clippy::cast_precision_loss)]
pub fn units_usd(units: u64, usd_per_thousand: f64) -> f64 {
    units as f64 * usd_per_thousand.max(0.0) / 1_000.0
}

/// A column of a report and the units it costs a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    /// Ahrefs' name.
    pub name: &'static str,
    /// Units a row.
    pub units: u64,
}

/// A column costing `units` a row.
pub(crate) const fn column(name: &'static str, units: u64) -> Column {
    Column { name, units }
}

/// A report: its endpoint and the columns asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// Endpoint under `/v3/` (`site-explorer/organic-keywords`).
    pub endpoint: &'static str,
    /// Columns asked for (`select`); empty for reports that take none.
    pub columns: &'static [Column],
}

impl Report {
    /// The `select` parameter.
    pub fn select(&self) -> String {
        self.columns
            .iter()
            .map(|column| column.name)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Units a row costs: every column once, and columns only filtered or sorted by.
    pub fn units_per_row(&self, extra: &[Column]) -> u64 {
        let mut names: Vec<&str> = Vec::new();
        let mut units = 0;
        for column in self.columns.iter().chain(extra) {
            if !names.contains(&column.name) {
                names.push(column.name);
                units += column.units;
            }
        }
        units
    }

    /// Units `rows` rows would cost: never less than [`BASE_UNITS`].
    pub fn units(&self, rows: u32, extra: &[Column]) -> u64 {
        (u64::from(rows) * self.units_per_row(extra)).max(BASE_UNITS)
    }
}

/// Reads Ahrefs reports.
pub struct Client<'a> {
    transport: &'a dyn HttpTransport,
    key: String,
    authorization: String,
    today: Date,
}

impl std::fmt::Debug for Client<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

impl<'a> Client<'a> {
    /// A client with an API key (or the credit placeholder).
    ///
    /// # Errors
    /// [`AhrefsError::Config`] for an empty key or one with spaces in it.
    pub fn new(transport: &'a dyn HttpTransport, key: &str) -> Result<Self, AhrefsError> {
        let key = key.trim();
        if key.is_empty() || key.chars().any(char::is_whitespace) {
            return Err(AhrefsError::Config(
                "the Ahrefs API key is empty or not valid".to_owned(),
            ));
        }
        Ok(Self {
            transport,
            key: key.to_owned(),
            authorization: format!("Bearer {key}"),
            today: Date::today(),
        })
    }

    /// The same client with relative dates counted from `today`.
    #[must_use]
    pub fn on(mut self, today: Date) -> Self {
        self.today = today;
        self
    }

    /// Hides the key in text that may echo it.
    fn hide(&self, text: &str) -> String {
        text.replace(&self.key, "***")
    }

    /// The address of `endpoint` asked with `task`.
    ///
    /// # Errors
    /// [`AhrefsError::Config`] when the task is not an object or holds a date that cannot be
    /// read.
    pub fn url(&self, endpoint: &str, task: &Value) -> Result<String, AhrefsError> {
        let fields = task
            .as_object()
            .ok_or_else(|| AhrefsError::Config("an Ahrefs task is an object".to_owned()))?;
        let mut pairs = Vec::with_capacity(fields.len() + 1);
        for (name, value) in fields {
            let text = match value {
                Value::Null => continue,
                Value::String(text) if is_date_field(name) => self.date(text)?,
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                Value::Bool(flag) => flag.to_string(),
                other => other.to_string(),
            };
            pairs.push(format!("{}={}", encode(name), encode(&text)));
        }
        pairs.push("output=json".to_owned());
        Ok(format!(
            "{ORIGIN}/v3/{}?{}",
            endpoint.trim_matches('/'),
            pairs.join("&")
        ))
    }

    /// A date field written out: `today`, `today-N` (days before) or a date as it is.
    fn date(&self, text: &str) -> Result<String, AhrefsError> {
        let text = text.trim();
        let Some(rest) = text.strip_prefix("today") else {
            return Date::parse(text)
                .map(|date| date.to_string())
                .ok_or_else(|| AhrefsError::Config(format!("not a date: `{text}`")));
        };
        let days: i32 = match rest.strip_prefix('-') {
            None if rest.is_empty() => 0,
            Some(days) => days
                .parse()
                .map_err(|_| AhrefsError::Config(format!("not a date: `{text}`")))?,
            None => return Err(AhrefsError::Config(format!("not a date: `{text}`"))),
        };
        Ok(self.today.add_days(-days).to_string())
    }

    /// Asks `endpoint` with `task` and returns the answer with the units it spent.
    ///
    /// # Errors
    /// [`AhrefsError`] when the request fails or Ahrefs refuses it.
    pub fn get(&self, endpoint: &str, task: &Value) -> Result<Answer, AhrefsError> {
        let request = HttpRequest::get(self.url(endpoint, task)?)
            .header("Authorization", self.authorization.clone())
            .header("Accept", "application/json");
        let response = self
            .transport
            .send(&request)
            .map_err(|error| AhrefsError::Transport(self.hide(&error.to_string())))?;
        let charged_usd = self.transport.take_charge_usd();
        if !response.is_success() {
            return Err(self.status_error(&response));
        }
        let value: Value = serde_json::from_slice(&response.body)
            .map_err(|error| AhrefsError::Invalid(error.to_string()))?;
        if let Some(message) = value.get("error").and_then(Value::as_str) {
            return Err(AhrefsError::Rejected(self.hide(message)));
        }
        let units = ["x-api-units-cost-total-actual", "x-api-units-cost-total"]
            .iter()
            .find_map(|name| response.header(name)?.trim().parse().ok());
        Ok(Answer {
            value,
            units,
            charged_usd,
        })
    }

    /// The error of a non-2xx answer: Ahrefs' own or the gateway's.
    fn status_error(&self, response: &HttpResponse) -> AhrefsError {
        let body: String = self.hide(&message_of(response)).chars().take(300).collect();
        let lower = body.to_lowercase();
        let out_of_units = lower.contains("units") || lower.contains("limit");
        let quota = response.status == 402 || (response.status == 403 && out_of_units);
        match response.status {
            _ if quota => AhrefsError::Quota(body),
            401 | 403 => AhrefsError::Auth(body),
            429 => AhrefsError::RateLimited {
                retry_after: response.retry_after(),
            },
            500..=599 => AhrefsError::Unavailable(body),
            status => AhrefsError::Rejected(format!("HTTP {status}: {body}")),
        }
    }
}

/// Fields holding a date, which may be relative.
fn is_date_field(name: &str) -> bool {
    matches!(name, "date" | "date_compared" | "date_from" | "date_to")
}

/// Percent-encodes a query part (everything but unreserved characters).
fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// The message of an error answer: the `error` or `message` field, or the body.
fn message_of(response: &HttpResponse) -> String {
    let text = response.text();
    serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|value| {
            ["error", "message"]
                .iter()
                .find_map(|field| value.get(field).and_then(Value::as_str).map(str::to_owned))
        })
        .unwrap_or(text)
}

/// The first element of a kept result list.
pub(crate) fn first(result: &[Value]) -> &Value {
    result.first().unwrap_or(&Value::Null)
}

/// The rows of a list report (`keywords`, `pages` …) in a kept result list.
pub(crate) fn rows<'v>(result: &'v [Value], field: &str) -> &'v [Value] {
    first(result)
        .get(field)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Text, when there is some.
pub(crate) fn text(value: &Value, field: &str) -> Option<String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// A whole number, when there is one.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn whole(value: &Value, field: &str) -> Option<u64> {
    let value = value.get(field)?;
    value.as_u64().or_else(|| {
        value
            .as_f64()
            .filter(|number| *number >= 0.0)
            .map(|number| number.round() as u64)
    })
}

/// A number, when there is one.
pub(crate) fn real(value: &Value, field: &str) -> Option<f64> {
    value.get(field).and_then(Value::as_f64)
}

/// A small whole number (positions, ratings), rounded.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn small(value: &Value, field: &str) -> Option<u32> {
    whole(value, field).map(|number| number.min(u64::from(u32::MAX)) as u32)
}

/// US dollars from a field given in cents.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn dollars(value: &Value, field: &str) -> Option<f64> {
    real(value, field).map(|cents| cents / 100.0)
}

/// A flag, false when missing.
pub(crate) fn flag(value: &Value, field: &str) -> bool {
    value.get(field).and_then(Value::as_bool).unwrap_or(false)
}

/// The month of an Ahrefs date (`2026-09-01` or `2026-09-01T00:00:00Z`), `yyyy-mm`.
pub(crate) fn month_of(date: &str) -> Option<String> {
    let month = date.get(..7)?;
    (month.as_bytes().get(4) == Some(&b'-')).then(|| month.to_owned())
}

/// A row count within what Ahrefs returns.
pub fn row_limit(limit: u32) -> u32 {
    limit.clamp(1, MAX_ROWS)
}

/// Whether Ahrefs answers about `target` for free (a test query).
pub fn is_free_target(target: &str) -> bool {
    let domain = octopuson_dataforseo::target_domain(target);
    FREE_TARGETS
        .iter()
        .any(|free| domain == *free || domain.ends_with(&format!(".{free}")))
}

/// Whether Ahrefs answers about `keywords` for free (a test query): every keyword is a free one.
pub fn is_free_keywords(keywords: &[String]) -> bool {
    !keywords.is_empty()
        && keywords
            .iter()
            .all(|keyword| FREE_KEYWORDS.contains(&keyword.trim().to_lowercase().as_str()))
}

#[cfg(test)]
mod tests;
