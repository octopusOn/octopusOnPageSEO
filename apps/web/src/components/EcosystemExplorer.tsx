"use client";

import Link from "next/link";
import { useMemo, useState } from "react";

export interface EcosystemAppItem {
  id: string;
  repo: string;
  name: string;
  category: string;
  palette: string;
  featured: boolean;
  aiCredits: boolean;
  href?: string;
  tagline: {
    tr: string;
    en: string;
  };
}

interface FilterOption {
  id: string;
  label: string;
}

export function EcosystemExplorer({
  apps,
  lang,
  labels,
}: {
  apps: EcosystemAppItem[];
  lang: string;
  labels: {
    searchLabel: string;
    searchPlaceholder: string;
    showingCount: string;
    aiBadge: string;
    seoBadge: string;
    featuredBadge: string;
    openProgram: string;
    empty: string;
    categories: FilterOption[];
  };
}) {
  const [category, setCategory] = useState<string>("all");
  const [query, setQuery] = useState<string>("");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return apps.filter((app) => {
      if (category === "ai" && !app.aiCredits) return false;
      if (category === "featured" && !app.featured) return false;
      if (category !== "all" && category !== "ai" && category !== "featured" && app.category !== category) {
        return false;
      }
      if (!q) return true;
      const text = `${app.name} ${app.repo} ${app.tagline.tr} ${app.tagline.en} ${app.category}`.toLowerCase();
      return text.includes(q);
    });
  }, [apps, category, query]);

  const pickTagline = (app: EcosystemAppItem) => (lang === "tr" ? app.tagline.tr : app.tagline.en);

  return (
    <div>
      <div className="eco-controls">
        <div className="eco-search-row">
          <div className="eco-search-field">
            <label htmlFor="eco-search-input" className="sr-only">
              {labels.searchLabel}
            </label>
            <input
              id="eco-search-input"
              type="search"
              className="eco-search-input"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={labels.searchPlaceholder}
            />
          </div>
          <div className="eco-count" role="status" aria-live="polite">
            {labels.showingCount.replace("{shown}", String(filtered.length)).replace("{total}", String(apps.length))}
          </div>
        </div>

        <div className="eco-filters" role="group" aria-label={labels.searchLabel}>
          {labels.categories.map((opt) => (
            <button
              key={opt.id}
              type="button"
              className="eco-filter-btn"
              aria-pressed={category === opt.id}
              onClick={() => setCategory(opt.id)}
            >
              {opt.label}
            </button>
          ))}
        </div>
      </div>

      {filtered.length === 0 ? (
        <p className="eco-count">{labels.empty}</p>
      ) : (
        <div className="eco-grid">
          {filtered.map((app) => (
            <article key={app.id} className="eco-app-card">
              <div className="eco-app-head">
                <h3>{app.name}</h3>
              </div>
              <div className="eco-app-badges">
                {app.category === "seo" && <span className="eco-badge eco-badge-seo">{labels.seoBadge}</span>}
                {app.aiCredits && <span className="eco-badge eco-badge-ai">{labels.aiBadge}</span>}
                {app.featured && app.category !== "seo" && <span className="eco-badge">{labels.featuredBadge}</span>}
              </div>
              <p>{pickTagline(app)}</p>
              {app.href ? (
                app.href.startsWith("http") ? (
                  <a className="eco-app-link" href={app.href} rel="noopener">
                    {labels.openProgram} →
                  </a>
                ) : (
                  <Link className="eco-app-link" href={app.href}>
                    {labels.openProgram} →
                  </Link>
                )
              ) : null}
            </article>
          ))}
        </div>
      )}
    </div>
  );
}
