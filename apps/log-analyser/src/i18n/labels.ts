// Readable names of query fields, metrics, operators and result columns.

import type { Translate } from "./index";
import type { MessageKey } from "./en";

/** Translated name of a field, metric or operator; the name itself when there is none. */
export function label(t: Translate, prefix: "field" | "metric" | "op", name: string): string {
  const key = `${prefix}.${name}` as MessageKey;
  const text = t(key);
  return text === key ? name : text;
}

/** Header of a result column: unit-bearing names first, then metric and field names. */
export function columnLabel(t: Translate, name: string): string {
  for (const prefix of ["column", "metric", "field"]) {
    const key = `${prefix}.${name}` as MessageKey;
    const text = t(key);
    if (text !== key) return text;
  }
  return name;
}
