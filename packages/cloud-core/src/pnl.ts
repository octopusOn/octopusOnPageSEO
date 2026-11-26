// Token economics and Profit & Loss (P&L) analytics for the admin dashboard.
// Aggregates upstream provider costs, customer charges, net profit/loss, margins,
// token volumes (input/output/cache), and non-token units across connectors, models, apps, days, and users.

import { and, desc, eq, gte, isNotNull, or, sql, type SQL } from "drizzle-orm";

import type { Db } from "./db/client.ts";
import { orders, usageEvents, user, wallets } from "./db/schema.ts";
import { FREE_TOOLS_USER } from "./freetools.ts";

export interface PnlFilter {
  since: Date | null;
  connectorId?: string | null;
}

export interface PnlSummary {
  requests: number;
  failures: number;
  cachedRequests: number;
  freeToolsRequests: number;
  lossRequests: number;
  upstreamMicros: number;
  chargedMicros: number;
  marginMicros: number;
  /** Gross margin percentage: `(charged - upstream) / charged * 100`, `-100` on pure loss, `null` when both are 0. */
  marginPct: number | null;
  /** Total unrecovered cost on calls where upstream cost exceeded what was charged. */
  lossMicros: number;
  /** Provider cost avoided via the shared answer cache. */
  savedMicros: number;
  /** Provider cost spent on website free tools. */
  freeToolsUpstreamMicros: number;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  totalTokens: number;
  billableUnits: number;
  /** Cash-flow context: paid credit purchases and current unspent customer balances. */
  paidOrders: number;
  paidKurus: number;
  soldCreditsMicros: number;
  outstandingBalancesMicros: number;
}

export interface ConnectorPnlRow {
  connectorId: string;
  requests: number;
  failures: number;
  cachedRequests: number;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  totalTokens: number;
  billableUnits: number;
  upstreamMicros: number;
  chargedMicros: number;
  marginMicros: number;
  marginPct: number | null;
  lossMicros: number;
  savedMicros: number;
  avgDurationMs: number;
}

export interface ModelPnlRow {
  connectorId: string;
  model: string;
  requests: number;
  failures: number;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  totalTokens: number;
  upstreamMicros: number;
  chargedMicros: number;
  marginMicros: number;
  marginPct: number | null;
  avgDurationMs: number;
}

export interface AppPnlRow {
  app: string;
  requests: number;
  failures: number;
  totalTokens: number;
  billableUnits: number;
  upstreamMicros: number;
  chargedMicros: number;
  marginMicros: number;
  marginPct: number | null;
}

export interface DayPnlRow {
  day: string;
  requests: number;
  failures: number;
  totalTokens: number;
  upstreamMicros: number;
  chargedMicros: number;
  marginMicros: number;
  lossMicros: number;
}

export interface UserPnlRow {
  userId: string;
  email: string | null;
  name: string | null;
  requests: number;
  totalTokens: number;
  billableUnits: number;
  upstreamMicros: number;
  chargedMicros: number;
  marginMicros: number;
  marginPct: number | null;
}

export interface RecentPnlEvent {
  id: number;
  createdAt: Date;
  userId: string;
  email: string | null;
  connectorId: string;
  model: string | null;
  app: string | null;
  route: string;
  status: number;
  cached: boolean;
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens: number;
  cacheWriteTokens: number;
  billableUnits: number;
  upstreamCostMicros: number;
  chargedMicros: number;
  marginMicros: number;
  durationMs: number;
}

export function calcMarginPct(chargedMicros: number, upstreamMicros: number): number | null {
  if (chargedMicros > 0) return ((chargedMicros - upstreamMicros) / chargedMicros) * 100;
  if (upstreamMicros > 0) return -100;
  return null;
}

function usageWhere(filter: PnlFilter): SQL | undefined {
  const parts: SQL[] = [];
  if (filter.since) parts.push(gte(usageEvents.createdAt, filter.since));
  if (filter.connectorId) parts.push(eq(usageEvents.connectorId, filter.connectorId));
  return parts.length > 0 ? and(...parts) : undefined;
}

