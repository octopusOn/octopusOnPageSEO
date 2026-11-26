// The first connectors, all drafts: each is activated in the admin panel only after the
// provider's written permission to resell is recorded and our credentials are entered.
//
// Rule for every connector (ADR 0079): each route has a cache rule saying how long its answers
// are kept for every account, 0 hours for answers that must always be fresh. Times follow how
// fast the data changes: result pages half a day, backlinks a day, Labs a week, monthly volumes
// a month.
//
// Ahrefs and Semrush stay drafts until each gives written permission to resell: their public
// terms allow internal use only. Their answers are never shared between accounts (cache off,
// 0 hours), and Semrush also forbids keeping its data longer than a month.

import { type ConnectorInput, connectorSchema } from "./connector.ts";
import type { Db } from "./db/client.ts";
import { getConnector, saveConnector } from "./plugins.ts";

export const SEED_CONNECTORS: ConnectorInput[] = [
  {
    id: "dataforseo",
    name: "DataForSEO",
    description: "Google, Bing and Yandex result pages, keyword volumes and ideas, Labs data, autocomplete and backlink reports.",
    upstream: "https://api.dataforseo.com",
    auth: { type: "basic", secret: "credentials" },
    routes: [
      { method: "POST", path: "/v3/serp/*/organic/live/*" },
      { method: "POST", path: "/v3/serp/google/autocomplete/live/advanced" },
      { method: "POST", path: "/v3/keywords_data/google_ads/*/live" },
      { method: "POST", path: "/v3/dataforseo_labs/google/*/live" },
      // Every live Backlinks report: summary, backlinks, referring domains, anchors, pages,
      // new and lost over time, bulk ranks and intersections (the GEO-SEO Platform).
      { method: "POST", path: "/v3/backlinks/*/live" },
      { method: "POST", path: "/v3/serp/google/ai_mode/live/advanced" },
      { method: "POST", path: "/v3/ai_optimization/*/llm_responses/live" },
      // $0.10 a task plus $0.001 a row: up to 1,000 rows cost more than the usual hold.
      { method: "POST", path: "/v3/ai_optimization/llm_mentions/*/live", hold_usd: 2 },
      // Local SEO (the GEO-SEO Platform 0.2.0): map points checked by hand, the business's
      // profile and the businesses around it.
      { method: "POST", path: "/v3/serp/google/maps/live/advanced" },
      { method: "POST", path: "/v3/business_data/google/my_business_info/live" },
      { method: "POST", path: "/v3/business_data/business_listings/search/live" },
      // The names of Labs' categories, free.
      { method: "GET", path: "/v3/dataforseo_labs/categories" },
    ],
    // Account data and asynchronous tasks (task ids are readable by anyone on our account).
    deny: ["/v3/appendix/**", "/v3/**/task_get/**", "/v3/**/task_post", "/v3/**/tasks_ready", "/v3/**/tasks_fixed"],
    pricing: {
      cost: { from: "json", path: "$.cost" },
      hold_usd: 0.5,
      error: { path: "$.tasks[0].status_code", ok: [20000] },
    },
    limits: { rpm: 120, concurrency: 6, timeout_s: 120, max_body_kb: 512 },
    cache: {
      enabled: true,
      normalize: ["keyword", "keywords", "target", "targets"],
      rules: [
        // Backlink profiles barely move within a day; their history is daily.
        { path: "/v3/backlinks/timeseries_*/live", hours: 72 },
        { path: "/v3/backlinks/*/live", hours: 24 },
        // Labs databases are updated about monthly.
        { path: "/v3/dataforseo_labs/google/*/live", hours: 168 },
        // Google Ads volumes are monthly figures.
        { path: "/v3/keywords_data/google_ads/*/live", hours: 720 },
        { path: "/v3/serp/google/autocomplete/live/advanced", hours: 168 },
        { path: "/v3/serp/google/ai_mode/live/advanced", hours: 24 },
        // Rankings are read once a day: the same day's page.
        { path: "/v3/serp/*/organic/live/*", hours: 12 },
        { path: "/v3/ai_optimization/llm_mentions/*/live", hours: 168 },
        { path: "/v3/ai_optimization/*/llm_responses/live", hours: 24 },
        // A map point is read like a result page; a business's profile and its neighbours change
        // slowly.
        { path: "/v3/serp/google/maps/live/advanced", hours: 12 },
        { path: "/v3/business_data/*/*/live", hours: 168 },
        // Category names change with Labs' rare taxonomy updates.
        { path: "/v3/dataforseo_labs/categories", hours: 720 },
      ],
    },
    terms: { confirmed: false, note: "Ask DataForSEO to confirm in writing that reselling through OctopusOn SEO credits is allowed." },
    status: "draft",
    test: {
      method: "POST",
      path: "/v3/serp/google/organic/live/advanced",
      body: [{ keyword: "kahve", location_code: 2792, language_code: "tr", depth: 10 }],
    },
    balance: { method: "GET", path: "/v3/appendix/user_data", value: "$.tasks[0].result[0].money.balance", unit: "USD", warn_below: 20 },
  },
  {
    id: "serpapi",
    name: "SerpApi",
    description: "Google, Bing and Yandex result pages and Google autocomplete.",
    upstream: "https://serpapi.com",
    auth: { type: "query", param: "api_key", secret: "api_key" },
    strip_query: ["api_key"],
    routes: [{ method: "GET", path: "/search.json" }],
    // The archive returns earlier searches made on our account.
    deny: ["/searches/**", "/account.json", "/account"],
    pricing: {
      cost: { from: "fixed", usd: 0.015 },
      hold_usd: 0.05,
      error: { path: "$.search_metadata.status", ok: ["Success"] },
    },
    limits: { rpm: 60, concurrency: 4, timeout_s: 90, max_body_kb: 16 },
    cache: { enabled: true, normalize: ["q"], rules: [{ path: "/search.json", hours: 12 }] },
    terms: { confirmed: false, note: "SerpApi terms (section 2) require express written permission to resell." },
    status: "draft",
    test: { method: "GET", path: "/search.json", query: { engine: "google", q: "kahve", gl: "tr", hl: "tr" } },
    balance: { method: "GET", path: "/account.json", value: "$.total_searches_left", unit: "searches", warn_below: 500 },
  },
  {
    id: "serper",
    name: "Serper",
    description: "Google web, image search and autocomplete.",
    upstream: "https://google.serper.dev",
    auth: { type: "header", name: "X-API-KEY", template: "{secret}", secret: "api_key" },
    routes: [
      { method: "POST", path: "/search" },
      { method: "POST", path: "/images" },
      { method: "POST", path: "/autocomplete" },
    ],
    pricing: { cost: { from: "credits", path: "$.credits", usd_per_credit: 0.001 }, hold_usd: 0.02 },
    limits: { rpm: 120, concurrency: 6, timeout_s: 60, max_body_kb: 16 },
    cache: {
      enabled: true,
      normalize: ["q"],
      rules: [
        { path: "/search", hours: 12 },
        { path: "/images", hours: 12 },
        { path: "/autocomplete", hours: 168 },
      ],
    },
    terms: { confirmed: false, note: "Serper's data licence restricts use by end users; ask for written permission." },
    status: "draft",
    test: { method: "POST", path: "/search", body: { q: "kahve", gl: "tr", hl: "tr" } },
  },
  {
    id: "yandex-search",
    name: "Yandex Search API",
    description: "Yandex web and image result pages (yandex.com.tr and other Yandex sites).",
    upstream: "https://searchapi.api.cloud.yandex.net",
    auth: { type: "header", name: "Authorization", template: "Api-Key {secret}", secret: "api_key" },
    inject: [{ type: "json_field", field: "folderId", secret: "folder_id" }],
    routes: [
      { method: "POST", path: "/v2/web/search" },
      { method: "POST", path: "/v2/image/search" },
    ],
    pricing: { cost: { from: "fixed", usd: 0.004 }, hold_usd: 0.05 },
    limits: { rpm: 60, concurrency: 4, timeout_s: 60, max_body_kb: 16 },
    cache: {
      enabled: true,
      normalize: ["queryText"],
      rules: [
        { path: "/v2/web/search", hours: 12 },
        { path: "/v2/image/search", hours: 12 },
      ],
    },
    terms: { confirmed: false, note: "Yandex ties results to use in the customer's product; ask Yandex about reselling." },
    status: "draft",
  },
  {
    id: "wordstat",
    name: "Yandex Wordstat",
    description: "Yandex search counts: top requests, dynamics and regions.",
    upstream: "https://searchapi.api.cloud.yandex.net",
    auth: { type: "header", name: "Authorization", template: "Api-Key {secret}", secret: "api_key" },
    inject: [{ type: "json_field", field: "folderId", secret: "folder_id" }],
    routes: [
      { method: "POST", path: "/v2/wordstat/topRequests" },
      { method: "POST", path: "/v2/wordstat/dynamics" },
      { method: "POST", path: "/v2/wordstat/regions" },
      { method: "POST", path: "/v2/wordstat/getRegionsTree" },
    ],
    pricing: { cost: { from: "fixed", usd: 0.00016 }, hold_usd: 0.01 },
    limits: { rpm: 30, concurrency: 2, timeout_s: 60, max_body_kb: 16 },
    // Wordstat counts are monthly.
    cache: { enabled: true, normalize: ["phrase"], rules: [{ path: "/v2/wordstat/*", hours: 720 }] },
    terms: { confirmed: false, note: "Ask Yandex whether Wordstat data may be resold." },
    status: "draft",
  },
  {
    id: "ahrefs",
    name: "Ahrefs",
    description: "Ahrefs Site Explorer, Keywords Explorer and SERP overview: backlinks, referring domains, organic keywords, traffic and keyword metrics.",
    upstream: "https://api.ahrefs.com",
    auth: { type: "header", name: "Authorization", template: "Bearer {secret}", secret: "api_key" },
    routes: [
      { method: "GET", path: "/v3/site-explorer/*" },
      { method: "GET", path: "/v3/keywords-explorer/*" },
      { method: "GET", path: "/v3/serp-overview/serp-overview" },
      // Free: our plan's units used and left.
      { method: "GET", path: "/v3/subscription-info/limits-and-usage" },
    ],
    pricing: {
      // Ahrefs takes API units per request (at least 50, more for more rows and fields) and says
      // how many in a header. $0.00065 is a Lite plan's price per unit: set our plan's.
      cost: { from: "header", name: "x-api-units-cost-total-actual", usd_per_unit: 0.00065 },
      hold_usd: 2,
    },
    limits: { rpm: 60, concurrency: 4, timeout_s: 60, max_body_kb: 16 },
    cache: { enabled: false, normalize: [], rules: [{ path: "/v3/**", hours: 0 }] },
    terms: {
      confirmed: false,
      note: "Ahrefs Terms §12.4 and §12.7(a) allow internal use only; reselling through OctopusOn SEO credits needs a written agreement with Ahrefs.",
    },
    status: "draft",
    test: { method: "GET", path: "/v3/subscription-info/limits-and-usage" },
  },
  {
    id: "semrush",
    name: "Semrush",
    description: "Semrush domain, keyword and backlink reports: rankings and their history, organic keywords and pages, competitors, keyword difficulty and referring domains.",
    upstream: "https://api.semrush.com",
    auth: { type: "query", param: "key", secret: "api_key" },
    strip_query: ["key"],
    routes: [
      // Domain and keyword reports, one report per `type`.
      {
        method: "GET",
        path: "/",
        query: {
          type: [
            "domain_rank",
            "domain_rank_history",
            "domain_organic",
            "domain_organic_organic",
            "domain_organic_unique",
            "domain_domains",
            "phrase_this",
            "phrase_these",
            "phrase_fullsearch",
            "phrase_related",
            "phrase_questions",
            "phrase_kdi",
            "phrase_organic",
          ],
        },
      },
      // Backlink reports: 40 units a line, so 1,000 lines cost $2 upstream ($2.70 with the markup).
      {
        method: "GET",
        path: "/analytics/v1/",
        query: { type: ["backlinks_overview", "backlinks", "backlinks_refdomains", "backlinks_anchors", "backlinks_historical"] },
        hold_usd: 3,
      },
    ],
    pricing: {
      // Semrush takes API units per line of its CSV answer, a set number per report.
      cost: {
        from: "csv_lines",
        param: "type",
        units_per_line: {
          domain_rank: 10,
          domain_rank_history: 10,
          domain_organic: 10,
          domain_organic_organic: 40,
          domain_organic_unique: 10,
          domain_domains: 80,
          phrase_this: 10,
          phrase_these: 10,
          phrase_fullsearch: 20,
          phrase_related: 40,
          phrase_questions: 40,
          phrase_kdi: 50,
          phrase_organic: 10,
          backlinks: 40,
          backlinks_refdomains: 40,
          backlinks_anchors: 40,
          backlinks_historical: 40,
        },
        units_per_request: { backlinks_overview: 40 },
        usd_per_unit: 0.00005,
      },
      hold_usd: 1,
      // `ERROR 50 :: NOTHING FOUND` is an empty answer; 120 to 135 are about our key, units and plan
      // (132: no units left). Check the codes against Semrush's error table before activating.
      text_error: { prefix: "ERROR", empty: [50], account: [120, 122, 130, 131, 132, 133, 134, 135] },
    },
    limits: { rpm: 120, concurrency: 4, timeout_s: 60, max_body_kb: 16 },
    cache: {
      enabled: false,
      normalize: [],
      rules: [
        { path: "/", hours: 0 },
        { path: "/analytics/v1/", hours: 0 },
      ],
    },
    terms: {
      confirmed: false,
      note: "Semrush Terms of Service restriction (a) bans reselling its data, and data may not be cached for more than 1 month; reselling through OctopusOn SEO credits needs a written agreement with Semrush.",
    },
    status: "draft",
    test: {
      method: "GET",
      path: "/",
      query: { type: "domain_rank", domain: "octopuson.com", database: "tr", export_columns: "Dn,Rk,Or,Ot,Oc" },
    },
  },
  {
    // Managed Anthropic Claude connector for OctopusOn Credits (Log Analyser templates + unified AI Chat).
    id: "anthropic",
    name: "Claude (Anthropic)",
    category: "ai",
    description: "Claude models for OctoAgentBrowser, OctoPDF, OctoMind, Log Analyser, and all OctopusOn apps.",
    upstream: "https://api.anthropic.com",
    // The Anthropic SDK sends the key itself (as x-api-key); this names the secret.
    auth: { type: "header", name: "x-api-key", template: "{secret}", secret: "api_key" },
    server_only: true,
    routes: [{ method: "POST", path: "/v1/messages" }],
    pricing: {
      cost: {
        from: "tokens",
        models: {
          "claude-opus-5-5": { input: 4, output: 20, cache_write: 5, cache_read: 0.2 },
          "claude-opus-5": { input: 5, output: 25, cache_write: 6.25, cache_read: 0.5 },
          "claude-opus-4-8": { input: 5, output: 25, cache_write: 6.25, cache_read: 0.5 },
          "claude-opus-4-6": { input: 5, output: 25, cache_write: 6.25, cache_read: 0.5 },
          "claude-sonnet-5-5": { input: 2, output: 10, cache_write: 2.5, cache_read: 0.1 },
          "claude-sonnet-5": { input: 3, output: 15, cache_write: 3.75, cache_read: 0.3 },
          "claude-sonnet-4-6": { input: 3, output: 15, cache_write: 3.75, cache_read: 0.3 },
          "claude-haiku-5-5": { input: 0.1, output: 0.5, cache_write: 0.125, cache_read: 0.01 },
          "claude-haiku-4-5": { input: 1, output: 5, cache_write: 1.25, cache_read: 0.1 },
          "claude-opus-4-1": { input: 15, output: 75, cache_write: 18.75, cache_read: 1.5 },
          "claude-sonnet-4-5": { input: 3, output: 15, cache_write: 3.75, cache_read: 0.3 },
          "claude-3-5-haiku": { input: 0.8, output: 4, cache_write: 1, cache_read: 0.08 },
        },
        default: { input: 5, output: 25, cache_write: 6.25, cache_read: 0.5 },
      },
      hold_usd: 0.3,
    },
    limits: { rpm: 30, concurrency: 4, timeout_s: 120, max_body_kb: 512 },
    cache: { enabled: false, normalize: [], rules: [{ path: "/v1/messages", hours: 0 }] },
    terms: {
      confirmed: false,
      note: "Anthropic Commercial Terms: confirm and list Anthropic as a data processor in the privacy text before activating.",
    },
    status: "draft",
  },
  {
    id: "openai",
    name: "OpenAI (ChatGPT)",
    category: "ai",
    description: "GPT-5, GPT-4.1, GPT-4o and o-series models across all OctopusOn applications using shared credits.",
    upstream: "https://api.openai.com",
    auth: { type: "header", name: "Authorization", template: "Bearer {secret}", secret: "api_key" },
    server_only: true,
    routes: [{ method: "POST", path: "/v1/chat/completions" }],
    pricing: {
      cost: {
        from: "tokens",
        models: {
          "gpt-5": { input: 1.25, output: 10, cache_write: 0, cache_read: 0.125 },
          "gpt-5-mini": { input: 0.25, output: 2, cache_write: 0, cache_read: 0.025 },
          "gpt-5-nano": { input: 0.05, output: 0.4, cache_write: 0, cache_read: 0.005 },
          "gpt-4.1": { input: 2, output: 8, cache_write: 0, cache_read: 0.5 },
          "gpt-4.1-mini": { input: 0.4, output: 1.6, cache_write: 0, cache_read: 0.1 },
          "gpt-4o": { input: 2.5, output: 10, cache_write: 0, cache_read: 1.25 },
          "gpt-4o-mini": { input: 0.15, output: 0.6, cache_write: 0, cache_read: 0.075 },
          o3: { input: 2, output: 8, cache_write: 0, cache_read: 0.5 },
          "o4-mini": { input: 1.1, output: 4.4, cache_write: 0, cache_read: 0.275 },
        },
        default: { input: 2.5, output: 10, cache_write: 0, cache_read: 0.5 },
      },
      hold_usd: 0.25,
    },
    limits: { rpm: 60, concurrency: 6, timeout_s: 120, max_body_kb: 512 },
    cache: { enabled: false, normalize: [], rules: [{ path: "/v1/chat/completions", hours: 0 }] },
    terms: {
      confirmed: false,
      note: "Confirm OpenAI API commercial terms and add OpenAI as a processor before activating.",
    },
    status: "draft",
  },
  {
    id: "google",
    name: "Google Gemini",
    category: "ai",
    description: "Gemini 2.5 Pro, Flash and Flash-Lite with 1M context across OctopusOn apps.",
    upstream: "https://generativelanguage.googleapis.com",
    auth: { type: "header", name: "x-goog-api-key", template: "{secret}", secret: "api_key" },
    server_only: true,
    routes: [{ method: "POST", path: "/v1beta/models/*" }],
    pricing: {
      cost: {
        from: "tokens",
        models: {
          "gemini-2.5-pro": { input: 1.25, output: 10, cache_write: 0, cache_read: 0.31 },
          "gemini-2.5-flash": { input: 0.3, output: 2.5, cache_write: 0, cache_read: 0.075 },
          "gemini-2.5-flash-lite": { input: 0.1, output: 0.4, cache_write: 0, cache_read: 0.025 },
        },
        default: { input: 1.25, output: 10, cache_write: 0, cache_read: 0.31 },
      },
      hold_usd: 0.25,
    },
    limits: { rpm: 60, concurrency: 6, timeout_s: 120, max_body_kb: 512 },
    cache: { enabled: false, normalize: [], rules: [{ path: "/v1beta/models/*", hours: 0 }] },
    terms: {
      confirmed: false,
      note: "Confirm Google Gemini API paid terms before activating.",
    },
    status: "draft",
  },
  {
    id: "xai",
    name: "xAI (Grok)",
    category: "ai",
    description: "Grok 4 and Grok 3 Mini models via OctopusOn Credits.",
    upstream: "https://api.x.ai",
    auth: { type: "header", name: "Authorization", template: "Bearer {secret}", secret: "api_key" },
    server_only: true,
    routes: [{ method: "POST", path: "/v1/chat/completions" }],
    pricing: {
      cost: {
        from: "tokens",
        models: {
          "grok-4": { input: 3, output: 15, cache_write: 0, cache_read: 0.75 },
          "grok-3-mini": { input: 0.3, output: 0.5, cache_write: 0, cache_read: 0.075 },
        },
        default: { input: 3, output: 15, cache_write: 0, cache_read: 0.75 },
      },
      hold_usd: 0.25,
    },
    limits: { rpm: 40, concurrency: 4, timeout_s: 120, max_body_kb: 512 },
    cache: { enabled: false, normalize: [], rules: [{ path: "/v1/chat/completions", hours: 0 }] },
    terms: { confirmed: false, note: "Confirm xAI API commercial terms before activating." },
    status: "draft",
  },
  {
    id: "deepseek",
    name: "DeepSeek",
    category: "ai",
    description: "DeepSeek V3 Chat and R1 Reasoner via OctopusOn Credits.",
    upstream: "https://api.deepseek.com",
    auth: { type: "header", name: "Authorization", template: "Bearer {secret}", secret: "api_key" },
    server_only: true,
    routes: [{ method: "POST", path: "/v1/chat/completions" }],
    pricing: {
      cost: {
        from: "tokens",
        models: {
          "deepseek-chat": { input: 0.27, output: 1.1, cache_write: 0, cache_read: 0.07 },
          "deepseek-reasoner": { input: 0.55, output: 2.19, cache_write: 0, cache_read: 0.14 },
        },
        default: { input: 0.55, output: 2.19, cache_write: 0, cache_read: 0.14 },
      },
      hold_usd: 0.15,
    },
    limits: { rpm: 60, concurrency: 6, timeout_s: 120, max_body_kb: 512 },
    cache: { enabled: false, normalize: [], rules: [{ path: "/v1/chat/completions", hours: 0 }] },
    terms: { confirmed: false, note: "Confirm DeepSeek API terms before activating." },
    status: "draft",
  },
  {
    id: "mistral",
    name: "Mistral AI",
    category: "ai",
    description: "Mistral Large and Codestral models via OctopusOn Credits.",
    upstream: "https://api.mistral.ai",
    auth: { type: "header", name: "Authorization", template: "Bearer {secret}", secret: "api_key" },
    server_only: true,
    routes: [{ method: "POST", path: "/v1/chat/completions" }],
    pricing: {
      cost: {
        from: "tokens",
        models: {
          "mistral-large-latest": { input: 2, output: 6, cache_write: 0, cache_read: 0 },
          "codestral-latest": { input: 0.3, output: 0.9, cache_write: 0, cache_read: 0 },
        },
        default: { input: 2, output: 6, cache_write: 0, cache_read: 0 },
      },
      hold_usd: 0.2,
    },
    limits: { rpm: 40, concurrency: 4, timeout_s: 120, max_body_kb: 512 },
    cache: { enabled: false, normalize: [], rules: [{ path: "/v1/chat/completions", hours: 0 }] },
    terms: { confirmed: false, note: "Confirm Mistral API commercial terms before activating." },
    status: "draft",
  },
  {
    id: "groq",
    name: "Groq Cloud",
    category: "ai",
    description: "Ultra-fast LPU Llama 3.3 70B inference via OctopusOn Credits.",
    upstream: "https://api.groq.com",
    auth: { type: "header", name: "Authorization", template: "Bearer {secret}", secret: "api_key" },
    server_only: true,
    routes: [{ method: "POST", path: "/openai/v1/chat/completions" }],
    pricing: {
      cost: {
        from: "tokens",
        models: {
          "llama-3.3-70b-versatile": { input: 0.59, output: 0.79, cache_write: 0, cache_read: 0 },
        },
        default: { input: 0.59, output: 0.79, cache_write: 0, cache_read: 0 },
      },
      hold_usd: 0.1,
    },
    limits: { rpm: 60, concurrency: 6, timeout_s: 60, max_body_kb: 256 },
    cache: { enabled: false, normalize: [], rules: [{ path: "/openai/v1/chat/completions", hours: 0 }] },
    terms: { confirmed: false, note: "Confirm Groq commercial terms before activating." },
    status: "draft",
  },
  {
    id: "openrouter",
    name: "OpenRouter",
    category: "ai",
    description: "Multi-provider fallback AI routing across frontier and open models.",
    upstream: "https://openrouter.ai",
    auth: { type: "header", name: "Authorization", template: "Bearer {secret}", secret: "api_key" },
    server_only: true,
    routes: [{ method: "POST", path: "/api/v1/chat/completions" }],
    pricing: {
      cost: {
        from: "tokens",
        models: {
          "openrouter/auto": { input: 1.5, output: 6, cache_write: 0, cache_read: 0.2 },
        },
        default: { input: 2, output: 8, cache_write: 0, cache_read: 0.25 },
      },
      hold_usd: 0.3,
    },
    limits: { rpm: 60, concurrency: 6, timeout_s: 120, max_body_kb: 512 },
    cache: { enabled: false, normalize: [], rules: [{ path: "/api/v1/chat/completions", hours: 0 }] },
    terms: { confirmed: false, note: "Confirm OpenRouter commercial terms before activating." },
    status: "draft",
  },
  {
    id: "elevenlabs",
    name: "ElevenLabs",
    category: "media",
    description: "Natural voice synthesis (TTS), sound effects, and speech-to-text across OctopusOn apps.",
    upstream: "https://api.elevenlabs.io",
    auth: { type: "header", name: "xi-api-key", template: "{secret}", secret: "api_key" },
    routes: [
      { method: "GET", path: "/v1/voices", hold_usd: 0.01 },
      { method: "GET", path: "/v1/models", hold_usd: 0.01 },
      { method: "POST", path: "/v1/text-to-speech/*", hold_usd: 0.5 },
      { method: "POST", path: "/v1/text-to-speech/*/stream", hold_usd: 0.5 },
      { method: "POST", path: "/v1/text-to-speech/*/with-timestamps", hold_usd: 0.5 },
      { method: "POST", path: "/v1/sound-generation", hold_usd: 0.25 },
      { method: "POST", path: "/v1/speech-to-text", hold_usd: 0.5 },
    ],
    pricing: {
      // ElevenLabs returns billed characters in the `character-cost` response header.
      // Default ~$0.24 / 1,000 chars ($0.00024/char); tune to the active subscription plan.
      cost: { from: "header", name: "character-cost", usd_per_unit: 0.00024 },
      hold_usd: 0.5,
    },
    limits: { rpm: 30, concurrency: 4, timeout_s: 120, max_body_kb: 512 },
    cache: {
      enabled: false,
      normalize: [],
      rules: [
        { method: "GET", path: "/v1/voices", hours: 0 },
        { method: "GET", path: "/v1/models", hours: 0 },
        { method: "POST", path: "/v1/text-to-speech/*", hours: 0 },
        { method: "POST", path: "/v1/text-to-speech/*/stream", hours: 0 },
        { method: "POST", path: "/v1/text-to-speech/*/with-timestamps", hours: 0 },
        { method: "POST", path: "/v1/sound-generation", hours: 0 },
        { method: "POST", path: "/v1/speech-to-text", hours: 0 },
      ],
    },
    terms: {
      confirmed: false,
      note: "Confirm ElevenLabs Commercial Terms and list ElevenLabs as a data processor in the privacy text before activating.",
    },
    status: "draft",
    test: { method: "GET", path: "/v1/voices" },
    balance: { method: "GET", path: "/v1/user/subscription", value: "$.character_count", unit: "chars used" },
  },
];

