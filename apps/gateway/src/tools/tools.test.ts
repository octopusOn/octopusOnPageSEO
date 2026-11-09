import {
  FREE_TOOLS_BUDGET_ACTION,
  FREE_TOOLS_USER,
  PROVIDER_PROBLEM_ACTION,
  saveConnector,
  schema,
  SEED_CONNECTORS,
  setConnectorSecret,
  supportEntries,
  updateSettings,
  type Db,
} from "@octopusseo/cloud-core";
import { addUser, eq, testDb } from "@octopusseo/cloud-core/testing";
import { afterAll, beforeAll, beforeEach, describe, expect, it } from "vitest";

import { createApp } from "../app.ts";
import { Concurrency, RateLimiter } from "../limits.ts";
import { Registry } from "../registry.ts";
import { cleanDomain, cleanKeyword, questionsOf } from "./questions.ts";
import { shape, TaskError } from "./shape.ts";
import { visitorOf, VisitorCounts } from "./visitors.ts";

const KEY = Buffer.alloc(32, 5);
const VERIFY = "https://turnstile.test/siteverify";
const SITE = "https://octopuson.com";

type Handler = (request: Request) => Promise<Response> | Response;
let db: Db;
let close: () => Promise<void>;
let admin: string;
let sent: Request[];
let verified: URLSearchParams[];
let verdict: { success: boolean; hostname?: string; action?: string } | null;
let provider: Handler;
let logs: Record<string, unknown>[];
let app: ReturnType<typeof createApp>;

function json(value: unknown, status = 200): Response {
  return new Response(JSON.stringify(value), { status, headers: { "content-type": "application/json" } });
}

/** A DataForSEO reply with one task. */
function task(result: unknown, cost: number, code = 20000): unknown {
  return { status_code: 20000, cost, tasks: [{ status_code: code, status_message: code === 20000 ? "Ok." : "Error.", cost, result: result === null ? null : [result] }] };
}

const OVERVIEW = task(
  {
    items: [
      {
        keyword: "kahve makinesi",
        keyword_info: {
          search_volume: 40_500,
          cpc: 0.4249,
          competition: 1,
          monthly_searches: [
            { year: 2026, month: 10, search_volume: 41_000 },
            { year: 2026, month: 9, search_volume: 40_000 },
          ],
        },
        keyword_properties: { keyword_difficulty: 38 },
        search_intent_info: { main_intent: "commercial" },
        serp_info: { serp_item_types: ["organic", "shopping", "people_also_ask"], se_results_count: 1_200_000 },
      },
    ],
  },
  0.0101,
);
const RELATED = task(
  {
    total_count: 250,
    items: [
      { keyword_data: { keyword: "kahve makinesi", keyword_info: { search_volume: 40_500 } } },
      {
        keyword_data: {
          keyword: "filtre kahve makinesi",
          keyword_info: { search_volume: 9900, cpc: 0.3 },
          keyword_properties: { keyword_difficulty: 22 },
          search_intent_info: { main_intent: "commercial" },
        },
      },
    ],
  },
  0.0102,
);

function dataforseo(request: Request): Response {
  const path = new URL(request.url).pathname;
  if (path.endsWith("/keyword_overview/live")) return json(OVERVIEW);
  if (path.endsWith("/related_keywords/live")) return json(RELATED);
  if (path.endsWith("/serp/google/organic/live/advanced")) {
    return json(
      task(
        {
          keyword: "kahve",
          se_results_count: 9_000_000,
          item_types: ["organic", "ai_overview", "people_also_ask"],
          items: [
            { type: "ai_overview" },
            { type: "organic", rank_group: 1, title: "Kahve", url: "https://kahve.example/", domain: "kahve.example", description: "Taze kahve." },
            { type: "organic", rank_group: 2, title: "Çekirdek", url: "https://cekirdek.example/", domain: "cekirdek.example" },
          ],
        },
        0.002,
      ),
    );
  }
  return json(task(null, 0, 40102));
}

const search = (tool: string, body: Record<string, unknown>, address = "203.0.113.7", origin = SITE) =>
  app.request(`/v1/tools/${tool}`, {
    method: "POST",
    headers: { "content-type": "application/json", origin, "x-forwarded-for": address },
    body: JSON.stringify({ token: "turnstile-token", ...body }),
  });

async function usageRows() {
  return db.select().from(schema.usageEvents).where(eq(schema.usageEvents.userId, FREE_TOOLS_USER));
}

