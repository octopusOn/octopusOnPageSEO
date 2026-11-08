//! IndexNow: telling Bing, Yandex and the other engines taking part which pages of the
//! project's site were added, changed or removed, so they crawl them soon. Free.
//!
//! The project's key is kept in the settings by its domain; the site serves it at
//! `https://{host}/{key}.txt`. `check_indexnow_key` reads that file (on the web through the
//! fetcher that reaches public addresses only), and `submit_indexnow` sends addresses of the
//! project's domain and its subdomains, one request per host.

use octopuson_crawl::FetchRequest;
use octopuson_indexnow::{IndexNowError, KeyFile, Submitted};
use octopuson_platform::normalize_domain;
use serde::{Deserialize, Serialize};

use crate::router::{Context, Router};
use crate::{AppError, Workspace};

/// Most addresses one submission takes.
const MAX_SUBMITTED: usize = 50_000;

impl From<IndexNowError> for AppError {
    fn from(error: IndexNowError) -> Self {
        let text = format!("IndexNow: {error}");
        match error {
            IndexNowError::Invalid(_) | IndexNowError::KeyNotValid | IndexNowError::NotOfHost => {
                Self::Invalid(text)
            }
            IndexNowError::RateLimited => Self::RateLimited { retry_after: None },
            IndexNowError::Rejected(_) => Self::Provider(text),
            IndexNowError::Transport(_) => Self::Unavailable(text),
        }
    }
}

#[derive(Debug, Deserialize)]
struct ProjectAsk {
    project_id: i64,
}

/// The project's IndexNow key and where its site serves it.
#[derive(Debug, Serialize)]
struct Setup {
    /// The project's domain.
    domain: String,
    /// The saved key, if any.
    key: Option<String>,
    /// A new key to save when there is none.
    suggested_key: String,
    /// Where the domain serves the saved key.
    key_url: Option<String>,
}

fn domain_of(workspace: &Workspace, project_id: i64) -> Result<String, AppError> {
    let project = workspace.store()?.project(project_id)?;
    Ok(normalize_domain(&project.domain)
        .trim_start_matches("www.")
        .to_owned())
}

fn key_of(workspace: &Workspace, domain: &str) -> Result<Option<String>, AppError> {
    Ok(workspace.settings()?.indexnow_keys.get(domain).cloned())
}

fn indexnow_setup(context: &Context<'_>, ask: ProjectAsk) -> Result<Setup, AppError> {
    let domain = domain_of(context.workspace, ask.project_id)?;
    let key = key_of(context.workspace, &domain)?;
    Ok(Setup {
        key_url: key
            .as_deref()
            .map(|key| octopuson_indexnow::key_location(&domain, key)),
        suggested_key: octopuson_indexnow::new_key()?,
        key,
        domain,
    })
}

#[derive(Debug, Deserialize)]
struct SaveKey {
    project_id: i64,
    /// The key; `None` forgets it.
    key: Option<String>,
}

fn save_indexnow_key(context: &Context<'_>, ask: SaveKey) -> Result<Setup, AppError> {
    let domain = domain_of(context.workspace, ask.project_id)?;
    let key = ask
        .key
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty());
    if key
        .as_deref()
        .is_some_and(|key| !octopuson_indexnow::valid_key(key))
    {
        return Err(AppError::Invalid(
            "IndexNow: the key is 8–128 letters, digits or dashes".to_owned(),
        ));
    }
    context.workspace.update_settings(|settings| match &key {
        Some(key) => {
            settings.indexnow_keys.insert(domain.clone(), key.clone());
        }
        None => {
            settings.indexnow_keys.remove(&domain);
        }
    })?;
    indexnow_setup(
        context,
        ProjectAsk {
            project_id: ask.project_id,
        },
    )
}

