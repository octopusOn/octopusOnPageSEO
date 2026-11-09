// The short answers of the free tools, read from DataForSEO's replies. Only figures and the
// public pages they name go to the website; nothing about our account.

import type { Tool } from "./questions.ts";

type Json = Record<string, unknown>;

const NO_RESULTS = 40102;

/** Why a reply cannot be read: a task error other than "no results". */
export class TaskError extends Error {
  readonly code: number | null;

  constructor(code: number | null) {
    super(`task error ${code ?? "unknown"}`);
    this.code = code;
  }
}

function object(value: unknown): Json | null {
  return value && typeof value === "object" && !Array.isArray(value) ? (value as Json) : null;
}

function at(value: unknown, path: string): unknown {
  let current: unknown = value;
  for (const part of path.split(".")) {
    if (Array.isArray(current)) current = current[Number(part)];
    else current = object(current)?.[part];
    if (current === undefined || current === null) return null;
  }
  return current;
}

function num(value: unknown, path: string): number | null {
  const found = at(value, path);
  const parsed = typeof found === "string" ? Number(found) : found;
  return typeof parsed === "number" && Number.isFinite(parsed) ? parsed : null;
}

function text(value: unknown, path: string, max = 300): string | null {
  const found = at(value, path);
  return typeof found === "string" && found.trim() ? found.trim().slice(0, max) : null;
}

function bool(value: unknown, path: string): boolean | null {
  const found = at(value, path);
  return typeof found === "boolean" ? found : null;
}

function strings(value: unknown, path: string): string[] {
  const found = at(value, path);
  return Array.isArray(found) ? found.filter((item): item is string => typeof item === "string") : [];
}

/** A task's first result, or null when it found nothing; a task error throws. */
export function resultOf(answer: unknown): Json | null {
  const task = at(answer, "tasks.0");
  const code = num(task, "status_code");
  if (code === NO_RESULTS) return null;
  if (code !== 20000) throw new TaskError(code);
  return object(at(task, "result.0"));
}

function items(result: Json | null): Json[] {
  const list = result?.items;
  return Array.isArray(list) ? list.map(object).filter((item): item is Json => item !== null) : [];
}

const round = (value: number | null, digits = 2) => (value === null ? null : Math.round(value * 10 ** digits) / 10 ** digits);

/** A keyword's figures, from a Labs item (`keyword_info` at the top or under `keyword_data`). */
function keywordFigures(item: Json) {
  const data = object(item.keyword_data) ?? item;
  const months = Array.isArray(at(data, "keyword_info.monthly_searches")) ? (at(data, "keyword_info.monthly_searches") as unknown[]) : [];
  const monthly = months
    .map((month) => ({ year: num(month, "year"), month: num(month, "month"), volume: num(month, "search_volume") ?? 0 }))
    .filter((month): month is { year: number; month: number; volume: number } => month.year !== null && month.month !== null)
    .sort((a, b) => a.year - b.year || a.month - b.month)
    .slice(-12);
  return {
    keyword: text(data, "keyword", 120) ?? "",
    volume: num(data, "keyword_info.search_volume"),
    cpc: round(num(data, "keyword_info.cpc")),
    competition: round(num(data, "keyword_info.competition")),
    difficulty: num(data, "keyword_properties.keyword_difficulty"),
    intent: text(data, "search_intent_info.main_intent", 40),
    monthly,
    features: strings(data, "serp_info.serp_item_types").filter((kind) => kind !== "organic").slice(0, 12),
    results: num(data, "serp_info.se_results_count"),
  };
}

function keyword(query: string, [overview, related]: unknown[]) {
  const seed = items(resultOf(overview))[0];
  const relatedResult = resultOf(related);
  const folded = query.toLocaleLowerCase();
  const rows = items(relatedResult)
    .map(keywordFigures)
    .filter((row) => row.keyword && row.keyword.toLocaleLowerCase() !== folded)
    .map(({ keyword, volume, cpc, difficulty, intent }) => ({ keyword, volume, cpc, difficulty, intent }));
  return {
    found: seed !== undefined,
    ...(seed ? keywordFigures(seed) : { keyword: query, volume: null, cpc: null, competition: null, difficulty: null, intent: null, monthly: [], features: [], results: null }),
    related: rows,
    related_total: num(relatedResult, "total_count") ?? rows.length,
  };
}

