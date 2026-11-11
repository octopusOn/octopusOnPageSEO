//! Report templates on the account (ADR 0091): Claude writes one from a request in plain words,
//! on the account's credits and only charged when the program can use it, and the account keeps
//! templates so every copy of a program the person signs in to has the same ones.

use std::time::Duration;

use octopuson_core::http::{HttpRequest, HttpTransport};
use serde::{Deserialize, Serialize};

use crate::client::problem;
use crate::{AccountSession, CloudClient, CloudError};

/// How long writing a template may take: Claude thinks before answering.
const WRITE_TIMEOUT: Duration = Duration::from_secs(150);

/// Whether the AI templates are open and about what one costs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiTemplateInfo {
    /// Open with credits right now.
    pub available: bool,
    /// The model that writes them.
    pub model: String,
    /// The price of a typical template in US dollars.
    pub estimate_usd: Option<f64>,
    /// The most one can cost (what is reserved while it is written).
    pub max_usd: Option<f64>,
    /// The longest request in characters.
    pub max_prompt_chars: u32,
    /// Micro-dollars in one credit, for showing prices in credits.
    pub credit_unit_micros: i64,
}

/// A bot of the program's catalog, sent so Claude knows the ids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateBot {
    /// Id used in queries (`googlebot-smartphone`).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Category (`search`, `ai-training`, …).
    pub category: String,
}

/// A condition of a template, as the program's filter form holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateRow {
    /// Field name (`status`).
    pub field: String,
    /// Operator of the filter form (`eq`, `range`, …).
    pub op: String,
    /// Value of single-value operators.
    #[serde(default)]
    pub value: String,
    /// Values of `eq` / `neq`.
    #[serde(default)]
    pub values: Vec<String>,
    /// Lower bound of `range`.
    #[serde(default)]
    pub min: String,
    /// Upper bound of `range`.
    #[serde(default)]
    pub max: String,
}

/// A sort key of a template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateSort {
    /// Result column.
    pub column: String,
    /// `asc` or `desc`.
    pub direction: String,
}

/// A template Claude wrote: the program's filter form, a name and what was assumed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogTemplate {
    /// Short name in the request's language.
    pub title: String,
    /// One sentence on what it shows.
    #[serde(default)]
    pub description: String,
    /// An assumption Claude made, if any.
    #[serde(default)]
    pub note: String,
    /// `and` (every condition) or `or` (any).
    pub mode: String,
    /// Conditions.
    pub rows: Vec<TemplateRow>,
    /// Grouping keys.
    #[serde(default)]
    pub group: Vec<String>,
    /// Numbers per group.
    #[serde(default)]
    pub metrics: Vec<String>,
    /// Sort keys.
    #[serde(default)]
    pub sort: Vec<TemplateSort>,
    /// Rows to show; 0 for no limit.
    #[serde(default)]
    pub limit: u64,
}

/// How asking for a template went.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogTemplateAnswer {
    /// Written and charged.
    Written {
        /// The template.
        template: LogTemplate,
        /// US dollars charged.
        charge_usd: f64,
        /// US dollars left.
        available_usd: f64,
    },
    /// Nothing was charged: the request cannot be answered from logs, or Claude's answer could
    /// not be turned into a template.
    Unusable {
        /// False when the request is not one logs can answer.
        understood: bool,
        /// The gateway's explanation.
        message: String,
        /// Claude's own words on why, if any.
        note: String,
    },
    /// The credits do not cover the reserve; nothing was asked.
    NoCredits {
        /// US dollars left.
        available_usd: f64,
        /// US dollars a template may cost.
        needed_usd: f64,
    },
}

/// A template kept in the account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountTemplate {
    /// Unique name per account and program.
    pub name: String,
    /// What it shows.
    #[serde(default)]
    pub description: String,
    /// The request in plain words it was written from; empty when written by hand.
    #[serde(default)]
    pub prompt: String,
    /// The program's query text.
    pub query: String,
    /// RFC 3339.
    pub created_at: String,
    /// RFC 3339.
    pub updated_at: String,
}

