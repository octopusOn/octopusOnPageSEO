//! Semrush API v3 for the OctopusOn GEO-SEO Platform.
//!
//! One [`Client`] asks Semrush reports with the user's API key (the `key` query parameter) and
//! reads their CSV answers (`;`-separated, every column quoted) into rows keyed by the column
//! codes asked for (`Ph`, `Nq` …). Reports are read into the platform's own report types (those
//! of `octopuson-dataforseo`), so pages show Semrush data the way they show DataForSEO's:
//! [`domain`] for a domain's overview, history, keywords, pages and competitors, [`keywords`]
//! for keyword lists and result pages, [`gap`] for the keyword gap, [`backlinks`] for link
//! profiles, and [`usage`] for the units left.
//!
//! Semrush charges per line returned (or per request for a few reports) and bills 10,000 lines
//! when no limit is given, so every task carries `display_limit`; the client refuses one that
//! does not. "Nothing found" (`ERROR 50`) is an empty answer and costs nothing.
//!
//! Semrush licenses its data for the subscriber's own use, kept at most a month: answers are kept
//! on this copy only, never shared through the gateway, and never given to an assistant.

pub mod backlinks;
pub mod domain;
pub mod gap;
pub mod keywords;
pub mod query;
pub mod usage;

use octopuson_core::http::{HttpRequest, HttpResponse, HttpTransport};
use octopuson_core::{Date, Timestamp};
use serde_json::{Map, Value, json};

/// Source id, as the secret store and the gateway know it.
pub const ID: &str = "semrush";

/// Address the key is bound to and reports are asked of.
pub const ORIGIN: &str = "https://api.semrush.com";

/// Address of the units balance.
pub const UNITS_ORIGIN: &str = "https://www.semrush.com";

/// Name of the secret holding the API key.
pub const SECRET: &str = "api_key";

/// Most lines a list asks for.
pub const MAX_LINES: u32 = 10_000;

/// Reports that answer one line, or one line per keyword asked, and take no limit.
const UNLIMITED: &[&str] = &[
    "domain_rank",
    "phrase_this",
    "phrase_these",
    "phrase_kdi",
    "backlinks_overview",
];

/// Regional databases of Semrush's keyword data (desktop), by their codes: ISO 3166 country
/// codes, but `uk` for the United Kingdom.
pub const DATABASES: &[&str] = &[
    "us", "uk", "ca", "ru", "de", "fr", "es", "it", "br", "au", "ar", "be", "ch", "dk", "fi", "hk",
    "ie", "il", "mx", "nl", "no", "pl", "se", "sg", "tr", "jp", "in", "hu", "af", "al", "dz", "ao",
    "am", "at", "az", "bh", "bd", "by", "bz", "bo", "ba", "bw", "bn", "bg", "cv", "kh", "cm", "cl",
    "co", "cr", "hr", "cy", "cz", "cd", "do", "ec", "eg", "sv", "ee", "et", "ge", "gh", "gr", "gt",
    "gy", "ht", "hn", "is", "id", "jm", "jo", "kz", "kw", "lv", "lb", "lt", "lu", "mg", "my", "mt",
    "mu", "md", "mn", "me", "ma", "mz", "na", "np", "nz", "ni", "ng", "om", "py", "pe", "ph", "pt",
    "ro", "sa", "sn", "rs", "sk", "si", "za", "kr", "lk", "th", "bs", "tt", "tn", "ua", "ae", "uy",
    "ve", "vn", "zm", "zw", "ly", "pa", "pk", "tw", "qa",
];

/// The database of a country (`tr`, `uk` for `gb`).
///
/// # Errors
/// [`SemrushError::Config`] for a country Semrush has no database of.
pub fn database_of(country: &str) -> Result<&'static str, SemrushError> {
    let country = country.trim().to_ascii_lowercase();
    let code = if country == "gb" {
        "uk"
    } else {
        country.as_str()
    };
    DATABASES
        .iter()
        .find(|database| **database == code)
        .copied()
        .ok_or_else(|| {
            SemrushError::Config(format!("Semrush has no database for country `{country}`"))
        })
}

