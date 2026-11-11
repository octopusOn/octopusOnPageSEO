// Report templates a person keeps in their account (ADR 0091): the same templates in every
// copy of a program they sign in to. The programs own the query text; this only keeps it.

import { and, asc, eq, sql } from "drizzle-orm";

import type { Db } from "./db/client.ts";
import { accountTemplates } from "./db/schema.ts";

/** Programs that keep templates in the account. */
export const TEMPLATE_APPS = ["log-analyser"] as const;
export type TemplateApp = (typeof TEMPLATE_APPS)[number];

/** Templates an account keeps per program. */
export const MAX_TEMPLATES = 200;

/** Longest name, description, request and query, in characters. */
export const TEMPLATE_LIMITS = { name: 80, description: 500, prompt: 1000, query: 4000 } as const;

export function isTemplateApp(app: string): app is TemplateApp {
  return (TEMPLATE_APPS as readonly string[]).includes(app);
}

export interface AccountTemplate {
  name: string;
  description: string;
  prompt: string;
  query: string;
  createdAt: Date;
  updatedAt: Date;
}

export interface TemplateInput {
  name?: unknown;
  description?: unknown;
  prompt?: unknown;
  query?: unknown;
}

export type SaveOutcome =
  | { ok: true; template: AccountTemplate }
  | { ok: false; reason: "invalid" | "exists" | "too_many"; message: string };

const text = (value: unknown) => (typeof value === "string" ? value.trim() : "");
/** Query text on one line, as the programs print it. */
const oneLine = (value: string) => value.replace(/\s+/g, " ");

const columns = {
  name: accountTemplates.name,
  description: accountTemplates.description,
  prompt: accountTemplates.prompt,
  query: accountTemplates.query,
  createdAt: accountTemplates.createdAt,
  updatedAt: accountTemplates.updatedAt,
};

/** The templates of an account for a program, by name. */
export async function listTemplates(db: Db, userId: string, app: TemplateApp): Promise<AccountTemplate[]> {
  return db
    .select(columns)
    .from(accountTemplates)
    .where(and(eq(accountTemplates.userId, userId), eq(accountTemplates.app, app)))
    .orderBy(asc(accountTemplates.name));
}

/**
 * Keeps a template under its name; an existing one is replaced only with `overwrite`. Names are
 * unique per account and program; at most {@link MAX_TEMPLATES} are kept.
 */
export async function saveTemplate(db: Db, userId: string, app: TemplateApp, input: TemplateInput, overwrite: boolean): Promise<SaveOutcome> {
  const name = text(input.name);
  const query = oneLine(text(input.query));
  const description = text(input.description);
  const prompt = text(input.prompt);
  if (!name || name.length > TEMPLATE_LIMITS.name) return { ok: false, reason: "invalid", message: `A name of 1–${TEMPLATE_LIMITS.name} characters is needed.` };
  if (!query || query.length > TEMPLATE_LIMITS.query) return { ok: false, reason: "invalid", message: `A query of 1–${TEMPLATE_LIMITS.query} characters is needed.` };
  if (description.length > TEMPLATE_LIMITS.description) return { ok: false, reason: "invalid", message: `The description is longer than ${TEMPLATE_LIMITS.description} characters.` };
  if (prompt.length > TEMPLATE_LIMITS.prompt) return { ok: false, reason: "invalid", message: `The request is longer than ${TEMPLATE_LIMITS.prompt} characters.` };

  const mine = and(eq(accountTemplates.userId, userId), eq(accountTemplates.app, app));
  const [existing] = await db.select({ id: accountTemplates.id }).from(accountTemplates).where(and(mine, eq(accountTemplates.name, name)));
  if (existing && !overwrite) return { ok: false, reason: "exists", message: `A template named "${name}" already exists.` };
  if (existing) {
    const [updated] = await db
      .update(accountTemplates)
      .set({ description, prompt, query, updatedAt: new Date() })
      .where(eq(accountTemplates.id, existing.id))
      .returning(columns);
    return { ok: true, template: updated! };
  }
  const [kept] = await db.select({ count: sql<number>`count(*)::int` }).from(accountTemplates).where(mine);
  if ((kept?.count ?? 0) >= MAX_TEMPLATES) return { ok: false, reason: "too_many", message: `An account keeps at most ${MAX_TEMPLATES} templates.` };
  const [added] = await db.insert(accountTemplates).values({ userId, app, name, description, prompt, query }).returning(columns);
  return { ok: true, template: added! };
}

/** Forgets a template; false when there was none of that name. */
export async function removeTemplate(db: Db, userId: string, app: TemplateApp, name: string): Promise<boolean> {
  const removed = await db
    .delete(accountTemplates)
    .where(and(eq(accountTemplates.userId, userId), eq(accountTemplates.app, app), eq(accountTemplates.name, name.trim())))
    .returning({ id: accountTemplates.id });
  return removed.length > 0;
}
