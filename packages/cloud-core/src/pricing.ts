// What a forwarded request costs us upstream, and what the user is charged for it.

import type { Connector, TokenRates } from "./connector.ts";
import { select, selectNumber } from "./jsonpath.ts";
import { findRoute } from "./routes.ts";
import { usdToMicros } from "./money.ts";

/** What else a reply's price can depend on besides its JSON body. */
export interface ReplyContext {
  headers?: Headers | null;
  /** The body as received: CSV answers and plain-text errors. */
  raw?: Uint8Array | null;
  /** The request's query: the report a CSV answer is priced by. */
  query?: URLSearchParams | null;
}

/** The charge for an upstream cost: the cost plus markup, rounded up, at least the minimum. */
export function chargeFor(upstreamMicros: number, markup: number, minChargeMicros = 0): number {
  if (upstreamMicros <= 0) return 0;
  return Math.max(minChargeMicros, Math.ceil(upstreamMicros * (1 + markup)));
}

/** The data lines of a CSV body: its non-blank lines less the header line. */
export function csvDataLines(body: Uint8Array): number {
  let lines = 0;
  let blank = true;
  for (let i = 0; i < body.length; i += 1) {
    const byte = body[i]!;
    if (byte === 0x0a) {
      if (!blank) lines += 1;
      blank = true;
    } else if (byte !== 0x0d && byte !== 0x20 && byte !== 0x09) {
      blank = false;
    }
  }
  if (!blank) lines += 1;
  return Math.max(0, lines - 1);
}

/** A unit price by report name, ignoring names that are not the table's own. */
function units(table: Record<string, number>, report: string): number {
  return Object.hasOwn(table, report) ? table[report]! : 0;
}

/** Token counts of one sampling of a language model. */
interface TokenUse {
  model: string | null;
  input: number;
  output: number;
  cacheWrite: number;
  cacheRead: number;
}

const count = (value: unknown): number => (typeof value === "number" && Number.isFinite(value) && value > 0 ? value : 0);

function tokenUse(entry: Record<string, unknown>, model: string | null): TokenUse {
  return {
    model: typeof entry.model === "string" && entry.model ? entry.model : model,
    input: count(entry.input_tokens),
    output: count(entry.output_tokens),
    cacheWrite: count(entry.cache_creation_input_tokens),
    cacheRead: count(entry.cache_read_input_tokens),
  };
}

/**
 * Extracts billable token samplings from any supported LLM provider response:
 * - Anthropic Messages (`usage.input_tokens`, `usage.output_tokens`, `usage.iterations[]`)
 * - OpenAI-compatible Chat Completions (`usage.prompt_tokens`, `usage.completion_tokens`, cached tokens)
 * - Google Gemini `generateContent` (`usageMetadata.promptTokenCount`, `candidatesTokenCount`, `thoughtsTokenCount`)
 */
export function tokenUses(body: unknown, fallbackModel: string | null = null): TokenUse[] {
  if (!body || typeof body !== "object") return [];
  const answer = body as Record<string, unknown>;
  const model = typeof answer.model === "string" && answer.model ? answer.model : fallbackModel;

  // Google Gemini `usageMetadata`
  const meta = answer.usageMetadata;
  if (meta && typeof meta === "object") {
    const m = meta as Record<string, unknown>;
    const promptTotal = count(m.promptTokenCount);
    const cacheRead = count(m.cachedContentTokenCount);
    const candidates = count(m.candidatesTokenCount);
    const thoughts = count(m.thoughtsTokenCount);
    const modelName = typeof answer.modelVersion === "string" && answer.modelVersion ? answer.modelVersion : model;
    return [
      {
        model: modelName,
        input: Math.max(0, promptTotal - cacheRead),
        output: candidates + thoughts,
        cacheWrite: 0,
        cacheRead,
      },
    ];
  }

  const usage = answer.usage;
  if (!usage || typeof usage !== "object") return [];
  const u = usage as Record<string, unknown>;

  // Anthropic `usage.iterations`
  const iterations = u.iterations;
  if (Array.isArray(iterations)) {
    const sampled = iterations.filter(
      (entry): entry is Record<string, unknown> =>
        !!entry && typeof entry === "object" && ["message", "fallback_message"].includes(String((entry as Record<string, unknown>).type)),
    );
    if (sampled.length > 0) return sampled.map((entry) => tokenUse(entry, model));
  }

  // OpenAI-compatible `prompt_tokens` / `completion_tokens` (OpenAI, xAI, DeepSeek, Mistral, Groq, OpenRouter)
  if ("prompt_tokens" in u || "completion_tokens" in u) {
    const promptTotal = count(u.prompt_tokens);
    const details = u.prompt_tokens_details && typeof u.prompt_tokens_details === "object"
      ? (u.prompt_tokens_details as Record<string, unknown>)
      : null;
    const cacheRead = Math.min(promptTotal, count(details?.cached_tokens ?? u.prompt_cache_hit_tokens));
    return [
      {
        model,
        input: Math.max(0, promptTotal - cacheRead),
        output: count(u.completion_tokens),
        cacheWrite: 0,
        cacheRead,
      },
    ];
  }

  // Anthropic single-turn `usage`
  return [tokenUse(u, model)];
}