/// How keeping a template went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SavedTemplate {
    /// Kept.
    Saved {
        /// As kept.
        template: AccountTemplate,
    },
    /// A template of that name exists; nothing was changed.
    Exists,
}

#[derive(Deserialize)]
struct Written {
    template: LogTemplate,
    charge_usd: f64,
    available_usd: f64,
}

#[derive(Deserialize)]
struct Refused {
    #[serde(default)]
    error: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    available_usd: f64,
    #[serde(default)]
    needed_usd: f64,
}

#[derive(Deserialize)]
struct Kept {
    template: AccountTemplate,
}

#[derive(Deserialize)]
struct Listed {
    templates: Vec<AccountTemplate>,
}

fn post_json(url: String, token: &str, body: &serde_json::Value) -> HttpRequest {
    HttpRequest::post(url, body.to_string().into_bytes())
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {token}"))
}

impl CloudClient<'_> {
    /// Whether the AI templates are open and about what one costs.
    ///
    /// # Errors
    /// [`CloudError::SignedOut`] for a token no longer valid; [`CloudError::Unavailable`] when the
    /// gateway cannot be reached.
    pub fn ai_template_info(&self, token: &str) -> Result<AiTemplateInfo, CloudError> {
        let response = self.send(
            HttpRequest::get(format!("{}/v1/ai/log-template", self.base))
                .header("authorization", format!("Bearer {token}")),
        )?;
        Self::json(&response)
    }

    /// Asks Claude for a Log Analyser template from `prompt` (in `language`), naming the
    /// program's `bots`. Charged only when the answer is a template.
    ///
    /// # Errors
    /// [`CloudError::SignedOut`] for a token no longer valid; [`CloudError::Unavailable`] when the
    /// gateway cannot be reached, the templates are closed or Claude did not answer.
    pub fn log_template(
        &self,
        token: &str,
        prompt: &str,
        language: &str,
        bots: &[TemplateBot],
    ) -> Result<LogTemplateAnswer, CloudError> {
        let mut request = post_json(
            format!("{}/v1/ai/log-template", self.base),
            token,
            &serde_json::json!({ "prompt": prompt, "language": language, "bots": bots }),
        );
        request.timeout = Some(WRITE_TIMEOUT);
        let response = self.send(request)?;
        match response.status {
            422 => {
                let refused: Refused = serde_json::from_slice(&response.body)
                    .map_err(|error| CloudError::Invalid(error.to_string()))?;
                Ok(LogTemplateAnswer::Unusable {
                    understood: refused.error != "not_understood",
                    message: refused.message,
                    note: refused.note,
                })
            }
            402 if problem(&response).error.as_deref() == Some("insufficient_credits") => {
                let refused: Refused = serde_json::from_slice(&response.body)
                    .map_err(|error| CloudError::Invalid(error.to_string()))?;
                Ok(LogTemplateAnswer::NoCredits {
                    available_usd: refused.available_usd,
                    needed_usd: refused.needed_usd,
                })
            }
            _ => {
                let written: Written = Self::json(&response)?;
                Ok(LogTemplateAnswer::Written {
                    template: written.template,
                    charge_usd: written.charge_usd,
                    available_usd: written.available_usd,
                })
            }
        }
    }

    /// The templates the account keeps for the program `app` (`log-analyser`), by name.
    ///
    /// # Errors
    /// [`CloudError::SignedOut`] for a token no longer valid; [`CloudError::Unavailable`] when the
    /// gateway cannot be reached.
    pub fn templates(&self, token: &str, app: &str) -> Result<Vec<AccountTemplate>, CloudError> {
        let response = self.send(
            HttpRequest::get(format!("{}/v1/templates/{app}", self.base))
                .header("authorization", format!("Bearer {token}")),
        )?;
        Self::json::<Listed>(&response).map(|listed| listed.templates)
    }

    /// Keeps a template in the account; one of the same name is replaced only with `overwrite`.
    ///
    /// # Errors
    /// [`CloudError::SignedOut`] for a token no longer valid; [`CloudError::Unavailable`] for an
    /// invalid template, a full account or an unreachable gateway.
    pub fn save_template(
        &self,
        token: &str,
        app: &str,
        template: &AccountTemplate,
        overwrite: bool,
    ) -> Result<SavedTemplate, CloudError> {
        let response = self.send(post_json(
            format!("{}/v1/templates/{app}", self.base),
            token,
            &serde_json::json!({
                "name": template.name,
                "description": template.description,
                "prompt": template.prompt,
                "query": template.query,
                "overwrite": overwrite,
            }),
        ))?;
        if response.status == 409 && problem(&response).error.as_deref() == Some("duplicate") {
            return Ok(SavedTemplate::Exists);
        }
        Self::json::<Kept>(&response).map(|kept| SavedTemplate::Saved {
            template: kept.template,
        })
    }

    /// Forgets a template; `false` when the account had none of that name.
    ///
    /// # Errors
    /// [`CloudError::SignedOut`] for a token no longer valid; [`CloudError::Unavailable`] when the
    /// gateway cannot be reached.
    pub fn remove_template(&self, token: &str, app: &str, name: &str) -> Result<bool, CloudError> {
        let response = self.send(post_json(
            format!("{}/v1/templates/{app}/remove", self.base),
            token,
            &serde_json::json!({ "name": name }),
        ))?;
        match response.status {
            204 => Ok(true),
            404 => Ok(false),
            _ => Self::json::<serde_json::Value>(&response).map(|_| true),
        }
    }
}

