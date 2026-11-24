import {
  credit,
  createToken,
  type Db,
  masterKey,
  saveConnector,
  SEED_CONNECTORS,
  setConnectorSecret,
  userUsageByApp,
  wallet,
} from "@octopusseo/cloud-core";
import { addUser, testDb } from "@octopusseo/cloud-core/testing";
import { afterAll, beforeAll, beforeEach, describe, expect, it } from "vitest";

import { createApp } from "../app.ts";
import { Concurrency, RateLimiter } from "../limits.ts";
import { Registry } from "../registry.ts";

let db: Db;
let close: () => Promise<void>;
let userId: string;
let token: string;
const key = masterKey(Buffer.alloc(32, 7).toString("base64"));

let upstreamHandler: (request: Request) => Promise<Response> | Response = () => new Response("unset", { status: 500 });
let gateway: ReturnType<typeof createApp>;

async function activateAiSeed(id: string, apiKey: string) {
  const seed = SEED_CONNECTORS.find((c) => c.id === id)!;
  await saveConnector(db, { ...seed, status: "active", terms: { confirmed: true, note: "test" } }, "test");
  await setConnectorSecret(db, key, id, "api_key", apiKey, "test");
}

beforeAll(async () => {
  ({ db, close } = await testDb());
  await activateAiSeed("openai", "sk-openai-server-secret");
  await activateAiSeed("anthropic", "sk-ant-server-secret");
  await activateAiSeed("google", "AIza-gemini-server-secret");
  userId = await addUser(db, "multi-app@octopuson.com");
  await credit(db, userId, "purchase", 1_000_000); // $1.00 = 1,000 credits
  token = (await createToken(db, userId, "MacBook Pro", "OctoAgentBrowser/1.0.0")).value;
});

afterAll(async () => close());

beforeEach(() => {
  gateway = createApp({
    db,
    key,
    portalUrl: "https://my.octopuson.com",
    trustProxy: false,
    registry: new Registry(db, key, 0),
    fetch: (request) => Promise.resolve(upstreamHandler(request)),
    limiter: new RateLimiter(),
    concurrency: new Concurrency(),
    log: () => {},
  });
});

