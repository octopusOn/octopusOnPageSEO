// Templates a person keeps in their account (ADR 0091), free: `GET /v1/templates/<app>` lists
// them, `POST` keeps one (replacing it only with `overwrite`), `POST …/remove` forgets one. The
// programs' HTTP clients send GET and POST only.

import { type AccountTemplate, type Db, isTemplateApp, listTemplates, removeTemplate, saveTemplate, type TokenOwner } from "@octopusseo/cloud-core";

import { problem } from "./proxy.ts";

const shown = (template: AccountTemplate) => ({
  name: template.name,
  description: template.description,
  prompt: template.prompt,
  query: template.query,
  created_at: template.createdAt.toISOString(),
  updated_at: template.updatedAt.toISOString(),
});

const noStore = { "cache-control": "no-store" };

function unknownApp(): Response {
  return problem(404, "unknown_app", "This program keeps no templates in the account.");
}

export async function templatesList(db: Db, owner: TokenOwner, app: string): Promise<Response> {
  if (!isTemplateApp(app)) return unknownApp();
  const templates = await listTemplates(db, owner.userId, app);
  return Response.json({ templates: templates.map(shown) }, { headers: noStore });
}

export async function templatesSave(db: Db, owner: TokenOwner, app: string, request: Request): Promise<Response> {
  if (!isTemplateApp(app)) return unknownApp();
  const body = (await request.json().catch(() => null)) as Record<string, unknown> | null;
  if (!body || typeof body !== "object") return problem(400, "invalid_request", "Send a JSON object with a name and a query.");
  const outcome = await saveTemplate(db, owner.userId, app, body, body.overwrite === true);
  if (!outcome.ok) {
    const status = outcome.reason === "invalid" ? 400 : 409;
    return problem(status, outcome.reason === "exists" ? "duplicate" : outcome.reason, outcome.message);
  }
  return Response.json({ template: shown(outcome.template) }, { headers: noStore });
}

export async function templatesRemove(db: Db, owner: TokenOwner, app: string, request: Request): Promise<Response> {
  if (!isTemplateApp(app)) return unknownApp();
  const body = (await request.json().catch(() => null)) as { name?: unknown } | null;
  const name = typeof body?.name === "string" ? body.name : "";
  if (!name.trim()) return problem(400, "invalid_request", "Name the template to remove.");
  const removed = await removeTemplate(db, owner.userId, app, name);
  return removed ? new Response(null, { status: 204 }) : problem(404, "not_found", "No template of that name.");
}
