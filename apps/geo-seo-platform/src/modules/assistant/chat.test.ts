import { describe, expect, it } from "vitest";
import type { ChatEntry } from "../../api/types";
import { argumentLine, toolLabel, turnOpen, turnWriterName, writerName } from "./chat";

describe("assistant chat", () => {
  it("names writers and tools", () => {
    expect(writerName({ engine: "claude" })).toBe("Claude");
    expect(writerName({ engine: "server", name: "openrouter.ai" })).toBe("openrouter.ai");
    expect(turnWriterName("gemini")).toBe("Gemini");
    expect(turnWriterName("localhost:11434")).toBe("localhost:11434");
    const t = (key: string) => (key === "chat.tool_rank_report" ? "Sıralama raporu" : key);
    expect(toolLabel("rank_report", "Rank report", t)).toBe("Sıralama raporu");
    expect(toolLabel("new_tool", "New tool", t)).toBe("New tool");
  });

  it("puts a call's arguments in one line", () => {
    expect(argumentLine({ domain: "rival.com", lang: "tr", refresh: false, keywords: ["a", "b", "c", "d", "e"], query: { filters: [] }, limit: 100 })).toBe("domain: rival.com · keywords: a, b, c +2 · limit: 100");
    expect(argumentLine({ note: "x".repeat(80) })).toBe(`note: ${"x".repeat(59)}…`);
    expect(argumentLine(null)).toBe("");
  });

  it("knows when a turn is still going", () => {
    const user: ChatEntry = { kind: "user", text: "Soru", at: "" };
    expect(turnOpen([])).toBe(false);
    expect(turnOpen([user])).toBe(true);
    expect(turnOpen([user, { kind: "approval", calls: [], usd: 0, at: "" }])).toBe(false);
    expect(turnOpen([user, { kind: "approval", calls: [], usd: 0, decision: "approved", at: "" }])).toBe(true);
    expect(turnOpen([user, { kind: "turn", writer: "claude", model: "m", rounds: 1, cost_usd: 0, data_usd: 0, at: "" }])).toBe(false);
  });
});