/** High-level P&L, token volume, loss leakage, and credit cash-flow summary. */
export async function pnlSummary(db: Db, filter: PnlFilter): Promise<PnlSummary> {
  const where = usageWhere(filter);
  const orderWhere = filter.since
    ? and(eq(orders.status, "paid"), gte(orders.paidAt, filter.since))
    : eq(orders.status, "paid");

  const [[usage], [paid], [balances]] = await Promise.all([
    db
      .select({
        requests: sql<string>`count(*)`,
        failures: sql<string>`count(*) filter (where ${usageEvents.status} >= 400)`,
        cached: sql<string>`count(*) filter (where ${usageEvents.cached})`,
        freeTools: sql<string>`count(*) filter (where ${usageEvents.userId} = ${FREE_TOOLS_USER})`,
        lossReqs: sql<string>`count(*) filter (where ${usageEvents.upstreamCostMicros} > ${usageEvents.chargedMicros})`,
        upstream: sql<string>`coalesce(sum(${usageEvents.upstreamCostMicros}), 0)`,
        charged: sql<string>`coalesce(sum(${usageEvents.chargedMicros}), 0)`,
        lossMicros: sql<string>`coalesce(sum(greatest(0, ${usageEvents.upstreamCostMicros} - ${usageEvents.chargedMicros})), 0)`,
        saved: sql<string>`coalesce(sum(${usageEvents.savedMicros}), 0)`,
        freeToolsUpstream: sql<string>`coalesce(sum(${usageEvents.upstreamCostMicros}) filter (where ${usageEvents.userId} = ${FREE_TOOLS_USER}), 0)`,
        inputTokens: sql<string>`coalesce(sum(${usageEvents.inputTokens}), 0)`,
        outputTokens: sql<string>`coalesce(sum(${usageEvents.outputTokens}), 0)`,
        cacheReadTokens: sql<string>`coalesce(sum(${usageEvents.cacheReadTokens}), 0)`,
        cacheWriteTokens: sql<string>`coalesce(sum(${usageEvents.cacheWriteTokens}), 0)`,
        billableUnits: sql<string>`coalesce(sum(${usageEvents.billableUnits}), 0)`,
      })
      .from(usageEvents)
      .where(where),
    db
      .select({
        count: sql<string>`count(*)`,
        kurus: sql<string>`coalesce(sum(${orders.amountKurus}), 0)`,
        credits: sql<string>`coalesce(sum(${orders.creditsMicros}), 0)`,
      })
      .from(orders)
      .where(orderWhere),
    db.select({ balance: sql<string>`coalesce(sum(${wallets.balanceMicros}), 0)` }).from(wallets),
  ]);

  const upstreamMicros = Number(usage?.upstream ?? 0);
  const chargedMicros = Number(usage?.charged ?? 0);
  const inputTokens = Number(usage?.inputTokens ?? 0);
  const outputTokens = Number(usage?.outputTokens ?? 0);
  const cacheReadTokens = Number(usage?.cacheReadTokens ?? 0);
  const cacheWriteTokens = Number(usage?.cacheWriteTokens ?? 0);

  return {
    requests: Number(usage?.requests ?? 0),
    failures: Number(usage?.failures ?? 0),
    cachedRequests: Number(usage?.cached ?? 0),
    freeToolsRequests: Number(usage?.freeTools ?? 0),
    lossRequests: Number(usage?.lossReqs ?? 0),
    upstreamMicros,
    chargedMicros,
    marginMicros: chargedMicros - upstreamMicros,
    marginPct: calcMarginPct(chargedMicros, upstreamMicros),
    lossMicros: Number(usage?.lossMicros ?? 0),
    savedMicros: Number(usage?.saved ?? 0),
    freeToolsUpstreamMicros: Number(usage?.freeToolsUpstream ?? 0),
    inputTokens,
    outputTokens,
    cacheReadTokens,
    cacheWriteTokens,
    totalTokens: inputTokens + outputTokens + cacheReadTokens + cacheWriteTokens,
    billableUnits: Number(usage?.billableUnits ?? 0),
    paidOrders: Number(paid?.count ?? 0),
    paidKurus: Number(paid?.kurus ?? 0),
    soldCreditsMicros: Number(paid?.credits ?? 0),
    outstandingBalancesMicros: Number(balances?.balance ?? 0),
  };
}

