//! Paid sources: which keys they need, how each is paid now, budgets and spending.

use octopuson_cloud::{SourceMode, Via, connector_for};
use octopuson_keyword_sources::wordstat::Wordstat;
use octopuson_secrets::SecretState;
use serde::{Deserialize, Serialize};

use crate::{AppError, Workspace, month};

/// A paid source the platform knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderDef {
    /// Source id, as the gateway knows it (`connector_for`).
    pub id: &'static str,
    /// Owner of its keys in the credential store (Wordstat's are the Yandex Cloud account's).
    pub secrets_of: &'static str,
    /// Display name.
    pub name: &'static str,
    /// Addresses its keys are sent to.
    pub origins: &'static [&'static str],
    /// Names of its keys.
    pub secrets: &'static [&'static str],
    /// Modules using it.
    pub modules: &'static [&'static str],
    /// Where an account and a key are made.
    pub signup_url: &'static str,
}

/// Name of the key of an AI assistant asked directly.
pub const LLM_KEY: &str = "api_key";

/// Every paid source.
pub const PROVIDERS: &[ProviderDef] = &[
    ProviderDef {
        id: octopuson_dataforseo::ID,
        secrets_of: octopuson_dataforseo::ID,
        name: "DataForSEO",
        origins: &[octopuson_dataforseo::ORIGIN],
        secrets: &[octopuson_dataforseo::SECRET],
        modules: &["overview", "keywords", "backlinks", "gap", "rank", "ai"],
        signup_url: "https://app.dataforseo.com/register",
    },
    ProviderDef {
        id: "openai",
        secrets_of: "openai",
        name: "OpenAI (ChatGPT)",
        origins: &["https://api.openai.com"],
        secrets: &[LLM_KEY],
        modules: &["ai"],
        signup_url: "https://platform.openai.com/api-keys",
    },
    ProviderDef {
        id: "anthropic",
        secrets_of: "anthropic",
        name: "Anthropic (Claude)",
        origins: &["https://api.anthropic.com"],
        secrets: &[LLM_KEY],
        modules: &["ai"],
        signup_url: "https://console.anthropic.com/settings/keys",
    },
    ProviderDef {
        id: "google-gemini",
        secrets_of: "google-gemini",
        name: "Google Gemini",
        origins: &["https://generativelanguage.googleapis.com"],
        secrets: &[LLM_KEY],
        modules: &["ai"],
        signup_url: "https://aistudio.google.com/apikey",
    },
    ProviderDef {
        id: "perplexity",
        secrets_of: "perplexity",
        name: "Perplexity",
        origins: &["https://api.perplexity.ai"],
        secrets: &[LLM_KEY],
        modules: &["ai"],
        signup_url: "https://www.perplexity.ai/account/api",
    },
    ProviderDef {
        id: crate::writing_server::ID,
        secrets_of: crate::writing_server::ID,
        name: "OpenAI-compatible server",
        // The server the user sets ([`Workspace::origins_of`]).
        origins: &[],
        secrets: &[LLM_KEY],
        modules: &["content"],
        signup_url: "https://openrouter.ai/settings/keys",
    },
    ProviderDef {
        id: crate::modules::vitals::PROVIDER,
        secrets_of: crate::modules::vitals::PROVIDER,
        name: "Google PageSpeed & CrUX",
        origins: &[
            "https://www.googleapis.com",
            "https://chromeuxreport.googleapis.com",
        ],
        secrets: &[LLM_KEY],
        modules: &["audit"],
        signup_url: "https://console.cloud.google.com/apis/credentials",
    },
    ProviderDef {
        id: octopuson_ahrefs::ID,
        secrets_of: octopuson_ahrefs::ID,
        name: "Ahrefs",
        origins: &[octopuson_ahrefs::ORIGIN],
        secrets: &[octopuson_ahrefs::SECRET],
        modules: &["overview", "keywords", "backlinks", "gap"],
        signup_url: "https://app.ahrefs.com/account/api-keys",
    },
    ProviderDef {
        id: octopuson_semrush::ID,
        secrets_of: octopuson_semrush::ID,
        name: "Semrush",
        origins: &[octopuson_semrush::ORIGIN, octopuson_semrush::UNITS_ORIGIN],
        secrets: &[octopuson_semrush::SECRET],
        modules: &["overview", "keywords", "backlinks", "gap"],
        signup_url: "https://www.semrush.com/accounts/subscription-info/api-units/",
    },
    ProviderDef {
        id: Wordstat::ID,
        secrets_of: Wordstat::SECRETS,
        name: "Yandex Wordstat",
        origins: &[Wordstat::ORIGIN],
        secrets: &["api_key", "folder_id"],
        modules: &["keywords"],
        signup_url: "https://console.yandex.cloud/",
    },
];

