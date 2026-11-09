"use client";

// A free SEO tool (ADR 0088): the visitor types a keyword or a domain, Cloudflare Turnstile
// vouches for them, and api.octopuson.com answers with a short result. Below it, the way to
// the whole data in GEO-SEO Platform.

import { ArrowRight, Search } from "lucide-react";
import { type FormEvent, type ReactNode, useEffect, useMemo, useRef, useState } from "react";

import type { Dictionary } from "@/i18n";
import { format } from "@/lib/format";
import {
  asksDomain,
  type BacklinksResult,
  defaultMarket,
  difficultyLevel,
  hoursLeft,
  isWebUrl,
  type KeywordResult,
  looksSendable,
  MARKETS,
  marketName,
  needsMarket,
  platformLink,
  type ProblemText,
  problemText,
  type SerpResult,
  shortUrl,
  type Tool,
  type ToolAnswer,
  type ToolsStatus,
  type TrafficResult,
} from "@/lib/tools";

type Labels = Dictionary["tools"];

interface Turnstile {
  render: (element: HTMLElement, options: Record<string, unknown>) => string;
  execute: (widget: string) => void;
  reset: (widget: string) => void;
  remove: (widget: string) => void;
}

declare global {
  interface Window {
    turnstile?: Turnstile;
  }
}

const TURNSTILE_SCRIPT = "https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit";
let loading: Promise<Turnstile> | null = null;

/** Loads Turnstile's script once for every tool on the page. */
function loadTurnstile(): Promise<Turnstile> {
  if (window.turnstile) return Promise.resolve(window.turnstile);
  loading ??= new Promise<Turnstile>((resolve, reject) => {
    const script = document.createElement("script");
    script.src = TURNSTILE_SCRIPT;
    script.async = true;
    script.onload = () => (window.turnstile ? resolve(window.turnstile) : reject(new Error("turnstile")));
    script.onerror = () => {
      loading = null;
      reject(new Error("turnstile"));
    };
    document.head.appendChild(script);
  });
  return loading;
}

export interface ToolTexts {
  placeholder: string;
  button: string;
  ctaTitle: string;
  ctaText: string;
  ctaLabel: string;
  link: string;
}

interface Problem {
  text: ProblemText;
  hours: number;
}

