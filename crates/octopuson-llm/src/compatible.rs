//! Writing on a server that speaks OpenAI's Chat Completions API: OpenRouter, Ollama, LM
//! Studio, vLLM and the like. The user gives its base address (`https://openrouter.ai/api/v1`,
//! `http://localhost:11434/v1`), a model and, when the server asks for one, a key.
//!
//! Such servers seldom say what an answer cost (OpenRouter does, as `usage.cost`), so the
//! tokens are priced at the user's own prices per million, nothing by default.

use std::time::Duration;

use octopuson_core::http::{HttpRequest, HttpTransport};
use serde_json::{Value, json};

use crate::chat::{LOCAL_ID, Setup, Step, Thread, ToolCall, arguments_of, listed};
use crate::{Answer, LlmError, Writing, count, token_cost};

/// How long one answer may take: a model on the user's own computer can be slow.
const WRITING_TIMEOUT: Duration = Duration::from_secs(600);

/// How long listing the models may take.
const MODELS_TIMEOUT: Duration = Duration::from_secs(30);

/// Most models listed.
const MAX_MODELS: usize = 1_000;

/// A server and how it is asked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Server<'a> {
    /// Its base address, as [`base_url`] gives it: requests go to `{base_url}/chat/completions`.
    pub base_url: &'a str,
    /// Its key, sent as a bearer token, when it asks for one.
    pub key: Option<&'a str>,
    /// US dollars per million tokens read and written, for answers that do not say their cost.
    pub prices: (f64, f64),
}

/// The base address of a server as given: trimmed, without a trailing `/`, a `/chat/completions`
/// or `/models` the user pasted, a query or a fragment.
///
/// # Errors
/// [`LlmError::Invalid`] for an address that is not `http(s)://host…`, or one carrying a user
/// name or password.
pub fn base_url(input: &str) -> Result<String, LlmError> {
    let invalid = || {
        LlmError::Invalid(
            "the server address is like https://openrouter.ai/api/v1 or http://localhost:11434/v1"
                .to_owned(),
        )
    };
    let mut url = url::Url::parse(input.trim()).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid());
    }
    url.set_query(None);
    url.set_fragment(None);
    let mut text = url.as_str().trim_end_matches('/').to_owned();
    for suffix in ["/chat/completions", "/completions", "/models"] {
        if let Some(stripped) = text.strip_suffix(suffix) {
            text = stripped.trim_end_matches('/').to_owned();
        }
    }
    Ok(text)
}

/// The origin of a base address (`https://openrouter.ai`), which its key is bound to.
pub fn origin(base_url: &str) -> Option<String> {
    let url = url::Url::parse(base_url).ok()?;
    let origin = url.origin();
    origin.is_tuple().then(|| origin.ascii_serialization())
}

/// A rough price of writing from `material_chars` characters, US dollars, at `prices` per
/// million tokens: the material at about four characters a token, and a few thousand tokens of
/// text.
pub fn writing_estimate_usd(prices: (f64, f64), material_chars: usize) -> f64 {
    let input = u64::try_from(material_chars / 4).unwrap_or(u64::MAX) + 1_000;
    token_cost(input, 6_000, prices)
}

