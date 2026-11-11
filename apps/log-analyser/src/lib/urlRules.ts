// URL rules of the site settings as plain choices ("starts with /blog/", "file extension css")
// instead of regular expressions. The settings still store regular expressions: a rule is
// compiled to one, and a stored expression is read back as a rule when it has one of these
// shapes; anything else stays an expression. Unchanged rules keep their stored text.

export type RuleKind = "starts" | "contains" | "ends" | "exact" | "ext" | "regex";

export interface UrlRule {
  kind: RuleKind;
  /** Typed text (path part) or, for `regex`, the expression. */
  value: string;
  /** File extensions of an `ext` rule, without the dot. */
  exts: string[];
  /** The stored regular expression. */
  raw: string;
}

export const RULE_KINDS: RuleKind[] = ["starts", "contains", "ends", "exact", "ext", "regex"];

const META = /[\\.+*?()|[\]{}^$]/g;

/** `text` as a regular expression matching it literally. */
export function escapeRegex(text: string): string {
  return text.replace(META, (c) => `\\${c}`);
}

/** The literal text a regular expression matches, or null when it is not a plain literal. */
function literal(pattern: string): string | null {
  let text = "";
  for (let index = 0; index < pattern.length; index += 1) {
    const char = pattern[index]!;
    if (char === "\\") {
      const next = pattern[index + 1];
      if (next === undefined || /[A-Za-z0-9]/.test(next)) return null;
      text += next;
      index += 1;
    } else if ("\\.+*?()|[]{}^$".includes(char)) {
      return null;
    } else {
      text += char;
    }
  }
  return text;
}

const EXTENSION = /^[A-Za-z0-9]+$/;
const EXT_RULE = /^\\\.(?:\(([A-Za-z0-9]+(?:\|[A-Za-z0-9]+)*)\)|([A-Za-z0-9]+))(?:\(\\\?\|\$\)|\$)$/;

/** Extensions as typed (`.CSS`, ` js `) in the form a rule stores them. */
export function cleanExtensions(exts: string[]): string[] {
  const cleaned = exts.map((ext) => ext.trim().replace(/^\.+/, "")).filter((ext) => EXTENSION.test(ext));
  return [...new Set(cleaned)];
}

/** The regular expression of a rule; empty when nothing is typed yet. */
export function compileRule(rule: Pick<UrlRule, "kind" | "value" | "exts">): string {
  const value = rule.value.trim();
  switch (rule.kind) {
    case "starts":
      return value ? `^${escapeRegex(value)}` : "";
    case "contains":
      return value ? escapeRegex(value) : "";
    case "ends":
      return value ? `${escapeRegex(value)}$` : "";
    case "exact":
      return value ? `^${escapeRegex(value)}$` : "";
    case "ext": {
      const exts = cleanExtensions(rule.exts);
      if (exts.length === 0) return "";
      // Paths may carry a query string after the extension (`/app.js?v=3`).
      return `\\.${exts.length > 1 ? `(${exts.join("|")})` : exts[0]}(\\?|$)`;
    }
    case "regex":
      return value;
  }
}

/** A stored regular expression as the simplest rule that has exactly this text. */
export function parseRule(raw: string): UrlRule {
  const rule = (kind: RuleKind, value = "", exts: string[] = []): UrlRule => ({ kind, value, exts, raw });
  const ext = EXT_RULE.exec(raw);
  if (ext) return rule("ext", "", (ext[1] ?? ext[2] ?? "").split("|"));
  const anchoredStart = raw.startsWith("^");
  const anchoredEnd = raw.endsWith("$") && !raw.endsWith("\\$");
  const inner = raw.slice(anchoredStart ? 1 : 0, anchoredEnd ? -1 : undefined);
  const text = literal(inner);
  if (text === null || text.length === 0) return rule("regex", raw);
  if (anchoredStart && anchoredEnd) return rule("exact", text);
  if (anchoredStart) return rule("starts", text);
  if (anchoredEnd) return rule("ends", text);
  return rule("contains", text);
}

/** A rule after an edit: its expression follows what is now typed. */
export function editRule(rule: UrlRule, patch: Partial<Pick<UrlRule, "kind" | "value" | "exts">>): UrlRule {
  const next = { ...rule, ...patch };
  return { ...next, raw: compileRule(next) };
}

export const EMPTY_RULE: UrlRule = { kind: "starts", value: "", exts: [], raw: "" };