/**
 * Gives connectors already in the database the seeds' cache rules (`cache-rules` in the CLI):
 * each one with a seed gets a new version whose `cache` is the seed's, keeping whether the
 * cache was switched off. A seed whose cache is off (a provider's terms) switches it off.
 * Returns the connectors changed.
 */
export async function applySeedCacheRules(db: Db, actorId = "system"): Promise<string[]> {
  const changed: string[] = [];
  for (const seed of SEED_CONNECTORS) {
    const current = await getConnector(db, seed.id);
    if (!current || !seed.cache) continue;
    const enabled = seed.cache.enabled === false ? false : current.cache.rules.length === 0 ? true : current.cache.enabled;
    const cache = { ...seed.cache, enabled };
    if (JSON.stringify(current.cache) === JSON.stringify(connectorSchema.parse({ ...current, cache }).cache)) continue;
    await saveConnector(db, { ...current, cache }, actorId);
    changed.push(seed.id);
  }
  return changed;
}

/** A route as `GET /path`, with its query values sorted: `GET / type=domain_rank,phrase_this`. */
function routeKey(route: { method: string; path: string; query?: Record<string, string[]> }): string {
  const query = Object.entries(route.query ?? {})
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([name, values]) => `${name}=${[...values].sort().join(",")}`);
  return [`${route.method} ${route.path}`, ...query].join(" ");
}

