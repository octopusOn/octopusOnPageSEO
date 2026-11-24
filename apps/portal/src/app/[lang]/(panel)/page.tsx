import { buildUserBudgetStatus, getSettings, recentUsage, userUsage, userUsageByApp, wallet } from "@octopusseo/cloud-core";
import Link from "next/link";

import { PageHead } from "@/components/Shell";
import { AppUsageTable, EventTable, SourceTable } from "@/components/UsageTables";
import { getDictionary } from "@/i18n";
import { db } from "@/lib/db";
import { formatCredits, formatNumber } from "@/lib/format";
import { requireUser } from "@/lib/session";

export default async function Dashboard() {
  const [user, { t, locale, url }] = await Promise.all([requireUser(), getDictionary()]);
  const since = new Date(Date.now() - 30 * 86_400_000);
  const [current, settings, sources, apps, recent] = await Promise.all([
    wallet(db(), user.id),
    getSettings(db()),
    userUsage(db(), user.id, since),
    userUsageByApp(db(), user.id, since),
    recentUsage(db(), user.id, 10),
  ]);
  const unit = settings.creditUnitMicros;
  const budgetStatus = await buildUserBudgetStatus(db(), user.id, null, current.availableMicros, settings.lowBalanceMicros, unit);
  const spent = sources.reduce((sum, row) => sum + row.chargedMicros, 0);
  const requests = sources.reduce((sum, row) => sum + row.requests, 0);
  const empty = current.availableMicros <= 0;
  const low = !empty && budgetStatus.lowBalance;
  const budgetAlerts = budgetStatus.appBudgets.filter((b) => b.exceeded || b.near_limit);
  return (
    <>
      <PageHead
        title={t.dashboard.title}
        lead={t.dashboard.lead}
        actions={
          <Link className="oc-btn primary" href={url("credits")}>
            {t.dashboard.buy}
          </Link>
        }
      />
      {empty ? <div className="oc-banner info">{t.dashboard.noCredits}</div> : null}
      {low ? <div className="oc-banner warning">{t.dashboard.lowBalance}</div> : null}
      {budgetAlerts.map((b) => (
        <div key={b.app} className={`oc-banner ${b.exceeded ? "critical" : "warning"}`}>
          {b.app === "*" ? t.usage.budgetAllApps : b.app} — {t.usage.budgetToday}: {formatNumber(b.spent_today_credits, locale)}
          {b.daily_limit_credits !== null ? ` / ${formatNumber(b.daily_limit_credits, locale)}` : ""} · {t.usage.budgetMonth}:{" "}
          {formatNumber(b.spent_month_credits, locale)}
          {b.monthly_limit_credits !== null ? ` / ${formatNumber(b.monthly_limit_credits, locale)}` : ""}
        </div>
      ))}
      <div className="oc-stats">
        <div className={`oc-stat ${low || empty ? "critical" : "good"}`}>
          <div className="oc-stat-label">{t.dashboard.available}</div>
          <div className="oc-stat-value">{formatCredits(current.availableMicros, unit, locale)}</div>
          <div className="oc-stat-hint">{t.dashboard.credits}</div>
        </div>
        <div className="oc-stat">
          <div className="oc-stat-label">{t.dashboard.held}</div>
          <div className="oc-stat-value">{formatCredits(current.heldMicros, unit, locale)}</div>
          <div className="oc-stat-hint">{t.dashboard.credits}</div>
        </div>
        <div className="oc-stat">
          <div className="oc-stat-label">{t.dashboard.spent30}</div>
          <div className="oc-stat-value">{formatCredits(spent, unit, locale)}</div>
          <div className="oc-stat-hint">{t.dashboard.credits}</div>
        </div>
        <div className="oc-stat">
          <div className="oc-stat-label">{t.dashboard.requests30}</div>
          <div className="oc-stat-value">{formatNumber(requests, locale)}</div>
        </div>
      </div>
      {requests === 0 ? (
        <section className="oc-card">
          <h2 className="oc-card-title">{t.dashboard.howTitle}</h2>
          <p className="muted">{t.dashboard.how}</p>
        </section>
      ) : (
        <>
          {apps.length > 0 ? (
            <section className="oc-panel">
              <div className="oc-panel-head">
                <h2 className="oc-panel-title">{t.dashboard.byApp}</h2>
              </div>
              <AppUsageTable rows={apps} t={t} locale={locale} unit={unit} />
            </section>
          ) : null}
          <section className="oc-panel">
            <div className="oc-panel-head">
              <h2 className="oc-panel-title">{t.dashboard.bySource}</h2>
            </div>
            <SourceTable rows={sources} t={t} locale={locale} unit={unit} />
          </section>
          <section className="oc-panel">
            <div className="oc-panel-head">
              <h2 className="oc-panel-title">{t.dashboard.recent}</h2>
              <Link href={url("usage")} className="oc-btn ghost small">
                {t.nav.usage}
              </Link>
            </div>
            <EventTable rows={recent} t={t} locale={locale} unit={unit} />
          </section>
        </>
      )}
    </>
  );
}
