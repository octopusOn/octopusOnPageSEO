# ADR 0086 — No free browser data sources: search data from APIs only

- Status: accepted
- Date: 2026-11-08
- Replaces: the browser mode of ADR 0064 (SERP Checker, SF4) and ADR 0069 (Keyword Research, KW10), and the free `site:` engines of ADR 0063 (Index Checker).

## Context
Three programs could read Google, Bing, Yandex or DuckDuckGo result pages in a Chrome or Edge window on the user's computer, as a free stand-in for a paid API:
- **SERP Checker:** the provider `browser` ("Browser (attended)"). It was last in every engine's default chain, with a visible window, 30 seconds between searches and 100 pages per engine and day. Consent pages and CAPTCHAs waited for the person.
- **Keyword Research:** the same provider for result pages (KW10). It was opt-in, per engine chain, with its own pause, daily cap, proxy and profile.
- **Index Checker:** the free `site:` engines Google, Yandex, Bing and DuckDuckGo, ticked by default. They opened a visible window and fell back to a plain HTML request.

The owner reports that these modes cause too many errors: CAPTCHAs, consent pages, changed markup, blocked addresses, and Google links hidden behind `/goto`. The results are not what customers expect. The owner decided that every product gets search data through APIs only, on the user's own key or on OctopusOn SEO credits.

## Decision
- **SERP Checker.**
  - The `browser` provider is gone:
    - from the provider list and the default chains (now Google `serper, dataforseo, serpapi`, Bing `dataforseo, serpapi`, Yandex `yandex-cloud, dataforseo, serpapi`);
    - from the `browser` settings section;
    - from the commands `close_browser` and `reset_browser_profile`;
    - from the job status `challenge`.
  - The CLI no longer prints check-page waits.
- **Keyword Research.**
  - The browser provider is gone: `octopuson-kw-app/src/browser.rs`, the `browser` settings section, `Progress.check` and the job's check-page wait.
  - The commands `browser_status` and `reset_browser_profile` are gone, and so is the CLI's `browser` command.
  - Result pages come from DataForSEO, Serper, SerpApi and the Yandex Search API.
- **Index Checker.**
  - The free engines and `ScanConfig.engines` are gone, and so is the CLI's `--engines`.
  - `site:` queries go to Serper and SerpApi (own key or credits), Google Custom Search and Yandex XML.
  - Sitemaps, Wayback, Common Crawl and pasted URL lists stay.
  - A scan with nothing that finds URLs is refused (`FinderError::NoSource`) before anything is stored: no runnable search API, no sitemaps and no pasted URLs. Wayback and Common Crawl only mark URLs another source found, so they do not count.
- **Shared code.**
  - `octopuson_serp` loses `BrowserProvider` (with `BrowserPort`, `BrowserView`, `BrowserPacing`, `Clock`), the `SearchEvent::Challenge` and `Resumed` variants, and `Capabilities::interactive`.
  - `octopuson_render` loses `BrowserSession`, the visible window with a persistent profile.
  - `ProviderError::Blocked` stays: an HTML provider spec can still detect a check page, and it ends the chain.
- **Old settings and data keep working.**
  - Settings files with a `browser` section still load, and the section is ignored.
  - `browser` is dropped from chains, switches and budgets on load and on save, so the chains fall back to the APIs.
  - SERP Checker:
    - Project and request provider lists drop `browser`. A list with nothing left uses the engine's chain.
    - The id `browser` stays reserved: old snapshots carry it, and the parser profiles and `reparse_snapshot` still read their stored pages.
  - Keyword Research: stored result pages (`site_only` included) and kw-store schema 2 stay.
  - Index Checker: old scan files still load. `IndexEngine` keeps `google`, `yandex`, `bing` and `duckduckgo` for their rows.
  - The `browser-profile` folders in the programs' data directories are left alone. Users may delete them.
- **Kept, because they are not a free stand-in for an API:**
  - the Spider rendering the user's own pages with JavaScript (`ChromeRenderer`);
  - the SERP Checker's deep analysis crawling the top results, optionally with JavaScript;
  - PDF printing in the GEO-SEO Platform;
  - account sign-ins that open the default browser;
  - the opt-in free Google and Yandex autocomplete endpoints (plain HTTP, paced, capped);
  - Wayback, Common Crawl and sitemaps.

## Consequences
- Without a key or credits:
  - the SERP Checker cannot check rankings;
  - Keyword Research cannot fetch result pages (lexical clustering still works);
  - the Index Checker finds URLs only in sitemaps and pasted lists (the archives mark them).
- No more CAPTCHA or consent waits, pauses, daily caps, check-page banners or browser profiles. Fewer moving parts and support cases.
- The website seed (`apps/cms/database/seeders/content.json`) and the READMEs say "API only". The live site's CMS content has to be changed in the admin.
- `octopuson-render` (Keyword Research, SERP Checker, Index Checker crates) and `octopuson-serp` (Index Checker) stay listed as dependencies where they are no longer used. Removing them changes `Cargo.lock`, so they go in a later change.
