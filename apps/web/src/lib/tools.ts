// The website's free SEO tools (ADR 0088): what the browser sends to api.octopuson.com, what
// comes back and how it is shown. The gateway checks every question again.

export const TOOLS = ["keyword", "backlinks", "traffic", "serp"] as const;
export type Tool = (typeof TOOLS)[number];

export function isTool(value: string): value is Tool {
  return (TOOLS as readonly string[]).includes(value);
}

/** The countries the gateway asks about, with the language the platform's markets use. */
export const MARKETS = [
  { country: "tr", language: "tr" },
  { country: "us", language: "en" },
  { country: "gb", language: "en" },
  { country: "de", language: "de" },
  { country: "at", language: "de" },
  { country: "ch", language: "de" },
  { country: "es", language: "es" },
  { country: "mx", language: "es" },
  { country: "ar", language: "es" },
  { country: "fr", language: "fr" },
  { country: "it", language: "it" },
  { country: "nl", language: "nl" },
  { country: "br", language: "pt" },
  { country: "pt", language: "pt" },
  { country: "ca", language: "en" },
  { country: "au", language: "en" },
  { country: "in", language: "en" },
] as const;

/** The country a page's language starts with. */
export function defaultMarket(lang: string): string {
  const base = lang.toLowerCase().split("-")[0];
  return base === "tr" || base === "de" || base === "es" ? base : "us";
}

/** Tools whose question is a domain; the others ask about a keyword. */
export const asksDomain = (tool: Tool): boolean => tool === "backlinks" || tool === "traffic";
/** Tools that ask about a country. */
export const needsMarket = (tool: Tool): boolean => tool !== "backlinks";

/** A country's name in the page's language (`DE` → `Deutschland`). */
export function marketName(country: string, tag: string): string {
  try {
    return new Intl.DisplayNames([tag], { type: "region" }).of(country.toUpperCase()) ?? country.toUpperCase();
  } catch {
    return country.toUpperCase();
  }
}

export interface KeywordRow {
  keyword: string;
  volume: number | null;
  cpc: number | null;
  difficulty: number | null;
  intent: string | null;
}

export interface KeywordResult extends KeywordRow {
  found: boolean;
  competition: number | null;
  monthly: { year: number; month: number; volume: number }[];
  features: string[];
  results: number | null;
  related: KeywordRow[];
  related_total: number;
}

export interface BacklinksResult {
  found: boolean;
  target: string;
  rank: number | null;
  backlinks: number | null;
  referring_domains: number | null;
  referring_ips: number | null;
  broken_backlinks: number | null;
  dofollow_share: number | null;
  first_seen: string | null;
  links: {
    url_from: string;
    domain_from: string | null;
    title: string | null;
    url_to: string | null;
    anchor: string | null;
    dofollow: boolean | null;
    rank: number | null;
    first_seen: string | null;
  }[];
  links_total: number | null;
}

export interface TrafficResult {
  found: boolean;
  domain: string;
  traffic: number | null;
  keywords: number | null;
  traffic_value_usd: number | null;
  positions: { top3: number; top10: number; top20: number; top100: number };
  top: { keyword: string; position: number | null; volume: number | null; traffic: number | null; url: string | null }[];
  top_total: number | null;
}

export interface SerpResult {
  found: boolean;
  keyword: string;
  results: number | null;
  features: string[];
  ai_overview: boolean;
  organic: { position: number | null; title: string | null; url: string; domain: string | null; description: string | null }[];
}

export type ToolAnswer =
  | { tool: "keyword"; q: string; market: string | null; result: KeywordResult; cached: boolean; left: number }
  | { tool: "backlinks"; q: string; market: string | null; result: BacklinksResult; cached: boolean; left: number }
  | { tool: "traffic"; q: string; market: string | null; result: TrafficResult; cached: boolean; left: number }
  | { tool: "serp"; q: string; market: string | null; result: SerpResult; cached: boolean; left: number };

/** What `GET /v1/tools` says about this visitor. */
export interface ToolsStatus {
  enabled: boolean;
  per_day: number;
  left: number;
  resets_in: number;
}

/** The dictionary text for a refusal of the gateway (`tools.*`). */
export type ProblemText =
  | "closed"
  | "limitReached"
  | "budgetReached"
  | "botCheck"
  | "botUnavailable"
  | "invalidKeyword"
  | "invalidDomain"
  | "busy"
  | "unavailable"
  | "failed";

export function problemText(error: unknown, tool: Tool): ProblemText {
  switch (error) {
    case "tools_closed":
    case "not_configured":
      return "closed";
    case "visitor_limit":
      return "limitReached";
    case "budget_reached":
      return "budgetReached";
    case "bot_check":
      return "botCheck";
    case "bot_check_unavailable":
      return "botUnavailable";
    case "invalid_query":
    case "invalid_market":
      return asksDomain(tool) ? "invalidDomain" : "invalidKeyword";
    case "busy":
    case "rate_limited":
      return "busy";
    case "unavailable":
      return "unavailable";
    default:
      return "failed";
  }
}

/** Hours until the free searches renew, rounded up (at least one). */
export function hoursLeft(seconds: number | null | undefined): number {
  return Math.max(1, Math.ceil((seconds ?? 3600) / 3600));
}

/** What a visitor typed, checked before it is sent: a keyword, or something like a domain. */
export function looksSendable(tool: Tool, typed: string): boolean {
  const value = typed.trim();
  if (!value || value.length > (asksDomain(tool) ? 300 : 80)) return false;
  return asksDomain(tool) ? /[^\s./:]+\.[^\s./:]{2,}/.test(value) && !/\s/.test(value) : /[\p{L}\p{N}]/u.test(value);
}

/**
 * The same question in GEO-SEO Platform: its hash routes take the keyword or domain and the
 * market as `country-language` (`#/keywords?keyword=kahve&market=tr-tr`).
 */
export function platformLink(base: string, tool: Tool, q: string, country: string | null): string {
  const root = base.replace(/\/+$/, "");
  const market = MARKETS.find((entry) => entry.country === country);
  const search = new URLSearchParams();
  if (asksDomain(tool)) search.set("domain", q);
  else search.set("keyword", q);
  if (tool === "serp") search.set("tab", "serp");
  if (market && needsMarket(tool)) search.set("market", `${market.country}-${market.language}`);
  const page = tool === "backlinks" ? "backlinks" : tool === "traffic" ? "overview" : "keywords";
  return `${root}/#/${page}?${search.toString()}`;
}

/** How hard a keyword is, from its 0–100 difficulty. */
export function difficultyLevel(value: number | null): "easy" | "medium" | "hard" | "veryHard" | null {
  if (value === null) return null;
  if (value < 30) return "easy";
  if (value < 50) return "medium";
  if (value < 70) return "hard";
  return "veryHard";
}

/** A link's address without the scheme and the trailing slash, for tables. */
export function shortUrl(url: string): string {
  return url.replace(/^https?:\/\/(www\.)?/i, "").replace(/\/$/, "");
}

/** Only web addresses become links in the results. */
export function isWebUrl(url: string | null | undefined): url is string {
  return typeof url === "string" && /^https?:\/\//i.test(url);
}
