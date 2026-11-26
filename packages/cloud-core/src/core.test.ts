import { describe, expect, it } from "vitest";

import { catalogEntry, type ConnectorInput, connectorSchema, secretNames } from "./connector.ts";
import { digest, masterKey, newDeviceCode, newToken, normalizeUserCode, open, sameDigest, seal } from "./crypto.ts";
import { parsePath, select, selectNumber } from "./jsonpath.ts";
import { creditsToMicros, microsToCredits, usdToMicros } from "./money.ts";
import { chargeFor, csvDataLines, holdFor, settle, textError, tokenUses, upstreamCost } from "./pricing.ts";
import { providerBalance, testConnector } from "./probe.ts";
import { matchesPattern, matchesQuery, normalizePath, routeAllowed, routePattern } from "./routes.ts";
import { SEED_CONNECTORS } from "./seeds.ts";

const seed = (id: string) => connectorSchema.parse(SEED_CONNECTORS.find((candidate) => candidate.id === id));
const csv = (text: string) => Buffer.from(text, "utf8");

const KEY = Buffer.alloc(32, 7);

function connector(changes: Partial<ConnectorInput> = {}) {
  return connectorSchema.parse({
    id: "example",
    name: "Example",
    upstream: "https://api.example.com",
    auth: { type: "header", name: "X-API-KEY", template: "{secret}", secret: "api_key" },
    routes: [{ method: "POST", path: "/v1/search" }],
    pricing: { cost: { from: "fixed", usd: 0.002 }, hold_usd: 0.01 },
    terms: { confirmed: false },
    status: "draft",
    ...changes,
  });
}

describe("money", () => {
  it("rounds costs up to whole micro-dollars without float noise", () => {
    expect(usdToMicros(0.0006)).toBe(600);
    expect(usdToMicros(0.1 + 0.2)).toBe(300_000);
    expect(usdToMicros(0.0000001)).toBe(1);
    expect(() => usdToMicros(-1)).toThrow(RangeError);
    expect(() => usdToMicros(Number.NaN)).toThrow(RangeError);
  });

  it("converts credits", () => {
    expect(microsToCredits(2_025, 1000)).toBe(2.03);
    expect(creditsToMicros(2.5, 1000)).toBe(2_500);
  });
});

describe("jsonpath", () => {
  const body = { cost: 0.0025, tasks: [{ status_code: 20000, result: [{ items: [1, 2, 3] }] }], "odd-key": "4" };

  it("selects keys, indexes and wildcards", () => {
    expect(select(body, "$.cost")).toEqual([0.0025]);
    expect(select(body, "$.tasks[0].status_code")).toEqual([20000]);
    expect(select(body, "$.tasks[*].result[*].items[*]")).toEqual([1, 2, 3]);
    expect(select(body, "$['odd-key']")).toEqual(["4"]);
    expect(select(body, "$.missing.deeper")).toEqual([]);
    expect(select(body, "$.tasks[5]")).toEqual([]);
  });

  it("reads numbers, including numbers written as strings", () => {
    expect(selectNumber(body, "$.cost")).toBe(0.0025);
    expect(selectNumber(body, "$['odd-key']")).toBe(4);
    expect(selectNumber(body, "$.tasks")).toBeUndefined();
  });

  it("rejects syntax outside the subset", () => {
    expect(typeof parsePath("cost")).toBe("string");
    expect(typeof parsePath("$..cost")).toBe("string");
    expect(typeof parsePath("$.items[?(@.x)]")).toBe("string");
  });
});

