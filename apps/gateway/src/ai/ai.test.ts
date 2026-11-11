import {
  createToken,
  credit,
  type Db,
  recordUsage,
  saveConnector,
  schema,
  SEED_CONNECTORS,
  setConnectorSecret,
  supportEntries,
  wallet,
} from "@octopusseo/cloud-core";
import { addUser, eq, testDb } from "@octopusseo/cloud-core/testing";
import { afterAll, beforeAll, beforeEach, describe, expect, it } from "vitest";

import { createApp } from "../app.ts";
import { Concurrency, RateLimiter } from "../limits.ts";
import { CHARGE_HEADER } from "../proxy.ts";
import { Registry } from "../registry.ts";
import { checkTemplate, MAX_UNCHARGED_PER_DAY, readRequest, userMessage } from "./logTemplate.ts";

const { usageEvents } = schema;
const KEY = Buffer.alloc(32, 5);
const CLAUDE_KEY = "sk-ant-test-key-123";

let db: Db;
let close: () => Promise<void>;
let admin: string;
let userId: string;
let token: string;
let sent: Request[];
let handler: (request: Request) => Promise<Response> | Response;
let app: ReturnType<typeof createApp>;

/** A template Claude could write for "Google ve Yandex'in en çok geldiği 410 linkleri". */
const TEMPLATE = {
  understood: true,
  title: "Google ve Yandex 410 linkleri",
  description: "Google ve Yandex botlarının en çok istediği 410 dönen adresler.",
  note: "",
  mode: "and",
  rows: [
    { field: "bot", op: "eq", value: "", values: ["googlebot*", "yandexbot"], min: "", max: "" },
    { field: "status", op: "eq", value: "", values: ["410"], min: "", max: "" },
  ],
  group: ["url"],
  metrics: ["hits", "last_seen"],
  sort: [{ column: "hits", direction: "desc" }],
  limit: 500,
};

function answer(output: unknown, extra: Record<string, unknown> = {}, usage = { input_tokens: 3000, output_tokens: 800 }) {
  return Response.json({
    id: "msg_test",
    type: "message",
    role: "assistant",
    model: "claude-opus-5-5",
    content: [{ type: "text", text: JSON.stringify(output) }],
    stop_reason: "end_turn",
    stop_sequence: null,
    usage: { cache_creation_input_tokens: 0, cache_read_input_tokens: 0, ...usage },
    ...extra,
  });
}

function call(path: string, init: Omit<RequestInit, "headers"> & { headers?: Record<string, string> } = {}, bearer: string | null = token) {
  const headers: Record<string, string> = { "content-type": "application/json", ...init.headers };
  if (bearer) headers.authorization = `Bearer ${bearer}`;
  return app.request(path, { ...init, headers });
}

const ask = (prompt = "Google ve Yandex'in en çok geldiği 410 linkleri göster") =>
  call("/v1/ai/log-template", {
    method: "POST",
    body: JSON.stringify({ prompt, language: "tr", bots: [{ id: "googlebot-smartphone", name: "Googlebot Smartphone", category: "search" }, { id: "yandexbot", name: "YandexBot", category: "search" }] }),
  });

async function activate(status: "active" | "draft" = "active") {
  const seed = SEED_CONNECTORS.find((connector) => connector.id === "anthropic")!;
  await saveConnector(db, { ...seed, status, terms: { confirmed: true, date: "2026-11-11", note: "test" } }, admin);
}

async function available(): Promise<number> {
  return (await wallet(db, userId)).availableMicros;
}

beforeAll(async () => {
  ({ db, close } = await testDb());
  admin = await addUser(db, "admin@example.com", "admin");
  userId = await addUser(db, "user@example.com");
  ({ value: token } = await createToken(db, userId, "MacBook", "log-analyser/0.2.0"));
  await credit(db, userId, "purchase", 2_000_000);
  await activate();
  await setConnectorSecret(db, KEY, "anthropic", "api_key", CLAUDE_KEY, admin);
});
afterAll(async () => close());

beforeEach(async () => {
  sent = [];
  handler = () => answer(TEMPLATE);
  app = createApp({
    db,
    key: KEY,
    portalUrl: "https://my.octopuson.com",
    trustProxy: true,
    registry: new Registry(db, KEY, 0),
    fetch: async (request) => {
      sent.push(request.clone());
      return handler(request);
    },
    limiter: new RateLimiter(),
    concurrency: new Concurrency(),
    log: () => {},
  });
  await db.delete(usageEvents).where(eq(usageEvents.userId, userId));
});