impl AccountSession {
    /// Runs `work` with the shared token; a token the gateway no longer accepts is forgotten.
    fn signed_in<'a, T>(
        &self,
        transport: &'a dyn HttpTransport,
        work: impl FnOnce(&CloudClient<'a>, &str) -> Result<T, CloudError>,
    ) -> Result<T, CloudError> {
        let token = self.tokens.load()?.ok_or(CloudError::SignedOut)?;
        let outcome = work(&self.client(transport), &token);
        if matches!(outcome, Err(CloudError::SignedOut)) {
            let _ = self.tokens.clear();
        }
        outcome
    }

    /// See [`CloudClient::ai_template_info`].
    ///
    /// # Errors
    /// [`CloudError::SignedOut`] without a valid token; see [`CloudClient::ai_template_info`].
    pub fn ai_template_info(
        &self,
        transport: &dyn HttpTransport,
    ) -> Result<AiTemplateInfo, CloudError> {
        self.signed_in(transport, CloudClient::ai_template_info)
    }

    /// See [`CloudClient::log_template`].
    ///
    /// # Errors
    /// [`CloudError::SignedOut`] without a valid token; see [`CloudClient::log_template`].
    pub fn log_template(
        &self,
        transport: &dyn HttpTransport,
        prompt: &str,
        language: &str,
        bots: &[TemplateBot],
    ) -> Result<LogTemplateAnswer, CloudError> {
        self.signed_in(transport, |client, token| {
            client.log_template(token, prompt, language, bots)
        })
    }

    /// See [`CloudClient::templates`].
    ///
    /// # Errors
    /// [`CloudError::SignedOut`] without a valid token; see [`CloudClient::templates`].
    pub fn templates(
        &self,
        transport: &dyn HttpTransport,
        app: &str,
    ) -> Result<Vec<AccountTemplate>, CloudError> {
        self.signed_in(transport, |client, token| client.templates(token, app))
    }

    /// See [`CloudClient::save_template`].
    ///
    /// # Errors
    /// [`CloudError::SignedOut`] without a valid token; see [`CloudClient::save_template`].
    pub fn save_template(
        &self,
        transport: &dyn HttpTransport,
        app: &str,
        template: &AccountTemplate,
        overwrite: bool,
    ) -> Result<SavedTemplate, CloudError> {
        self.signed_in(transport, |client, token| {
            client.save_template(token, app, template, overwrite)
        })
    }

    /// See [`CloudClient::remove_template`].
    ///
    /// # Errors
    /// [`CloudError::SignedOut`] without a valid token; see [`CloudClient::remove_template`].
    pub fn remove_template(
        &self,
        transport: &dyn HttpTransport,
        app: &str,
        name: &str,
    ) -> Result<bool, CloudError> {
        self.signed_in(transport, |client, token| {
            client.remove_template(token, app, name)
        })
    }
}