describe("routes", () => {
  it("normalises paths and refuses ones that could escape", () => {
    expect(normalizePath("/v3/serp/google/organic/live/advanced/")).toBe("/v3/serp/google/organic/live/advanced");
    expect(normalizePath("/search.json")).toBe("/search.json");
    for (const attack of [
      "/v3/serp/../appendix/user_data",
      "/v3/./appendix",
      "/v3/%2e%2e/appendix",
      "/v3/%2E%2E/appendix",
      "/v3%2fappendix",
      "/v3\\appendix",
      "//evil.example/v3",
      "/v3/serp%00",
      "/v3/%E0%A4%A",
      "v3/serp",
      "/v3/serp/\u0001",
    ]) {
      expect(normalizePath(attack), attack).toBeNull();
    }
  });

  it("matches one segment with * and any number with **", () => {
    expect(matchesPattern("/v3/serp/google/organic/live/advanced", "/v3/serp/*/organic/live/*")).toBe(true);
    expect(matchesPattern("/v3/serp/google/organic/live", "/v3/serp/*/organic/live/*")).toBe(false);
    expect(matchesPattern("/v3/serp/google/x/organic/live/a", "/v3/serp/*/organic/live/*")).toBe(false);
    expect(matchesPattern("/v3/a/b/task_get/regular/1", "/v3/**/task_get/**")).toBe(true);
    expect(matchesPattern("/v3/task_get", "/v3/**/task_get/**")).toBe(true);
    expect(matchesPattern("/v2/wordstat/topRequests", "/v2/wordstat/top*")).toBe(true);
    expect(matchesPattern("/v2/wordstat/dynamics", "/v2/wordstat/top*")).toBe(false);
    expect(matchesPattern("/search.json", "/search.json")).toBe(true);
    expect(matchesPattern("/searchXjson", "/search.json")).toBe(false);
  });

  it("allows only listed methods and paths, and deny wins", () => {
    const routes = [{ method: "POST", path: "/v3/serp/**" }];
    expect(routeAllowed(routes, [], "post", "/v3/serp/google/organic/live/advanced")).toBe(true);
    expect(routeAllowed(routes, [], "GET", "/v3/serp/google/organic/live/advanced")).toBe(false);
    expect(routeAllowed(routes, ["/v3/**/task_get/**"], "POST", "/v3/serp/google/organic/task_get/advanced/1")).toBe(false);
    expect(routePattern(routes, "POST", "/v3/serp/x")).toBe("/v3/serp/**");
    expect(routePattern(routes, "GET", "/v3/serp/x")).toBe("?");
  });

  it("matches the root and ignores a trailing slash", () => {
    expect(normalizePath("/")).toBe("/");
    expect(matchesPattern("/", "/")).toBe(true);
    expect(matchesPattern("/search", "/")).toBe(false);
    expect(matchesPattern("/", "/*")).toBe(false);
    expect(matchesPattern("/analytics/v1", "/analytics/v1/")).toBe(true);
    expect(matchesPattern("/analytics/v1/", "/analytics/v1")).toBe(true);
    expect(matchesPattern("/analytics/v1/x", "/analytics/v1/")).toBe(false);
  });

  it("limits a route to query values, each given once", () => {
    const query = { type: ["domain_rank", "phrase_this"] };
    const search = (text: string) => new URLSearchParams(text);
    expect(matchesQuery(search("type=domain_rank&domain=example.com"), query)).toBe(true);
    expect(matchesQuery(search("domain=example.com&type=phrase_this"), query)).toBe(true);
    expect(matchesQuery(search("t%79pe=domain_rank"), query)).toBe(true);
    expect(matchesQuery(undefined, undefined)).toBe(true);
    for (const refused of [
      "",
      "domain=example.com",
      "type=backlinks",
      "type=DOMAIN_RANK",
      "type=domain_rank&type=domain_rank",
      "type=domain_rank&type=backlinks",
      "type=domain_rank&Type=backlinks",
      "type=domain_rank&type[]=backlinks",
      "TYPE=domain_rank",
    ]) {
      expect(matchesQuery(search(refused), query), refused).toBe(false);
    }
    expect(matchesQuery(undefined, query)).toBe(false);

    const routes = [
      { method: "GET", path: "/", query },
      { method: "GET", path: "/analytics/v1/", query: { type: ["backlinks"] } },
    ];
    expect(routeAllowed(routes, [], "GET", "/", search("type=domain_rank"))).toBe(true);
    expect(routeAllowed(routes, [], "GET", "/", search("type=backlinks"))).toBe(false);
    expect(routeAllowed(routes, [], "GET", "/")).toBe(false);
    expect(routeAllowed(routes, [], "GET", "/analytics/v1", search("type=backlinks"))).toBe(true);
    expect(routeAllowed(routes, ["/analytics/**"], "GET", "/analytics/v1", search("type=backlinks"))).toBe(false);
    expect(routePattern(routes, "GET", "/analytics/v1", search("type=backlinks"))).toBe("/analytics/v1/");
    expect(routePattern(routes, "GET", "/analytics/v1", search("type=domain_rank"))).toBe("?");
  });
});

describe("crypto", () => {
  it("seals and opens secrets, and refuses altered ones", () => {
    const sealed = seal(KEY, "login:password");
    expect(sealed.startsWith("v1.")).toBe(true);
    expect(sealed).not.toContain("password");
    expect(open(KEY, sealed)).toBe("login:password");
    expect(seal(KEY, "same")).not.toBe(seal(KEY, "same"));
    expect(() => open(Buffer.alloc(32, 8), sealed)).toThrow();
    const parts = sealed.split(".");
    parts[3] = `${parts[3]!.slice(0, -2)}AA`;
    expect(() => open(KEY, parts.join("."))).toThrow();
    expect(() => open(KEY, "v2.a.b.c")).toThrow("unknown secret format");
  });

  it("checks the master key length", () => {
    expect(() => masterKey(undefined)).toThrow();
    expect(() => masterKey(Buffer.alloc(16).toString("base64"))).toThrow();
    expect(masterKey(KEY.toString("base64"))).toEqual(KEY);
  });

  it("makes prefixed tokens stored as digests", () => {
    const token = newToken();
    expect(token.value.startsWith("oct_")).toBe(true);
    expect(token.value.length).toBeGreaterThan(40);
    expect(token.hash).toBe(digest(token.value));
    expect(token.prefix).toBe(token.value.slice(0, 10));
    expect(sameDigest(token.hash, digest(token.value))).toBe(true);
    expect(sameDigest(token.hash, digest("other"))).toBe(false);
    expect(sameDigest(token.hash, "ab")).toBe(false);
  });

  it("makes user codes people can type", () => {
    const { userCode, deviceCode } = newDeviceCode();
    expect(userCode).toMatch(/^[A-HJKMNP-Z2-9]{4}-[A-HJKMNP-Z2-9]{4}$/);
    expect(deviceCode.length).toBeGreaterThan(40);
    expect(normalizeUserCode(" abcd efgh ")).toBe("ABCD-EFGH");
    expect(normalizeUserCode("abcd-efgh")).toBe("ABCD-EFGH");
  });
});

