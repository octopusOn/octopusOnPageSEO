//! ChatGPT through the OpenAI Responses API with the `web_search` tool. The answer is the
//! `output_text` of the `message` items; its sources are their `url_citation` annotations.

use octopuson_core::http::{HttpRequest, HttpTransport};
use serde_json::{Value, json};

use crate::chat::{Setup, Step, Thread, ToolCall, arguments_of, listed};
use crate::{Answer, LlmError, Question, Writing, count, exchange, token_cost};

const URL: &str = "https://api.openai.com/v1/responses";

/// Input and output prices per million tokens (an estimate; the API reports tokens only).
pub(crate) const PRICES: (f64, f64) = (2.5, 15.0);

/// One web search, US dollars.
const SEARCH_USD: f64 = 0.01;

pub(crate) fn ask(
    transport: &dyn HttpTransport,
    key: &str,
    question: &Question<'_>,
) -> Result<Answer, LlmError> {
    let mut tool = json!({ "type": "web_search" });
    if let Some(country) = question.country {
        tool["user_location"] = json!({ "type": "approximate", "country": country });
    }
    let body = json!({ "model": question.model, "input": question.prompt, "tools": [tool] });
    let request = HttpRequest::post(URL, body.to_string().into_bytes())
        .header("authorization", format!("Bearer {key}"));
    let response = exchange(transport, request)?;
    if let Some(error) = response.get("error").filter(|error| !error.is_null()) {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("the answer failed");
        return Err(LlmError::Invalid(message.to_owned()));
    }
    let mut answer = Answer {
        model: response
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or(question.model)
            .to_owned(),
        ..Answer::default()
    };
    for item in response
        .get("output")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match item.get("type").and_then(Value::as_str) {
            Some("web_search_call") => answer.searches += 1,
            Some("message") => {
                for part in item
                    .get("content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    match part.get("type").and_then(Value::as_str) {
                        Some("output_text") => {
                            if let Some(text) = part.get("text").and_then(Value::as_str) {
                                answer.text.push_str(text);
                            }
                            for annotation in part
                                .get("annotations")
                                .and_then(Value::as_array)
                                .into_iter()
                                .flatten()
                            {
                                if annotation.get("type").and_then(Value::as_str)
                                    == Some("url_citation")
                                {
                                    answer.cite(
                                        annotation
                                            .get("url")
                                            .and_then(Value::as_str)
                                            .unwrap_or_default(),
                                        annotation.get("title").and_then(Value::as_str),
                                    );
                                }
                            }
                        }
                        Some("refusal") => {
                            let reason = part
                                .get("refusal")
                                .and_then(Value::as_str)
                                .unwrap_or("policy");
                            return Err(LlmError::Refused(reason.to_owned()));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let usage = response.get("usage").unwrap_or(&Value::Null);
    answer.input_tokens = count(usage, "input_tokens");
    answer.output_tokens = count(usage, "output_tokens");
    answer.cost_usd = token_cost(answer.input_tokens, answer.output_tokens, PRICES)
        + f64::from(answer.searches) * SEARCH_USD;
    Ok(answer)
}

/// Writes from the material with the instructions, without tools.
pub(crate) fn write(
    transport: &dyn HttpTransport,
    key: &str,
    writing: &Writing<'_>,
) -> Result<Answer, LlmError> {
    let body = json!({
        "model": writing.model,
        "instructions": writing.instructions,
        "input": writing.material,
        "max_output_tokens": writing.max_tokens,
    });
    let request = HttpRequest::post(URL, body.to_string().into_bytes())
        .header("authorization", format!("Bearer {key}"));
    let response = exchange(transport, request)?;
    if let Some(error) = response.get("error").filter(|error| !error.is_null()) {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("the answer failed");
        return Err(LlmError::Invalid(message.to_owned()));
    }
    let mut answer = Answer {
        model: response
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or(writing.model)
            .to_owned(),
        ..Answer::default()
    };
    for part in response
        .get("output")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| item.get("type").and_then(Value::as_str) == Some("message"))
        .filter_map(|item| item.get("content").and_then(Value::as_array))
        .flatten()
    {
        match part.get("type").and_then(Value::as_str) {
            Some("output_text") => {
                if let Some(text) = part.get("text").and_then(Value::as_str) {
                    answer.text.push_str(text);
                }
            }
            Some("refusal") => {
                let reason = part
                    .get("refusal")
                    .and_then(Value::as_str)
                    .unwrap_or("policy");
                return Err(LlmError::Refused(reason.to_owned()));
            }
            _ => {}
        }
    }
    let usage = response.get("usage").unwrap_or(&Value::Null);
    answer.input_tokens = count(usage, "input_tokens");
    answer.output_tokens = count(usage, "output_tokens");
    answer.cost_usd = token_cost(answer.input_tokens, answer.output_tokens, PRICES);
    Ok(answer)
}

/// Share of the input price that cached input tokens cost.
const CACHED_SHARE: f64 = 0.1;

/// One step of a chat with function tools. Every output item (reasoning, message, function
/// call) goes back into the thread unchanged, as the Responses API takes it as input.
pub(crate) fn chat_step(
    transport: &dyn HttpTransport,
    key: &str,
    setup: &Setup<'_>,
    thread: &mut Thread,
) -> Result<Step, LlmError> {
    let mut body = json!({
        "model": setup.model,
        "input": thread.items,
        "max_output_tokens": setup.max_tokens,
    });
    if !setup.instructions.trim().is_empty() {
        body["instructions"] = json!(setup.instructions);
    }
    if let Some(tools) = listed(
        setup.tools,
        |tool| json!({ "type": "function", "name": tool.name, "description": tool.description, "parameters": tool.schema, "strict": false }),
    ) {
        body["tools"] = tools;
    }
    let request = HttpRequest::post(URL, body.to_string().into_bytes())
        .header("authorization", format!("Bearer {key}"));
    let response = exchange(transport, request)?;
    if let Some(error) = response.get("error").filter(|error| !error.is_null()) {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("the answer failed");
        return Err(LlmError::Invalid(message.to_owned()));
    }
    let mut step = Step {
        model: response
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or(setup.model)
            .to_owned(),
        truncated: response.get("status").and_then(Value::as_str) == Some("incomplete")
            && response
                .pointer("/incomplete_details/reason")
                .and_then(Value::as_str)
                == Some("max_output_tokens"),
        ..Step::default()
    };
    let output = response
        .get("output")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for item in &output {
        match item.get("type").and_then(Value::as_str) {
            Some("message") => {
                for part in item
                    .get("content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    match part.get("type").and_then(Value::as_str) {
                        Some("output_text") => {
                            if let Some(text) = part.get("text").and_then(Value::as_str) {
                                step.text.push_str(text);
                            }
                        }
                        Some("refusal") => {
                            let reason = part
                                .get("refusal")
                                .and_then(Value::as_str)
                                .unwrap_or("policy");
                            return Err(LlmError::Refused(reason.to_owned()));
                        }
                        _ => {}
                    }
                }
            }
            Some("function_call") => step.calls.push(ToolCall {
                id: item
                    .get("call_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                name: item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                arguments: arguments_of(item.get("arguments")),
            }),
            _ => {}
        }
    }
    if step.truncated {
        step.calls.clear();
    }
    let usage = response.get("usage").unwrap_or(&Value::Null);
    step.input_tokens = count(usage, "input_tokens");
    step.output_tokens = count(usage, "output_tokens");
    let cached = usage
        .get("input_tokens_details")
        .map_or(0, |details| count(details, "cached_tokens"))
        .min(step.input_tokens);
    #[allow(clippy::cast_precision_loss)] // token counts
    let saved = cached as f64 * PRICES.0 * (1.0 - CACHED_SHARE) / 1_000_000.0;
    step.cost_usd = token_cost(step.input_tokens, step.output_tokens, PRICES) - saved;
    thread.items.extend(output);
    Ok(step)
}
