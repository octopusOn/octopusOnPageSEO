// The filter panel: cards with plain controls (value lists from the site's data, min–max with
// units, yes/no, dates) added from a topic menu. Cards are a view of the filter form's rows
// (`lib/facets.ts`), so they write the same query text the engine already understands; rows no
// card can show are listed as advanced conditions.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { Check, Plus, X } from "lucide-react";

import type { FieldKind, QuerySchema } from "../api/types";
import {
  emptyFacetRow,
  FACET_GROUPS,
  FACETS,
  fromChoice,
  fromDate,
  fromStatus,
  fromText,
  fromUnit,
  layoutFacets,
  pickUnit,
  QUICK_FACETS,
  toChoice,
  toDate,
  toStatus,
  toText,
  toUnit,
  UNITS,
  describePattern,
  type Facet,
  type TextMatch,
  type Unit,
} from "../lib/facets";
import { isInteger, isStatusClass, newRow, type FilterForm, type FilterRow } from "../lib/filterForm";
import { useI18n, type Translate } from "../i18n";
import type { MessageKey } from "../i18n/en";
import { label } from "../i18n/labels";
import { ConditionRow } from "./FilterBuilder";
import { Button, Segmented } from "./ui";
import { CATEGORIES, CONTENT_TYPES, MONOSPACE, optional, REFERER_TYPES, useSuggestions, VERDICTS } from "./useSuggestions";
import { ValuePicker } from "./ValuePicker";

interface Props {
  form: FilterForm | null;
  schema: QuerySchema | undefined;
  kinds: Record<string, FieldKind>;
  onChange: (form: FilterForm) => void;
  /** Clears the query so the panel can show it again. */
  onReset: () => void;
  /** Site whose data feeds value suggestions. */
  site?: string;
  /** Conditions suggestions respect, e.g. the selected period (`date:last30d`). */
  context?: string | null;
  /** Advanced mode: generic conditions and "any of" matching are offered. */
  advanced: boolean;
  /** Turns advanced mode on (offered when the query needs it). */
  onAdvanced: () => void;
  /** Offer a date card; pages with their own period pick leave it out. */
  dates?: boolean;
}

