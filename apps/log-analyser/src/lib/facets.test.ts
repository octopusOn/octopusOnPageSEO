import { describe, expect, it } from "vitest";

import type { FieldKind } from "../api/types";
import {
  FACETS,
  emptyFacetRow,
  fromChoice,
  fromDate,
  fromStatus,
  fromText,
  fromUnit,
  layoutFacets,
  pickUnit,
  toChoice,
  toDate,
  toStatus,
  toText,
  toUnit,
  UNITS,
  type Facet,
} from "./facets";
import { rowToText, type FilterRow } from "./filterForm";

const KINDS: Record<string, FieldKind> = {
  date: "date",
  status: "integer",
  bytes: "integer",
  response_ms: "integer",
  asn: "integer",
  params: "boolean",
};
const kind = (field: string) => KINDS[field] ?? "text";
const row = (field: string, patch: Partial<FilterRow>): FilterRow => ({ field, op: "eq", value: "", values: [], min: "", max: "", ...patch });
const facet = (field: string) => FACETS.find((f) => f.field === field)!;

/** Query text of a card's row after a round trip through its card value. */
const through = (current: FilterRow): string => {
  const card: Facet = facet(current.field);
  switch (card.control) {
    case "choice":
      return rowToText(fromChoice(current.field, toChoice(current)), kind(current.field));
    case "text":
      return rowToText(fromText(current.field, toText(current)), kind(current.field));
    case "status":
      return rowToText(fromStatus(toStatus(current)), "integer");
    case "date":
      return rowToText(fromDate(toDate(current)), "date");
    default:
      return rowToText(current, kind(current.field));
  }
};

describe("filter cards", () => {
  it("write the same query text as the rows they show", () => {
    const rows: FilterRow[] = [
      row("bot", { op: "starts", value: "googlebot" }),
      row("bot", { values: ["googlebot-smartphone", "bingbot"] }),
      row("directory", { op: "neq", values: ["/wp-admin/"] }),
      row("bot_category", { op: "pattern", value: "ai-*" }),
      row("ua", { op: "not_contains", value: "curl" }),
      row("url", { op: "contains", value: "blog" }),
      row("url", { op: "ends", value: ".pdf" }),
      row("url", { op: "neq", values: ["/admin*"] }),
      row("path", { values: ["/", "/about/"] }),
      row("status", { op: "class", value: "4" }),
      row("status", { values: ["5xx", "404", "410"] }),
      row("status", { op: "neq", values: ["3xx"] }),
      row("status", { op: "range", min: "400", max: "499" }),
      row("date", { op: "last_days", value: "7" }),
      row("date", { op: "range", min: "2026-09-01", max: "2026-09-30" }),
      row("asn", { values: ["15169"] }),
    ];
    for (const current of rows) expect(through(current), JSON.stringify(current)).toBe(rowToText(current, kind(current.field)));
  });

  it("negate text matches that have no operator of their own", () => {
    expect(rowToText(fromText("url", { match: "starts", exclude: true, value: "/admin", values: [] }), "text")).toBe("-url:/admin*");
    expect(toText(row("url", { op: "neq", values: ["/admin*"] }))).toMatchObject({ match: "starts", exclude: true, value: "/admin" });
  });

  it("keep one row per card and list the rest as advanced conditions", () => {
    const rows = [
      row("status", { op: "class", value: "4" }),
      row("url", { op: "regex", value: "^/(en|de)/" }),
      row("status", { op: "neq", values: ["404"] }),
      row("bot", { values: ["bingbot"], advanced: true }),
      row("bytes", { op: "range", min: "1" }),
    ];
    const layout = layoutFacets(rows, KINDS);
    expect(layout.cards.map((card) => [card.facet.field, card.index])).toEqual([
      ["status", 0],
      ["bytes", 4],
    ]);
    expect(layout.others).toEqual([1, 2, 3]);
  });

  it("start new cards with rows that add nothing or a sensible default", () => {
    expect(rowToText(emptyFacetRow(facet("bot")), "text")).toBe("");
    expect(rowToText(emptyFacetRow(facet("response_ms")), "integer")).toBe("");
    expect(rowToText(emptyFacetRow(facet("params")), "boolean")).toBe("params:true");
    expect(rowToText(emptyFacetRow(facet("date")), "date")).toBe("date:last30d");
  });

  it("write one whole status class as the class operator", () => {
    expect(fromStatus({ mode: "pick", exclude: false, values: ["4xx"], min: "", max: "" })).toMatchObject({ op: "class", value: "4" });
    expect(fromStatus({ mode: "pick", exclude: false, values: ["404", "5xx", "4xx"], min: "", max: "" }).values).toEqual(["4xx", "5xx", "404"]);
    expect(rowToText(fromStatus({ mode: "pick", exclude: true, values: ["4xx"], min: "", max: "" }), "integer")).toBe("-status:4xx");
  });

  it("convert numbers between units", () => {
    const [ms, s] = UNITS.response_ms!;
    const [, kb, mb] = UNITS.bytes!;
    expect(pickUnit(UNITS.response_ms!, ["500", "2000"])).toBe(ms);
    expect(pickUnit(UNITS.response_ms!, ["1000", ""])).toBe(s);
    expect(pickUnit(UNITS.bytes!, ["1048576", "2097152"])).toBe(mb);
    expect(pickUnit(UNITS.bytes!, ["", ""])).toBe(UNITS.bytes![0]);
    expect(toUnit("1500", s!)).toBe("1.5");
    expect(fromUnit("1,5", s!)).toBe("1500");
    expect(fromUnit("2", kb!)).toBe("2048");
    expect(fromUnit("", kb!)).toBe("");
    expect(fromUnit("abc", kb!)).toBeNull();
  });
});
