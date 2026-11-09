//! The assistant to chat with inside the program (ADR 0087).
//!
//! A message starts a job that asks the writer chosen for AI writing (Claude, ChatGPT or Gemini
//! on the user's own key, or the user's OpenAI-compatible server), runs the tools it calls and
//! asks again, at most eight rounds. The tools are the MCP server's, called on the program's own
//! commands. Reads run at once; paid data that is not kept, and anything that changes
//! something, waits for the user: the chat keeps the paused turn, and approving or skipping
//! continues it on the same writer and model. Each round is paid and recorded like AI writing.

use std::sync::{Arc, OnceLock};

use octopuson_cloud::Via;
use octopuson_llm::Engine;
use octopuson_llm::chat::{
    self, Role, Said, Setup, Step, Thread, Tool, ToolAnswer, ToolCall, Writer,
};
use octopuson_llm::compatible::{self, Server};
use octopuson_platform::{CacheClass, ChatRow, ChatSummary, ProjectRow};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::ai::llm_error;
use super::content::{Pen, SERVER, WRITERS, engine_for, model_for};
use crate::fetch::{Paid, Reply};
use crate::jobs::{JobControl, JobDone, JobManager};
use crate::mcp::{self, ChatTool, Commands, PRICE_ONLY, ToolKind};
use crate::router::{CallError, Context, Opener, Router};
use crate::sources::LLM_KEY;
use crate::writing_server;
use crate::{AppError, Workspace, now};

/// Spending of the chat's writer is recorded under this module.
const MODULE: &str = "chat";

/// Job kind of a turn.
pub(crate) const CHAT_JOB: &str = "chat";

/// Most times the writer is asked in one turn.
const MAX_ROUNDS: u32 = 8;

/// Most tool calls run in one round; the rest are answered with an error.
const MAX_CALLS: usize = 6;

/// Longest tool answer the writer reads, characters.
const ANSWER_CHARS: usize = 30_000;

/// Earlier messages a turn gets, as text.
const HISTORY: usize = 24;

/// Longest answer of one round, tokens (thinking included).
const STEP_TOKENS: u32 = 8_000;

/// Longest question, characters.
const MAX_QUESTION: usize = 8_000;

/// What a tool call came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    /// It read what the program keeps, or did what it was asked.
    Done,
    /// Paid data answered from what was kept.
    Kept,
    /// Paid data bought.
    Bought,
    /// Work started in the background.
    Started,
    /// It failed.
    Failed,
    /// The user declined it.
    Declined,
}

/// A call waiting for the user, as the approval shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Asked {
    id: String,
    name: String,
    title: String,
    /// The assistant's arguments.
    arguments: Value,
    /// Provider price, US dollars (0 for free actions).
    usd: f64,
    /// It changes something (otherwise it buys data).
    action: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Decision {
    Approved,
    Skipped,
}

/// Why a turn ended early.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stop {
    /// It asked the writer eight times.
    Limit,
    /// The writer's answer was cut at the token limit.
    Truncated,
    /// The user stopped it.
    Cancelled,
}

/// A message of a chat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Entry {
    /// The user's question.
    User { text: String, at: String },
    /// What the assistant wrote (Markdown).
    Assistant { text: String, at: String },
    /// A tool call.
    Tool {
        name: String,
        title: String,
        outcome: Outcome,
        /// What buying the data cost, US dollars.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usd: Option<f64>,
        at: String,
    },
    /// Calls that waited for the user, and what the user decided.
    Approval {
        calls: Vec<Asked>,
        usd: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        decision: Option<Decision>,
        at: String,
    },
    /// The end of a turn: who answered and what it cost.
    Turn {
        writer: String,
        model: String,
        rounds: u32,
        /// The writer's price, US dollars.
        cost_usd: f64,
        /// Data bought in the turn, US dollars.
        data_usd: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stopped: Option<Stop>,
        at: String,
    },
    /// Why the turn failed.
    Error {
        message: String,
        code: Value,
        at: String,
    },
}

/// A call of the round that paused, with its answer once it has one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Waiting {
    call: ToolCall,
    answer: Option<ToolAnswer>,
    usd: f64,
}

/// A turn waiting for the user's approval.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Paused {
    /// The writer's id (`claude`, `server`).
    writer: String,
    model: String,
    lang: String,
    thread: Thread,
    rounds: u32,
    cost_usd: f64,
    data_usd: f64,
    calls: Vec<Waiting>,
}

/// The chat's tools call the program's commands with the workspace's own jobs, so work they
/// start shows like any other.
struct Caller {
    workspace: Arc<Workspace>,
    jobs: JobManager,
}