/// Sources priced in API units, with the US dollars 1,000 units cost unless the user sets
/// another price: Ahrefs Lite's month of units for its price, and Semrush's unit packages.
pub const UNIT_PRICES: &[(&str, f64)] =
    &[(octopuson_ahrefs::ID, 0.65), (octopuson_semrush::ID, 0.05)];

/// The default price of 1,000 units of a source priced in units.
pub fn default_unit_price(id: &str) -> Option<f64> {
    UNIT_PRICES
        .iter()
        .find(|(source, _)| *source == id)
        .map(|(_, price)| *price)
}

/// A source by id.
///
/// # Errors
/// [`AppError::NotFound`] for an unknown id.
pub fn provider(id: &str) -> Result<&'static ProviderDef, AppError> {
    PROVIDERS
        .iter()
        .find(|definition| definition.id == id)
        .ok_or_else(|| AppError::NotFound(format!("source `{id}`")))
}

/// A key of a source, without its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyInfo {
    /// Key name.
    pub name: String,
    /// `unset`, `saved`, `environment` or `rebind`.
    pub state: SecretState,
}

/// A source as the Sources page shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderInfo {
    /// Source id.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Modules using it.
    pub modules: Vec<String>,
    /// Its keys.
    pub keys: Vec<KeyInfo>,
    /// What the user chose.
    pub mode: SourceMode,
    /// How it is paid now; `None` when it cannot be used.
    pub via: Option<Via>,
    /// Every own key is available.
    pub own_ready: bool,
    /// The gateway offers it on credits (gateway connector id).
    pub credit_connector: Option<String>,
    /// Credits per US dollar of provider price, when on offer.
    pub credits_per_usd: Option<f64>,
    /// Most US dollars a month.
    pub budget_usd: Option<f64>,
    /// US dollars spent this month.
    pub spent_usd: f64,
    /// Where an account and a key are made.
    pub signup_url: String,
    /// For sources priced in API units: what 1,000 units cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_price: Option<UnitPrice>,
}

/// What 1,000 API units of a source cost.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UnitPrice {
    /// US dollars per 1,000 units, as set.
    pub usd_per_thousand: f64,
    /// The default.
    pub default_usd_per_thousand: f64,
}

/// The API units of an own key, asked for free.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceUnits {
    /// The plan (Ahrefs).
    pub plan: Option<String>,
    /// Units left this month.
    pub units_left: Option<u64>,
    /// Units the month allows (Ahrefs).
    pub units_limit: Option<u64>,
    /// Units used this month (Ahrefs).
    pub units_used: Option<u64>,
    /// When the units start again, `yyyy-mm-dd` (Ahrefs).
    pub resets_on: Option<String>,
}

impl Workspace {
    /// The addresses a source's keys are bound to: for the writing server, the origin of the
    /// server the user set (none until one is set).
    pub(crate) fn origins_of(&self, definition: &ProviderDef) -> Vec<String> {
        if definition.id == crate::writing_server::ID {
            return self
                .writing_server()
                .ok()
                .flatten()
                .and_then(|server| server.origin())
                .into_iter()
                .collect();
        }
        definition
            .origins
            .iter()
            .map(|origin| (*origin).to_owned())
            .collect()
    }

