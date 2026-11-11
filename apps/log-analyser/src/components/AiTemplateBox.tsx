// A report template from a request in plain words (ADR 0091): Claude writes it on the OctopusOn
// SEO account's credits, and only a template the program can use is charged. Only the request
// and the bot catalog leave the computer, never log data.

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Coins, LogIn, Sparkles } from "lucide-react";

import { api } from "../api/commands";
import type { AiTemplateInfo, CommandError, LogTemplate, LogTemplateAnswer } from "../api/types";
import { toCredits } from "../lib/aiTemplate";
import { formatNumber } from "../lib/format";
import { useI18n } from "../i18n";
import { keys } from "../state";
import { Button, ErrorBanner } from "./ui";

export function AiTemplateBox({ onApply, onSave }: { onApply: (template: LogTemplate, prompt: string) => void; onSave: () => void }) {
  const { t, language, locale } = useI18n();
  const queryClient = useQueryClient();
  const [prompt, setPrompt] = useState("");
  const account = useQuery({ queryKey: keys.account, queryFn: api.accountStatus, refetchInterval: 30_000, retry: false });
  const signedIn = account.data?.signed_in === true;
  const info = useQuery<AiTemplateInfo, CommandError>({ queryKey: keys.aiInfo, queryFn: api.aiTemplateInfo, enabled: signedIn, staleTime: 60_000, retry: false });
  const connect = useMutation<boolean, CommandError>({
    mutationFn: api.accountConnect,
    onSettled: () => void queryClient.invalidateQueries({ queryKey: keys.account }),
  });
  const open = useMutation<void, CommandError, "credits" | "devices">({ mutationFn: api.accountOpen });
  const ask = useMutation<LogTemplateAnswer, CommandError, string>({
    mutationFn: (text) => api.aiLogTemplate(text, language),
    onSuccess: (answer, text) => {
      if (answer.kind === "written") onApply(answer.template, text);
      // The balance changed (or the account needs a look).
      void queryClient.invalidateQueries({ queryKey: keys.account });
    },
    onError: (error) => {
      if (error.kind === "signed-out") void queryClient.invalidateQueries({ queryKey: keys.account });
    },
  });

  const unit = info.data?.credit_unit_micros ?? account.data?.account?.credit_unit_micros ?? 1000;
  const credits = (usd: number | null | undefined) => formatNumber(toCredits(usd ?? 0, unit), locale);
  const max = info.data?.max_prompt_chars ?? 600;
  const typed = prompt.trim();
  const submit = () => typed.length >= 3 && !ask.isPending && ask.mutate(typed);
  const answer = ask.data;

  if (account.isLoading) return null;
  if (!signedIn) {
    return (
      <div className="ai-box">
        <div className="ai-head">
          <Sparkles size={16} />
          <span className="grow">{t("ai.signIn")}</span>
          <Button small variant="primary" icon={<LogIn size={14} />} busy={connect.isPending} onClick={() => connect.mutate()}>
            {t("account.connect")}
          </Button>
        </div>
        <ErrorBanner error={connect.error} />
      </div>
    );
  }
  if (info.data && !info.data.available) {
    return (
      <div className="ai-box">
        <div className="ai-head muted small">
          <Sparkles size={16} />
          <span>{t("ai.closed")}</span>
        </div>
      </div>
    );
  }
  return (
    <div className="ai-box">
      <div className="ai-form">
        <Sparkles size={16} className="ai-icon" />
        <textarea
          className="oc-textarea ai-input"
          rows={1}
          maxLength={max}
          value={prompt}
          placeholder={t("ai.placeholder")}
          onChange={(e) => setPrompt(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              submit();
            }
          }}
        />
        <Button variant="primary" icon={<Sparkles size={15} />} busy={ask.isPending} disabled={typed.length < 3} onClick={submit}>
          {info.data?.estimate_usd ? t("ai.writeWithPrice", { credits: credits(info.data.estimate_usd) }) : t("ai.write")}
        </Button>
      </div>
      <p className="muted small">
        {ask.isPending ? t("ai.thinking") : t("ai.hint", { model: "Claude Opus 5.5", max: credits(info.data?.max_usd) })}
      </p>
      {answer?.kind === "written" && (
        <div className="oc-banner info ai-result">
          <div className="grow">
            <strong>{t("ai.applied", { title: answer.template.title })}</strong>
            {answer.template.description && <div>{answer.template.description}</div>}
            {answer.template.note && <div className="muted small">{answer.template.note}</div>}
            <div className="muted small">{t("ai.charged", { credits: credits(answer.charge_usd), left: credits(answer.available_usd) })}</div>
          </div>
          <Button small onClick={onSave}>
            {t("ai.save")}
          </Button>
        </div>
      )}
      {answer?.kind === "unusable" && (
        <div className="oc-banner warning">
          <div className="grow">
            <strong>{answer.understood ? t("ai.unusable") : t("ai.notUnderstood")}</strong>
            {answer.note && <div>{answer.note}</div>}
            <div className="muted small">{t("ai.free")}</div>
          </div>
        </div>
      )}
      {answer?.kind === "no_credits" && (
        <div className="oc-banner warning">
          <div className="grow">{t("ai.noCredits", { needed: credits(answer.needed_usd), left: credits(answer.available_usd) })}</div>
          <Button small icon={<Coins size={14} />} onClick={() => open.mutate("credits")}>
            {t("account.buy")}
          </Button>
        </div>
      )}
      <ErrorBanner error={ask.error ?? info.error ?? open.error} />
    </div>
  );
}