export function FilterPanel({ form, schema, kinds, onChange, onReset, site, context = null, advanced, onAdvanced, dates = true }: Props) {
  const { t } = useI18n();
  if (!form) {
    return (
      <div className="oc-banner info">
        <div className="grow">{t("panel.textOnly")}</div>
        {!advanced && (
          <Button small onClick={onAdvanced}>
            {t("panel.openAdvanced")}
          </Button>
        )}
        <Button small onClick={onReset}>
          {t("builder.reset")}
        </Button>
      </div>
    );
  }
  const facets = dates ? FACETS : FACETS.filter((facet) => facet.control !== "date");
  // "Any of" matching cannot be shown as cards, which all have to hold.
  const anyOf = form.mode === "or" && form.rows.length > 1;
  const layout = anyOf ? { cards: [], others: form.rows.map((_, index) => index) } : layoutFacets(form.rows, kinds, facets);
  const used = new Set(layout.cards.map((card) => card.facet.field));
  const setRow = (index: number, next: FilterRow) => onChange({ ...form, rows: form.rows.map((current, i) => (i === index ? next : current)) });
  const removeRow = (index: number) => onChange({ ...form, rows: form.rows.filter((_, i) => i !== index) });
  const addFacet = (facet: Facet) => onChange({ ...form, rows: [...form.rows, emptyFacetRow(facet)] });
  const addCondition = () => onChange({ ...form, rows: [...form.rows, { ...newRow("url", kinds.url ?? "text"), advanced: true }] });

  return (
    <div className="filters">
      {anyOf && (
        <div className="oc-banner info">
          <div className="grow">{t("panel.anyOf")}</div>
        </div>
      )}
      {layout.cards.length > 0 && (
        <div className="facets">
          {layout.cards.map(({ facet, index }) => (
            <FacetCard
              key={facet.field}
              facet={facet}
              row={form.rows[index]!}
              kind={kinds[facet.field] ?? "text"}
              onChange={(next) => setRow(index, next)}
              onRemove={() => removeRow(index)}
              site={site}
              context={context}
            />
          ))}
        </div>
      )}
      {layout.others.length > 0 && (
        <div className="builder">
          {!anyOf && <div className="filters-subhead">{t("panel.otherRows")}</div>}
          {layout.others.map((index) => (
            <ConditionRow
              // Rows have no identity beyond their position; that is enough for plain inputs.
              key={index}
              row={form.rows[index]!}
              fields={schema?.fields ?? []}
              kind={kinds[form.rows[index]!.field] ?? "text"}
              // An edited advanced condition stays here, even once a card could show it.
              onChange={(next) => setRow(index, { ...next, advanced: true })}
              onRemove={() => removeRow(index)}
              site={site}
              context={context}
            />
          ))}
        </div>
      )}
      {form.rows.length === 0 && <p className="muted small">{t("panel.empty")}</p>}
      <div className="filters-add">
        {!anyOf && <AddFilterMenu facets={facets} used={used} onAdd={addFacet} />}
        {form.rows.length === 0 &&
          QUICK_FACETS.map((field) => facets.find((facet) => facet.field === field))
            .filter((facet): facet is Facet => facet !== undefined)
            .map((facet) => (
              <button key={facet.field} type="button" className="quick-filter" onClick={() => addFacet(facet)}>
                <Plus size={12} />
                {label(t, "field", facet.field)}
              </button>
            ))}
        {(advanced || anyOf) && (
          <Button small variant="ghost" icon={<Plus size={14} />} onClick={addCondition}>
            {t("panel.addCondition")}
          </Button>
        )}
        {advanced && form.rows.length > 1 && (
          <span className="filters-match">
            <span className="muted small">{t("builder.match")}</span>
            <Segmented<FilterForm["mode"]>
              value={form.mode}
              onChange={(mode) => onChange({ ...form, mode })}
              options={[
                { value: "and", label: t("builder.all") },
                { value: "or", label: t("builder.any") },
              ]}
            />
          </span>
        )}
        {anyOf && !advanced && (
          <Button small variant="ghost" onClick={onAdvanced}>
            {t("panel.openAdvanced")}
          </Button>
        )}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- add menu

function AddFilterMenu({ facets, used, onAdd }: { facets: Facet[]; used: Set<string>; onAdd: (facet: Facet) => void }) {
  const { t } = useI18n();
  const root = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open) return undefined;
    const close = (event: MouseEvent) => {
      if (root.current && !root.current.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => event.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", escape);
    };
  }, [open]);
  return (
    <div className="filter-add" ref={root}>
      <Button small icon={<Plus size={14} />} onClick={() => setOpen(!open)} aria-expanded={open}>
        {t("panel.add")}
      </Button>
      {open && (
        <div className="oc-menu filter-menu" role="menu">
          {FACET_GROUPS.map((group) => {
            const members = facets.filter((facet) => facet.group === group);
            if (members.length === 0) return null;
            return (
              <div className="filter-menu-group" key={group}>
                <div className="oc-menu-heading">{t(`facetGroup.${group}` as MessageKey)}</div>
                {members.map((facet) => {
                  const taken = used.has(facet.field);
                  return (
                    <button
                      key={facet.field}
                      type="button"
                      role="menuitem"
                      className="oc-menu-item filter-menu-item"
                      disabled={taken}
                      onClick={() => {
                        onAdd(facet);
                        setOpen(false);
                      }}
                    >
                      <span className="filter-menu-text">
                        <span>{label(t, "field", facet.field)}</span>
                        <small>{t(`facetHint.${facet.field}` as MessageKey)}</small>
                      </span>
                      {taken && <Check size={14} />}
                    </button>
                  );
                })}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------- cards

interface CardProps {
  facet: Facet;
  row: FilterRow;
  kind: FieldKind;
  onChange: (row: FilterRow) => void;
  onRemove: () => void;
  site: string | undefined;
  context: string | null;
}

/** Include / exclude switch of cards whose values can be negated. */
function exclusion(facet: Facet, row: FilterRow): { exclude: boolean; set: (exclude: boolean) => FilterRow } | null {
  switch (facet.control) {
    case "choice": {
      const choice = toChoice(row);
      return { exclude: choice.exclude, set: (exclude) => fromChoice(facet.field, { ...choice, exclude }) };
    }
    case "text": {
      const text = toText(row);
      return { exclude: text.exclude, set: (exclude) => fromText(facet.field, { ...text, exclude }) };
    }
    case "status": {
      const status = toStatus(row);
      return status.mode === "pick" ? { exclude: status.exclude, set: (exclude) => fromStatus({ ...status, exclude }) } : null;
    }
    default:
      return null;
  }
}

function FacetCard(props: CardProps) {
  const { t } = useI18n();
  const { facet, row, onChange, onRemove } = props;
  const negation = exclusion(facet, row);
  return (
    <div className="facet">
      <div className="facet-head">
        <span className="facet-title">{label(t, "field", facet.field)}</span>
        {negation && (
          <Segmented<"in" | "out">
            value={negation.exclude ? "out" : "in"}
            onChange={(value) => onChange(negation.set(value === "out"))}
            options={[
              { value: "in", label: t("panel.include") },
              { value: "out", label: t("panel.exclude") },
            ]}
          />
        )}
        <Button variant="ghost" small title={t("panel.remove")} icon={<X size={14} />} onClick={onRemove} />
      </div>
      <FacetBody {...props} />
    </div>
  );
}

function FacetBody(props: CardProps) {
  switch (props.facet.control) {
    case "choice":
      return <ChoiceControl {...props} />;
    case "text":
      return <TextControl {...props} />;
    case "range":
      return <RangeControl {...props} />;
    case "status":
      return <StatusControl {...props} />;
    case "flag":
      return <FlagControl {...props} />;
    case "date":
      return <DateControl {...props} />;
  }
}

/** Plain description of `*` patterns in value chips, e.g. `googlebot*` → "starts with googlebot". */
function describer(t: Translate) {
  return (value: string): string | undefined => {
    const pattern = describePattern(value);
    if (!pattern) return undefined;
    if (pattern.kind === "any") return t("panel.anyValue");
    return t(`panel.pattern.${pattern.kind}` as MessageKey, { value: pattern.text });
  };
}

/** Fields with a short, known list of values shown as toggle chips. */
function knownOptions(t: Translate, field: string): { value: string; label: string }[] | null {
  const labelled = (values: string[], prefix: string) => values.map((value) => ({ value, label: optional(t, `${prefix}.${value}`) ?? value }));
  switch (field) {
    case "bot_category": {
      const [search, ...rest] = labelled(CATEGORIES, "category");
      return [search!, { value: "ai-*", label: t("panel.allAi") }, ...rest];
    }
    case "verification":
      return labelled(VERDICTS, "verdict");
    case "content_type":
      return labelled(CONTENT_TYPES, "contentType");
    case "referer_type":
      return labelled(REFERER_TYPES, "refererType");
    default:
      return null;
  }
}

function ChoiceControl({ facet, row, kind, onChange, site, context }: CardProps) {
  const { t } = useI18n();
  const suggest = useSuggestions(site, facet.field, context);
  const choice = toChoice(row);
  const setValues = (values: string[]) => onChange(fromChoice(facet.field, { ...choice, values }));
  const pattern = describer(t);
  const describe = (value: string) => pattern(value) ?? suggest.describe(value);
  const known = knownOptions(t, facet.field);
  if (known) {
    // Values typed elsewhere (e.g. a pattern) stay visible as selected chips.
    const extra = choice.values.filter((value) => !known.some((option) => option.value === value));
    return (
      <ToggleChips
        options={[...known, ...extra.map((value) => ({ value, label: describe(value) ?? value }))]}
        selected={choice.values}
        onChange={setValues}
      />
    );
  }
  return (
    <ValuePicker
      mode="multi"
      values={choice.values}
      onChange={setValues}
      suggestions={suggest.suggestions}
      loading={suggest.loading}
      onSearch={suggest.setSearch}
      onOpen={suggest.open}
      isValid={kind === "integer" ? isInteger : undefined}
      freeTextHint={kind === "integer" ? t("picker.freeNumber") : undefined}
      monospace={MONOSPACE.has(facet.field)}
      placeholder={t("panel.pick")}
      describe={describe}
    />
  );
}

function ToggleChips({
  options,
  selected,
  onChange,
}: {
  options: { value: string; label: ReactNode; title?: string }[];
  selected: string[];
  onChange: (selected: string[]) => void;
}) {
  return (
    <div className="choice-chips">
      {options.map((option) => {
        const on = selected.includes(option.value);
        return (
          <button
            key={option.value}
            type="button"
            className={`choice-chip ${on ? "on" : ""}`}
            aria-pressed={on}
            title={option.title}
            onClick={() => onChange(on ? selected.filter((value) => value !== option.value) : [...selected, option.value])}
          >
            {on && <Check size={12} />}
            {option.label}
          </button>
        );
      })}
    </div>
  );
}

const TEXT_PLACEHOLDERS: Record<string, string> = { url: "/blog/", path: "/blog/", ua: "Googlebot", referer: "google.com" };

function TextControl({ facet, row, onChange, site, context }: CardProps) {
  const { t } = useI18n();
  const suggest = useSuggestions(site, facet.field, context);
  const text = toText(row);
  const set = (patch: Partial<typeof text>) => onChange(fromText(facet.field, { ...text, ...patch }));
  const changeMatch = (match: TextMatch) => {
    // Carry what was typed over to the new kind of match.
    if (match === "exact" && text.match !== "exact") set({ match, values: text.value.trim() ? [text.value.trim()] : [] });
    else if (match !== "exact" && text.match === "exact") set({ match, value: text.values[0] ?? "" });
    else set({ match });
  };
  const mono = MONOSPACE.has(facet.field);
  return (
    <div className="facet-line">
      <select className="oc-select" value={text.match} onChange={(e) => changeMatch(e.target.value as TextMatch)}>
        {(["contains", "starts", "ends", "exact"] as TextMatch[]).map((match) => (
          <option key={match} value={match}>
            {t(`panel.match.${match}` as MessageKey)}
          </option>
        ))}
      </select>
      {text.match === "exact" ? (
        <ValuePicker
          mode="multi"
          values={text.values}
          onChange={(values) => set({ values })}
          suggestions={suggest.suggestions}
          loading={suggest.loading}
          onSearch={suggest.setSearch}
          onOpen={suggest.open}
          monospace={mono}
          placeholder={t("panel.pick")}
        />
      ) : (
        <input
          className={`oc-input grow ${mono ? "mono" : ""}`}
          value={text.value}
          placeholder={TEXT_PLACEHOLDERS[facet.field]}
          onChange={(e) => set({ value: e.target.value })}
        />
      )}
    </div>
  );
}

/** A number typed in `unit`, written to the row as the whole base-unit number. */
function NumberInput({
  value,
  unit,
  placeholder,
  onChange,
}: {
  value: string;
  unit: Unit;
  placeholder: string;
  onChange: (value: string) => void;
}) {
  const shown = toUnit(value, unit);
  const [text, setText] = useState(shown);
  // Follow outside changes (another unit, the query re-read) without fighting the typing.
  useEffect(() => {
    setText((current) => (fromUnit(current, unit) === value ? current : shown));
  }, [value, unit, shown]);
  const invalid = fromUnit(text, unit) === null;
  return (
    <input
      className={`oc-input ${invalid ? "invalid" : ""}`}
      inputMode="decimal"
      aria-invalid={invalid}
      value={text}
      placeholder={placeholder}
      onChange={(e) => {
        setText(e.target.value);
        const next = fromUnit(e.target.value, unit);
        if (next !== null) onChange(next);
      }}
    />
  );
}

const PLAIN: Unit = { id: "", factor: 1 };

function MinMax({
  row,
  unit,
  onChange,
  min,
  max,
}: {
  row: FilterRow;
  unit: Unit;
  onChange: (row: FilterRow) => void;
  min?: string;
  max?: string;
}) {
  const { t } = useI18n();
  return (
    <>
      <NumberInput value={row.min} unit={unit} placeholder={min ?? t("builder.min")} onChange={(value) => onChange({ ...row, min: value })} />
      <span className="muted">–</span>
      <NumberInput value={row.max} unit={unit} placeholder={max ?? t("builder.max")} onChange={(value) => onChange({ ...row, max: value })} />
    </>
  );
}

function RangeControl({ facet, row, onChange }: CardProps) {
  const { t } = useI18n();
  const units = UNITS[facet.field] ?? [PLAIN];
  const [unit, setUnit] = useState(() => pickUnit(units, [row.min, row.max]));
  // The typed numbers keep their meaning in the newly picked unit (2 → 2 s).
  const changeUnit = (id: string) => {
    const next = units.find((u) => u.id === id) ?? units[0]!;
    const convert = (bound: string) => fromUnit(toUnit(bound, unit), next) ?? bound;
    setUnit(next);
    onChange({ ...row, min: convert(row.min), max: convert(row.max) });
  };
  return (
    <div className="facet-line range">
      <MinMax row={row} unit={unit} onChange={onChange} />
      {units.length > 1 && (
        <select className="oc-select unit" value={unit.id} onChange={(e) => changeUnit(e.target.value)}>
          {units.map((u) => (
            <option key={u.id} value={u.id}>
              {t(`unit.${u.id}` as MessageKey)}
            </option>
          ))}
        </select>
      )}
    </div>
  );
}

const CLASSES = ["2xx", "3xx", "4xx", "5xx"];

function StatusControl({ row, onChange, site, context }: CardProps) {
  const { t } = useI18n();
  const suggest = useSuggestions(site, "status", context);
  const status = toStatus(row);
  const set = (patch: Partial<typeof status>) => onChange(fromStatus({ ...status, ...patch }));
  const classes = status.values.filter(isStatusClass);
  const codes = status.values.filter((value) => !isStatusClass(value));
  const classOptions = [...CLASSES, ...classes.filter((c) => !CLASSES.includes(c))].map((value) => ({
    value,
    label: (
      <>
        <strong>{value}</strong> {t(`statusClass.${value[0]}` as MessageKey)}
      </>
    ),
  }));
  return (
    <div className="stack facet-stack">
      <Segmented<"pick" | "range">
        value={status.mode}
        onChange={(mode) => set({ mode, values: [], min: "", max: "" })}
        options={[
          { value: "pick", label: t("panel.status.pick") },
          { value: "range", label: t("panel.status.range") },
        ]}
      />
      {status.mode === "pick" ? (
        <>
          <ToggleChips options={classOptions} selected={classes} onChange={(next) => set({ values: [...next, ...codes] })} />
          <ValuePicker
            mode="multi"
            values={codes}
            onChange={(next) => set({ values: [...classes, ...next] })}
            suggestions={suggest.suggestions}
            loading={suggest.loading}
            onSearch={suggest.setSearch}
            onOpen={suggest.open}
            isValid={isInteger}
            freeTextHint={t("picker.freeNumber")}
            placeholder={t("panel.status.codes")}
            describe={suggest.describe}
          />
        </>
      ) : (
        <div className="facet-line range">
          <MinMax row={row} unit={PLAIN} onChange={onChange} min="100" max="599" />
        </div>
      )}
    </div>
  );
}

function FlagControl({ facet, row, onChange }: CardProps) {
  const { t } = useI18n();
  return (
    <Segmented<"true" | "false">
      value={row.value === "false" ? "false" : "true"}
      onChange={(value) => onChange({ ...row, value })}
      options={[
        { value: "true", label: t(`panel.flag.${facet.field}.true` as MessageKey) },
        { value: "false", label: t(`panel.flag.${facet.field}.false` as MessageKey) },
      ]}
    />
  );
}

function DateControl({ row, onChange }: CardProps) {
  const { t } = useI18n();
  const date = toDate(row);
  const set = (patch: Partial<typeof date>) => onChange(fromDate({ ...date, ...patch }));
  return (
    <div className="stack facet-stack">
      <Segmented<"last" | "range">
        value={date.mode}
        onChange={(mode) => set({ mode, days: date.days || "30" })}
        options={[
          { value: "last", label: t("panel.date.last") },
          { value: "range", label: t("panel.date.range") },
        ]}
      />
      {date.mode === "last" ? (
        <div className="facet-line">
          <input
            className="oc-input days"
            type="number"
            min={1}
            value={date.days}
            onChange={(e) => set({ days: e.target.value })}
          />
          <span className="muted">{t("builder.days")}</span>
        </div>
      ) : (
        <div className="facet-line range">
          <input className="oc-input" type="date" value={date.from} aria-label={t("builder.from")} onChange={(e) => set({ from: e.target.value })} />
          <span className="muted">–</span>
          <input className="oc-input" type="date" value={date.to} aria-label={t("builder.to")} onChange={(e) => set({ to: e.target.value })} />
        </div>
      )}
    </div>
  );
}
