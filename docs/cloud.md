# Account portal and credits gateway

People who don't want their own provider accounts can buy credits in TL at `my.octopuson.com`. The desktop programs then send their paid-source requests through `api.octopuson.com`, which uses our provider accounts and charges the credits. Using one's own keys stays free and local.

```
 browser ──▶ apps/portal   my.octopuson.com   (Next.js 16 + Better Auth: sign-up, credits,
                 │                              tokens, device sign-in, admin panel)
                 ▼
            PostgreSQL ◀── packages/cloud-core (schema, migrations, ledger, connectors, pricing)
                 ▲
                 │
 programs ──▶ apps/gateway  api.octopuson.com  (Hono: catalog, balance, device and one-click
                                                sign-in, /v1/p/<connector>/… forwarding,
                                                /v1/meter for server work, AI templates
                                                and account templates)
```

Both apps share the database and `OCTOPUS_MASTER_KEY`, which seals our provider credentials and device tokens.

**Metered server work.** The web GEO-SEO Platform crawls sites and prints report PDFs on its own server, so it pays for that work by the unit through `POST /v1/meter { sku, units, idempotency_key }` with the account's token. Each account gets the month's free units of every unit first.

| Unit | Price setting (default) | Free each month (default) |
|---|---|---|
| `crawl.page` | `crawlPageMicros` (200 = $0.0002, 200 credits per 1,000 pages at the default credit unit) | `freeCrawlPages` (1,000) |
| `report.pdf` | `reportPdfMicros` (20,000 = $0.02, 20 credits) | `freeReportPdfs` (30) |

- **One transaction.** `meterUsage` locks the wallet, so two batches can never use the same free pages or money.
- **Records.** It writes a `meter_events` row (migration `0004_meter_events`) and a `usage_events` row with connector `server`, so the portal's usage page shows it. A charge also adds a `capture` ledger entry.
- **Retries.** A repeated idempotency key (namespaced by account) returns the first batch's figures and charges nothing.
- **Not enough credits.** The answer is 402 `insufficient_credits` and nothing is recorded.
- **Prices for programs.** `/v1/catalog` lists the prices under `meters`.
- **Admin.** Admin → Settings shows the four settings: the crawl price per 1,000 pages and the PDF price in credits, and the free pages and PDFs a month.

**AI visibility routes.** The seeded DataForSEO connector also allows the GEO-SEO Platform's AI visibility requests:
- `/v3/serp/google/ai_mode/live/advanced` (Google AI Mode);
- `/v3/ai_optimization/*/llm_responses/live` (ChatGPT, Claude, Gemini and Perplexity answers);
- `/v3/ai_optimization/llm_mentions/*/live` (LLM Mentions).

**Holds per route.** A route can reserve its own amount (`"hold_usd"` on the route) instead of the connector's `pricing.hold_usd`; the gateway reserves the matching route's hold before forwarding and charges the real price after. LLM Mentions holds $2, since a task with 1,000 rows costs about $1.10 upstream.

**Shared answer cache** ([ADR 0079](adr/0079-shared-answer-cache.md)). The gateway keeps providers' answers for every account and answers the same question again from the cache, without paying the provider, at a discount (70% by default: the customer pays 30%).
- **Rules.** Each connector's `cache.rules` say how long each route's answers are kept: backlinks 24 hours (time series 72), Labs 7 days, Google Ads volumes 30 days, result pages 12 hours, AI answers 24 hours, LLM Mentions 7 days, Wordstat 30 days. **Every new connector gives every route a rule (`hours: 0` for answers that must stay fresh); a test checks the seeds.**
- **Key.** The question's connector, method, path, sorted query and canonical JSON body (sorted keys, no `tag`, `normalize` fields in lower case), taken before our credentials are added. Who asked is not recorded.
- **Headers.** A kept answer comes with `X-Octopus-Cache: hit`, `X-Octopus-Cache-Age`, the discounted `X-Octopus-Charge-Usd` and `X-Octopus-Full-Charge-Usd`.
  - `Cache-Control: no-cache` asks the provider anew.
  - `X-Octopus-Cache: peek` says for free whether an answer is kept and its price.
- **Storage.** `answer_cache` (migration `0005_answer_cache`), gzip-compressed. Expired and overflowing answers go hourly.
- **Settings.** `cacheEnabled`, `cacheDiscountPct`, `cacheMaxEntryKb`, `cacheMaxTotalMb` in Admin → Settings, and a switch per connector. Admin → Reports shows hits and the provider cost avoided; the usage page labels discounted answers.
- **Existing connectors.** `account-cli.sh cache-rules` gives connectors already in the database the seeds' rules.