export function SeoTool({
  tool,
  lang,
  tag,
  labels,
  apiUrl,
  siteKey,
  platformUrl,
  texts,
}: {
  tool: Tool;
  lang: string;
  tag: string;
  labels: Labels;
  apiUrl: string;
  siteKey: string | null;
  platformUrl: string;
  texts: ToolTexts;
}) {
  const [q, setQ] = useState("");
  const [market, setMarket] = useState(() => defaultMarket(lang));
  const [status, setStatus] = useState<ToolsStatus | null>(null);
  const [left, setLeft] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [answer, setAnswer] = useState<ToolAnswer | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const widget = useRef<string | null>(null);
  const waiting = useRef<{ resolve: (token: string) => void; reject: (error: Error) => void } | null>(null);

  // What this visitor has left today.
  useEffect(() => {
    let gone = false;
    fetch(`${apiUrl}/v1/tools`, { cache: "no-store" })
      .then((response) => (response.ok ? (response.json() as Promise<ToolsStatus>) : null))
      .then((found) => {
        if (gone || !found) return;
        setStatus(found);
        setLeft(found.left);
      })
      .catch(() => undefined);
    return () => {
      gone = true;
    };
  }, [apiUrl]);

  // The Turnstile widget, run when the visitor searches; it asks something only when in doubt.
  useEffect(() => {
    if (!siteKey) return;
    let gone = false;
    loadTurnstile()
      .then((turnstile) => {
        if (gone || !box.current) return;
        widget.current = turnstile.render(box.current, {
          sitekey: siteKey,
          action: tool,
          execution: "execute",
          appearance: "interaction-only",
          language: lang,
          callback: (token: string) => {
            waiting.current?.resolve(token);
            waiting.current = null;
          },
          "error-callback": () => {
            waiting.current?.reject(new Error("turnstile"));
            waiting.current = null;
          },
        });
      })
      .catch(() => undefined);
    return () => {
      gone = true;
      if (widget.current && window.turnstile) window.turnstile.remove(widget.current);
      widget.current = null;
    };
  }, [siteKey, tool, lang]);

  /** A fresh Turnstile token for this search. */
  const token = () =>
    new Promise<string>((resolve, reject) => {
      const turnstile = window.turnstile;
      if (!turnstile || !widget.current) {
        reject(new Error("turnstile"));
        return;
      }
      const timer = window.setTimeout(() => {
        waiting.current = null;
        reject(new Error("turnstile"));
      }, 60_000);
      waiting.current = {
        resolve: (value) => {
          window.clearTimeout(timer);
          resolve(value);
        },
        reject: (error) => {
          window.clearTimeout(timer);
          reject(error);
        },
      };
      turnstile.reset(widget.current);
      turnstile.execute(widget.current);
    });

  const closed = !siteKey || status?.enabled === false;

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || closed) return;
    const typed = q.trim();
    if (!looksSendable(tool, typed)) {
      setProblem({ text: asksDomain(tool) ? "invalidDomain" : "invalidKeyword", hours: 0 });
      return;
    }
    setBusy(true);
    setProblem(null);
    try {
      let checked: string;
      try {
        checked = await token();
      } catch {
        setProblem({ text: "botCheck", hours: 0 });
        return;
      }
      const response = await fetch(`${apiUrl}/v1/tools/${tool}`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ q: typed, market: needsMarket(tool) ? market : undefined, token: checked }),
      });
      const body = (await response.json().catch(() => null)) as (Record<string, unknown> & Partial<ToolAnswer>) | null;
      if (typeof body?.left === "number") setLeft(body.left);
      if (response.ok && body?.result) {
        setAnswer(body as ToolAnswer);
      } else {
        setProblem({ text: problemText(body?.error, tool), hours: hoursLeft(typeof body?.resets_in === "number" ? body.resets_in : null) });
      }
    } catch {
      setProblem({ text: "failed", hours: 0 });
    } finally {
      setBusy(false);
    }
  }

  const domain = asksDomain(tool);
  const perDay = status?.per_day ?? null;
  const shownLeft = left ?? status?.left ?? null;
  const showCta = answer !== null || problem?.text === "limitReached" || problem?.text === "budgetReached";
  const link = texts.link || platformLink(platformUrl, tool, answer?.q ?? q.trim(), needsMarket(tool) ? (answer?.market ?? market) : null);

  return (
    <div className="tool">
      <form className="tool-form card" onSubmit={submit} noValidate>
        <div className="tool-fields">
          <label className="tool-field tool-field-wide">
            <span>{domain ? labels.domainLabel : labels.keywordLabel}</span>
            <input
              className="tool-input"
              type={domain ? "url" : "search"}
              inputMode={domain ? "url" : "search"}
              autoComplete="off"
              autoCapitalize="off"
              spellCheck={false}
              maxLength={domain ? 300 : 80}
              value={q}
              onChange={(event) => setQ(event.target.value)}
              placeholder={texts.placeholder || (domain ? labels.domainPlaceholder : labels.keywordPlaceholder)}
              disabled={closed}
              required
            />
          </label>
          {needsMarket(tool) && (
            <label className="tool-field">
              <span>{labels.marketLabel}</span>
              <select className="tool-input" value={market} onChange={(event) => setMarket(event.target.value)} disabled={closed}>
                {MARKETS.map((entry) => (
                  <option key={entry.country} value={entry.country}>
                    {marketName(entry.country, tag)}
                  </option>
                ))}
              </select>
            </label>
          )}
          <button type="submit" className="button button-primary tool-submit" disabled={busy || closed}>
            <Search size={17} aria-hidden="true" /> {busy ? labels.searching : texts.button || labels.search}
          </button>
        </div>
        <div ref={box} className="tool-turnstile" />
        <p className="tool-meta">
          {closed ? labels.closed : shownLeft !== null && perDay !== null ? format(labels.left, { left: shownLeft, perDay }) : null}
          <span className="tool-privacy">{labels.privacy}</span>
        </p>
      </form>

      <div aria-live="polite">
        {problem && (
          <p className="tool-problem" role="alert">
            {format(labels[problem.text], { hours: problem.hours })}
          </p>
        )}
        {answer && !problem && <Result answer={answer} labels={labels} tag={tag} />}
      </div>

      {showCta && (
        <aside className="tool-cta card">
          <div>
            <h3>{texts.ctaTitle || labels.ctaTitle}</h3>
            <p>{texts.ctaText || labels.ctaText}</p>
          </div>
          <a href={link} className="button button-primary" rel="noopener">
            {texts.ctaLabel || labels.ctaLabel} <ArrowRight size={17} aria-hidden="true" />
          </a>
        </aside>
      )}
    </div>
  );
}

