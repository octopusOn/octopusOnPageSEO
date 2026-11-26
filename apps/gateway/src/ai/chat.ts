// Unified multi-provider AI chat gateway (`/v1/ai/chat/completions`, `/v1/ai/chat`, `/v1/ai/models`).
// Supports OpenAI-compatible, Anthropic Messages (with automatic prompt caching), Google Gemini,
// real-time SSE streaming (`stream: true`), smart cost-aware routing (`octopuson-auto`), and per-app credit caps.
// Zero prompts or responses are ever persisted — only metadata (connector, app, status, cost).

import {
  aiCatalogEntry,
  chargedSince,
  checkAppBudget,
  type Connector,
  microsToCredits,
  microsToUsd,
  monthSpend,
  noteProviderProblem,
  recordUsage,
  secretNames,
  settle,
  settleHold,
  startOfUtcDay,
  summarizeTokenUsage,
  type TokenOwner,
  usdToMicros,
} from "@octopusseo/cloud-core";

import { AVAILABLE_HEADER, CHARGE_HEADER, problem, type ProxyDeps, reserve } from "../proxy.ts";
import { classifyAutoRoute, MANAGED_ALIAS_TARGETS, PUBLIC_MANAGED_ALIASES } from "./router.ts";
import { buildNormalizedSseResponse } from "./stream.ts";

export const CREDITS_CHARGED_HEADER = "X-Octopus-Credits-Charged";
export const CREDITS_AVAILABLE_HEADER = "X-Octopus-Credits-Available";
export const ROUTED_MODEL_HEADER = "X-Octopus-Routed-Model";
export const ROUTE_REASON_HEADER = "X-Octopus-Route-Reason";

const ROUTE = "/v1/ai/chat/completions";
const MAX_BODY_BYTES = 4 * 1024 * 1024;
const KNOWN_AI_CONNECTORS = ["openai", "anthropic", "google", "xai", "deepseek", "mistral", "groq", "openrouter"] as const;

const usd = (micros: number) => microsToUsd(micros).toFixed(6);

interface OpenAIChatTool {
  type: "function";
  function: {
    name: string;
    description?: string;
    parameters?: Record<string, unknown>;
  };
}

interface OpenAIChatMessage {
  role: "system" | "user" | "assistant" | "tool";
  content?: string | Array<Record<string, unknown>> | null;
  tool_calls?: Array<{ id?: string; type?: string; function?: { name?: string; arguments?: string } }>;
  tool_call_id?: string;
  name?: string;
}

interface ChatCompletionPayload {
  model: string;
  messages: OpenAIChatMessage[];
  tools?: OpenAIChatTool[];
  tool_choice?: unknown;
  temperature?: number;
  max_tokens?: number;
  max_completion_tokens?: number;
  reasoning_effort?: "minimal" | "low" | "medium" | "high";
  response_format?: unknown;
  stream?: boolean;
}

function inferConnectorFromModel(rawModel: string): { connectorId: string | null; apiModelId: string } {
  const clean = rawModel.trim();
  const slash = clean.indexOf("/");
  if (slash > 0) {
    const prefix = clean.slice(0, slash).toLowerCase();
    const rest = clean.slice(slash + 1).trim();
    if (prefix === "octopuson") {
      return { connectorId: null, apiModelId: rest };
    }
    if ((KNOWN_AI_CONNECTORS as readonly string[]).includes(prefix)) {
      return { connectorId: prefix, apiModelId: prefix === "openrouter" ? clean : rest };
    }
  }
  const lower = clean.toLowerCase();
  if (/^(gpt-|o1|o3|o4|chatgpt-)/.test(lower)) return { connectorId: "openai", apiModelId: clean };
  if (lower.startsWith("claude-")) return { connectorId: "anthropic", apiModelId: clean };
  if (lower.startsWith("gemini-")) return { connectorId: "google", apiModelId: clean };
  if (lower.startsWith("grok-")) return { connectorId: "xai", apiModelId: clean };
  if (lower.startsWith("deepseek-")) return { connectorId: "deepseek", apiModelId: clean };
  if (/^(mistral-|codestral|pixtral|ministral)/.test(lower)) return { connectorId: "mistral", apiModelId: clean };
  if (lower.includes("versatile") || lower.startsWith("llama-3.3")) return { connectorId: "groq", apiModelId: clean };
  return { connectorId: null, apiModelId: clean };
}