fn request(server: &Server<'_>, request: HttpRequest, timeout: Duration) -> HttpRequest {
    let mut request = request.header("content-type", "application/json");
    if let Some(key) = server.key.map(str::trim).filter(|key| !key.is_empty()) {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    request.timeout = Some(timeout);
    request
}

fn send(transport: &dyn HttpTransport, request: &HttpRequest) -> Result<Value, LlmError> {
    let response = transport
        .send(request)
        .map_err(|error| LlmError::Unavailable(format!("cannot reach the server: {error:?}")))?;
    if !response.is_success() {
        return Err(crate::status_error(&response));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| LlmError::Invalid(format!("unreadable answer: {error}")))
}

/// Text without the thinking some models (DeepSeek R1, Qwen) put in front of it.
fn without_thinking(text: &str) -> &str {
    let trimmed = text.trim_start();
    if trimmed.starts_with("<think>")
        && let Some(end) = trimmed.find("</think>")
    {
        return trimmed[end + "</think>".len()..].trim_start();
    }
    text
}

/// Has the server's `writing.model` write from the material.
///
/// # Errors
/// [`LlmError::Invalid`] for empty material or no model; otherwise [`LlmError`] describing why
/// there is no answer.
pub fn write(
    transport: &dyn HttpTransport,
    server: &Server<'_>,
    writing: &Writing<'_>,
) -> Result<Answer, LlmError> {
    let model = writing.model.trim();
    if model.is_empty() {
        return Err(LlmError::Invalid("choose the server's model".to_owned()));
    }
    if writing.material.trim().is_empty() {
        return Err(LlmError::Invalid(
            "there is nothing to write from".to_owned(),
        ));
    }
    let body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": writing.instructions },
            { "role": "user", "content": writing.material },
        ],
        "max_tokens": writing.max_tokens.clamp(256, 32_000),
        "stream": false,
    });
    let post = HttpRequest::post(
        format!("{}/chat/completions", server.base_url),
        body.to_string().into_bytes(),
    );
    let response = send(transport, &request(server, post, WRITING_TIMEOUT))?;
    if let Some(error) = response.get("error").filter(|error| !error.is_null()) {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| error.as_str())
            .unwrap_or("the answer failed");
        return Err(LlmError::Invalid(message.chars().take(300).collect()));
    }
    let choice = response
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .ok_or_else(|| LlmError::Invalid("the server answered without a choice".to_owned()))?;
    let message = choice.get("message").unwrap_or(&Value::Null);
    if let Some(refusal) = message
        .get("refusal")
        .and_then(Value::as_str)
        .filter(|refusal| !refusal.is_empty())
    {
        return Err(LlmError::Refused(refusal.to_owned()));
    }
    let text = message
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let usage = response.get("usage").unwrap_or(&Value::Null);
    let input_tokens = count(usage, "prompt_tokens");
    let output_tokens = count(usage, "completion_tokens");
    let reported = usage
        .get("cost")
        .and_then(Value::as_f64)
        .filter(|cost| cost.is_finite() && *cost >= 0.0);
    Ok(Answer {
        text: without_thinking(text).to_owned(),
        model: response
            .get("model")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .unwrap_or(model)
            .to_owned(),
        input_tokens,
        output_tokens,
        cost_usd: reported
            .unwrap_or_else(|| token_cost(input_tokens, output_tokens, server.prices)),
        ..Answer::default()
    })
}