function useNumbers(tag: string) {
  return useMemo(() => {
    const plain = new Intl.NumberFormat(tag, { maximumFractionDigits: 0 });
    const compact = new Intl.NumberFormat(tag, { notation: "compact", maximumFractionDigits: 1 });
    const money = new Intl.NumberFormat(tag, { style: "currency", currency: "USD", maximumFractionDigits: 2 });
    const dollars = new Intl.NumberFormat(tag, { style: "currency", currency: "USD", maximumFractionDigits: 0 });
    const percent = new Intl.NumberFormat(tag, { style: "percent", maximumFractionDigits: 0 });
    return {
      count: (value: number | null | undefined) => (value === null || value === undefined ? "—" : value >= 100_000 ? compact.format(value) : plain.format(value)),
      money: (value: number | null | undefined) => (value === null || value === undefined ? "—" : value >= 100 ? dollars.format(value) : money.format(value)),
      percent: (value: number | null | undefined) => (value === null || value === undefined ? "—" : percent.format(value)),
    };
  }, [tag]);
}

function Result({ answer, labels, tag }: { answer: ToolAnswer; labels: Labels; tag: string }) {
  const country = answer.market ? marketName(answer.market, tag) : null;
  if (!answer.result.found) {
    return <p className="tool-problem">{country ? format(labels.notFoundIn, { q: answer.q, country }) : format(labels.notFound, { q: answer.q })}</p>;
  }
  return (
    <section className="tool-result card" aria-label={answer.q}>
      <header className="tool-result-head">
        <h3>{answer.q}</h3>
        <span className="muted">
          {country}
          {answer.cached ? ` · ${labels.cached}` : ""}
        </span>
      </header>
      {answer.tool === "keyword" && <KeywordView result={answer.result} labels={labels} tag={tag} />}
      {answer.tool === "backlinks" && <BacklinksView result={answer.result} labels={labels} tag={tag} />}
      {answer.tool === "traffic" && <TrafficView result={answer.result} labels={labels} tag={tag} />}
      {answer.tool === "serp" && <SerpView result={answer.result} labels={labels} tag={tag} />}
    </section>
  );
}

function Stats({ children }: { children: ReactNode }) {
  return <div className="tool-stats">{children}</div>;
}

function Stat({ label, value, hint }: { label: string; value: string; hint?: string | null }) {
  return (
    <div className="tool-stat">
      <span className="tool-stat-label">{label}</span>
      <b className="tool-stat-value">{value}</b>
      {hint ? <span className="tool-stat-hint">{hint}</span> : null}
    </div>
  );
}

function Chips({ title, names, labels }: { title: string; names: string[]; labels: Labels }) {
  if (!names.length) return null;
  return (
    <div className="tool-chips">
      <span className="tool-chips-title">{title}</span>
      {names.map((name) => (
        <span key={name} className="tool-chip">
          {labels.featureNames[name] ?? name.replace(/_/g, " ")}
        </span>
      ))}
    </div>
  );
}

function More({ text }: { text: string | null }) {
  return text ? <p className="tool-more muted">{text}</p> : null;
}

