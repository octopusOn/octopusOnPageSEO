import { buildUserBudgetStatus, getSettings, recentLedger, recentUsage, userUsage, userUsageByApp, wallet } from "@octopusseo/cloud-core";

import { ActionForm } from "@/components/ActionForm";
import { PageHead } from "@/components/Shell";
import { AppUsageTable, EventTable, SourceTable } from "@/components/UsageTables";
import { getDictionary } from "@/i18n";
import { db } from "@/lib/db";
import { formatCredits, formatNumber, formatTime } from "@/lib/format";
import { requireUser } from "@/lib/session";

import { removeAppBudget, saveAppBudget } from "./actions";

const KNOWN_BUDGET_APPS = [
  "OctoAgentBrowser",
  "OctoMail",
  "OctoPDF",
  "OctoRead",
  "OctoPop",
  "OctoVoice",
  "OctoGit",
  "OctoFlow",
  "OctoDB",
  "OctoClip",
  "OctoSheet",
  "OctoMind",
  "OctoVM",
  "octopuson-keywords",
  "octopuson-serp",
] as const;

export default async function Usage() {
  const [user, { t, locale }] = await Promise.all([requireUser(), getDictionary()]);
  const since = new Date(Date.now() - 30 * 86_400_000);
  const [currentWallet, settings, sources, apps, events, entries] = await Promise.all([
    wallet(db(), user.id),
    getSettings(db()),
    userUsage(db(), user.id, since),
    userUsageByApp(db(), user.id, since),
    recentUsage(db(), user.id, 200),
    recentLedger(db(), user.id, 100, true),
  ]);
  const unit = settings.creditUnitMicros;
  const budgetStatus = await buildUserBudgetStatus(
    db(),
    user.id,
    null,
    currentWallet.availableMicros,
    settings.lowBalanceMicros,
    unit,
  );

  return (
    <>
      <PageHead title={t.usage.title} lead={t.usage.lead} />

      <section className="oc-panel">
        <div className="oc-panel-head">
          <h2 className="oc-panel-title">{t.usage.budgetsTitle}</h2>
        </div>
        <div className="oc-card" style={{ border: "none", padding: "0 0 16px" }}>
          <p className="muted">{t.usage.budgetsLead}</p>
          <ActionForm action={saveAppBudget} submit={t.usage.budgetSave} inline>
            <label className="oc-field">
              <span className="type-label">{t.usage.budgetApp}</span>
              <select className="oc-input" name="app" defaultValue="OctoAgentBrowser">
                <option value="*">{t.usage.budgetAllApps}</option>
                {KNOWN_BUDGET_APPS.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </select>
            </label>
            <label className="oc-field">
              <span className="type-label">{t.usage.budgetDaily}</span>
              <input className="oc-input" name="daily" inputMode="decimal" placeholder={t.table.none} />
            </label>
            <label className="oc-field">
              <span className="type-label">{t.usage.budgetMonthly}</span>
              <input className="oc-input" name="monthly" inputMode="decimal" placeholder={t.table.none} />
            </label>
            <label className="oc-field">
              <span className="type-label">{t.usage.budgetLowAlert}</span>
              <input
                className="oc-input"
                name="lowBalance"
                inputMode="decimal"
                placeholder={String(budgetStatus.lowBalanceThresholdCredits)}
              />
            </label>
          </ActionForm>
        </div>

        {budgetStatus.appBudgets.length === 0 ? (
          <p className="muted">{t.usage.budgetEmpty}</p>
        ) : (
          <div className="oc-table-wrap" tabIndex={0} role="region" aria-label={t.usage.budgetsTitle}>
            <table className="oc-table">
              <thead>
                <tr>
                  <th scope="col">{t.usage.budgetApp}</th>
                  <th scope="col" className="num">{t.usage.budgetToday}</th>
                  <th scope="col" className="num">{t.usage.budgetDaily}</th>
                  <th scope="col" className="num">{t.usage.budgetMonth}</th>
                  <th scope="col" className="num">{t.usage.budgetMonthly}</th>
                  <th scope="col" className="num">{t.usage.budgetLowAlert}</th>
                  <th scope="col" className="num">{t.usage.budgetRemove}</th>
                </tr>
              </thead>
              <tbody>
                {budgetStatus.appBudgets.map((b) => (
                  <tr key={b.app}>
                    <td>
                      {b.app === "*" ? t.usage.budgetAllApps : b.app}
                      {b.exceeded ? <span className="oc-badge critical" style={{ marginLeft: 8 }}>!</span> : null}
                      {!b.exceeded && b.near_limit ? <span className="oc-badge warning" style={{ marginLeft: 8 }}>%80+</span> : null}
                    </td>
                    <td className="num">{formatNumber(b.spent_today_credits, locale)}</td>
                    <td className="num muted">{b.daily_limit_credits !== null ? formatNumber(b.daily_limit_credits, locale) : t.table.none}</td>
                    <td className="num">{formatNumber(b.spent_month_credits, locale)}</td>
                    <td className="num muted">{b.monthly_limit_credits !== null ? formatNumber(b.monthly_limit_credits, locale) : t.table.none}</td>
                    <td className="num muted">
                      {b.low_balance_threshold_credits !== null ? formatNumber(b.low_balance_threshold_credits, locale) : t.table.none}
                    </td>
                    <td className="num">
                      <ActionForm action={removeAppBudget} submit={t.usage.budgetRemove} tone="ghost" inline>
                        <input type="hidden" name="app" value={b.app} />
                      </ActionForm>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {events.length === 0 ? <div className="oc-empty">{t.dashboard.empty}</div> : null}
      {apps.length > 0 ? (
        <section className="oc-panel">
          <div className="oc-panel-head">
            <h2 className="oc-panel-title">{t.dashboard.byApp}</h2>
          </div>
          <AppUsageTable rows={apps} t={t} locale={locale} unit={unit} />
        </section>
      ) : null}
      {sources.length > 0 ? (
        <section className="oc-panel">
          <div className="oc-panel-head">
            <h2 className="oc-panel-title">{t.dashboard.bySource}</h2>
          </div>
          <SourceTable rows={sources} t={t} locale={locale} unit={unit} />
        </section>
      ) : null}
      {events.length > 0 ? (
        <section className="oc-panel">
          <div className="oc-panel-head">
            <h2 className="oc-panel-title">{t.dashboard.recent}</h2>
          </div>
          <EventTable rows={events} t={t} locale={locale} unit={unit} />
        </section>
      ) : null}
      {entries.length > 0 ? (
        <section className="oc-panel">
          <div className="oc-panel-head">
            <h2 className="oc-panel-title">{t.usage.movements}</h2>
          </div>
          <div className="oc-table-wrap" tabIndex={0} role="region" aria-label={t.usage.movements}>
            <table className="oc-table">
              <thead>
                <tr>
                  <th scope="col">{t.table.time}</th>
                  <th scope="col">{t.table.kind}</th>
                  <th scope="col" className="num">{t.table.amount}</th>
                  <th scope="col" className="num">{t.table.balance}</th>
                </tr>
              </thead>
              <tbody>
                {entries.map((entry) => (
                  <tr key={entry.id}>
                    <td className="mono">{formatTime(entry.createdAt)}</td>
                    <td>{t.usage.kinds[entry.kind] ?? entry.kind}</td>
                    <td className="num">{formatCredits(entry.amountMicros, unit, locale)}</td>
                    <td className="num">{formatCredits(entry.balanceAfter, unit, locale)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      ) : null}
    </>
  );
}