function backlinks(query: string, [summary, list]: unknown[]) {
  const profile = resultOf(summary);
  const listed = resultOf(list);
  const domains = num(profile, "referring_domains");
  const nofollow = num(profile, "referring_domains_nofollow");
  return {
    found: profile !== null && (num(profile, "backlinks") ?? 0) > 0,
    target: text(profile, "target", 260) ?? query,
    rank: num(profile, "rank"),
    backlinks: num(profile, "backlinks"),
    referring_domains: domains,
    referring_ips: num(profile, "referring_ips"),
    broken_backlinks: num(profile, "broken_backlinks"),
    dofollow_share: domains && nofollow !== null ? round(Math.max(0, domains - nofollow) / domains, 3) : null,
    first_seen: text(profile, "first_seen", 30)?.slice(0, 10) ?? null,
    links: items(listed).map((item) => ({
      url_from: text(item, "url_from", 500) ?? "",
      domain_from: text(item, "domain_from", 260),
      title: text(item, "page_from_title", 200),
      url_to: text(item, "url_to", 500),
      anchor: text(item, "anchor", 200) ?? text(item, "alt", 200),
      dofollow: bool(item, "dofollow"),
      rank: num(item, "domain_from_rank"),
      first_seen: text(item, "first_seen", 30)?.slice(0, 10) ?? null,
    })).filter((link) => link.url_from),
    links_total: num(listed, "total_count"),
  };
}

function traffic(query: string, [overview, ranked]: unknown[]) {
  const organic = object(at(items(resultOf(overview))[0], "metrics.organic"));
  const rankedResult = resultOf(ranked);
  const top10 = (num(organic, "pos_1") ?? 0) + (num(organic, "pos_2_3") ?? 0) + (num(organic, "pos_4_10") ?? 0);
  return {
    found: organic !== null && (num(organic, "count") ?? 0) > 0,
    domain: query,
    traffic: round(num(organic, "etv"), 0),
    keywords: num(organic, "count"),
    traffic_value_usd: round(num(organic, "estimated_paid_traffic_cost"), 0),
    positions: {
      top3: (num(organic, "pos_1") ?? 0) + (num(organic, "pos_2_3") ?? 0),
      top10,
      top20: num(organic, "pos_11_20") ?? 0,
      top100: ["pos_21_30", "pos_31_40", "pos_41_50", "pos_51_60", "pos_61_70", "pos_71_80", "pos_81_90", "pos_91_100"].reduce((sum, key) => sum + (num(organic, key) ?? 0), 0),
    },
    top: items(rankedResult).map((item) => ({
      keyword: text(item, "keyword_data.keyword", 120) ?? "",
      position: num(item, "ranked_serp_element.serp_item.rank_group"),
      volume: num(item, "keyword_data.keyword_info.search_volume"),
      traffic: round(num(item, "ranked_serp_element.serp_item.etv"), 0),
      url: text(item, "ranked_serp_element.serp_item.url", 500),
    })).filter((row) => row.keyword),
    top_total: num(rankedResult, "total_count"),
  };
}

function serp(query: string, [page]: unknown[]) {
  const result = resultOf(page);
  const types = strings(result, "item_types");
  return {
    found: result !== null,
    keyword: text(result, "keyword", 120) ?? query,
    results: num(result, "se_results_count"),
    features: types.filter((kind) => kind !== "organic").slice(0, 16),
    ai_overview: types.includes("ai_overview"),
    organic: items(result)
      .filter((item) => item.type === "organic")
      .slice(0, 10)
      .map((item) => ({
        position: num(item, "rank_group"),
        title: text(item, "title", 200),
        url: text(item, "url", 500) ?? "",
        domain: text(item, "domain", 260),
        description: text(item, "description", 240),
      }))
      .filter((row) => row.url),
  };
}

/** A tool's short answer from its replies, in the order its requests were asked. */
export function shape(tool: Tool, query: string, answers: unknown[]): Json {
  switch (tool) {
    case "keyword":
      return keyword(query, answers);
    case "backlinks":
      return backlinks(query, answers);
    case "traffic":
      return traffic(query, answers);
    case "serp":
      return serp(query, answers);
  }
}
