import { describe, expect, it } from "vitest";

import {
  calcMarginPct,
  FREE_TOOLS_USER,
  headerUnits,
  pnlByApp,
  pnlByConnector,
  pnlByDay,
  pnlByModel,
  pnlByUser,
  pnlSummary,
  recentPnlEvents,
  recordUsage,
  SEED_CONNECTORS,
  summarizeTokenUsage,
  connectorSchema,
  type Db,
} from "./index.ts";
import { user } from "./db/schema.ts";
import { testDb } from "./testing.ts";

describe("token summary & header units", () => {
  it("extracts token totals from OpenAI, Anthropic, and Gemini payloads", () => {
    expect(
      summarizeTokenUsage(
        {
          model: "gpt-5-2025-08-07",
          usage: {
            prompt_tokens: 1500,
            completion_tokens: 400,
            prompt_tokens_details: { cached_tokens: 500 },
          },
        },
        "gpt-5",
      ),
    ).toEqual({
      model: "gpt-5-2025-08-07",
      inputTokens: 1000,
      outputTokens: 400,
      cacheReadTokens: 500,
      cacheWriteTokens: 0,
    });

    expect(
      summarizeTokenUsage(
        {
          model: "claude-sonnet-5-5",
          usage: {
            input_tokens: 800,
            output_tokens: 250,
            cache_read_input_tokens: 1200,
            cache_creation_input_tokens: 300,
          },
        },
        "claude-sonnet-5-5",
      ),
    ).toEqual({
      model: "claude-sonnet-5-5",
      inputTokens: 800,
      outputTokens: 250,
      cacheReadTokens: 1200,
      cacheWriteTokens: 300,
    });
  });

  it("reads header units for ElevenLabs character-cost", () => {
    const eleven = connectorSchema.parse(SEED_CONNECTORS.find((c) => c.id === "elevenlabs"));
    expect(headerUnits(eleven, new Headers({ "character-cost": "1420" }))).toBe(1420);
    expect(headerUnits(eleven, new Headers())).toBe(0);
  });

  it("computes margin percentage including pure-loss and zero cases", () => {
    expect(calcMarginPct(135_000, 100_000)).toBeCloseTo(25.9259, 3);
    expect(calcMarginPct(0, 50_000)).toBe(-100);
    expect(calcMarginPct(0, 0)).toBeNull();
  });
});

describe("P&L analytics queries", () => {
  async function seedUsage(db: Db) {
    await db.insert(user).values({ id: "u1", name: "Alice", email: "alice@example.com", emailVerified: true });
    const now = new Date();
    await recordUsage(db, {
      userId: "u1",
      connectorId: "openai",
      method: "POST",
      route: "/v1/ai/chat/completions",
      status: 200,
      upstreamStatus: 200,
      upstreamCostMicros: 10_000,
      chargedMicros: 13_500,
      durationMs: 420,
      app: "OctoAgentBrowser",
      model: "gpt-5",
      inputTokens: 2000,
      outputTokens: 750,
      cacheReadTokens: 500,
      cacheWriteTokens: 0,
      createdAt: now,
    });
    await recordUsage(db, {
      userId: "u1",
      connectorId: "anthropic",
      method: "POST",
      route: "/v1/ai/chat/completions",
      status: 200,
      upstreamStatus: 200,
      upstreamCostMicros: 20_000,
      chargedMicros: 27_000,
      durationMs: 800,
      app: "OctoPDF",
      model: "claude-sonnet-5-5",
      inputTokens: 3000,
      outputTokens: 1000,
      cacheReadTokens: 4000,
      cacheWriteTokens: 500,
      createdAt: now,
    });
    await recordUsage(db, {
      userId: "u1",
      connectorId: "elevenlabs",
      method: "POST",
      route: "/v1/text-to-speech/*",
      status: 200,
      upstreamStatus: 200,
      upstreamCostMicros: 2_400,
      chargedMicros: 3_240,
      durationMs: 650,
      app: "OctoVoice",
      billableUnits: 10_000,
      createdAt: now,
    });
    // Free tool loss event: upstream cost with 0 charge
    await recordUsage(db, {
      userId: FREE_TOOLS_USER,
      connectorId: "dataforseo",
      method: "POST",
      route: "/v3/serp/google/organic/live/advanced",
      status: 200,
      upstreamStatus: 200,
      upstreamCostMicros: 5_000,
      chargedMicros: 0,
      durationMs: 300,
      app: "free-tools",
      createdAt: now,
    });
  }

  it("aggregates summary, connectors, models, apps, users, days, and recent events accurately", async () => {
    const { db, close } = await testDb();
    try {
      await seedUsage(db);
      const since = new Date(Date.now() - 7 * 86_400_000);

      const summary = await pnlSummary(db, { since });
      expect(summary.requests).toBe(4);
      expect(summary.lossRequests).toBe(1);
      expect(summary.freeToolsRequests).toBe(1);
      expect(summary.upstreamMicros).toBe(37_400);
      expect(summary.chargedMicros).toBe(43_740);
      expect(summary.marginMicros).toBe(6_340);
      expect(summary.lossMicros).toBe(5_000);
      expect(summary.freeToolsUpstreamMicros).toBe(5_000);
      expect(summary.inputTokens).toBe(5_000);
      expect(summary.outputTokens).toBe(1_750);
      expect(summary.cacheReadTokens).toBe(4_500);
      expect(summary.cacheWriteTokens).toBe(500);
      expect(summary.totalTokens).toBe(11_750);
      expect(summary.billableUnits).toBe(10_000);

      const byConn = await pnlByConnector(db, { since });
      expect(byConn.map((c) => c.connectorId)).toEqual(["anthropic", "openai", "dataforseo", "elevenlabs"]);
      expect(byConn.find((c) => c.connectorId === "elevenlabs")?.billableUnits).toBe(10_000);
      expect(byConn.find((c) => c.connectorId === "dataforseo")?.marginMicros).toBe(-5_000);

      const byModel = await pnlByModel(db, { since });
      expect(byModel).toHaveLength(2);
      expect(byModel[0]?.model).toBe("claude-sonnet-5-5");
      expect(byModel[0]?.totalTokens).toBe(8_500);
      expect(byModel[1]?.model).toBe("gpt-5");
      expect(byModel[1]?.totalTokens).toBe(3_250);

      const byApp = await pnlByApp(db, { since });
      expect(byApp.map((a) => a.app)).toContain("OctoAgentBrowser");
      expect(byApp.map((a) => a.app)).toContain("OctoVoice");

      const byDay = await pnlByDay(db, { since });
      expect(byDay).toHaveLength(1);
      expect(byDay[0]?.marginMicros).toBe(6_340);

      const byUser = await pnlByUser(db, { since });
      expect(byUser.find((u) => u.userId === "u1")?.email).toBe("alice@example.com");

      const recent = await recentPnlEvents(db, { since }, 10);
      expect(recent).toHaveLength(4);
      expect(recent.find((r) => r.connectorId === "openai")?.model).toBe("gpt-5");

      // Connector filter works across queries
      const openAiOnly = await pnlSummary(db, { since, connectorId: "openai" });
      expect(openAiOnly.requests).toBe(1);
      expect(openAiOnly.totalTokens).toBe(3_250);
      expect(openAiOnly.marginMicros).toBe(3_500);
    } finally {
      await close();
    }
  });
});
