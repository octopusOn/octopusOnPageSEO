// Log Analyser report templates from a request in plain words (ADR 0091): what Claude is told,
// the shape its answer must have, and the check an answer passes before it is charged. The
// vocabulary is the Log Analyser's query language (crates/octopuson-query) as its filter form
// writes it (apps/log-analyser/src/lib/filterForm.ts): the program turns the answer into query
// text and reads it back with its own parser.

/** The model that writes the templates. */
export const LOG_TEMPLATE_MODEL = "claude-opus-5-5";
/** The longest request, in characters. */
export const MAX_PROMPT_CHARS = 600;
/** Room for the model's thinking and the answer; the hold covers this many. */
export const MAX_OUTPUT_TOKENS = 8000;
/** Uncharged (unusable) answers an account gets a day before requests wait for tomorrow. */
export const MAX_UNCHARGED_PER_DAY = 20;
/** Bots of the program's catalog sent along with a request. */
export const MAX_BOTS = 300;

type Kind = "text" | "integer" | "date" | "boolean";

/** Filterable fields: kind and meaning. */
export const FIELDS: Record<string, { kind: Kind; about: string }> = {
  date: { kind: "date", about: "UTC day of the request" },
  ip: { kind: "text", about: "client IP address" },
  method: { kind: "text", about: "HTTP method: GET, POST, HEAD…" },
  url: { kind: "text", about: "request target with its query string, e.g. /blog/post?page=2" },
  path: { kind: "text", about: "request target without the query string" },
  directory: { kind: "text", about: "first path segment with slashes, e.g. /blog/ (/ for top-level pages)" },
  params: { kind: "boolean", about: "whether the URL has a query string" },
  status: { kind: "integer", about: "HTTP status code" },
  bytes: { kind: "integer", about: "response size in bytes" },
  response_ms: { kind: "integer", about: "response time in milliseconds" },
  ua: { kind: "text", about: "user agent" },
  referer: { kind: "text", about: "referring address" },
  host: { kind: "text", about: "virtual host the request was for" },
  protocol: { kind: "text", about: "HTTP protocol, e.g. HTTP/2.0" },
  bot: { kind: "text", about: "identified bot id from the bot catalog; empty for browsers" },
  bot_category: { kind: "text", about: "bot category: search, ai-training, ai-search, ai-assistant, ads, seo, social, monitoring, other" },
  verification: { kind: "text", about: "bot verification verdict: verified, spoofed or unverified" },
  content_type: { kind: "text", about: "content type from the extension: html, image, js, css, font, json, xml, pdf, txt, media, document, archive, other" },
  referer_host: { kind: "text", about: "referring site without www., e.g. google.com, chatgpt.com" },
  referer_type: { kind: "text", about: "kind of referer: direct, internal, search, ai, social, email, other" },
  country: { kind: "text", about: "country of the client IP, ISO 3166-1 alpha-2 (TR, DE, US…)" },
  asn: { kind: "integer", about: "autonomous system number of the client IP" },
  as_org: { kind: "text", about: "organization running the client IP's network, e.g. Hetzner Online GmbH" },
};

/** Keys results can be grouped by. */
export const DIMENSIONS = [
  "url", "path", "directory", "status", "status_class", "method", "ip", "ua", "referer", "host", "protocol",
  "day", "hour", "month", "bot", "bot_category", "verification", "content_type", "referer_host", "referer_type",
  "country", "asn", "as_org",
] as const;

/** Numbers per group, with their meaning. */
export const METRICS: Record<string, string> = {
  hits: "requests",
  bytes: "bytes sent",
  avg_bytes: "average response size",
  avg_ms: "average response time",
  max_ms: "longest response time",
  p95_ms: "95th percentile response time",
  unique_urls: "distinct URLs",
  unique_ips: "distinct client IPs",
  first_seen: "first request",
  last_seen: "last request",
  days_since_last: "days since the last request",
  status_codes: "status codes seen",
  unique_statuses: "number of distinct status codes",
  last_status: "status of the last request",
  inconsistent: "whether the status changed between requests",
  errors: "4xx and 5xx responses",
  hits_1xx: "1xx responses",
  hits_2xx: "2xx responses",
  hits_3xx: "3xx responses",
  hits_4xx: "4xx responses",
  hits_5xx: "5xx responses",
  co2_mg: "estimated CO2 of the bytes sent, mg",
  bot_hits: "requests of any bot",
  search_hits: "requests of search engine bots",
  ai_hits: "requests of AI bots",
  googlebot_hits: "Googlebot requests",
  googlebot_smartphone_hits: "Googlebot Smartphone requests",
  googlebot_desktop_hits: "Googlebot Desktop requests",
  bingbot_hits: "Bingbot requests",
  yandex_hits: "Yandex bot requests",
};

