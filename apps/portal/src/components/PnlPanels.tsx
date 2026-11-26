// Modular visual components for the Admin Token Cost & Profit/Loss dashboard.

import type { ConnectorRecord, DayPnlRow } from "@octopusseo/cloud-core";

import type { Dictionary, Locale } from "@/i18n";
import { formatCredits, formatNumber, formatUsd } from "@/lib/format";

/** Formats large token counts compactly (`1.42M`, `28.5K`) while keeping exact counts available for tooltips. */
export function formatCompactTokens(tokens: number, locale: Locale): string {
  if (tokens >= 1_000_000) {
    return `${new Intl.NumberFormat(locale, { maximumFractionDigits: 2 }).format(tokens / 1_000_000)}M`;
  }
  if (tokens >= 10_000) {
    return `${new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(tokens / 1_000)}K`;
  }
  return formatNumber(tokens, locale);
}

/** Signed USD cell colored green for profit, red for loss, muted for breakeven. */
export function ProfitCell({ micros, locale, digits = 4 }: { micros: number; locale: Locale; digits?: number }) {
  const cls = micros > 0 ? "pnl-profit" : micros < 0 ? "pnl-loss" : "muted";
  const prefix = micros > 0 ? "+" : "";
  return <span className={cls}>{prefix}{formatUsd(micros, locale, digits)}</span>;
}

/** Gross margin percentage badge (`+25.9%` good, `-100%` critical). */
export function MarginBadge({ pct, locale }: { pct: number | null; locale: Locale }) {
  if (pct === null) return <span className="muted">—</span>;
  const rounded = new Intl.NumberFormat(locale, { maximumFractionDigits: 1, minimumFractionDigits: 1 }).format(pct);
  const tone = pct > 0 ? "good" : pct < 0 ? "critical" : "muted";
  const prefix = pct > 0 ? "+" : "";
  return <span className={`oc-badge ${tone}`}>{prefix}{rounded}%</span>;
}

/** Pure server-rendered daily Revenue vs Cost vs Net Profit/Loss bar chart. */
export function PnlBarChart({ days, t, locale }: { days: DayPnlRow[]; t: Dictionary; locale: Locale }) {
  const ordered = [...days].reverse().slice(-31);
  if (ordered.length === 0) {
    return <p className="muted small">{t.admin.pnl.chartEmpty}</p>;
  }
  const peak = Math.max(
    1,
    ...ordered.map((d) => Math.max(d.chargedMicros, d.upstreamMicros, Math.abs(d.marginMicros))),
  );

  const heightPct = (value: number) => (value <= 0 ? 0 : Math.max(4, Math.round((value / peak) * 100)));

  return (
    <div className="pnl-chart-wrap">
      <div className="pnl-chart" role="img" aria-label={t.admin.pnl.chartTitle}>
        {ordered.map((d) => {
          const revH = heightPct(d.chargedMicros);
          const costH = heightPct(d.upstreamMicros);
          const netH = heightPct(Math.abs(d.marginMicros));
          const isLoss = d.marginMicros < 0;
          const shortDay = d.day.slice(5);
          const tip = `${d.day} · ${t.admin.pnl.chartRevenue}: ${formatUsd(d.chargedMicros, locale, 4)} · ${t.admin.pnl.chartCost}: ${formatUsd(d.upstreamMicros, locale, 4)} · ${isLoss ? t.admin.pnl.chartLoss : t.admin.pnl.chartProfit}: ${d.marginMicros >= 0 ? "+" : ""}${formatUsd(d.marginMicros, locale, 4)} · ${formatNumber(d.requests, locale)} req · ${formatCompactTokens(d.totalTokens, locale)} tok`;
          return (
            <div key={d.day} className="pnl-day-col" title={tip}>
              <div className="pnl-bar-pair">
                <div className="pnl-bar rev" style={{ height: `${revH}%` }} />
                <div className="pnl-bar cost" style={{ height: `${costH}%` }} />
                <div className={`pnl-bar ${isLoss ? "loss" : "profit"}`} style={{ height: `${netH}%` }} />
              </div>
              <span className={`pnl-day-net ${d.marginMicros > 0 ? "pnl-profit" : d.marginMicros < 0 ? "pnl-loss" : "muted"}`}>
                {d.marginMicros === 0 ? "0" : `${d.marginMicros > 0 ? "+" : ""}${formatUsd(d.marginMicros, locale, 2)}`}
              </span>
              <span className="pnl-day-label">{shortDay}</span>
            </div>
          );
        })}
      </div>
    </div>
  );
}

