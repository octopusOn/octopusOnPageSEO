// IndexNow: telling Bing, Yandex and the other engines taking part which pages changed, so they
// crawl them soon. The site proves it owns the key by serving it at its root; sending is free.

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CheckCircle2, CircleAlert, Download, KeyRound, Send, Trash2 } from "lucide-react";
import { Button, ErrorState, Loading } from "@octopusseo/ui";
import { api } from "../../api/client";
import type { IndexNowKeyCheck, ProjectRow } from "../../api/types";
import { useI18n } from "../../i18n";
import { useShell } from "../../lib/context";
import { explain } from "../../lib/errors";
import { formatNumber } from "../../lib/format";
import { download } from "../../lib/report";

function KeyState({ check }: { check: IndexNowKeyCheck }) {
  const { t } = useI18n();
  if (check.file.state === "found") {
    return (
      <span className="oc-badge good">
        <CheckCircle2 size={13} aria-hidden="true" /> {t("audit.indexnowFound", { host: check.host })}
      </span>
    );
  }
  return (
    <span className="oc-badge warning">
      <CircleAlert size={13} aria-hidden="true" /> {check.file.state === "wrong" ? t("audit.indexnowWrong", { url: check.key_url }) : t("audit.indexnowMissing", { url: check.key_url })}
    </span>
  );
}

export function IndexNowView({ project }: { project: ProjectRow }) {
  const { t, locale } = useI18n();
  const { notify, fail } = useShell();
  const queryClient = useQueryClient();
  const setup = useQuery({ queryKey: ["indexnow", project.id], queryFn: () => api.indexnowSetup(project.id) });
  const [check, setCheck] = useState<IndexNowKeyCheck | null>(null);
  const [urls, setUrls] = useState("");
  const saveKey = useMutation({
    mutationFn: (key: string | null) => api.saveIndexnowKey(project.id, key),
    onSuccess: (next) => {
      queryClient.setQueryData(["indexnow", project.id], next);
      setCheck(null);
    },
    onError: (thrown) => fail(thrown),
  });
  const checkKey = useMutation({ mutationFn: () => api.checkIndexnowKey(project.id), onSuccess: setCheck, onError: (thrown) => fail(thrown) });
  const send = useMutation({
    mutationFn: (list: string[]) => api.submitIndexnow(project.id, list),
    onSuccess: (sent) => {
      notify(t(sent.pending ? "audit.indexnowSentPending" : "audit.indexnowSent", { n: formatNumber(sent.sent, locale), hosts: sent.hosts.join(", ") }));
      if (sent.refused.length > 0) notify(t("audit.indexnowRefused", { n: formatNumber(sent.refused.length, locale) }), true);
      setUrls("");
    },
    onError: (thrown) => fail(thrown),
  });
  if (setup.isLoading) return <Loading label={t("common.loading")} />;
  if (setup.error || !setup.data) {
    return <ErrorState title={t("common.loadFailed")} message={explain(setup.error, t).message} retry={() => void setup.refetch()} retryLabel={t("common.retry")} />;
  }
  const { key, key_url: keyUrl, suggested_key: suggested, domain } = setup.data;
  const list = urls
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  return (
    <div className="page-stack">
      <section className="oc-panel report">
        <header className="report-head">
          <div className="report-title">
            <h3 className="oc-panel-title">{t("audit.indexnowTitle")}</h3>
            <span className="faint">{t("audit.indexnowLead")}</span>
          </div>
        </header>
        {key === null ? (
          <div className="indexnow-key">
            <p>{t("audit.indexnowNoKey")}</p>
            <code className="indexnow-code">{suggested}</code>
            <div className="key-actions">
              <Button primary small busy={saveKey.isPending} onClick={() => saveKey.mutate(suggested)}>
                <KeyRound size={14} />
                {t("audit.indexnowSaveKey")}
              </Button>
            </div>
          </div>
        ) : (
          <div className="indexnow-key">
            <ol className="indexnow-steps">
              <li>
                {t("audit.indexnowStepFile")} <code className="indexnow-code">{`${key}.txt`}</code>
              </li>
              <li>
                {t("audit.indexnowStepRoot", { domain })}{" "}
                {keyUrl && (
                  <a href={keyUrl} target="_blank" rel="noreferrer noopener">
                    {keyUrl}
                  </a>
                )}
              </li>
              <li>{t("audit.indexnowStepCheck")}</li>
            </ol>
            <div className="key-actions">
              <Button small onClick={() => download(`${key}.txt`, key, "text/plain;charset=utf-8")}>
                <Download size={14} />
                {t("audit.indexnowDownload")}
              </Button>
              <Button small busy={checkKey.isPending} onClick={() => checkKey.mutate()}>
                <CheckCircle2 size={14} />
                {t("audit.indexnowCheck")}
              </Button>
              <Button
                small
                className="ghost"
                onClick={() => {
                  if (window.confirm(t("audit.indexnowForgetConfirm"))) saveKey.mutate(null);
                }}
              >
                <Trash2 size={14} />
                {t("audit.indexnowForget")}
              </Button>
              {check && <KeyState check={check} />}
            </div>
          </div>
        )}
      </section>
      {key !== null && (
        <section className="oc-panel report import-panel">
          <header className="report-head">
            <div className="report-title">
              <h3 className="oc-panel-title">{t("audit.indexnowSendTitle")}</h3>
              <span className="faint">{t("audit.indexnowSendHint", { domain })}</span>
            </div>
          </header>
          <textarea className="oc-input" rows={8} value={urls} onChange={(event) => setUrls(event.target.value)} placeholder={`https://${domain}/\nhttps://${domain}/blog/`} aria-label={t("audit.indexnowSendTitle")} spellCheck={false} />
          <div className="key-actions">
            <Button primary small busy={send.isPending} disabled={list.length === 0} onClick={() => send.mutate(list)}>
              <Send size={14} />
              {t("audit.indexnowSend", { n: formatNumber(list.length, locale) })}
            </Button>
            <span className="faint small">{t("audit.indexnowGoogle")}</span>
          </div>
        </section>
      )}
    </div>
  );
}
