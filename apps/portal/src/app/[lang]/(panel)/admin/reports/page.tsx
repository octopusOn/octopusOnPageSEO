import {
  cacheReport,
  getSettings,
  listConnectors,
  pnlByApp,
  pnlByConnector,
  pnlByDay,
  pnlByModel,
  pnlByUser,
  pnlSummary,
  recentPnlEvents,
} from "@octopusseo/cloud-core";
import Link from "next/link";

import { formatCompactTokens, MarginBadge, PnlBarChart, ProfitCell, TariffMatrix } from "@/components/PnlPanels";
import { PageHead } from "@/components/Shell";
import { fill, getDictionary } from "@/i18n";
import { db } from "@/lib/db";
import { formatCredits, formatNumber, formatTime, formatTry, formatUsd } from "@/lib/format";

const PERIODS = [
  { key: "1", days: 1 },
  { key: "7", days: 7 },
  { key: "30", days: 30 },
  { key: "90", days: 90 },
  { key: "all", days: null },
] as const;

type PeriodKey = (typeof PERIODS)[number]["key"];

function resolvePeriod(raw?: string): { key: PeriodKey; since: Date | null } {
  const match = PERIODS.find((p) => p.key === raw) ?? PERIODS[2];
  return {
    key: match.key,
    since: match.days === null ? null : new Date(Date.now() - match.days * 86_400_000),
  };
}

