// The filter panel: one card per field with a control that fits it (value lists, min–max,
// yes/no, dates). Cards are a view of the filter form's rows, so they write exactly the query
// text the rows would (see `filterForm.ts`); rows a card cannot show stay advanced conditions.

import type { FieldKind } from "../api/types";
import { isStatusClass, type FilterRow } from "./filterForm";

/** How a card edits its field. */
export type FacetControl = "choice" | "text" | "range" | "status" | "flag" | "date";

/** Topic a card is listed under in the "Add filter" menu. */
export type FacetGroup = "page" | "response" | "visitor" | "source" | "network" | "time";

export interface Facet {
  field: string;
  control: FacetControl;
  group: FacetGroup;
}

export const FACET_GROUPS: FacetGroup[] = ["page", "response", "visitor", "source", "network", "time"];

export const FACETS: Facet[] = [
  { field: "url", control: "text", group: "page" },
  { field: "directory", control: "choice", group: "page" },
  { field: "content_type", control: "choice", group: "page" },
  { field: "params", control: "flag", group: "page" },
  { field: "path", control: "text", group: "page" },
  { field: "status", control: "status", group: "response" },
  { field: "response_ms", control: "range", group: "response" },
  { field: "bytes", control: "range", group: "response" },
  { field: "method", control: "choice", group: "response" },
  { field: "host", control: "choice", group: "response" },
  { field: "protocol", control: "choice", group: "response" },
  { field: "bot", control: "choice", group: "visitor" },
  { field: "bot_category", control: "choice", group: "visitor" },
  { field: "verification", control: "choice", group: "visitor" },
  { field: "ua", control: "text", group: "visitor" },
  { field: "referer_type", control: "choice", group: "source" },
  { field: "referer_host", control: "choice", group: "source" },
  { field: "referer", control: "text", group: "source" },
  { field: "country", control: "choice", group: "network" },
  { field: "ip", control: "choice", group: "network" },
  { field: "as_org", control: "choice", group: "network" },
  { field: "asn", control: "choice", group: "network" },
  { field: "date", control: "date", group: "time" },
];

/** Cards offered as one-click shortcuts while no filter is set. */
export const QUICK_FACETS = ["bot", "status", "directory", "url", "response_ms"];

const row = (field: string, patch: Partial<FilterRow>): FilterRow => ({
  field,
  op: "eq",
  value: "",
  values: [],
  min: "",
  max: "",
  ...patch,
});

/** Inner text of a pattern that is a plain contains / starts / ends match, else null. */
function simpleGlob(value: string): { match: "contains" | "starts" | "ends"; text: string } | null {
  if (value.length >= 3 && value.startsWith("*") && value.endsWith("*") && !value.slice(1, -1).includes("*")) {
    return { match: "contains", text: value.slice(1, -1) };
  }
  if (value.length >= 2 && value.endsWith("*") && !value.slice(0, -1).includes("*")) return { match: "starts", text: value.slice(0, -1) };
  if (value.length >= 2 && value.startsWith("*") && !value.slice(1).includes("*")) return { match: "ends", text: value.slice(1) };
  return null;
}

/** Whether `row` can be shown by a card of `facet`. */
export function facetAccepts(facet: Facet, row: FilterRow, kind: FieldKind): boolean {
  if (row.field !== facet.field) return false;
  switch (facet.control) {
    case "choice":
      return kind === "text"
        ? ["eq", "neq", "contains", "not_contains", "starts", "ends", "pattern"].includes(row.op)
        : row.op === "eq" || row.op === "neq";
    case "text":
      if (["contains", "not_contains", "starts", "ends"].includes(row.op)) return true;
      if (row.op !== "eq" && row.op !== "neq") return false;
      return row.values.every((value) => !value.includes("*")) || (row.values.length === 1 && simpleGlob(row.values[0]!) !== null);
    case "range":
      return row.op === "range";
    case "status":
      return ["eq", "neq", "class", "range"].includes(row.op);
    case "flag":
      return row.op === "is";
    case "date":
      return row.op === "range" || row.op === "last_days" || (row.op === "eq" && row.values.length <= 1);
  }
}