    /// Every paid source with its keys and how it is paid now.
    ///
    /// # Errors
    /// [`AppError`] when the settings, the credential store or the database cannot be read.
    pub fn providers(&self) -> Result<Vec<ProviderInfo>, AppError> {
        let settings = self.settings()?;
        self.warm_catalog(&settings)?;
        let store = self.store()?;
        let month = month();
        let mut providers = Vec::with_capacity(PROVIDERS.len());
        for definition in PROVIDERS {
            let origins = self.origins_of(definition);
            let origins: Vec<&str> = origins.iter().map(String::as_str).collect();
            let keys = definition
                .secrets
                .iter()
                .map(|name| {
                    Ok(KeyInfo {
                        name: (*name).to_owned(),
                        state: self.secrets.state(definition.secrets_of, name, &origins)?,
                    })
                })
                .collect::<Result<Vec<_>, AppError>>()?;
            let credit = self.credit_connector(definition.id);
            providers.push(ProviderInfo {
                id: definition.id.to_owned(),
                name: definition.name.to_owned(),
                modules: definition.modules.iter().map(|&m| m.to_owned()).collect(),
                keys,
                mode: settings.mode(definition.id),
                via: self.via(&settings, definition.id),
                own_ready: self.own_ready(definition.id),
                credit_connector: credit.map(|connector| connector.id),
                credits_per_usd: self.credits_per_usd(definition.id),
                budget_usd: settings.budgets.get(definition.id).copied(),
                spent_usd: store.spent_in(definition.id, &month)?,
                signup_url: definition.signup_url.to_owned(),
                unit_price: default_unit_price(definition.id).map(|default| UnitPrice {
                    usd_per_thousand: settings.unit_price(definition.id).unwrap_or(default),
                    default_usd_per_thousand: default,
                }),
            });
        }
        Ok(providers)
    }

    /// Saves an own key of a source, bound to its addresses.
    ///
    /// # Errors
    /// [`AppError::NotFound`] for an unknown source or key, [`AppError::Invalid`] for an
    /// empty value or DataForSEO credentials that are not `login:password`.
    pub fn set_key(&self, provider_id: &str, name: &str, value: &str) -> Result<(), AppError> {
        let definition = provider(provider_id)?;
        if !definition.secrets.contains(&name) {
            return Err(AppError::NotFound(format!(
                "key `{name}` of `{provider_id}`"
            )));
        }
        let value = value.trim();
        if value.is_empty() {
            return Err(AppError::Invalid("the key is empty".to_owned()));
        }
        if provider_id == octopuson_dataforseo::ID
            && !value
                .split_once(':')
                .is_some_and(|(login, password)| !login.is_empty() && !password.is_empty())
        {
            return Err(AppError::Invalid(
                "DataForSEO: enter login:password (API login and API password)".to_owned(),
            ));
        }
        if default_unit_price(provider_id).is_some() && value.chars().any(char::is_whitespace) {
            return Err(AppError::Invalid(format!(
                "{}: the API key has no spaces",
                definition.name
            )));
        }
        let origins = self.origins_of(definition);
        if origins.is_empty() {
            return Err(AppError::Invalid(format!(
                "{}: save the server's address first",
                definition.name
            )));
        }
        let origins: Vec<&str> = origins.iter().map(String::as_str).collect();
        self.secrets
            .set(definition.secrets_of, name, value, &origins)?;
        Ok(())
    }

    /// Removes an own key.
    ///
    /// # Errors
    /// [`AppError::NotFound`] for an unknown source, or credential store errors.
    pub fn remove_key(&self, provider_id: &str, name: &str) -> Result<(), AppError> {
        let definition = provider(provider_id)?;
        self.secrets.delete(definition.secrets_of, name)?;
        Ok(())
    }