describe("unified multi-provider AI credit gateway", () => {
  it("lists active AI connectors in /v1/ai/models and /v1/catalog without secrets", async () => {
    const res = await gateway.request("/v1/ai/models", { headers: { authorization: `Bearer ${token}` } });
    expect(res.status).toBe(200);
    const body = (await res.json()) as { providers: { id: string; models: string[] }[]; aliases: string[] };
    expect(body.providers.map((p) => p.id).sort()).toEqual(["anthropic", "google", "openai"]);
    expect(body.aliases).toContain("octopuson-agent-pro");
    expect(JSON.stringify(body)).not.toContain("server-secret");
  });

  it("bills OpenAI, Anthropic (with tool translation), and Google Gemini from the same wallet and tracks app usage", async () => {
    const startBal = (await wallet(db, userId)).availableMicros;

    // 1. OpenAI GPT-5 Mini from OctoAgentBrowser
    let seenOpenAiBody: Record<string, unknown> = {};
    upstreamHandler = async (req) => {
      expect(req.headers.get("authorization")).toBe("Bearer sk-openai-server-secret");
      seenOpenAiBody = (await req.json()) as Record<string, unknown>;
      return Response.json({
        id: "chatcmpl-1",
        model: "gpt-5-mini-2025-08-07",
        choices: [{ index: 0, finish_reason: "stop", message: { role: "assistant", content: "En ucuz uçuş 1.290 TL." } }],
        usage: { prompt_tokens: 4000, completion_tokens: 1000, prompt_tokens_details: { cached_tokens: 0 } },
      });
    };

    const r1 = await gateway.request("/v1/ai/chat/completions", {
      method: "POST",
      headers: {
        authorization: `Bearer ${token}`,
        "content-type": "application/json",
        "x-octopus-app": "OctoAgentBrowser/1.0.0 macOS",
      },
      body: JSON.stringify({
        model: "openai/gpt-5-mini",
        max_tokens: 1024,
        temperature: 0.2,
        messages: [{ role: "user", content: "İstanbul Ankara bilet bak" }],
      }),
    });
    expect(r1.status).toBe(200);
    expect("max_completion_tokens" in seenOpenAiBody).toBe(true);
    expect("temperature" in seenOpenAiBody).toBe(false);
    expect(Number(r1.headers.get("x-octopus-charge-usd"))).toBeGreaterThan(0);
    const b1 = (await r1.json()) as { octopuson_billing: { connector: string; credits_charged: number } };
    expect(b1.octopuson_billing.connector).toBe("openai");
    expect(b1.octopuson_billing.credits_charged).toBeGreaterThan(0);

    // 2. Anthropic Claude Sonnet 4.5 with tool_use translated cleanly to OpenAI format (from OctoPDF)
    upstreamHandler = async (req) => {
      expect(req.headers.get("x-api-key")).toBe("sk-ant-server-secret");
      return Response.json({
        id: "msg_1",
        model: "claude-sonnet-4-5-20250929",
        stop_reason: "tool_use",
        content: [{ type: "tool_use", id: "toolu_1", name: "snapshot", input: { full: "true" } }],
        usage: { input_tokens: 1000, output_tokens: 200 },
      });
    };

    const r2 = await gateway.request("/v1/ai/chat", {
      method: "POST",
      headers: {
        authorization: `Bearer ${token}`,
        "content-type": "application/json",
        "x-octopus-app": "OctoPDF/1.2.0 macOS",
      },
      body: JSON.stringify({
        model: "anthropic/claude-sonnet-4-5",
        messages: [{ role: "user", content: "Sayfayı incele" }],
        tools: [{ type: "function", function: { name: "snapshot", description: "snap", parameters: { type: "object", properties: {} } } }],
      }),
    });
    expect(r2.status).toBe(200);
    const b2 = (await r2.json()) as {
      choices: Array<{ message: { tool_calls?: Array<{ function: { name: string } }> } }>;
      octopuson_billing: { connector: string };
    };
    expect(b2.octopuson_billing.connector).toBe("anthropic");
    expect(b2.choices[0]?.message.tool_calls?.[0]?.function.name).toBe("snapshot");

    // 3. Google Gemini 2.5 Flash functionCall normalized to OpenAI format (from OctoMind)
    upstreamHandler = async (req) => {
      expect(req.headers.get("x-goog-api-key")).toBe("AIza-gemini-server-secret");
      return Response.json({
        modelVersion: "gemini-2.5-flash",
        candidates: [{ finishReason: "STOP", content: { parts: [{ functionCall: { name: "extract", args: { mode: "tables" } } }] } }],
        usageMetadata: { promptTokenCount: 2000, candidatesTokenCount: 300 },
      });
    };

    const r3 = await gateway.request("/v1/ai/chat/completions", {
      method: "POST",
      headers: {
        authorization: `Bearer ${token}`,
        "content-type": "application/json",
        "x-octopus-app": "OctoMind/1.0.0 macOS",
      },
      body: JSON.stringify({
        model: "google/gemini-2.5-flash",
        messages: [{ role: "user", content: "Tabloyu çıkar" }],
      }),
    });
    expect(r3.status).toBe(200);
    const b3 = (await r3.json()) as { choices: Array<{ message: { tool_calls?: Array<{ function: { name: string } }> } }> };
    expect(b3.choices[0]?.message.tool_calls?.[0]?.function.name).toBe("extract");

    // Wallet deducted once per call & zero dangling holds
    const endWallet = await wallet(db, userId);
    expect(endWallet.heldMicros).toBe(0);
    expect(endWallet.availableMicros).toBeLessThan(startBal);

    // Per-app usage report cleanly separates OctoAgentBrowser, OctoPDF, and OctoMind!
    const byApp = await userUsageByApp(db, userId, new Date(Date.now() - 86_400_000));
    expect(byApp.map((a) => a.app).sort()).toEqual(["OctoAgentBrowser/1.0.0 macOS", "OctoMind/1.0.0 macOS", "OctoPDF/1.2.0 macOS"]);
  });

  it("refuses 402 when credits are empty and releases hold on upstream 500 without charging", async () => {
    const brokeUser = await addUser(db, "empty@octopuson.com");
    const brokeToken = (await createToken(db, brokeUser, "Air", "OctoAgentBrowser/1.0.0")).value;
    let called = false;
    upstreamHandler = () => {
      called = true;
      return Response.json({});
    };

    const refused = await gateway.request("/v1/ai/chat/completions", {
      method: "POST",
      headers: { authorization: `Bearer ${brokeToken}`, "content-type": "application/json" },
      body: JSON.stringify({ model: "openai/gpt-5-mini", messages: [{ role: "user", content: "merhaba" }] }),
    });
    expect(refused.status).toBe(402);
    expect(called).toBe(false);

    // Upstream failure charges 0 and leaves zero held micros
    const before = (await wallet(db, userId)).availableMicros;
    upstreamHandler = () => new Response("upstream down", { status: 503 });
    const failed = await gateway.request("/v1/ai/chat/completions", {
      method: "POST",
      headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
      body: JSON.stringify({ model: "openai/gpt-5-mini", messages: [{ role: "user", content: "merhaba" }] }),
    });
    expect(failed.status).toBe(502);
    const after = await wallet(db, userId);
    expect(after.availableMicros).toBe(before);
    expect(after.heldMicros).toBe(0);
  });

  it("routes octopuson-auto smartly (fast vs pro), attaches Anthropic prompt caching, and streams SSE across providers", async () => {
    // 1. Simple prompt -> octopuson-auto selects fast tier (google/gemini-2.5-flash)
    let seenUrl = "";
    upstreamHandler = async (req) => {
      seenUrl = req.url;
      return Response.json({
        modelVersion: "gemini-2.5-flash",
        candidates: [{ finishReason: "STOP", content: { parts: [{ text: "Kısa özet." }] } }],
        usageMetadata: { promptTokenCount: 200, candidatesTokenCount: 40 },
      });
    };
    const fastRes = await gateway.request("/v1/ai/chat/completions", {
      method: "POST",
      headers: { authorization: `Bearer ${token}`, "content-type": "application/json", "x-octopus-app": "OctoRead/1.0" },
      body: JSON.stringify({ model: "octopuson-auto", messages: [{ role: "user", content: "Bu cümleyi İngilizceye çevir." }] }),
    });
    expect(fastRes.status).toBe(200);
    expect(fastRes.headers.get("x-octopus-routed-model")).toBe("google/gemini-2.5-flash");
    expect(fastRes.headers.get("x-octopus-route-reason")).toBe("simple_fast_query");
    expect(seenUrl).toContain("gemini-2.5-flash:generateContent");

    // 2. Complex + tools prompt -> octopuson-auto selects pro tier (anthropic/claude-sonnet-4-6) with ephemeral prompt caching!
    let seenAnthropicReq: Record<string, unknown> = {};
    upstreamHandler = async (req) => {
      seenAnthropicReq = (await req.json()) as Record<string, unknown>;
      return Response.json({
        id: "msg_cache_1",
        model: "claude-sonnet-4-6",
        stop_reason: "end_turn",
        content: [{ type: "text", text: "Karşılaştırma hazır." }],
        usage: { input_tokens: 150, cache_read_input_tokens: 4000, output_tokens: 120 },
      });
    };
    const proRes = await gateway.request("/v1/ai/chat/completions", {
      method: "POST",
      headers: { authorization: `Bearer ${token}`, "content-type": "application/json", "x-octopus-app": "OctoAgentBrowser/1.0" },
      body: JSON.stringify({
        model: "octopuson-auto",
        messages: [
          { role: "system", content: "Sen tarayıcı ajanısın. ".repeat(80) },
          { role: "user", content: "İstanbul Ankara bilet fiyatlarını karşılaştır ve en ucuzunu bul." },
        ],
        tools: [{ type: "function", function: { name: "open_url", description: "Open URL", parameters: { type: "object", properties: {} } } }],
      }),
    });
    expect(proRes.status).toBe(200);
    expect(proRes.headers.get("x-octopus-routed-model")).toBe("anthropic/claude-sonnet-4-6");
    expect(Array.isArray(seenAnthropicReq.system)).toBe(true);
    expect((seenAnthropicReq.system as Array<{ cache_control?: { type?: string } }>)[0]?.cache_control?.type).toBe("ephemeral");
    expect((seenAnthropicReq.tools as Array<{ cache_control?: { type?: string } }>)[0]?.cache_control?.type).toBe("ephemeral");
    const proBody = (await proRes.json()) as { usage: { prompt_tokens_details?: { cached_tokens?: number } }; octopuson_billing: { route_tier?: string } };
    expect(proBody.usage.prompt_tokens_details?.cached_tokens).toBe(4000);
    expect(proBody.octopuson_billing.route_tier).toBe("pro");

    // 3. Real-time SSE streaming for Anthropic (translated to OpenAI chat.completion.chunk + final octopuson_billing + [DONE])
    const encoder = new TextEncoder();
    upstreamHandler = async (req) => {
      const parsed = (await req.json()) as { stream?: boolean };
      expect(parsed.stream).toBe(true);
      const sse = [
        `event: message_start\ndata: ${JSON.stringify({ type: "message_start", message: { model: "claude-sonnet-4-6", usage: { input_tokens: 500, cache_read_input_tokens: 1000 } } })}\n\n`,
        `event: content_block_delta\ndata: ${JSON.stringify({ type: "content_block_delta", index: 0, delta: { type: "text_delta", text: "Merhaba " } })}\n\n`,
        `event: content_block_delta\ndata: ${JSON.stringify({ type: "content_block_delta", index: 0, delta: { type: "text_delta", text: "dünya!" } })}\n\n`,
        `event: message_delta\ndata: ${JSON.stringify({ type: "message_delta", delta: { stop_reason: "end_turn" }, usage: { output_tokens: 25 } })}\n\n`,
        `event: message_stop\ndata: ${JSON.stringify({ type: "message_stop" })}\n\n`,
      ].join("");
      return new Response(
        new ReadableStream({
          start(c) {
            c.enqueue(encoder.encode(sse));
            c.close();
          },
        }),
        { status: 200, headers: { "content-type": "text/event-stream" } },
      );
    };

    const beforeStream = (await wallet(db, userId)).availableMicros;
    const streamRes = await gateway.request("/v1/ai/chat/completions", {
      method: "POST",
      headers: { authorization: `Bearer ${token}`, "content-type": "application/json", "x-octopus-app": "OctoAgentBrowser/1.0" },
      body: JSON.stringify({
        model: "anthropic/claude-sonnet-4-6",
        stream: true,
        messages: [{ role: "user", content: "Selam ver" }],
      }),
    });
    expect(streamRes.status).toBe(200);
    expect(streamRes.headers.get("content-type")).toContain("text/event-stream");
    const rawSse = await streamRes.text();
    expect(rawSse).toContain("Merhaba ");
    expect(rawSse).toContain("dünya!");
    expect(rawSse).toContain("octopuson_billing");
    expect(rawSse).toContain("data: [DONE]");
    const afterStream = await wallet(db, userId);
    expect(afterStream.heldMicros).toBe(0);
    expect(afterStream.availableMicros).toBeLessThan(beforeStream);
  });

  it("enforces per-app daily credit budgets via /v1/app-budgets and exposes live budget & warnings on /v1/me", async () => {
    // Configure a strict daily cap of 0.1 credits ($0.001) on OctoBudgetApp and low-balance threshold of 5000 credits
    const putRes = await gateway.request("/v1/app-budgets", {
      method: "PUT",
      headers: { authorization: `Bearer ${token}`, "content-type": "application/json" },
      body: JSON.stringify({
        app: "OctoBudgetApp",
        daily_limit_credits: 0.1,
        monthly_limit_credits: 100,
        low_balance_threshold_credits: 5000,
      }),
    });
    expect(putRes.status).toBe(200);

    // /v1/me with X-Octopus-App: OctoBudgetApp/1.0 shows live current_app_budget & low_balance warning
    const meRes = await gateway.request("/v1/me", {
      headers: { authorization: `Bearer ${token}`, "x-octopus-app": "OctoBudgetApp/1.0 macOS" },
    });
    expect(meRes.status).toBe(200);
    const me = (await meRes.json()) as {
      low_balance: boolean;
      low_balance_threshold_credits: number;
      current_app_budget: { app: string; daily_limit_credits: number | null };
      budget_warnings: Array<{ kind: string }>;
    };
    expect(me.low_balance).toBe(true);
    expect(me.low_balance_threshold_credits).toBe(5000);
    expect(me.current_app_budget.app).toBe("OctoBudgetApp");
    expect(me.current_app_budget.daily_limit_credits).toBe(0.1);
    expect(me.budget_warnings.some((w) => w.kind === "low_balance")).toBe(true);

    // AI call from OctoBudgetApp exceeds daily 0.1-credit cap -> 402 app_budget_exceeded before upstream is called
    let upstreamHit = false;
    upstreamHandler = () => {
      upstreamHit = true;
      return Response.json({});
    };
    const blocked = await gateway.request("/v1/ai/chat/completions", {
      method: "POST",
      headers: {
        authorization: `Bearer ${token}`,
        "content-type": "application/json",
        "x-octopus-app": "OctoBudgetApp/1.0 macOS",
      },
      body: JSON.stringify({ model: "openai/gpt-5-mini", messages: [{ role: "user", content: "test" }] }),
    });
    expect(blocked.status).toBe(402);
    expect(upstreamHit).toBe(false);
    const blockedJson = (await blocked.json()) as { error: string; period: string; app: string };
    expect(blockedJson.error).toBe("app_budget_exceeded");
    expect(blockedJson.period).toBe("daily");
    expect(blockedJson.app).toBe("OctoBudgetApp");

    // Clean up budget rule
    const delRes = await gateway.request("/v1/app-budgets/OctoBudgetApp", {
      method: "DELETE",
      headers: { authorization: `Bearer ${token}` },
    });
    expect(delRes.status).toBe(200);
  });
});