export interface FacetLayout {
  /** Cards in row order: the facet and the index of the row it shows. */
  cards: { facet: Facet; index: number }[];
  /** Indexes of rows no card can show (advanced conditions). */
  others: number[];
}

/** Assigns every row to the first card of its field that can show it; one row per card. */
export function layoutFacets(rows: FilterRow[], kinds: Record<string, FieldKind>, facets: Facet[] = FACETS): FacetLayout {
  const taken = new Set<string>();
  const layout: FacetLayout = { cards: [], others: [] };
  rows.forEach((current, index) => {
    const facet = facets.find((f) => f.field === current.field);
    if (facet && !current.advanced && !taken.has(facet.field) && facetAccepts(facet, current, kinds[current.field] ?? "text")) {
      taken.add(facet.field);
      layout.cards.push({ facet, index });
    } else {
      layout.others.push(index);
    }
  });
  return layout;
}

/** The row a freshly added card starts with. */
export function emptyFacetRow(facet: Facet): FilterRow {
  switch (facet.control) {
    case "text":
      return row(facet.field, { op: "contains" });
    case "range":
      return row(facet.field, { op: "range" });
    case "flag":
      return row(facet.field, { op: "is", value: "true" });
    case "date":
      return row(facet.field, { op: "last_days", value: "30" });
    default:
      return row(facet.field, { op: "eq" });
  }
}

// ---------------------------------------------------------------- value lists

export interface ChoiceValue {
  exclude: boolean;
  /** Exact values; `*` patterns (e.g. `googlebot*`) are kept as typed. */
  values: string[];
}

export function toChoice(current: FilterRow): ChoiceValue {
  const value = current.value.trim();
  switch (current.op) {
    case "neq":
      return { exclude: true, values: current.values };
    case "contains":
      return { exclude: false, values: value ? [`*${value}*`] : [] };
    case "not_contains":
      return { exclude: true, values: value ? [`*${value}*`] : [] };
    case "starts":
      return { exclude: false, values: value ? [`${value}*`] : [] };
    case "ends":
      return { exclude: false, values: value ? [`*${value}`] : [] };
    case "pattern":
      return { exclude: false, values: value ? [value] : [] };
    default:
      return { exclude: false, values: current.values };
  }
}

export function fromChoice(field: string, choice: ChoiceValue): FilterRow {
  return row(field, { op: choice.exclude ? "neq" : "eq", values: choice.values });
}

// ---------------------------------------------------------------- text matches

export type TextMatch = "contains" | "starts" | "ends" | "exact";

export interface TextValue {
  match: TextMatch;
  exclude: boolean;
  /** Typed text of contains / starts / ends. */
  value: string;
  /** Exact values (any of them). */
  values: string[];
}

export function toText(current: FilterRow): TextValue {
  const base = { value: "", values: [] as string[] };
  switch (current.op) {
    case "contains":
    case "not_contains":
      return { ...base, match: "contains", exclude: current.op === "not_contains", value: current.value };
    case "starts":
    case "ends":
      return { ...base, match: current.op, exclude: false, value: current.value };
    default: {
      const exclude = current.op === "neq";
      const glob = current.values.length === 1 ? simpleGlob(current.values[0]!) : null;
      if (glob) return { ...base, match: glob.match, exclude, value: glob.text };
      return { ...base, match: "exact", exclude, values: current.values };
    }
  }
}

export function fromText(field: string, text: TextValue): FilterRow {
  if (text.match === "exact") return row(field, { op: text.exclude ? "neq" : "eq", values: text.values });
  if (text.match === "contains") return row(field, { op: text.exclude ? "not_contains" : "contains", value: text.value });
  if (!text.exclude) return row(field, { op: text.match, value: text.value });
  // There is no "does not start with" operator; a negated pattern says the same.
  const value = text.value.trim();
  return row(field, { op: "neq", values: value ? [text.match === "starts" ? `${value}*` : `*${value}`] : [] });
}

// ---------------------------------------------------------------- status codes

