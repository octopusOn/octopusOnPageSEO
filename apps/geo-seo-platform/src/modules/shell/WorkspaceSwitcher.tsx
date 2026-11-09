// The workspace the web session works in, with the others shared with the person (teams).
// Shown only when there is more than one; switching reloads the page in the other workspace.

import { useEffect, useRef, useState } from "react";
import { Building2, Check, ChevronsUpDown } from "lucide-react";
import { api } from "../../api/client";
import { useI18n } from "../../i18n";
import { useShell } from "../../lib/context";
import { allWorkspaces, currentWorkspace, workspaceLabel } from "../../lib/workspace";

export function WorkspaceSwitcher() {
  const { t } = useI18n();
  const { fail } = useShell();
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const current = currentWorkspace();
  const workspaces = allWorkspaces();
  useEffect(() => {
    if (!open) return undefined;
    const away = (event: MouseEvent) => {
      if (!box.current?.contains(event.target as Node)) setOpen(false);
    };
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", away);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("mousedown", away);
      document.removeEventListener("keydown", key);
    };
  }, [open]);
  if (!current || workspaces.length < 2) return null;
  const choose = (id: string) => {
    setOpen(false);
    if (id === current.id) return;
    setBusy(true);
    api
      .switchWorkspace(id)
      // Everything the page holds belongs to the old workspace: start again at the dashboard.
      .then(() => window.location.assign(`${window.location.pathname}#/dashboard`))
      .then(() => window.location.reload())
      .catch((thrown: unknown) => {
        setBusy(false);
        fail(thrown);
      });
  };
  return (
    <div className="project-switch workspace-switch" ref={box}>
      <button type="button" className="rail-project" aria-haspopup="menu" aria-expanded={open} disabled={busy} onClick={() => setOpen(!open)} title={t("teams.switch")}>
        <span className="faint">{t("teams.workspace")}</span>
        <strong>{workspaceLabel(current, t)}</strong>
        <small>{t(`teams.role_${current.role}`)}</small>
        <ChevronsUpDown size={14} className="project-switch-icon" aria-hidden="true" />
      </button>
      {open && (
        <div className="oc-menu project-switch-menu" role="menu">
          {workspaces.map((workspace) => (
            <button key={workspace.id} type="button" role="menuitemradio" aria-checked={workspace.id === current.id} className="oc-menu-item" onClick={() => choose(workspace.id)}>
              <Building2 size={14} aria-hidden="true" />
              <span className="project-switch-name">
                <strong>{workspaceLabel(workspace, t)}</strong>
                <small className="faint">{t(`teams.role_${workspace.role}`)}</small>
              </span>
              {workspace.id === current.id && <Check size={14} aria-hidden="true" />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