/// The models the server offers (`GET {base_url}/models`), sorted, at most a thousand.
///
/// # Errors
/// [`LlmError`] describing why the list did not come.
pub fn models(transport: &dyn HttpTransport, server: &Server<'_>) -> Result<Vec<String>, LlmError> {
    let get = HttpRequest::get(format!("{}/models", server.base_url));
    let response = send(transport, &request(server, get, MODELS_TIMEOUT))?;
    let mut models: Vec<String> = response
        .get("data")
        .or_else(|| response.get("models"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|model| {
            model
                .get("id")
                .or_else(|| model.get("name"))
                .and_then(Value::as_str)
        })
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect();
    models.sort_unstable();
    models.dedup();
    models.truncate(MAX_MODELS);
    Ok(models)
}

/// One step of a chat with function tools on the server. The assistant's message goes back
/// into the thread with its text and calls only (servers differ in the other fields they take);
/// calls the server did not number get local ids.
pub(crate) fn chat_step(
    transport: &dyn HttpTransport,
    server: &Server<'_>,
    setup: &Setup<'_>,
    thread: &mut Thread,
) -> Result<Step, LlmError> {
    let model = setup.model.trim();
    if model.is_empty() {
        return Err(LlmError::Invalid("choose the server's model".to_owned()));
    }
    let mut messages = Vec::with_capacity(thread.items.len() + 1);
    if !setup.instructions.trim().is_empty() {
        messages.push(json!({ "role": "system", "content": setup.instructions }));
    }
    messages.extend(thread.items.iter().cloned());
    let mut body = json!({
        "model": model,
        "messages": messages,
        "max_tokens": setup.max_tokens,
        "stream": false,
    });
    if let Some(tools) = listed(
        setup.tools,
        |tool| json!({ "type": "function", "function": { "name": tool.name, "description": tool.description, "parameters": tool.schema } }),
    ) {
        body["tools"] = tools;
    }
    let post = HttpRequest::post(
        format!("{}/chat/completions", server.base_url),
        body.to_string().into_bytes(),
    );
    let response = send(transport, &request(server, post, WRITING_TIMEOUT))?;
    if let Some(error) = response.get("error").filter(|error| !error.is_null()) {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .or_else(|| error.as_str())
            .unwrap_or("the answer failed");
        return Err(LlmError::Invalid(message.chars().take(300).collect()));
    }
    let choice = response
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .ok_or_else(|| LlmError::Invalid("the server answered without a choice".to_owned()))?;
    let message = choice.get("message").unwrap_or(&Value::Null);
    if let Some(refusal) = message
        .get("refusal")
        .and_then(Value::as_str)
        .filter(|refusal| !refusal.is_empty())
    {
        return Err(LlmError::Refused(refusal.to_owned()));
    }
    let text = without_thinking(
        message
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    )
    .to_owned();
    let truncated = choice.get("finish_reason").and_then(Value::as_str) == Some("length");
    let mut calls = tool_calls_of(message);
    if truncated {
        calls.clear();
    }
    let mut said = json!({ "role": "assistant", "content": text });
    if !calls.is_empty() {
        let written: Vec<Value> = calls
            .iter()
            .map(|call| json!({ "id": call.id, "type": "function", "function": { "name": call.name, "arguments": call.arguments.to_string() } }))
            .collect();
        said["tool_calls"] = Value::Array(written);
    }
    thread.items.push(said);
    let usage = response.get("usage").unwrap_or(&Value::Null);
    let input_tokens = count(usage, "prompt_tokens");
    let output_tokens = count(usage, "completion_tokens");
    let reported = usage
        .get("cost")
        .and_then(Value::as_f64)
        .filter(|cost| cost.is_finite() && *cost >= 0.0);
    Ok(Step {
        text,
        calls,
        model: response
            .get("model")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .unwrap_or(model)
            .to_owned(),
        input_tokens,
        output_tokens,
        cost_usd: reported
            .unwrap_or_else(|| token_cost(input_tokens, output_tokens, server.prices)),
        truncated,
    })
}

/// The tool calls of an assistant message, numbered where the server did not.
fn tool_calls_of(message: &Value) -> Vec<ToolCall> {
    let mut calls = Vec::new();
    for call in message
        .get("tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let function = call.get("function").unwrap_or(&Value::Null);
        calls.push(ToolCall {
            id: call
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .map_or_else(|| format!("{LOCAL_ID}{}", calls.len() + 1), str::to_owned),
            name: function
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            arguments: arguments_of(function.get("arguments")),
        });
    }
    calls
}

#[cfg(test)]
mod tests {
    use octopuson_core::http::testing::FakeTransport;

    use super::*;

    const OPENROUTER: &str = "https://openrouter.ai/api/v1";

    fn writing(model: &str) -> Writing<'_> {
        Writing {
            instructions: "Write a brief.",
            material: "# Keyword: spor ayakkabı",
            model,
            max_tokens: 16_000,
        }
    }

    #[test]
    fn base_addresses_are_cleaned_and_checked() {
        assert_eq!(
            base_url(" https://openrouter.ai/api/v1/ ").unwrap(),
            OPENROUTER
        );
        assert_eq!(
            base_url("http://localhost:11434/v1/chat/completions?x=1#y").unwrap(),
            "http://localhost:11434/v1"
        );
        assert_eq!(
            base_url("http://127.0.0.1:1234/v1/models").unwrap(),
            "http://127.0.0.1:1234/v1"
        );
        for invalid in [
            "",
            "openrouter.ai",
            "ftp://host/v1",
            "https://user:pass@host/v1",
            "https://",
        ] {
            assert!(base_url(invalid).is_err(), "{invalid}");
        }
        assert_eq!(origin(OPENROUTER).as_deref(), Some("https://openrouter.ai"));
        assert_eq!(
            origin("http://localhost:11434/v1").as_deref(),
            Some("http://localhost:11434")
        );
    }

    #[test]
    fn a_server_writes_with_the_key_and_reports_its_cost() {
        let transport = FakeTransport::new().reply(
            200,
            json!({
                "model": "anthropic/claude-sonnet-5.5",
                "choices": [{ "message": { "role": "assistant", "content": "# Brief\nHedef: 900 kelime" }, "finish_reason": "stop" }],
                "usage": { "prompt_tokens": 1200, "completion_tokens": 800, "cost": 0.0123 }
            })
            .to_string(),
        );
        let server = Server {
            base_url: OPENROUTER,
            key: Some("sk-or-test"),
            prices: (0.0, 0.0),
        };
        let answer = write(&transport, &server, &writing("anthropic/claude-sonnet-5.5")).unwrap();
        assert_eq!(answer.text, "# Brief\nHedef: 900 kelime");
        assert_eq!(answer.model, "anthropic/claude-sonnet-5.5");
        assert_eq!((answer.input_tokens, answer.output_tokens), (1200, 800));
        assert!((answer.cost_usd - 0.0123).abs() < 1e-9);
        let sent = &transport.requests()[0];
        assert_eq!(sent.url, "https://openrouter.ai/api/v1/chat/completions");
        assert!(
            sent.headers
                .iter()
                .any(|(name, value)| name == "authorization" && value == "Bearer sk-or-test")
        );
        assert_eq!(sent.timeout, Some(WRITING_TIMEOUT));
        let body: Value = serde_json::from_slice(sent.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "# Keyword: spor ayakkabı");
        assert_eq!(body["max_tokens"], 16_000);
        assert_eq!(body["stream"], false);
    }

    #[test]
    fn a_local_server_needs_no_key_and_is_priced_at_the_users_prices() {
        let transport = FakeTransport::new().reply(
            200,
            json!({
                "choices": [{ "message": { "content": "<think>\nplan\n</think>\n\nMetin" } }],
                "usage": { "prompt_tokens": 1_000_000, "completion_tokens": 500_000 }
            })
            .to_string(),
        );
        let server = Server {
            base_url: "http://localhost:11434/v1",
            key: None,
            prices: (0.2, 0.6),
        };
        let answer = write(&transport, &server, &writing("qwen3:14b")).unwrap();
        assert_eq!(answer.text, "Metin");
        assert_eq!(answer.model, "qwen3:14b");
        assert!((answer.cost_usd - 0.5).abs() < 1e-9);
        assert!(
            !transport.requests()[0]
                .headers
                .iter()
                .any(|(name, _)| name == "authorization")
        );
        assert!((writing_estimate_usd((0.0, 0.0), 40_000)).abs() < f64::EPSILON);
        assert!(writing_estimate_usd((1.0, 1.0), 40_000) > 0.0);
    }

    #[test]
    fn failures_say_why() {
        let server = Server {
            base_url: OPENROUTER,
            key: Some("bad"),
            prices: (0.0, 0.0),
        };
        let transport = FakeTransport::new()
            .reply(
                401,
                json!({ "error": { "message": "No auth credentials found", "code": 401 } })
                    .to_string(),
            )
            .reply(
                404,
                json!({ "error": { "message": "model \"x\" not found" } }).to_string(),
            )
            .reply(
                200,
                json!({ "error": { "message": "context too long" } }).to_string(),
            )
            .reply(200, json!({ "choices": [] }).to_string());
        assert!(matches!(
            write(&transport, &server, &writing("m")),
            Err(LlmError::Auth(_))
        ));
        let missing = write(&transport, &server, &writing("x")).unwrap_err();
        assert!(missing.to_string().contains("not found"), "{missing}");
        assert_eq!(
            write(&transport, &server, &writing("m")).unwrap_err(),
            LlmError::Invalid("context too long".to_owned())
        );
        assert!(write(&transport, &server, &writing("m")).is_err());
        assert!(matches!(
            write(&transport, &server, &writing(" ")),
            Err(LlmError::Invalid(_))
        ));
        assert_eq!(transport.requests().len(), 4);
    }

    #[test]
    fn models_are_listed_from_either_shape() {
        let transport = FakeTransport::new()
            .reply(
                200,
                json!({ "data": [{ "id": "b/model" }, { "id": "a/model" }, { "id": "a/model" }] })
                    .to_string(),
            )
            .reply(
                200,
                json!({ "models": [{ "name": "llama3.3:70b" }] }).to_string(),
            );
        let server = Server {
            base_url: OPENROUTER,
            key: None,
            prices: (0.0, 0.0),
        };
        assert_eq!(models(&transport, &server).unwrap(), ["a/model", "b/model"]);
        assert_eq!(models(&transport, &server).unwrap(), ["llama3.3:70b"]);
        assert_eq!(
            transport.requests()[0].url,
            "https://openrouter.ai/api/v1/models"
        );
    }
}
