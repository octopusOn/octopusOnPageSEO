// The workspace the web session works in and what the person's role there allows (teams,
// ADR 0090). The server enforces every limit; the interface only hides what would be refused.
// The session is read once per page load: switching workspaces reloads the page.

import { webSession } from "../api/transport";
import type { Role, WorkspaceInfo } from "../api/types";

/** The session's workspace; `null` on the desktop and with the sample data (the owner's own). */
export function currentWorkspace(): WorkspaceInfo | null {
  return webSession()?.workspace ?? null;
}

/** Every workspace the session may switch to, its own first. */
export function allWorkspaces(): WorkspaceInfo[] {
  return webSession()?.workspaces ?? [];
}

/** The person's role where they work now. */
export function currentRole(): Role {
  return currentWorkspace()?.role ?? "owner";
}

/** Whether the session works in its own workspace. */
export function inOwnWorkspace(): boolean {
  return currentWorkspace()?.personal ?? true;
}

/** Free changes: tracking keywords, settings of a module, lists, reports. */
export function canWork(role: Role = currentRole()): boolean {
  return role === "owner" || role === "admin" || role === "editor";
}

/** Buying data, starting paid work, e-mailing reports, the assistant chat. */
export function canSpend(role: Role = currentRole()): boolean {
  return canWork(role);
}

/** Sources, keys, budgets, connections and the team itself. */
export function canManage(role: Role = currentRole()): boolean {
  return role === "owner" || role === "admin";
}

/** Whether the role sees a page. */
export function pageAllowed(page: string): boolean {
  const workspace = currentWorkspace();
  return !workspace || workspace.pages.includes(page);
}

/** A workspace's name for people: its team name, or whose it is. */
export function workspaceLabel(workspace: WorkspaceInfo | { name: string | null; owner_email: string | null; personal: boolean }, t: (key: string, values?: Record<string, string | number>) => string): string {
  if (workspace.name) return workspace.name;
  return workspace.personal ? t("teams.ownWorkspace") : t("teams.unnamed", { email: workspace.owner_email ?? "?" });
}