async function loadUsableAiConnector(
  deps: ProxyDeps,
  owner: TokenOwner,
  connectorId: string,
): Promise<{ connector: Connector; apiKey: string } | null> {
  const loaded = await deps.registry.connector(connectorId);
  if (!loaded || !loaded.connector.server_only || loaded.connector.pricing.cost.from !== "tokens") return null;
  if (loaded.connector.status !== "active" && !(loaded.connector.status === "test" && owner.role === "admin")) return null;
  const [secret] = secretNames(loaded.connector);
  const apiKey = secret ? loaded.secrets[secret] : undefined;
  return apiKey ? { connector: loaded.connector, apiKey } : null;
}

async function resolveTargetConnector(
  deps: ProxyDeps,
  owner: TokenOwner,
  requestedModel: string,
  payload: ChatCompletionPayload,
): Promise<{
  connector: Connector;
  apiKey: string;
  apiModelId: string;
  routeTier?: "fast" | "pro";
  routeReason?: string;
} | null> {
  const parsed = inferConnectorFromModel(requestedModel);
  const aliasKey = parsed.apiModelId.toLowerCase();

  // Smart cost-aware router: `octopuson-auto` (or `auto`)
  if (aliasKey === "octopuson-auto" || aliasKey === "auto") {
    const decision = classifyAutoRoute(payload);
    const chain = MANAGED_ALIAS_TARGETS[`octopuson-auto:${decision.tier}`] ?? [];
    for (const candidate of chain) {
      const found = await loadUsableAiConnector(deps, owner, candidate.connectorId);
      if (found) {
        return {
          ...found,
          apiModelId: candidate.apiModelId,
          routeTier: decision.tier,
          routeReason: decision.reason,
        };
      }
    }
    return null;
  }

  const aliasChain = MANAGED_ALIAS_TARGETS[aliasKey];
  if (aliasChain) {
    for (const candidate of aliasChain) {
      const found = await loadUsableAiConnector(deps, owner, candidate.connectorId);
      if (found) return { ...found, apiModelId: candidate.apiModelId, routeReason: `alias:${aliasKey}` };
    }
    return null;
  }

  if (parsed.connectorId) {
    const direct = await loadUsableAiConnector(deps, owner, parsed.connectorId);
    if (direct) return { ...direct, apiModelId: parsed.apiModelId };
  }

  // Fallback to OpenRouter if configured and active
  const router = await loadUsableAiConnector(deps, owner, "openrouter");
  if (router) {
    const routerModel = requestedModel.includes("/")
      ? requestedModel
      : parsed.connectorId
        ? `${parsed.connectorId}/${parsed.apiModelId}`
        : requestedModel;
    return { ...router, apiModelId: routerModel, routeReason: "openrouter_fallback" };
  }

  return null;
}

function parseDataUrl(url: string): { mediaType: string; data: string } | null {
  const m = /^data:(image\/[a-z0-9.+-]+);base64,([A-Za-z0-9+/=]+)$/i.exec(url.trim());
  return m ? { mediaType: m[1]!, data: m[2]! } : null;
}

function extractTextFromContent(content: OpenAIChatMessage["content"]): string {
  if (typeof content === "string") return content;
  if (!Array.isArray(content)) return "";
  return content
    .map((part) => (part && typeof part === "object" && typeof part.text === "string" ? part.text : ""))
    .filter(Boolean)
    .join("\n");
}