describe("AI templates", () => {
  it("writes a template with Claude and charges its tokens with the markup", async () => {
    const before = await available();
    const response = await ask();
    expect(response.status).toBe(200);
    const body = (await response.json()) as { template: typeof TEMPLATE; charge_usd: number; model: string };
    expect(body.template).toMatchObject({ title: TEMPLATE.title, mode: "and", group: ["url"], limit: 500 });
    expect(body.template.rows[0]).toEqual({ field: "bot", op: "eq", value: "", values: ["googlebot*", "yandexbot"], min: "", max: "" });
    // 3,000 input and 800 output tokens of Opus 5.5: $0.012 + $0.016 = $0.028, plus 35 %.
    expect(body.charge_usd).toBeCloseTo(0.0378, 6);
    expect(response.headers.get(CHARGE_HEADER)).toBe("0.037800");
    expect(before - (await available())).toBe(37_800);

    const [request] = sent;
    expect(request?.url).toBe("https://api.anthropic.com/v1/messages");
    expect(request?.headers.get("authorization")).toBe(`Bearer ${CLAUDE_KEY}`);
    expect(request?.headers.get("anthropic-beta")).toContain("server-side-fallback-2026-07-01");
    const payload = (await request!.json()) as Record<string, any>;
    expect(payload.model).toBe("claude-opus-5-5");
    expect(payload.fallbacks).toBe("default");
    expect(payload.output_config.effort).toBe("low");
    expect(payload.output_config.format.type).toBe("json_schema");
    expect(payload.system[0].cache_control).toEqual({ type: "ephemeral" });
    expect(payload.messages[0].content).toContain("yandexbot | YandexBot | search");
    expect(payload.messages[0].content).toContain("Request: Google ve Yandex'in en çok geldiği 410 linkleri göster");

    const [usage] = await db.select().from(usageEvents).where(eq(usageEvents.userId, userId));
    expect(usage).toMatchObject({ connectorId: "anthropic", route: "/v1/ai/log-template", status: 200, upstreamCostMicros: 28_000, chargedMicros: 37_800 });
  });

  it("charges nothing for answers the program cannot use", async () => {
    const before = await available();
    handler = () => answer({ ...TEMPLATE, rows: [{ field: "status", op: "contains", value: "41", values: [], min: "", max: "" }] });
    const invalid = await ask();
    expect(invalid.status).toBe(422);
    expect(await invalid.json()).toMatchObject({ error: "unusable_answer" });
    expect(invalid.headers.get(CHARGE_HEADER)).toBe("0.000000");

    handler = () => answer({ ...TEMPLATE, understood: false, rows: [], group: [], metrics: [], sort: [], note: "Loglarda satış verisi yok." });
    const notUnderstood = await ask("Geçen ayki satışlarım ne kadar?");
    expect(notUnderstood.status).toBe(422);
    expect(await notUnderstood.json()).toMatchObject({ error: "not_understood", note: "Loglarda satış verisi yok." });

    handler = () => answer({}, { stop_reason: "refusal", content: [] });
    expect((await ask()).status).toBe(422);
    expect(await available()).toBe(before);

    // What Claude cost us is kept for the margin report, the person paid nothing.
    const rows = await db.select().from(usageEvents).where(eq(usageEvents.userId, userId));
    expect(rows.map((row) => [row.status, row.chargedMicros])).toEqual([
      [422, 0],
      [422, 0],
      [422, 0],
    ]);
    expect(rows[0]!.upstreamCostMicros).toBe(28_000);
  });

  it("stops uncharged answers for the day after the limit", async () => {
    for (let index = 0; index < MAX_UNCHARGED_PER_DAY; index += 1) {
      await recordUsage(db, { userId, connectorId: "anthropic", method: "POST", route: "/v1/ai/log-template", status: 422 });
    }
    const response = await ask();
    expect(response.status).toBe(429);
    expect(await response.json()).toMatchObject({ error: "too_many_unusable" });
    expect(sent).toHaveLength(0);
  });

  it("charges nothing when Claude fails and reports a refused key to the admins", async () => {
    const before = await available();
    handler = () => Response.json({ type: "error", error: { type: "overloaded_error", message: "Overloaded" } }, { status: 529 });
    expect((await ask()).status).toBe(503);
    handler = () => Response.json({ type: "error", error: { type: "authentication_error", message: "invalid x-api-key" } }, { status: 401 });
    const refused = await ask();
    expect(refused.status).toBe(503);
    expect(await refused.json()).toMatchObject({ error: "upstream_unavailable" });
    expect(await available()).toBe(before);
    const [latest] = await supportEntries(db, 1);
    expect(latest?.data).toMatchObject({ route: "/v1/ai/log-template", status: 401 });
  });

  it("checks requests, credits and the switch before asking", async () => {
    expect((await ask("hi")).status).toBe(400);
    expect((await ask("x".repeat(601))).status).toBe(400);
    expect((await call("/v1/ai/log-template", { method: "POST", body: "{}" }, null)).status).toBe(401);

    const poor = await addUser(db, "poor@example.com");
    const { value: poorToken } = await createToken(db, poor, "MacBook", "log-analyser/0.2.0");
    const broke = await call("/v1/ai/log-template", { method: "POST", body: JSON.stringify({ prompt: "410 pages" }) }, poorToken);
    expect(broke.status).toBe(402);
    expect(sent).toHaveLength(0);

    const info = await call("/v1/ai/log-template");
    expect(await info.json()).toMatchObject({ available: true, model: "claude-opus-5-5", max_prompt_chars: 600, max_usd: 0.3 });
    await activate("draft");
    expect(await (await call("/v1/ai/log-template")).json()).toMatchObject({ available: false, estimate_usd: null });
    expect((await ask()).status).toBe(503);
    await activate();
  });

  it("never forwards the apps' own requests to Claude", async () => {
    const response = await call("/v1/p/anthropic/v1/messages", { method: "POST", body: JSON.stringify({ model: "claude-opus-5-5", max_tokens: 10, messages: [] }) });
    expect(response.status).toBe(403);
    expect(sent).toHaveLength(0);
    const catalog = (await (await call("/v1/catalog")).json()) as { connectors: { id: string }[] };
    expect(catalog.connectors.map((connector) => connector.id)).not.toContain("anthropic");
  });
});