/** Columns of a listing of single requests (no group, no metric). */
const LISTING_COLUMNS = ["ts", "ip", "method", "url", "status", "bytes", "response_ms", "ua", "bot", "verification", "referer", "host"];

export const OPERATORS = ["eq", "neq", "contains", "not_contains", "starts", "ends", "pattern", "range", "class", "last_days", "is"] as const;
type Operator = (typeof OPERATORS)[number];

/** Operators a field takes, as the program's filter form offers them (regular expressions left out). */
export function operatorsFor(field: string): Operator[] {
  const kind = FIELDS[field]?.kind;
  if (field === "bot_category" || field === "verification") return ["eq", "neq"];
  switch (kind) {
    case "text":
      return ["eq", "neq", "contains", "not_contains", "starts", "ends", "pattern"];
    case "integer":
      return field === "status" ? ["eq", "neq", "class", "range"] : ["eq", "neq", "range"];
    case "date":
      return ["range", "last_days", "eq"];
    case "boolean":
      return ["is"];
    default:
      return [];
  }
}

const FIELD_NAMES = Object.keys(FIELDS);
const METRIC_NAMES = Object.keys(METRICS);

/** The answer's shape: the program's filter form plus a name, and whether the request was understood. */
export const TEMPLATE_SCHEMA = {
  type: "object",
  additionalProperties: false,
  required: ["understood", "title", "description", "note", "mode", "rows", "group", "metrics", "sort", "limit"],
  properties: {
    understood: { type: "boolean", description: "false when the request cannot be answered from web server access logs with these fields" },
    title: { type: "string", description: "short template name in the request's language, at most 60 characters" },
    description: { type: "string", description: "one sentence in the request's language saying what the template shows" },
    note: { type: "string", description: "an assumption made, or why the request was not understood; empty when there is nothing to say" },
    mode: { type: "string", enum: ["and", "or"] },
    rows: {
      type: "array",
      items: {
        type: "object",
        additionalProperties: false,
        required: ["field", "op", "value", "values", "min", "max"],
        properties: {
          field: { type: "string", enum: FIELD_NAMES },
          op: { type: "string", enum: [...OPERATORS] },
          value: { type: "string" },
          values: { type: "array", items: { type: "string" } },
          min: { type: "string" },
          max: { type: "string" },
        },
      },
    },
    group: { type: "array", items: { type: "string", enum: [...DIMENSIONS] } },
    metrics: { type: "array", items: { type: "string", enum: METRIC_NAMES } },
    sort: {
      type: "array",
      items: {
        type: "object",
        additionalProperties: false,
        required: ["column", "direction"],
        properties: { column: { type: "string" }, direction: { type: "string", enum: ["asc", "desc"] } },
      },
    },
    limit: { type: "integer", description: "rows to show; 0 for no limit" },
  },
} as const;