export interface StatusValue {
  mode: "pick" | "range";
  exclude: boolean;
  /** Whole classes (`4xx`) and single codes. */
  values: string[];
  min: string;
  max: string;
}

export function toStatus(current: FilterRow): StatusValue {
  const base = { exclude: false, values: [] as string[], min: "", max: "" };
  switch (current.op) {
    case "class":
      return { ...base, mode: "pick", values: /^[1-5]$/.test(current.value) ? [`${current.value}xx`] : [] };
    case "range":
      return { ...base, mode: "range", min: current.min, max: current.max };
    default:
      return { ...base, mode: "pick", exclude: current.op === "neq", values: current.values };
  }
}

/** Classes first (ascending), then codes in the order picked: the order the text is read back in. */
export function sortStatusValues(values: string[]): string[] {
  const classes = values.filter(isStatusClass).sort();
  return [...classes, ...values.filter((value) => !isStatusClass(value))];
}

export function fromStatus(status: StatusValue): FilterRow {
  if (status.mode === "range") return row("status", { op: "range", min: status.min, max: status.max });
  const values = sortStatusValues(status.values);
  // One whole class reads back as the class operator (`status:4xx`).
  if (!status.exclude && values.length === 1 && isStatusClass(values[0]!)) return row("status", { op: "class", value: values[0]![0]! });
  return row("status", { op: status.exclude ? "neq" : "eq", values });
}

// ---------------------------------------------------------------- dates

export interface DateValue {
  mode: "last" | "range";
  days: string;
  from: string;
  to: string;
}

export function toDate(current: FilterRow): DateValue {
  if (current.op === "last_days") return { mode: "last", days: current.value, from: "", to: "" };
  if (current.op === "eq") return { mode: "range", days: "", from: current.values[0] ?? "", to: current.values[0] ?? "" };
  return { mode: "range", days: "", from: current.min, to: current.max };
}

export function fromDate(date: DateValue): FilterRow {
  if (date.mode === "last") return row("date", { op: "last_days", value: date.days });
  return row("date", { op: "range", min: date.from, max: date.to });
}

// ---------------------------------------------------------------- numbers with units

export interface Unit {
  id: string;
  factor: number;
}

export const UNITS: Record<string, Unit[]> = {
  response_ms: [
    { id: "ms", factor: 1 },
    { id: "s", factor: 1000 },
  ],
  bytes: [
    { id: "B", factor: 1 },
    { id: "KB", factor: 1024 },
    { id: "MB", factor: 1024 * 1024 },
  ],
};

/** The largest unit both bounds are whole multiples of (so `1048576` shows as `1 MB`). */
export function pickUnit(units: Unit[], bounds: string[]): Unit {
  const numbers = bounds.map((bound) => bound.trim()).filter((bound) => /^\d+$/.test(bound)).map(Number);
  if (numbers.length === 0 || numbers.every((n) => n === 0)) return units[0]!;
  return [...units].reverse().find((unit) => numbers.every((n) => n % unit.factor === 0)) ?? units[0]!;
}

/** A bound in `unit` as shown in the input, e.g. `1500` ms in seconds → `1.5`. */
export function toUnit(bound: string, unit: Unit): string {
  const text = bound.trim();
  if (!/^\d+$/.test(text)) return text;
  return String(Number(text) / unit.factor);
}

/** A typed amount in `unit` as the whole number the query needs; null when it is not a number. */
export function fromUnit(text: string, unit: Unit): string | null {
  const typed = text.trim().replace(",", ".");
  if (!typed) return "";
  if (!/^\d+(\.\d+)?$/.test(typed)) return null;
  return String(Math.round(Number(typed) * unit.factor));
}

// ---------------------------------------------------------------- labels

/** Plain-language description of a `*` pattern value, or null for exact values. */
export function describePattern(value: string): { kind: "any" | "contains" | "starts" | "ends"; text: string } | null {
  if (value === "*") return { kind: "any", text: "" };
  const glob = simpleGlob(value);
  return glob ? { kind: glob.match, text: glob.text } : null;
}