describe("connector schema", () => {
  it("fills defaults", () => {
    const parsed = connector();
    expect(parsed.inject).toEqual([]);
    expect(parsed.deny).toEqual([]);
    expect(parsed.pricing.markup).toBeNull();
    expect(parsed.pricing.charge_on_error).toBe(false);
    expect(parsed.limits).toEqual({ rpm: 60, concurrency: 4, timeout_s: 60, max_body_kb: 256 });
  });

  it("can only be active once the terms are confirmed", () => {
    expect(() => connector({ status: "active" })).toThrow(/terms/);
    expect(connector({ status: "active", terms: { confirmed: true, date: "2026-10-18" } }).status).toBe("active");
  });

  it("refuses unsafe upstreams and patterns", () => {
    expect(() => connector({ upstream: "http://api.example.com" })).toThrow();
    expect(() => connector({ upstream: "https://api.example.com/v1" })).toThrow();
    expect(() => connector({ upstream: "https://user:pass@api.example.com" })).toThrow();
    expect(() => connector({ routes: [{ method: "POST", path: "/v1/../x" }] })).toThrow();
    expect(() => connector({ routes: [{ method: "POST", path: "v1/search" }] })).toThrow();
    expect(() => connector({ routes: [] })).toThrow();
    expect(() => connector({ routes: [{ method: "DELETE" as "GET", path: "/v1" }] })).toThrow();
    expect(() => connector({ id: "Bad_Id" })).toThrow();
    expect(() => connector({ auth: { type: "header", name: "X-API-KEY", template: "key", secret: "k" } })).toThrow();
    expect(() =>
      connector({ pricing: { cost: { from: "json", path: "$..cost" }, hold_usd: 0.01 } }),
    ).toThrow(/JSONPath/);
  });

  it("takes routes at the root and with query values, and prices every CSV report", () => {
    const root = { method: "GET" as const, path: "/", query: { type: ["domain_rank"] } };
    expect(connector({ routes: [root] }).routes[0]).toEqual(root);
    expect(connector({ routes: [{ method: "GET", path: "/analytics/v1/" }] }).routes[0]?.path).toBe("/analytics/v1/");
    expect(connector().routes[0]).not.toHaveProperty("query");
    expect(() => connector({ routes: [{ method: "GET", path: "/" }] })).toThrow(/root/);
    expect(() => connector({ routes: [{ method: "GET", path: "//" }] })).toThrow();
    expect(() => connector({ routes: [{ ...root, query: {} }] })).toThrow();
    expect(() => connector({ routes: [{ ...root, query: { type: [] } }] })).toThrow();
    expect(() => connector({ routes: [{ ...root, query: { "ty pe": ["x"] } }] })).toThrow();

    const pricing = (cost: unknown) => ({ cost, hold_usd: 1 }) as ConnectorInput["pricing"];
    const lines = { from: "csv_lines", param: "type", units_per_line: { domain_rank: 10 }, units_per_request: { backlinks_overview: 40 }, usd_per_unit: 0.00005 };
    expect(connector({ routes: [{ ...root, query: { type: ["domain_rank", "backlinks_overview"] } }], pricing: pricing(lines) }).pricing.cost).toEqual(lines);
    // A report without a price, or a route without reports, could be forwarded and not charged.
    expect(() => connector({ routes: [{ ...root, query: { type: ["domain_rank", "phrase_kdi"] } }], pricing: pricing(lines) })).toThrow(/units/);
    expect(() => connector({ routes: [{ method: "GET", path: "/search" }], pricing: pricing(lines) })).toThrow(/units/);
    expect(() => connector({ routes: [{ ...root, query: { type: ["toString"] } }], pricing: pricing(lines) })).toThrow(/units/);

    const units = connector({ pricing: pricing({ from: "header", name: "x-api-units-cost-total-actual", usd_per_unit: 0.00065 }) });
    expect(units.pricing.cost).toEqual({ from: "header", name: "x-api-units-cost-total-actual", usd_per_unit: 0.00065 });
    expect(() => connector({ pricing: pricing({ from: "header", name: "x units", usd_per_unit: 1 }) })).toThrow();
    expect(() => connector({ pricing: pricing({ from: "header", name: "x-units", usd_per_unit: 0 }) })).toThrow();
    const text = connector({ pricing: { cost: { from: "fixed", usd: 0 }, hold_usd: 1, text_error: { prefix: "ERROR" } } });
    expect(text.pricing.text_error).toEqual({ prefix: "ERROR", empty: [], account: [] });
    expect(() => connector({ pricing: { cost: { from: "fixed", usd: 0 }, hold_usd: 1, text_error: { prefix: "ERR.*" } } })).toThrow();
  });

  it("needs a route for the test request's method", () => {
    expect(() => connector({ test: { method: "GET", path: "/v1/search" } })).toThrow(/test/);
  });

  it("lists the secrets it needs", () => {
    expect(secretNames(connector())).toEqual(["api_key"]);
    expect(
      secretNames(connector({ inject: [{ type: "json_field", field: "folderId", secret: "folder_id" }] })),
    ).toEqual(["api_key", "folder_id"]);
    expect(secretNames(connector({ auth: { type: "none" } }))).toEqual([]);
  });

  it("shows only usable connectors in the catalog, with the price multiplier", () => {
    expect(catalogEntry(connector(), 0.35)).toBeNull();
    const entry = catalogEntry(connector({ status: "test" }), 0.35);
    expect(entry?.price_multiplier).toBeCloseTo(1.35);
    expect(entry).not.toHaveProperty("auth");
    expect(entry).not.toHaveProperty("pricing");
    const own = catalogEntry(
      connector({ status: "test", pricing: { cost: { from: "fixed", usd: 0.002 }, hold_usd: 0.01, markup: 0.5 } }),
      0.35,
    );
    expect(own?.price_multiplier).toBeCloseTo(1.5);
    // The query values a route is limited to reach the programs; routes without them have none.
    const semrush = catalogEntry({ ...seed("semrush"), status: "test" }, 0.35);
    expect(semrush?.routes.map((route) => route.path)).toEqual(["/", "/analytics/v1/"]);
    expect(semrush?.routes[1]?.query).toEqual({ type: ["backlinks_overview", "backlinks", "backlinks_refdomains", "backlinks_anchors", "backlinks_historical"] });
    expect(semrush?.routes[0]?.query?.type).toContain("domain_rank");
    expect(entry?.routes[0]).not.toHaveProperty("query");
  });

  it("seeds valid drafts whose routes cover what the apps call", () => {
    const seeds = SEED_CONNECTORS.map((seed) => connectorSchema.parse(seed));
    expect(seeds.map((seed) => seed.id)).toEqual([
      "dataforseo",
      "serpapi",
      "serper",
      "yandex-search",
      "wordstat",
      "ahrefs",
      "semrush",
      "anthropic",
      "openai",
      "google",
      "xai",
      "deepseek",
      "mistral",
      "groq",
      "openrouter",
      "elevenlabs",
    ]);
    for (const seed of seeds) {
      expect(seed.status).toBe("draft");
      expect(seed.terms.confirmed).toBe(false);
    }
    const byId = Object.fromEntries(seeds.map((seed) => [seed.id, seed]));
    const allowed = (id: string, method: string, path: string) =>
      routeAllowed(byId[id]!.routes, byId[id]!.deny, method, path);
    for (const path of [
      "/v3/serp/google/organic/live/advanced",
      "/v3/serp/bing/organic/live/advanced",
      "/v3/serp/google/autocomplete/live/advanced",
      "/v3/keywords_data/google_ads/search_volume/live",
      "/v3/keywords_data/google_ads/keywords_for_keywords/live",
      "/v3/dataforseo_labs/google/related_keywords/live",
      "/v3/dataforseo_labs/google/search_intent/live",
      "/v3/backlinks/summary/live",
      "/v3/backlinks/backlinks/live",
      "/v3/backlinks/referring_domains/live",
      "/v3/backlinks/timeseries_new_lost_summary/live",
      "/v3/backlinks/bulk_ranks/live",
      "/v3/serp/google/ai_mode/live/advanced",
      "/v3/ai_optimization/chat_gpt/llm_responses/live",
      "/v3/ai_optimization/perplexity/llm_responses/live",
      "/v3/ai_optimization/llm_mentions/target_metrics/live",
      "/v3/ai_optimization/llm_mentions/search_mentions/live",
    ]) {
      expect(allowed("dataforseo", "POST", path), path).toBe(true);
    }
    // AI answers only live: no task queues or scraper downloads.
    expect(allowed("dataforseo", "POST", "/v3/ai_optimization/chat_gpt/llm_responses/task_post")).toBe(false);
    expect(allowed("dataforseo", "POST", "/v3/ai_optimization/chat_gpt/llm_scraper/live/html")).toBe(false);
    // Only live reports: no task queues or account data of the backlink index.
    expect(allowed("dataforseo", "POST", "/v3/backlinks/index")).toBe(false);
    expect(allowed("dataforseo", "POST", "/v3/backlinks/backlinks/task_post")).toBe(false);
    for (const path of [
      "/v3/appendix/user_data",
      "/v3/serp/google/organic/task_get/advanced/0001",
      "/v3/serp/google/organic/task_post",
      "/v3/serp/google/organic/tasks_ready",
    ]) {
      expect(allowed("dataforseo", "POST", path), path).toBe(false);
      expect(allowed("dataforseo", "GET", path), path).toBe(false);
    }
    expect(allowed("serpapi", "GET", "/search.json")).toBe(true);
    expect(allowed("serpapi", "GET", "/searches/abc.json")).toBe(false);
    expect(allowed("serpapi", "GET", "/account.json")).toBe(false);
    expect(allowed("serper", "POST", "/search")).toBe(true);
    expect(allowed("yandex-search", "POST", "/v2/web/search")).toBe(true);
    expect(allowed("wordstat", "POST", "/v2/wordstat/topRequests")).toBe(true);
    expect(allowed("wordstat", "POST", "/v2/web/search")).toBe(false);
    expect(byId.serpapi!.strip_query).toEqual(["api_key"]);
  });

  it("seeds Ahrefs and Semrush locked: drafts, terms unconfirmed, answers never shared", () => {
    for (const id of ["ahrefs", "semrush"]) {
      const locked = seed(id);
      expect(locked.status).toBe("draft");
      expect(locked.terms.confirmed).toBe(false);
      expect(locked.terms.note).toMatch(/written agreement/);
      expect(locked.cache.enabled).toBe(false);
      expect(locked.cache.rules.every((rule) => rule.hours === 0)).toBe(true);
      expect(() => connectorSchema.parse({ ...locked, status: "active" })).toThrow(/terms/);
    }
    const ahrefs = seed("ahrefs");
    expect(ahrefs.upstream).toBe("https://api.ahrefs.com");
    expect(ahrefs.auth).toEqual({ type: "header", name: "Authorization", template: "Bearer {secret}", secret: "api_key" });
    const ahrefsAllows = (method: string, path: string) => routeAllowed(ahrefs.routes, ahrefs.deny, method, path);
    for (const path of [
      "/v3/site-explorer/domain-rating",
      "/v3/site-explorer/backlinks",
      "/v3/site-explorer/organic-keywords",
      "/v3/keywords-explorer/overview",
      "/v3/serp-overview/serp-overview",
      "/v3/subscription-info/limits-and-usage",
    ]) {
      expect(ahrefsAllows("GET", path), path).toBe(true);
    }
    expect(ahrefsAllows("POST", "/v3/site-explorer/domain-rating")).toBe(false);
    expect(ahrefsAllows("GET", "/v3/site-explorer/a/b")).toBe(false);
    expect(ahrefsAllows("GET", "/v3/management/projects")).toBe(false);
    expect(ahrefsAllows("GET", "/v3/site-audit/projects")).toBe(false);

    const semrush = seed("semrush");
    expect(semrush.upstream).toBe("https://api.semrush.com");
    expect(semrush.auth).toEqual({ type: "query", param: "key", secret: "api_key" });
    expect(semrush.strip_query).toEqual(["key"]);
    const semrushAllows = (path: string, query: string) => routeAllowed(semrush.routes, semrush.deny, "GET", path, new URLSearchParams(query));
    for (const type of ["domain_rank", "domain_rank_history", "domain_organic", "domain_organic_organic", "domain_organic_unique", "domain_domains", "phrase_this", "phrase_these", "phrase_fullsearch", "phrase_related", "phrase_questions", "phrase_kdi", "phrase_organic"]) {
      expect(semrushAllows("/", `type=${type}&database=tr`), type).toBe(true);
      expect(semrushAllows("/analytics/v1", `type=${type}`), type).toBe(false);
    }
    for (const type of ["backlinks_overview", "backlinks", "backlinks_refdomains", "backlinks_anchors", "backlinks_historical"]) {
      expect(semrushAllows("/analytics/v1", `type=${type}&target=example.com`), type).toBe(true);
      expect(semrushAllows("/", `type=${type}`), type).toBe(false);
    }
    expect(semrushAllows("/", "database=tr")).toBe(false);
    expect(semrushAllows("/", "type=domain_adwords")).toBe(false);
    expect(semrushAllows("/management/v1/projects", "type=domain_rank")).toBe(false);
    expect(semrushAllows("/analytics/ta/api/v3/summary", "type=domain_rank")).toBe(false);
    expect(routeAllowed(semrush.routes, semrush.deny, "POST", "/", new URLSearchParams("type=domain_rank"))).toBe(false);
  });
});