/** What Claude is told; stable, so it is cached between requests. */
export const SYSTEM_PROMPT = [
  "You write report templates for the OctopusOn Log Analyser, a desktop program that analyses a website's web server access logs. Every request in the logs has a time, client IP, method, URL, status code, response size and time, user agent, referer, host, the identified bot (if any) with its verification verdict, and the client's country and network.",
  "A template is a filter (rows) plus how results are shown (group, metrics, sort, limit). Answer with JSON in the given schema only.",
  "",
  "Fields (name, kind: meaning):",
  ...Object.entries(FIELDS).map(([name, field]) => `- ${name}, ${field.kind}: ${field.about}`),
  "",
  "Operators of a row by field kind; parts a row does not use are \"\" or []:",
  "- text: eq / neq with `values` (any of these exact values; a value may use * as a wildcard, e.g. googlebot*); contains / not_contains / starts / ends with `value`; pattern with a `value` containing *.",
  "- integer: eq / neq with `values` (whole numbers; for status also whole classes like 4xx); range with `min` and/or `max` (inclusive); class (status only) with `value` 1 to 5 for 1xx to 5xx.",
  "- date: last_days with `value` (number of days, 1 to 3650); range with `min` / `max` as YYYY-MM-DD; eq with one YYYY-MM-DD in `values`.",
  "- boolean (params): is with `value` \"true\" or \"false\".",
  "bot_category and verification take eq / neq only.",
  "",
  "Rows: mode \"and\" means every row must hold; use \"or\" only when the request asks for any one of several different conditions. Put several values of one field in one row's values instead of several rows.",
  "",
  `Results: group lists the dimensions rows are grouped by (${DIMENSIONS.join(", ")}); without a group every request is its own row with the columns ${LISTING_COLUMNS.join(", ")}.`,
  "metrics are the numbers per group:",
  ...Object.entries(METRICS).map(([name, about]) => `- ${name}: ${about}`),
  "sort keys are result columns: the group dimensions and metrics (hits when grouping without metrics), or a listing column. limit is the number of rows to show, 0 for no limit.",
  "",
  "Guidance:",
  "- Use the bot ids of the bot catalog given with the request. A search engine with several crawlers is a wildcard of their common start, e.g. googlebot* for all Google crawlers.",
  "- Add verification eq verified only when the request asks for real or verified bots, and verification eq spoofed for fake ones.",
  "- Add a date row only when the request names a period; the program has its own date picker.",
  "- \"Most\" or \"top\" lists: group by what is listed (url for pages and links), metrics hits and last_seen, sort hits desc, limit 500 unless a number is given.",
  "- Status words: not found or broken is 404, gone is 410, redirects are 3xx, server errors are 5xx, errors are 4xx and 5xx (values [\"4xx\", \"5xx\"]).",
  "- Slow responses: response_ms range with a min in milliseconds (1000 unless a time is given).",
  "- Write title, description and note in the language of the request.",
  "- When the request cannot be answered from access logs with these fields, set understood to false, explain why in note and leave rows, group, metrics and sort empty.",
].join("\n");

/** A bot of the program's catalog, sent so the model knows the ids. */
export interface CatalogBot {
  id: string;
  name: string;
  category: string;
}

export interface LogTemplateRequest {
  prompt: string;
  language: string;
  bots: CatalogBot[];
}

const clip = (value: unknown, length: number) => (typeof value === "string" ? value.trim().slice(0, length) : "");

/** The request as sent by the program, or why it cannot be asked. */
export function readRequest(body: unknown): LogTemplateRequest | string {
  if (!body || typeof body !== "object") return "Send a JSON object with a prompt.";
  const input = body as Record<string, unknown>;
  const prompt = typeof input.prompt === "string" ? input.prompt.trim().replace(/\s+/g, " ") : "";
  if (prompt.length < 3) return "Describe the report in a few words.";
  if (prompt.length > MAX_PROMPT_CHARS) return `The request is longer than ${MAX_PROMPT_CHARS} characters.`;
  const language = /^[a-z]{2}$/.test(String(input.language)) ? String(input.language) : "en";
  const bots: CatalogBot[] = [];
  if (Array.isArray(input.bots)) {
    for (const bot of input.bots.slice(0, MAX_BOTS)) {
      if (!bot || typeof bot !== "object") continue;
      const entry = bot as Record<string, unknown>;
      const id = clip(entry.id, 64);
      if (!/^[a-z0-9][a-z0-9._-]*$/.test(id)) continue;
      bots.push({ id, name: clip(entry.name, 80).replace(/[\r\n]/g, " "), category: clip(entry.category, 40).replace(/[^a-z-]/g, "") });
    }
  }
  return { prompt, language, bots };
}

/** The request's part of the conversation: the bot catalog and the words. */
export function userMessage(request: LogTemplateRequest): string {
  const catalog = request.bots.length > 0 ? request.bots.map((bot) => `${bot.id} | ${bot.name} | ${bot.category}`).join("\n") : "(none sent)";
  return [`Bot catalog (id | name | category):\n${catalog}`, `Language of the request: ${request.language}`, `Request: ${request.prompt}`].join("\n\n");
}

export interface TemplateRow {
  field: string;
  op: Operator;
  value: string;
  values: string[];
  min: string;
  max: string;
}

/** A template the program can show: its filter form, a name and what was assumed. */
export interface LogTemplate {
  title: string;
  description: string;
  note: string;
  mode: "and" | "or";
  rows: TemplateRow[];
  group: string[];
  metrics: string[];
  sort: { column: string; direction: "asc" | "desc" }[];
  /** 0 for no limit. */
  limit: number;
}

export type TemplateCheck = { ok: true; template: LogTemplate } | { ok: false; reason: "not_understood" | "invalid"; note: string };

const isInteger = (text: string) => /^\d+$/.test(text);
const isDay = (text: string) => /^\d{4}-\d{2}-\d{2}$/.test(text) && !Number.isNaN(Date.parse(`${text}T00:00:00Z`));
const isStatusClass = (text: string) => /^[1-5]xx$/.test(text);
const strings = (value: unknown, length: number): string[] =>
  Array.isArray(value) ? [...new Set(value.map((item) => clip(item, length)).filter((item) => item.length > 0))] : [];

