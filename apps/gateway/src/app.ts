// api.octopuson.com routes: device sign-in, catalog, account, metered server work and the
// connector passthrough.

import type { HttpBindings } from "@hono/node-server";
import {
  accountOf,
  aiCatalogEntry,
  buildUserBudgetStatus,
  catalogEntry,
  creditsToMicros,
  type Db,
  deleteAppBudget,
  InsufficientFunds,
  isMeterSku,
  meterCatalog,
  meterTerms,
  meterUsage,
  pollDevice,
  recordSupportMessage,
  redeemConnectCode,
  revokeToken,
  startDevice,
  type SupportContext,
  type TokenOwner,
  upsertAppBudget,
  verifyToken,
  wallet,
} from "@octopusseo/cloud-core";
import { type Context, Hono, type MiddlewareHandler } from "hono";

import { aiChatCompletions, aiModelsCatalog } from "./ai/chat.ts";
import { logTemplate, logTemplateInfo } from "./ai/routes.ts";
import { forward, problem, type ProxyDeps } from "./proxy.ts";
import { templatesList, templatesRemove, templatesSave } from "./templates.ts";
import { CLOSED_TOOLS, freeTools, type ToolsConfig } from "./tools/routes.ts";

export interface AppDeps extends ProxyDeps {
  db: Db;
  key: Buffer;
  portalUrl: string;
  trustProxy: boolean;
  /** The website's free tools (ADR 0088); closed when left out. */
  tools?: ToolsConfig;
}

type Env = { Bindings: Partial<HttpBindings>; Variables: { owner: TokenOwner } };

/** The client address: the proxy's X-Forwarded-For when trusted, else the socket. */
function clientIp(c: Context, trustProxy: boolean): string {
  if (trustProxy) {
    const forwarded = c.req.header("x-forwarded-for")?.split(",").at(-1)?.trim();
    if (forwarded) return forwarded;
  }
  return c.env?.incoming?.socket?.remoteAddress ?? "unknown";
}

/** `keyword-miner/0.1.0 macOS` from the apps, trimmed to safe characters. */
function appName(c: Context<Env>): string | null {
  const value = c.req.header("x-octopus-app")?.replace(/[^\w./ ()-]/g, "").slice(0, 60);
  return value || null;
}

async function owner(c: Context<Env>, db: Db): Promise<TokenOwner | null> {
  const header = c.req.header("authorization") ?? "";
  const match = /^Bearer\s+(\S+)$/i.exec(header);
  return match ? verifyToken(db, match[1]!) : null;
}

function unauthorized(): Response {
  return problem(401, "invalid_token", "Sign in to your OctopusOn SEO account again.", {
    "www-authenticate": 'Bearer realm="OctopusOn SEO"',
  });
}

