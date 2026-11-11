// How results are shown: grouping, the numbers per row, sorting and the row limit. Edits the
// directives of the filter form (`group:`, `metric:`, `sort:`, `limit:`).

import { X } from "lucide-react";

import type { QuerySchema } from "../api/types";
import type { FilterForm } from "../lib/filterForm";
import { useI18n } from "../i18n";
import type { MessageKey } from "../i18n/en";
import { label } from "../i18n/labels";

/** Columns of a hit listing (no group or metric). */
const LISTING_COLUMNS = ["ts", "ip", "method", "url", "status", "bytes", "response_ms", "ua", "bot", "verification", "referer", "host"];

/** Grouping keys by topic, in menu order; keys the schema adds later land in "other". */
const DIMENSION_GROUPS: [string, string[]][] = [
  ["page", ["url", "path", "directory", "content_type"]],
  ["time", ["day", "hour", "month"]],
  ["response", ["status", "status_class", "method", "protocol", "host"]],
  ["visitor", ["bot", "bot_category", "verification", "ua"]],
  ["source", ["referer_type", "referer_host", "referer"]],
  ["network", ["country", "ip", "as_org", "asn"]],
];

const METRIC_GROUPS: [string, string[]][] = [
  ["traffic", ["hits", "unique_urls", "unique_ips", "bytes", "avg_bytes", "co2_mg"]],
  ["speed", ["avg_ms", "p95_ms", "max_ms"]],
  ["time", ["first_seen", "last_seen", "days_since_last"]],
  ["status", ["last_status", "errors", "hits_2xx", "hits_3xx", "hits_4xx", "hits_5xx", "hits_1xx", "status_codes", "unique_statuses", "inconsistent"]],
  ["bots", ["bot_hits", "search_hits", "ai_hits", "googlebot_hits", "googlebot_smartphone_hits", "googlebot_desktop_hits", "bingbot_hits", "yandex_hits"]],
];

const LIMITS = ["100", "500", "1000", "5000", "10000"];

interface OptionGroup {
  title: string;
  options: string[];
}

/** Schema names sorted into topic groups; names no group lists go to a last group. */
function grouped(names: string[], groups: [string, string[]][], title: (id: string) => string): OptionGroup[] {
  const listed = new Set(groups.flatMap(([, members]) => members));
  const result = groups
    .map(([id, members]) => ({ title: title(id), options: members.filter((name) => names.includes(name)) }))
    .filter((group) => group.options.length > 0);
  const rest = names.filter((name) => !listed.has(name));
  if (rest.length > 0) result.push({ title: title("other"), options: rest });
  return result;
}

export function ResultOptions({ form, schema, onChange }: { form: FilterForm; schema: QuerySchema; onChange: (form: FilterForm) => void }) {
  const { t, locale } = useI18n();
  const aggregate = form.group.length > 0 || form.metrics.length > 0;
  const sortColumns = aggregate ? [...form.group, ...(form.metrics.length > 0 ? form.metrics : ["hits"])] : LISTING_COLUMNS;
  const sortLabel = (column: string) =>
    schema.metrics.includes(column) ? label(t, "metric", column) : label(t, "field", column === "ts" ? "date" : column);
  const first = form.sort[0];
  const limits = form.limit && !LIMITS.includes(form.limit) ? [...LIMITS, form.limit].sort((a, b) => Number(a) - Number(b)) : LIMITS;
  return (
    <div className="results-options">
      <MultiPick
        title={t("builder.group")}
        empty={t("results.noGroup")}
        selected={form.group}
        groups={grouped(schema.dimensions, DIMENSION_GROUPS, (id) => t(`facetGroup.${id}` as MessageKey))}
        label={(name) => label(t, "field", name)}
        onChange={(group) => onChange({ ...form, group, sort: keepSort(form.sort, group, form.metrics) })}
      />
      <MultiPick
        title={t("builder.metrics")}
        empty={aggregate ? t("results.defaultMetric") : t("results.noMetric")}
        selected={form.metrics}
        groups={grouped(schema.metrics, METRIC_GROUPS, (id) => t(`metricGroup.${id}` as MessageKey))}
        label={(name) => label(t, "metric", name)}
        onChange={(metrics) => onChange({ ...form, metrics, sort: keepSort(form.sort, form.group, metrics) })}
      />
      <div className="results-option">
        <span>{t("builder.sort")}</span>
        <div className="results-controls">
          <select
            className="oc-select"
            value={first?.column ?? ""}
            onChange={(e) =>
              onChange({
                ...form,
                sort: e.target.value ? [{ column: e.target.value, direction: first?.direction ?? "desc" }, ...form.sort.slice(1)] : [],
              })
            }
          >
            <option value="">{t("results.noSort")}</option>
            {sortColumns.map((column) => (
              <option key={column} value={column}>
                {sortLabel(column)}
              </option>
            ))}
          </select>
          {first && (
            <select
              className="oc-select"
              value={first.direction}
              onChange={(e) => onChange({ ...form, sort: [{ ...first, direction: e.target.value as "asc" | "desc" }, ...form.sort.slice(1)] })}
            >
              <option value="desc">{t("builder.desc")}</option>
              <option value="asc">{t("builder.asc")}</option>
            </select>
          )}
        </div>
      </div>
      <div className="results-option">
        <span>{t("builder.limit")}</span>
        <div className="results-controls">
          <select className="oc-select" value={form.limit} onChange={(e) => onChange({ ...form, limit: e.target.value })}>
            <option value="">{t("results.noLimit")}</option>
            {limits.map((limit) => (
              <option key={limit} value={limit}>
                {t("results.rows", { count: Number(limit).toLocaleString(locale) })}
              </option>
            ))}
          </select>
        </div>
      </div>
    </div>
  );
}

/** Sort keys must refer to result columns; drop keys whose column disappeared. */
function keepSort(sort: FilterForm["sort"], group: string[], metrics: string[]): FilterForm["sort"] {
  const aggregate = group.length > 0 || metrics.length > 0;
  const columns = aggregate ? [...group, ...(metrics.length > 0 ? metrics : ["hits"])] : LISTING_COLUMNS;
  return sort.filter((key) => columns.includes(key.column));
}

function MultiPick({
  title,
  empty,
  selected,
  groups,
  label,
  onChange,
}: {
  title: string;
  /** Shown while nothing is selected. */
  empty: string;
  selected: string[];
  groups: OptionGroup[];
  label: (name: string) => string;
  onChange: (selected: string[]) => void;
}) {
  const { t } = useI18n();
  const remaining = groups
    .map((group) => ({ ...group, options: group.options.filter((option) => !selected.includes(option)) }))
    .filter((group) => group.options.length > 0);
  return (
    <div className="results-option">
      <span>{title}</span>
      <div className="results-controls">
        {selected.length === 0 && <span className="muted small">{empty}</span>}
        {selected.map((name) => (
          <span className="oc-chip" key={name}>
            <span>{label(name)}</span>
            <button type="button" title={t("builder.remove")} onClick={() => onChange(selected.filter((s) => s !== name))}>
              <X size={12} />
            </button>
          </span>
        ))}
        {remaining.length > 0 && (
          <select className="oc-select small-select" value="" onChange={(e) => e.target.value && onChange([...selected, e.target.value])}>
            <option value="">{t("builder.addOption")}</option>
            {remaining.map((group) => (
              <optgroup key={group.title} label={group.title}>
                {group.options.map((name) => (
                  <option key={name} value={name}>
                    {label(name)}
                  </option>
                ))}
              </optgroup>
            ))}
          </select>
        )}
      </div>
    </div>
  );
}
