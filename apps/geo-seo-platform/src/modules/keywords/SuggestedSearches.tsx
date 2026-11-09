// Short searches to research next, free from what the project holds: Search Console queries the
// site ranks for just below the top three or on page two, words many of its searches share and
// its main pages' headings in the latest site audit. Each runs the search with one click.

import { useQuery } from "@tanstack/react-query";
import { ChevronRight, Lightbulb, Search } from "lucide-react";
import { Button } from "@octopusseo/ui";
import { api } from "../../api/client";
import type { SearchSuggestion } from "../../api/types";
import { useI18n } from "../../i18n";
import { useShell } from "../../lib/context";
import { formatNumber } from "../../lib/format";

/** The average position as the place it rounds to (12.8 → 13). */
function place(value: number | undefined, locale: string): string {
  return formatNumber(Math.round(value ?? 0), locale);
}

/** Why it is suggested, in a few words. */
function noteOf(suggestion: SearchSuggestion, t: (key: string, values?: Record<string, string | number>) => string, locale: string): string {
  switch (suggestion.reason) {
    case "close_to_top_three":
      return t("keywords.suggestTopThree", { position: place(suggestion.position, locale) });
    case "close_to_page_one":
      return t("keywords.suggestPageOne", { position: place(suggestion.position, locale) });
    case "search_topic":
      return t("keywords.suggestTopic", { n: formatNumber(suggestion.searches ?? 0, locale) });
    case "site_page":
      return t("keywords.suggestSite");
  }
}

export function SuggestedSearches({ projectId, onPick }: { projectId: number; onPick: (keyword: string) => void }) {
  const { t, locale } = useI18n();
  const { go } = useShell();
  // Search Console syncs once a day and audits are run now and then.
  const suggested = useQuery({ queryKey: ["keywords", "suggested", projectId], queryFn: () => api.suggestedSearches(projectId), staleTime: 600_000 });
  if (suggested.error) return <p className="faint small">{t("keywords.suggestFailed")}</p>;
  if (!suggested.data) return null;
  const { suggestions, search_console: searchConsole, audit } = suggested.data;
  const missing = !searchConsole && !audit ? "Both" : !searchConsole ? "Gsc" : !audit ? "Audit" : null;
  return (
    <section className="suggested-searches" aria-labelledby="suggested-searches-title">
      <h4 id="suggested-searches-title">
        <Lightbulb size={15} aria-hidden="true" />
        {t("keywords.suggestTitle")}
      </h4>
      {suggestions.length > 0 ? (
        <ul>
          {suggestions.map((suggestion) => (
            <li key={suggestion.keyword}>
              <button type="button" className="suggested-search" onClick={() => onPick(suggestion.keyword)} title={suggestion.url}>
                <Search size={14} aria-hidden="true" />
                <span className="suggested-keyword">{suggestion.keyword}</span>
                <span className="faint small">{noteOf(suggestion, t, locale)}</span>
                <ChevronRight size={14} aria-hidden="true" />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        missing === null && <p className="faint small">{t("keywords.suggestNone")}</p>
      )}
      {missing && (
        <div className="suggest-more">
          <span className="faint small">{t(`keywords.suggestMore${missing}`)}</span>
          {!searchConsole && (
            <Button small className="ghost" onClick={() => go({ page: "gsc" })}>
              {t("keywords.suggestGsc")}
            </Button>
          )}
          {!audit && (
            <Button small className="ghost" onClick={() => go({ page: "audit" })}>
              {t("keywords.suggestAudit")}
            </Button>
          )}
        </div>
      )}
    </section>
  );
}
