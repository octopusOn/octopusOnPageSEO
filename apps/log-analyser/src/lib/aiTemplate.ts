// Templates Claude writes on credits (ADR 0091): the gateway answers with the filter form's own
// shape, which becomes query text the usual way (`formToText`) and is read back by the parser.

import type { LogTemplate } from "../api/types";
import type { FilterForm, FilterOp } from "./filterForm";

/** The filter form of a template. */
export function formFromTemplate(template: LogTemplate): FilterForm {
  return {
    mode: template.mode === "or" ? "or" : "and",
    rows: template.rows.map((row) => ({
      field: row.field,
      op: row.op as FilterOp,
      value: row.value,
      values: [...row.values],
      min: row.min,
      max: row.max,
    })),
    group: [...template.group],
    metrics: [...template.metrics],
    sort: template.sort.map((key) => ({ column: key.column, direction: key.direction === "asc" ? "asc" : "desc" })),
    limit: template.limit > 0 ? String(template.limit) : "",
  };
}

/** US dollars as whole credits (rounded up, at least 1 for any price). */
export function toCredits(usd: number, creditUnitMicros: number): number {
  if (usd <= 0 || creditUnitMicros <= 0) return 0;
  return Math.max(1, Math.ceil((usd * 1_000_000) / creditUnitMicros - 1e-9));
}
