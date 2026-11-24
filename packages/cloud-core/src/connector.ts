// Connector plugins: an upstream API the gateway forwards to with our credentials, described
// as data, versioned in the database and edited in the admin panel.

import { z } from "zod";

import { parsePath } from "./jsonpath.ts";

const jsonPath = z.string().refine((path) => typeof parsePath(path) !== "string", {
  message: "a JSONPath like $.cost, $.tasks[0].status_code or $.items[*]",
});

const routePath = z
  .string()
  .regex(/^(\/|(\/(\*\*|[A-Za-z0-9_.*-]+))+\/?)$/, "a path pattern like /v3/serp/*/organic/live/*, or / for the root")
  .refine((path) => !path.split("/").some((segment) => segment === "." || segment === ".."), "no . or .. segments");

const paramName = z.string().regex(/^[A-Za-z0-9_.-]+$/, "a query parameter name");

/** Query values a route is limited to, e.g. Semrush's `{ "type": ["domain_rank"] }`. */
const routeQuery = z
  .record(paramName, z.array(z.string().min(1).max(100)).min(1))
  .refine((query) => Object.keys(query).length > 0, "at least one parameter");

/** Units by report name. */
const unitTable = z.record(z.string().min(1).max(100), z.number().nonnegative());

/** How our credentials are added to a forwarded request. */
export const authSchema = z.discriminatedUnion("type", [
  z.object({
    type: z.literal("header"),
    /** Header name, e.g. `X-API-KEY` or `Authorization`. */
    name: z.string().regex(/^[A-Za-z0-9-]+$/),
    /** Value with `{secret}`, e.g. `Api-Key {secret}`. */
    template: z.string().includes("{secret}"),
    secret: z.string().min(1),
  }),
  z.object({ type: z.literal("query"), param: z.string().min(1), secret: z.string().min(1) }),
  z.object({
    type: z.literal("basic"),
    /** Secret holding `login:password`. */
    secret: z.string().min(1),
  }),
  z.object({ type: z.literal("none") }),
]);

/** A secret written into the JSON body, e.g. Yandex Cloud's `folderId`. */
export const injectSchema = z.object({
  type: z.literal("json_field"),
  /** Top-level key of an object body, or of every object of an array body. */
  field: z.string().regex(/^[A-Za-z_][A-Za-z0-9_]*$/),
  secret: z.string().min(1),
});

/** US dollars per million tokens of a language model. */
export const tokenRatesSchema = z.object({
  input: z.number().nonnegative(),
  output: z.number().nonnegative(),
  /** Input tokens written to the provider's prompt cache. */
  cache_write: z.number().nonnegative(),
  /** Input tokens read from the provider's prompt cache. */
  cache_read: z.number().nonnegative(),
});

export type TokenRates = z.infer<typeof tokenRatesSchema>;

/** Where the upstream cost of a response comes from. */
export const costSchema = z.discriminatedUnion("from", [
  /** A number of US dollars in the response, e.g. DataForSEO `$.cost`. */
  z.object({ from: z.literal("json"), path: jsonPath }),
  /** Provider credits in the response, e.g. Serper `$.credits`. */
  z.object({ from: z.literal("credits"), path: jsonPath, usd_per_credit: z.number().positive() }),
  /** A fixed price per successful request. */
  z.object({ from: z.literal("fixed"), usd: z.number().nonnegative() }),
  /** A base price plus a price per item counted in the response. */
  z.object({
    from: z.literal("per_item"),
    path: jsonPath,
    usd_per_item: z.number().nonnegative(),
    base_usd: z.number().nonnegative().default(0),
  }),
  /** Provider units in a response header times their price, e.g. Ahrefs `x-api-units-cost-total-actual`. */
  z.object({
    from: z.literal("header"),
    name: z.string().regex(/^[A-Za-z0-9-]+$/),
    usd_per_unit: z.number().positive(),
  }),
  /**
   * Units per data line of a CSV answer (its header line not counted), by the report a query
   * parameter names, e.g. Semrush's `type`; a report in `units_per_request` costs that many
   * once. Every route then lists the reports it allows, each with a price.
   */
  z.object({
    from: z.literal("csv_lines"),
    param: paramName,
    units_per_line: unitTable.default({}),
    units_per_request: unitTable.default({}),
    usd_per_unit: z.number().positive(),
  }),
  /**
   * Language-model tokens in an Anthropic Messages answer (`model` and `usage`), priced per
   * model; each sampling iteration in `usage.iterations` (a fallback model's answer too) at its
   * own model's rates. A model the table does not name is priced at `default`.
   */
  z.object({
    from: z.literal("tokens"),
    models: z.record(z.string().min(1).max(100), tokenRatesSchema).default({}),
    default: tokenRatesSchema,
  }),
]);

