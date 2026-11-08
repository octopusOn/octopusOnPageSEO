// Sends a scan's dead pages to IndexNow, so Bing, Yandex and the other engines taking part drop
// them sooner. The site proves it owns the key by serving it at its root; the key is kept on
// this computer by domain (it is public once served).

import { useState } from "react";
import { CheckCircle2, CircleAlert, Download, Send } from "lucide-react";
import { api, errorText } from "../api/client";
import { downloadTextFile } from "../api/demo";
import type { IndexNowKeyCheck } from "../api/types";
import { persist, stored, useI18n } from "../i18n";

/** A new key: 32 random hexadecimal characters. */
function newKey(): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export function IndexNowSend({ scanId, domain, notify }: { scanId: string; domain: string; notify: (text: string, error?: boolean) => void }) {
  const { t } = useI18n();
  const storageKey = `octopuson.indexnow.${domain}`;
  const [key, setKey] = useState<string>(() => stored<string>(storageKey, "") || newKey());
  const [check, setCheck] = useState<IndexNowKeyCheck | null>(null);
  const [busy, setBusy] = useState<"check" | "send" | null>(null);
  const valid = /^[A-Za-z0-9-]{8,128}$/.test(key);
  const remember = (next: string) => {
    setKey(next);
    setCheck(null);
    persist(storageKey, next);
  };
  const run = async (what: "check" | "send") => {
    setBusy(what);
    persist(storageKey, key);
    try {
      if (what === "check") setCheck(await api.checkIndexnowKey(scanId, key));
      else {
        const sent = await api.submitIndexnow(scanId, key);
        notify(t(sent.pending ? "indexnowSentPending" : "indexnowSent", { n: sent.sent, hosts: sent.hosts.join(", ") }));
      }
    } catch (err) {
      notify(errorText(err), true);
    } finally {
      setBusy(null);
    }
  };
  return (
    <div className="indexnow-send">
      <p className="muted small">{t("indexnowLead", { domain })}</p>
      <div className="row" style={{ gap: 8, flexWrap: "wrap", alignItems: "center" }}>
        <input className="oc-input mono" style={{ flex: "1 1 260px" }} value={key} onChange={(event) => remember(event.target.value.trim())} aria-label={t("indexnowKey")} spellCheck={false} />
        <button className="oc-btn small" disabled={!valid} onClick={() => downloadTextFile(`${key}.txt`, key)}>
          <Download size={14} />
          {t("indexnowDownload")}
        </button>
        <button className="oc-btn small" disabled={!valid || busy !== null} onClick={() => void run("check")}>
          <CheckCircle2 size={14} />
          {t("indexnowCheck")}
        </button>
        <button className="oc-btn small primary" disabled={!valid || busy !== null} onClick={() => void run("send")}>
          <Send size={14} />
          {t("indexnowSend")}
        </button>
      </div>
      {check && (
        <p className={`small ${check.file.state === "found" ? "good" : "warn"}`}>
          {check.file.state === "found" ? <CheckCircle2 size={13} aria-hidden="true" /> : <CircleAlert size={13} aria-hidden="true" />}{" "}
          {check.file.state === "found" ? t("indexnowFound", { host: check.host }) : t(check.file.state === "wrong" ? "indexnowWrong" : "indexnowMissing", { url: check.key_url })}
        </p>
      )}
      <p className="muted small">{t("indexnowGoogle")}</p>
    </div>
  );
}
