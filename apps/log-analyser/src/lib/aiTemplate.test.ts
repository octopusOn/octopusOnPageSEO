import { describe, expect, it } from "vitest";

import type { FieldKind, LogTemplate } from "../api/types";
import { formFromTemplate, toCredits } from "./aiTemplate";
import { formToText } from "./filterForm";

const KINDS: Record<string, FieldKind> = { status: "integer", date: "date", response_ms: "integer", params: "boolean" };

describe("AI templates", () => {
  it("turn into the query text the filter form writes", () => {
    const template: LogTemplate = {
      title: "Google ve Yandex 410 linkleri",
      description: "",
      note: "",
      mode: "and",
      rows: [
        { field: "bot", op: "eq", value: "", values: ["googlebot*", "yandexbot"], min: "", max: "" },
        { field: "status", op: "eq", value: "", values: ["410"], min: "", max: "" },
      ],
      group: ["url"],
      metrics: ["hits", "last_seen"],
      sort: [{ column: "hits", direction: "desc" }],
      limit: 500,
    };
    expect(formToText(formFromTemplate(template), KINDS)).toBe(
      "(bot:googlebot* OR bot:yandexbot) status:410 group:url metric:hits,last_seen sort:hits:desc limit:500",
    );
    const listing = formFromTemplate({ ...template, rows: [], group: [], metrics: [], sort: [], limit: 0, mode: "or" });
    expect(listing).toMatchObject({ mode: "or", limit: "" });
  });

  it("show prices in credits", () => {
    expect(toCredits(0.0378, 1000)).toBe(38);
    expect(toCredits(0.05, 1000)).toBe(50);
    expect(toCredits(0.0000001, 1000)).toBe(1);
    expect(toCredits(0, 1000)).toBe(0);
  });
});