export const pricingSchema = z.object({
  cost: costSchema,
  /** Reserved from the wallet before forwarding; at least the largest expected charge. */
  hold_usd: z.number().positive().max(100),
  /** Markup on the upstream cost (0.35 = 35%); null takes the default. */
  markup: z.number().min(0).max(10).nullable().default(null),
  min_charge_usd: z.number().nonnegative().default(0),
  /** Charge requests the upstream answered with an error too. */
  charge_on_error: z.boolean().default(false),
  /** A response field that tells success apart from errors inside a 200 response. */
  error: z
    .object({ path: jsonPath, ok: z.array(z.union([z.number(), z.string()])).min(1) })
    .optional(),
  /**
   * Errors written as a plain-text body `<prefix> <code> :: <message>`, e.g. Semrush's
   * `ERROR 132 :: API UNITS BALANCE IS ZERO`. Codes in `empty` are an empty answer (no error,
   * free); codes in `account` are our account's problem, answered like a refused key.
   */
  text_error: z
    .object({
      prefix: z.string().regex(/^[A-Za-z]+$/),
      empty: z.array(z.number().int()).default([]),
      account: z.array(z.number().int()).default([]),
    })
    .optional(),
});

export const limitsSchema = z.object({
  /** Requests per minute per token. */
  rpm: z.number().int().min(1).max(6000).default(60),
  /** Requests in flight per user. */
  concurrency: z.number().int().min(1).max(100).default(4),
  timeout_s: z.number().int().min(1).max(300).default(60),
  max_body_kb: z.number().int().min(1).max(4096).default(256),
});

/**
 * Which answers are kept for every account and how long (ADR 0079). The first rule whose
 * method and path match decides; no rule, or 0 hours, means the answer is not kept. Every
 * route needs a rule, 0 included: see the seeds.
 */
export const cacheSchema = z.object({
  enabled: z.boolean().default(true),
  /** Fields (in the body, at any depth, or the query) compared trimmed and in lower case. */
  normalize: z.array(z.string().regex(/^[A-Za-z_][A-Za-z0-9_]*$/)).default([]),
  rules: z
    .array(
      z.object({
        method: z.enum(["GET", "POST"]).optional(),
        path: routePath,
        /** How long an answer stays, in hours (0: never kept). */
        hours: z.number().min(0).max(24 * 366),
      }),
    )
    .default([]),
});

export type CacheConfig = z.infer<typeof cacheSchema>;

export const connectorStatus = z.enum(["draft", "test", "active", "disabled"]);
export type ConnectorStatus = z.infer<typeof connectorStatus>;

export const connectorCategory = z.enum(["seo", "ai", "media", "utility"]);
export type ConnectorCategory = z.infer<typeof connectorCategory>;

