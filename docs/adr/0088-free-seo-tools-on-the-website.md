# ADR 0088 — Free SEO tools on the website

- Status: accepted
- Date: 2026-11-09
- Builds on: ADR 0073 (the website CMS), the credits gateway (docs/cloud.md) and its shared answer cache (ADR 0079).

## Context
open-seo, which we compared ourselves with, wins visitors with free keyword and backlink checkers. octopuson.com had no such page. Visitors who want a quick answer (how often is a keyword searched, who links to a site) are the people the GEO-SEO Platform is for.

The data is already within reach. The gateway forwards DataForSEO on our own account, and its live connector allows every route such a tool needs (Labs, Backlinks, live result pages). But each of its routes needs a signed-in account, and it sends no CORS headers.

## Decision
- **Four tools.** Chosen by the owner on 2026-11-09:
  - **Keyword checker:** Labs `keyword_overview` with `related_keywords` (10).
  - **Backlink checker:** Backlinks `summary` with `backlinks` (one per domain, 20, 0–100 rank).
  - **Website traffic checker:** Labs `domain_rank_overview` with `ranked_keywords` (10, by traffic).
  - **SERP checker:** the live Google result page, depth 10, desktop.

  The request bodies are the GEO-SEO Platform's.
- **Cost.** About $0.021, $0.041, $0.021 and $0.002 a search.
- **Short answers.** Each tool shows figures and a short list, then a button to the same question in GEO-SEO Platform (`app.octopuson.com/#/keywords?keyword=…&market=tr-tr`).
- **Who pays.** Our DataForSEO account. Free searches charge no one. Their usage rows belong to no account: `user_id` is `free-tools`, `charged_micros` is 0 and the real `upstream_cost_micros` is kept. That way the admin reports show what they cost, and margins show them as a cost.
- **Limits.** Each visitor gets **two free searches a day**, all tools together; the owner asked for "sade 2 sorgulama hakkı".
  - **Daily budget.** The free tools stop once the day's provider cost would pass **$5**. The first refusal of the day is noted on Admin → Support.
  - **Settings.** Both numbers are in Admin → Settings: `freeToolsPerVisitor` and `freeToolsDailyBudgetMicros`. So is `freeToolsEnabled`, which is **off** until an admin opens the tools.
  - **Rate.** Across all visitors, 30 searches a minute and 4 at once.
- **Visitors are counted by address, not stored.** The browser calls `api.octopuson.com/v1/tools/*` directly, with CORS for the site's origins only (`TOOLS_ORIGINS`). The address counted is therefore the one nginx takes from Cloudflare (`CF-Connecting-IP`), and the website needs no shared secret.
  - **Counter.** It lives in the gateway's memory, keyed by `sha256(day salt + address)`. An IPv6 address counts by its /64, and the salt changes every UTC day.
  - **What is kept.** No address is stored, and nothing outlives the day. A restart forgets the counts; the budget still caps the cost.
- **Bot protection: Cloudflare Turnstile.**
  - **Widget.** It runs when the visitor searches (execute mode, interaction only).
  - **Check.** The gateway sends the token to `siteverify` with the visitor's address. It accepts only our hostname and the tool's own action. A failed check pays for nothing.
  - **Keys.** The secret key lives in `cloud.env` (`TURNSTILE_SECRET`) and the public site key in the website's settings (`TURNSTILE_SITE_KEY`). Without them the tools stay closed.
- **Order of checks.** In this order:
  1. the tools are open;
  2. the question is sound (a keyword of 1–80 characters, or a public domain; addresses and local names are refused);
  3. the visitor has a search left;
  4. the gateway is not busy;
  5. Turnstile passes;
  6. the budget covers the search's estimate.

  Only then is the visitor's search taken. When our side fails (a provider refusal, a timeout, a task error), the search is given back.
- **The cache serves visitors too.** A question asked again within its rule's time comes from the shared answer cache. It costs the provider nothing, though it still uses one of the visitor's searches.
- **The website.** The CMS has a new block, `seo_tool` (the tool, texts and an optional call to action).
  - **Pages.** A migration adds the "Free SEO tools" category with a page for each tool, as drafts in four languages: a header, the tool, three explaining sections, an FAQ and a call to action. The owner publishes them.
  - **What the visitor sees.** The block draws the form and results in the browser, with the visitor's searches left today and a line that Turnstile protects it and that what they type goes to our data provider.
- **Logs.** Logs keep metadata only, as everywhere in the gateway: the route, cost and duration, never the keyword or domain.

## Consequences
- **Cost.** At most the daily budget a day, $150 a month at the default. Cache hits lower it.
- **Privacy.** What visitors type is sent to DataForSEO, and their browser talks to Cloudflare. The privacy text must say so before the pages are published (left to the owner).
- **Lost links.** A visitor who follows the platform link signed out loses the `#` part on the way through sign-in. They land on the platform's start page and search again there.
- **Later.** More searches after signing in with an OctopusOn account can come later. The gateway would then count by account instead of address.