fn data_router() -> &'static Router {
    static ROUTER: OnceLock<Router> = OnceLock::new();
    ROUTER.get_or_init(super::router)
}

impl Commands for Caller {
    fn call(&self, command: &str, arguments: Value) -> Result<Value, CallError> {
        let open: Opener = Arc::new(|_| false);
        let context = Context {
            workspace: &self.workspace,
            jobs: &self.jobs,
            open: &open,
        };
        let answer = data_router().call(&context, command, arguments);
        if !super::reads_only(command) {
            self.workspace.touch();
        }
        answer
    }
}

fn tools() -> &'static [ChatTool] {
    static TOOLS: OnceLock<Vec<ChatTool>> = OnceLock::new();
    TOOLS.get_or_init(mcp::chat_tools)
}

fn tool_named(name: &str) -> Option<&'static ChatTool> {
    tools().iter().find(|tool| tool.name == name)
}

/// The language a page is shown in, for the assistant's answers.
fn language_name(lang: &str) -> &'static str {
    match lang {
        "tr" => "Turkish",
        "de" => "German",
        "es" => "Spanish",
        _ => "English",
    }
}

fn page_lang(lang: Option<&str>) -> String {
    match lang {
        Some(lang @ ("tr" | "en" | "de" | "es")) => lang.to_owned(),
        _ => "en".to_owned(),
    }
}

/// What the assistant is told.
fn instructions(project: &ProjectRow, memory: &str, lang: &str, today: &str) -> String {
    let listed = |items: &[String]| {
        if items.is_empty() {
            "none given".to_owned()
        } else {
            items.join(", ")
        }
    };
    let mut text = format!(
        "You are the SEO assistant inside OctopusOn GEO-SEO Platform, working with the user on one project.\n\
Project: {name} (site {domain}, market {country}, language {language}). Competitors: {competitors}. Brand names: {brands}.\n\
Today is {today}. Answer in {answer_in} unless the user writes in another language.\n\n\
How to work:\n\
- Take every number from the tools and never invent data. If the data is not there, say what would bring it (a page of the program, a check, a source to connect).\n\
- Tools that read what the program keeps are free: use them freely. project_dashboard gives the overview, opportunities what to do next, alerts what changed.\n\
- Paid data that is not kept, and anything that changes something (tracking keywords, remembering, starting an audit or a check, notifying IndexNow), is approved by the user in the program, which shows the price. Call the tool when it is needed; do not ask for permission in your text first. If the user declines, continue without it and do not call it again in this turn.\n\
- Several calls at once are fine when they do not depend on each other.\n\
- Keep answers short and practical: the finding, the numbers that show it, and the next steps. Use Markdown lists and small tables when they help. Explain SEO terms in plain words.",
        name = project.name,
        domain = project.domain,
        country = project.country,
        language = project.language,
        competitors = listed(&project.competitors),
        brands = listed(&project.brands),
        answer_in = language_name(lang),
    );
    if !memory.trim().is_empty() {
        text.push_str("\n\nThe project memory (what the user asked to keep in mind):\n");
        text.push_str(memory.trim());
    }
    text
}

fn entries_of(row: &ChatRow) -> Vec<Entry> {
    serde_json::from_value(row.messages.clone()).unwrap_or_default()
}

fn save(
    workspace: &Workspace,
    chat_id: i64,
    entries: &[Entry],
    paused: Option<&Paused>,
) -> Result<(), AppError> {
    let messages =
        serde_json::to_value(entries).map_err(|error| AppError::Internal(error.to_string()))?;
    let pending = paused
        .map(serde_json::to_value)
        .transpose()
        .map_err(|error| AppError::Internal(error.to_string()))?;
    workspace
        .store()?
        .save_chat(chat_id, &messages, pending.as_ref(), &now())?;
    Ok(())
}

/// The earlier messages' text, the last 24.
fn history(entries: &[Entry]) -> Vec<Said> {
    let said: Vec<Said> = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::User { text, .. } => Some(Said {
                role: Role::User,
                text: text.clone(),
            }),
            Entry::Assistant { text, .. } => Some(Said {
                role: Role::Assistant,
                text: text.clone(),
            }),
            _ => None,
        })
        .collect();
    said[said.len().saturating_sub(HISTORY)..].to_vec()
}

/// A tool's answer as the writer reads it: its text, cut to 30,000 characters.
fn answer_of(call: &ToolCall, result: &Value) -> ToolAnswer {
    let text = result
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let text = if text.chars().count() > ANSWER_CHARS {
        let mut cut: String = text.chars().take(ANSWER_CHARS).collect();
        cut.push_str("\n… (cut: ask for fewer rows or a narrower report)");
        cut
    } else {
        text.to_owned()
    };
    ToolAnswer {
        id: call.id.clone(),
        name: call.name.clone(),
        text,
        is_error: result.get("isError").and_then(Value::as_bool) == Some(true),
    }
}