function safeJsonObject(raw: unknown): Record<string, unknown> {
  if (raw && typeof raw === "object" && !Array.isArray(raw)) return raw as Record<string, unknown>;
  if (typeof raw !== "string") return {};
  try {
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? (parsed as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

/** Builds an Anthropic Messages API request with automatic ephemeral prompt caching on system prompts & tools. */
function buildAnthropicRequest(
  connector: Connector,
  apiKey: string,
  apiModelId: string,
  payload: ChatCompletionPayload,
  stream: boolean,
): Request {
  const systemParts: string[] = [];
  const messages: Array<{ role: "user" | "assistant"; content: Array<Record<string, unknown>> }> = [];

  const pushMsg = (role: "user" | "assistant", blocks: Array<Record<string, unknown>>) => {
    if (blocks.length === 0) return;
    const prev = messages[messages.length - 1];
    if (prev && prev.role === role) prev.content.push(...blocks);
    else messages.push({ role, content: [...blocks] });
  };

  for (const msg of payload.messages) {
    if (msg.role === "system") {
      const txt = extractTextFromContent(msg.content);
      if (txt) systemParts.push(txt);
    } else if (msg.role === "user") {
      const blocks: Array<Record<string, unknown>> = [];
      if (typeof msg.content === "string") {
        blocks.push({ type: "text", text: msg.content });
      } else if (Array.isArray(msg.content)) {
        for (const p of msg.content) {
          if (p.type === "text" && typeof p.text === "string") {
            blocks.push({ type: "text", text: p.text });
          } else if (p.type === "image_url" && p.image_url && typeof p.image_url === "object") {
            const parsed = parseDataUrl(String((p.image_url as { url?: string }).url ?? ""));
            if (parsed) blocks.push({ type: "image", source: { type: "base64", media_type: parsed.mediaType, data: parsed.data } });
          }
        }
      }
      pushMsg("user", blocks);
    } else if (msg.role === "assistant") {
      const blocks: Array<Record<string, unknown>> = [];
      const txt = extractTextFromContent(msg.content);
      if (txt) blocks.push({ type: "text", text: txt });
      for (const tc of msg.tool_calls ?? []) {
        if (tc.function?.name) {
          blocks.push({
            type: "tool_use",
            id: tc.id || `toolu_${Date.now()}`,
            name: tc.function.name,
            input: safeJsonObject(tc.function.arguments),
          });
        }
      }
      pushMsg("assistant", blocks);
    } else if (msg.role === "tool") {
      pushMsg("user", [
        {
          type: "tool_result",
          tool_use_id: msg.tool_call_id || "toolu_0",
          content: extractTextFromContent(msg.content),
        },
      ]);
    }
  }

  const body: Record<string, unknown> = {
    model: apiModelId,
    max_tokens: Math.max(256, Math.min(16384, payload.max_completion_tokens ?? payload.max_tokens ?? 4096)),
    messages,
    ...(stream ? { stream: true } : {}),
  };

  if (systemParts.length > 0) {
    const joined = systemParts.join("\n\n");
    const shouldCacheSystem = joined.length >= 1024 || (Array.isArray(payload.tools) && payload.tools.length > 0);
    body.system = shouldCacheSystem
      ? [{ type: "text", text: joined, cache_control: { type: "ephemeral" } }]
      : joined;
  }

  if (typeof payload.temperature === "number") body.temperature = payload.temperature;

  if (Array.isArray(payload.tools) && payload.tools.length > 0) {
    body.tools = payload.tools.map((t, idx) => ({
      name: t.function.name,
      description: t.function.description ?? "",
      input_schema: t.function.parameters ?? { type: "object", properties: {} },
      // Attach ephemeral prompt cache breakpoint on the final tool schema so multi-step agent loops get ~90% input discount
      ...(idx === payload.tools!.length - 1 ? { cache_control: { type: "ephemeral" } } : {}),
    }));
  }

  return new Request(`${connector.upstream}/v1/messages`, {
    method: "POST",
    headers: {
      "content-type": "application/json",
      "x-api-key": apiKey,
      "anthropic-version": "2023-06-01",
    },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(connector.limits.timeout_s * 1000),
  });
}

async function callAnthropic(
  deps: ProxyDeps,
  connector: Connector,
  apiKey: string,
  apiModelId: string,
  payload: ChatCompletionPayload,
): Promise<{ status: number; rawUpstream: unknown; normalized: Record<string, unknown> | null; errorText?: string }> {
  const req = buildAnthropicRequest(connector, apiKey, apiModelId, payload, false);
  const resp = await deps.fetch(req);
  const text = await resp.text();
  if (!resp.ok) return { status: resp.status, rawUpstream: null, normalized: null, errorText: text.slice(0, 300) };

  const data = JSON.parse(text) as {
    id?: string;
    model?: string;
    stop_reason?: string;
    content?: Array<{ type: string; text?: string; id?: string; name?: string; input?: Record<string, unknown> }>;
    usage?: {
      input_tokens?: number;
      output_tokens?: number;
      cache_read_input_tokens?: number;
      cache_creation_input_tokens?: number;
    };
  };

  const textParts: string[] = [];
  const toolCalls: Array<{ id: string; type: "function"; function: { name: string; arguments: string } }> = [];
  for (const block of data.content ?? []) {
    if (block.type === "text" && typeof block.text === "string") textParts.push(block.text);
    else if (block.type === "tool_use" && block.name) {
      toolCalls.push({
        id: block.id || `call_${Date.now()}_${toolCalls.length}`,
        type: "function",
        function: { name: block.name, arguments: JSON.stringify(block.input ?? {}) },
      });
    }
  }

  const inputTok = Number(data.usage?.input_tokens ?? 0);
  const cacheRead = Number(data.usage?.cache_read_input_tokens ?? 0);
  const cacheWrite = Number(data.usage?.cache_creation_input_tokens ?? 0);
  const outputTok = Number(data.usage?.output_tokens ?? 0);
  const promptTotal = inputTok + cacheRead + cacheWrite;

  return {
    status: resp.status,
    rawUpstream: data,
    normalized: {
      id: data.id ?? `chatcmpl_${Date.now()}`,
      object: "chat.completion",
      model: data.model ?? apiModelId,
      choices: [
        {
          index: 0,
          finish_reason: toolCalls.length > 0 ? "tool_calls" : data.stop_reason ?? "stop",
          message: {
            role: "assistant",
            content: textParts.join("\n") || null,
            ...(toolCalls.length > 0 ? { tool_calls: toolCalls } : {}),
          },
        },
      ],
      usage: {
        prompt_tokens: promptTotal,
        completion_tokens: outputTok,
        total_tokens: promptTotal + outputTok,
        ...(cacheRead > 0 ? { prompt_tokens_details: { cached_tokens: cacheRead } } : {}),
      },
    },
  };
}

/** Builds a Google Gemini `generateContent` or `streamGenerateContent?alt=sse` request. */
function buildGeminiRequest(
  connector: Connector,
  apiKey: string,
  apiModelId: string,
  payload: ChatCompletionPayload,
  stream: boolean,
): Request {
  const systemParts: string[] = [];
  const contents: Array<{ role: "user" | "model"; parts: Array<Record<string, unknown>> }> = [];
  const toolIdToName = new Map<string, string>();

  const pushPart = (role: "user" | "model", parts: Array<Record<string, unknown>>) => {
    if (parts.length === 0) return;
    const prev = contents[contents.length - 1];
    if (prev && prev.role === role) prev.parts.push(...parts);
    else contents.push({ role, parts: [...parts] });
  };

  for (const msg of payload.messages) {
    if (msg.role === "system") {
      const txt = extractTextFromContent(msg.content);
      if (txt) systemParts.push(txt);
    } else if (msg.role === "user") {
      const parts: Array<Record<string, unknown>> = [];
      if (typeof msg.content === "string") {
        parts.push({ text: msg.content });
      } else if (Array.isArray(msg.content)) {
        for (const p of msg.content) {
          if (p.type === "text" && typeof p.text === "string") parts.push({ text: p.text });
          else if (p.type === "image_url" && p.image_url && typeof p.image_url === "object") {
            const parsed = parseDataUrl(String((p.image_url as { url?: string }).url ?? ""));
            if (parsed) parts.push({ inlineData: { mimeType: parsed.mediaType, data: parsed.data } });
          }
        }
      }
      pushPart("user", parts);
    } else if (msg.role === "assistant") {
      const parts: Array<Record<string, unknown>> = [];
      const txt = extractTextFromContent(msg.content);
      if (txt) parts.push({ text: txt });
      for (const tc of msg.tool_calls ?? []) {
        if (tc.function?.name) {
          if (tc.id) toolIdToName.set(tc.id, tc.function.name);
          parts.push({ functionCall: { name: tc.function.name, args: safeJsonObject(tc.function.arguments) } });
        }
      }
      pushPart("model", parts);
    } else if (msg.role === "tool") {
      const fnName = msg.name || (msg.tool_call_id ? toolIdToName.get(msg.tool_call_id) : undefined) || "tool";
      pushPart("user", [{ functionResponse: { name: fnName, response: { result: extractTextFromContent(msg.content) } } }]);
    }
  }

  const body: Record<string, unknown> = {
    contents,
    generationConfig: {
      maxOutputTokens: Math.max(256, Math.min(16384, payload.max_completion_tokens ?? payload.max_tokens ?? 4096)),
      ...(typeof payload.temperature === "number" ? { temperature: payload.temperature } : {}),
    },
  };
  if (systemParts.length > 0) body.systemInstruction = { parts: [{ text: systemParts.join("\n\n") }] };
  if (Array.isArray(payload.tools) && payload.tools.length > 0) {
    body.tools = [
      {
        functionDeclarations: payload.tools.map((t) => ({
          name: t.function.name,
          description: t.function.description ?? "",
          parameters: t.function.parameters ?? { type: "OBJECT", properties: {} },
        })),
      },
    ];
  }

  const action = stream ? "streamGenerateContent?alt=sse" : "generateContent";
  const endpoint = `${connector.upstream}/v1beta/models/${encodeURIComponent(apiModelId)}:${action}`;
  return new Request(endpoint, {
    method: "POST",
    headers: { "content-type": "application/json", "x-goog-api-key": apiKey },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(connector.limits.timeout_s * 1000),
  });
}

async function callGemini(
  deps: ProxyDeps,
  connector: Connector,
  apiKey: string,
  apiModelId: string,
  payload: ChatCompletionPayload,
): Promise<{ status: number; rawUpstream: unknown; normalized: Record<string, unknown> | null; errorText?: string }> {
  const req = buildGeminiRequest(connector, apiKey, apiModelId, payload, false);
  const resp = await deps.fetch(req);
  const text = await resp.text();
  if (!resp.ok) return { status: resp.status, rawUpstream: null, normalized: null, errorText: text.slice(0, 300) };

  const data = JSON.parse(text) as {
    modelVersion?: string;
    candidates?: Array<{
      finishReason?: string;
      content?: { parts?: Array<{ text?: string; functionCall?: { name?: string; args?: Record<string, unknown> } }> };
    }>;
    usageMetadata?: {
      promptTokenCount?: number;
      cachedContentTokenCount?: number;
      candidatesTokenCount?: number;
      thoughtsTokenCount?: number;
    };
  };

  const textParts: string[] = [];
  const toolCalls: Array<{ id: string; type: "function"; function: { name: string; arguments: string } }> = [];
  for (const part of data.candidates?.[0]?.content?.parts ?? []) {
    if (typeof part.text === "string" && part.text) textParts.push(part.text);
    else if (part.functionCall?.name) {
      toolCalls.push({
        id: `gem_${Date.now()}_${toolCalls.length}`,
        type: "function",
        function: { name: part.functionCall.name, arguments: JSON.stringify(part.functionCall.args ?? {}) },
      });
    }
  }
  const promptTok = Number(data.usageMetadata?.promptTokenCount ?? 0);
  const cachedTok = Number(data.usageMetadata?.cachedContentTokenCount ?? 0);
  const compTok = Number(data.usageMetadata?.candidatesTokenCount ?? 0) + Number(data.usageMetadata?.thoughtsTokenCount ?? 0);

  return {
    status: resp.status,
    rawUpstream: { ...data, model: data.modelVersion ?? apiModelId },
    normalized: {
      id: `chatcmpl_gem_${Date.now()}`,
      object: "chat.completion",
      model: data.modelVersion ?? apiModelId,
      choices: [
        {
          index: 0,
          finish_reason: toolCalls.length > 0 ? "tool_calls" : data.candidates?.[0]?.finishReason ?? "stop",
          message: {
            role: "assistant",
            content: textParts.join("\n") || null,
            ...(toolCalls.length > 0 ? { tool_calls: toolCalls } : {}),
          },
        },
      ],
      usage: {
        prompt_tokens: promptTok,
        completion_tokens: compTok,
        total_tokens: promptTok + compTok,
        ...(cachedTok > 0 ? { prompt_tokens_details: { cached_tokens: cachedTok } } : {}),
      },
    },
  };
}

/** Builds an OpenAI-compatible Chat Completions request (non-streaming or SSE streaming with usage). */
function buildOpenAICompatibleRequest(
  connector: Connector,
  apiKey: string,
  apiModelId: string,
  payload: ChatCompletionPayload,
  stream: boolean,
): Request {
  const path = connector.routes[0]?.path ?? "/v1/chat/completions";
  const isOpenAiReasoning = connector.id === "openai" && /^(gpt-5|o1|o3|o4)/i.test(apiModelId);
  const isOpenAiGpt5 = connector.id === "openai" && /^gpt-5/i.test(apiModelId);
  const outBody: Record<string, unknown> = {
    model: apiModelId,
    messages: payload.messages,
  };
  let effectiveEffort: string | undefined;
  if (isOpenAiGpt5) {
    effectiveEffort = payload.reasoning_effort ?? (/mini|nano/i.test(apiModelId) ? "minimal" : "low");
    outBody.reasoning_effort = effectiveEffort;
  } else if (isOpenAiReasoning && payload.reasoning_effort) {
    effectiveEffort = payload.reasoning_effort;
    outBody.reasoning_effort = effectiveEffort;
  }
  const maxOut = payload.max_completion_tokens ?? payload.max_tokens;
  if (typeof maxOut === "number" && Number.isFinite(maxOut)) {
    if (isOpenAiReasoning) {
      // Reserve headroom for reasoning tokens on non-minimal reasoning calls so visible output is never starved to ""
      const withHeadroom =
        effectiveEffort === "minimal" || payload.max_completion_tokens !== undefined
          ? maxOut
          : Math.min(16384, Math.max(maxOut, 2048) + 2048);
      outBody.max_completion_tokens = withHeadroom;
    } else {
      outBody.max_tokens = maxOut;
    }
  }
  if (!isOpenAiReasoning && typeof payload.temperature === "number" && Number.isFinite(payload.temperature)) {
    outBody.temperature = payload.temperature;
  }
  if (Array.isArray(payload.tools) && payload.tools.length > 0) {
    outBody.tools = payload.tools;
    if (payload.tool_choice !== undefined) outBody.tool_choice = payload.tool_choice;
  }
  if (payload.response_format !== undefined) {
    outBody.response_format = payload.response_format;
  }
  if (stream) {
    outBody.stream = true;
    outBody.stream_options = { include_usage: true };
  }

  const headers: Record<string, string> = {
    "content-type": "application/json",
    authorization: `Bearer ${apiKey}`,
  };
  if (connector.id === "openrouter") {
    headers["http-referer"] = "https://octopuson.com";
    headers["x-title"] = "OctopusOn";
  }

  return new Request(`${connector.upstream}${path}`, {
    method: "POST",
    headers,
    body: JSON.stringify(outBody),
    signal: AbortSignal.timeout(connector.limits.timeout_s * 1000),
  });
}

async function callOpenAICompatible(
  deps: ProxyDeps,
  connector: Connector,
  apiKey: string,
  apiModelId: string,
  payload: ChatCompletionPayload,
): Promise<{ status: number; rawUpstream: unknown; normalized: Record<string, unknown> | null; errorText?: string }> {
  const req = buildOpenAICompatibleRequest(connector, apiKey, apiModelId, payload, false);
  const resp = await deps.fetch(req);
  const text = await resp.text();
  if (!resp.ok) return { status: resp.status, rawUpstream: null, normalized: null, errorText: text.slice(0, 300) };

  const data = JSON.parse(text) as Record<string, unknown>;
  return { status: resp.status, rawUpstream: data, normalized: data };
}

export async function aiModelsCatalog(deps: ProxyDeps, owner: TokenOwner): Promise<Response> {
  const settings = await deps.registry.settings();
  const providers = (await deps.registry.connectors())
    .map(({ connector }) => aiCatalogEntry(connector, settings.markup))
    .filter((entry) => entry && (entry.status === "active" || owner.role === "admin"));
  return Response.json(
    {
      credit_unit_micros: settings.creditUnitMicros,
      providers,
      aliases: [...PUBLIC_MANAGED_ALIASES],
    },
    { headers: { "cache-control": "no-store" } },
  );
}

export async function aiChatCompletions(
  deps: ProxyDeps,
  owner: TokenOwner,
  request: Request,
  app: string | null,
): Promise<Response> {
  const now = deps.now ?? Date.now;
  const started = now();
  const contentLength = Number(request.headers.get("content-length") ?? 0);
  if (Number.isFinite(contentLength) && contentLength > MAX_BODY_BYTES) {
    return problem(413, "payload_too_large", "Request body exceeds the maximum size for AI chat.");
  }

  const rawBody = (await request.json().catch(() => null)) as Partial<ChatCompletionPayload> | null;
  if (!rawBody || typeof rawBody !== "object" || !Array.isArray(rawBody.messages) || rawBody.messages.length === 0) {
    return problem(400, "invalid_request", "Send a JSON body with model and a non-empty messages array.");
  }

  const requestedModel = typeof rawBody.model === "string" && rawBody.model.trim() ? rawBody.model.trim() : "octopuson-auto";
  const wantsStream = rawBody.stream === true;
  const payload: ChatCompletionPayload = {
    model: requestedModel,
    messages: rawBody.messages as OpenAIChatMessage[],
    tools: Array.isArray(rawBody.tools) ? (rawBody.tools as OpenAIChatTool[]) : undefined,
    tool_choice: rawBody.tool_choice,
    temperature: typeof rawBody.temperature === "number" ? rawBody.temperature : undefined,
    max_tokens: typeof rawBody.max_tokens === "number" ? rawBody.max_tokens : undefined,
    max_completion_tokens: typeof rawBody.max_completion_tokens === "number" ? rawBody.max_completion_tokens : undefined,
    reasoning_effort:
      rawBody.reasoning_effort === "minimal" ||
      rawBody.reasoning_effort === "low" ||
      rawBody.reasoning_effort === "medium" ||
      rawBody.reasoning_effort === "high"
        ? rawBody.reasoning_effort
        : undefined,
    response_format: rawBody.response_format,
    stream: wantsStream,
  };

  const resolved = await resolveTargetConnector(deps, owner, requestedModel, payload);
  if (!resolved) {
    return problem(
      503,
      "connector_unavailable",
      `Model "${requestedModel}" is not currently active with OctopusOn credits. Choose another model or use your own API key.`,
    );
  }

  const { connector, apiKey, apiModelId, routeTier, routeReason } = resolved;
  payload.model = apiModelId;

  const wait = deps.limiter.take(`${owner.tokenId}:${connector.id}`, connector.limits.rpm);
  if (wait > 0) return problem(429, "rate_limited", "Too many AI requests; try again shortly.", { "retry-after": String(wait) });

  const release = deps.concurrency.acquire(`${owner.userId}:${connector.id}`, connector.limits.concurrency);
  if (!release) return problem(429, "too_many_parallel", "Too many concurrent AI requests; try again shortly.", { "retry-after": "1" });

  let handoffReleaseToStream = false;
  try {
    const settings = await deps.registry.settings();
    const unit = Math.max(1, settings.creditUnitMicros);
    const holdMicros = usdToMicros(connector.pricing.hold_usd);

    if (owner.monthlyCapMicros !== null && (await monthSpend(deps.db, owner.tokenId)) + holdMicros > owner.monthlyCapMicros) {
      return problem(402, "token_limit", "This device reached its monthly OctopusOn credit limit.");
    }
    const today = startOfUtcDay(now());
    if (settings.dailyLimitMicros > 0 && (await chargedSince(deps.db, owner.userId, today)) + holdMicros > settings.dailyLimitMicros) {
      return problem(402, "daily_limit", "The daily OctopusOn credit limit of this account is reached.");
    }

    // Per-app daily/monthly budget enforcement
    const appCap = await checkAppBudget(deps.db, owner.userId, app, holdMicros, now());
    if (!appCap.allowed) {
      const periodLabel = appCap.period === "daily" ? "günlük" : "aylık";
      const limitCredits = microsToCredits(appCap.limitMicros ?? 0, unit);
      const spentCredits = microsToCredits(appCap.spentMicros ?? 0, unit);
      return problem(
        402,
        "app_budget_exceeded",
        `${appCap.app} için tanımlanan ${periodLabel} kredi limitine ulaşıldı (${spentCredits} / ${limitCredits} kredi). my.octopuson.com üzerinden limiti güncelleyebilirsiniz.`,
        {},
        {
          app: appCap.app,
          period: appCap.period,
          limit_credits: limitCredits,
          spent_credits: spentCredits,
        },
      );
    }

    const reserved = await reserve(deps, owner, connector.id, holdMicros, request.headers.get("idempotency-key"));
    if (reserved instanceof Response) return reserved;

    const usageBase = {
      userId: owner.userId,
      tokenId: owner.tokenId,
      connectorId: connector.id,
      method: "POST",
      route: ROUTE,
      app,
      model: apiModelId,
    };

    const routeHeaders: Record<string, string> = {
      [ROUTED_MODEL_HEADER]: `${connector.id}/${apiModelId}`,
      ...(routeReason ? { [ROUTE_REASON_HEADER]: routeReason } : {}),
    };

    // Real-time Server-Sent Events streaming path (`stream: true`)
    if (wantsStream) {
      const mode: "openai" | "anthropic" | "gemini" =
        connector.id === "anthropic" ? "anthropic" : connector.id === "google" ? "gemini" : "openai";
      const upstreamReq =
        mode === "anthropic"
          ? buildAnthropicRequest(connector, apiKey, apiModelId, payload, true)
          : mode === "gemini"
            ? buildGeminiRequest(connector, apiKey, apiModelId, payload, true)
            : buildOpenAICompatibleRequest(connector, apiKey, apiModelId, payload, true);

      let upstreamResp: Response;
      try {
        upstreamResp = await deps.fetch(upstreamReq);
      } catch (error) {
        await settleHold(deps.db, reserved, 0);
        const isTimeout = error instanceof Error && (error.name === "TimeoutError" || error.name === "AbortError");
        await recordUsage(deps.db, { ...usageBase, status: isTimeout ? 504 : 503, durationMs: now() - started });
        return problem(
          isTimeout ? 504 : 503,
          isTimeout ? "upstream_timeout" : "upstream_unavailable",
          "AI provider did not answer; nothing was charged.",
        );
      }

      if (!upstreamResp.ok) {
        const errText = await upstreamResp.text().catch(() => "");
        await settleHold(deps.db, reserved, 0);
        await recordUsage(deps.db, {
          ...usageBase,
          status: upstreamResp.status >= 400 && upstreamResp.status < 500 ? upstreamResp.status : 502,
          upstreamStatus: upstreamResp.status,
          durationMs: now() - started,
        });
        if (upstreamResp.status === 401 || upstreamResp.status === 403) {
          await noteProviderProblem(deps.db, connector.id, { route: ROUTE, status: upstreamResp.status, message: "provider key refused" }).catch(() => false);
        }
        return problem(
          upstreamResp.status === 429 ? 429 : upstreamResp.status === 400 ? 400 : 502,
          upstreamResp.status === 429 ? "upstream_rate_limited" : "upstream_error",
          errText.slice(0, 300) || `AI provider returned HTTP ${upstreamResp.status}; nothing was charged.`,
        );
      }

      handoffReleaseToStream = true;
      let releasedOnce = false;
      const safeRelease = () => {
        if (!releasedOnce) {
          releasedOnce = true;
          release();
        }
      };

      return buildNormalizedSseResponse(
        upstreamResp,
        mode,
        {
          deps,
          connector,
          apiModelId,
          markup: settings.markup,
          creditUnitMicros: unit,
          holdId: reserved,
          usageBase,
          startedMs: started,
          routeMeta: { routedModel: `${connector.id}/${apiModelId}`, tier: routeTier, reason: routeReason },
          onRelease: safeRelease,
        },
        routeHeaders,
      );
    }

    // Standard JSON request/response path
    let result: { status: number; rawUpstream: unknown; normalized: Record<string, unknown> | null; errorText?: string };
    try {
      if (connector.id === "anthropic") {
        result = await callAnthropic(deps, connector, apiKey, apiModelId, payload);
      } else if (connector.id === "google") {
        result = await callGemini(deps, connector, apiKey, apiModelId, payload);
      } else {
        result = await callOpenAICompatible(deps, connector, apiKey, apiModelId, payload);
      }
    } catch (error) {
      await settleHold(deps.db, reserved, 0);
      const isTimeout = error instanceof Error && (error.name === "TimeoutError" || error.name === "AbortError");
      await recordUsage(deps.db, { ...usageBase, status: isTimeout ? 504 : 503, durationMs: now() - started });
      deps.log({ level: "warn", event: "ai_chat_failed", connector: connector.id, timeout: isTimeout });
      return problem(
        isTimeout ? 504 : 503,
        isTimeout ? "upstream_timeout" : "upstream_unavailable",
        "AI provider did not answer; nothing was charged.",
      );
    }

    if (!result.normalized || result.status < 200 || result.status > 299) {
      await settleHold(deps.db, reserved, 0);
      await recordUsage(deps.db, {
        ...usageBase,
        status: result.status >= 400 && result.status < 500 ? result.status : 502,
        upstreamStatus: result.status,
        durationMs: now() - started,
      });
      if (result.status === 401 || result.status === 403) {
        await noteProviderProblem(deps.db, connector.id, { route: ROUTE, status: result.status, message: "provider key refused" }).catch(() => false);
      }
      return problem(
        result.status === 429 ? 429 : result.status === 400 ? 400 : 502,
        result.status === 429 ? "upstream_rate_limited" : "upstream_error",
        result.errorText || `AI provider returned HTTP ${result.status}; nothing was charged.`,
      );
    }

    const outcome = settle(connector, settings.markup, result.status, result.rawUpstream);
    const tokenStats = summarizeTokenUsage(result.rawUpstream, apiModelId);
    const currentWallet = await settleHold(deps.db, reserved, outcome.chargeMicros);
    await recordUsage(deps.db, {
      ...usageBase,
      model: tokenStats.model ?? apiModelId,
      inputTokens: tokenStats.inputTokens,
      outputTokens: tokenStats.outputTokens,
      cacheReadTokens: tokenStats.cacheReadTokens,
      cacheWriteTokens: tokenStats.cacheWriteTokens,
      status: 200,
      upstreamStatus: result.status,
      upstreamCostMicros: outcome.upstreamMicros,
      chargedMicros: outcome.chargeMicros,
      durationMs: now() - started,
    });

    const creditsCharged = outcome.chargeMicros / unit;
    const creditsAvailable = currentWallet.availableMicros / unit;

    deps.log({
      level: "info",
      event: "ai_chat",
      connector: connector.id,
      model: apiModelId,
      app,
      charged_micros: outcome.chargeMicros,
      upstream_micros: outcome.upstreamMicros,
      ms: now() - started,
    });

    return Response.json(
      {
        ...result.normalized,
        octopuson_billing: {
          connector: connector.id,
          routed_model: `${connector.id}/${apiModelId}`,
          ...(routeTier ? { route_tier: routeTier } : {}),
          ...(routeReason ? { route_reason: routeReason } : {}),
          charge_usd: microsToUsd(outcome.chargeMicros),
          available_usd: microsToUsd(currentWallet.availableMicros),
          credits_charged: Number(creditsCharged.toFixed(4)),
          credits_available: Number(creditsAvailable.toFixed(2)),
          credit_unit_micros: unit,
        },
      },
      {
        status: 200,
        headers: {
          [CHARGE_HEADER]: usd(outcome.chargeMicros),
          [AVAILABLE_HEADER]: usd(currentWallet.availableMicros),
          [CREDITS_CHARGED_HEADER]: creditsCharged.toFixed(4),
          [CREDITS_AVAILABLE_HEADER]: creditsAvailable.toFixed(2),
          ...routeHeaders,
          "cache-control": "no-store",
        },
      },
    );
  } finally {
    if (!handoffReleaseToStream) {
      release();
    }
  }
}
