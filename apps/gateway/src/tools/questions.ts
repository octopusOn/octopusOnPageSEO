// What the website's free tools ask DataForSEO (ADR 0088): the same request bodies as the
// GEO-SEO Platform's client (crates/octopuson-dataforseo), cut to a short answer.

/** The free tools, in the order the website lists them. */
export const TOOLS = ["keyword", "backlinks", "traffic", "serp"] as const;
export type Tool = (typeof TOOLS)[number];

export function isTool(value: string): value is Tool {
  return (TOOLS as readonly string[]).includes(value);
}

/** A country the tools can ask about: DataForSEO's location (2000 + ISO 3166 number) and language. */
export interface Market {
  country: string;
  location: number;
  language: string;
}

export const MARKETS: readonly Market[] = [
  { country: "tr", location: 2792, language: "tr" },
  { country: "us", location: 2840, language: "en" },
  { country: "gb", location: 2826, language: "en" },
  { country: "de", location: 2276, language: "de" },
  { country: "at", location: 2040, language: "de" },
  { country: "ch", location: 2756, language: "de" },
  { country: "es", location: 2724, language: "es" },
  { country: "mx", location: 2484, language: "es" },
  { country: "ar", location: 2032, language: "es" },
  { country: "fr", location: 2250, language: "fr" },
  { country: "it", location: 2380, language: "it" },
  { country: "nl", location: 2528, language: "nl" },
  { country: "br", location: 2076, language: "pt" },
  { country: "pt", location: 2620, language: "pt" },
  { country: "ca", location: 2124, language: "en" },
  { country: "au", location: 2036, language: "en" },
  { country: "in", location: 2356, language: "en" },
];

export function marketOf(country: unknown): Market | null {
  return typeof country === "string" ? (MARKETS.find((market) => market.country === country.trim().toLowerCase()) ?? null) : null;
}

/** Tools that ask about a country; the backlink profile is the same everywhere. */
export function needsMarket(tool: Tool): boolean {
  return tool !== "backlinks";
}

/** Tools whose question is a domain; the others ask about a keyword. */
export function asksDomain(tool: Tool): boolean {
  return tool === "backlinks" || tool === "traffic";
}

export const MAX_KEYWORD = 80;
const MAX_WORDS = 10;

/** A keyword as asked: spaces folded, 1–80 characters, at most ten words, with a letter or digit. */
export function cleanKeyword(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const keyword = value.normalize("NFC").replace(/\s+/g, " ").trim();
  if (!keyword || keyword.length > MAX_KEYWORD || keyword.split(" ").length > MAX_WORDS) return null;
  if (/\p{Cc}/u.test(keyword) || !/[\p{L}\p{N}]/u.test(keyword)) return null;
  return keyword;
}

/**
 * A domain from what a visitor typed (`https://www.Example.com/page` → `example.com`): a public
 * name with a dot and letters in its last label; addresses and local names are refused.
 */
export function cleanDomain(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const typed = value.trim();
  if (!typed || typed.length > 300 || /\s/.test(typed)) return null;
  let host: string;
  try {
    host = new URL(/^[a-z][a-z0-9+.-]*:\/\//i.test(typed) ? typed : `http://${typed}`).hostname;
  } catch {
    return null;
  }
  host = host.replace(/\.$/, "").replace(/^www\./, "");
  if (!host || host.length > 253 || host.includes(":") || host.startsWith("[")) return null;
  const labels = host.split(".");
  if (labels.length < 2 || labels.some((label) => !/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(label))) return null;
  const last = labels.at(-1)!;
  if (!/[a-z]/.test(last) || /^\d+$/.test(last) || last === "localhost" || last === "local" || last === "internal") return null;
  return host;
}

/** One DataForSEO request of a tool. */
export interface Ask {
  path: string;
  body: unknown;
}

/** The requests of a tool and what they cost at most, in micro-dollars, before they are sent. */
export interface Questions {
  asks: Ask[];
  estimateMicros: number;
}

/** The ten related keywords, the top 20 backlinks, the top ten keywords of a site. */
export const RELATED = 10;
export const BACKLINKS = 20;
export const TOP_KEYWORDS = 10;

/**
 * The requests of a tool. Prices (DataForSEO, 2026): Labs $0.01 a task plus $0.0001 a row,
 * Backlinks $0.02 a task plus $0.00003 a row, a live Google result page $0.002.
 */
export function questionsOf(tool: Tool, query: string, market: Market | null): Questions {
  const place = market ? { location_code: market.location, language_code: market.language } : {};
  switch (tool) {
    case "keyword":
      return {
        asks: [
          { path: "/v3/dataforseo_labs/google/keyword_overview/live", body: [{ keywords: [query], ...place, include_serp_info: true }] },
          {
            path: "/v3/dataforseo_labs/google/related_keywords/live",
            body: [{ keyword: query, ...place, depth: 1, limit: RELATED, order_by: ["keyword_data.keyword_info.search_volume,desc"] }],
          },
        ],
        estimateMicros: 10_100 + 10_000 + RELATED * 100,
      };
    case "backlinks": {
      const base = { target: query, include_subdomains: true, rank_scale: "one_hundred", backlinks_status_type: "live" };
      return {
        asks: [
          { path: "/v3/backlinks/summary/live", body: [{ ...base, internal_list_limit: 10 }] },
          { path: "/v3/backlinks/backlinks/live", body: [{ ...base, mode: "one_per_domain", limit: BACKLINKS, order_by: ["page_from_rank,desc"] }] },
        ],
        estimateMicros: 20_030 + 20_000 + BACKLINKS * 30,
      };
    }
    case "traffic":
      return {
        asks: [
          { path: "/v3/dataforseo_labs/google/domain_rank_overview/live", body: [{ target: query, ...place }] },
          {
            path: "/v3/dataforseo_labs/google/ranked_keywords/live",
            body: [{ target: query, ...place, item_types: ["organic"], limit: TOP_KEYWORDS, order_by: ["ranked_serp_element.serp_item.etv,desc"] }],
          },
        ],
        estimateMicros: 10_100 + 10_000 + TOP_KEYWORDS * 100,
      };
    case "serp":
      return {
        asks: [{ path: "/v3/serp/google/organic/live/advanced", body: [{ keyword: query, ...place, depth: 10, device: "desktop" }] }],
        estimateMicros: 2_000,
      };
  }
}