/** Why a row is not a condition the program can show, or null when it is one. */
function rowProblem(row: TemplateRow): string | null {
  const field = FIELDS[row.field];
  if (!field) return `unknown field ${row.field}`;
  if (!operatorsFor(row.field).includes(row.op)) return `${row.field} does not take ${row.op}`;
  switch (row.op) {
    case "eq":
    case "neq":
      if (row.values.length === 0 || row.values.length > 50) return `${row.field} needs 1–50 values`;
      if (field.kind === "integer" && !row.values.every((value) => isInteger(value) || (row.field === "status" && isStatusClass(value)))) {
        return `${row.field} takes whole numbers`;
      }
      if (field.kind === "date" && (row.values.length !== 1 || !isDay(row.values[0]!))) return "date takes one YYYY-MM-DD";
      return null;
    case "contains":
    case "not_contains":
    case "starts":
    case "ends":
      return row.value ? null : `${row.field} ${row.op} needs a value`;
    case "pattern":
      return row.value.includes("*") ? null : "a pattern needs *";
    case "range": {
      const valid = field.kind === "date" ? isDay : isInteger;
      if (!row.min && !row.max) return `${row.field} range needs a min or a max`;
      return (row.min && !valid(row.min)) || (row.max && !valid(row.max)) ? `${row.field} range bounds are invalid` : null;
    }
    case "class":
      return /^[1-5]$/.test(row.value) ? null : "a status class is 1 to 5";
    case "last_days":
      return isInteger(row.value) && Number(row.value) >= 1 && Number(row.value) <= 3650 ? null : "last_days is 1 to 3650 days";
    case "is":
      return row.value === "true" || row.value === "false" ? null : "params is true or false";
  }
}

/** Checks an answer: a template the program can show, or why there is none. */
export function checkTemplate(answer: unknown): TemplateCheck {
  if (!answer || typeof answer !== "object") return { ok: false, reason: "invalid", note: "" };
  const input = answer as Record<string, unknown>;
  const note = clip(input.note, 500);
  if (input.understood !== true) return { ok: false, reason: "not_understood", note };
  const rows: TemplateRow[] = (Array.isArray(input.rows) ? input.rows : []).slice(0, 21).map((raw) => {
    const row = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
    return {
      field: clip(row.field, 40),
      op: clip(row.op, 20) as Operator,
      value: clip(row.value, 300),
      values: strings(row.values, 300),
      min: clip(row.min, 20),
      max: clip(row.max, 20),
    };
  });
  if (rows.length > 20) return { ok: false, reason: "invalid", note: "too many conditions" };
  for (const row of rows) {
    const problem = rowProblem(row);
    if (problem) return { ok: false, reason: "invalid", note: problem };
  }
  const group = strings(input.group, 40);
  const metrics = strings(input.metrics, 40);
  if (group.length > 4 || !group.every((name) => (DIMENSIONS as readonly string[]).includes(name))) return { ok: false, reason: "invalid", note: "invalid grouping" };
  if (metrics.length > 15 || !metrics.every((name) => METRIC_NAMES.includes(name))) return { ok: false, reason: "invalid", note: "invalid metrics" };
  const aggregate = group.length > 0 || metrics.length > 0;
  const columns = aggregate ? [...group, ...(metrics.length > 0 ? metrics : ["hits"])] : LISTING_COLUMNS;
  const sort = (Array.isArray(input.sort) ? input.sort : []).slice(0, 4).map((raw) => {
    const key = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
    return { column: clip(key.column, 40), direction: key.direction === "asc" ? ("asc" as const) : ("desc" as const) };
  });
  if (sort.length > 3 || !sort.every((key) => columns.includes(key.column))) return { ok: false, reason: "invalid", note: "invalid sort" };
  const limit = typeof input.limit === "number" && Number.isInteger(input.limit) ? input.limit : 0;
  if (limit < 0 || limit > 1_000_000) return { ok: false, reason: "invalid", note: "invalid limit" };
  if (rows.length === 0 && !aggregate) return { ok: false, reason: "invalid", note: "an empty template" };
  const mode = input.mode === "or" && rows.length > 1 ? "or" : "and";
  return {
    ok: true,
    template: { title: clip(input.title, 80) || "AI template", description: clip(input.description, 300), note, mode, rows, group, metrics, sort, limit },
  };
}