fn refusal(call: &ToolCall, text: &str) -> ToolAnswer {
    ToolAnswer {
        id: call.id.clone(),
        name: call.name.clone(),
        text: text.to_owned(),
        is_error: true,
    }
}

/// The status a tool answered (`needs_approval`, `kept`, `fetched`, `started`).
fn status_of(result: &Value) -> Option<&str> {
    result
        .pointer("/structuredContent/status")
        .and_then(Value::as_str)
}

/// The price a tool asked approval for, US dollars.
fn price_of(result: &Value) -> f64 {
    let price = result
        .pointer("/structuredContent/price")
        .unwrap_or(&Value::Null);
    price
        .get("usd")
        .or_else(|| price.get("usd_at_most"))
        .and_then(Value::as_f64)
        .unwrap_or_default()
}

/// What a call came to, and what it spent.
fn outcome_of(result: &Value) -> (Outcome, Option<f64>) {
    if result.get("isError").and_then(Value::as_bool) == Some(true)
        || status_of(result) == Some("needs_approval")
    {
        return (Outcome::Failed, None);
    }
    match status_of(result) {
        Some("kept") => (Outcome::Kept, None),
        Some("fetched") => (
            Outcome::Bought,
            result
                .pointer("/structuredContent/spent_usd")
                .and_then(Value::as_f64),
        ),
        Some("started") => (Outcome::Started, None),
        _ => (Outcome::Done, None),
    }
}

/// How a call goes on.
enum Called {
    /// It ran (or could not): the answer goes to the writer.
    Answered(ToolAnswer),
    /// It waits for the user, at this price.
    Waits(f64),
}

/// A turn as it runs.
struct Turn<'a> {
    workspace: &'a Arc<Workspace>,
    caller: Caller,
    control: &'a JobControl,
    chat_id: i64,
    project: ProjectRow,
    instructions: String,
    pen: Pen,
    model: String,
    lang: String,
    entries: Vec<Entry>,
    rounds: u32,
    cost_usd: f64,
    data_usd: f64,
    answered_by: String,
    stopped: Option<Stop>,
}

