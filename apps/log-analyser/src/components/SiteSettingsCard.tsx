// What later imports of a site store: own host (internal referers), bots only, URL
// include/exclude patterns and query parameters to strip. Mirrors `octopuson-log site settings`.

import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ChevronDown, ChevronRight, Plus, Save, SlidersHorizontal, Trash2 } from "lucide-react";

import { api } from "../api/commands";
import type { CommandError, SiteSettings } from "../api/types";
import { useI18n } from "../i18n";
import type { MessageKey } from "../i18n/en";
import { useStored } from "../lib/storage";
import { editRule, EMPTY_RULE, parseRule, RULE_KINDS, type RuleKind, type UrlRule } from "../lib/urlRules";
import { keys } from "../state";
import { useToast } from "./Toasts";
import { Button, Card, Checkbox, ErrorBanner, Field, Segmented, Spinner } from "./ui";
import { ValuePicker } from "./ValuePicker";

const CATEGORIES = ["search", "ai-training", "ai-search", "ai-assistant", "ads", "seo", "social", "monitoring", "other"];

/** File extensions offered for "file extension" rules. */
const EXTENSIONS = ["css", "js", "png", "jpg", "jpeg", "gif", "svg", "webp", "ico", "woff", "woff2", "ttf", "pdf", "xml", "json", "txt", "map", "mp4"];
/** Session parameters commonly removed from URLs. */
const SESSION_PARAMETERS = ["sid", "sessionid", "jsessionid", "phpsessid", "cfid", "cftoken"];

/** Editable form of the settings: URL patterns as plain rules, parameters as chips. */
interface Draft {
  host: string;
  traffic: SiteSettings["traffic"];
  categories: string[];
  include: UrlRule[];
  exclude: UrlRule[];
  strip: string[];
  stripTracking: boolean;
}

const toDraft = (settings: SiteSettings): Draft => ({
  host: settings.host ?? "",
  traffic: settings.traffic,
  categories: settings.bot_categories,
  include: settings.include_urls.map(parseRule),
  exclude: settings.exclude_urls.map(parseRule),
  strip: settings.strip_parameters,
  stripTracking: settings.strip_tracking_parameters,
});

const patterns = (rules: UrlRule[]) => rules.map((rule) => rule.raw.trim()).filter(Boolean);

const fromDraft = (draft: Draft): SiteSettings => ({
  host: draft.host.trim() || null,
  traffic: draft.traffic,
  bot_categories: draft.traffic === "bots" ? draft.categories : [],
  include_urls: patterns(draft.include),
  exclude_urls: patterns(draft.exclude),
  // A chip may hold a pasted list (`sid, ref`).
  strip_parameters: draft.strip.flatMap((value) => value.split(",")).map((value) => value.trim()).filter(Boolean),
  strip_tracking_parameters: draft.stripTracking,
});

/** Whether the settings change what imports store (shown as a hint while collapsed). */
const filters = (s: SiteSettings) =>
  s.traffic !== "all" || s.include_urls.length > 0 || s.exclude_urls.length > 0 || s.strip_parameters.length > 0 || s.strip_tracking_parameters;