export const connectorSchema = z
  .object({
    id: z.string().regex(/^[a-z0-9][a-z0-9-]{1,39}$/, "lower-case letters, digits and dashes"),
    name: z.string().min(1).max(80),
    category: connectorCategory.default("seo"),
    /** Upstream origin, https only, without a path. */
    upstream: z
      .string()
      .url()
      .refine((url) => {
        const parsed = new URL(url);
        return parsed.protocol === "https:" && (parsed.pathname === "/" || parsed.pathname === "") && !parsed.search && !parsed.username;
      }, "an https origin without path, query or credentials"),
    auth: authSchema,
    inject: z.array(injectSchema).default([]),
    /** Query parameters removed from forwarded requests (the apps' own key parameters). */
    strip_query: z.array(z.string().min(1)).default([]),
    routes: z
      .array(
        z.object({
          method: z.enum(["GET", "POST"]),
          path: routePath,
          /** Reserved for this route instead of `pricing.hold_usd` (a route that can cost more, or much less). */
          hold_usd: z.number().positive().max(100).optional(),
          /** Only requests carrying these query values, e.g. `{ "type": ["domain_rank"] }`. */
          query: routeQuery.optional(),
        }),
      )
      .min(1),
    deny: z.array(routePath).default([]),
    pricing: pricingSchema,
    limits: limitsSchema.default({ rpm: 60, concurrency: 4, timeout_s: 60, max_body_kb: 256 }),
    /** Answers kept for every account; without rules nothing is kept. */
    cache: cacheSchema.default({ enabled: true, normalize: [], rules: [] }),
    /** Written confirmation that the provider allows reselling through our service. */
    terms: z.object({
      confirmed: z.boolean(),
      date: z.string().optional(),
      note: z.string().max(2000).default(""),
    }),
    status: connectorStatus,
    /** A request the admin panel sends to test the connector. */
    test: z
      .object({
        method: z.enum(["GET", "POST"]),
        path: routePath,
        query: z.record(z.string(), z.string()).optional(),
        body: z.unknown().optional(),
      })
      .optional(),
    /** How the admin panel reads what is left on our provider account. */
    balance: z
      .object({
        method: z.enum(["GET", "POST"]),
        path: routePath,
        query: z.record(z.string(), z.string()).optional(),
        body: z.unknown().optional(),
        /** The number to show, e.g. `$.tasks[0].result[0].money.balance`. */
        value: jsonPath,
        unit: z.string().max(20).default("USD"),
        /** Warn in the admin panel below this value. */
        warn_below: z.number().nonnegative().optional(),
      })
      .optional(),
    /** Shown to users in the apps and the portal. */
    description: z.string().max(500).default(""),
    /**
     * Used only by the gateway's own endpoints (the AI templates, ADR 0091): the apps cannot
     * forward requests to it and the catalog leaves it out.
     */
    server_only: z.boolean().default(false),
  })
  .superRefine((connector, context) => {
    if (connector.status === "active" && !connector.terms.confirmed) {
      context.addIssue({
        code: "custom",
        path: ["status"],
        message: "a connector can only be active once the provider's terms are confirmed",
      });
    }
    if (connector.test && !connector.routes.some((route) => route.method === connector.test?.method)) {
      context.addIssue({ code: "custom", path: ["test"], message: "the test request needs a route with its method" });
    }
    const cost = connector.pricing.cost;
    // A language model is offered through the gateway's own endpoints, never as a raw passthrough.
    if (cost.from === "tokens" && !connector.server_only) {
      context.addIssue({ code: "custom", path: ["server_only"], message: "a token-priced connector is used only by the gateway's own endpoints" });
    }
    connector.routes.forEach((route, index) => {
      if (route.path === "/" && !route.query) {
        context.addIssue({ code: "custom", path: ["routes", index, "query"], message: "a route at the root needs query values" });
      }
      // Nothing is forwarded that could not be priced.
      if (cost.from === "csv_lines") {
        const reports = route.query?.[cost.param];
        if (!reports || !reports.every((report) => Object.hasOwn(cost.units_per_line, report) || Object.hasOwn(cost.units_per_request, report))) {
          context.addIssue({
            code: "custom",
            path: ["routes", index, "query"],
            message: `the route needs ${cost.param} values, each with units in pricing.cost`,
          });
        }
      }
    });
  });

export type Connector = z.infer<typeof connectorSchema>;
export type ConnectorInput = z.input<typeof connectorSchema>;

/** Names of the secrets a connector needs. */
export function secretNames(connector: Connector): string[] {
  const names = new Set<string>();
  if (connector.auth.type !== "none") names.add(connector.auth.secret);
  for (const field of connector.inject) names.add(field.secret);
  return [...names];
}

/** What the apps and the portal see of a connector. */
export interface CatalogEntry {
  id: string;
  name: string;
  category: ConnectorCategory;
  description: string;
  upstream: string;
  /** `query`, when present, limits a route to those parameter values: `{ "type": ["domain_rank"] }`. */
  routes: { method: string; path: string; query?: Record<string, string[]> }[];
  status: "active" | "test";
  /** Multiply an upstream price by this for the price in our credits. */
  price_multiplier: number;
  max_body_kb: number;
}

/** Public summary of a server-managed AI connector offered through OctopusOn Credits (`/v1/ai/chat`). */
export interface AiConnectorCatalogEntry {
  id: string;
  name: string;
  description: string;
  status: "active" | "test";
  price_multiplier: number;
  hold_usd: number;
  models: string[];
}

/** The catalog entry of a usable connector (active, or in test for admins). */
export function catalogEntry(connector: Connector, defaultMarkup: number): CatalogEntry | null {
  if (connector.status !== "active" && connector.status !== "test") return null;
  if (connector.server_only) return null;
  return {
    id: connector.id,
    name: connector.name,
    category: connector.category,
    description: connector.description,
    upstream: connector.upstream,
    routes: connector.routes,
    status: connector.status,
    price_multiplier: 1 + (connector.pricing.markup ?? defaultMarkup),
    max_body_kb: connector.limits.max_body_kb,
  };
}

/** The catalog entry of a usable server-managed AI connector. */
export function aiCatalogEntry(connector: Connector, defaultMarkup: number): AiConnectorCatalogEntry | null {
  if (connector.status !== "active" && connector.status !== "test") return null;
  if (!connector.server_only || connector.pricing.cost.from !== "tokens") return null;
  return {
    id: connector.id,
    name: connector.name,
    description: connector.description,
    status: connector.status,
    price_multiplier: 1 + (connector.pricing.markup ?? defaultMarkup),
    hold_usd: connector.pricing.hold_usd,
    models: Object.keys(connector.pricing.cost.models),
  };
}
