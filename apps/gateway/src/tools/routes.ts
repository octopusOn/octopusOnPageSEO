// The website's free SEO tools (ADR 0088): `GET /v1/tools` says what a visitor has left today,
// `POST /v1/tools/<tool>` answers one search. Browsers call these from octopuson.com directly
// (CORS for the site's origins only), so the address counted is the visitor's own.
//
// A search passes, in order: the tools are open, the question is sound, the visitor has a
// search left, the gateway is not busy, Turnstile vouches for the visitor, the day's budget
// covers the search. Only then is the visitor's search taken and DataForSEO asked on our own
// account; when our side fails, the search is given back.

import type { HttpBindings } from "@hono/node-server";
import { freeToolsSpentSince, noteFreeToolsBudget, startOfUtcDay } from "@octopusseo/cloud-core";
import { type Context, Hono } from "hono";
import { cors } from "hono/cors";

import { askFree, problem, type ProxyDeps } from "../proxy.ts";
import { asksDomain, cleanDomain, cleanKeyword, isTool, marketOf, MARKETS, needsMarket, questionsOf, TOOLS } from "./questions.ts";
import { shape, TaskError } from "./shape.ts";
import { TURNSTILE_VERIFY_URL, verifyTurnstile } from "./turnstile.ts";
import { VisitorCounts } from "./visitors.ts";

/** The connector the free tools ask, on our own account. */
export const FREE_TOOLS_CONNECTOR = "dataforseo";
/** Searches a minute and at once across every visitor. */
const PER_MINUTE = 30;
const AT_ONCE = 4;

export const DEFAULT_TOOLS_ORIGINS = ["https://octopuson.com", "https://www.octopuson.com"];

export interface ToolsConfig {
  /** The website origins allowed to call the tools from a browser. */
  origins: string[];
  /** Turnstile's secret key; the tools stay closed without it. */
  turnstileSecret: string | null;
  turnstileUrl: string;
}

export const CLOSED_TOOLS: ToolsConfig = { origins: DEFAULT_TOOLS_ORIGINS, turnstileSecret: null, turnstileUrl: TURNSTILE_VERIFY_URL };

type Env = { Bindings: Partial<HttpBindings> };

export function freeTools(deps: ProxyDeps & { tools: ToolsConfig; address: (c: Context) => string }): Hono<Env> {
  const app = new Hono<Env>();
  const { tools } = deps;
  const now = deps.now ?? Date.now;
  const visitors = new VisitorCounts(now);
  const hostnames = tools.origins.map((origin) => new URL(origin).hostname);

  app.use(
    "*",
    cors({
      origin: (origin) => (tools.origins.includes(origin) ? origin : null),
      allowMethods: ["GET", "POST"],
      allowHeaders: ["content-type"],
      maxAge: 600,
    }),
  );

  app.get("/", async (c) => {
    const settings = await deps.registry.settings();
    const perDay = settings.freeToolsPerVisitor;
    return c.json(
      {
        enabled: settings.freeToolsEnabled && tools.turnstileSecret !== null,
        per_day: perDay,
        left: Math.max(0, perDay - visitors.used(deps.address(c))),
        resets_in: visitors.resetsIn(),
        tools: TOOLS,
        markets: MARKETS.map((market) => market.country),
      },
      200,
      { "cache-control": "no-store" },
    );
  });

  app.post("/:tool", async (c) => {
    const tool = c.req.param("tool");
    if (!isTool(tool)) return problem(404, "not_found", "No such tool.");
    const settings = await deps.registry.settings();
    if (!settings.freeToolsEnabled) return problem(503, "tools_closed", "The free tools are closed right now.");
    if (!tools.turnstileSecret) {
      deps.log({ level: "error", event: "free_tools_not_configured" });
      return problem(503, "not_configured", "The free tools are not set up yet.");
    }
    const body = (await c.req.json().catch(() => null)) as { q?: unknown; market?: unknown; token?: unknown } | null;
    const query = asksDomain(tool) ? cleanDomain(body?.q) : cleanKeyword(body?.q);
    if (!query) return problem(400, "invalid_query", asksDomain(tool) ? "Type a domain such as example.com." : "Type a keyword of up to 80 characters.");
    const market = needsMarket(tool) ? marketOf(body?.market) : null;
    if (needsMarket(tool) && !market) return problem(400, "invalid_market", "Choose one of the listed countries.");

    const address = deps.address(c);
    const perDay = settings.freeToolsPerVisitor;
    const left = () => Math.max(0, perDay - visitors.used(address));
    const resetsIn = visitors.resetsIn();
    const usedUp = () =>
      problem(429, "visitor_limit", "You used today's free searches.", { "retry-after": String(resetsIn) }, { left: 0, resets_in: resetsIn });
    if (left() <= 0) return usedUp();
    const wait = deps.limiter.take("free-tools", PER_MINUTE);
    if (wait > 0) return problem(429, "busy", "Many people are searching; try again shortly.", { "retry-after": String(wait) }, { left: left() });
    const release = deps.concurrency.acquire("free-tools", AT_ONCE);
    if (!release) return problem(429, "busy", "Many people are searching; try again shortly.", { "retry-after": "2" }, { left: left() });
    try {
      const verdict = await verifyTurnstile(deps.fetch, {
        url: tools.turnstileUrl,
        secret: tools.turnstileSecret,
        token: typeof body?.token === "string" ? body.token : "",
        address,
        hostnames,
        action: tool,
      });
      if (verdict === "unreachable") return problem(503, "bot_check_unavailable", "The visitor check did not answer; try again shortly.", {}, { left: left() });
      if (verdict === "failed") return problem(403, "bot_check", "The visitor check failed; reload the page and try again.", {}, { left: left() });

      const questions = questionsOf(tool, query, market);
      const spent = await freeToolsSpentSince(deps.db, startOfUtcDay(now()));
      if (spent.upstreamMicros + questions.estimateMicros > settings.freeToolsDailyBudgetMicros) {
        const noted = await noteFreeToolsBudget(deps.db, { budgetMicros: settings.freeToolsDailyBudgetMicros, spentMicros: spent.upstreamMicros }, now()).catch(() => false);
        if (noted) deps.log({ level: "warn", event: "free_tools_budget_reached", spent_micros: spent.upstreamMicros });
        return problem(503, "budget_reached", "Today's free searches are used up; come back tomorrow.", { "retry-after": String(resetsIn) }, { left: left(), resets_in: resetsIn });
      }
      // Another search of the same visitor may have taken the last one meanwhile.
      if (!visitors.take(address, perDay)) return usedUp();

      const answers = await Promise.all(
        questions.asks.map((ask) => askFree(deps, { connectorId: FREE_TOOLS_CONNECTOR, path: ask.path, body: ask.body, app: `free-tools/${tool}` })),
      );
      const unavailable = () => problem(503, "unavailable", "The data source did not answer; your search was not counted.", {}, { left: left() });
      const read: unknown[] = [];
      for (const answer of answers) {
        if (!answer.ok) {
          visitors.giveBack(address);
          return unavailable();
        }
        read.push(answer.answer);
      }
      let result: Record<string, unknown>;
      try {
        result = shape(tool, query, read);
      } catch (error) {
        if (!(error instanceof TaskError)) throw error;
        visitors.giveBack(address);
        deps.log({ level: "warn", event: "free_tool_task_error", tool, code: error.code });
        return unavailable();
      }
      return c.json(
        { tool, q: query, market: market?.country ?? null, result, cached: answers.every((answer) => answer.ok && answer.cached), left: left() },
        200,
        { "cache-control": "no-store" },
      );
    } finally {
      release();
    }
  });

  return app;
}