export function createApp(deps: AppDeps): Hono<Env> {
  const app = new Hono<Env>();
  const { db } = deps;

  app.get("/health", (c) => c.json({ ok: true }));

  // The website's free tools, for visitors without an account.
  app.route("/v1/tools", freeTools({ ...deps, tools: deps.tools ?? CLOSED_TOOLS, address: (c) => clientIp(c, deps.trustProxy) }));

  app.get("/v1/catalog", async (c) => {
    const caller = c.req.header("authorization") ? await owner(c, db) : null;
    const settings = await deps.registry.settings();
    const allConnectors = await deps.registry.connectors();
    const connectors = allConnectors
      .map(({ connector }) => catalogEntry(connector, settings.markup))
      .filter((entry) => entry && (entry.status === "active" || caller?.role === "admin"));
    const aiConnectors = allConnectors
      .map(({ connector }) => aiCatalogEntry(connector, settings.markup))
      .filter((entry) => entry && (entry.status === "active" || caller?.role === "admin"));
    return c.json(
      {
        credit_unit_micros: settings.creditUnitMicros,
        portal_url: deps.portalUrl,
        connectors,
        ai_connectors: aiConnectors,
        meters: meterCatalog(settings),
      },
      200,
      { "cache-control": "no-store" },
    );
  });

  app.post("/v1/device/code", async (c) => {
    const wait = deps.limiter.take(`device-code:${clientIp(c, deps.trustProxy)}`, 10);
    if (wait > 0) return problem(429, "rate_limited", "Too many sign-in attempts.", { "retry-after": String(wait) });
    const body = (await c.req.json().catch(() => ({}))) as { client?: unknown };
    const client = typeof body.client === "string" && body.client.trim() ? body.client.trim() : "OctopusOn SEO app";
    const started = await startDevice(db, client.replace(/[^\w./ ()-]/g, ""));
    const verification = `${deps.portalUrl}/cihaz`;
    return c.json({
      device_code: started.deviceCode,
      user_code: started.userCode,
      verification_uri: verification,
      verification_uri_complete: `${verification}?code=${encodeURIComponent(started.userCode)}`,
      expires_in: started.expiresIn,
      interval: started.interval,
    });
  });

  app.post("/v1/device/token", async (c) => {
    const wait = deps.limiter.take(`device-token:${clientIp(c, deps.trustProxy)}`, 60);
    if (wait > 0) return c.json({ error: "slow_down" }, 400);
    const body = (await c.req.json().catch(() => ({}))) as { device_code?: unknown };
    if (typeof body.device_code !== "string" || body.device_code.length > 200) {
      return c.json({ error: "invalid_request" }, 400);
    }
    const poll = await pollDevice(db, deps.key, body.device_code);
    switch (poll.status) {
      case "approved":
        return c.json({ access_token: poll.token, token_type: "bearer" }, 200, { "cache-control": "no-store" });
      case "pending":
        return c.json({ error: "authorization_pending" }, 400);
      case "slow_down":
        return c.json({ error: "slow_down" }, 400);
      case "denied":
        return c.json({ error: "access_denied" }, 400);
      case "expired":
        return c.json({ error: "expired_token" }, 400);
      case "unknown":
        return c.json({ error: "invalid_grant" }, 400);
    }
  });

  // One-click sign-in: the program swaps the code the portal sent to its loopback address,
  // with the PKCE verifier only it holds.
  app.post("/v1/connect/token", async (c) => {
    const wait = deps.limiter.take(`connect:${clientIp(c, deps.trustProxy)}`, 30);
    if (wait > 0) return c.json({ error: "slow_down" }, 429, { "retry-after": String(wait) });
    const body = (await c.req.json().catch(() => ({}))) as { code?: unknown; code_verifier?: unknown };
    if (typeof body.code !== "string" || typeof body.code_verifier !== "string") {
      return c.json({ error: "invalid_request" }, 400);
    }
    const redeemed = await redeemConnectCode(db, body.code, body.code_verifier);
    if (!redeemed) return c.json({ error: "invalid_grant" }, 400);
    return c.json({ access_token: redeemed.token, token_type: "bearer" }, 200, { "cache-control": "no-store" });
  });

  const signedIn: MiddlewareHandler<Env> = async (c, next) => {
    const found = await owner(c, db);
    if (!found) return unauthorized();
    c.set("owner", found);
    await next();
  };
  app.use("/v1/me", signedIn);
  app.use("/v1/app-budgets", signedIn);
  app.use("/v1/app-budgets/*", signedIn);
  app.use("/v1/support", signedIn);
  app.use("/v1/logout", signedIn);
  app.use("/v1/meter", signedIn);
  app.use("/v1/p/*", signedIn);
  app.use("/v1/ai/*", signedIn);
  app.use("/v1/templates/*", signedIn);

  app.get("/v1/me", async (c) => {
    const signedIn = c.get("owner");
    const callingApp = appName(c);
    const [person, settings, current] = await Promise.all([
      accountOf(db, signedIn.userId),
      deps.registry.settings(),
      wallet(db, signedIn.userId),
    ]);
    const unit = Math.max(1, settings.creditUnitMicros);
    const budgetStatus = await buildUserBudgetStatus(
      db,
      signedIn.userId,
      callingApp,
      current.availableMicros,
      settings.lowBalanceMicros,
      unit,
      (deps.now ?? Date.now)(),
    );
    return c.json(
      {
        user_id: signedIn.userId,
        email: person?.email ?? null,
        name: person?.name ?? null,
        balance_micros: current.balanceMicros,
        held_micros: current.heldMicros,
        available_micros: current.availableMicros,
        credit_unit_micros: settings.creditUnitMicros,
        credits_available: Number((current.availableMicros / unit).toFixed(2)),
        credits_held: Number((current.heldMicros / unit).toFixed(2)),
        low_balance: budgetStatus.lowBalance,
        low_balance_threshold_credits: budgetStatus.lowBalanceThresholdCredits,
        app_budgets: budgetStatus.appBudgets,
        current_app_budget: budgetStatus.currentAppBudget,
        budget_warnings: budgetStatus.warnings,
        portal_url: deps.portalUrl,
      },
      200,
      { "cache-control": "no-store" },
    );
  });

  app.get("/v1/app-budgets", async (c) => {
    const signedIn = c.get("owner");
    const [settings, current] = await Promise.all([deps.registry.settings(), wallet(db, signedIn.userId)]);
    const status = await buildUserBudgetStatus(
      db,
      signedIn.userId,
      appName(c),
      current.availableMicros,
      settings.lowBalanceMicros,
      settings.creditUnitMicros,
      (deps.now ?? Date.now)(),
    );
    return c.json(
      {
        low_balance: status.lowBalance,
        low_balance_threshold_credits: status.lowBalanceThresholdCredits,
        app_budgets: status.appBudgets,
        current_app_budget: status.currentAppBudget,
        warnings: status.warnings,
      },
      200,
      { "cache-control": "no-store" },
    );
  });

  app.put("/v1/app-budgets", async (c) => {
    const signedIn = c.get("owner");
    const body = (await c.req.json().catch(() => null)) as {
      app?: unknown;
      daily_limit_credits?: unknown;
      monthly_limit_credits?: unknown;
      low_balance_threshold_credits?: unknown;
    } | null;
    if (!body || typeof body.app !== "string" || !body.app.trim()) {
      return problem(400, "invalid_request", "Send an app name (e.g. OctoAgentBrowser or *).");
    }
    const settings = await deps.registry.settings();
    const unit = Math.max(1, settings.creditUnitMicros);
    const parseCredits = (raw: unknown): number | null => {
      if (raw === null || raw === undefined || raw === "") return null;
      const n = Number(raw);
      if (!Number.isFinite(n) || n < 0 || n > 10_000_000) {
        throw new RangeError("invalid credits value");
      }
      return creditsToMicros(n, unit);
    };
    try {
      await upsertAppBudget(db, signedIn.userId, {
        app: body.app,
        dailyLimitMicros: parseCredits(body.daily_limit_credits),
        monthlyLimitMicros: parseCredits(body.monthly_limit_credits),
        lowBalanceThresholdMicros: parseCredits(body.low_balance_threshold_credits),
      });
    } catch {
      return problem(400, "invalid_request", "Limits must be non-negative numbers of credits.");
    }
    const current = await wallet(db, signedIn.userId);
    const status = await buildUserBudgetStatus(
      db,
      signedIn.userId,
      body.app,
      current.availableMicros,
      settings.lowBalanceMicros,
      unit,
      (deps.now ?? Date.now)(),
    );
    return c.json(
      {
        ok: true,
        app_budgets: status.appBudgets,
        current_app_budget: status.currentAppBudget,
        warnings: status.warnings,
      },
      200,
      { "cache-control": "no-store" },
    );
  });

  app.delete("/v1/app-budgets/:app", async (c) => {
    const signedIn = c.get("owner");
    const targetApp = decodeURIComponent(c.req.param("app") ?? "");
    if (!targetApp) return problem(400, "invalid_request", "Missing app parameter.");
    const removed = await deleteAppBudget(db, signedIn.userId, targetApp);
    return c.json({ ok: true, removed }, 200, { "cache-control": "no-store" });
  });

  // A message to OctopusOn support from a program (a button beside an error), with the program,
  // page and error it was sent about; the admin panel's support page lists them.
  app.post("/v1/support", async (c) => {
    const { userId } = c.get("owner");
    const body = (await c.req.json().catch(() => null)) as { message?: unknown; context?: SupportContext } | null;
    const context = body?.context && typeof body.context === "object" ? body.context : null;
    const outcome = await recordSupportMessage(db, userId, { message: body?.message, context });
    if (outcome === "empty") return problem(400, "invalid_request", "Write a message or send the error it is about.");
    if (outcome === "too_many") return problem(429, "too_many_messages", "Too many messages this hour; try again later.");
    return c.json({ ok: true }, 201);
  });

  // Server work a web program did for the account (pages crawled), charged in batches: the
  // month's free units first, then credits. A batch sent twice is charged once.
  app.post("/v1/meter", async (c) => {
    const { userId, tokenId } = c.get("owner");
    const body = (await c.req.json().catch(() => null)) as { sku?: unknown; units?: unknown; idempotency_key?: unknown } | null;
    const sku = typeof body?.sku === "string" ? body.sku : "";
    const units = body?.units;
    const key = typeof body?.idempotency_key === "string" ? body.idempotency_key.trim() : "";
    if (!isMeterSku(sku) || typeof units !== "number" || !Number.isInteger(units) || units < 1 || units > 100_000 || !key || key.length > 200) {
      return problem(400, "invalid_request", "Send a known sku, 1–100000 whole units and an idempotency_key.");
    }
    const settings = await deps.registry.settings();
    try {
      const receipt = await meterUsage(db, userId, { sku, units, idempotencyKey: key, tokenId, app: appName(c) }, meterTerms(sku, settings));
      return c.json(
        {
          sku: receipt.sku,
          units: receipt.units,
          free_units: receipt.freeUnits,
          charged_micros: receipt.chargedMicros,
          free_left: receipt.freeLeft,
          available_micros: receipt.wallet.availableMicros,
          duplicate: receipt.duplicate,
        },
        200,
        { "cache-control": "no-store" },
      );
    } catch (error) {
      if (error instanceof InsufficientFunds) {
        return problem(402, "insufficient_credits", "Not enough OctopusOn SEO credits.", {}, { available_micros: error.availableMicros });
      }
      throw error;
    }
  });

  app.post("/v1/logout", async (c) => {
    const { userId, tokenId } = c.get("owner");
    await revokeToken(db, userId, tokenId);
    return c.body(null, 204);
  });

  // Report templates written by Claude from a request in plain words (ADR 0091).
  app.get("/v1/ai/log-template", (c) => logTemplateInfo(deps, c.get("owner")));
  app.post("/v1/ai/log-template", (c) => logTemplate(deps, c.get("owner"), c.req.raw, appName(c)));

  // Unified multi-provider AI chat using shared my.octopuson.com credits across ALL OctopusOn apps.
  app.get("/v1/ai/models", (c) => aiModelsCatalog(deps, c.get("owner")));
  app.post("/v1/ai/chat/completions", (c) => aiChatCompletions(deps, c.get("owner"), c.req.raw, appName(c)));
  app.post("/v1/ai/chat", (c) => aiChatCompletions(deps, c.get("owner"), c.req.raw, appName(c)));

  // Templates kept in the account (ADR 0091).
  app.get("/v1/templates/:app", (c) => templatesList(db, c.get("owner"), c.req.param("app")));
  app.post("/v1/templates/:app", (c) => templatesSave(db, c.get("owner"), c.req.param("app"), c.req.raw));
  app.post("/v1/templates/:app/remove", (c) => templatesRemove(db, c.get("owner"), c.req.param("app"), c.req.raw));

  app.on(["GET", "POST"], "/v1/p/:connector/*", (c) =>
    forward(deps, c.get("owner"), c.req.param("connector"), c.req.raw, appName(c)),
  );
  app.all("/v1/p/*", () => problem(405, "method_not_allowed", "Only GET and POST are forwarded."));

  app.notFound(() => problem(404, "not_found", "No such endpoint."));
  app.onError((error) => {
    deps.log({ level: "error", event: "unhandled", message: error instanceof Error ? error.message : String(error) });
    return problem(500, "internal", "Something went wrong.");
  });
  return app;
}
