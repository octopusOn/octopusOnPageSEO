// The data source of the research pages (Site Explorer, Keyword Explorer, Backlinks, Gap):
// DataForSEO, or Ahrefs or Semrush on the user's own key. The choice lives in the address
// (`provider=ahrefs`) and is remembered per project; the picker shows only when another source
// can be used. Ahrefs and Semrush data is shown with its source, as their licences ask.

import { useQuery } from "@tanstack/react-query";
import { Database } from "lucide-react";
import { Segmented } from "@octopusseo/ui";
import { api, type PaidModule } from "../api/client";
import type { ProviderInfo } from "../api/types";
import { useI18n } from "../i18n";
import { useShell } from "./context";
import { currentRole } from "./workspace";

export type DataSource = "dataforseo" | "ahrefs" | "semrush";

export const DATA_SOURCES: readonly DataSource[] = ["dataforseo", "ahrefs", "semrush"];

/** Modules whose reports can come from another source. */
export const SOURCE_MODULES: readonly PaidModule[] = ["overview", "keywords", "backlinks", "gap"];

export const SOURCE_NAMES: Record<DataSource, string> = { dataforseo: "DataForSEO", ahrefs: "Ahrefs", semrush: "Semrush" };

/** The text key (`backlinks.…`) of a source's authority, and `…Hint` its explanation. */
export function authorityKey(source: DataSource): "authority" | "authorityAhrefs" | "authoritySemrush" {
  return source === "ahrefs" ? "authorityAhrefs" : source === "semrush" ? "authoritySemrush" : "authority";
}

/** The authority shown for a source: Octopus Authority, Ahrefs' Domain Rating, Semrush's Authority Score. */
export function authorityLabel(source: DataSource): string {
  return source === "ahrefs" ? "DR" : source === "semrush" ? "AS" : "OA";
}

function storageKey(project: number): string {
  return `platform.source.${project}`;
}

function remembered(project: number | undefined): DataSource | null {
  if (project === undefined) return null;
  try {
    const saved = localStorage.getItem(storageKey(project));
    return DATA_SOURCES.includes(saved as DataSource) ? (saved as DataSource) : null;
  } catch {
    return null;
  }
}

function remember(project: number | undefined, source: DataSource) {
  if (project === undefined) return;
  try {
    if (source === "dataforseo") localStorage.removeItem(storageKey(project));
    else localStorage.setItem(storageKey(project), source);
  } catch {
    // Not kept (private window); the address still carries the choice.
  }
}

/** The sources a research report can be asked of now: DataForSEO, and those with a key or credits. */
export function usableSources(providers: readonly ProviderInfo[] | undefined): DataSource[] {
  const usable = (id: DataSource) => providers?.some((provider) => provider.id === id && provider.via !== null) ?? false;
  return DATA_SOURCES.filter((source) => source === "dataforseo" || usable(source));
}

/** The source chosen for the research pages, and the ones that can be chosen. */
export function useDataSource(): { source: DataSource; usable: DataSource[]; choose: (next: DataSource) => void } {
  const { params, project, go } = useShell();
  // A client of a shared workspace does not see its sources: DataForSEO only.
  const providers = useQuery({ queryKey: ["providers"], queryFn: api.providers, staleTime: 60_000, enabled: currentRole() !== "client" });
  const usable = usableSources(providers.data);
  const asked = DATA_SOURCES.includes(params.provider as DataSource) ? (params.provider as DataSource) : remembered(project?.id);
  // A source whose key was removed falls back to DataForSEO; while the list loads, the address is trusted.
  const source: DataSource = asked && (providers.data === undefined || usable.includes(asked)) ? asked : "dataforseo";
  return {
    source,
    usable,
    choose: (next) => {
      remember(project?.id, next);
      go({ params: { ...params, provider: next === "dataforseo" ? undefined : next } });
    },
  };
}

/** "Data: DataForSEO · Ahrefs · Semrush", when another source than DataForSEO can be used. */
export function SourcePicker() {
  const { t } = useI18n();
  const { source, usable, choose } = useDataSource();
  if (usable.length < 2) return null;
  return (
    <div className={`source-picker${source === "dataforseo" ? "" : " other"}`}>
      <Database size={15} aria-hidden="true" />
      <Segmented<DataSource>
        label={t("query.source")}
        value={source}
        onChange={choose}
        options={usable.map((value) => ({ value, label: SOURCE_NAMES[value] }))}
      />
    </div>
  );
}

/** Where the data under it comes from, as Ahrefs and Semrush ask it to be shown. */
export function SourceCredit({ source }: { source: DataSource }) {
  const { t } = useI18n();
  if (source === "dataforseo") return null;
  return <p className="source-credit faint small">{source === "ahrefs" ? t("query.creditAhrefs") : t("query.creditSemrush")}</p>;
}
