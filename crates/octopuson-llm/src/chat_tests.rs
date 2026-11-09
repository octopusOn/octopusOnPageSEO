use octopuson_core::http::testing::FakeTransport;
use serde_json::{Value, json};

use super::*;
use crate::compatible::Server;

fn body(transport: &FakeTransport, index: usize) -> Value {
    serde_json::from_slice(transport.requests()[index].body.as_deref().unwrap()).unwrap()
}

fn header(transport: &FakeTransport, index: usize, name: &str) -> Option<String> {
    transport.requests()[index]
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.clone())
}

fn schema() -> Value {
    json!({ "type": "object", "properties": { "days": { "type": "integer" } }, "required": [], "additionalProperties": false })
}

fn setup<'a>(tools: &'a [Tool<'a>], model: &'a str) -> Setup<'a> {
    Setup {
        instructions: "You are the SEO assistant.",
        tools,
        model,
        max_tokens: 4_000,
    }
}

fn answer(id: &str, text: &str) -> ToolAnswer {
    ToolAnswer {
        id: id.to_owned(),
        name: "rank_report".to_owned(),
        text: text.to_owned(),
        is_error: false,
    }
}

#[test]
fn a_turn_starts_with_the_user_and_joins_messages_of_one_role() {
    let history = [
        Said {
            role: Role::Assistant,
            text: "Merhaba!".to_owned(),
        },
        Said {
            role: Role::User,
            text: "Sıralamalar?".to_owned(),
        },
        Said {
            role: Role::User,
            text: " ".to_owned(),
        },
        Said {
            role: Role::User,
            text: "Bu hafta.".to_owned(),
        },
        Said {
            role: Role::Assistant,
            text: "3 kelime yükseldi.".to_owned(),
        },
    ];
    let thread = Thread::new(Dialect::Anthropic, &history, "Hangileri?");
    assert_eq!(
        thread.items,
        vec![
            json!({ "role": "user", "content": [{ "type": "text", "text": "Sıralamalar?\n\nBu hafta." }] }),
            json!({ "role": "assistant", "content": [{ "type": "text", "text": "3 kelime yükseldi." }] }),
            json!({ "role": "user", "content": [{ "type": "text", "text": "Hangileri?" }] }),
        ]
    );
    let gemini = Thread::new(Dialect::Gemini, &history, "Hangileri?");
    assert_eq!(
        gemini.items[1],
        json!({ "role": "model", "parts": [{ "text": "3 kelime yükseldi." }] })
    );
    let server = Thread::new(Dialect::ChatCompletions, &[], "Merhaba");
    assert_eq!(
        server.items,
        vec![json!({ "role": "user", "content": "Merhaba" })]
    );
}

#[test]
fn claude_calls_tools_with_cached_tools_and_keeps_its_thinking() {
    let transport = FakeTransport::new()
        .reply(
            200,
            json!({
                "model": "claude-opus-5-5",
                "content": [
                    { "type": "thinking", "thinking": "Sıralamalara bakmalıyım.", "signature": "sig-1" },
                    { "type": "text", "text": "Sıralamalara bakıyorum." },
                    { "type": "tool_use", "id": "toolu_1", "name": "rank_report", "input": { "days": 7 } }
                ],
                "stop_reason": "tool_use",
                "usage": { "input_tokens": 100, "cache_creation_input_tokens": 2_000, "cache_read_input_tokens": 0, "output_tokens": 50 }
            })
            .to_string(),
        )
        .reply(
            200,
            json!({
                "model": "claude-opus-5-5",
                "content": [{ "type": "text", "text": "Üç kelime yükseldi." }],
                "stop_reason": "end_turn",
                "usage": { "input_tokens": 20, "cache_read_input_tokens": 2_100, "output_tokens": 30 }
            })
            .to_string(),
        );
    let schema = schema();
    let tools = [Tool {
        name: "rank_report",
        description: "Rankings.",
        schema: &schema,
    }];
    let writer = Writer::Own {
        engine: Engine::Claude,
        key: "sk-ant-test",
    };
    let mut thread = Thread::new(Dialect::Anthropic, &[], "Sıralamalar nasıl?");
    let first = step(writer, &transport, &setup(&tools, ""), &mut thread).unwrap();
    assert_eq!(first.text, "Sıralamalara bakıyorum.");
    assert_eq!(
        first.calls,
        vec![ToolCall {
            id: "toolu_1".to_owned(),
            name: "rank_report".to_owned(),
            arguments: json!({ "days": 7 })
        }]
    );
    assert!(!first.truncated);
    assert_eq!(first.input_tokens, 2_100);
    assert!(
        (first.cost_usd - (100.0 * 4.0 + 2_000.0 * 1.25 * 4.0 + 50.0 * 20.0) / 1e6).abs() < 1e-12
    );
    let sent = body(&transport, 0);
    assert_eq!(
        sent["model"], "claude-opus-5-5",
        "the engine's default model"
    );
    assert_eq!(
        sent["system"][0]["cache_control"],
        json!({ "type": "ephemeral" })
    );
    assert_eq!(sent["tools"][0]["input_schema"], schema);
    assert_eq!(
        sent["messages"][0]["content"][0]["cache_control"],
        json!({ "type": "ephemeral" })
    );
    assert_eq!(sent["thinking"], json!({ "type": "adaptive" }));
    assert_eq!(
        header(&transport, 0, "x-api-key").as_deref(),
        Some("sk-ant-test")
    );
    assert_eq!(thread.items.len(), 2);
    assert_eq!(
        thread.items[1]["content"][0]["type"], "thinking",
        "the thinking goes back unchanged"
    );
    assert!(
        thread.items[0]["content"][0].get("cache_control").is_none(),
        "the cache mark is not kept"
    );

    thread.answer(&[answer("toolu_1", "{\"rising\":3}")]);
    assert_eq!(
        thread.items[2],
        json!({ "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "toolu_1", "content": "{\"rising\":3}", "is_error": false }] })
    );
    let last = step(writer, &transport, &setup(&tools, ""), &mut thread).unwrap();
    assert_eq!(last.text, "Üç kelime yükseldi.");
    assert_eq!(last.calls, Vec::new());
    let sent = body(&transport, 1);
    assert_eq!(sent["messages"].as_array().unwrap().len(), 3);
    assert_eq!(
        sent["messages"][2]["content"][0]["cache_control"],
        json!({ "type": "ephemeral" })
    );
    assert!(
        sent["messages"][0]["content"][0]
            .get("cache_control")
            .is_none()
    );
    assert!((last.cost_usd - (20.0 * 4.0 + 2_100.0 * 0.1 * 4.0 + 30.0 * 20.0) / 1e6).abs() < 1e-12);
}

