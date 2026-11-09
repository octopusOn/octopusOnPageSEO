// The OpenAI-compatible server AI writing can use besides Claude, ChatGPT and Gemini: OpenRouter's
// many models, or a model on the user's own computer with Ollama or LM Studio. Its key, when it
// needs one, is bound to the server's address and entered in the card below the form.

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ListChecks, Save, Trash2 } from "lucide-react";
import { Button, Field } from "@octopusseo/ui";
import { api } from "../../api/client";
import type { WritingServer } from "../../api/types";
import { useI18n } from "../../i18n";
import { useShell } from "../../lib/context";
import { formatNumber } from "../../lib/format";

const PRESETS = [
  { id: "openrouter", label: "OpenRouter", base_url: "https://openrouter.ai/api/v1", model: "openrouter/auto", local: false },
  { id: "ollama", label: "Ollama", base_url: "http://localhost:11434/v1", model: "", local: true },
  { id: "lmstudio", label: "LM Studio", base_url: "http://localhost:1234/v1", model: "", local: true },
] as const;

function price(text: string): number {
  const value = Number(text.replace(",", "."));
  return text.trim() === "" || !Number.isFinite(value) ? 0 : value;
}

/** Refreshes what depends on the server: the source, the settings and the writers' prices. */
function useRefresh() {
  const queryClient = useQueryClient();
  return () => {
    for (const key of [["providers"], ["settings"], ["content", "writers"], ["local", "reply-writers"]]) {
      void queryClient.invalidateQueries({ queryKey: key });
    }
  };
}

export function WritingServerForm() {
  const { t, locale } = useI18n();
  const { mode, notify, fail } = useShell();
  const refresh = useRefresh();
  const settings = useQuery({ queryKey: ["settings"], queryFn: api.settings });
  const saved = settings.data?.writing_server ?? null;
  const [draft, setDraft] = useState<WritingServer | null>(null);
  const [prices, setPrices] = useState<{ input: string; output: string } | null>(null);
  const [models, setModels] = useState<string[] | null>(null);
  const server: WritingServer = draft ?? saved ?? { base_url: "", model: "", input_usd_per_million: 0, output_usd_per_million: 0 };
  const shown = prices ?? { input: String(server.input_usd_per_million), output: String(server.output_usd_per_million) };
  const web = mode === "web";
  const save = useMutation({
    mutationFn: (next: WritingServer | null) => api.saveWritingServer(next),
    onSuccess: (next) => {
      setDraft(null);
      setPrices(null);
      if (!next) setModels(null);
      notify(t(next ? "sources.serverSaved" : "sources.serverRemoved"));
      refresh();
    },
    onError: (thrown) => fail(thrown),
  });
  const check = useMutation({
    mutationFn: api.checkWritingServer,
    onSuccess: (found) => {
      setModels(found.models);
      notify(t("sources.serverModels", { n: formatNumber(found.models.length, locale) }));
    },
    onError: (thrown) => fail(thrown),
  });
  const edit = (change: Partial<WritingServer>) => setDraft({ ...server, ...change });
  const changed = draft !== null || prices !== null;
  const complete = server.base_url.trim() !== "" && server.model.trim() !== "";
  const submit = () =>
    save.mutate({ ...server, input_usd_per_million: price(shown.input), output_usd_per_million: price(shown.output) });
  return (
    <form
      className="writing-server"
      onSubmit={(event) => {
        event.preventDefault();
        if (complete) submit();
      }}
    >
      <p className="faint small">{t(web ? "sources.serverLeadWeb" : "sources.serverLead")}</p>
      <div className="server-presets" role="group" aria-label={t("sources.serverPresets")}>
        {PRESETS.filter((preset) => !(web && preset.local)).map((preset) => (
          <Button key={preset.id} small primary={server.base_url === preset.base_url} aria-pressed={server.base_url === preset.base_url} onClick={() => edit({ base_url: preset.base_url, model: server.base_url === preset.base_url ? server.model : preset.model })}>
            {preset.label}
          </Button>
        ))}
      </div>
      <Field label={t("sources.serverAddress")} hint={t("sources.serverAddressHint")}>
        <input className="oc-input" value={server.base_url} onChange={(event) => edit({ base_url: event.target.value })} placeholder="https://openrouter.ai/api/v1" spellCheck={false} autoComplete="off" />
      </Field>
      <Field label={t("sources.serverModel")} hint={t("sources.serverModelHint")}>
        <input className="oc-input" list="writing-server-models" value={server.model} onChange={(event) => edit({ model: event.target.value })} placeholder="openrouter/auto · qwen3:14b" spellCheck={false} autoComplete="off" />
      </Field>
      {models && (
        <datalist id="writing-server-models">
          {models.map((model) => (
            <option key={model} value={model} />
          ))}
        </datalist>
      )}
      <div className="server-prices">
        <Field label={t("sources.serverInput")}>
          <input className="oc-input" inputMode="decimal" value={shown.input} onChange={(event) => setPrices({ ...shown, input: event.target.value })} />
        </Field>
        <Field label={t("sources.serverOutput")}>
          <input className="oc-input" inputMode="decimal" value={shown.output} onChange={(event) => setPrices({ ...shown, output: event.target.value })} />
        </Field>
      </div>
      <p className="faint small">{t("sources.serverPriceHint")}</p>
      <div className="key-actions">
        <Button type="submit" primary small busy={save.isPending} disabled={!complete || (!changed && saved !== null)}>
          <Save size={14} />
          {t("common.save")}
        </Button>
        {saved && (
          <Button small busy={check.isPending} disabled={changed} onClick={() => check.mutate()}>
            <ListChecks size={14} />
            {t("sources.serverCheck")}
          </Button>
        )}
        {saved && (
          <Button small className="ghost" disabled={save.isPending} onClick={() => save.mutate(null)}>
            <Trash2 size={14} />
            {t("sources.serverRemove")}
          </Button>
        )}
      </div>
      {!web && server.base_url.includes(":11434") && <p className="faint small">{t("sources.serverOllama")}</p>}
    </form>
  );
}