export default async function Reports({
  searchParams,
}: {
  searchParams: Promise<{ days?: string; connector?: string }>;
}) {
  const [{ t, locale, url }, params] = await Promise.all([getDictionary(), searchParams]);
  const period = resolvePeriod(params.days);
  const selectedConnector = params.connector?.trim() || "";
  const filter = { since: period.since, connectorId: selectedConnector || null };
  const cacheSince = period.since ?? new Date(0);

  const [summary, byConnector, byModel, byApp, byDay, byUser, recent, cache, connectors, settings] = await Promise.all([
    pnlSummary(db(), filter),
    pnlByConnector(db(), filter),
    pnlByModel(db(), filter),
    pnlByApp(db(), filter),
    pnlByDay(db(), filter),
    pnlByUser(db(), filter, 20),
    recentPnlEvents(db(), filter, 40),
    cacheReport(db(), cacheSince),
    listConnectors(db()),
    getSettings(db()),
  ]);

  const unit = settings.creditUnitMicros;
  const kept = new Map(cache.kept.map((row) => [row.connectorId, row]));
  const periodLabels: Record<PeriodKey, string> = {
    "1": t.admin.pnl.periodToday,
    "7": t.admin.pnl.period7,
    "30": t.admin.pnl.period30,
    "90": t.admin.pnl.period90,
    all: t.admin.pnl.periodAll,
  };

  // Connector chips include active/test connectors plus any connector seen in usage
  const chipIds = [...new Set([
    ...connectors.filter((c) => c.connector.status === "active" || c.connector.status === "test").map((c) => c.connector.id),
    ...byConnector.map((r) => r.connectorId),
  ])].sort();

  const avgCostPer1M = summary.totalTokens > 0 ? Math.round((summary.upstreamMicros / summary.totalTokens) * 1_000_000) : 0;
  const avgRevPer1M = summary.totalTokens > 0 ? Math.round((summary.chargedMicros / summary.totalTokens) * 1_000_000) : 0;
  const netToneClass = summary.marginMicros > 0 ? "pnl-stat-profit" : summary.marginMicros < 0 ? "pnl-stat-loss" : "";
  const markupPct = Math.round(settings.markup * 1000) / 10;

  return (
    <>
      <PageHead
        title={t.admin.pnl.title}
        lead={t.admin.pnl.lead}
        actions={
          <a
            className="oc-btn ghost"
            href={url("admin/reports/csv", {}, { days: period.key, connector: selectedConnector || undefined })}
          >
            {t.admin.pnl.exportCsv}
          </a>
        }
      />

      {/* Period & connector filters */}
      <div className="pnl-filters">
        <div className="oc-chips">
          {PERIODS.map((p) => (
            <Link
              key={p.key}
              href={url("admin/reports", {}, { days: p.key, connector: selectedConnector || undefined })}
              className={`oc-chip ${period.key === p.key ? "active" : ""}`}
            >
              {periodLabels[p.key]}
            </Link>
          ))}
        </div>
        {chipIds.length > 0 ? (
          <div className="oc-chips">
            <Link
              href={url("admin/reports", {}, { days: period.key })}
              className={`oc-chip ${!selectedConnector ? "active" : ""}`}
            >
              {t.admin.pnl.allConnectors}
            </Link>
            {chipIds.map((id) => (
              <Link
                key={id}
                href={url("admin/reports", {}, { days: period.key, connector: id })}
                className={`oc-chip ${selectedConnector === id ? "active" : ""}`}
              >
                {id}
              </Link>
            ))}
          </div>
        ) : null}
      </div>

      {/* Loss / unrecovered cost alert */}
      {summary.lossMicros > 0 ? (
        <div className={`oc-banner ${summary.marginMicros < 0 ? "critical" : "warning"}`}>
          {fill(t.admin.pnl.lossAlert, {
            count: formatNumber(summary.lossRequests, locale),
            loss: formatUsd(summary.lossMicros, locale, 4),
            freeTools: formatUsd(summary.freeToolsUpstreamMicros, locale, 4),
          })}
        </div>
      ) : null}

      {/* Core P&L & Token KPI cards */}
      <div className="oc-stats">
        <div className="oc-stat">
          <div className="oc-stat-label">{t.admin.charged}</div>
          <div className="oc-stat-value">{formatUsd(summary.chargedMicros, locale, 4)}</div>
          <div className="oc-stat-hint">
            {formatCredits(summary.chargedMicros, unit, locale)} {t.table.credits} · {formatNumber(summary.requests, locale)} {t.table.requests}
          </div>
        </div>

        <div className="oc-stat">
          <div className="oc-stat-label">{t.admin.upstream}</div>
          <div className="oc-stat-value">{formatUsd(summary.upstreamMicros, locale, 4)}</div>
          <div className="oc-stat-hint">
            {t.admin.pnl.failures}: {formatNumber(summary.failures, locale)}
            {summary.requests > 0 ? ` (${Math.round((summary.failures / summary.requests) * 100)}%)` : ""}
          </div>
        </div>

        <div className={`oc-stat ${netToneClass}`}>
          <div className="oc-stat-label">{summary.marginMicros < 0 ? t.admin.pnl.netLoss : t.admin.pnl.netProfit}</div>
          <div className="oc-stat-value">
            {summary.marginMicros > 0 ? "+" : ""}
            {formatUsd(summary.marginMicros, locale, 4)}
          </div>
          <div className="oc-stat-hint">
            {t.admin.pnl.marginPct}: <MarginBadge pct={summary.marginPct} locale={locale} />
          </div>
        </div>

        <div className={`oc-stat ${summary.lossMicros > 0 ? "pnl-stat-loss" : ""}`}>
          <div className="oc-stat-label">{t.admin.pnl.lossCost}</div>
          <div className="oc-stat-value">{formatUsd(summary.lossMicros, locale, 4)}</div>
          <div className="oc-stat-hint">
            {fill(t.admin.pnl.lossCostHint, {
              count: formatNumber(summary.lossRequests, locale),
              freeTools: formatUsd(summary.freeToolsUpstreamMicros, locale, 4),
            })}
          </div>
        </div>

        <div className="oc-stat">
          <div className="oc-stat-label">{t.admin.pnl.tokensTotal}</div>
          <div className="oc-stat-value" title={formatNumber(summary.totalTokens, locale)}>
            {formatCompactTokens(summary.totalTokens, locale)}
          </div>
          <div className="oc-stat-hint">
            {fill(t.admin.pnl.tokensHint, {
              input: formatCompactTokens(summary.inputTokens, locale),
              output: formatCompactTokens(summary.outputTokens, locale),
              cached: formatCompactTokens(summary.cacheReadTokens + summary.cacheWriteTokens, locale),
            })}
          </div>
          {summary.totalTokens > 0 ? (
            <div className="oc-stat-hint">
              {fill(t.admin.pnl.tokenAvgHint, {
                cost: formatUsd(avgCostPer1M, locale, 2),
                rev: formatUsd(avgRevPer1M, locale, 2),
              })}
            </div>
          ) : null}
        </div>

        <div className="oc-stat">
          <div className="oc-stat-label">{t.admin.pnl.mediaUnits}</div>
          <div className="oc-stat-value">{formatNumber(summary.billableUnits, locale)}</div>
          <div className="oc-stat-hint">{t.admin.pnl.mediaUnitsHint}</div>
        </div>

        <div className="oc-stat">
          <div className="oc-stat-label">{t.admin.cacheSaved}</div>
          <div className="oc-stat-value">{formatUsd(summary.savedMicros, locale, 4)}</div>
          <div className="oc-stat-hint">
            {t.admin.cacheHits}: {formatNumber(summary.cachedRequests, locale)}
            {summary.requests > 0 ? ` (${Math.round((summary.cachedRequests / summary.requests) * 100)}%)` : ""}
          </div>
        </div>

        <div className="oc-stat">
          <div className="oc-stat-label">{t.admin.pnl.cashFlow}</div>
          <div className="oc-stat-value">{formatTry(summary.paidKurus, locale)}</div>
          <div className="oc-stat-hint">
            {fill(t.admin.pnl.cashFlowHint, {
              sold: formatUsd(summary.soldCreditsMicros, locale, 2),
              liability: formatUsd(summary.outstandingBalancesMicros, locale, 2),
            })}
          </div>
        </div>
      </div>

      {/* Visual Daily Revenue / Cost / Profit-Loss Chart */}
      <section className="oc-panel">
        <div className="oc-panel-head">
          <h2 className="oc-panel-title">{t.admin.pnl.chartTitle}</h2>
          <div className="pnl-legend">
            <span className="pnl-legend-item"><span className="pnl-swatch rev" />{t.admin.pnl.chartRevenue}</span>
            <span className="pnl-legend-item"><span className="pnl-swatch cost" />{t.admin.pnl.chartCost}</span>
            <span className="pnl-legend-item"><span className="pnl-swatch profit" />{t.admin.pnl.chartProfit}</span>
            <span className="pnl-legend-item"><span className="pnl-swatch loss" />{t.admin.pnl.chartLoss}</span>
          </div>
        </div>
        <PnlBarChart days={byDay} t={t} locale={locale} />
      </section>

      {/* Per-Model Token Economics & P&L */}
      <section className="oc-panel">
        <div className="oc-panel-head">
          <h2 className="oc-panel-title">{t.admin.pnl.byModelTitle}</h2>
        </div>
        {byModel.length === 0 ? (
          <p className="muted small">{t.admin.pnl.byModelEmpty}</p>
        ) : (
          <div className="oc-table-wrap">
            <table className="oc-table">
              <thead>
                <tr>
                  <th>{t.admin.pnl.model}</th>
                  <th>{t.table.source}</th>
                  <th className="num">{t.table.requests}</th>
                  <th className="num">{t.admin.pnl.inputTokens}</th>
                  <th className="num">{t.admin.pnl.outputTokens}</th>
                  <th className="num">{t.admin.pnl.cacheTokens}</th>
                  <th className="num">{t.admin.upstream}</th>
                  <th className="num">{t.admin.charged}</th>
                  <th className="num">{t.admin.margin}</th>
                  <th className="num">{t.admin.pnl.marginCol}</th>
                </tr>
              </thead>
              <tbody>
                {byModel.map((row) => (
                  <tr key={`${row.connectorId}:${row.model}`}>
                    <td className="mono">{row.model}</td>
                    <td>{row.connectorId}</td>
                    <td className="num">{formatNumber(row.requests, locale)}</td>
                    <td className="num mono" title={formatNumber(row.inputTokens, locale)}>
                      {formatCompactTokens(row.inputTokens, locale)}
                    </td>
                    <td className="num mono" title={formatNumber(row.outputTokens, locale)}>
                      {formatCompactTokens(row.outputTokens, locale)}
                    </td>
                    <td className="num mono muted" title={formatNumber(row.cacheReadTokens + row.cacheWriteTokens, locale)}>
                      {formatCompactTokens(row.cacheReadTokens + row.cacheWriteTokens, locale)}
                    </td>
                    <td className="num mono">{formatUsd(row.upstreamMicros, locale, 4)}</td>
                    <td className="num mono">{formatUsd(row.chargedMicros, locale, 4)}</td>
                    <td className="num mono"><ProfitCell micros={row.marginMicros} locale={locale} /></td>
                    <td className="num"><MarginBadge pct={row.marginPct} locale={locale} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Per-Provider P&L */}
      <section className="oc-panel">
        <div className="oc-panel-head">
          <h2 className="oc-panel-title">{t.admin.pnl.byConnectorTitle}</h2>
        </div>
        {byConnector.length === 0 ? (
          <p className="muted small">{t.admin.pnl.empty}</p>
        ) : (
          <div className="oc-table-wrap">
            <table className="oc-table">
              <thead>
                <tr>
                  <th>{t.table.source}</th>
                  <th className="num">{t.table.requests}</th>
                  <th className="num">{t.admin.pnl.failures}</th>
                  <th className="num">{t.admin.pnl.tokensTotal}</th>
                  <th className="num">{t.admin.pnl.units}</th>
                  <th className="num">{t.admin.upstream}</th>
                  <th className="num">{t.admin.charged}</th>
                  <th className="num">{t.admin.margin}</th>
                  <th className="num">{t.admin.pnl.marginCol}</th>
                  <th className="num">{t.admin.pnl.avgMs}</th>
                </tr>
              </thead>
              <tbody>
                {byConnector.map((row) => (
                  <tr key={row.connectorId}>
                    <td>
                      <Link href={url("admin/connectors/[id]", { id: row.connectorId })}>{row.connectorId}</Link>
                    </td>
                    <td className="num">{formatNumber(row.requests, locale)}</td>
                    <td className="num muted">{formatNumber(row.failures, locale)}</td>
                    <td className="num mono" title={formatNumber(row.totalTokens, locale)}>
                      {row.totalTokens > 0 ? formatCompactTokens(row.totalTokens, locale) : "—"}
                    </td>
                    <td className="num mono muted">{row.billableUnits > 0 ? formatNumber(row.billableUnits, locale) : "—"}</td>
                    <td className="num mono">{formatUsd(row.upstreamMicros, locale, 4)}</td>
                    <td className="num mono">{formatUsd(row.chargedMicros, locale, 4)}</td>
                    <td className="num mono"><ProfitCell micros={row.marginMicros} locale={locale} /></td>
                    <td className="num"><MarginBadge pct={row.marginPct} locale={locale} /></td>
                    <td className="num muted mono">{formatNumber(row.avgDurationMs, locale)} ms</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* By App & Top Users side-by-side */}
      <div className="pnl-grid-two">
        <section className="oc-panel">
          <div className="oc-panel-head">
            <h2 className="oc-panel-title">{t.admin.pnl.byAppTitle}</h2>
          </div>
          {byApp.length === 0 ? (
            <p className="muted small">{t.admin.pnl.empty}</p>
          ) : (
            <div className="oc-table-wrap">
              <table className="oc-table">
                <thead>
                  <tr>
                    <th>{t.table.app}</th>
                    <th className="num">{t.table.requests}</th>
                    <th className="num">{t.admin.pnl.tokensTotal}</th>
                    <th className="num">{t.admin.upstream}</th>
                    <th className="num">{t.admin.charged}</th>
                    <th className="num">{t.admin.margin}</th>
                  </tr>
                </thead>
                <tbody>
                  {byApp.map((row) => (
                    <tr key={row.app}>
                      <td>{row.app}</td>
                      <td className="num">{formatNumber(row.requests, locale)}</td>
                      <td className="num mono muted">
                        {row.totalTokens > 0 ? formatCompactTokens(row.totalTokens, locale) : "—"}
                      </td>
                      <td className="num mono">{formatUsd(row.upstreamMicros, locale, 4)}</td>
                      <td className="num mono">{formatUsd(row.chargedMicros, locale, 4)}</td>
                      <td className="num mono"><ProfitCell micros={row.marginMicros} locale={locale} /></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>

        <section className="oc-panel">
          <div className="oc-panel-head">
            <h2 className="oc-panel-title">{t.admin.pnl.byUserTitle}</h2>
          </div>
          {byUser.length === 0 ? (
            <p className="muted small">{t.admin.pnl.empty}</p>
          ) : (
            <div className="oc-table-wrap">
              <table className="oc-table">
                <thead>
                  <tr>
                    <th>{t.admin.pnl.user}</th>
                    <th className="num">{t.table.requests}</th>
                    <th className="num">{t.admin.upstream}</th>
                    <th className="num">{t.admin.charged}</th>
                    <th className="num">{t.admin.margin}</th>
                  </tr>
                </thead>
                <tbody>
                  {byUser.map((row) => (
                    <tr key={row.userId}>
                      <td>
                        {row.email ? (
                          <Link href={url("admin/users/[id]", { id: row.userId })}>{row.email}</Link>
                        ) : (
                          <span className="mono muted">{row.userId}</span>
                        )}
                      </td>
                      <td className="num">{formatNumber(row.requests, locale)}</td>
                      <td className="num mono">{formatUsd(row.upstreamMicros, locale, 4)}</td>
                      <td className="num mono">{formatUsd(row.chargedMicros, locale, 4)}</td>
                      <td className="num mono"><ProfitCell micros={row.marginMicros} locale={locale} /></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>
      </div>

      {/* Live AI & Media Tariff Unit Economics Matrix */}
      <section className="oc-panel">
        <div className="oc-panel-head">
          <h2 className="oc-panel-title">{t.admin.pnl.tariffTitle}</h2>
          <span className="muted small">{fill(t.admin.pnl.tariffLead, { markup: String(markupPct) })}</span>
        </div>
        <TariffMatrix
          connectors={connectors}
          defaultMarkup={settings.markup}
          creditUnitMicros={unit}
          t={t}
          locale={locale}
        />
      </section>

      {/* Shared Cache Savings */}
      <section className="oc-panel">
        <div className="oc-panel-head">
          <h2 className="oc-panel-title">{t.admin.cacheTitle}</h2>
          <span className={`oc-badge ${settings.cacheEnabled ? "good" : "warning"}`}>
            {settings.cacheEnabled ? t.admin.settingsOn : t.admin.settingsOff} ·{" "}
            {t.admin.cacheDiscount.replace("{pct}", String(settings.cacheDiscountPct))}
          </span>
        </div>
        {cache.connectors.length === 0 ? (
          <p className="muted small">{t.admin.pnl.empty}</p>
        ) : (
          <div className="oc-table-wrap">
            <table className="oc-table">
              <thead>
                <tr>
                  <th>{t.table.source}</th>
                  <th className="num">{t.table.requests}</th>
                  <th className="num">{t.admin.cacheHits}</th>
                  <th className="num">{t.admin.cacheSaved}</th>
                  <th className="num">{t.admin.cacheRevenue}</th>
                  <th className="num">{t.admin.cacheKept}</th>
                </tr>
              </thead>
              <tbody>
                {cache.connectors.map((row) => (
                  <tr key={row.connectorId}>
                    <td>{row.connectorId}</td>
                    <td className="num">{formatNumber(row.requests, locale)}</td>
                    <td className="num">
                      {formatNumber(row.hits, locale)}
                      {row.requests > 0 ? (
                        <span className="muted"> ({formatNumber(Math.round((row.hits / row.requests) * 100), locale)}%)</span>
                      ) : null}
                    </td>
                    <td className="num">{formatUsd(row.savedMicros, locale, 4)}</td>
                    <td className="num">{formatUsd(row.chargedOnHitsMicros, locale, 4)}</td>
                    <td className="num">
                      {formatNumber(kept.get(row.connectorId)?.entries ?? 0, locale)}
                      <span className="muted"> · {formatNumber(Math.round((kept.get(row.connectorId)?.bytes ?? 0) / 1_048_576), locale)} MB</span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Recent Live Cost Feed */}
      <section className="oc-panel">
        <div className="oc-panel-head">
          <h2 className="oc-panel-title">{t.admin.pnl.recentTitle}</h2>
        </div>
        {recent.length === 0 ? (
          <p className="muted small">{t.admin.pnl.empty}</p>
        ) : (
          <div className="oc-table-wrap">
            <table className="oc-table">
              <thead>
                <tr>
                  <th>{t.table.time}</th>
                  <th>{t.table.source}</th>
                  <th>{t.admin.pnl.model}</th>
                  <th>{t.table.app}</th>
                  <th className="num">{t.admin.pnl.tokensTotal}</th>
                  <th className="num">{t.admin.upstream}</th>
                  <th className="num">{t.admin.charged}</th>
                  <th className="num">{t.admin.margin}</th>
                  <th>{t.table.status}</th>
                </tr>
              </thead>
              <tbody>
                {recent.map((row) => {
                  const tok = row.inputTokens + row.outputTokens + row.cacheReadTokens + row.cacheWriteTokens;
                  return (
                    <tr key={row.id}>
                      <td className="mono">{formatTime(row.createdAt)}</td>
                      <td>{row.connectorId}</td>
                      <td className="mono muted">{row.model ?? (row.billableUnits > 0 ? `${formatNumber(row.billableUnits, locale)} u` : "—")}</td>
                      <td className="muted">{row.app ?? "—"}</td>
                      <td className="num mono" title={tok > 0 ? `in:${row.inputTokens} out:${row.outputTokens} cache:${row.cacheReadTokens + row.cacheWriteTokens}` : undefined}>
                        {tok > 0 ? formatCompactTokens(tok, locale) : "—"}
                      </td>
                      <td className="num mono">{formatUsd(row.upstreamCostMicros, locale, 5)}</td>
                      <td className="num mono">{formatUsd(row.chargedMicros, locale, 5)}</td>
                      <td className="num mono"><ProfitCell micros={row.marginMicros} locale={locale} digits={5} /></td>
                      <td>
                        <span className={`oc-badge ${row.status < 300 ? "good" : row.status < 500 ? "warning" : "critical"}`}>
                          {row.status}
                        </span>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Daily Breakdown Table */}
      <section className="oc-panel">
        <div className="oc-panel-head">
          <h2 className="oc-panel-title">{t.admin.day}</h2>
        </div>
        {byDay.length === 0 ? (
          <p className="muted small">{t.admin.pnl.empty}</p>
        ) : (
          <div className="oc-table-wrap">
            <table className="oc-table">
              <thead>
                <tr>
                  <th>{t.admin.day}</th>
                  <th className="num">{t.table.requests}</th>
                  <th className="num">{t.admin.pnl.tokensTotal}</th>
                  <th className="num">{t.admin.upstream}</th>
                  <th className="num">{t.admin.charged}</th>
                  <th className="num">{t.admin.margin}</th>
                  <th className="num">{t.admin.pnl.lossCost}</th>
                </tr>
              </thead>
              <tbody>
                {byDay.map((row) => (
                  <tr key={row.day}>
                    <td className="mono">{row.day}</td>
                    <td className="num">{formatNumber(row.requests, locale)}</td>
                    <td className="num mono muted">
                      {row.totalTokens > 0 ? formatCompactTokens(row.totalTokens, locale) : "—"}
                    </td>
                    <td className="num mono">{formatUsd(row.upstreamMicros, locale, 4)}</td>
                    <td className="num mono">{formatUsd(row.chargedMicros, locale, 4)}</td>
                    <td className="num mono"><ProfitCell micros={row.marginMicros} locale={locale} /></td>
                    <td className="num mono">{row.lossMicros > 0 ? <span className="pnl-loss">{formatUsd(row.lossMicros, locale, 4)}</span> : <span className="muted">—</span>}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </>
  );
}