/** Finds exact or longest prefix-matched model rates (e.g. `gpt-5-mini-2025-08-07` -> `gpt-5-mini`). */
function matchModelRates(model: string | null, models: Record<string, TokenRates>, fallback: TokenRates): TokenRates {
  if (!model) return fallback;
  if (Object.hasOwn(models, model)) return models[model]!;
  let bestKey = "";
  for (const key of Object.keys(models)) {
    if (model.startsWith(`${key}-`) || model.startsWith(`${key}:`)) {
      if (key.length > bestKey.length) bestKey = key;
    }
  }
  return bestKey ? models[bestKey]! : fallback;
}

/** Aggregated token counters extracted from an LLM response for usage/P&L telemetry. */
export interface TokenSummary {
  model: string | null;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
}

/** Sums token counts across all sampling iterations in an upstream LLM response. */
export function summarizeTokenUsage(body: unknown, fallbackModel: string | null = null): TokenSummary {
  const uses = tokenUses(body, fallbackModel);
  let inputTokens = 0;
  let outputTokens = 0;
  let cacheReadTokens = 0;
  let cacheWriteTokens = 0;
  let model: string | null = fallbackModel;
  for (const use of uses) {
    if (use.model) model = use.model;
    inputTokens += Math.round(use.input);
    outputTokens += Math.round(use.output);
    cacheReadTokens += Math.round(use.cacheRead);
    cacheWriteTokens += Math.round(use.cacheWrite);
  }
  return { model, inputTokens, outputTokens, cacheReadTokens, cacheWriteTokens };
}

/** Extracts integer billable units from a header-priced connector reply (e.g. ElevenLabs `character-cost`). */
export function headerUnits(connector: Connector, headers?: Headers | null): number {
  if (connector.pricing.cost.from !== "header" || !headers) return 0;
  const raw = Number(headers.get(connector.pricing.cost.name)?.trim() || 0);
  return Number.isFinite(raw) && raw > 0 ? Math.round(raw) : 0;
}

/** What samplings cost at per-million-token rates, in micro-dollars (fractions kept). */
export function tokensMicros(uses: TokenUse[], models: Record<string, TokenRates>, fallback: TokenRates): number {
  let micros = 0;
  for (const use of uses) {
    const rates = matchModelRates(use.model, models, fallback);
    // USD per million tokens equals micro-dollars per token.
    micros += use.input * rates.input + use.output * rates.output + use.cacheWrite * rates.cache_write + use.cacheRead * rates.cache_read;
  }
  return micros;
}

