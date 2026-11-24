// Per-application daily/monthly credit spending caps and custom low-balance warnings.
// Shared between api.octopuson.com (enforced before hold & surfaced on /v1/me)
// and my.octopuson.com (configured by the user in the portal).

import { and, asc, eq, gte, or, sql } from "drizzle-orm";

import type { Db } from "./db/client.ts";
import { appBudgets, usageEvents } from "./db/schema.ts";
import { startOfUtcDay } from "./freetools.ts";
import { microsToCredits } from "./money.ts";

export interface AppBudgetRecord {
  userId: string;
  app: string;
  dailyLimitMicros: number | null;
  monthlyLimitMicros: number | null;
  lowBalanceThresholdMicros: number | null;
  updatedAt: Date;
}

export interface AppBudgetInput {
  app: string;
  dailyLimitMicros?: number | null;
  monthlyLimitMicros?: number | null;
  lowBalanceThresholdMicros?: number | null;
}

export interface AppSpendSnapshot {
  app: string;
  todayMicros: number;
  monthMicros: number;
}

export interface AppBudgetCheckResult {
  allowed: boolean;
  app: string;
  period?: "daily" | "monthly";
  limitMicros?: number;
  spentMicros?: number;
}

export interface AppBudgetStatusItem {
  app: string;
  daily_limit_credits: number | null;
  monthly_limit_credits: number | null;
  spent_today_credits: number;
  spent_month_credits: number;
  daily_ratio: number | null;
  monthly_ratio: number | null;
  near_limit: boolean;
  exceeded: boolean;
  low_balance_threshold_credits: number | null;
}

export interface UserBudgetWarning {
  kind: "low_balance" | "daily_near_limit" | "daily_exceeded" | "monthly_near_limit" | "monthly_exceeded";
  severity: "warning" | "critical";
  app?: string;
  message: string;
}

export interface UserBudgetStatusSummary {
  lowBalance: boolean;
  lowBalanceThresholdMicros: number;
  lowBalanceThresholdCredits: number;
  appBudgets: AppBudgetStatusItem[];
  currentAppBudget: AppBudgetStatusItem | null;
  warnings: UserBudgetWarning[];
}

/** First instant of the UTC calendar month containing `nowMs`. */
export function startOfUtcMonth(nowMs: number = Date.now()): Date {
  const d = new Date(nowMs);
  return new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), 1, 0, 0, 0, 0));
}

/**
 * Normalizes a header like `OctoAgentBrowser/1.0.0 macOS` or `OctoPDF/2.1` to its
 * canonical application key (`OctoAgentBrowser`, `OctoPDF`), or `*` for account-wide settings.
 */