/** Profit, loss, token counts, and units grouped by connector. */
export async function pnlByConnector(db: Db, filter: PnlFilter): Promise<ConnectorPnlRow[]> {
  const rows = await db
    .select({
      connectorId: usageEvents.connectorId,
      requests: sql<string>`count(*)`,
      failures: sql<string>`count(*) filter (where ${usageEvents.status} >= 400)`,
      cached: sql<string>`count(*) filter (where ${usageEvents.cached})`,
      inputTokens: sql<string>`coalesce(sum(${usageEvents.inputTokens}), 0)`,
      outputTokens: sql<string>`coalesce(sum(${usageEvents.outputTokens}), 0)`,
      cacheReadTokens: sql<string>`coalesce(sum(${usageEvents.cacheReadTokens}), 0)`,
      cacheWriteTokens: sql<string>`coalesce(sum(${usageEvents.cacheWriteTokens}), 0)`,
      billableUnits: sql<string>`coalesce(sum(${usageEvents.billableUnits}), 0)`,
      upstream: sql<string>`coalesce(sum(${usageEvents.upstreamCostMicros}), 0)`,
      charged: sql<string>`coalesce(sum(${usageEvents.chargedMicros}), 0)`,
      lossMicros: sql<string>`coalesce(sum(greatest(0, ${usageEvents.upstreamCostMicros} - ${usageEvents.chargedMicros})), 0)`,
      saved: sql<string>`coalesce(sum(${usageEvents.savedMicros}), 0)`,
      avgMs: sql<string>`coalesce(round(avg(${usageEvents.durationMs})), 0)`,
    })
    .from(usageEvents)
    .where(usageWhere(filter))
    .groupBy(usageEvents.connectorId)
    .orderBy(sql`coalesce(sum(${usageEvents.upstreamCostMicros}), 0) desc`, usageEvents.connectorId);

  return rows.map((row) => {
    const upstreamMicros = Number(row.upstream);
    const chargedMicros = Number(row.charged);
    const inputTokens = Number(row.inputTokens);
    const outputTokens = Number(row.outputTokens);
    const cacheReadTokens = Number(row.cacheReadTokens);
    const cacheWriteTokens = Number(row.cacheWriteTokens);
    return {
      connectorId: row.connectorId,
      requests: Number(row.requests),
      failures: Number(row.failures),
      cachedRequests: Number(row.cached),
      inputTokens,
      outputTokens,
      cacheReadTokens,
      cacheWriteTokens,
      totalTokens: inputTokens + outputTokens + cacheReadTokens + cacheWriteTokens,
      billableUnits: Number(row.billableUnits),
      upstreamMicros,
      chargedMicros,
      marginMicros: chargedMicros - upstreamMicros,
      marginPct: calcMarginPct(chargedMicros, upstreamMicros),
      lossMicros: Number(row.lossMicros),
      savedMicros: Number(row.saved),
      avgDurationMs: Number(row.avgMs),
    };
  });
}