    /// Chooses how a source is paid.
    ///
    /// # Errors
    /// [`AppError::NotFound`] for an unknown source, [`AppError::Invalid`] for credits on a
    /// source the gateway has no connector for.
    pub fn set_source_mode(&self, provider_id: &str, mode: SourceMode) -> Result<(), AppError> {
        provider(provider_id)?;
        if mode == SourceMode::Credit && connector_for(provider_id).is_none() {
            return Err(AppError::Invalid(format!(
                "`{provider_id}` cannot run on credits"
            )));
        }
        self.update_settings(|settings| {
            settings.modes.insert(provider_id.to_owned(), mode);
        })?;
        Ok(())
    }

    /// Sets (or with `None` removes) a source's monthly budget in US dollars.
    ///
    /// # Errors
    /// [`AppError::NotFound`] for an unknown source, [`AppError::Invalid`] for a negative amount.
    pub fn set_budget(&self, provider_id: &str, usd: Option<f64>) -> Result<(), AppError> {
        provider(provider_id)?;
        self.update_settings(|settings| match usd {
            Some(usd) => {
                settings.budgets.insert(provider_id.to_owned(), usd);
            }
            None => {
                settings.budgets.remove(provider_id);
            }
        })?;
        Ok(())
    }

    /// Sets (or with `None` resets to the default) what 1,000 API units of a source cost.
    ///
    /// # Errors
    /// [`AppError::NotFound`] for an unknown source, [`AppError::Invalid`] for a source not
    /// priced in units or a negative price.
    pub fn set_unit_price(&self, provider_id: &str, usd: Option<f64>) -> Result<(), AppError> {
        let definition = provider(provider_id)?;
        if default_unit_price(provider_id).is_none() {
            return Err(AppError::Invalid(format!(
                "{} is not priced in units",
                definition.name
            )));
        }
        if usd.is_some_and(|usd| !usd.is_finite() || usd < 0.0) {
            return Err(AppError::Invalid(
                "a price is a positive amount of US dollars".to_owned(),
            ));
        }
        self.update_settings(|settings| match usd {
            Some(usd) => {
                settings.unit_prices.insert(provider_id.to_owned(), usd);
            }
            None => {
                settings.unit_prices.remove(provider_id);
            }
        })?;
        Ok(())
    }

    /// The units left on a source's own key, asked directly and for free (Ahrefs' plan and
    /// month, Semrush's balance); never on credits.
    ///
    /// # Errors
    /// [`AppError::NotFound`] for an unknown source, [`AppError::Invalid`] for a source not
    /// priced in units, [`AppError::NoSource`] without an own key, or what the source answers.
    pub fn source_units(&self, provider_id: &str) -> Result<SourceUnits, AppError> {
        let definition = provider(provider_id)?;
        if default_unit_price(provider_id).is_none() {
            return Err(AppError::Invalid(format!(
                "{} is not priced in units",
                definition.name
            )));
        }
        let key = definition
            .secrets
            .first()
            .and_then(|name| self.own_secret(provider_id, name))
            .ok_or_else(|| {
                AppError::NoSource(format!("{}: enter your own API key", definition.name))
            })?;
        let transport = self.plain_transport(&self.settings()?)?;
        if provider_id == octopuson_ahrefs::ID {
            let client = octopuson_ahrefs::Client::new(&transport, &key)?;
            let usage = octopuson_ahrefs::usage::usage(&client)?;
            return Ok(SourceUnits {
                units_left: usage.units_left(),
                plan: usage.subscription,
                units_limit: usage.units_limit,
                units_used: Some(usage.units_used),
                resets_on: usage.resets_on,
            });
        }
        let client = octopuson_semrush::Client::new(&transport, &key)?;
        Ok(SourceUnits {
            units_left: Some(client.units_left()?),
            ..SourceUnits::default()
        })
    }
}