#[test]
fn chatgpt_calls_functions_and_keeps_its_reasoning_items() {
    let transport = FakeTransport::new().reply(
        200,
        json!({
            "model": "gpt-5.5",
            "status": "completed",
            "output": [
                { "type": "reasoning", "id": "rs_1", "summary": [] },
                { "type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "rank_report", "arguments": "{\"days\":7}", "status": "completed" },
                { "type": "function_call", "id": "fc_2", "call_id": "call_2", "name": "alerts", "arguments": "{not json" }
            ],
            "usage": { "input_tokens": 1_000, "input_tokens_details": { "cached_tokens": 800 }, "output_tokens": 100 }
        })
        .to_string(),
    );
    let schema = schema();
    let tools = [Tool {
        name: "rank_report",
        description: "Rankings.",
        schema: &schema,
    }];
    let writer = Writer::Own {
        engine: Engine::ChatGpt,
        key: "sk-test",
    };
    let mut thread = Thread::new(Dialect::Responses, &[], "Sıralamalar?");
    let step = step(writer, &transport, &setup(&tools, "gpt-5.5"), &mut thread).unwrap();
    assert_eq!(step.calls.len(), 2);
    assert_eq!(step.calls[0].id, "call_1");
    assert_eq!(step.calls[0].arguments, json!({ "days": 7 }));
    assert_eq!(step.calls[1].arguments, Value::Null, "unreadable arguments");
    assert!(
        (step.cost_usd - ((1_000.0 * 2.5 + 100.0 * 15.0) - 800.0 * 2.5 * 0.9) / 1e6).abs() < 1e-12
    );
    let sent = body(&transport, 0);
    assert_eq!(sent["instructions"], "You are the SEO assistant.");
    assert_eq!(
        sent["tools"][0],
        json!({ "type": "function", "name": "rank_report", "description": "Rankings.", "parameters": schema, "strict": false })
    );
    assert_eq!(thread.items.len(), 4, "the question and every output item");
    assert_eq!(thread.items[1]["type"], "reasoning");
    thread.answer(&[
        answer("call_1", "{}"),
        answer("call_2", "arguments are not JSON"),
    ]);
    assert_eq!(
        thread.items[4],
        json!({ "type": "function_call_output", "call_id": "call_1", "output": "{}" })
    );
    assert_eq!(thread.items.len(), 6);
}

#[test]
fn gemini_numbers_its_calls_and_keeps_thought_signatures() {
    let transport = FakeTransport::new().reply(
        200,
        json!({
            "modelVersion": "gemini-3.8-flash",
            "candidates": [{
                "content": { "role": "model", "parts": [
                    { "text": "Düşünüyorum", "thought": true },
                    { "functionCall": { "name": "rank_report", "args": { "days": 7 } }, "thoughtSignature": "sig" }
                ] },
                "finishReason": "STOP"
            }],
            "usageMetadata": { "promptTokenCount": 1_000, "candidatesTokenCount": 10, "thoughtsTokenCount": 40 }
        })
        .to_string(),
    );
    let schema = schema();
    let tools = [Tool {
        name: "rank_report",
        description: "Rankings.",
        schema: &schema,
    }];
    let writer = Writer::Own {
        engine: Engine::Gemini,
        key: "gm-test",
    };
    let mut thread = Thread::new(Dialect::Gemini, &[], "Sıralamalar?");
    let step = step(
        writer,
        &transport,
        &setup(&tools, "gemini-3.8-flash"),
        &mut thread,
    )
    .unwrap();
    assert_eq!(step.text, "", "thoughts are not the answer");
    assert_eq!(step.calls[0].id, "local-1");
    assert_eq!(step.output_tokens, 50);
    let sent = body(&transport, 0);
    assert_eq!(
        sent["tools"][0]["functionDeclarations"][0]["parametersJsonSchema"],
        schema
    );
    assert_eq!(
        sent["systemInstruction"]["parts"][0]["text"],
        "You are the SEO assistant."
    );
    assert_eq!(thread.items[1]["parts"][1]["thoughtSignature"], "sig");
    thread.answer(&[answer("local-1", "{\"rising\":3}")]);
    assert_eq!(
        thread.items[2],
        json!({ "role": "user", "parts": [{ "functionResponse": { "name": "rank_report", "response": { "result": "{\"rising\":3}" } } }] })
    );
}

#[test]
fn servers_get_function_tools_and_answers_as_tool_messages() {
    let transport = FakeTransport::new().reply(
        200,
        json!({
            "model": "qwen3:14b",
            "choices": [{
                "message": { "role": "assistant", "content": "<think>hmm</think>Bakıyorum.", "tool_calls": [
                    { "id": "c1", "type": "function", "function": { "name": "rank_report", "arguments": "{\"days\":7}" } },
                    { "type": "function", "function": { "name": "alerts", "arguments": { "unread": true } } }
                ] },
                "finish_reason": "tool_calls"
            }],
            "usage": { "prompt_tokens": 500, "completion_tokens": 20, "cost": 0.001 }
        })
        .to_string(),
    );
    let schema = schema();
    let tools = [Tool {
        name: "rank_report",
        description: "Rankings.",
        schema: &schema,
    }];
    let writer = Writer::Server(Server {
        base_url: "http://localhost:11434/v1",
        key: None,
        prices: (0.0, 0.0),
    });
    let mut thread = Thread::new(Dialect::ChatCompletions, &[], "Sıralamalar?");
    let step = step(writer, &transport, &setup(&tools, "qwen3:14b"), &mut thread).unwrap();
    assert_eq!(step.text, "Bakıyorum.");
    assert_eq!(step.calls[1].id, "local-2");
    assert_eq!(step.calls[1].arguments, json!({ "unread": true }));
    assert!((step.cost_usd - 0.001).abs() < 1e-12);
    let sent = body(&transport, 0);
    assert_eq!(
        transport.requests()[0].url,
        "http://localhost:11434/v1/chat/completions"
    );
    assert_eq!(
        sent["messages"][0],
        json!({ "role": "system", "content": "You are the SEO assistant." })
    );
    assert_eq!(sent["tools"][0]["function"]["parameters"], schema);
    assert_eq!(
        thread.items[1]["tool_calls"][1]["function"]["arguments"],
        "{\"unread\":true}"
    );
    thread.answer(&[answer("c1", "{}")]);
    assert_eq!(
        thread.items[2],
        json!({ "role": "tool", "tool_call_id": "c1", "content": "{}" })
    );
}

#[test]
fn a_cut_answer_calls_nothing_and_some_writers_cannot_chat() {
    let transport = FakeTransport::new().reply(
        200,
        json!({
            "content": [{ "type": "text", "text": "Uzun bir" }, { "type": "tool_use", "id": "t", "name": "rank_report", "input": {} }],
            "stop_reason": "max_tokens",
            "usage": { "input_tokens": 10, "output_tokens": 4_000 }
        })
        .to_string(),
    );
    let writer = Writer::Own {
        engine: Engine::Claude,
        key: "k",
    };
    let mut thread = Thread::new(Dialect::Anthropic, &[], "Soru");
    let cut = step(
        writer,
        &transport,
        &setup(&[], "claude-haiku-5-5"),
        &mut thread,
    )
    .unwrap();
    assert!(cut.truncated);
    assert_eq!(cut.calls, Vec::new());
    assert!(
        body(&transport, 0).get("tools").is_none(),
        "no tools, no tool list"
    );

    let perplexity = Writer::Own {
        engine: Engine::Perplexity,
        key: "k",
    };
    let mut thread = Thread::new(perplexity.dialect(), &[], "Soru");
    assert!(matches!(
        step(perplexity, &transport, &setup(&[], ""), &mut thread),
        Err(LlmError::Invalid(_))
    ));
    let mut begun_by_claude = Thread::new(Dialect::Anthropic, &[], "Soru");
    let gemini = Writer::Own {
        engine: Engine::Gemini,
        key: "k",
    };
    assert!(matches!(
        step(gemini, &transport, &setup(&[], ""), &mut begun_by_claude),
        Err(LlmError::Invalid(_))
    ));
    let server = Writer::Server(Server {
        base_url: "http://localhost:1/v1",
        key: None,
        prices: (0.0, 0.0),
    });
    let mut thread = Thread::new(Dialect::ChatCompletions, &[], "Soru");
    assert!(
        matches!(
            step(server, &transport, &setup(&[], " "), &mut thread),
            Err(LlmError::Invalid(_))
        ),
        "a server needs a model"
    );
    assert_eq!(transport.requests().len(), 1, "nothing else was sent");
}