describe("template checks", () => {
  it("reads requests within limits", () => {
    expect(readRequest({ prompt: "  410   pages  ", bots: [{ id: "Bad Id" }, { id: "gptbot", name: "GPTBot\nx", category: "ai-training" }] })).toEqual({
      prompt: "410 pages",
      language: "en",
      bots: [{ id: "gptbot", name: "GPTBot x", category: "ai-training" }],
    });
    expect(readRequest({ prompt: "ab" })).toBeTypeOf("string");
    expect(userMessage({ prompt: "410 pages", language: "en", bots: [] })).toContain("(none sent)");
  });

  it("accepts only conditions the program's filter form can show", () => {
    const check = (changes: Record<string, unknown>) => checkTemplate({ ...TEMPLATE, ...changes });
    expect(check({}).ok).toBe(true);
    const row = (values: Record<string, unknown>) => ({ rows: [{ field: "status", op: "eq", value: "", values: [], min: "", max: "", ...values }] });
    expect(check(row({ values: ["4xx", "5xx"] })).ok).toBe(true);
    expect(check(row({ values: ["4xy"] })).ok).toBe(false);
    expect(check(row({ op: "range", min: "500" })).ok).toBe(true);
    expect(check(row({ op: "range" })).ok).toBe(false);
    expect(check({ rows: [{ field: "date", op: "last_days", value: "30", values: [], min: "", max: "" }] }).ok).toBe(true);
    expect(check({ rows: [{ field: "date", op: "last_days", value: "0", values: [], min: "", max: "" }] }).ok).toBe(false);
    expect(check({ rows: [{ field: "url", op: "regex", value: "^/a", values: [], min: "", max: "" }] }).ok).toBe(false);
    expect(check({ rows: [{ field: "verification", op: "contains", value: "ver", values: [], min: "", max: "" }] }).ok).toBe(false);
    expect(check({ group: ["nope"] }).ok).toBe(false);
    expect(check({ sort: [{ column: "bytes", direction: "desc" }] }).ok).toBe(false);
    expect(check({ group: [], metrics: [], sort: [{ column: "response_ms", direction: "desc" }] }).ok).toBe(true);
    expect(check({ rows: [], group: [], metrics: [], sort: [] }).ok).toBe(false);
    expect(check({ mode: "or", rows: TEMPLATE.rows.slice(0, 1) })).toMatchObject({ ok: true, template: { mode: "and" } });
  });
});

describe("account templates", () => {
  it("lists, keeps, replaces and forgets templates of the account", async () => {
    const path = "/v1/templates/log-analyser";
    expect(await (await call(path)).json()).toEqual({ templates: [] });
    const save = (body: Record<string, unknown>) => call(path, { method: "POST", body: JSON.stringify(body) });
    const saved = await save({ name: "410 pages", description: "Gone", prompt: "410 linkleri", query: "status:410 group:url" });
    expect(saved.status).toBe(200);
    expect(await saved.json()).toMatchObject({ template: { name: "410 pages", query: "status:410 group:url", prompt: "410 linkleri" } });
    expect((await save({ name: "410 pages", query: "status:410" })).status).toBe(409);
    expect((await save({ name: "410 pages", query: "status:410", overwrite: true })).status).toBe(200);
    expect((await save({ name: "", query: "status:410" })).status).toBe(400);
    const listed = (await (await call(path)).json()) as { templates: { name: string; query: string }[] };
    expect(listed.templates.map((template) => [template.name, template.query])).toEqual([["410 pages", "status:410"]]);

    const remove = (name: string) => call(`${path}/remove`, { method: "POST", body: JSON.stringify({ name }) });
    expect((await remove("410 pages")).status).toBe(204);
    expect((await remove("410 pages")).status).toBe(404);
    expect((await remove("")).status).toBe(400);
    expect((await call("/v1/templates/keyword-miner")).status).toBe(404);
    expect((await call(path, {}, null)).status).toBe(401);
  });
});
