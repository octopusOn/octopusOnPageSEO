//! A server AI writing can use besides Claude, ChatGPT and Gemini: one that speaks OpenAI's
//! Chat Completions API (OpenRouter, Ollama, LM Studio, vLLM). It is a source like the others,
//! with a monthly budget and spending; its key, when it needs one, is bound to the server's
//! origin, so changing the address asks for the key again.
//!
//! On the web the server sends the requests, so only public `https` servers are taken and every
//! connection is checked to reach a public address. On the desktop `http` is allowed for a
//! server on the computer or its network (Ollama, LM Studio).

use std::net::IpAddr;
use std::time::Duration;

use octopuson_core::http::HttpTransport;
use octopuson_llm::compatible::{self, Server};
use octopuson_net::ApiClient;
use serde::{Deserialize, Serialize};

use crate::sources::LLM_KEY;
use crate::{AppError, Host, Workspace};

/// Source id of the server.
pub const ID: &str = "openai-compatible";

/// Longest model name taken.
const MAX_MODEL: usize = 200;

/// How long a request may take at most; each request sets its own, shorter, time.
const TIMEOUT: Duration = Duration::from_secs(600);

/// The server the user set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WritingServer {
    /// Base address; requests go to `{base_url}/chat/completions`.
    pub base_url: String,
    /// The model asked (`anthropic/claude-sonnet-5.5`, `qwen3:14b`).
    pub model: String,
    /// US dollars per million tokens read, for answers that do not say their cost.
    #[serde(default)]
    pub input_usd_per_million: f64,
    /// US dollars per million tokens written.
    #[serde(default)]
    pub output_usd_per_million: f64,
}

/// Whether a host is on the computer or its network: a loopback or private address, or a name
/// that does not reach the internet (`localhost`, `nas.local`, `ollama`).
fn local(host: &url::Host<&str>) -> bool {
    match host {
        url::Host::Ipv4(ip) => !octopuson_net::guard::is_public(IpAddr::V4(*ip)),
        url::Host::Ipv6(ip) => !octopuson_net::guard::is_public(IpAddr::V6(*ip)),
        url::Host::Domain(name) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            !name.contains('.')
                || [".localhost", ".local", ".lan", ".internal", ".home.arpa"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        }
    }
}

impl WritingServer {
    /// The server cleaned and checked for `host`.
    ///
    /// # Errors
    /// [`AppError::Invalid`] for an unusable address, model or price; on the web for anything
    /// but a public `https` server, on the desktop for `http` to a server on the internet.
    pub fn checked(self, host: Host) -> Result<Self, AppError> {
        let base_url = compatible::base_url(&self.base_url)
            .map_err(|error| AppError::Invalid(format!("writing server: {error}")))?;
        let url = url::Url::parse(&base_url)
            .map_err(|error| AppError::Invalid(format!("writing server: {error}")))?;
        let on_this_network = url.host().is_some_and(|name| local(&name));
        match host {
            Host::Web if on_this_network => {
                return Err(AppError::Invalid(
                    "writing server: the web version reaches only public servers; use Ollama or LM Studio in the desktop program".to_owned(),
                ));
            }
            Host::Web if url.scheme() != "https" => {
                return Err(AppError::Invalid(
                    "writing server: use an https address".to_owned(),
                ));
            }
            Host::Desktop if url.scheme() != "https" && !on_this_network => {
                return Err(AppError::Invalid(
                    "writing server: use https for a server on the internet; http is only for one on this computer or network".to_owned(),
                ));
            }
            _ => {}
        }
        let model = self.model.trim().to_owned();
        if model.is_empty()
            || model.chars().count() > MAX_MODEL
            || model.chars().any(char::is_control)
        {
            return Err(AppError::Invalid(
                "writing server: enter the model's name as the server lists it".to_owned(),
            ));
        }
        for price in [self.input_usd_per_million, self.output_usd_per_million] {
            if !price.is_finite() || price < 0.0 {
                return Err(AppError::Invalid(
                    "writing server: a price is a positive amount of US dollars".to_owned(),
                ));
            }
        }
        Ok(Self {
            base_url,
            model,
            ..self
        })
    }

    /// Its prices per million tokens read and written.
    pub const fn prices(&self) -> (f64, f64) {
        (self.input_usd_per_million, self.output_usd_per_million)
    }

    /// The origin its key is bound to.
    pub fn origin(&self) -> Option<String> {
        compatible::origin(&self.base_url)
    }

    /// A short name for pickers: the host, with its port when it has one (`openrouter.ai`,
    /// `localhost:11434`).
    pub fn label(&self) -> String {
        url::Url::parse(&self.base_url).map_or_else(
            |_| self.base_url.clone(),
            |url| {
                let host = url.host_str().unwrap_or_default().to_owned();
                url.port()
                    .map_or(host.clone(), |port| format!("{host}:{port}"))
            },
        )
    }
}