/**
 * Gives connectors already in the database the seeds' routes they lack (`routes` in the CLI): a
 * new version with the missing routes added after their own. Routes are never removed or changed,
 * so one switched off by hand (deleted) comes back only through this command, and a seed route
 * whose query values changed is added beside the old one. Returns the connectors changed with
 * the routes added.
 */
export async function applySeedRoutes(db: Db, actorId = "system"): Promise<{ id: string; added: string[] }[]> {
  const changed: { id: string; added: string[] }[] = [];
  for (const seed of SEED_CONNECTORS) {
    const current = await getConnector(db, seed.id);
    if (!current) continue;
    const known = new Set(current.routes.map(routeKey));
    const missing = seed.routes.filter((route) => !known.has(routeKey(route)));
    if (missing.length === 0) continue;
    await saveConnector(db, { ...current, routes: [...current.routes, ...missing] }, actorId);
    changed.push({ id: seed.id, added: missing.map(routeKey) });
  }
  return changed;
}

/** Adds the seed connectors that are not in the database yet; edited ones are left alone. */
export async function seedConnectors(db: Db, actorId = "system"): Promise<string[]> {
  const added: string[] = [];
  for (const seed of SEED_CONNECTORS) {
    if (await getConnector(db, seed.id)) continue;
    await saveConnector(db, seed, actorId);
    added.push(seed.id);
  }
  return added;
}