**Ahrefs and Semrush (locked).** The GEO-SEO Platform reads Ahrefs API v3 and Semrush API v3 with the user's own keys. The seeds also carry credit connectors for both, but they stay drafts. A connector can only become `active` once `terms.confirmed` is true, and neither provider allows resale today:
- Ahrefs Terms §12.4 and §12.7(a) allow internal use only.
- Semrush's Terms of Service, restriction (a), forbid reselling its data.
- Semrush also forbids caching its data for more than a month.

So both stay locked until the provider's written agreement is recorded in the admin panel (`terms.date`, `terms.note`). Their cache is off with 0-hour rules: answers are never shared between accounts, and `cache-rules` keeps the cache of a seed that has it off switched off.
- **`ahrefs`.** Upstream `https://api.ahrefs.com`, `Authorization: Bearer {secret}`. Allows `GET /v3/site-explorer/*`, `/v3/keywords-explorer/*`, `/v3/serp-overview/serp-overview` and the free `/v3/subscription-info/limits-and-usage` (also the test request). Price: the cost kind `"from": "header"` reads the units Ahrefs reports in `x-api-units-cost-total-actual` × `usd_per_unit` (0.00065, a Lite plan's price per unit; set our plan's). Hold $2.
- **`semrush`.** Upstream `https://api.semrush.com`. Our key goes in the `key` query parameter and the app's own `key` is stripped. Allows `GET /` and `GET /analytics/v1/`, each only for its listed reports:
  - A route's `"query": { "type": [...] }` must match a parameter given exactly once. A second spelling such as `Type=` or `type[]=` is refused.
  - The catalog passes `query` on to the programs.
  - A `csv_lines` connector must list priced reports on every route, so nothing unpriced is forwarded.
- **Semrush prices.** The cost kind `"from": "csv_lines"` counts the CSV answer's data lines (header excluded) × `units_per_line[type]`, plus `units_per_request[type]`, × `usd_per_unit` (0.00005).
  - Domain and keyword reports cost 10 units a line, except `phrase_fullsearch` (keyword ideas) at 20, `domain_organic_organic`, `phrase_related` and `phrase_questions` at 40, `phrase_kdi` at 50 and `domain_domains` at 80.
  - Backlink lists and `backlinks_historical` (links week by week) cost 40 units a line; `backlinks_overview` costs 40 units a request.
  - Holds: $1, or $3 for `/analytics/v1/`.
- **Semrush errors.** Semrush answers errors as plain text (`pricing.text_error`, `ERROR <n> :: …`).
  - `ERROR 50 :: NOTHING FOUND` is an empty answer: passed on and free.
  - Codes about our key, units and plan (120, 122, 130–135; 132 is "API units balance is zero") are answered as 503 like a refused key, and noted on the admin's support page. Check them against Semrush's error table before activating.
  - Other errors are passed on and not charged.

Queued `task_post` requests and the LLM Scraper stay closed. `seed` adds only missing connectors. `account-cli.sh routes` gives connectors already in the database the seeds' routes they lack: a new version with them added after their own, never removing or changing one. GEO-SEO Platform 0.2.0 needs Google Maps result pages (`/v3/serp/google/maps/live/advanced`), the business profile and listings (`/v3/business_data/google/my_business_info/live`, `/v3/business_data/business_listings/search/live`) and Labs' category names (`GET /v3/dataforseo_labs/categories`). Assistants asked with the user's own OpenAI, Anthropic, Gemini or Perplexity key never pass through the gateway.

## Running locally

Requirements: Node 22.18 or newer (the gateway and the CLI run their TypeScript directly) and pnpm. CI uses Node 26.

1. Copy `apps/portal/.env.example` to `apps/portal/.env.local` and `apps/gateway/.env.example` to `apps/gateway/.env.local`. Use the same `DATABASE_URL` and `OCTOPUS_MASTER_KEY` (`openssl rand -base64 32`) in both.
2. Prepare the database: `cd packages/cloud-core && DATABASE_URL=… node src/cli.ts seed` applies the migrations and adds the connectors as drafts.
3. Start `pnpm --filter @octopusseo/portal dev` (port 3030) and `pnpm --filter @octopusseo/gateway dev` (port 8787).
4. Sign up, then make the account an admin with `node src/cli.ts promote you@example.com`. The admin panel asks for two-step sign-in (TOTP) first.

Without `SMTP_URL`, development prints the e-mails (verification, password reset) to the console. In production, sign-up fails without it, because the verification e-mail cannot be sent.