/** The upstream cost a response reports or implies, in micro-dollars. */
export function upstreamCost(connector: Connector, body: unknown, reply: ReplyContext = {}): number {
  const cost = connector.pricing.cost;
  switch (cost.from) {
    case "json":
      return usdToMicros(Math.max(0, selectNumber(body, cost.path) ?? 0));
    case "credits":
      return usdToMicros(Math.max(0, selectNumber(body, cost.path) ?? 0) * cost.usd_per_credit);
    case "fixed":
      return usdToMicros(cost.usd);
    case "per_item":
      return usdToMicros(cost.base_usd + select(body, cost.path).length * cost.usd_per_item);
    case "header": {
      const spent = Number(reply.headers?.get(cost.name)?.trim() || 0);
      return usdToMicros(Number.isFinite(spent) && spent > 0 ? spent * cost.usd_per_unit : 0);
    }
    case "csv_lines": {
      const report = reply.query?.get(cost.param) ?? "";
      const perLine = units(cost.units_per_line, report);
      const lines = perLine > 0 && reply.raw ? csvDataLines(reply.raw) : 0;
      return usdToMicros((units(cost.units_per_request, report) + lines * perLine) * cost.usd_per_unit);
    }
    case "tokens":
      return Math.ceil(tokensMicros(tokenUses(body), cost.models, cost.default));
  }
}

/** A plain-text error answer such as Semrush's `ERROR 50 :: NOTHING FOUND`. */
export interface TextError {
  code: number;
  /** `empty`: an empty answer, free; `account`: our account's problem; `error`: the request's. */
  kind: "empty" | "account" | "error";
  /** The first line, for our log. */
  message: string;
}

/** The connector's plain-text error in a body, if the body is one. */
export function textError(connector: Connector, raw: Uint8Array | null | undefined): TextError | undefined {
  const rule = connector.pricing.text_error;
  if (!rule || !raw || raw.byteLength === 0) return undefined;
  const start = Buffer.from(raw.buffer, raw.byteOffset, Math.min(raw.byteLength, 300)).toString("utf8").trimStart();
  const match = start.match(new RegExp(`^${rule.prefix}\\s+(\\d+)\\s*::`));
  if (!match) return undefined;
  const code = Number(match[1]);
  const kind = rule.empty.includes(code) ? "empty" : rule.account.includes(code) ? "account" : "error";
  return { code, kind, message: start.split(/\r?\n/, 1)[0]!.trim().slice(0, 200) };
}

/**
 * Whether a response is an error: a non-2xx status, a plain-text error that is not an empty
 * answer, or an error field outside its ok values.
 */
export function isError(connector: Connector, status: number, body: unknown, reply: ReplyContext = {}): boolean {
  if (status < 200 || status > 299) return true;
  const text = textError(connector, reply.raw);
  if (text) return text.kind !== "empty";
  const rule = connector.pricing.error;
  if (!rule) return false;
  const values = select(body, rule.path);
  if (values.length === 0) return false;
  return !values.some((value) => rule.ok.some((ok) => ok === value || String(ok) === String(value)));
}

/** The outcome of a forwarded request. */
export interface Settlement {
  error: boolean;
  /** What the upstream charged us (recorded for margin reports even on errors). */
  upstreamMicros: number;
  /** What the user pays. */
  chargeMicros: number;
}

/**
 * Settles a forwarded request from its status and JSON body (null when not JSON), and the
 * headers, raw body and query that header and CSV prices read.
 */
export function settle(connector: Connector, defaultMarkup: number, status: number, body: unknown, reply: ReplyContext = {}): Settlement {
  const error = isError(connector, status, body, reply);
  // An empty answer costs nothing, whatever the report's price per request.
  if (!error && textError(connector, reply.raw)?.kind === "empty") return { error, upstreamMicros: 0, chargeMicros: 0 };
  const reported = connector.pricing.cost.from === "fixed" && error ? 0 : upstreamCost(connector, body, reply);
  const charged = error && !connector.pricing.charge_on_error
    ? 0
    : chargeFor(reported, connector.pricing.markup ?? defaultMarkup, usdToMicros(connector.pricing.min_charge_usd));
  return { error, upstreamMicros: reported, chargeMicros: charged };
}

/** The amount reserved before forwarding a request: its route's own hold, else the connector's. */
export function holdFor(connector: Connector, method?: string, path?: string, search?: URLSearchParams): number {
  const route = method && path ? findRoute(connector.routes, method, path, search) : undefined;
  return usdToMicros(route?.hold_usd ?? connector.pricing.hold_usd);
}