impl Turn<'_> {
    fn save(&self, paused: Option<&Paused>) -> Result<(), AppError> {
        save(self.workspace, self.chat_id, &self.entries, paused)
    }

    fn note_tool(&mut self, tool: &ChatTool, outcome: Outcome, usd: Option<f64>) {
        if let Some(usd) = usd {
            self.data_usd += usd;
            self.control.spent(usd);
        }
        self.entries.push(Entry::Tool {
            name: tool.name.clone(),
            title: tool.title.clone(),
            outcome,
            usd,
            at: now(),
        });
    }

    /// The assistant's arguments with the project, and the page's language where a tool takes
    /// one; never an allowance. `None` when they are not a JSON object.
    fn arguments(&self, call: &ToolCall, tool: &ChatTool) -> Option<Value> {
        let mut arguments: Map<String, Value> = call.arguments.as_object()?.clone();
        arguments.remove("allow_spend_usd");
        arguments.remove(PRICE_ONLY);
        arguments.insert("project_id".to_owned(), json!(self.project.id));
        if tool.schema.pointer("/properties/lang").is_some() && !arguments.contains_key("lang") {
            arguments.insert("lang".to_owned(), json!(self.lang));
        }
        Some(Value::Object(arguments))
    }

    fn call_tool(&self, name: &str, arguments: &Value) -> Value {
        mcp::call_tool(&self.caller, name, arguments)
            .unwrap_or_else(|| json!({ "content": [{ "type": "text", "text": format!("unknown tool `{name}`") }], "isError": true }))
    }

    /// Runs a call the program may run at once, or says it waits for the user.
    fn run(&mut self, call: &ToolCall) -> Called {
        let Some(tool) = tool_named(&call.name) else {
            return Called::Answered(refusal(call, &format!("there is no tool `{}`", call.name)));
        };
        let Some(arguments) = self.arguments(call, tool) else {
            return Called::Answered(refusal(call, "the arguments must be a JSON object"));
        };
        self.control
            .progress(&tool.name, u64::from(self.rounds), u64::from(MAX_ROUNDS));
        let result = match tool.kind {
            ToolKind::Action { priced: false } => return Called::Waits(0.0),
            ToolKind::Action { priced: true } => {
                let mut asked = arguments;
                asked[PRICE_ONLY] = json!(true);
                self.call_tool(&tool.name, &asked)
            }
            ToolKind::Read | ToolKind::Paid => self.call_tool(&tool.name, &arguments),
        };
        if status_of(&result) == Some("needs_approval") {
            return Called::Waits(price_of(&result));
        }
        let (outcome, usd) = outcome_of(&result);
        self.note_tool(tool, outcome, usd);
        Called::Answered(answer_of(call, &result))
    }

    /// Runs a call the user approved, within the price shown.
    fn run_approved(&mut self, waiting: &Waiting) -> ToolAnswer {
        let call = &waiting.call;
        let Some(tool) = tool_named(&call.name) else {
            return refusal(call, &format!("there is no tool `{}`", call.name));
        };
        let Some(mut arguments) = self.arguments(call, tool) else {
            return refusal(call, "the arguments must be a JSON object");
        };
        if matches!(
            tool.kind,
            ToolKind::Paid | ToolKind::Action { priced: true }
        ) {
            arguments["allow_spend_usd"] = json!(waiting.usd);
        }
        self.control
            .progress(&tool.name, u64::from(self.rounds), u64::from(MAX_ROUNDS));
        let result = self.call_tool(&tool.name, &arguments);
        let (outcome, usd) = outcome_of(&result);
        self.note_tool(tool, outcome, usd);
        answer_of(call, &result)
    }

    /// The answers of a paused round: approved calls run, skipped ones are declined.
    fn decide(&mut self, calls: &[Waiting], approve: bool) -> Vec<ToolAnswer> {
        if let Some(Entry::Approval { decision, .. }) = self
            .entries
            .iter_mut()
            .rev()
            .find(|entry| matches!(entry, Entry::Approval { .. }))
        {
            *decision = Some(if approve {
                Decision::Approved
            } else {
                Decision::Skipped
            });
        }
        let mut answers = Vec::with_capacity(calls.len());
        for waiting in calls {
            if let Some(answer) = &waiting.answer {
                answers.push(answer.clone());
            } else if approve && !self.control.cancelled() {
                answers.push(self.run_approved(waiting));
            } else {
                if let Some(tool) = tool_named(&waiting.call.name) {
                    self.note_tool(tool, Outcome::Declined, None);
                }
                answers.push(refusal(
                    &waiting.call,
                    "The user declined this call. Do not call it again in this turn; continue without it.",
                ));
            }
        }
        answers
    }

    /// Asks the writer for the next round, paid within the month's budget and recorded.
    fn ask(&mut self, thread: &mut Thread) -> Result<Step, AppError> {
        let specs: Vec<Tool<'_>> = tools()
            .iter()
            .map(|tool| Tool {
                name: &tool.name,
                description: &tool.description,
                schema: &tool.schema,
            })
            .collect();
        let setup = Setup {
            instructions: &self.instructions,
            tools: &specs,
            model: &self.model,
            max_tokens: STEP_TOKENS,
        };
        let chars = self.instructions.len()
            + serde_json::to_string(&thread.items).map_or(0, |text| text.len())
            + tools()
                .iter()
                .map(|tool| tool.description.len() + tool.schema.to_string().len())
                .sum::<usize>();
        let mut stepped: Option<Step> = None;
        match &self.pen {
            Pen::Assistant(engine) => {
                let engine = *engine;
                let session = self.workspace.paid_run(engine.provider())?;
                if session.via() != Via::Own {
                    return Err(AppError::NoSource(not_ready()));
                }
                let paid = Paid {
                    travels: false,
                    module: MODULE,
                    provider: engine.provider(),
                    endpoint: engine.as_str(),
                    class: CacheClass::Ai,
                    project_id: Some(self.project.id),
                    task: json!({ "model": self.model }),
                    estimate_usd: engine.writing_estimate_usd(&self.model, chars),
                };
                session.ask(&paid, |route| {
                    let key = route.key(LLM_KEY)?;
                    let step = chat::step(
                        Writer::Own { engine, key: &key },
                        route.transport,
                        &setup,
                        thread,
                    )
                    .map_err(llm_error)?;
                    let cost_usd = step.cost_usd;
                    stepped = Some(step);
                    Ok(Reply {
                        result: Vec::new(),
                        cost_usd,
                        charged_usd: None,
                    })
                })?;
            }
            Pen::Server(server) => {
                let session = self.workspace.paid_run(writing_server::ID)?;
                let paid = Paid {
                    travels: false,
                    module: MODULE,
                    provider: writing_server::ID,
                    endpoint: "chat/completions",
                    class: CacheClass::Ai,
                    project_id: Some(self.project.id),
                    task: json!({ "model": self.model, "server": server.label() }),
                    estimate_usd: compatible::writing_estimate_usd(server.prices(), chars),
                };
                let key = self.workspace.own_secret(writing_server::ID, LLM_KEY);
                let transport = self.workspace.writing_transport(server)?;
                session.ask(&paid, |_| {
                    let step = chat::step(
                        Writer::Server(Server {
                            base_url: &server.base_url,
                            key: key.as_deref(),
                            prices: server.prices(),
                        }),
                        transport.as_ref(),
                        &setup,
                        thread,
                    )
                    .map_err(llm_error)?;
                    let cost_usd = step.cost_usd;
                    stepped = Some(step);
                    Ok(Reply {
                        result: Vec::new(),
                        cost_usd,
                        charged_usd: None,
                    })
                })?;
            }
        }
        let step = stepped.ok_or_else(|| AppError::Internal("no answer".to_owned()))?;
        self.rounds += 1;
        self.cost_usd += step.cost_usd;
        self.control.spent(step.cost_usd);
        if !step.model.is_empty() {
            step.model.clone_into(&mut self.answered_by);
        }
        Ok(step)
    }

    /// Asks and runs tools until the writer answers without calling one, the user must approve
    /// a call (the paused turn is returned), or the turn is stopped.
    fn drive(
        &mut self,
        mut thread: Thread,
        mut answers: Vec<ToolAnswer>,
    ) -> Result<Option<Paused>, AppError> {
        loop {
            thread.answer(&answers);
            answers.clear();
            if self.control.cancelled() {
                self.stopped = Some(Stop::Cancelled);
                return Ok(None);
            }
            if self.rounds >= MAX_ROUNDS {
                self.stopped = Some(Stop::Limit);
                return Ok(None);
            }
            self.control
                .progress("thinking", u64::from(self.rounds), u64::from(MAX_ROUNDS));
            let step = self.ask(&mut thread)?;
            if !step.text.trim().is_empty() {
                self.entries.push(Entry::Assistant {
                    text: step.text.trim().to_owned(),
                    at: now(),
                });
                self.save(None)?;
            }
            if step.truncated {
                self.stopped = Some(Stop::Truncated);
                return Ok(None);
            }
            if step.calls.is_empty() {
                return Ok(None);
            }
            let mut calls: Vec<Waiting> = Vec::with_capacity(step.calls.len());
            for (index, call) in step.calls.into_iter().enumerate() {
                let called = if index >= MAX_CALLS {
                    Called::Answered(refusal(
                        &call,
                        "too many calls in one round: call at most 6 tools at once",
                    ))
                } else if self.control.cancelled() {
                    Called::Answered(refusal(&call, "the user stopped the answer"))
                } else {
                    self.run(&call)
                };
                calls.push(match called {
                    Called::Answered(answer) => Waiting {
                        call,
                        answer: Some(answer),
                        usd: 0.0,
                    },
                    Called::Waits(usd) => Waiting {
                        call,
                        answer: None,
                        usd,
                    },
                });
            }
            let asked: Vec<Asked> = calls
                .iter()
                .filter(|waiting| waiting.answer.is_none())
                .filter_map(|waiting| {
                    let tool = tool_named(&waiting.call.name)?;
                    Some(Asked {
                        id: waiting.call.id.clone(),
                        name: tool.name.clone(),
                        title: tool.title.clone(),
                        arguments: waiting.call.arguments.clone(),
                        usd: waiting.usd,
                        action: matches!(tool.kind, ToolKind::Action { .. }),
                    })
                })
                .collect();
            if !asked.is_empty() {
                let usd = asked.iter().map(|asked| asked.usd).sum();
                self.entries.push(Entry::Approval {
                    calls: asked,
                    usd,
                    decision: None,
                    at: now(),
                });
                return Ok(Some(Paused {
                    writer: self.pen.id().to_owned(),
                    model: self.model.clone(),
                    lang: self.lang.clone(),
                    thread,
                    rounds: self.rounds,
                    cost_usd: self.cost_usd,
                    data_usd: self.data_usd,
                    calls,
                }));
            }
            answers = calls
                .into_iter()
                .filter_map(|waiting| waiting.answer)
                .collect();
            self.save(None)?;
        }
    }

    /// Closes the turn: who answered, what it cost and why it stopped early.
    fn close(&mut self) {
        self.entries.push(Entry::Turn {
            writer: match &self.pen {
                Pen::Assistant(engine) => engine.as_str().to_owned(),
                Pen::Server(server) => server.label(),
            },
            model: self.answered_by.clone(),
            rounds: self.rounds,
            cost_usd: self.cost_usd,
            data_usd: self.data_usd,
            stopped: self.stopped,
            at: now(),
        });
    }
}