describe("pricing", () => {
  it("adds the markup and rounds up", () => {
    expect(chargeFor(600, 0.35)).toBe(810);
    expect(chargeFor(1, 0.35)).toBe(2);
    expect(chargeFor(0, 0.35)).toBe(0);
    expect(chargeFor(100, 0.35, 1000)).toBe(1000);
  });

  it("reads DataForSEO costs and errors inside 200 responses", () => {
    const dataforseo = connectorSchema.parse(SEED_CONNECTORS[0]);
    const ok = { cost: 0.002, tasks: [{ status_code: 20000 }] };
    expect(settle(dataforseo, 0.35, 200, ok)).toEqual({ error: false, upstreamMicros: 2000, chargeMicros: 2700 });
    const failed = { cost: 0.002, tasks: [{ status_code: 40501 }] };
    expect(settle(dataforseo, 0.35, 200, failed)).toEqual({ error: true, upstreamMicros: 2000, chargeMicros: 0 });
    expect(settle(dataforseo, 0.35, 500, null)).toEqual({ error: true, upstreamMicros: 0, chargeMicros: 0 });
    expect(holdFor(dataforseo)).toBe(500_000);
    expect(holdFor(dataforseo, "POST", "/v3/backlinks/summary/live")).toBe(500_000);
    expect(holdFor(dataforseo, "post", "/v3/ai_optimization/llm_mentions/search_mentions/live")).toBe(2_000_000);
  });

  it("prices language-model tokens per model and per sampling", () => {
    const claude = seed("anthropic");
    expect(claude.server_only).toBe(true);
    // 2,000 input, 500 output, 1,000 written to and 3,000 read from the cache on Opus 5.5.
    const answer = {
      model: "claude-opus-5-5",
      usage: { input_tokens: 2000, output_tokens: 500, cache_creation_input_tokens: 1000, cache_read_input_tokens: 3000 },
    };
    expect(upstreamCost(claude, answer)).toBe(2000 * 4 + 500 * 20 + 1000 * 5 + 3000 * 0.2);
    expect(settle(claude, 0.35, 200, answer)).toEqual({ error: false, upstreamMicros: 23_600, chargeMicros: chargeFor(23_600, 0.35) });
    // A declined attempt and the fallback model's answer, each at its own model's rates.
    const fallback = {
      model: "claude-opus-4-8",
      usage: {
        input_tokens: 3000,
        output_tokens: 300,
        iterations: [
          { type: "message", model: "claude-opus-5-5", input_tokens: 1000, output_tokens: 100, cache_creation_input_tokens: 0, cache_read_input_tokens: 0 },
          { type: "compaction", input_tokens: 99_999, output_tokens: 99_999 },
          { type: "fallback_message", model: "claude-opus-4-8", input_tokens: 2000, output_tokens: 200, cache_creation_input_tokens: 0, cache_read_input_tokens: 0 },
        ],
      },
    };
    expect(tokenUses(fallback).map((use) => use.model)).toEqual(["claude-opus-5-5", "claude-opus-4-8"]);
    expect(upstreamCost(claude, fallback)).toBe(1000 * 4 + 100 * 20 + 2000 * 5 + 200 * 25);
    // A model the table does not name is priced at the default rates; no usage costs nothing.
    expect(upstreamCost(claude, { model: "claude-next", usage: { input_tokens: 1000, output_tokens: 0 } })).toBe(5000);
    expect(upstreamCost(claude, { model: "claude-opus-5-5" })).toBe(0);
    expect(holdFor(claude)).toBe(300_000);

    // OpenAI Chat Completions (prompt_tokens includes cached_tokens, plus snapshot prefix matching)
    const openai = seed("openai");
    const gpt5Answer = {
      model: "gpt-5-mini-2025-08-07",
      usage: { prompt_tokens: 5000, completion_tokens: 1000, prompt_tokens_details: { cached_tokens: 2000 } },
    };
    // 3,000 uncached @ $0.25/M + 2,000 cached @ $0.025/M + 1,000 output @ $2/M = 750 + 50 + 2000 = 2800 micros
    expect(upstreamCost(openai, gpt5Answer)).toBe(2800);

    // Google Gemini usageMetadata (promptTokenCount includes cachedContentTokenCount; thoughts billed as output)
    const google = seed("google");
    const gemAnswer = {
      modelVersion: "gemini-2.5-flash-001",
      usageMetadata: { promptTokenCount: 4000, cachedContentTokenCount: 1000, candidatesTokenCount: 500, thoughtsTokenCount: 500 },
    };
    // 3,000 uncached @ $0.30/M + 1,000 cached @ $0.075/M + 1,000 output @ $2.50/M = 900 + 75 + 2500 = 3475 micros
    expect(upstreamCost(google, gemAnswer)).toBe(3475);
  });

  it("keeps token-priced and server-only connectors away from the apps", () => {
    const tokens = { from: "tokens", default: { input: 1, output: 1, cache_write: 1, cache_read: 1 } } as const;
    expect(() => connector({ pricing: { cost: tokens, hold_usd: 0.1 } })).toThrow(/gateway's own endpoints/);
    const hidden = connector({ pricing: { cost: tokens, hold_usd: 0.1 }, server_only: true, status: "active", terms: { confirmed: true } });
    expect(catalogEntry(hidden, 0.35)).toBeNull();
    expect(catalogEntry(connector({ status: "active", terms: { confirmed: true } }), 0.35)).not.toBeNull();
  });

  it("prices Serper credits, SerpApi searches and counted items", () => {
    const serper = connectorSchema.parse(SEED_CONNECTORS[2]);
    expect(settle(serper, 0.35, 200, { credits: 2 })).toEqual({ error: false, upstreamMicros: 2000, chargeMicros: 2700 });
    const serpapi = connectorSchema.parse(SEED_CONNECTORS[1]);
    expect(settle(serpapi, 0.35, 200, { search_metadata: { status: "Success" } }).chargeMicros).toBe(20_250);
    expect(settle(serpapi, 0.35, 200, { search_metadata: { status: "Error" } })).toEqual({
      error: true,
      upstreamMicros: 0,
      chargeMicros: 0,
    });
    const items = connector({
      pricing: { cost: { from: "per_item", path: "$.items[*]", usd_per_item: 0.001, base_usd: 0.002 }, hold_usd: 0.1 },
    });
    expect(settle(items, 0, 200, { items: [1, 2, 3] }).chargeMicros).toBe(5000);
  });

  it("reads Ahrefs units from the response header", () => {
    const ahrefs = seed("ahrefs");
    const spent = (value: string | null) => ({ headers: new Headers(value === null ? {} : { "x-api-units-cost-total-actual": value }) });
    // 150 units at $0.00065: $0.0975 upstream, plus 35%.
    expect(settle(ahrefs, 0.35, 200, { domain: { domain_rating: 91 } }, spent("150"))).toEqual({ error: false, upstreamMicros: 97_500, chargeMicros: 131_625 });
    expect(settle(ahrefs, 0.35, 200, {}, spent(" 50 ")).upstreamMicros).toBe(32_500);
    for (const nothing of [null, "", "0", "-3", "many"]) {
      expect(settle(ahrefs, 0.35, 200, {}, spent(nothing)).chargeMicros, String(nothing)).toBe(0);
    }
    expect(settle(ahrefs, 0.35, 400, { error: "invalid target" }, spent("50"))).toMatchObject({ error: true, chargeMicros: 0 });
    expect(holdFor(ahrefs, "GET", "/v3/site-explorer/backlinks")).toBe(2_000_000);
  });

  it("counts the data lines of CSV answers", () => {
    expect(csvDataLines(csv(""))).toBe(0);
    expect(csvDataLines(csv("Domain;Rank"))).toBe(0);
    expect(csvDataLines(csv("Domain;Rank\n"))).toBe(0);
    expect(csvDataLines(csv("Domain;Rank\nexample.com;1"))).toBe(1);
    expect(csvDataLines(csv("Domain;Rank\r\na.com;1\r\nb.com;2\r\n\r\n  \n"))).toBe(2);
  });

  it("prices Semrush CSV answers per line by report", () => {
    const semrush = seed("semrush");
    const reply = (type: string, text: string) => ({ raw: csv(text), query: new URLSearchParams({ type, domain: "example.com", key: "users-own-key" }) });
    const lines = (count: number) => ["Keyword;Position", ...Array.from({ length: count }, (_, i) => `kahve ${i};${i + 1}`)].join("\n");
    // 4 lines at 10 units, $0.00005 a unit: $0.002 upstream, plus 35%.
    expect(settle(semrush, 0.35, 200, null, reply("domain_organic", lines(4)))).toEqual({ error: false, upstreamMicros: 2000, chargeMicros: 2700 });
    expect(settle(semrush, 0.35, 200, null, reply("domain_domains", lines(3))).upstreamMicros).toBe(12_000);
    expect(settle(semrush, 0.35, 200, null, reply("phrase_kdi", lines(2))).upstreamMicros).toBe(5000);
    expect(settle(semrush, 0.35, 200, null, reply("backlinks", lines(10))).upstreamMicros).toBe(20_000);
    // The backlinks overview costs 40 units a request, however many lines.
    expect(settle(semrush, 0.35, 200, null, reply("backlinks_overview", lines(1))).upstreamMicros).toBe(2000);
    expect(settle(semrush, 0.35, 200, null, reply("backlinks_overview", lines(4))).upstreamMicros).toBe(2000);
    expect(settle(semrush, 0.35, 200, null, reply("domain_rank", "Domain;Rank\n")).chargeMicros).toBe(0);
    expect(settle(semrush, 0.35, 200, null, reply("not_a_report", lines(5))).chargeMicros).toBe(0);
    expect(settle(semrush, 0.35, 500, null, reply("domain_organic", lines(3)))).toMatchObject({ error: true, chargeMicros: 0 });
    const search = (query: string) => new URLSearchParams(query);
    expect(holdFor(semrush, "GET", "/", search("type=domain_organic"))).toBe(1_000_000);
    expect(holdFor(semrush, "GET", "/analytics/v1", search("type=backlinks"))).toBe(3_000_000);
  });

  it("reads Semrush's plain-text errors: nothing found is a free empty answer", () => {
    const semrush = seed("semrush");
    const reply = (text: string, type = "backlinks_overview") => ({ raw: csv(text), query: new URLSearchParams({ type }) });
    expect(settle(semrush, 0.35, 200, null, reply("ERROR 50 :: NOTHING FOUND\n"))).toEqual({ error: false, upstreamMicros: 0, chargeMicros: 0 });
    expect(settle(semrush, 0.35, 200, null, reply("ERROR 50 :: NOTHING FOUND", "domain_organic"))).toEqual({ error: false, upstreamMicros: 0, chargeMicros: 0 });
    expect(settle(semrush, 0.35, 200, null, reply("ERROR 40 :: MANDATORY PARAMETER NOT SET (target)"))).toMatchObject({ error: true, chargeMicros: 0 });
    expect(textError(semrush, csv("ERROR 50 :: NOTHING FOUND"))).toEqual({ code: 50, kind: "empty", message: "ERROR 50 :: NOTHING FOUND" });
    expect(textError(semrush, csv("ERROR 132 :: API UNITS BALANCE IS ZERO\r\n"))).toEqual({ code: 132, kind: "account", message: "ERROR 132 :: API UNITS BALANCE IS ZERO" });
    expect(textError(semrush, csv("ERROR 40 :: MANDATORY PARAMETER NOT SET"))?.kind).toBe("error");
    expect(textError(semrush, csv("Keyword;Position\nERROR 50 :: x;1"))).toBeUndefined();
    expect(textError(semrush, null)).toBeUndefined();
    // Only connectors that say so read plain-text errors.
    expect(textError(seed("serpapi"), csv("ERROR 50 :: NOTHING FOUND"))).toBeUndefined();
  });

  it("charges errors only when told to", () => {
    const charging = connector({
      pricing: { cost: { from: "json", path: "$.cost" }, hold_usd: 0.1, charge_on_error: true },
    });
    expect(settle(charging, 0, 400, { cost: 0.001 }).chargeMicros).toBe(1000);
    expect(settle(charging, 0, 200, { cost: -5 }).chargeMicros).toBe(0);
  });
});

describe("admin probes", () => {
  it("sends the test request with our key and masks it in the preview", async () => {
    const serpapi = connectorSchema.parse(SEED_CONNECTORS[1]);
    const seen: Request[] = [];
    const result = await testConnector(serpapi, { api_key: "serpapi-key-123456" }, 0.35, async (request) => {
      seen.push(request);
      return new Response(JSON.stringify({ search_metadata: { status: "Success" }, echo: request.url }), {
        headers: { "content-type": "application/json" },
      });
    });
    const url = new URL(seen[0]!.url);
    expect(url.pathname).toBe("/search.json");
    expect(url.searchParams.get("q")).toBe("kahve");
    expect(url.searchParams.get("api_key")).toBe("serpapi-key-123456");
    expect(result).toMatchObject({ status: 200, error: false, upstreamMicros: 15_000, chargeMicros: 20_250 });
    expect(result.preview).not.toContain("serpapi-key-123456");
  });

  it("reads our provider balance", async () => {
    const dataforseo = connectorSchema.parse(SEED_CONNECTORS[0]);
    const result = await providerBalance(dataforseo, { credentials: "login:password-123" }, async (request) => {
      expect(new URL(request.url).pathname).toBe("/v3/appendix/user_data");
      expect(request.headers.get("authorization")).toBe(`Basic ${Buffer.from("login:password-123").toString("base64")}`);
      return Response.json({ cost: 0, tasks: [{ status_code: 20000, result: [{ money: { balance: 48.25 } }] }] });
    });
    expect(result.value).toBe(48.25);
    expect(dataforseo.balance?.warn_below).toBe(20);
  });

  it("prices the Semrush test request by its report", async () => {
    const semrush = seed("semrush");
    const result = await testConnector(semrush, { api_key: "semrush-key-123456" }, 0.35, async (request) => {
      const url = new URL(request.url);
      expect(url.origin + url.pathname).toBe("https://api.semrush.com/");
      expect(url.searchParams.get("type")).toBe("domain_rank");
      expect(url.searchParams.getAll("key")).toEqual(["semrush-key-123456"]);
      return new Response(`Domain;Rank;Key\noctopuson.com;1;semrush-key-123456\n`, { headers: { "content-type": "text/csv" } });
    });
    expect(result).toMatchObject({ status: 200, error: false, upstreamMicros: 500, chargeMicros: 675 });
    expect(result.preview).not.toContain("semrush-key-123456");
  });

  it("writes injected fields into test bodies", async () => {
    const wordstat = connectorSchema.parse({
      ...SEED_CONNECTORS[4],
      test: { method: "POST", path: "/v2/wordstat/topRequests", body: { phrase: "kahve" } },
    });
    await testConnector(wordstat, { api_key: "yc-key-123456", folder_id: "b1g" }, 0.35, async (request) => {
      expect(await request.json()).toEqual({ phrase: "kahve", folderId: "b1g" });
      return Response.json({});
    });
  });
});
