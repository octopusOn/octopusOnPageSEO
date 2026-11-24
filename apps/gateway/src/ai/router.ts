// Smart cost-aware routing (`octopuson-auto`) and managed model alias resolution.

export interface AutoRouteMessage {
  role: string;
  content?: string | Array<Record<string, unknown>> | null;
  tool_calls?: unknown[];
}

export interface AutoRoutePayload {
  messages: AutoRouteMessage[];
  tools?: unknown[];
}

export interface AutoRouteDecision {
  tier: "fast" | "pro";
  reason: string;
}

export interface AliasCandidate {
  connectorId: string;
  apiModelId: string;
}

/** Complex reasoning, coding, multi-step planning, or high-stakes browser workflow cues (TR + EN). */
const COMPLEX_PROMPT_RE =
  /\b(bilet|uçuş|ucus|rezervasyon|sipariş|siparis|karşılaştır|karsilastir|mimari|refactor|debug|hata ayıkla|algoritma|sql|migration|planla|analiz et|strateji|flight|booking|checkout|compare|architecture|implement|analyze|multi-step|workflow|audit)\b/i;

function messageTextLengthAndVision(messages: AutoRouteMessage[]): { totalChars: number; hasVision: boolean; lastUserText: string } {
  let totalChars = 0;
  let hasVision = false;
  let lastUserText = "";

  for (const msg of messages) {
    let chunk = "";
    if (typeof msg.content === "string") {
      chunk = msg.content;
    } else if (Array.isArray(msg.content)) {
      for (const part of msg.content) {
        if (!part || typeof part !== "object") continue;
        if (typeof part.text === "string") chunk += `${part.text}\n`;
        if (part.type === "image_url" || part.type === "image" || part.type === "input_image") {
          hasVision = true;
        }
      }
    }
    totalChars += chunk.length;
    if (msg.role === "user" && chunk.trim()) {
      lastUserText = chunk.trim();
    }
  }
  return { totalChars, hasVision, lastUserText };
}

/**
 * Classifies a request for `octopuson-auto`:
 * - Simple summaries, translations, short Q&A -> `fast` tier (saves ~40–70% credits)
 * - Vision, tool-calling browser/agent loops, deep threads, complex coding/planning -> `pro` tier
 */
export function classifyAutoRoute(payload: AutoRoutePayload): AutoRouteDecision {
  const hasTools = Array.isArray(payload.tools) && payload.tools.length > 0;
  const { totalChars, hasVision, lastUserText } = messageTextLengthAndVision(payload.messages);
  const nonSystemCount = payload.messages.filter((m) => m.role !== "system").length;

  if (hasTools && (nonSystemCount >= 3 || COMPLEX_PROMPT_RE.test(lastUserText) || totalChars > 3500)) {
    return { tier: "pro", reason: "agent_tools_complex" };
  }
  if (hasVision) {
    return { tier: "pro", reason: "multimodal_vision" };
  }
  if (totalChars > 6000 || nonSystemCount >= 8) {
    return { tier: "pro", reason: "long_context" };
  }
  if (COMPLEX_PROMPT_RE.test(lastUserText)) {
    return { tier: "pro", reason: "complex_task" };
  }
  if (hasTools) {
    return { tier: "fast", reason: "light_tool_step" };
  }
  return { tier: "fast", reason: "simple_fast_query" };
}

/** Ordered candidate chains for managed OctopusOn aliases. */
export const MANAGED_ALIAS_TARGETS: Record<string, AliasCandidate[]> = {
  "octopuson-auto:fast": [
    { connectorId: "google", apiModelId: "gemini-2.5-flash" },
    { connectorId: "openai", apiModelId: "gpt-5-mini" },
    { connectorId: "anthropic", apiModelId: "claude-haiku-4-5" },
    { connectorId: "deepseek", apiModelId: "deepseek-chat" },
    { connectorId: "groq", apiModelId: "llama-3.3-70b-versatile" },
    { connectorId: "openrouter", apiModelId: "openrouter/auto" },
  ],
  "octopuson-auto:pro": [
    { connectorId: "anthropic", apiModelId: "claude-sonnet-4-6" },
    { connectorId: "openai", apiModelId: "gpt-5" },
    { connectorId: "google", apiModelId: "gemini-2.5-pro" },
    { connectorId: "anthropic", apiModelId: "claude-sonnet-4-5" },
    { connectorId: "openai", apiModelId: "gpt-5-mini" },
    { connectorId: "openrouter", apiModelId: "openrouter/auto" },
  ],
  "octopuson-agent-pro": [
    { connectorId: "anthropic", apiModelId: "claude-sonnet-4-6" },
    { connectorId: "openai", apiModelId: "gpt-5-mini" },
    { connectorId: "anthropic", apiModelId: "claude-sonnet-4-5" },
    { connectorId: "google", apiModelId: "gemini-2.5-flash" },
    { connectorId: "openrouter", apiModelId: "openrouter/auto" },
  ],
  "octopuson-doc-fast": [
    { connectorId: "google", apiModelId: "gemini-2.5-flash" },
    { connectorId: "openai", apiModelId: "gpt-5-mini" },
    { connectorId: "anthropic", apiModelId: "claude-3-5-haiku" },
    { connectorId: "deepseek", apiModelId: "deepseek-chat" },
    { connectorId: "openrouter", apiModelId: "openrouter/auto" },
  ],
};

export const PUBLIC_MANAGED_ALIASES = ["octopuson-auto", "octopuson-agent-pro", "octopuson-doc-fast"] as const;