/// Why Semrush gave no answer.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SemrushError {
    /// The request cannot be made as configured (no key, empty domain, no limit).
    #[error("{0}")]
    Config(String),
    /// Semrush does not offer this report.
    #[error("{0}")]
    Unsupported(String),
    /// The key was refused, or the plan has no API access or no access to the database.
    #[error("not authorised: {0}")]
    Auth(String),
    /// No units left, or no credits.
    #[error("no units left: {0}")]
    Quota(String),
    /// Too many requests; try again after the given seconds.
    #[error("too many requests")]
    RateLimited {
        /// Seconds to wait, when the answer said.
        retry_after: Option<u64>,
    },
    /// Semrush is unavailable.
    #[error("the service is unavailable: {0}")]
    Unavailable(String),
    /// Semrush refused the request (invalid parameter).
    #[error("refused: {0}")]
    Rejected(String),
    /// The answer could not be read.
    #[error("invalid answer: {0}")]
    Invalid(String),
    /// No answer arrived.
    #[error("cannot reach Semrush: {0}")]
    Transport(String),
}

/// A report: its type, the columns asked for and what a line costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// The `type` parameter (`domain_organic`).
    pub kind: &'static str,
    /// Column codes asked for (`export_columns`), in order.
    pub columns: &'static [&'static str],
    /// Units a line costs, or the whole request when [`Self::per_request`].
    pub units: u64,
    /// Whether the price is per request, not per line.
    pub per_request: bool,
}

impl Report {
    /// The `export_columns` parameter.
    pub fn export_columns(&self) -> String {
        self.columns.join(",")
    }

    /// Units `lines` lines cost.
    pub fn units_for(&self, lines: u64) -> u64 {
        if self.per_request {
            self.units
        } else {
            self.units * lines
        }
    }

    /// The fields every task of this report has: its type and columns.
    pub(crate) fn task(&self) -> Value {
        json!({ "type": self.kind, "export_columns": self.export_columns() })
    }
}

/// One answered request: its lines keyed by the column codes asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// The report's type and lines, as the platform keeps it: `{"type", "lines": [{code: text}]}`.
    pub value: Value,
    /// Lines returned (what Semrush charges for).
    pub lines: u64,
    /// What the OctopusOn SEO gateway charged in credits, US dollars, when it went through it.
    pub charged_usd: Option<f64>,
}

impl Answer {
    /// The answer as the platform keeps it: a result list of one element.
    pub fn into_result(self) -> Vec<Value> {
        vec![self.value]
    }

    /// Units the answer cost by `report`'s price: nothing when nothing was found.
    pub fn units(&self, report: &Report) -> u64 {
        if self.lines == 0 && !report.per_request {
            0
        } else {
            report.units_for(self.lines)
        }
    }
}

/// What `units` cost at `usd_per_thousand` US dollars for 1,000 units.
#[allow(clippy::cast_precision_loss)]
pub fn units_usd(units: u64, usd_per_thousand: f64) -> f64 {
    units as f64 * usd_per_thousand.max(0.0) / 1_000.0
}

