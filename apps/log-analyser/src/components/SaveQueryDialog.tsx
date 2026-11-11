// Saving the current query under a name, on this computer or in the OctopusOn SEO account (ADR
// 0091); asks before replacing an existing one.

import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api } from "../api/commands";
import type { CommandError } from "../api/types";
import { useI18n } from "../i18n";
import { keys } from "../state";
import { Modal } from "./Modal";
import { Button, ErrorBanner, Field, Segmented, TextInput } from "./ui";

/** Where a query is kept: this computer's saved queries or the account's templates. */
export type SaveTarget = "local" | "account";

export interface SavedEntry {
  target: SaveTarget;
  name: string;
  description: string;
  query: string;
}

/** Thrown inside the mutation when a name is taken and replacing was not confirmed. */
const EXISTS: CommandError = { kind: "duplicate", message: "exists" };

export function SaveQueryDialog({
  query,
  initialName,
  initialDescription,
  initialTarget = "local",
  prompt = "",
  accountAvailable,
  onSaved,
  onClose,
}: {
  /** Full query text to save (quick filters included). */
  query: string;
  initialName: string;
  initialDescription: string;
  initialTarget?: SaveTarget;
  /** The request in plain words the query was written from, kept with account templates. */
  prompt?: string;
  /** Signed in to the account: the account is offered as a place to keep it. */
  accountAvailable: boolean;
  onSaved: (saved: SavedEntry) => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const queryClient = useQueryClient();
  const [name, setName] = useState(initialName);
  const [description, setDescription] = useState(initialDescription);
  const [target, setTarget] = useState<SaveTarget>(accountAvailable ? initialTarget : "local");
  const [confirmReplace, setConfirmReplace] = useState(false);

  const save = useMutation<SavedEntry, CommandError, boolean>({
    mutationFn: async (overwrite) => {
      if (target === "account") {
        const kept = await api.saveAccountTemplate(name, description, prompt, query, overwrite);
        if (kept.kind === "exists") throw EXISTS;
        return { target, name: kept.template.name, description: kept.template.description, query: kept.template.query };
      }
      // Re-saving the query that is open updates it without asking.
      const saved = await api.saveQuery(name, description, query, overwrite || name.trim() === initialName.trim());
      return { target, name: saved.name, description: saved.description, query: saved.query };
    },
    onSuccess: async (saved) => {
      await queryClient.invalidateQueries({ queryKey: saved.target === "account" ? keys.accountTemplates : keys.saved });
      onSaved(saved);
      onClose();
    },
    onError: (error) => {
      if (error.kind === "duplicate") setConfirmReplace(true);
    },
  });

  const empty = !query.trim();
  return (
    <Modal
      title={t("saved.dialogTitle")}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>{t("common.cancel")}</Button>
          {confirmReplace ? (
            <Button variant="danger-solid" busy={save.isPending} onClick={() => save.mutate(true)}>
              {t("saved.replace")}
            </Button>
          ) : (
            <Button variant="primary" busy={save.isPending} disabled={!name.trim() || empty} onClick={() => save.mutate(false)}>
              {t("common.save")}
            </Button>
          )}
        </>
      }
    >
      {accountAvailable && (
        <Field label={t("saved.where")}>
          <Segmented<SaveTarget>
            value={target}
            onChange={(next) => {
              setTarget(next);
              setConfirmReplace(false);
            }}
            options={[
              { value: "local", label: t("saved.whereLocal") },
              { value: "account", label: t("saved.whereAccount") },
            ]}
          />
        </Field>
      )}
      <Field label={t("saved.name")}>
        <TextInput
          autoFocus
          value={name}
          maxLength={80}
          onChange={(e) => {
            setName(e.target.value);
            setConfirmReplace(false);
          }}
          onKeyDown={(e) => e.key === "Enter" && name.trim() && !empty && save.mutate(confirmReplace)}
        />
      </Field>
      <Field label={t("saved.description")}>
        <TextInput value={description} maxLength={500} onChange={(e) => setDescription(e.target.value)} />
      </Field>
      <Field label={t("saved.preview")}>
        <pre className="query-preview">{empty ? "–" : query}</pre>
      </Field>
      <p className="muted small">
        {empty ? t("saved.emptyQuery") : target === "account" ? t("saved.accountNote") : t("saved.presetsNote")}
      </p>
      {confirmReplace && <div className="oc-banner info">{t("saved.exists", { name: name.trim() })}</div>}
      <ErrorBanner error={save.error?.kind === "duplicate" ? null : save.error} />
    </Modal>
  );
}