export function normalizeAppBudgetKey(raw: string | null | undefined): string {
  const trimmed = String(raw ?? "").trim();
  if (!trimmed) return "OctopusOn";
  if (trimmed === "*") return "*";
  const head = trimmed.split(/[\/\s(]/, 1)[0]?.replace(/[^\w.-]/g, "").slice(0, 48);
  return head || "OctopusOn";
}

function cleanNullableMicros(value: number | null | undefined): number | null {
  if (value === null || value === undefined) return null;
  if (!Number.isFinite(value) || value < 0) {
    throw new RangeError(`invalid limit micros: ${value}`);
  }
  return Math.round(value);
}

/** Lists all configured per-app budgets for a user. */
export async function listAppBudgets(db: Db, userId: string): Promise<AppBudgetRecord[]> {
  return db
    .select()
    .from(appBudgets)
    .where(eq(appBudgets.userId, userId))
    .orderBy(asc(appBudgets.app));
}

/** Creates or updates a per-app daily/monthly spending limit or low-balance threshold. */
export async function upsertAppBudget(db: Db, userId: string, input: AppBudgetInput): Promise<AppBudgetRecord> {
  const appKey = normalizeAppBudgetKey(input.app);
  const daily = cleanNullableMicros(input.dailyLimitMicros);
  const monthly = cleanNullableMicros(input.monthlyLimitMicros);
  const low = cleanNullableMicros(input.lowBalanceThresholdMicros);
  const now = new Date();

  const [saved] = await db
    .insert(appBudgets)
    .values({
      userId,
      app: appKey,
      dailyLimitMicros: daily,
      monthlyLimitMicros: monthly,
      lowBalanceThresholdMicros: low,
      updatedAt: now,
    })
    .onConflictDoUpdate({
      target: [appBudgets.userId, appBudgets.app],
      set: {
        dailyLimitMicros: daily,
        monthlyLimitMicros: monthly,
        lowBalanceThresholdMicros: low,
        updatedAt: now,
      },
    })
    .returning();
  return saved!;
}

/** Removes a per-app budget rule. */
export async function deleteAppBudget(db: Db, userId: string, rawApp: string): Promise<boolean> {
  const appKey = normalizeAppBudgetKey(rawApp);
  const rows = await db
    .delete(appBudgets)
    .where(and(eq(appBudgets.userId, userId), eq(appBudgets.app, appKey)))
    .returning({ app: appBudgets.app });
  return rows.length > 0;
}

/** Charged micro-dollars for a normalized app key (matches exact name or `App/ver ...` prefix). */
export async function appSpendSince(db: Db, userId: string, appKey: string, since: Date): Promise<number> {
  if (appKey === "*") {
    const [row] = await db
      .select({ total: sql<string>`coalesce(sum(${usageEvents.chargedMicros}), 0)` })
      .from(usageEvents)
      .where(and(eq(usageEvents.userId, userId), gte(usageEvents.createdAt, since)));
    return Number(row?.total ?? 0);
  }
  const slashPrefix = `${appKey}/%`;
  const spacePrefix = `${appKey} %`;
  const [row] = await db
    .select({ total: sql<string>`coalesce(sum(${usageEvents.chargedMicros}), 0)` })
    .from(usageEvents)
    .where(
      and(
        eq(usageEvents.userId, userId),
        gte(usageEvents.createdAt, since),
        or(
          eq(usageEvents.app, appKey),
          sql`${usageEvents.app} LIKE ${slashPrefix}`,
          sql`${usageEvents.app} LIKE ${spacePrefix}`,
        ),
      ),
    );
  return Number(row?.total ?? 0);
}

/** Today's (UTC) and this month's (UTC) spend for a specific normalized app key. */
export async function appSpendSummary(db: Db, userId: string, rawApp: string | null | undefined, nowMs = Date.now()): Promise<AppSpendSnapshot> {
  const appKey = normalizeAppBudgetKey(rawApp);
  const [todayMicros, monthMicros] = await Promise.all([
    appSpendSince(db, userId, appKey, startOfUtcDay(nowMs)),
    appSpendSince(db, userId, appKey, startOfUtcMonth(nowMs)),
  ]);
  return { app: appKey, todayMicros, monthMicros };
}

/**
 * Checks whether a pending charge (`holdMicros`) is permitted under the user's per-app daily/monthly limits.
 * Checks the specific normalized app first, then optional `*` wildcard cap.
 */
export async function checkAppBudget(
  db: Db,
  userId: string,
  rawApp: string | null | undefined,
  holdMicros: number,
  nowMs = Date.now(),
): Promise<AppBudgetCheckResult> {
  const appKey = normalizeAppBudgetKey(rawApp);
  const rows = await db
    .select()
    .from(appBudgets)
    .where(and(eq(appBudgets.userId, userId), or(eq(appBudgets.app, appKey), eq(appBudgets.app, "*"))));
  if (rows.length === 0) return { allowed: true, app: appKey };

  const ordered = [
    ...rows.filter((r) => r.app === appKey),
    ...rows.filter((r) => r.app === "*"),
  ];

  for (const rule of ordered) {
    if (rule.dailyLimitMicros !== null && rule.dailyLimitMicros >= 0) {
      const todaySpent = await appSpendSince(db, userId, rule.app, startOfUtcDay(nowMs));
      if (todaySpent + holdMicros > rule.dailyLimitMicros) {
        return {
          allowed: false,
          app: rule.app === "*" ? appKey : rule.app,
          period: "daily",
          limitMicros: rule.dailyLimitMicros,
          spentMicros: todaySpent,
        };
      }
    }
    if (rule.monthlyLimitMicros !== null && rule.monthlyLimitMicros >= 0) {
      const monthSpent = await appSpendSince(db, userId, rule.app, startOfUtcMonth(nowMs));
      if (monthSpent + holdMicros > rule.monthlyLimitMicros) {
        return {
          allowed: false,
          app: rule.app === "*" ? appKey : rule.app,
          period: "monthly",
          limitMicros: rule.monthlyLimitMicros,
          spentMicros: monthSpent,
        };
      }
    }
  }
  return { allowed: true, app: appKey };
}

/**
 * Builds the live budget & low-balance status summary returned by `/v1/me` and the portal
 * so every desktop/web app displays its own live spend, limits, and warnings in-app.
 */
export async function buildUserBudgetStatus(
  db: Db,
  userId: string,
  rawApp: string | null | undefined,
  availableMicros: number,
  defaultLowBalanceMicros: number,
  unitMicros: number,
  nowMs = Date.now(),
): Promise<UserBudgetStatusSummary> {
  const unit = Math.max(1, unitMicros);
  const budgets = await listAppBudgets(db, userId);
  const currentAppKey = rawApp ? normalizeAppBudgetKey(rawApp) : null;

  const wildcard = budgets.find((b) => b.app === "*");
  const currentRule = currentAppKey ? budgets.find((b) => b.app === currentAppKey) : undefined;
  const effectiveLowMicros =
    currentRule?.lowBalanceThresholdMicros ?? wildcard?.lowBalanceThresholdMicros ?? defaultLowBalanceMicros;

  const lowBalance = availableMicros < effectiveLowMicros;
  const lowBalanceThresholdCredits = microsToCredits(effectiveLowMicros, unit);

  const items: AppBudgetStatusItem[] = await Promise.all(
    budgets.map(async (b) => {
      const spend = await appSpendSummary(db, userId, b.app, nowMs);
      const dailyRatio =
        b.dailyLimitMicros && b.dailyLimitMicros > 0
          ? Math.min(9.99, Number((spend.todayMicros / b.dailyLimitMicros).toFixed(3)))
          : null;
      const monthlyRatio =
        b.monthlyLimitMicros && b.monthlyLimitMicros > 0
          ? Math.min(9.99, Number((spend.monthMicros / b.monthlyLimitMicros).toFixed(3)))
          : null;
      const exceeded =
        (b.dailyLimitMicros !== null && spend.todayMicros >= b.dailyLimitMicros) ||
        (b.monthlyLimitMicros !== null && spend.monthMicros >= b.monthlyLimitMicros);
      const nearLimit =
        !exceeded &&
        ((dailyRatio !== null && dailyRatio >= 0.8) || (monthlyRatio !== null && monthlyRatio >= 0.8));

      return {
        app: b.app,
        daily_limit_credits: b.dailyLimitMicros !== null ? microsToCredits(b.dailyLimitMicros, unit) : null,
        monthly_limit_credits: b.monthlyLimitMicros !== null ? microsToCredits(b.monthlyLimitMicros, unit) : null,
        spent_today_credits: microsToCredits(spend.todayMicros, unit),
        spent_month_credits: microsToCredits(spend.monthMicros, unit),
        daily_ratio: dailyRatio,
        monthly_ratio: monthlyRatio,
        near_limit: nearLimit,
        exceeded,
        low_balance_threshold_credits:
          b.lowBalanceThresholdMicros !== null ? microsToCredits(b.lowBalanceThresholdMicros, unit) : null,
      };
    }),
  );

  let currentAppBudget: AppBudgetStatusItem | null = null;
  if (currentAppKey) {
    const matched = items.find((i) => i.app === currentAppKey);
    if (matched) {
      currentAppBudget = matched;
    } else {
      const spend = await appSpendSummary(db, userId, currentAppKey, nowMs);
      currentAppBudget = {
        app: currentAppKey,
        daily_limit_credits: wildcard?.dailyLimitMicros != null ? microsToCredits(wildcard.dailyLimitMicros, unit) : null,
        monthly_limit_credits: wildcard?.monthlyLimitMicros != null ? microsToCredits(wildcard.monthlyLimitMicros, unit) : null,
        spent_today_credits: microsToCredits(spend.todayMicros, unit),
        spent_month_credits: microsToCredits(spend.monthMicros, unit),
        daily_ratio:
          wildcard?.dailyLimitMicros && wildcard.dailyLimitMicros > 0
            ? Math.min(9.99, Number((spend.todayMicros / wildcard.dailyLimitMicros).toFixed(3)))
            : null,
        monthly_ratio:
          wildcard?.monthlyLimitMicros && wildcard.monthlyLimitMicros > 0
            ? Math.min(9.99, Number((spend.monthMicros / wildcard.monthlyLimitMicros).toFixed(3)))
            : null,
        near_limit: false,
        exceeded: false,
        low_balance_threshold_credits: lowBalanceThresholdCredits,
      };
      currentAppBudget.exceeded =
        (currentAppBudget.daily_ratio !== null && currentAppBudget.daily_ratio >= 1) ||
        (currentAppBudget.monthly_ratio !== null && currentAppBudget.monthly_ratio >= 1);
      currentAppBudget.near_limit =
        !currentAppBudget.exceeded &&
        ((currentAppBudget.daily_ratio !== null && currentAppBudget.daily_ratio >= 0.8) ||
          (currentAppBudget.monthly_ratio !== null && currentAppBudget.monthly_ratio >= 0.8));
    }
  }

  const warnings: UserBudgetWarning[] = [];
  if (lowBalance) {
    warnings.push({
      kind: "low_balance",
      severity: availableMicros <= 0 ? "critical" : "warning",
      message:
        availableMicros <= 0
          ? "OctopusOn krediniz tükendi. my.octopuson.com üzerinden kredi yükleyebilir veya kendi anahtarınızı/yerel modelleri kullanabilirsiniz."
          : `Bakiyeniz düşük (${microsToCredits(availableMicros, unit)} kredi kaldı, uyarı eşiği ${lowBalanceThresholdCredits} kredi).`,
    });
  }
  if (currentAppBudget) {
    if (currentAppBudget.daily_limit_credits !== null && currentAppBudget.daily_ratio !== null) {
      if (currentAppBudget.daily_ratio >= 1) {
        warnings.push({
          kind: "daily_exceeded",
          severity: "critical",
          app: currentAppBudget.app,
          message: `${currentAppBudget.app} günlük kredi limitine ulaştı (${currentAppBudget.spent_today_credits} / ${currentAppBudget.daily_limit_credits} kredi).`,
        });
      } else if (currentAppBudget.daily_ratio >= 0.8) {
        warnings.push({
          kind: "daily_near_limit",
          severity: "warning",
          app: currentAppBudget.app,
          message: `${currentAppBudget.app} günlük limitinin %${Math.round(currentAppBudget.daily_ratio * 100)} kadarına ulaştı.`,
        });
      }
    }
    if (currentAppBudget.monthly_limit_credits !== null && currentAppBudget.monthly_ratio !== null) {
      if (currentAppBudget.monthly_ratio >= 1) {
        warnings.push({
          kind: "monthly_exceeded",
          severity: "critical",
          app: currentAppBudget.app,
          message: `${currentAppBudget.app} aylık kredi limitine ulaştı (${currentAppBudget.spent_month_credits} / ${currentAppBudget.monthly_limit_credits} kredi).`,
        });
      } else if (currentAppBudget.monthly_ratio >= 0.8) {
        warnings.push({
          kind: "monthly_near_limit",
          severity: "warning",
          app: currentAppBudget.app,
          message: `${currentAppBudget.app} aylık limitinin %${Math.round(currentAppBudget.monthly_ratio * 100)} kadarına ulaştı.`,
        });
      }
    }
  }

  return {
    lowBalance,
    lowBalanceThresholdMicros: effectiveLowMicros,
    lowBalanceThresholdCredits,
    appBudgets: items,
    currentAppBudget,
    warnings,
  };
}