beforeAll(async () => {
  ({ db, close } = await testDb());
  admin = await addUser(db, "admin@example.com", "admin");
  const seed = SEED_CONNECTORS.find((connector) => connector.id === "dataforseo")!;
  await saveConnector(db, { ...seed, status: "active", terms: { confirmed: true, date: "2026-11-09", note: "test" } }, admin);
  await setConnectorSecret(db, KEY, "dataforseo", "credentials", "octopus@example.com:dfs-password-123", admin);
  await updateSettings(db, { cacheEnabled: false, freeToolsEnabled: true }, admin);
});
afterAll(async () => close());

function build(secret: string | null = "turnstile-secret"): void {
  app = createApp({
    db,
    key: KEY,
    portalUrl: "https://my.octopuson.com",
    trustProxy: true,
    tools: { origins: [SITE, "https://www.octopuson.com"], turnstileSecret: secret, turnstileUrl: VERIFY },
    registry: new Registry(db, KEY, 0),
    fetch: async (request) => {
      if (request.url === VERIFY) {
        verified.push(new URLSearchParams(await request.text()));
        return verdict ? json(verdict) : new Response("down", { status: 500 });
      }
      sent.push(request.clone());
      return provider(request);
    },
    limiter: new RateLimiter(),
    concurrency: new Concurrency(),
    log: (event) => logs.push(event),
  });
}

beforeEach(async () => {
  sent = [];
  verified = [];
  logs = [];
  verdict = { success: true, hostname: "octopuson.com", action: "keyword" };
  provider = dataforseo;
  await db.delete(schema.usageEvents).where(eq(schema.usageEvents.userId, FREE_TOOLS_USER));
  build();
});

describe("free tool questions", () => {
  it("cleans keywords and domains and refuses addresses and local names", () => {
    expect(cleanKeyword("  kahve   makinesi ")).toBe("kahve makinesi");
    expect(cleanKeyword("x".repeat(81))).toBeNull();
    expect(cleanKeyword("a b c d e f g h i j k")).toBeNull();
    expect(cleanKeyword("!!!")).toBeNull();
    expect(cleanDomain("https://www.Example.com/page?x=1")).toBe("example.com");
    expect(cleanDomain("blog.example.co.uk")).toBe("blog.example.co.uk");
    expect(cleanDomain("çiçek.com")).toBe("xn--iek-1lab.com");
    for (const bad of ["localhost", "192.168.1.1", "[::1]", "intranet", "a b.com", "printer.local", "example.123"]) expect(cleanDomain(bad)).toBeNull();
  });

  it("asks DataForSEO the platform's questions and knows what they cost at most", () => {
    const keyword = questionsOf("keyword", "kahve", { country: "tr", location: 2792, language: "tr" });
    expect(keyword.asks.map((ask) => ask.path)).toEqual(["/v3/dataforseo_labs/google/keyword_overview/live", "/v3/dataforseo_labs/google/related_keywords/live"]);
    expect(keyword.estimateMicros).toBe(21_100);
    const links = questionsOf("backlinks", "example.com", null);
    expect(links.asks[1]!.body).toEqual([
      { target: "example.com", include_subdomains: true, rank_scale: "one_hundred", backlinks_status_type: "live", mode: "one_per_domain", limit: 20, order_by: ["page_from_rank,desc"] },
    ]);
    expect(questionsOf("serp", "kahve", { country: "us", location: 2840, language: "en" }).estimateMicros).toBe(2_000);
  });

  it("reads short answers, an empty one for no results and throws on a task error", () => {
    const keyword = shape("keyword", "kahve makinesi", [OVERVIEW, RELATED]);
    expect(keyword).toMatchObject({ found: true, volume: 40_500, cpc: 0.42, difficulty: 38, intent: "commercial", features: ["shopping", "people_also_ask"], related_total: 250 });
    expect(keyword.monthly).toEqual([
      { year: 2026, month: 9, volume: 40_000 },
      { year: 2026, month: 10, volume: 41_000 },
    ]);
    expect(keyword.related).toEqual([{ keyword: "filtre kahve makinesi", volume: 9900, cpc: 0.3, difficulty: 22, intent: "commercial" }]);
    const nothing = task(null, 0, 40102);
    expect(shape("traffic", "example.com", [nothing, nothing])).toMatchObject({ found: false, domain: "example.com", top: [] });
    expect(() => shape("serp", "kahve", [task(null, 0, 40501)])).toThrow(TaskError);
  });

  it("counts a visitor by address, an IPv6 one by its /64, and forgets them the next day", () => {
    expect(visitorOf("2001:db8:1:2:aaaa::1")).toBe("2001:0db8:0001:0002::/64");
    expect(visitorOf("2001:db8:1:2:bbbb:cccc:dddd:eeee")).toBe("2001:0db8:0001:0002::/64");
    expect(visitorOf("::ffff:198.51.100.4")).toBe("198.51.100.4");
    let now = Date.UTC(2026, 10, 9, 23, 59, 30);
    const counts = new VisitorCounts(() => now);
    expect(counts.take("2001:db8:1:2::1", 2)).toBe(true);
    expect(counts.take("2001:db8:1:2::2", 2)).toBe(true);
    expect(counts.take("2001:db8:1:2::3", 2)).toBe(false);
    expect(counts.take("2001:db8:1:3::1", 2)).toBe(true);
    expect(counts.resetsIn()).toBe(30);
    now += 60_000;
    expect(counts.used("2001:db8:1:2::1")).toBe(0);
  });
});