/** Twelve months of search volume as bars. */
function Trend({ months, tag, label }: { months: KeywordResult["monthly"]; tag: string; label: string }) {
  const max = Math.max(1, ...months.map((month) => month.volume));
  const name = new Intl.DateTimeFormat(tag, { month: "short", year: "numeric" });
  const width = 12;
  const gap = 4;
  return (
    <figure className="tool-trend">
      <figcaption>{label}</figcaption>
      <svg viewBox={`0 0 ${months.length * (width + gap)} 48`} role="img" aria-label={label} preserveAspectRatio="none">
        {months.map((month, index) => {
          const height = Math.max(2, Math.round((month.volume / max) * 46));
          return (
            <rect key={`${month.year}-${month.month}`} x={index * (width + gap)} y={48 - height} width={width} height={height} rx={2}>
              <title>{`${name.format(new Date(Date.UTC(month.year, month.month - 1, 15)))}: ${month.volume}`}</title>
            </rect>
          );
        })}
      </svg>
    </figure>
  );
}

function KeywordView({ result, labels, tag }: { result: KeywordResult; labels: Labels; tag: string }) {
  const n = useNumbers(tag);
  const level = difficultyLevel(result.difficulty);
  const intent = (value: string | null) => (value ? (labels.intents[value as keyof Labels["intents"]] ?? value) : "—");
  return (
    <>
      <Stats>
        <Stat label={labels.volume} value={n.count(result.volume)} hint={labels.perMonth} />
        <Stat label={labels.cpc} value={n.money(result.cpc)} />
        <Stat label={labels.difficulty} value={result.difficulty === null ? "—" : String(result.difficulty)} hint={level ? labels[level] : null} />
        <Stat label={labels.intent} value={intent(result.intent)} />
      </Stats>
      {result.monthly.length > 1 && <Trend months={result.monthly} tag={tag} label={labels.trend} />}
      <Chips title={labels.features} names={result.features} labels={labels} />
      {result.related.length > 0 && (
        <>
          <h4 className="tool-subhead">{labels.related}</h4>
          <div className="tool-table-wrap">
            <table className="tool-table">
              <thead>
                <tr>
                  <th>{labels.keyword}</th>
                  <th className="num">{labels.volume}</th>
                  <th className="num">{labels.difficulty}</th>
                  <th className="num">{labels.cpc}</th>
                  <th>{labels.intent}</th>
                </tr>
              </thead>
              <tbody>
                {result.related.map((row) => (
                  <tr key={row.keyword}>
                    <td>{row.keyword}</td>
                    <td className="num">{n.count(row.volume)}</td>
                    <td className="num">{row.difficulty ?? "—"}</td>
                    <td className="num">{n.money(row.cpc)}</td>
                    <td>{intent(row.intent)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <More text={result.related_total > result.related.length ? format(labels.relatedMore, { shown: result.related.length, total: n.count(result.related_total) }) : null} />
        </>
      )}
    </>
  );
}

function BacklinksView({ result, labels, tag }: { result: BacklinksResult; labels: Labels; tag: string }) {
  const n = useNumbers(tag);
  return (
    <>
      <Stats>
        <Stat label={labels.authority} value={result.rank === null ? "—" : String(result.rank)} />
        <Stat label={labels.backlinks} value={n.count(result.backlinks)} />
        <Stat label={labels.referringDomains} value={n.count(result.referring_domains)} />
        <Stat label={labels.dofollow} value={n.percent(result.dofollow_share)} />
        <Stat label={labels.broken} value={n.count(result.broken_backlinks)} />
      </Stats>
      {result.links.length > 0 && (
        <>
          <h4 className="tool-subhead">{labels.topLinks}</h4>
          <div className="tool-table-wrap">
            <table className="tool-table">
              <thead>
                <tr>
                  <th>{labels.linkingPage}</th>
                  <th>{labels.anchor}</th>
                  <th className="num">OA</th>
                  <th>{labels.firstSeen}</th>
                </tr>
              </thead>
              <tbody>
                {result.links.map((link) => (
                  <tr key={link.url_from}>
                    <td className="tool-page">
                      {isWebUrl(link.url_from) ? (
                        <a href={link.url_from} target="_blank" rel="nofollow noopener noreferrer">
                          {link.domain_from ?? shortUrl(link.url_from)}
                        </a>
                      ) : (
                        (link.domain_from ?? link.url_from)
                      )}
                      {link.title && <small>{link.title}</small>}
                    </td>
                    <td>
                      {link.anchor ?? "—"}
                      {link.dofollow === false && <span className="tool-chip tool-chip-small">{labels.nofollow}</span>}
                    </td>
                    <td className="num">{link.rank ?? "—"}</td>
                    <td className="mono">{link.first_seen ?? "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <More text={result.links_total !== null && result.links_total > result.links.length ? format(labels.linksMore, { shown: result.links.length, total: n.count(result.links_total) }) : null} />
        </>
      )}
    </>
  );
}

function TrafficView({ result, labels, tag }: { result: TrafficResult; labels: Labels; tag: string }) {
  const n = useNumbers(tag);
  const bands = [
    [labels.top3, result.positions.top3],
    [labels.top10, result.positions.top10 - result.positions.top3],
    [labels.top20, result.positions.top20],
    [labels.top100, result.positions.top100],
  ] as const;
  const total = Math.max(1, bands.reduce((sum, [, value]) => sum + Math.max(0, value), 0));
  return (
    <>
      <Stats>
        <Stat label={labels.traffic} value={n.count(result.traffic)} hint={labels.perMonth} />
        <Stat label={labels.keywords} value={n.count(result.keywords)} />
        <Stat label={labels.trafficValue} value={n.money(result.traffic_value_usd)} hint={labels.perMonth} />
      </Stats>
      <div className="tool-bands" aria-label={labels.positions}>
        {bands.map(([label, value], index) => (
          <div key={label} className={`tool-band tool-band-${index}`} style={{ flexGrow: Math.max(0, value) / total || 0.0001 }}>
            <span>
              {label}: {n.count(Math.max(0, value))}
            </span>
          </div>
        ))}
      </div>
      {result.top.length > 0 && (
        <>
          <h4 className="tool-subhead">{labels.topKeywords}</h4>
          <div className="tool-table-wrap">
            <table className="tool-table">
              <thead>
                <tr>
                  <th>{labels.keyword}</th>
                  <th className="num">{labels.position}</th>
                  <th className="num">{labels.volume}</th>
                  <th className="num">{labels.visits}</th>
                  <th>{labels.page}</th>
                </tr>
              </thead>
              <tbody>
                {result.top.map((row) => (
                  <tr key={row.keyword}>
                    <td>{row.keyword}</td>
                    <td className="num">{row.position ?? "—"}</td>
                    <td className="num">{n.count(row.volume)}</td>
                    <td className="num">{n.count(row.traffic)}</td>
                    <td className="tool-page">
                      {isWebUrl(row.url) ? (
                        <a href={row.url} target="_blank" rel="nofollow noopener noreferrer">
                          {shortUrl(row.url)}
                        </a>
                      ) : (
                        "—"
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <More text={result.top_total !== null && result.top_total > result.top.length ? format(labels.keywordsMore, { shown: result.top.length, total: n.count(result.top_total) }) : null} />
        </>
      )}
    </>
  );
}

function SerpView({ result, labels, tag }: { result: SerpResult; labels: Labels; tag: string }) {
  const n = useNumbers(tag);
  return (
    <>
      <Stats>
        <Stat label={labels.results} value={n.count(result.results)} />
        <Stat label={labels.aiOverview} value={result.ai_overview ? labels.yes : labels.no} />
      </Stats>
      <Chips title={labels.features} names={result.features} labels={labels} />
      {result.organic.length > 0 && (
        <>
          <h4 className="tool-subhead">{labels.organic}</h4>
          <ol className="tool-serp">
            {result.organic.map((row) => (
              <li key={`${row.position}-${row.url}`}>
                <span className="tool-serp-rank">{row.position ?? "—"}</span>
                <div>
                  {isWebUrl(row.url) ? (
                    <a href={row.url} target="_blank" rel="nofollow noopener noreferrer">
                      {row.title ?? shortUrl(row.url)}
                    </a>
                  ) : (
                    <b>{row.title ?? row.url}</b>
                  )}
                  <small>{row.domain ?? shortUrl(row.url)}</small>
                  {row.description && <p>{row.description}</p>}
                </div>
              </li>
            ))}
          </ol>
        </>
      )}
    </>
  );
}