export function SiteSettingsCard({ site }: { site: string }) {
  const { t } = useI18n();
  const notify = useToast();
  const queryClient = useQueryClient();
  const [open, setOpen] = useStored("site-settings-open", false);
  const settings = useQuery({ queryKey: keys.settings(site), queryFn: () => api.siteSettings(site) });
  const [draft, setDraft] = useState<Draft | null>(null);

  useEffect(() => {
    if (settings.data) setDraft(toDraft(settings.data));
  }, [settings.data]);

  const save = useMutation<SiteSettings, CommandError, SiteSettings>({
    mutationFn: (next) => api.setSiteSettings(site, next),
    onSuccess: async (saved) => {
      queryClient.setQueryData(keys.settings(site), saved);
      setDraft(toDraft(saved));
      notify("success", t("settingsCard.saved"));
      // Internal-referer detection may have changed.
      await queryClient.invalidateQueries({ queryKey: keys.site(site) });
    },
  });

  const set = (patch: Partial<Draft>) => setDraft((current) => (current ? { ...current, ...patch } : current));
  const dirty = draft && settings.data && JSON.stringify(fromDraft(draft)) !== JSON.stringify(settings.data);
  const active = settings.data ? filters(settings.data) : false;

  return (
    <Card
      title={
        <button type="button" className="card-toggle" onClick={() => setOpen(!open)}>
          {open ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
          <SlidersHorizontal size={15} />
          {t("settingsCard.title")}
          {!open && active && <span className="oc-badge">{t("settingsCard.active")}</span>}
        </button>
      }
      actions={settings.isFetching ? <Spinner /> : undefined}
    >
      {open && draft && (
        <div className="stack">
          <p className="muted small">{t("settingsCard.intro")}</p>
          <div className="grid-2">
            <Field label={t("settingsCard.host")}>
              <input
                className="oc-input mono"
                value={draft.host}
                placeholder={site}
                onChange={(e) => set({ host: e.target.value })}
              />
              <small className="oc-field-hint">{t("settingsCard.hostHint")}</small>
            </Field>
            <Field label={t("settingsCard.traffic")}>
              <Segmented
                value={draft.traffic}
                onChange={(traffic) => set({ traffic })}
                options={[
                  { value: "all", label: t("settingsCard.trafficAll") },
                  { value: "bots", label: t("settingsCard.trafficBots") },
                ]}
              />
              <small className="oc-field-hint">{t("settingsCard.trafficHint")}</small>
            </Field>
          </div>
          {draft.traffic === "bots" && (
            <Field label={t("settingsCard.categories")}>
              <div className="row">
                {CATEGORIES.map((category) => (
                  <Checkbox
                    key={category}
                    checked={draft.categories.includes(category)}
                    onChange={(checked) =>
                      set({
                        categories: checked
                          ? [...draft.categories, category]
                          : draft.categories.filter((c) => c !== category),
                      })
                    }
                  >
                    {t(`category.${category}` as MessageKey)}
                  </Checkbox>
                ))}
              </div>
              <small className="oc-field-hint">{t("settingsCard.categoriesHint")}</small>
            </Field>
          )}
          <div className="grid-2">
            <div className="oc-field">
              <span>{t("settingsCard.include")}</span>
              <UrlRuleList rules={draft.include} onChange={(include) => set({ include })} />
            </div>
            <div className="oc-field">
              <span>{t("settingsCard.exclude")}</span>
              <UrlRuleList rules={draft.exclude} onChange={(exclude) => set({ exclude })} />
            </div>
          </div>
          <small className="oc-field-hint">{t("settingsCard.patternsHint")}</small>
          <div className="grid-2">
            <div className="oc-field">
              <span>{t("settingsCard.strip")}</span>
              <ValuePicker
                mode="multi"
                values={draft.strip}
                onChange={(strip) => set({ strip })}
                suggestions={SESSION_PARAMETERS.map((value) => ({ value }))}
                freeTextHint={t("settingsCard.stripHint")}
                monospace
                placeholder="sid"
              />
            </div>
            <Field label={t("settingsCard.tracking")}>
              <Checkbox checked={draft.stripTracking} onChange={(stripTracking) => set({ stripTracking })}>
                {t("settingsCard.trackingLabel")}
              </Checkbox>
            </Field>
          </div>
          <p className="muted small">{t("settingsCard.onlyNew")}</p>
          <ErrorBanner error={save.error} />
          <div className="row">
            <Button
              variant="primary"
              icon={<Save size={15} />}
              busy={save.isPending}
              disabled={!dirty}
              onClick={() => save.mutate(fromDraft(draft))}
            >
              {t("common.save")}
            </Button>
            {dirty && settings.data && (
              <Button variant="ghost" onClick={() => setDraft(toDraft(settings.data))}>
                {t("settingsCard.revert")}
              </Button>
            )}
          </div>
        </div>
      )}
    </Card>
  );
}

/** URL rules as rows: what to compare ("starts with", "file extension", …) and the value. */
function UrlRuleList({ rules, onChange }: { rules: UrlRule[]; onChange: (rules: UrlRule[]) => void }) {
  const { t } = useI18n();
  const update = (index: number, rule: UrlRule) => onChange(rules.map((current, i) => (i === index ? rule : current)));
  const changeKind = (rule: UrlRule, kind: RuleKind) =>
    // An expression starts from the rule's current one; typed text carries over otherwise.
    kind === "regex" ? { ...rule, kind, value: rule.raw, exts: [] } : editRule(rule, { kind, value: rule.kind === "regex" ? "" : rule.value });
  return (
    <div className="rules">
      {rules.length === 0 && <span className="muted small">{t("settingsCard.noRules")}</span>}
      {rules.map((rule, index) => (
        // Rules have no identity beyond their position; that is enough for plain inputs.
        <div className="rule-row" key={index}>
          <select className="oc-select" value={rule.kind} onChange={(e) => update(index, changeKind(rule, e.target.value as RuleKind))}>
            {RULE_KINDS.map((kind) => (
              <option key={kind} value={kind}>
                {t(`rule.${kind}` as MessageKey)}
              </option>
            ))}
          </select>
          {rule.kind === "ext" ? (
            <ValuePicker
              mode="multi"
              values={rule.exts}
              onChange={(exts) => update(index, editRule(rule, { exts }))}
              suggestions={EXTENSIONS.map((value) => ({ value }))}
              placeholder="css, js, png…"
            />
          ) : (
            <input
              className="oc-input mono"
              value={rule.value}
              placeholder={rule.kind === "regex" ? "^/(en|de)/" : "/blog/"}
              onChange={(e) =>
                update(index, rule.kind === "regex" ? { ...rule, value: e.target.value, raw: e.target.value } : editRule(rule, { value: e.target.value }))
              }
            />
          )}
          <Button variant="ghost" small title={t("settingsCard.removeRule")} icon={<Trash2 size={14} />} onClick={() => onChange(rules.filter((_, i) => i !== index))} />
        </div>
      ))}
      <div>
        <Button small variant="ghost" icon={<Plus size={14} />} onClick={() => onChange([...rules, EMPTY_RULE])}>
          {t("settingsCard.addRule")}
        </Button>
      </div>
    </div>
  );
}