describe("free tools", () => {
  it("stay closed when switched off or without a Turnstile secret, and ask nobody", async () => {
    await updateSettings(db, { freeToolsEnabled: false }, admin);
    const closed = await search("keyword", { q: "kahve", market: "tr" });
    expect(closed.status).toBe(503);
    expect(await closed.json()).toMatchObject({ error: "tools_closed" });
    await updateSettings(db, { freeToolsEnabled: true }, admin);
    build(null);
    expect(await (await search("keyword", { q: "kahve", market: "tr" })).json()).toMatchObject({ error: "not_configured" });
    expect(((await (await app.request("/v1/tools")).json()) as { enabled: boolean }).enabled).toBe(false);
    expect(sent).toHaveLength(0);
    expect(verified).toHaveLength(0);
  });

  it("answer the website's origins only", async () => {
    const preflight = await app.request("/v1/tools/keyword", {
      method: "OPTIONS",
      headers: { origin: SITE, "access-control-request-method": "POST", "access-control-request-headers": "content-type" },
    });
    expect(preflight.status).toBe(204);
    expect(preflight.headers.get("access-control-allow-origin")).toBe(SITE);
    expect(preflight.headers.get("access-control-allow-credentials")).toBeNull();
    const other = await app.request("/v1/tools", { headers: { origin: "https://evil.example" } });
    expect(other.headers.get("access-control-allow-origin")).toBeNull();
    const status = await app.request("/v1/tools", { headers: { origin: SITE, "x-forwarded-for": "203.0.113.7" } });
    expect(status.headers.get("access-control-allow-origin")).toBe(SITE);
    expect(await status.json()).toMatchObject({ enabled: true, per_day: 2, left: 2, tools: ["keyword", "backlinks", "traffic", "serp"] });
  });

  it("refuse bad questions and failed visitor checks before anything is paid", async () => {
    expect((await search("nope", { q: "kahve" })).status).toBe(404);
    expect(await (await search("keyword", { q: "", market: "tr" })).json()).toMatchObject({ error: "invalid_query" });
    expect(await (await search("keyword", { q: "kahve", market: "xx" })).json()).toMatchObject({ error: "invalid_market" });
    expect(await (await search("backlinks", { q: "localhost" })).json()).toMatchObject({ error: "invalid_query" });
    verdict = { success: false };
    expect((await search("keyword", { q: "kahve", market: "tr" })).status).toBe(403);
    verdict = { success: true, hostname: "evil.example", action: "keyword" };
    expect((await search("keyword", { q: "kahve", market: "tr" })).status).toBe(403);
    verdict = { success: true, hostname: "octopuson.com", action: "serp" };
    expect((await search("keyword", { q: "kahve", market: "tr" })).status).toBe(403);
    verdict = null;
    expect(await (await search("keyword", { q: "kahve", market: "tr" })).json()).toMatchObject({ error: "bot_check_unavailable" });
    expect(sent).toHaveLength(0);
    expect(verified[0]?.get("remoteip")).toBe("203.0.113.7");
    expect(verified[0]?.get("secret")).toBe("turnstile-secret");
    expect(((await (await app.request("/v1/tools", { headers: { "x-forwarded-for": "203.0.113.7" } })).json()) as { left: number }).left).toBe(2);
  });

  it("answer two searches a visitor on our own account, charge nobody and record the cost", async () => {
    const first = await search("keyword", { q: "kahve makinesi", market: "tr" });
    expect(first.status).toBe(200);
    const body = (await first.json()) as Record<string, unknown>;
    expect(body).toMatchObject({ tool: "keyword", q: "kahve makinesi", market: "tr", cached: false, left: 1 });
    expect(body.result).toMatchObject({ found: true, volume: 40_500, related: [{ keyword: "filtre kahve makinesi" }] });
    expect(sent.map((request) => new URL(request.url).pathname).sort()).toEqual([
      "/v3/dataforseo_labs/google/keyword_overview/live",
      "/v3/dataforseo_labs/google/related_keywords/live",
    ]);
    expect(sent[0]!.headers.get("authorization")).toMatch(/^Basic /);
    expect(await sent.find((request) => request.url.endsWith("keyword_overview/live"))!.json()).toEqual([
      { keywords: ["kahve makinesi"], location_code: 2792, language_code: "tr", include_serp_info: true },
    ]);

    verdict = { success: true, hostname: "octopuson.com", action: "serp" };
    const second = await search("serp", { q: "kahve", market: "tr" });
    expect(await second.json()).toMatchObject({ left: 0, result: { ai_overview: true, organic: [{ position: 1, domain: "kahve.example" }, { position: 2 }] } });
    const third = await search("serp", { q: "kahve", market: "tr" });
    expect(third.status).toBe(429);
    expect(await third.json()).toMatchObject({ error: "visitor_limit", left: 0 });
    expect((await search("serp", { q: "kahve", market: "tr" }, "198.51.100.9")).status).toBe(200);

    const rows = await usageRows();
    expect(rows).toHaveLength(4);
    expect(rows.every((row) => row.chargedMicros === 0 && row.tokenId === null && row.connectorId === "dataforseo")).toBe(true);
    expect(rows.map((row) => row.upstreamCostMicros).sort((a, b) => a - b)).toEqual([2_000, 2_000, 10_100, 10_200]);
    expect(rows.map((row) => row.app).sort()).toEqual(["free-tools/keyword", "free-tools/keyword", "free-tools/serp", "free-tools/serp"]);
    expect(JSON.stringify(logs)).not.toContain("kahve");
  });

  it("answer the same question from the shared cache without asking the provider", async () => {
    await updateSettings(db, { cacheEnabled: true }, admin);
    try {
      verdict = { success: true, hostname: "octopuson.com", action: "serp" };
      expect((await search("serp", { q: "kahve", market: "tr" })).status).toBe(200);
      expect(sent).toHaveLength(1);
      const again = await search("serp", { q: "Kahve", market: "tr" }, "198.51.100.20");
      expect(await again.json()).toMatchObject({ cached: true, result: { organic: [{ domain: "kahve.example" }, {}] } });
      expect(sent).toHaveLength(1);
      const rows = await usageRows();
      expect(rows.map((row) => [row.cached, row.upstreamCostMicros])).toEqual(
        expect.arrayContaining([
          [false, 2_000],
          [true, 0],
        ]),
      );
    } finally {
      await updateSettings(db, { cacheEnabled: false }, admin);
    }
  });

  it("stop at the day's budget and say so on the support page once", async () => {
    await updateSettings(db, { freeToolsDailyBudgetMicros: 20_000 }, admin);
    try {
      const refused = await search("keyword", { q: "kahve", market: "tr" });
      expect(refused.status).toBe(503);
      expect(await refused.json()).toMatchObject({ error: "budget_reached", left: 2 });
      verdict = { success: true, hostname: "octopuson.com", action: "serp" };
      expect((await search("serp", { q: "kahve", market: "tr" })).status).toBe(200);
      verdict = { success: true, hostname: "octopuson.com", action: "keyword" };
      expect((await search("keyword", { q: "kahve", market: "tr" }, "198.51.100.30")).status).toBe(503);
      const notes = (await supportEntries(db)).filter((entry) => entry.action === FREE_TOOLS_BUDGET_ACTION);
      expect(notes).toHaveLength(1);
      expect(sent).toHaveLength(1);
    } finally {
      await updateSettings(db, { freeToolsDailyBudgetMicros: 5_000_000 }, admin);
    }
  });

  it("give the search back when our side fails", async () => {
    provider = () => json({ status_code: 40200, status_message: "Payment Required." }, 402);
    const refused = await search("keyword", { q: "kahve", market: "tr" });
    expect(refused.status).toBe(503);
    expect(await refused.json()).toMatchObject({ error: "unavailable", left: 2 });
    expect((await supportEntries(db)).some((entry) => entry.action === PROVIDER_PROBLEM_ACTION && entry.targetId === "dataforseo")).toBe(true);

    provider = () => json(task(null, 0, 40501));
    verdict = { success: true, hostname: "octopuson.com", action: "serp" };
    const broken = await search("serp", { q: "kahve", market: "tr" });
    expect(await broken.json()).toMatchObject({ error: "unavailable", left: 2 });
    expect(logs.some((event) => event.event === "free_tool_task_error" && event.code === 40501)).toBe(true);
  });
});