interface TariffRow {
  key: string;
  connectorId: string;
  connectorName: string;
  status: string;
  item: string;
  unitLabel: string;
  markupPct: number;
  costDisplay: string;
  sellDisplay: string;
  profitDisplay: string;
  creditsDisplay: string;
}

/** Builds live buy-vs-sell unit economics rows for active/test AI token and media-header connectors. */
export function TariffMatrix({
  connectors,
  defaultMarkup,
  creditUnitMicros,
  t,
  locale,
}: {
  connectors: ConnectorRecord[];
  defaultMarkup: number;
  creditUnitMicros: number;
  t: Dictionary;
  locale: Locale;
}) {
  const rows: TariffRow[] = [];

  for (const { connector } of connectors) {
    if (connector.status !== "active" && connector.status !== "test") continue;
    const markup = connector.pricing.markup ?? defaultMarkup;
    const markupPct = Math.round(markup * 1000) / 10;
    const mult = 1 + markup;
    const cost = connector.pricing.cost;

    if (cost.from === "tokens") {
      for (const [model, rates] of Object.entries(cost.models)) {
        const sellIn = rates.input * mult;
        const sellOut = rates.output * mult;
        const profitIn = sellIn - rates.input;
        const profitOut = sellOut - rates.output;
        rows.push({
          key: `${connector.id}:${model}`,
          connectorId: connector.id,
          connectorName: connector.name,
          status: connector.status,
          item: model,
          unitLabel: t.admin.pnl.perMillion,
          markupPct,
          costDisplay: `${formatUsd(rates.input * 1_000_000, locale, 2)} / ${formatUsd(rates.output * 1_000_000, locale, 2)}`,
          sellDisplay: `${formatUsd(sellIn * 1_000_000, locale, 2)} / ${formatUsd(sellOut * 1_000_000, locale, 2)}`,
          profitDisplay: `+${formatUsd(profitIn * 1_000_000, locale, 2)} / +${formatUsd(profitOut * 1_000_000, locale, 2)}`,
          creditsDisplay: `${formatCredits(Math.round(sellIn * 1_000_000), creditUnitMicros, locale)} / ${formatCredits(Math.round(sellOut * 1_000_000), creditUnitMicros, locale)}`,
        });
      }
    } else if (cost.from === "header" && connector.category === "media") {
      // Price per 1,000 characters/units
      const costPer1kMicros = Math.round(cost.usd_per_unit * 1000 * 1_000_000);
      const sellPer1kMicros = Math.ceil(costPer1kMicros * mult);
      const profitPer1kMicros = sellPer1kMicros - costPer1kMicros;
      rows.push({
        key: `${connector.id}:header`,
        connectorId: connector.id,
        connectorName: connector.name,
        status: connector.status,
        item: `${connector.name} (${cost.name})`,
        unitLabel: t.admin.pnl.perThousandChars,
        markupPct,
        costDisplay: formatUsd(costPer1kMicros, locale, 3),
        sellDisplay: formatUsd(sellPer1kMicros, locale, 3),
        profitDisplay: `+${formatUsd(profitPer1kMicros, locale, 3)}`,
        creditsDisplay: formatCredits(sellPer1kMicros, creditUnitMicros, locale),
      });
    }
  }

  if (rows.length === 0) {
    return <p className="muted small">{t.admin.pnl.empty}</p>;
  }

  return (
    <div className="oc-table-wrap">
      <table className="oc-table">
        <thead>
          <tr>
            <th>{t.table.source}</th>
            <th>{t.admin.pnl.model}</th>
            <th className="num">{t.admin.pnl.markupCol}</th>
            <th className="num">{t.admin.pnl.costRate}</th>
            <th className="num">{t.admin.pnl.sellRate}</th>
            <th className="num">{t.table.credits}</th>
            <th className="num">{t.admin.pnl.unitProfit}</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.key}>
              <td>
                <span className="mono">{row.connectorId}</span>
                <span className="muted small"> · {row.unitLabel}</span>
              </td>
              <td className="mono">{row.item}</td>
              <td className="num">
                <span className="oc-badge accent">+{formatNumber(row.markupPct, locale)}%</span>
              </td>
              <td className="num mono">{row.costDisplay}</td>
              <td className="num mono">{row.sellDisplay}</td>
              <td className="num mono muted">{row.creditsDisplay}</td>
              <td className="num mono pnl-profit">{row.profitDisplay}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