/// Asks Semrush reports.
pub struct Client<'a> {
    transport: &'a dyn HttpTransport,
    key: String,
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
    /// [`SemrushError::Config`] for an empty key or one with spaces in it.
    pub fn new(transport: &'a dyn HttpTransport, key: &str) -> Result<Self, SemrushError> {
        let key = key.trim();
        if key.is_empty() || key.chars().any(char::is_whitespace) {
            return Err(SemrushError::Config(
                "the Semrush API key is empty or not valid".to_owned(),
            ));
        }
        Ok(Self {
            transport,
            key: key.to_owned(),
        })
    }

    /// Hides the key in text that may echo it.
    fn hide(&self, text: &str) -> String {
        text.replace(&self.key, "***")
            .replace(&encode(&self.key), "***")
    }

    /// The address a task is asked at: backlink reports under `/analytics/v1/`.
    ///
    /// # Errors
    /// [`SemrushError::Config`] for a task without a type, or without a limit where lines are
    /// charged.
    pub fn url(&self, task: &Value) -> Result<String, SemrushError> {
        let fields = task
            .as_object()
            .ok_or_else(|| SemrushError::Config("a Semrush task is an object".to_owned()))?;
        let kind = fields
            .get("type")
            .and_then(Value::as_str)
            .filter(|kind| !kind.is_empty())
            .ok_or_else(|| SemrushError::Config("a Semrush task names its report".to_owned()))?;
        let limited = fields
            .get("display_limit")
            .and_then(Value::as_u64)
            .is_some_and(|limit| limit > 0);
        if !limited && !UNLIMITED.contains(&kind) {
            return Err(SemrushError::Config(format!(
                "a `{kind}` task must say how many lines it wants"
            )));
        }
        let path = if kind.starts_with("backlinks") {
            "/analytics/v1/"
        } else {
            "/"
        };
        let mut pairs = vec![format!("key={}", encode(&self.key))];
        for (name, value) in fields {
            let text = match value {
                Value::Null => continue,
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            pairs.push(format!("{}={}", encode(name), encode(&text)));
        }
        pairs.push("export_escape=1".to_owned());
        Ok(format!("{ORIGIN}{path}?{}", pairs.join("&")))
    }

    /// Asks a report and reads its lines.
    ///
    /// # Errors
    /// [`SemrushError`] when the request fails or Semrush refuses it.
    pub fn get(&self, task: &Value) -> Result<Answer, SemrushError> {
        let url = self.url(task)?;
        let kind = task
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let columns: Vec<String> = task
            .get("export_columns")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .split(',')
            .map(|code| code.trim().to_owned())
            .filter(|code| !code.is_empty())
            .collect();
        let text = self.send(&HttpRequest::get(url))?;
        let (text, charged_usd) = text;
        let lines = if let Some(error) = error_line(&text) {
            match error_of(error) {
                None => Vec::new(),
                Some(error) => return Err(self.hidden(error)),
            }
        } else {
            lines_of(&text, &columns)?
        };
        Ok(Answer {
            lines: lines.len() as u64,
            value: json!({ "type": kind, "lines": lines }),
            charged_usd,
        })
    }

    /// Sends a request and returns its text with what the gateway charged.
    fn send(&self, request: &HttpRequest) -> Result<(String, Option<f64>), SemrushError> {
        let response = self
            .transport
            .send(request)
            .map_err(|error| SemrushError::Transport(self.hide(&error.to_string())))?;
        let charged_usd = self.transport.take_charge_usd();
        if !response.is_success() {
            return Err(self.status_error(&response));
        }
        Ok((response.text(), charged_usd))
    }

    /// The key's units left, asked of the free balance address.
    ///
    /// # Errors
    /// [`SemrushError`] when Semrush cannot be asked or the answer is not a number.
    pub fn units_left(&self) -> Result<u64, SemrushError> {
        let url = format!(
            "{UNITS_ORIGIN}/users/countapiunits.html?key={}",
            encode(&self.key)
        );
        let (text, _) = self.send(&HttpRequest::get(url))?;
        if let Some(error) = error_line(&text).and_then(error_of) {
            return Err(self.hidden(error));
        }
        usage::units_from_text(&text)
            .ok_or_else(|| SemrushError::Invalid("the units balance is not a number".to_owned()))
    }

    fn hidden(&self, error: SemrushError) -> SemrushError {
        match error {
            SemrushError::Auth(message) => SemrushError::Auth(self.hide(&message)),
            SemrushError::Quota(message) => SemrushError::Quota(self.hide(&message)),
            SemrushError::Rejected(message) => SemrushError::Rejected(self.hide(&message)),
            SemrushError::Unavailable(message) => SemrushError::Unavailable(self.hide(&message)),
            other => other,
        }
    }

    /// The error of a non-2xx answer: Semrush's own (text or JSON) or the gateway's.
    fn status_error(&self, response: &HttpResponse) -> SemrushError {
        let text = response.text();
        if let Some(error) = error_line(&text).and_then(error_of) {
            return self.hidden(error);
        }
        let body: String = self.hide(&message_of(&text)).chars().take(300).collect();
        match response.status {
            401 | 403 => SemrushError::Auth(body),
            402 => SemrushError::Quota(body),
            429 => SemrushError::RateLimited {
                retry_after: response.retry_after(),
            },
            500..=599 => SemrushError::Unavailable(body),
            status => SemrushError::Rejected(format!("HTTP {status}: {body}")),
        }
    }
}

