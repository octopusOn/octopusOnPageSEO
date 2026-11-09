//! Settings of a workspace: how each paid source is paid, monthly budgets, the proxy.

use std::collections::BTreeMap;
use std::path::Path;

use octopuson_cloud::SourceMode;
use serde::{Deserialize, Serialize};

use crate::writing_server::WritingServer;
use crate::{AppError, Host, Workspace};

/// File name in the data folder.
const FILE: &str = "settings.json";

/// What the user set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Own key or credits, per source id; `auto` when missing.
    #[serde(default)]
    pub modes: BTreeMap<String, SourceMode>,
    /// Most US dollars a month per source id; no limit when missing.
    #[serde(default)]
    pub budgets: BTreeMap<String, f64>,
    /// HTTP(S) proxy for provider requests (desktop only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<String>,
    /// Always ask providers anew on credits: no discounted answers the OctopusOn SEO gateway
    /// keeps for every account (ADR 0079).
    #[serde(default)]
    pub fresh_only: bool,
    /// US dollars per 1,000 API units per source id, for sources priced in units (Ahrefs,
    /// Semrush); the source's default when missing.
    #[serde(default)]
    pub unit_prices: BTreeMap<String, f64>,
    /// IndexNow keys by project domain (`example.com`); the site serves each at its root.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub indexnow_keys: BTreeMap<String, String>,
    /// A server speaking OpenAI's Chat Completions API that AI writing can use (OpenRouter,
    /// Ollama, LM Studio).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writing_server: Option<WritingServer>,
}

impl Settings {
    /// The mode of a source.
    pub fn mode(&self, source: &str) -> SourceMode {
        self.modes.get(source).copied().unwrap_or_default()
    }

    /// US dollars per 1,000 API units of a source priced in units; `None` for other sources.
    pub fn unit_price(&self, source: &str) -> Option<f64> {
        let default = crate::sources::default_unit_price(source)?;
        Some(self.unit_prices.get(source).copied().unwrap_or(default))
    }

    /// The settings cleaned for `host`.
    ///
    /// # Errors
    /// [`AppError::Invalid`] for a negative budget, or a proxy on the web, where requests leave
    /// the server and must not be sent elsewhere.
    pub fn checked(mut self, host: Host) -> Result<Self, AppError> {
        if self
            .budgets
            .values()
            .any(|budget| !budget.is_finite() || *budget < 0.0)
        {
            return Err(AppError::Invalid(
                "budgets: a budget is a positive amount of US dollars".to_owned(),
            ));
        }
        if self
            .unit_prices
            .values()
            .any(|price| !price.is_finite() || *price < 0.0)
        {
            return Err(AppError::Invalid(
                "unit_prices: a price is a positive amount of US dollars".to_owned(),
            ));
        }
        self.proxy = self
            .proxy
            .map(|proxy| proxy.trim().to_owned())
            .filter(|proxy| !proxy.is_empty());
        if host == Host::Web && self.proxy.is_some() {
            return Err(AppError::Invalid(
                "proxy: the web version sends requests from its own server".to_owned(),
            ));
        }
        self.writing_server = self
            .writing_server
            .map(|server| server.checked(host))
            .transpose()?;
        Ok(self)
    }

    fn load(path: &Path) -> Result<Self, AppError> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|error| AppError::Internal(format!("{}: {error}", path.display()))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(AppError::Internal(format!("{}: {error}", path.display()))),
        }
    }
}

impl Workspace {
    /// Current settings.
    ///
    /// # Errors
    /// [`AppError::Internal`] for an unreadable file.
    pub fn settings(&self) -> Result<Settings, AppError> {
        Settings::load(&self.data_dir.join(FILE))
    }

    /// Saves settings after checking them.
    ///
    /// # Errors
    /// [`AppError::Invalid`] for unusable values, [`AppError::Internal`] when the file cannot
    /// be written.
    pub fn save_settings(&self, settings: Settings) -> Result<Settings, AppError> {
        let settings = settings.checked(self.host)?;
        let bytes = serde_json::to_vec_pretty(&settings)
            .map_err(|error| AppError::Internal(error.to_string()))?;
        octopuson_secrets::write_atomically(&self.data_dir.join(FILE), &bytes)?;
        Ok(settings)
    }

    /// Changes the settings with `change` and saves them.
    ///
    /// # Errors
    /// As [`Self::save_settings`].
    pub fn update_settings(
        &self,
        change: impl FnOnce(&mut Settings),
    ) -> Result<Settings, AppError> {
        let mut settings = self.settings()?;
        change(&mut settings);
        self.save_settings(settings)
    }
}
