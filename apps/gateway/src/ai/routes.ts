// `GET /v1/ai/log-template` says whether the AI templates are open and what one costs about;
// `POST /v1/ai/log-template` writes one (ADR 0091). The gateway itself asks Claude on our
// account through the server-only connector `anthropic`, checks the answer and charges its
// tokens with the markup only when the answer is a template the program can use; an answer it
// cannot use, a refusal or a failure costs the person nothing.

import Anthropic from "@anthropic-ai/sdk";
import { jsonSchemaOutputFormat } from "@anthropic-ai/sdk/helpers/json-schema";
import {
  chargedSince,
  chargeFor,
  type Connector,
  microsToUsd,
  monthSpend,
  noteProviderProblem,
  recordUsage,
  secretNames,
  settle,
  settleHold,
  startOfUtcDay,
  summarizeTokenUsage,
  tokensMicros,
  type TokenOwner,
  unchargedSince,
  usdToMicros,
} from "@octopusseo/cloud-core";

import { AVAILABLE_HEADER, CHARGE_HEADER, problem, type ProxyDeps, reserve } from "../proxy.ts";
import {
  checkTemplate,
  LOG_TEMPLATE_MODEL,
  MAX_OUTPUT_TOKENS,
  MAX_PROMPT_CHARS,
  MAX_UNCHARGED_PER_DAY,
  readRequest,
  SYSTEM_PROMPT,
  TEMPLATE_SCHEMA,
  userMessage,
} from "./logTemplate.ts";

/** The server-only connector that holds our Anthropic key, limits and prices. */
export const AI_CONNECTOR = "anthropic";
/** The route kept on usage rows. */
const ROUTE = "/v1/ai/log-template";
/** Tokens of a typical template, for the price shown before asking. */
const TYPICAL = { input: 4000, output: 1500 };

const usd = (micros: number) => microsToUsd(micros).toFixed(6);

/** The connector when the person may use it, with our key. */
async function usable(deps: ProxyDeps, owner: TokenOwner): Promise<{ connector: Connector; key: string } | null> {
  const loaded = await deps.registry.connector(AI_CONNECTOR);
  if (!loaded || !loaded.connector.server_only) return null;
  if (loaded.connector.status !== "active" && !(loaded.connector.status === "test" && owner.role === "admin")) return null;
  const [secret] = secretNames(loaded.connector);
  const key = secret ? loaded.secrets[secret] : undefined;
  return key ? { connector: loaded.connector, key } : null;
}

/** The price of a typical template with the markup, in micro-dollars. */
function typicalCharge(connector: Connector, markup: number): number {
  const cost = connector.pricing.cost;
  if (cost.from !== "tokens") return 0;
  const upstream = tokensMicros(
    [{ model: LOG_TEMPLATE_MODEL, input: TYPICAL.input, output: TYPICAL.output, cacheWrite: 0, cacheRead: 0 }],
    cost.models,
    cost.default,
  );
  return chargeFor(Math.ceil(upstream), connector.pricing.markup ?? markup);
}

export async function logTemplateInfo(deps: ProxyDeps, owner: TokenOwner): Promise<Response> {
  const found = await usable(deps, owner);
  const settings = await deps.registry.settings();
  return Response.json(
    {
      available: found !== null,
      model: LOG_TEMPLATE_MODEL,
      estimate_usd: found ? microsToUsd(typicalCharge(found.connector, settings.markup)) : null,
      max_usd: found ? found.connector.pricing.hold_usd : null,
      max_prompt_chars: MAX_PROMPT_CHARS,
      credit_unit_micros: settings.creditUnitMicros,
    },
    { headers: { "cache-control": "no-store" } },
  );
}

/** Our account's problems with the provider: a refused key, a closed account, no balance. */
function oursProblem(error: unknown): boolean {
  return error instanceof Anthropic.AuthenticationError || error instanceof Anthropic.PermissionDeniedError;
}