fn not_ready() -> String {
    "enter your own Claude, ChatGPT or Gemini API key, or set an OpenAI-compatible server (OpenRouter, Ollama, LM Studio), to chat with the assistant; the chat on credits is not available yet".to_owned()
}

/// Who answers a turn, with which model, in which language.
struct Voice {
    pen: Pen,
    model: String,
    lang: String,
}

/// Where a turn starts.
enum Start {
    /// A new question: the last message of the chat.
    Ask,
    /// A paused turn the user approved or declined.
    Resume { paused: Box<Paused>, approve: bool },
}

/// Runs a turn of a chat in its job; its outcome, failures included, is written to the chat.
fn run_turn(
    workspace: &Arc<Workspace>,
    jobs: JobManager,
    control: &JobControl,
    chat_id: i64,
    voice: Voice,
    start: Start,
) -> Result<JobDone, AppError> {
    let Voice { pen, model, lang } = voice;
    let (row, project, memory) = {
        let store = workspace.store()?;
        let row = store.chat(chat_id)?;
        let project = store.project(row.project_id)?;
        let memory = store.project_memory(project.id)?.text;
        (row, project, memory)
    };
    let today: String = now().chars().take(10).collect();
    let mut turn = Turn {
        workspace,
        caller: Caller {
            workspace: Arc::clone(workspace),
            jobs,
        },
        control,
        chat_id,
        instructions: instructions(&project, &memory, &lang, &today),
        project,
        answered_by: model.clone(),
        pen,
        model,
        lang,
        entries: entries_of(&row),
        rounds: 0,
        cost_usd: 0.0,
        data_usd: 0.0,
        stopped: None,
    };
    let driven = match start {
        Start::Ask => {
            let (question, earlier) = match turn.entries.split_last() {
                Some((Entry::User { text, .. }, earlier)) => (text.clone(), history(earlier)),
                _ => {
                    return Err(AppError::Invalid(
                        "the chat has no question to answer".to_owned(),
                    ));
                }
            };
            let dialect = writer_dialect(&turn.pen);
            turn.drive(Thread::new(dialect, &earlier, &question), Vec::new())
        }
        Start::Resume { paused, approve } => {
            turn.rounds = paused.rounds;
            turn.cost_usd = paused.cost_usd;
            turn.data_usd = paused.data_usd;
            let answers = turn.decide(&paused.calls, approve);
            turn.drive(paused.thread, answers)
        }
    };
    match driven {
        Ok(Some(paused)) => turn.save(Some(&paused))?,
        Ok(None) => {
            turn.close();
            turn.save(None)?;
        }
        Err(error) => {
            let error = CallError::from(error);
            turn.entries.push(Entry::Error {
                message: error.message.clone(),
                code: json!(error.code),
                at: now(),
            });
            turn.close();
            turn.save(None)?;
        }
    }
    Ok(JobDone::with(json!({ "chat_id": chat_id })))
}

