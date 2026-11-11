// Value suggestions for filters: the most frequent values of a field in the site's data, with
// readable labels for bots, categories, verdicts, content types, referers, countries and status
// codes, and the known options when the data has none.

import { useCallback, useEffect, useMemo, useState } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { api } from "../api/commands";
import { useI18n, type Translate } from "../i18n";
import type { MessageKey } from "../i18n/en";
import { keys } from "../state";
import type { Suggestion } from "./ValuePicker";

export const CATEGORIES = ["search", "ai-training", "ai-search", "ai-assistant", "ads", "seo", "social", "monitoring", "other"];
export const VERDICTS = ["verified", "spoofed", "unverified"];
export const CONTENT_TYPES = ["html", "image", "js", "css", "font", "json", "xml", "pdf", "txt", "media", "document", "archive", "other"];
export const REFERER_TYPES = ["direct", "internal", "search", "ai", "social", "email", "other"];
/** Fields with a matching grouping key, so their frequent values can be suggested. */
export const SUGGESTABLE = new Set([
  "url", "path", "directory", "status", "method", "ip", "ua", "referer", "host", "protocol",
  "bot", "bot_category", "verification", "content_type", "referer_host", "referer_type",
  "country", "asn", "as_org",
]);
/** Fields whose values are long technical strings shown in the monospace font. */
export const MONOSPACE = new Set(["url", "path", "directory", "ua", "referer", "ip", "host", "referer_host"]);

const SUGGESTIONS = 50;

/** Localized country name of an ISO code, e.g. `TR` → `Türkiye`. */
export function countryName(code: string, locale: string): string | undefined {
  try {
    return new Intl.DisplayNames([locale], { type: "region" }).of(code);
  } catch {
    return undefined;
  }
}

/** Translation of `key`, or undefined when the dictionary has none. */
export function optional(t: Translate, key: string): string | undefined {
  const text = t(key as MessageKey);
  return text === key ? undefined : text;
}

/** `404 · Not found` for codes with a known meaning. */
export function statusLabel(t: Translate, code: string): string | undefined {
  const meaning = optional(t, `httpStatus.${code}`);
  return meaning ? `${code} · ${meaning}` : undefined;
}

/**
 * Frequent values of `field` from the site's data, narrowed by typed text. Nothing is loaded
 * until `open` is called (the menu opened). `context` are conditions suggestions respect, e.g.
 * the selected period.
 */
export function useSuggestions(site: string | undefined, field: string, context: string | null) {
  const { t, locale } = useI18n();
  const [search, setSearch] = useState("");
  const [debounced, setDebounced] = useState("");
  const [opened, setOpened] = useState(false);
  useEffect(() => {
    const handle = window.setTimeout(() => setDebounced(search.trim()), 200);
    return () => window.clearTimeout(handle);
  }, [search]);
  const enabled = opened && Boolean(site) && SUGGESTABLE.has(field);
  const data = useQuery({
    queryKey: ["site", site ?? "", "suggest", field, debounced, context ?? ""],
    queryFn: () => api.suggestValues(site ?? "", field, debounced, context, SUGGESTIONS),
    enabled,
    staleTime: 60_000,
    placeholderData: keepPreviousData,
    retry: false,
  });
  // The bot catalog is local and small; it also names the bots already picked.
  const bots = useQuery({ queryKey: keys.bots, queryFn: () => api.listBots(), staleTime: Infinity, enabled: field === "bot" });

  const suggestions = useMemo<Suggestion[]>(() => {
    const found: Suggestion[] = (data.data ?? []).map((s) => ({ value: s.value, hits: s.hits }));
    const needle = debounced.toLowerCase();
    const known = (options: Suggestion[]) => {
      const missing = options.filter(
        (option) =>
          !found.some((f) => f.value === option.value) &&
          (!needle || `${option.value} ${option.label ?? ""}`.toLowerCase().includes(needle)),
      );
      return [...found, ...missing];
    };
    switch (field) {
      case "bot": {
        const names = new Map((bots.data ?? []).map((bot) => [bot.id, bot.name]));
        return known((bots.data ?? []).map((bot) => ({ value: bot.id }))).map((s) => ({ ...s, label: names.get(s.value) }));
      }
      case "bot_category":
        return known(CATEGORIES.map((value) => ({ value }))).map((s) => ({ ...s, label: optional(t, `category.${s.value}`) }));
      case "verification":
        return known(VERDICTS.map((value) => ({ value }))).map((s) => ({ ...s, label: optional(t, `verdict.${s.value}`) }));
      case "content_type":
        return known(CONTENT_TYPES.map((value) => ({ value }))).map((s) => ({ ...s, label: optional(t, `contentType.${s.value}`) }));
      case "referer_type":
        return known(REFERER_TYPES.map((value) => ({ value }))).map((s) => ({ ...s, label: optional(t, `refererType.${s.value}`) }));
      case "country":
        return found.map((s) => ({ ...s, label: countryName(s.value, locale) }));
      case "status":
        return found.map((s) => ({ ...s, label: statusLabel(t, s.value) }));
      default:
        return found;
    }
  }, [data.data, bots.data, field, debounced, t, locale]);

  /** Readable name of a picked value before any suggestion is loaded. */
  const describe = useCallback(
    (value: string): string | undefined => {
      if (field === "country") return countryName(value, locale);
      if (field === "status") return statusLabel(t, value);
      return undefined;
    },
    [field, locale, t],
  );

  return {
    suggestions,
    loading: enabled && data.isFetching,
    setSearch,
    open: () => setOpened(true),
    describe,
  };
}