/// The `ERROR nn :: …` line of an answer, if it is one.
fn error_line(text: &str) -> Option<&str> {
    let line = text.trim().lines().next()?.trim().trim_matches('"');
    line.starts_with("ERROR ").then_some(line)
}

/// The error an `ERROR nn :: …` line stands for; `None` for "nothing found" (an empty answer).
fn error_of(line: &str) -> Option<SemrushError> {
    let code: u32 = line
        .trim_start_matches("ERROR ")
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()?;
    let message = line.to_owned();
    Some(match code {
        50 => return None,
        110 | 120 | 130 | 133 | 402 => SemrushError::Auth(message),
        132 => SemrushError::Quota(message),
        131 | 134 | 429 => SemrushError::RateLimited { retry_after: None },
        135 => SemrushError::Unsupported(message),
        500 => SemrushError::Unavailable(message),
        _ => SemrushError::Rejected(message),
    })
}

/// The message of a JSON error answer (`{"error": "…"}` or `{"error": {"message": "…"}}`), or
/// the text.
fn message_of(text: &str) -> String {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| {
            let error = value.get("error")?;
            error
                .as_str()
                .or_else(|| error.get("message").and_then(Value::as_str))
                .map(str::to_owned)
        })
        .unwrap_or_else(|| text.to_owned())
}

/// Percent-encodes a query part (everything but unreserved characters).
pub(crate) fn encode(text: &str) -> String {
    use std::fmt::Write as _;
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

/// The fields of a `;`-separated line, quoted or not (`""` inside quotes is a quote).
fn fields_of(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ';' if !quoted => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    fields.push(field);
    fields
}

/// The lines of a CSV answer after its header, keyed by the column codes asked for, in order.
fn lines_of(text: &str, columns: &[String]) -> Result<Vec<Value>, SemrushError> {
    let mut lines = text
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.trim().is_empty());
    let Some(header) = lines.next() else {
        return Ok(Vec::new());
    };
    let titles = fields_of(header);
    let names: Vec<String> = if columns.is_empty() {
        titles
    } else if titles.len() == columns.len() {
        columns.to_vec()
    } else {
        // Fewer columns came than were asked: read them by their titles, never by place.
        titles
            .iter()
            .map(|title| code_of_title(title.trim()).map(str::to_owned))
            .collect::<Option<Vec<String>>>()
            .ok_or_else(|| {
                SemrushError::Invalid(format!(
                    "{} columns came for {} asked",
                    titles.len(),
                    columns.len()
                ))
            })?
    };
    Ok(lines
        .map(|line| {
            let mut row = Map::new();
            for (name, value) in names.iter().zip(fields_of(line)) {
                row.insert(name.clone(), Value::String(value.trim().to_owned()));
            }
            Value::Object(row)
        })
        .collect())
}

/// The column code of a CSV title, for answers that left columns out.
fn code_of_title(title: &str) -> Option<&'static str> {
    Some(match title {
        "Keyword" => "Ph",
        "Position" => "Po",
        "Previous Position" => "Pp",
        "Position Difference" => "Pd",
        "Search Volume" => "Nq",
        "CPC" => "Cp",
        "Url" => "Ur",
        "Traffic (%)" => "Tr",
        "Traffic" => "Tg",
        "Traffic Cost (%)" => "Tc",
        "Competition" => "Co",
        "Number of Results" => "Nr",
        "Trends" => "Td",
        "Keyword Difficulty Index" | "Keyword Difficulty" => "Kd",
        "Intent" | "Intents" => "In",
        "Domain" => "Dn",
        "Competitor Relevance" => "Cr",
        "Common Keywords" => "Np",
        "Organic Keywords" => "Or",
        "Organic Traffic" => "Ot",
        "Organic Cost" => "Oc",
        "Adwords Keywords" => "Ad",
        "Adwords Traffic" => "At",
        "Adwords Cost" => "Ac",
        "Rank" => "Rk",
        "Date" => "Dt",
        "Number of Keywords" => "Pc",
        "Related Relevance" => "Rr",
        "Keywords SERP Features" => "Fk",
        "SERP Features" => "Fp",
        "Timestamp" => "Ts",
        _ => return None,
    })
}

