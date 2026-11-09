// The free SEO tools on the website (ADR 0088): visitors' searches are paid from our own
// provider account. Their usage rows belong to no account (`user_id` "free-tools", nothing
// charged), so the admin reports show what they cost and the daily budget can be checked.

import { and, eq, gte, sql } from "drizzle-orm";

import { audit } from "./audit.ts";
import type { Db } from "./db/client.ts";
import { auditLog, usageEvents } from "./db/schema.ts";

/** The usage rows of the free tools are kept under this user id (no such account exists). */
export const FREE_TOOLS_USER = "free-tools";
/** The audit action noting that the free tools used up the day's budget. */
export const FREE_TOOLS_BUDGET_ACTION = "free_tools.budget_reached";

/** The start of the UTC day `now` falls in: the free tools' budget and visitor counts reset then. */
export function startOfUtcDay(now: number): Date {
  const date = new Date(now);
  return new Date(Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate()));
}

/** What the free tools cost at the provider since a moment, with their calls and cache answers. */
export async function freeToolsSpentSince(db: Db, since: Date): Promise<{ upstreamMicros: number; calls: number; cached: number }> {
  const [row] = await db
    .select({
      upstream: sql<string>`coalesce(sum(${usageEvents.upstreamCostMicros}), 0)`,
      calls: sql<string>`count(*)`,
      cached: sql<string>`count(*) filter (where ${usageEvents.cached})`,
    })
    .from(usageEvents)
    .where(and(eq(usageEvents.userId, FREE_TOOLS_USER), gte(usageEvents.createdAt, since)));
  return { upstreamMicros: Number(row?.upstream ?? 0), calls: Number(row?.calls ?? 0), cached: Number(row?.cached ?? 0) };
}

/**
 * Notes on the admin panel's support page that the free tools reached the day's budget, once a
 * UTC day; true when it was noted.
 */
export async function noteFreeToolsBudget(db: Db, details: { budgetMicros: number; spentMicros: number }, now: number = Date.now()): Promise<boolean> {
  const [recent] = await db
    .select({ id: auditLog.id })
    .from(auditLog)
    .where(and(eq(auditLog.action, FREE_TOOLS_BUDGET_ACTION), gte(auditLog.createdAt, startOfUtcDay(now))))
    .limit(1);
  if (recent) return false;
  await audit(db, null, FREE_TOOLS_BUDGET_ACTION, { type: "free_tools", id: FREE_TOOLS_USER }, { ...details });
  return true;
}
