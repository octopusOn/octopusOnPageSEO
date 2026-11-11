// Advanced conditions: generic field / operator / value rows for what the filter cards cannot
// show (regular expressions, `*` patterns, "any of" matching). They only edit the filter form;
// see `useFilterForm`.

import { Trash2 } from "lucide-react";

import type { FieldKind, QuerySchema } from "../api/types";
import { isInteger, isStatusValue, newRow, operatorsFor, type FilterOp, type FilterRow } from "../lib/filterForm";
import { useI18n } from "../i18n";
import { label } from "../i18n/labels";
import { Button } from "./ui";
import { MONOSPACE, useSuggestions } from "./useSuggestions";
import { ValuePicker } from "./ValuePicker";

export function ConditionRow({
  row,
  fields,
  kind,
  onChange,
  onRemove,
  site,
  context,
}: {
  row: FilterRow;
  fields: QuerySchema["fields"];
  kind: FieldKind;
  onChange: (row: FilterRow) => void;
  onRemove: () => void;
  site: string | undefined;
  context: string | null;
}) {
  const { t } = useI18n();
  const operators = operatorsFor(row.field, kind);
  const changeField = (field: string) => {
    const fieldKind = fields.find((f) => f.name === field)?.kind ?? "text";
    const next = newRow(field, fieldKind);
    // Keep the typed value when the new field accepts the same operator.
    onChange(operatorsFor(field, fieldKind).includes(row.op) && fieldKind === kind ? { ...row, field } : next);
  };
  return (
    <div className="builder-row">
      <select className="oc-select" value={row.field} onChange={(e) => changeField(e.target.value)}>
        {fields.map((field) => (
          <option key={field.name} value={field.name}>
            {label(t, "field", field.name)}
          </option>
        ))}
      </select>
      <select
        className="oc-select"
        value={row.op}
        onChange={(e) => onChange({ ...row, op: e.target.value as FilterOp, value: defaultValue(e.target.value as FilterOp, row.value) })}
      >
        {operators.map((op) => (
          <option key={op} value={op}>
            {label(t, "op", op)}
          </option>
        ))}
      </select>
      <ValueInput key={row.field} row={row} kind={kind} onChange={onChange} site={site} context={context} />
      <Button variant="ghost" small title={t("builder.remove")} icon={<Trash2 size={14} />} onClick={onRemove} />
    </div>
  );
}

function defaultValue(op: FilterOp, current: string): string {
  if (op === "is") return current === "false" ? "false" : "true";
  if (op === "last_days") return /^\d+$/.test(current) ? current : "30";
  if (op === "class") return /^[1-5]$/.test(current) ? current : "4";
  return current;
}

function ValueInput({
  row,
  kind,
  onChange,
  site,
  context,
}: {
  row: FilterRow;
  kind: FieldKind;
  onChange: (row: FilterRow) => void;
  site: string | undefined;
  context: string | null;
}) {
  const { t } = useI18n();
  const set = (patch: Partial<FilterRow>) => onChange({ ...row, ...patch });
  const suggest = useSuggestions(site, row.field, context);

  switch (row.op) {
    case "range": {
      const type = kind === "date" ? "date" : "number";
      return (
        <div className="builder-values">
          <input
            className="oc-input"
            type={type}
            min={0}
            value={row.min}
            placeholder={kind === "date" ? t("builder.from") : t("builder.min")}
            onChange={(e) => set({ min: e.target.value })}
          />
          <span className="muted">–</span>
          <input
            className="oc-input"
            type={type}
            min={0}
            value={row.max}
            placeholder={kind === "date" ? t("builder.to") : t("builder.max")}
            onChange={(e) => set({ max: e.target.value })}
          />
        </div>
      );
    }
    case "class":
      return (
        <select className="oc-select" value={row.value} onChange={(e) => set({ value: e.target.value })}>
          {["2", "3", "4", "5", "1"].map((c) => (
            <option key={c} value={c}>
              {c}xx
            </option>
          ))}
        </select>
      );
    case "last_days":
      return (
        <div className="builder-values">
          <input className="oc-input" type="number" min={1} value={row.value} onChange={(e) => set({ value: e.target.value })} />
          <span className="muted">{t("builder.days")}</span>
        </div>
      );
    case "is":
      return (
        <select className="oc-select" value={row.value} onChange={(e) => set({ value: e.target.value })}>
          <option value="true">{t("builder.yes")}</option>
          <option value="false">{t("builder.no")}</option>
        </select>
      );
    case "regex":
      return (
        <input
          className="oc-input grow mono"
          value={row.value}
          placeholder="^/(en|de)/"
          onChange={(e) => set({ value: e.target.value })}
        />
      );
    case "eq":
    case "neq":
      if (kind === "date") {
        return (
          <input className="oc-input" type="date" value={row.values[0] ?? ""} onChange={(e) => set({ values: [e.target.value] })} />
        );
      }
      return (
        <ValuePicker
          mode="multi"
          values={row.values}
          onChange={(values) => set({ values })}
          suggestions={suggest.suggestions}
          loading={suggest.loading}
          onSearch={suggest.setSearch}
          onOpen={suggest.open}
          isValid={row.field === "status" ? isStatusValue : kind === "integer" ? isInteger : undefined}
          freeTextHint={kind === "integer" ? t("picker.freeNumber") : undefined}
          monospace={MONOSPACE.has(row.field)}
        />
      );
    default:
      return (
        <ValuePicker
          mode="single"
          values={[row.value]}
          onChange={([value = ""]) => set({ value })}
          suggestions={suggest.suggestions}
          loading={suggest.loading}
          onSearch={suggest.setSearch}
          onOpen={suggest.open}
          monospace={MONOSPACE.has(row.field)}
          placeholder={row.op === "pattern" ? "/blog/*/amp" : undefined}
        />
      );
  }
}