#[derive(Debug, Deserialize)]
struct CheckAsk {
    project_id: i64,
    /// The host to read the key file from: the domain or one of its subdomains (the domain by
    /// default).
    #[serde(default)]
    host: Option<String>,
}

/// What the site serves at its key's address.
#[derive(Debug, Serialize)]
struct KeyCheck {
    host: String,
    key_url: String,
    file: KeyFile,
}

/// Whether `host` is the domain or one of its subdomains.
fn of_domain(host: &str, domain: &str) -> bool {
    host == domain || host.ends_with(&format!(".{domain}"))
}

fn check_indexnow_key(context: &Context<'_>, ask: CheckAsk) -> Result<KeyCheck, AppError> {
    let domain = domain_of(context.workspace, ask.project_id)?;
    let key = key_of(context.workspace, &domain)?
        .ok_or_else(|| AppError::Invalid("IndexNow: save a key first".to_owned()))?;
    let host = ask
        .host
        .map(|host| host.trim().to_ascii_lowercase())
        .filter(|host| !host.is_empty())
        .unwrap_or_else(|| domain.clone());
    if !of_domain(&host, &domain) {
        return Err(AppError::Invalid(format!(
            "IndexNow: `{host}` is not a host of {domain}"
        )));
    }
    let key_url = octopuson_indexnow::key_location(&host, &key);
    // The site's own page: on the web only public addresses are read.
    let fetcher = super::content::page_fetcher(context.workspace, "en");
    let file = match fetcher.fetch(&FetchRequest {
        url: &key_url,
        body_limit: 1_024,
    }) {
        Ok(response) => octopuson_indexnow::key_file_of(
            Some(response.status),
            &String::from_utf8_lossy(&response.body),
            &key,
        ),
        Err(_) => octopuson_indexnow::key_file_of(None, "", &key),
    };
    Ok(KeyCheck {
        host,
        key_url,
        file,
    })
}

#[derive(Debug, Deserialize)]
struct SubmitAsk {
    project_id: i64,
    /// Addresses of the project's domain or its subdomains.
    urls: Vec<String>,
}

/// What a submission did.
#[derive(Debug, Serialize)]
struct SubmitDone {
    #[serde(flatten)]
    submitted: Submitted,
    /// Hosts the addresses were sent for.
    hosts: Vec<String>,
    /// Addresses left out: another site, or not an http(s) address.
    refused: Vec<String>,
}

fn submit_indexnow(context: &Context<'_>, ask: SubmitAsk) -> Result<SubmitDone, AppError> {
    let domain = domain_of(context.workspace, ask.project_id)?;
    let key = key_of(context.workspace, &domain)?
        .ok_or_else(|| AppError::Invalid("IndexNow: save a key first".to_owned()))?;
    if ask.urls.len() > MAX_SUBMITTED {
        return Err(AppError::Invalid(format!(
            "IndexNow: at most {MAX_SUBMITTED} addresses at once"
        )));
    }
    let (hosts, refused) = octopuson_indexnow::by_host(&domain, &ask.urls);
    if hosts.is_empty() {
        return Err(AppError::Invalid(format!(
            "IndexNow: no address of {domain} to send"
        )));
    }
    let transport = context.workspace.free_transport()?;
    let mut submitted = Submitted {
        sent: 0,
        requests: 0,
        pending: false,
    };
    for (host, urls) in &hosts {
        let done = octopuson_indexnow::submit(&transport, host, &key, urls)?;
        submitted.sent += done.sent;
        submitted.requests += done.requests;
        submitted.pending |= done.pending;
    }
    Ok(SubmitDone {
        submitted,
        hosts: hosts.into_keys().collect(),
        refused,
    })
}

/// Adds the commands.
pub fn register(router: &mut Router) {
    router.add("indexnow_setup", indexnow_setup);
    router.add("save_indexnow_key", save_indexnow_key);
    router.add("check_indexnow_key", check_indexnow_key);
    router.add("submit_indexnow", submit_indexnow);
}