/** Token volume, cost, revenue, and margin grouped by AI model. */
export async function pnlByModel(db: Db, filter: PnlFilter): Promise<ModelPnlRow[]> {
  const base = usageWhere(filter);
  const modelOnly = or(
    isNotNull(usageEvents.model),
    sql`${usageEvents.inputTokens} + ${usageEvents.outputTokens} + ${usageEvents.cacheReadTokens} + ${usageEvents.cacheWriteTokens} > 0`,
  )!;
  const where = base ? and(base, modelOnly) : modelOnly;

  const rows = await db
    .select({
      connectorId: usageEvents.connectorId,
      model: sql<string>`coalesce(${usageEvents.model}, 'unknown')`,
      requests: sql<string>`count(*)`,
      failures: sql<string>`count(*) filter (where ${usageEvents.status} >= 400)`,
      inputTokens: sql<string>`coalesce(sum(${usageEvents.inputTokens}), 0)`,
      outputTokens: sql<string>`coalesce(sum(${usageEvents.outputTokens}), 0)`,
      cacheReadTokens: sql<string>`coalesce(sum(${usageEvents.cacheReadTokens}), 0)`,
      cacheWriteTokens: sql<string>`coalesce(sum(${usageEvents.cacheWriteTokens}), 0)`,
      upstream: sql<string>`coalesce(sum(${usageEvents.upstreamCostMicros}), 0)`,
      charged: sql<string>`coalesce(sum(${usageEvents.chargedMicros}), 0)`,
      avgMs: sql<string>`coalesce(round(avg(${usageEvents.durationMs})), 0)`,
    })
    .from(usageEvents)
    .where(where)
    .groupBy(usageEvents.connectorId, sql`coalesce(${usageEvents.model}, 'unknown')`)
    .orderBy(sql`coalesce(sum(${usageEvents.upstreamCostMicros}), 0) desc`, usageEvents.connectorId);

  return rows.map((row) => {
    const upstreamMicros = Number(row.upstream);
    const chargedMicros = Number(row.charged);
    const inputTokens = Number(row.inputTokens);
    const outputTokens = Number(row.outputTokens);
    const cacheReadTokens = Number(row.cacheReadTokens);
    const cacheWriteTokens = Number(row.cacheWriteTokens);
    return {
      connectorId: row.connectorId,
      model: row.model,
      requests: Number(row.requests),
      failures: Number(row.failures),
      inputTokens,
      outputTokens,
      cacheReadTokens,
      cacheWriteTokens,
      totalTokens: inputTokens + outputTokens + cacheReadTokens + cacheWriteTokens,
      upstreamMicros,
      chargedMicros,
      marginMicros: chargedMicros - upstreamMicros,
      marginPct: calcMarginPct(chargedMicros, upstreamMicros),
      avgDurationMs: Number(row.avgMs),
    };
  });
}

/** Profit/loss and token totals grouped by client application. */
export async function pnlByApp(db: Db, filter: PnlFilter): Promise<AppPnlRow[]> {
  const rows = await db
    .select({
      app: sql<string>`coalesce(nullif(trim(${usageEvents.app}), ''), 'OctopusOn')`,
      requests: sql<string>`count(*)`,
      failures: sql<string>`count(*) filter (where ${usageEvents.status} >= 400)`,
      totalTokens: sql<string>`coalesce(sum(${usageEvents.inputTokens} + ${usageEvents.outputTokens} + ${usageEvents.cacheReadTokens} + ${usageEvents.cacheWriteTokens}), 0)`,
      billableUnits: sql<string>`coalesce(sum(${usageEvents.billableUnits}), 0)`,
      upstream: sql<string>`coalesce(sum(${usageEvents.upstreamCostMicros}), 0)`,
      charged: sql<string>`coalesce(sum(${usageEvents.chargedMicros}), 0)`,
    })
    .from(usageEvents)
    .where(usageWhere(filter))
    .groupBy(sql`coalesce(nullif(trim(${usageEvents.app}), ''), 'OctopusOn')`)
    .orderBy(sql`coalesce(sum(${usageEvents.chargedMicros}), 0) desc`, sql`coalesce(sum(${usageEvents.upstreamCostMicros}), 0) desc`);

  return rows.map((row) => {
    const upstreamMicros = Number(row.upstream);
    const chargedMicros = Number(row.charged);
    return {
      app: row.app,
      requests: Number(row.requests),
      failures: Number(row.failures),
      totalTokens: Number(row.totalTokens),
      billableUnits: Number(row.billableUnits),
      upstreamMicros,
      chargedMicros,
      marginMicros: chargedMicros - upstreamMicros,
      marginPct: calcMarginPct(chargedMicros, upstreamMicros),
    };
  });
}