Tests: `pnpm --filter @octopusseo/cloud-core check`, `pnpm --filter @octopusseo/gateway check`, `pnpm --filter @octopusseo/portal check`. They run on PGlite; with `TEST_DATABASE_URL` set, the ledger's parallel-spending test also runs on a real PostgreSQL server.

## Languages

The portal speaks every language the CMS lists as active that also has a messages file. Nothing in the code names a language.

- **Texts.** `apps/portal/messages/<code>.json`, one file per language with the same keys (tr.json is the reference; a test checks the others). Each file also names its language (`language`) and translates the address segments (`routes`).
- **Languages and default.** From the CMS (`CMS_API_URL`, `/api/v1/languages`), cached for a minute. The CMS's default language is the portal's default; a visitor's last language is remembered in the `lang` cookie. Without the CMS, every messages file is offered.
- **Addresses.** Every page lives under its language with translated segments: `/tr/kredi/onay`, `/en/credits/confirm`, `/de/credits/bezahlen`. The folders under `app/[lang]` carry the English route names (`src/i18n/routes.ts`). `src/proxy.ts` redirects addresses without a language (the old `/giris`, the programs' `/cihaz`) and addresses in another language or in English to the right one, and checks the session cookie. `next.config.ts` rewrites each language's addresses to the folders; it reads the messages files when the portal is built.
- **Links in code.** `const { t, url } = await getDictionary()` in server code and `useUrl()` in client components: `url("credits/confirm", {}, { amount })`. Server code that cannot know the language (payment callbacks, `/baglan`) redirects to the English route name without a language (`/credits/result`), which the proxy sends on in the visitor's language.
- **Legal texts.** From the CMS (pages of type `legal`, see [cms.md](cms.md#data-model)), with the seller's details from the portal's `COMPANY_*` settings. `LEGAL_LANGUAGE` (Turkish unless set) is the binding language; the others carry a translation note.
- **E-mails.** Sent in the language of the page the request came from (the `lang` cookie).

To add a language: add it in the CMS admin, copy `messages/en.json` to `messages/<code>.json` and translate it (keep the keys and `{placeholders}`), translate the legal texts in the CMS, then deploy.

## Deploying

Both apps run on the same Contabo server as the website (207.180.209.30, managed by CloudPanel alongside other sites; see [cms.md](cms.md#deploying)). Cloudflare sits in front with SSL mode "Full", so the origin's self-signed `octopuson.com` certificate is enough for both subdomains.

| Part | Where |
|---|---|
| Code | `/home/octopuson/octopusOnPageSEO`, the clone the website uses (site user `octopuson`) |
| Portal | `octopuson-portal.service` runs the Next.js standalone server on `127.0.0.1:3030` from `/home/octopuson/portal-releases/current` |
| Gateway | `octopuson-gateway.service` runs `node src/main.ts` in `apps/gateway` on `127.0.0.1:8787` |
| nginx | `/etc/nginx/sites-enabled/octopuson-account.conf`, a hand-written file (not a CloudPanel site) with both server blocks |
| Settings | `/etc/octopuson/cloud.env` (shared) and `/etc/octopuson/portal.env`, owned by root, mode 600 |
| Database | PostgreSQL 16 on the server, database `octopus`, role `octopuson`, reached over the local socket without a password (peer authentication) |
| Logs | `journalctl -u octopuson-portal` / `-u octopuson-gateway`; nginx writes `/home/octopuson/logs/nginx/my-*.log` and `api-*.log` |

The units and the nginx file are kept in [`deploy/account`](../deploy/account). Node is the server's `/opt/node-v22.23.3-linux-x64`, the same as the website's. The portal reads its languages and legal texts from the CMS at `127.0.0.1:8095` (`CMS_API_URL` in the unit), so when both changed, deploy the CMS first (`scripts/deploy-website.sh`).

### Settings

`/etc/octopuson/cloud.env`, read by both services and by `scripts/account-cli.sh`:

```bash
DATABASE_URL=postgresql://octopuson@/octopus?host=/var/run/postgresql
OCTOPUS_MASTER_KEY=<openssl rand -base64 32>
```

The free SEO tools need Cloudflare Turnstile's secret key here, `TURNSTILE_SECRET=…` (Cloudflare → Turnstile → the octopuson.com widget); without it they stay closed. `TOOLS_ORIGINS` changes the website origins allowed to call them.

Our provider credentials can live here too instead of the admin panel, one line each, `CONNECTOR_<ID>_<NAME>` (upper case, dashes as underscores); they win over credentials saved in the panel, which then shows "from the server settings":

```bash
CONNECTOR_DATAFORSEO_CREDENTIALS=login:API-password
CONNECTOR_SERPER_API_KEY=…
CONNECTOR_SERPAPI_API_KEY=…
CONNECTOR_YANDEX_SEARCH_API_KEY=…
CONNECTOR_YANDEX_SEARCH_FOLDER_ID=b1g…
CONNECTOR_WORDSTAT_API_KEY=…
CONNECTOR_WORDSTAT_FOLDER_ID=b1g…
```

`/etc/octopuson/portal.env` holds `BETTER_AUTH_SECRET` (`openssl rand -base64 32`) and the rest of `apps/portal/.env.example`: `SMTP_URL`, `MAIL_FROM`, the payment provider, Paraşüt and the `COMPANY_*` lines. Leave `LEGAL_APPROVED=0` until a lawyer has approved the texts; until then the legal pages carry a draft banner. The addresses (`BETTER_AUTH_URL`, `PORTAL_URL`), ports and `TRUST_PROXY=1` are set in the units.

Things to know about the master key:
- It cannot be replaced: without it, the stored provider credentials and every desktop sign-in are lost. Keep a copy outside the server.
- Both services must see the same key, which is why it lives in the shared file.

**Support.** `POST /v1/support { message, context: { program, version, page, error } }` (signed in, at most 10 an hour per account) keeps a message the programs send from an error's "report to support" button. When a provider refuses our own account (401, 402 or 403, such as a spent DataForSEO balance), the gateway notes it once per half hour per connector with the provider's reason. Both appear under Admin → Support (the audit log's `support.message` and `connector.upstream_problem` entries).

**Free SEO tools** ([ADR 0088](adr/0088-free-seo-tools-on-the-website.md)). octopuson.com's keyword, backlink, website traffic and SERP checkers ask the gateway from the visitor's browser, without an account.
- **Endpoints.**
  - `GET /v1/tools` returns `{ enabled, per_day, left, resets_in, tools, markets }` for the calling address.
  - `POST /v1/tools/<keyword|backlinks|traffic|serp> { q, market, token }` answers one search with a short `result`, plus `cached` and `left`.
  - CORS allows only `TOOLS_ORIGINS` (default `https://octopuson.com,https://www.octopuson.com`).
- **Order of checks.** Open, then a sound question, then the visitor's searches left, then 30 a minute and 4 at once, then Cloudflare Turnstile (`TURNSTILE_SECRET`; our hostname and the tool's action), then the day's budget. Only then is the search taken.
- **When our side fails.** A provider refusal, timeout or task error gives the search back and answers 503 `unavailable`.
- **Who pays.** DataForSEO is asked on our account through the shared cache (`askFree` in `proxy.ts`). The usage rows have `user_id` `free-tools`, nothing charged and the real provider cost.
- **Settings.** Admin → Settings: `freeToolsEnabled` (off by default), `freeToolsPerVisitor` (2) and `freeToolsDailyBudgetMicros` (5,000,000 = $5 of provider cost).
- **Admin views.** Admin → Overview shows today's cost against the budget. Admin → Support notes the first time a day the budget stops the tools (`free_tools.budget_reached`).
- **Visitor counts.** Visitors are counted in memory by a daily-salted digest of their address (IPv6 by /64), never stored.

**Prices in dollars.** When buyers pay by hand into a dollar account (`TRANSFER_CURRENCY=USD`) or through Payoneer, credits are sold in US dollars: the packages, minimum and first-purchase cap are the `…UsdCents` settings (Admin → Settings; $10, $25, $50 and $100 by default, VAT included), and credits follow straight from the dollars with no exchange margin. A dollar order's `package_id` is `usd:<cents>`; its lira fields hold the equivalent at the bank's rate for invoices and the books. iyzico and PayTR sell in lira.

**Payments by bank transfer.** `PAYMENT_PROVIDER=transfer` with `TRANSFER_HOLDER`, `TRANSFER_IBAN`, optionally `TRANSFER_BANK` and `TRANSFER_CURRENCY` (`TRY`, or `USD` for a dollar account: the order's lira at its rate, rounded up to the cent) sells credits without a card processor. The buyer confirms an amount as usual and gets the bank details with the order's reference (`OCT…`) to write in the description; the order waits. When the money arrives, Admin → Orders → **Transfer received** marks it paid, adds its credits once and hands the invoice to Paraşüt (payment type EFT/HAVALE) or to the accountant; **Cancel** closes a transfer that will not come. `PAYONEER_LINK` (a Payoneer payment link, from Payoneer → Receive → Request a payment) adds Payoneer beside the bank, or alone: the buyer opens the link and pays the order's dollars by card, bank or PayPal with the reference in the description, and **Payoneer payment received** marks the order paid, recorded as a Payoneer sale. `EMAIL_VERIFICATION=off` lets accounts in without confirming their address, while no SMTP server is set up.

After changing a settings file, restart the service that reads it: `systemctl restart octopuson-portal` (and `octopuson-gateway` for `cloud.env`).

**AI templates and account templates (ADR 0091).**
- **Writing a template.** `POST /v1/ai/log-template { prompt, language, bots }` has Claude Opus 5.5 write a Log Analyser report template. The gateway asks Claude itself through the server-only connector `anthropic`; the apps cannot forward to it. It checks the answer against the filter form's rules and charges the tokens used, at the `tokens` rates plus the markup, only when the answer is usable. `GET /v1/ai/log-template` says whether it is open and about what one costs.
- **Activating it.** The connector is seeded as a draft (`account-cli.sh seed`). Activate it in the admin panel once `api_key` (an Anthropic API key) is entered and the terms are confirmed.
- **Account templates.** `GET` and `POST /v1/templates/log-analyser`, plus `POST …/remove`, list, keep and forget the account's templates (migration `0006_account_templates`). They are free.

### Updating

After pushing to `main`, run on the server as root:

```bash
bash /home/octopuson/octopusOnPageSEO/scripts/deploy-account.sh
```

The script:
1. pulls `main` and installs the portal's and the gateway's dependencies;
2. applies the database migrations;
3. builds the portal and copies the build to a new directory in `/home/octopuson/portal-releases`, so the build never touches the running server;
4. refreshes the systemd units from `deploy/account` when they changed;
5. restarts both services, keeps the three newest releases and checks the sign-in page and `/health`.

To roll back the portal, point `current` at an older release and restart it:

```bash
ln -sfn 20261018-213000 /home/octopuson/portal-releases/current && systemctl restart octopuson-portal
```

Database chores run with the services' settings through `scripts/account-cli.sh`:

```bash
bash /home/octopuson/octopusOnPageSEO/scripts/account-cli.sh seed                      # add missing connectors as drafts
bash /home/octopuson/octopusOnPageSEO/scripts/account-cli.sh promote you@example.com   # make a signed-up account an admin
bash /home/octopuson/octopusOnPageSEO/scripts/account-cli.sh adjust you@example.com 5000 "reason"   # add credits by hand (negative takes), audited
bash /home/octopuson/octopusOnPageSEO/scripts/account-cli.sh cache-rules               # give existing connectors the seeds' cache rules
bash /home/octopuson/octopusOnPageSEO/scripts/account-cli.sh routes                    # give existing connectors the seeds' routes they lack
```

### First installation

What was done once on the server, in this order:

1. **Database.** As root: `sudo -u postgres createuser octopuson` and `sudo -u postgres createdb -O octopuson octopus`. The role has no password; Ubuntu's `pg_hba.conf` lets the `octopuson` system user in over the socket.
2. **Settings.** `mkdir -m 700 /etc/octopuson`, then the two files above with `chmod 600`. The secrets were generated on the server with `openssl rand -base64 32`.
3. **Services.** `install -m 644 deploy/account/*.service /etc/systemd/system/`, `systemctl daemon-reload`, `systemctl enable octopuson-portal octopuson-gateway`.
4. **nginx.** Copy `deploy/account/octopuson-account.conf` to `/etc/nginx/sites-enabled/`, then `nginx -t && systemctl reload nginx`. Keep a copy of any changed nginx file in `/root/nginx-backup/` first.
5. **Deploy.** `scripts/deploy-account.sh`, then `account-cli.sh seed` once.
6. **DNS.** In Cloudflare, proxied `A` records for `my` and `api` pointing at 207.180.209.30.

### nginx notes

- The visitor's address comes from Cloudflare's `CF-Connecting-IP`, trusted only on connections from Cloudflare's published ranges. The server's `nginx.conf` takes `X-Real-IP` from any address, so the file matches on `$realip_remote_addr`. If Cloudflare publishes new ranges (<https://www.cloudflare.com/ips/>), update the `geo` block.
- The services receive that address as the only `X-Forwarded-For` entry. Better Auth's rate limits and the gateway's per-address limits depend on it.
- The access logs leave out query strings and referrers, because those can carry verification links, device codes and search terms. The gateway's own log keeps metadata only.

### Backups

Back up the `octopus` database (`sudo -u postgres pg_dump -Fc octopus > …`) and `/etc/octopuson`. The orders and invoices must be kept for the tax law's retention period.
