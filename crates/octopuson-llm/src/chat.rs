//! A conversation in which the assistant calls the caller's tools.
//!
//! The caller drives a turn: [`step`] sends the [`Thread`] with the tools and returns what the
//! assistant wrote and the tools it calls; the caller runs them, adds their answers with
//! [`Thread::answer`] and steps again until no tool is called. A thread keeps the provider's own
//! messages unchanged (thinking blocks, reasoning items, thought signatures), as the providers
//! require within a turn, and can be kept as JSON while the user approves a call. Earlier turns
//! are given as text only ([`Said`]).

use octopuson_core::http::HttpTransport;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::compatible::Server;
use crate::{Engine, LlmError, anthropic, compatible, gemini, openai};

/// Who answers.
#[derive(Clone, Copy)]
pub enum Writer<'a> {
    /// An assistant on the user's own key.
    Own {
        /// The assistant.
        engine: Engine,
        /// The user's key.
        key: &'a str,
    },
    /// A server that speaks OpenAI's Chat Completions API.
    Server(Server<'a>),
}

impl std::fmt::Debug for Writer<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Own { engine, .. } => f
                .debug_struct("Own")
                .field("engine", engine)
                .finish_non_exhaustive(),
            Self::Server(server) => f
                .debug_struct("Server")
                .field("base_url", &server.base_url)
                .finish_non_exhaustive(),
        }
    }
}

impl Writer<'_> {
    /// How its messages are written.
    pub const fn dialect(&self) -> Dialect {
        match self {
            Self::Own {
                engine: Engine::Claude,
                ..
            } => Dialect::Anthropic,
            Self::Own {
                engine: Engine::ChatGpt,
                ..
            } => Dialect::Responses,
            Self::Own {
                engine: Engine::Gemini,
                ..
            } => Dialect::Gemini,
            Self::Own {
                engine: Engine::Perplexity,
                ..
            }
            | Self::Server(_) => Dialect::ChatCompletions,
        }
    }
}

/// How a provider's messages are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dialect {
    /// Anthropic's Messages API.
    Anthropic,
    /// OpenAI's Responses API.
    Responses,
    /// Gemini's `generateContent`.
    Gemini,
    /// OpenAI's Chat Completions API, as other servers speak it.
    ChatCompletions,
}

/// Who wrote a message of an earlier turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// The user.
    User,
    /// The assistant.
    Assistant,
}

/// A message of an earlier turn, as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    /// Who wrote it.
    pub role: Role,
    /// What was written.
    pub text: String,
}

/// A tool the assistant may call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tool<'a> {
    /// Its name.
    pub name: &'a str,
    /// What it does and when to call it.
    pub description: &'a str,
    /// Its arguments, as a JSON Schema object.
    pub schema: &'a Value,
}

/// What the assistant is asked with in every step of a turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Setup<'a> {
    /// The system instructions.
    pub instructions: &'a str,
    /// The tools it may call.
    pub tools: &'a [Tool<'a>],
    /// The model; the engine's default when empty (a server needs one).
    pub model: &'a str,
    /// Longest answer of one step, tokens.
    pub max_tokens: u32,
}

/// A tool call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    /// The call's id, which its answer names.
    pub id: String,
    /// The tool.
    pub name: String,
    /// Its arguments; `null` when the assistant wrote no readable JSON.
    pub arguments: Value,
}

/// What a tool answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolAnswer {
    /// The call's id.
    pub id: String,
    /// The tool.
    pub name: String,
    /// The answer, as the assistant reads it.
    pub text: String,
    /// The call failed or was declined.
    pub is_error: bool,
}

/// One answer of the assistant within a turn.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// What it wrote (Markdown), without its thinking.
    pub text: String,
    /// The tools it calls, in order.
    pub calls: Vec<ToolCall>,
    /// The model that answered.
    pub model: String,
    /// Tokens read, cached ones included.
    pub input_tokens: u64,
    /// Tokens written, thinking included.
    pub output_tokens: u64,
    /// What it cost, US dollars: reported by the provider, else priced from the tokens.
    pub cost_usd: f64,
    /// It stopped at the token limit: the text may be cut and no tool is called.
    pub truncated: bool,
}

/// One turn in the provider's own messages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    /// How the messages are written.
    pub dialect: Dialect,
    /// The messages (Anthropic messages, Responses input items, Gemini contents, Chat
    /// Completions messages).
    pub items: Vec<Value>,
}

/// Ids this crate gives calls the provider did not number; never sent back as the provider's.
pub(crate) const LOCAL_ID: &str = "local-";