/** Daily P&L series (newest first) for charts and daily breakdowns. */
export async function pnlByDay(db: Db, filter: PnlFilter): Promise<DayPnlRow[]> {
  const rows = await db
    .select({
      day: sql<string>`to_char(${usageEvents.createdAt} at time zone 'UTC', 'YYYY-MM-DD')`,
      requests: sql<string>`count(*)`,
      failures: sql<string>`count(*) filter (where ${usageEvents.status} >= 400)`,
      totalTokens: sql<string>`coalesce(sum(${usageEvents.inputTokens} + ${usageEvents.outputTokens} + ${usageEvents.cacheReadTokens} + ${usageEvents.cacheWriteTokens}), 0)`,
      upstream: sql<string>`coalesce(sum(${usageEvents.upstreamCostMicros}), 0)`,
      charged: sql<string>`coalesce(sum(${usageEvents.chargedMicros}), 0)`,
      lossMicros: sql<string>`coalesce(sum(greatest(0, ${usageEvents.upstreamCostMicros} - ${usageEvents.chargedMicros})), 0)`,
    })
    .from(usageEvents)
    .where(usageWhere(filter))
    .groupBy(sql`1`)
    .orderBy(sql`1 desc`);

  return rows.map((row) => {
    const upstreamMicros = Number(row.upstream);
    const chargedMicros = Number(row.charged);
    return {
      day: row.day,
      requests: Number(row.requests),
      failures: Number(row.failures),
      totalTokens: Number(row.totalTokens),
      upstreamMicros,
      chargedMicros,
      marginMicros: chargedMicros - upstreamMicros,
      lossMicros: Number(row.lossMicros),
    };
  });
}

/** Top users by upstream cost / revenue in the selected period. */
export async function pnlByUser(db: Db, filter: PnlFilter, limit = 25): Promise<UserPnlRow[]> {
  const rows = await db
    .select({
      userId: usageEvents.userId,
      email: user.email,
      name: user.name,
      requests: sql<string>`count(*)`,
      totalTokens: sql<string>`coalesce(sum(${usageEvents.inputTokens} + ${usageEvents.outputTokens} + ${usageEvents.cacheReadTokens} + ${usageEvents.cacheWriteTokens}), 0)`,
      billableUnits: sql<string>`coalesce(sum(${usageEvents.billableUnits}), 0)`,
      upstream: sql<string>`coalesce(sum(${usageEvents.upstreamCostMicros}), 0)`,
      charged: sql<string>`coalesce(sum(${usageEvents.chargedMicros}), 0)`,
    })
    .from(usageEvents)
    .leftJoin(user, eq(user.id, usageEvents.userId))
    .where(usageWhere(filter))
    .groupBy(usageEvents.userId, user.email, user.name)
    .orderBy(sql`coalesce(sum(${usageEvents.upstreamCostMicros}), 0) desc`, sql`coalesce(sum(${usageEvents.chargedMicros}), 0) desc`)
    .limit(limit);

  return rows.map((row) => {
    const upstreamMicros = Number(row.upstream);
    const chargedMicros = Number(row.charged);
    return {
      userId: row.userId,
      email: row.email,
      name: row.name,
      requests: Number(row.requests),
      totalTokens: Number(row.totalTokens),
      billableUnits: Number(row.billableUnits),
      upstreamMicros,
      chargedMicros,
      marginMicros: chargedMicros - upstreamMicros,
      marginPct: calcMarginPct(chargedMicros, upstreamMicros),
    };
  });
}

/** Latest usage events with cost, charge, net margin, model, and token details. */
export async function recentPnlEvents(db: Db, filter: PnlFilter, limit = 50): Promise<RecentPnlEvent[]> {
  const rows = await db
    .select({
      id: usageEvents.id,
      createdAt: usageEvents.createdAt,
      userId: usageEvents.userId,
      email: user.email,
      connectorId: usageEvents.connectorId,
      model: usageEvents.model,
      app: usageEvents.app,
      route: usageEvents.route,
      status: usageEvents.status,
      cached: usageEvents.cached,
      inputTokens: usageEvents.inputTokens,
      outputTokens: usageEvents.outputTokens,
      cacheReadTokens: usageEvents.cacheReadTokens,
      cacheWriteTokens: usageEvents.cacheWriteTokens,
      billableUnits: usageEvents.billableUnits,
      upstreamCostMicros: usageEvents.upstreamCostMicros,
      chargedMicros: usageEvents.chargedMicros,
      durationMs: usageEvents.durationMs,
    })
    .from(usageEvents)
    .leftJoin(user, eq(user.id, usageEvents.userId))
    .where(usageWhere(filter))
    .orderBy(desc(usageEvents.createdAt), desc(usageEvents.id))
    .limit(limit);

  return rows.map((row) => ({
    ...row,
    marginMicros: row.chargedMicros - row.upstreamCostMicros,
  }));
}