/// The lines of a kept answer.
pub(crate) fn lines(result: &[Value]) -> &[Value] {
    result
        .first()
        .and_then(|value| value.get("lines"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Text of a column, when there is some.
pub(crate) fn text(line: &Value, code: &str) -> Option<String> {
    line.get(code)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// A number of a column (`1,250` and `1 250` read as 1250).
pub(crate) fn real(line: &Value, code: &str) -> Option<f64> {
    let text = text(line, code)?;
    let cleaned: String = text.chars().filter(|c| !matches!(c, ',' | ' ')).collect();
    cleaned.parse().ok()
}

/// A whole number of a column.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn whole(line: &Value, code: &str) -> Option<u64> {
    real(line, code)
        .filter(|number| *number >= 0.0)
        .map(|number| number.round() as u64)
}

/// A small whole number (positions, scores); `None` for 0 where 0 means "not ranked".
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn small(line: &Value, code: &str) -> Option<u32> {
    whole(line, code).map(|number| number.min(u64::from(u32::MAX)) as u32)
}

/// A position: Semrush writes 0 for "not ranked".
pub(crate) fn position(line: &Value, code: &str) -> Option<u32> {
    small(line, code).filter(|position| *position > 0)
}

/// A flag written as `true`/`false` or `1`/`0`.
pub(crate) fn flag(line: &Value, code: &str) -> bool {
    matches!(
        text(line, code)
            .as_deref()
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("true" | "1")
    )
}

/// The day of a UNIX time in seconds, `yyyy-mm-dd`.
pub(crate) fn day_of(line: &Value, code: &str) -> Option<String> {
    let seconds = i64::try_from(whole(line, code)?).ok()?;
    (seconds > 0).then(|| Date::of(Timestamp::from_unix_micros(seconds * 1_000_000)).to_string())
}

/// The host of an address.
pub(crate) fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// A line count within what a list asks for.
pub fn line_limit(limit: u32) -> u32 {
    limit.clamp(1, MAX_LINES)
}

/// The platform's names of Semrush SERP feature codes (`Fk`: `6, 11, 21`), without repeats.
pub(crate) fn features(line: &Value, code: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in text(line, code)
        .unwrap_or_default()
        .split(',')
        .filter_map(|code| code.trim().parse::<u32>().ok())
        .filter_map(feature_name)
    {
        if !names.iter().any(|kept| kept == name) {
            names.push(name.to_owned());
        }
    }
    names
}

/// The platform's name of a Semrush SERP feature code, `None` for ones it does not show.
pub fn feature_name(code: u32) -> Option<&'static str> {
    Some(match code {
        0 => "answer_box",
        1 => "knowledge_graph",
        2 => "carousel",
        3 => "local_pack",
        4 | 29 => "top_stories",
        5 | 13 | 19 => "images",
        6 => "sitelinks",
        7 => "reviews",
        8 | 27 => "twitter",
        9 | 10 | 20 | 38 => "video",
        11 => "featured_snippet",
        14 | 15 | 51 => "paid",
        16 | 34 => "shopping",
        17 => "hotels_pack",
        18 => "jobs",
        21 | 47 => "people_also_ask",
        22 => "faq",
        23 => "flights",
        36 | 50 => "related_searches",
        45 => "discussions_and_forums",
        52 => "ai_overview",
        _ => return None,
    })
}

/// The platform's names of Semrush intent codes (`In`: `1, 0`): the main one and the others.
pub(crate) fn intents(line: &Value, code: &str) -> (Option<String>, Vec<String>) {
    let mut names: Vec<String> = Vec::new();
    for name in text(line, code)
        .unwrap_or_default()
        .split(',')
        .filter_map(|code| match code.trim() {
            "0" => Some("commercial"),
            "1" => Some("informational"),
            "2" => Some("navigational"),
            "3" => Some("transactional"),
            _ => None,
        })
    {
        if !names.iter().any(|kept| kept == name) {
            names.push(name.to_owned());
        }
    }
    let mut names = names.into_iter();
    (names.next(), names.collect())
}

#[cfg(test)]
mod tests;
