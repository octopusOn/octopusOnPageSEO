// What the assistant panel shows about a chat: tool names in the page's language, a call's
// arguments in a line, and whether a turn is still going.

import type { ChatEntry, ChatWriter, WriterEngine } from "../../api/types";

const NAMES: Record<WriterEngine, string> = { claude: "Claude", chatgpt: "ChatGPT", gemini: "Gemini", server: "OpenAI-compatible" };

/** A writer's name: the assistant, or the server's host. */
export function writerName(writer: Pick<ChatWriter, "engine" | "name">): string {
  return writer.engine === "server" && writer.name ? writer.name : NAMES[writer.engine];
}

/** The name a turn's writer is kept under (`claude`, or the server's label). */
export function turnWriterName(writer: string): string {
  return writer in NAMES ? NAMES[writer as WriterEngine] : writer;
}

/** A tool's name in the page's language, else the title the program gives it. */
export function toolLabel(name: string, title: string, t: (key: string) => string): string {
  const key = `chat.tool_${name}`;
  const text = t(key);
  return text === key ? title : text;
}

/** Arguments that say nothing to the person. */
const QUIET = new Set(["lang", "project_id", "allow_spend_usd", "price_only"]);

/** A call's arguments in one line: `domain: rival.com · keywords: a, b, c +2`. */
export function argumentLine(args: Record<string, unknown> | null | undefined): string {
  if (!args) return "";
  const parts: string[] = [];
  for (const [name, value] of Object.entries(args)) {
    if (QUIET.has(name) || value === null || value === undefined || value === false || value === "") continue;
    let shown: string;
    if (Array.isArray(value)) {
      const items = value.filter((item) => typeof item === "string" || typeof item === "number").map(String);
      if (!items.length) continue;
      shown = items.slice(0, 3).join(", ") + (items.length > 3 ? ` +${items.length - 3}` : "");
    } else if (typeof value === "object") {
      continue;
    } else {
      shown = String(value);
    }
    parts.push(`${name}: ${shown.length > 60 ? `${shown.slice(0, 59)}…` : shown}`);
  }
  return parts.join(" · ");
}

/** A turn is still going: the chat neither ended it nor waits for the user. */
export function turnOpen(messages: ChatEntry[]): boolean {
  const last = messages[messages.length - 1];
  if (!last) return false;
  if (last.kind === "turn" || last.kind === "error") return false;
  if (last.kind === "approval") return last.decision !== undefined;
  return true;
}

/** The first questions offered in an empty chat (`chat.…` keys). */
export const STARTERS = ["chat.starterWeek", "chat.starterFocus", "chat.starterAudit", "chat.starterClose"] as const;