export async function logTemplate(deps: ProxyDeps, owner: TokenOwner, request: Request, app: string | null): Promise<Response> {
  const now = deps.now ?? Date.now;
  const started = now();
  const asked = readRequest(await request.json().catch(() => null));
  if (typeof asked === "string") return problem(400, "invalid_request", asked);
  const found = await usable(deps, owner);
  if (!found) return problem(503, "connector_unavailable", "AI templates are not available with OctopusOn SEO credits right now.");
  const { connector, key } = found;

  const wait = deps.limiter.take(`${owner.tokenId}:${connector.id}`, connector.limits.rpm);
  if (wait > 0) return problem(429, "rate_limited", "Too many requests; try again shortly.", { "retry-after": String(wait) });
  const today = startOfUtcDay(now());
  if ((await unchargedSince(deps.db, owner.userId, connector.id, 422, today)) >= MAX_UNCHARGED_PER_DAY) {
    return problem(429, "too_many_unusable", "Too many requests could not be turned into a template today; try again tomorrow.");
  }
  const release = deps.concurrency.acquire(`${owner.userId}:${connector.id}`, connector.limits.concurrency);
  if (!release) return problem(429, "too_many_parallel", "Too many requests at once; try again shortly.", { "retry-after": "1" });

  try {
    const settings = await deps.registry.settings();
    const holdMicros = usdToMicros(connector.pricing.hold_usd);
    if (owner.monthlyCapMicros !== null && (await monthSpend(deps.db, owner.tokenId)) + holdMicros > owner.monthlyCapMicros) {
      return problem(402, "token_limit", "This device reached its monthly spending limit.");
    }
    if (settings.dailyLimitMicros > 0 && (await chargedSince(deps.db, owner.userId, today)) + holdMicros > settings.dailyLimitMicros) {
      return problem(402, "daily_limit", "The daily spending limit of this account is reached.");
    }
    const reserved = await reserve(deps, owner, connector.id, holdMicros, request.headers.get("idempotency-key"));
    if (reserved instanceof Response) return reserved;
    const usage = { userId: owner.userId, tokenId: owner.tokenId, connectorId: connector.id, method: "POST", route: ROUTE, app, model: LOG_TEMPLATE_MODEL };

    const client = new Anthropic({
      apiKey: key,
      baseURL: connector.upstream,
      maxRetries: 0,
      timeout: connector.limits.timeout_s * 1000,
      fetch: (input, init) => deps.fetch(new Request(input, init)),
    });
    let message;
    try {
      message = await client.beta.messages.parse({
        model: LOG_TEMPLATE_MODEL,
        max_tokens: MAX_OUTPUT_TOKENS,
        // A request Claude declines for safety is answered by a fallback model, priced at its rates.
        betas: ["server-side-fallback-2026-07-01"],
        fallbacks: "default",
        output_config: { effort: "low", format: jsonSchemaOutputFormat(TEMPLATE_SCHEMA) },
        system: [{ type: "text", text: SYSTEM_PROMPT, cache_control: { type: "ephemeral" } }],
        messages: [{ role: "user", content: userMessage(asked) }],
      });
    } catch (error) {
      await settleHold(deps.db, reserved, 0);
      const status = error instanceof Anthropic.APIError && typeof error.status === "number" ? error.status : undefined;
      const timeout = error instanceof Anthropic.APIConnectionTimeoutError;
      await recordUsage(deps.db, { ...usage, status: timeout ? 504 : 503, upstreamStatus: status, durationMs: now() - started });
      deps.log({ level: oursProblem(error) ? "error" : "warn", event: "ai_failed", connector: connector.id, upstream_status: status ?? null, timeout });
      if (oursProblem(error)) {
        await noteProviderProblem(deps.db, connector.id, { route: ROUTE, status: status ?? 0, message: "the key was refused" }).catch(() => false);
      }
      if (timeout) return problem(504, "upstream_timeout", "Claude did not answer in time; nothing was charged.");
      return problem(503, "upstream_unavailable", "Claude is not available right now; nothing was charged. Try again shortly.");
    }

    const outcome = settle(connector, settings.markup, 200, message);
    const tokenStats = summarizeTokenUsage(message, LOG_TEMPLATE_MODEL);
    const check = message.stop_reason === "refusal" || message.stop_reason === "max_tokens" ? null : checkTemplate(message.parsed_output);
    const charged = check?.ok === true;
    const wallet = await settleHold(deps.db, reserved, charged ? outcome.chargeMicros : 0);
    await recordUsage(deps.db, {
      ...usage,
      model: tokenStats.model ?? LOG_TEMPLATE_MODEL,
      inputTokens: tokenStats.inputTokens,
      outputTokens: tokenStats.outputTokens,
      cacheReadTokens: tokenStats.cacheReadTokens,
      cacheWriteTokens: tokenStats.cacheWriteTokens,
      status: charged ? 200 : 422,
      upstreamStatus: 200,
      upstreamCostMicros: outcome.upstreamMicros,
      chargedMicros: charged ? outcome.chargeMicros : 0,
      durationMs: now() - started,
    });
    deps.log({
      level: "info",
      event: charged ? "ai_template" : "ai_unusable",
      connector: connector.id,
      model: message.model,
      stop: message.stop_reason,
      charged_micros: charged ? outcome.chargeMicros : 0,
      upstream_micros: outcome.upstreamMicros,
      ms: now() - started,
    });
    const charge = { [CHARGE_HEADER]: usd(charged ? outcome.chargeMicros : 0), [AVAILABLE_HEADER]: usd(wallet.availableMicros), "cache-control": "no-store" };
    if (!check || !check.ok) {
      const notUnderstood = check?.ok === false && check.reason === "not_understood";
      return Response.json(
        {
          error: notUnderstood ? "not_understood" : "unusable_answer",
          message: notUnderstood
            ? "The request cannot be answered from the logs; nothing was charged."
            : "The answer could not be turned into a template; nothing was charged. Try saying it differently.",
          note: check?.ok === false ? check.note : "",
        },
        { status: 422, headers: charge },
      );
    }
    return Response.json(
      {
        template: check.template,
        model: message.model,
        charge_usd: microsToUsd(outcome.chargeMicros),
        available_usd: microsToUsd(wallet.availableMicros),
      },
      { headers: charge },
    );
  } finally {
    release();
  }
}
