import { freeToolsSpentSince, getSettings, listConnectors, overview, pnlSummary, startOfUtcDay } from "@octopusseo/cloud-core";
import Link from "next/link";

import { formatCompactTokens } from "@/components/PnlPanels";
import { PageHead } from "@/components/Shell";
import { fill, getDictionary } from "@/i18n";
import { db } from "@/lib/db";
import { formatCredits, formatNumber, formatTry, formatUsd } from "@/lib/format";
import { STATUS_TONE } from "@/lib/tones";

export default async function AdminOverview() {
  const { t, locale, url } = await getDictionary();
  const since = new Date(Date.now() - 30 * 86_400_000);
  const [figures, pnl, settings, connectors, freeTools] = await Promise.all([
    overview(db(), since),
    pnlSummary(db(), { since }),
    getSettings(db()),
    listConnectors(db()),
    freeToolsSpentSince(db(), startOfUtcDay(Date.now())),
  ]);
  const unit = settings.creditUnitMicros;
  const netMicros = figures.chargedMicros - figures.upstreamMicros;
  const marginHint = pnl.marginPct === null
    ? undefined
    : `${t.admin.pnl.marginPct}: ${pnl.marginPct > 0 ? "+" : ""}${new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(pnl.marginPct)}%`;
  const stats: [string, string, string?, string?][] = [
    [t.admin.accounts, formatNumber(figures.accounts, locale)],
    [t.admin.balances, formatCredits(figures.balancesMicros, unit, locale), formatUsd(figures.balancesMicros, locale)],
    [t.admin.revenue, formatTry(figures.paidKurus, locale), `${formatNumber(figures.paidOrders, locale)} ${t.admin.ordersUnit}`],
    [t.admin.sold, formatCredits(figures.soldMicros, unit, locale), formatUsd(figures.soldMicros, locale)],
    [t.table.requests, formatNumber(figures.requests, locale)],
    [t.admin.charged, formatUsd(figures.chargedMicros, locale, 4)],
    [t.admin.upstream, formatUsd(figures.upstreamMicros, locale, 4)],
    [
      netMicros < 0 ? t.admin.pnl.netLoss : t.admin.pnl.netProfit,
      `${netMicros > 0 ? "+" : ""}${formatUsd(netMicros, locale, 4)}`,
      marginHint,
      netMicros > 0 ? "pnl-stat-profit" : netMicros < 0 ? "pnl-stat-loss" : undefined,
    ],
    [
      t.admin.pnl.tokensTotal,
      formatCompactTokens(pnl.totalTokens, locale),
      fill(t.admin.pnl.tokensHint, {
        input: formatCompactTokens(pnl.inputTokens, locale),
        output: formatCompactTokens(pnl.outputTokens, locale),
        cached: formatCompactTokens(pnl.cacheReadTokens + pnl.cacheWriteTokens, locale),
      }),
    ],
    [t.admin.openHolds, formatNumber(figures.openHolds, locale), formatCredits(figures.heldMicros, unit, locale)],
    // The website's free tools today (ADR 0088): what they cost us, against their budget.
    [
      t.admin.freeTools,
      settings.freeToolsEnabled || freeTools.calls > 0 ? formatUsd(freeTools.upstreamMicros, locale) : t.admin.freeToolsOff,
      fill(t.admin.freeToolsHint, {
        budget: formatUsd(settings.freeToolsDailyBudgetMicros, locale),
        calls: formatNumber(freeTools.calls, locale),
        cached: formatNumber(freeTools.cached, locale),
      }),
    ],
  ];
  return (
    <>
      <PageHead
        title={t.nav.overview}
        lead={t.admin.overviewLead}
        actions={
          <Link href={url("admin/reports")} className="oc-btn primary">
            {t.admin.pnl.openReport}
          </Link>
        }
      />
      <div className="oc-stats">
        {stats.map(([label, value, hint, extraClass]) => (
          <div key={label} className={`oc-stat ${extraClass ?? ""}`}>
            <div className="oc-stat-label">{label}</div>
            <div className="oc-stat-value">{value}</div>
            {hint ? <div className="oc-stat-hint">{hint}</div> : null}
          </div>
        ))}
      </div>
      <section className="oc-panel">
        <div className="oc-panel-head">
          <h2 className="oc-panel-title">{t.nav.connectors}</h2>
        </div>
        <div className="oc-chips">
          {connectors.map(({ connector, missingSecrets }) => (
            <Link key={connector.id} href={url("admin/connectors/[id]", { id: connector.id })} className="oc-chip">
              <span className={`oc-badge ${STATUS_TONE[connector.status]}`}>{t.admin.status[connector.status]}</span>
              {connector.name}
              {missingSecrets.length ? <span className="oc-badge warning">{t.admin.missingSecrets}</span> : null}
            </Link>
          ))}
        </div>
      </section>
    </>
  );
}