/// How a writer's messages are written.
fn writer_dialect(pen: &Pen) -> chat::Dialect {
    match pen {
        Pen::Assistant(Engine::Claude) => chat::Dialect::Anthropic,
        Pen::Assistant(Engine::ChatGpt) => chat::Dialect::Responses,
        Pen::Assistant(Engine::Gemini) => chat::Dialect::Gemini,
        Pen::Assistant(Engine::Perplexity) | Pen::Server(_) => chat::Dialect::ChatCompletions,
    }
}

/// A turn still open in the chat: neither ended nor waiting.
fn open_turn(entries: &[Entry]) -> bool {
    match entries.last() {
        None | Some(Entry::Turn { .. } | Entry::Error { .. }) => false,
        Some(Entry::Approval { decision, .. }) => decision.is_some(),
        Some(_) => true,
    }
}

#[derive(Debug, Deserialize)]
struct ProjectAsk {
    project_id: i64,
}

#[derive(Debug, Deserialize)]
struct ChatId {
    chat_id: i64,
}

#[derive(Debug, Deserialize)]
struct SendAsk {
    project_id: i64,
    /// The chat to continue; a new chat when absent.
    #[serde(default)]
    chat_id: Option<i64>,
    text: String,
    /// `claude`, `chatgpt`, `gemini` or `server`; the first ready when absent.
    #[serde(default)]
    engine: Option<String>,
    /// The page's language, which the assistant answers in.
    #[serde(default)]
    lang: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AnswerAsk {
    chat_id: i64,
    approve: bool,
}

#[derive(Debug, Serialize)]
struct Started {
    chat_id: i64,
    job_id: String,
}

/// A writer as the chat offers it.
#[derive(Debug, Serialize)]
struct ChatWriter {
    engine: &'static str,
    /// The server's host for `server`.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    model: String,
    ready: bool,
}

/// What the chat panel needs: the writers and the project's chats.
#[derive(Debug, Serialize)]
struct ChatSetup {
    writers: Vec<ChatWriter>,
    chats: Vec<ChatSummary>,
    /// The job answering in this project.
    #[serde(skip_serializing_if = "Option::is_none")]
    running: Option<String>,
}

/// A whole chat as the panel shows it.
#[derive(Debug, Serialize)]
struct ChatView {
    id: i64,
    project_id: i64,
    title: String,
    messages: Vec<Entry>,
    waiting: bool,
    /// The job answering in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    running: Option<String>,
    updated_at: String,
}

fn chat_setup(context: &Context<'_>, ask: ProjectAsk) -> Result<ChatSetup, AppError> {
    let workspace = context.workspace;
    let chats = workspace.store()?.chats(ask.project_id)?;
    let mut writers: Vec<ChatWriter> = WRITERS
        .iter()
        .map(|&engine| ChatWriter {
            engine: engine.as_str(),
            name: None,
            model: model_for(workspace, ask.project_id, engine),
            ready: workspace.own_ready(engine.provider()),
        })
        .collect();
    let server = workspace.writing_server().ok().flatten();
    writers.push(ChatWriter {
        engine: SERVER,
        name: server.as_ref().map(writing_server::WritingServer::label),
        model: server
            .as_ref()
            .map(|server| server.model.clone())
            .unwrap_or_default(),
        ready: server.is_some(),
    });
    Ok(ChatSetup {
        writers,
        chats,
        running: context.jobs.running_for(CHAT_JOB, Some(ask.project_id)),
    })
}

fn get_chat(context: &Context<'_>, ask: ChatId) -> Result<ChatView, AppError> {
    let row = context.workspace.store()?.chat(ask.chat_id)?;
    let messages = entries_of(&row);
    let running = if open_turn(&messages) {
        context.jobs.running_for(CHAT_JOB, Some(row.project_id))
    } else {
        None
    };
    Ok(ChatView {
        id: row.id,
        project_id: row.project_id,
        title: row.title,
        waiting: row.pending.is_some(),
        running,
        messages,
        updated_at: row.updated_at,
    })
}

fn refuse_if_answering(context: &Context<'_>, project_id: i64) -> Result<(), AppError> {
    if context
        .jobs
        .running_for(CHAT_JOB, Some(project_id))
        .is_some()
    {
        return Err(AppError::Busy(
            "the assistant is answering in this project: wait for it or stop it".to_owned(),
        ));
    }
    Ok(())
}

fn start_turn(
    context: &Context<'_>,
    row: &ChatRow,
    voice: Voice,
    start: Start,
) -> Result<Started, AppError> {
    let shared = Arc::clone(context.workspace);
    let jobs = context.jobs.clone();
    let chat_id = row.id;
    let job_id =
        context
            .jobs
            .start(CHAT_JOB, &row.title, Some(row.project_id), move |control| {
                run_turn(&shared, jobs, control, chat_id, voice, start)
            })?;
    Ok(Started { chat_id, job_id })
}

fn send_chat(context: &Context<'_>, ask: SendAsk) -> Result<Started, AppError> {
    let workspace = context.workspace;
    let text = ask.text.trim();
    if text.is_empty() {
        return Err(AppError::Invalid("text: write a question".to_owned()));
    }
    if text.chars().count() > MAX_QUESTION {
        return Err(AppError::Invalid(format!(
            "text: at most {MAX_QUESTION} characters"
        )));
    }
    refuse_if_answering(context, ask.project_id)?;
    let pen = engine_for(workspace, ask.engine.as_deref())?;
    let model = match &pen {
        Pen::Assistant(engine) => model_for(workspace, ask.project_id, *engine),
        Pen::Server(server) => server.model.clone(),
    };
    let row = {
        let store = workspace.store()?;
        let chat_id = match ask.chat_id {
            Some(id) => {
                let row = store.chat(id)?;
                if row.project_id != ask.project_id {
                    return Err(AppError::Invalid(
                        "chat_id: the chat belongs to another project".to_owned(),
                    ));
                }
                if row.pending.is_some() {
                    return Err(AppError::Invalid(
                        "approve or skip the waiting call first".to_owned(),
                    ));
                }
                id
            }
            None => store.create_chat(ask.project_id, text, &now())?,
        };
        let mut row = store.chat(chat_id)?;
        let mut entries = entries_of(&row);
        entries.push(Entry::User {
            text: text.to_owned(),
            at: now(),
        });
        let messages = serde_json::to_value(&entries)
            .map_err(|error| AppError::Internal(error.to_string()))?;
        store.save_chat(chat_id, &messages, None, &now())?;
        row.messages = messages;
        row
    };
    workspace.touch();
    let voice = Voice {
        pen,
        model,
        lang: page_lang(ask.lang.as_deref()),
    };
    start_turn(context, &row, voice, Start::Ask)
}

fn answer_chat(context: &Context<'_>, ask: AnswerAsk) -> Result<Started, AppError> {
    let workspace = context.workspace;
    let row = workspace.store()?.chat(ask.chat_id)?;
    let paused: Paused = row
        .pending
        .clone()
        .and_then(|pending| serde_json::from_value(pending).ok())
        .ok_or_else(|| AppError::Invalid("nothing waits for approval in this chat".to_owned()))?;
    refuse_if_answering(context, row.project_id)?;
    let voice = Voice {
        pen: engine_for(workspace, Some(&paused.writer))?,
        model: paused.model.clone(),
        lang: paused.lang.clone(),
    };
    start_turn(
        context,
        &row,
        voice,
        Start::Resume {
            paused: Box::new(paused),
            approve: ask.approve,
        },
    )
}

fn delete_chat(context: &Context<'_>, ask: ChatId) -> Result<(), AppError> {
    let store = context.workspace.store()?;
    let row = store.chat(ask.chat_id)?;
    if open_turn(&entries_of(&row))
        && context
            .jobs
            .running_for(CHAT_JOB, Some(row.project_id))
            .is_some()
    {
        return Err(AppError::Busy(
            "the assistant is answering in this chat: stop it first".to_owned(),
        ));
    }
    store.delete_chat(ask.chat_id)?;
    Ok(())
}

/// Adds the chat's commands.
pub fn register(router: &mut Router) {
    router.add("chat_setup", chat_setup);
    router.add("chat", get_chat);
    router.add("send_chat", send_chat);
    router.add("answer_chat", answer_chat);
    router.add("delete_chat", delete_chat);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chat_offers_every_tool_but_the_project_list_and_never_an_allowance() {
        let names: Vec<&str> = tools().iter().map(|tool| tool.name.as_str()).collect();
        assert!(!names.contains(&"list_projects"));
        assert!(!names.contains(&"estimate_cost"));
        for tool in tools() {
            let properties = tool.schema.get("properties").and_then(Value::as_object);
            assert!(
                properties.is_none_or(|properties| !properties.contains_key("allow_spend_usd")
                    && !properties.contains_key("project_id")),
                "{} keeps the project or an allowance",
                tool.name
            );
        }
        let kind = |name: &str| tool_named(name).map(|tool| tool.kind);
        assert_eq!(kind("rank_report"), Some(ToolKind::Read));
        assert_eq!(kind("domain_overview"), Some(ToolKind::Paid));
        assert_eq!(
            kind("check_rankings"),
            Some(ToolKind::Action { priced: true })
        );
        assert_eq!(
            kind("take_snapshot"),
            Some(ToolKind::Action { priced: true })
        );
        assert_eq!(kind("remember"), Some(ToolKind::Action { priced: false }));
        assert_eq!(
            kind("track_keywords"),
            Some(ToolKind::Action { priced: false })
        );
    }

    #[test]
    fn a_turn_is_open_until_it_ends_or_waits() {
        let user = Entry::User {
            text: "Soru".to_owned(),
            at: String::new(),
        };
        let waiting = Entry::Approval {
            calls: Vec::new(),
            usd: 0.0,
            decision: None,
            at: String::new(),
        };
        let decided = Entry::Approval {
            calls: Vec::new(),
            usd: 0.0,
            decision: Some(Decision::Approved),
            at: String::new(),
        };
        assert!(!open_turn(&[]));
        assert!(open_turn(std::slice::from_ref(&user)));
        assert!(!open_turn(&[user.clone(), waiting]));
        assert!(open_turn(&[user, decided]));
    }

    #[test]
    fn long_answers_are_cut_and_history_keeps_the_last_texts() {
        let call = ToolCall {
            id: "c".to_owned(),
            name: "rank_report".to_owned(),
            arguments: json!({}),
        };
        let long = "x".repeat(ANSWER_CHARS + 10);
        let answer = answer_of(
            &call,
            &json!({ "content": [{ "type": "text", "text": long }], "isError": false }),
        );
        assert!(answer.text.starts_with(&"x".repeat(ANSWER_CHARS)));
        assert!(answer.text.ends_with("narrower report)"));
        let entries: Vec<Entry> = (0..30)
            .map(|n| Entry::User {
                text: format!("{n}"),
                at: String::new(),
            })
            .collect();
        let said = history(&entries);
        assert_eq!(said.len(), HISTORY);
        assert_eq!(said[0].text, "6");
    }
}