impl Thread {
    /// A turn asking `question` after the earlier turns' text. Messages of the same role in a
    /// row are joined and the conversation starts with the user, as every provider requires.
    pub fn new(dialect: Dialect, history: &[Said], question: &str) -> Self {
        let mut turns: Vec<(Role, String)> = Vec::new();
        let asked = Said {
            role: Role::User,
            text: question.to_owned(),
        };
        for said in history.iter().chain(std::iter::once(&asked)) {
            let text = said.text.trim();
            if text.is_empty() || (turns.is_empty() && said.role == Role::Assistant) {
                continue;
            }
            match turns.last_mut() {
                Some((role, joined)) if *role == said.role => {
                    joined.push_str("\n\n");
                    joined.push_str(text);
                }
                _ => turns.push((said.role, text.to_owned())),
            }
        }
        let items = turns
            .into_iter()
            .map(|(role, text)| match (dialect, role) {
                (Dialect::Anthropic, _) => {
                    json!({ "role": role, "content": [{ "type": "text", "text": text }] })
                }
                (Dialect::Gemini, Role::User) => {
                    json!({ "role": "user", "parts": [{ "text": text }] })
                }
                (Dialect::Gemini, Role::Assistant) => {
                    json!({ "role": "model", "parts": [{ "text": text }] })
                }
                (Dialect::Responses | Dialect::ChatCompletions, _) => {
                    json!({ "role": role, "content": text })
                }
            })
            .collect();
        Self { dialect, items }
    }

    /// Adds the answers of the calls of the last step, in the order they were called.
    pub fn answer(&mut self, answers: &[ToolAnswer]) {
        if answers.is_empty() {
            return;
        }
        match self.dialect {
            Dialect::Anthropic => {
                let results: Vec<Value> = answers
                    .iter()
                    .map(|answer| json!({ "type": "tool_result", "tool_use_id": answer.id, "content": answer.text, "is_error": answer.is_error }))
                    .collect();
                self.items
                    .push(json!({ "role": "user", "content": results }));
            }
            Dialect::Responses => {
                self.items.extend(answers.iter().map(|answer| json!({ "type": "function_call_output", "call_id": answer.id, "output": answer.text })));
            }
            Dialect::Gemini => {
                let parts: Vec<Value> = answers
                    .iter()
                    .map(|answer| {
                        let response = if answer.is_error {
                            json!({ "error": answer.text })
                        } else {
                            json!({ "result": answer.text })
                        };
                        let mut part = json!({ "name": answer.name, "response": response });
                        if !answer.id.starts_with(LOCAL_ID) {
                            part["id"] = json!(answer.id);
                        }
                        json!({ "functionResponse": part })
                    })
                    .collect();
                self.items.push(json!({ "role": "user", "parts": parts }));
            }
            Dialect::ChatCompletions => {
                self.items.extend(answers.iter().map(|answer| json!({ "role": "tool", "tool_call_id": answer.id, "content": answer.text })));
            }
        }
    }
}

/// Arguments written as a JSON string (Responses, Chat Completions), or already an object.
pub(crate) fn arguments_of(value: Option<&Value>) -> Value {
    match value {
        Some(Value::String(text)) if text.trim().is_empty() => json!({}),
        Some(Value::String(text)) => serde_json::from_str(text).unwrap_or(Value::Null),
        Some(Value::Null) | None => json!({}),
        Some(other) => other.clone(),
    }
}

/// The tools as a provider lists them; `None` without tools.
pub(crate) fn listed(tools: &[Tool<'_>], write: impl Fn(&Tool<'_>) -> Value) -> Option<Value> {
    (!tools.is_empty()).then(|| Value::Array(tools.iter().map(write).collect()))
}

/// Asks the writer for its next step of the turn and adds its answer to the thread.
///
/// # Errors
/// [`LlmError::Invalid`] when the thread is empty, was begun by another kind of assistant, or
/// the writer cannot call tools (Perplexity); otherwise [`LlmError`] describing why there is no
/// answer.
pub fn step(
    writer: Writer<'_>,
    transport: &dyn HttpTransport,
    setup: &Setup<'_>,
    thread: &mut Thread,
) -> Result<Step, LlmError> {
    if thread.items.is_empty() {
        return Err(LlmError::Invalid("there is nothing to answer".to_owned()));
    }
    if thread.dialect != writer.dialect() {
        return Err(LlmError::Invalid(
            "this turn began with another assistant".to_owned(),
        ));
    }
    let setup = Setup {
        max_tokens: setup.max_tokens.clamp(256, 32_000),
        ..*setup
    };
    match writer {
        Writer::Own { engine, key } => {
            let setup = Setup {
                model: if setup.model.trim().is_empty() {
                    engine.default_model()
                } else {
                    setup.model.trim()
                },
                ..setup
            };
            match engine {
                Engine::Claude => anthropic::chat_step(transport, key, &setup, thread),
                Engine::ChatGpt => openai::chat_step(transport, key, &setup, thread),
                Engine::Gemini => gemini::chat_step(transport, key, &setup, thread),
                Engine::Perplexity => Err(LlmError::Invalid(
                    "Perplexity cannot use tools; choose Claude, ChatGPT, Gemini or your server"
                        .to_owned(),
                )),
            }
        }
        Writer::Server(server) => compatible::chat_step(transport, &server, &setup, thread),
    }
}

#[cfg(test)]
#[path = "chat_tests.rs"]
mod tests;
