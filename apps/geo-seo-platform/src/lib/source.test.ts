import { describe, expect, it } from "vitest";
import type { ProviderInfo } from "../api/types";
import { authorityLabel, SOURCE_MODULES, usableSources } from "./source";

function provider(id: string, via: ProviderInfo["via"]): ProviderInfo {
  return { id, name: id, modules: [], keys: [], mode: "auto", via, own_ready: via === "own", credit_connector: null, credits_per_usd: null, budget_usd: null, spent_usd: 0, signup_url: "" };
}

describe("data sources", () => {
  it("offers Ahrefs and Semrush only when they can be used", () => {
    expect(usableSources(undefined)).toEqual(["dataforseo"]);
    expect(usableSources([provider("dataforseo", null), provider("ahrefs", "own"), provider("semrush", null)])).toEqual(["dataforseo", "ahrefs"]);
    expect(usableSources([provider("semrush", "credit"), provider("ahrefs", "own")])).toEqual(["dataforseo", "ahrefs", "semrush"]);
  });

  it("names each source's authority", () => {
    expect(authorityLabel("dataforseo")).toBe("OA");
    expect(authorityLabel("ahrefs")).toBe("DR");
    expect(authorityLabel("semrush")).toBe("AS");
  });

  it("asks other sources on the research pages only", () => {
    expect(SOURCE_MODULES).toEqual(["overview", "keywords", "backlinks", "gap"]);
  });
});
