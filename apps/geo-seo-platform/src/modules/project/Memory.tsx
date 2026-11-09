// The project's memory: what its people and assistants keep about the business (the offer, the
// audience, the tone, competitors, what was decided and tried). AI writing reads it, and assistants
// connected over MCP read it and add dated notes.

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { NotebookPen, Save, Undo2 } from "lucide-react";
import { Button, ErrorState, Loading } from "@octopusseo/ui";
import { api } from "../../api/client";
import { MAX_MEMORY, type ProjectRow } from "../../api/types";
import { useI18n } from "../../i18n";
import { useShell } from "../../lib/context";
import { explain } from "../../lib/errors";
import { formatNumber, relativeTime } from "../../lib/format";

export function MemoryTab({ project }: { project: ProjectRow }) {
  const { t, locale } = useI18n();
  const { notify, fail } = useShell();
  const queryClient = useQueryClient();
  const memory = useQuery({ queryKey: ["project-memory", project.id], queryFn: () => api.projectMemory(project.id) });
  // What is being written; null while it is the saved text.
  const [draft, setDraft] = useState<string | null>(null);
  const save = useMutation({
    mutationFn: (text: string) => api.saveProjectMemory(project.id, text),
    onSuccess: (saved) => {
      queryClient.setQueryData(["project-memory", project.id], saved);
      // Writing carries the memory, so its prices change.
      void queryClient.invalidateQueries({ queryKey: ["content", "writers"] });
      void queryClient.invalidateQueries({ queryKey: ["local", "reply-writers", project.id] });
      setDraft(null);
      notify(t(saved.text ? "project.memorySaved" : "project.memoryCleared"));
    },
    onError: (thrown) => fail(thrown),
  });
  if (memory.isLoading) return <Loading label={t("common.loading")} />;
  if (memory.error || !memory.data) {
    return <ErrorState title={t("common.loadFailed")} message={explain(memory.error, t).message} retry={() => void memory.refetch()} retryLabel={t("common.retry")} />;
  }
  const saved = memory.data;
  const text = draft ?? saved.text;
  const changed = draft !== null && draft.trim() !== saved.text;
  return (
    <section className="oc-panel report import-panel">
      <header className="report-head">
        <div className="report-title">
          <h3 className="oc-panel-title">
            <NotebookPen size={15} aria-hidden="true" /> {t("project.memoryTitle")}
          </h3>
          <span className="faint">{t("project.memoryLead")}</span>
        </div>
      </header>
      <textarea
        className="oc-input memory-text"
        rows={16}
        value={text}
        maxLength={MAX_MEMORY}
        onChange={(event) => setDraft(event.target.value)}
        placeholder={t("project.memoryPlaceholder")}
        aria-label={t("project.memoryTitle")}
      />
      <div className="key-actions">
        <Button primary small busy={save.isPending} disabled={!changed} onClick={() => draft !== null && save.mutate(draft)}>
          <Save size={14} />
          {t("common.save")}
        </Button>
        {draft !== null && (
          <Button small className="ghost" onClick={() => setDraft(null)} disabled={save.isPending}>
            <Undo2 size={14} />
            {t("project.memoryUndo")}
          </Button>
        )}
        <span className="faint small">
          {t("project.memoryCount", { n: formatNumber(text.length, locale), max: formatNumber(MAX_MEMORY, locale) })}
          {saved.updated_at && ` · ${t("project.memoryUpdated", { time: relativeTime(saved.updated_at, locale) })}`}
        </span>
      </div>
      <p className="faint small">{t("project.memoryPrivacy")}</p>
    </section>
  );
}