impl Workspace {
    /// The writing server, checked again for this host (settings files can be edited by hand).
    ///
    /// # Errors
    /// [`AppError`] for unreadable settings or a server this host cannot use.
    pub(crate) fn writing_server(&self) -> Result<Option<WritingServer>, AppError> {
        self.settings()?
            .writing_server
            .map(|server| server.checked(self.host()))
            .transpose()
    }

    /// The transport that reaches the writing server: on the web public addresses only, on the
    /// desktop past the proxy for a server on this computer or network.
    ///
    /// # Errors
    /// [`AppError`] for unreadable settings or an unusable proxy.
    pub(crate) fn writing_transport(
        &self,
        server: &WritingServer,
    ) -> Result<Box<dyn HttpTransport>, AppError> {
        if self.has_test_transport() {
            return Ok(Box::new(self.free_transport()?));
        }
        let agent = crate::cloud::app_name();
        if self.host() == Host::Web {
            return Ok(Box::new(ApiClient::public_only(&agent, TIMEOUT)));
        }
        let nearby = url::Url::parse(&server.base_url)
            .ok()
            .and_then(|url| url.host().map(|host| local(&host)))
            .unwrap_or(false);
        if nearby {
            let client = ApiClient::new(&agent, TIMEOUT, None)
                .map_err(|error| AppError::Invalid(error.to_string()))?;
            return Ok(Box::new(client));
        }
        Ok(Box::new(self.free_transport()?))
    }

    /// The models the writing server offers, asked for free.
    ///
    /// # Errors
    /// [`AppError::Invalid`] without a server, or what the server answers.
    pub(crate) fn writing_server_models(&self) -> Result<Vec<String>, AppError> {
        let server = self.writing_server()?.ok_or_else(|| {
            AppError::Invalid("writing server: save its address first".to_owned())
        })?;
        let key = self.own_secret(ID, LLM_KEY);
        let transport = self.writing_transport(&server)?;
        compatible::models(
            transport.as_ref(),
            &Server {
                base_url: &server.base_url,
                key: key.as_deref(),
                prices: server.prices(),
            },
        )
        .map_err(crate::modules::ai::llm_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(base_url: &str) -> WritingServer {
        WritingServer {
            base_url: base_url.to_owned(),
            model: " qwen3:14b ".to_owned(),
            input_usd_per_million: 0.0,
            output_usd_per_million: 0.0,
        }
    }

    #[test]
    fn the_web_takes_only_public_https_servers() {
        let cleaned = server("https://openrouter.ai/api/v1/chat/completions")
            .checked(Host::Web)
            .unwrap();
        assert_eq!(cleaned.base_url, "https://openrouter.ai/api/v1");
        assert_eq!(cleaned.model, "qwen3:14b");
        assert_eq!(cleaned.origin().as_deref(), Some("https://openrouter.ai"));
        assert_eq!(cleaned.label(), "openrouter.ai");
        for refused in [
            "http://openrouter.ai/api/v1",
            "https://localhost:11434/v1",
            "https://127.0.0.1/v1",
            "https://10.0.0.5/v1",
            "https://169.254.169.254/v1",
            "https://[::1]/v1",
            "https://ollama/v1",
            "https://nas.local/v1",
            "https://metadata.google.internal/v1",
        ] {
            assert!(server(refused).checked(Host::Web).is_err(), "{refused}");
        }
    }

    #[test]
    fn the_desktop_takes_http_only_nearby() {
        for nearby in [
            "http://localhost:11434/v1",
            "http://127.0.0.1:1234/v1",
            "http://192.168.1.20:11434/v1",
            "http://ollama:11434/v1",
        ] {
            assert!(server(nearby).checked(Host::Desktop).is_ok(), "{nearby}");
        }
        assert_eq!(
            server("http://localhost:11434/v1")
                .checked(Host::Desktop)
                .unwrap()
                .label(),
            "localhost:11434"
        );
        assert!(
            server("http://openrouter.ai/api/v1")
                .checked(Host::Desktop)
                .is_err()
        );
        assert!(
            server("https://openrouter.ai/api/v1")
                .checked(Host::Desktop)
                .is_ok()
        );
        let mut nameless = server("http://localhost:11434/v1");
        nameless.model = " ".to_owned();
        assert!(nameless.checked(Host::Desktop).is_err());
        let mut negative = server("http://localhost:11434/v1");
        negative.output_usd_per_million = -1.0;
        assert!(negative.checked(Host::Desktop).is_err());
    }
}
