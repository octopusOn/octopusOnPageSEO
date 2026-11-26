// Real-time Server-Sent Events (SSE) streaming translator & post-stream credit settler
// for OpenAI-compatible, Anthropic Messages (with prompt cache usage), and Google Gemini.

import {
  type Connector,
  microsToUsd,
  noteProviderProblem,
  recordUsage,
  settle,
  settleHold,
  summarizeTokenUsage,
} from "@octopusseo/cloud-core";

import { type ProxyDeps } from "../proxy.ts";

export interface StreamSettleContext {
  deps: ProxyDeps;
  connector: Connector;
  apiModelId: string;
  markup: number;
  creditUnitMicros: number;
  holdId: string;
  usageBase: {
    userId: string;
    tokenId: string;
    connectorId: string;
    method: string;
    route: string;
    app: string | null;
    model?: string | null;
  };
  startedMs: number;
  routeMeta?: { routedModel: string; tier?: string; reason?: string };
  onRelease: () => void;
}

const encoder = new TextEncoder();

function sseEvent(payload: unknown): Uint8Array {
  return encoder.encode(`data: ${JSON.stringify(payload)}\n\n`);
}

function sseDone(): Uint8Array {
  return encoder.encode("data: [DONE]\n\n");
}

function buildOpenAIChunk(
  id: string,
  model: string,
  delta: Record<string, unknown>,
  finishReason: string | null = null,
): Record<string, unknown> {
  return {
    id,
    object: "chat.completion.chunk",
    model,
    choices: [{ index: 0, delta, finish_reason: finishReason }],
  };
}

/** Iterates `data: ...` payloads from an upstream SSE ReadableStream without buffering the full response. */
async function* iterateSseData(body: ReadableStream<Uint8Array>): AsyncGenerator<string> {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let buffer = "";
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      const lines = buffer.split(/\r?\n/);
      buffer = lines.pop() ?? "";
      for (const rawLine of lines) {
        const line = rawLine.trim();
        if (!line.startsWith("data:")) continue;
        const data = line.slice(5).trim();
        if (data) yield data;
      }
    }
    const tail = buffer.trim();
    if (tail.startsWith("data:")) {
      const data = tail.slice(5).trim();
      if (data) yield data;
    }
  } finally {
    reader.releaseLock();
  }
}

async function finalizeStreamBilling(
  ctx: StreamSettleContext,
  rawUsagePayload: unknown,
  normalizedUsage: Record<string, unknown> | null,
  chunkId: string,
  controller: ReadableStreamDefaultController<Uint8Array>,
): Promise<void> {
  const now = ctx.deps.now ?? Date.now;
  const outcome = settle(ctx.connector, ctx.markup, 200, rawUsagePayload);
  const tokenStats = summarizeTokenUsage(rawUsagePayload, ctx.apiModelId);
  const currentWallet = await settleHold(ctx.deps.db, ctx.holdId, outcome.chargeMicros);
  await recordUsage(ctx.deps.db, {
    ...ctx.usageBase,
    model: tokenStats.model ?? ctx.apiModelId,
    inputTokens: tokenStats.inputTokens,
    outputTokens: tokenStats.outputTokens,
    cacheReadTokens: tokenStats.cacheReadTokens,
    cacheWriteTokens: tokenStats.cacheWriteTokens,
    status: 200,
    upstreamStatus: 200,
    upstreamCostMicros: outcome.upstreamMicros,
    chargedMicros: outcome.chargeMicros,
    durationMs: now() - ctx.startedMs,
  });

  const unit = Math.max(1, ctx.creditUnitMicros);
  const creditsCharged = Number((outcome.chargeMicros / unit).toFixed(4));
  const creditsAvailable = Number((currentWallet.availableMicros / unit).toFixed(2));

  controller.enqueue(
    sseEvent({
      id: chunkId,
      object: "chat.completion.chunk",
      model: ctx.apiModelId,
      choices: [],
      ...(normalizedUsage ? { usage: normalizedUsage } : {}),
      octopuson_billing: {
        connector: ctx.connector.id,
        routed_model: ctx.routeMeta?.routedModel ?? ctx.apiModelId,
        ...(ctx.routeMeta?.tier ? { route_tier: ctx.routeMeta.tier } : {}),
        ...(ctx.routeMeta?.reason ? { route_reason: ctx.routeMeta.reason } : {}),
        charge_usd: microsToUsd(outcome.chargeMicros),
        available_usd: microsToUsd(currentWallet.availableMicros),
        credits_charged: creditsCharged,
        credits_available: creditsAvailable,
        credit_unit_micros: unit,
      },
    }),
  );
  controller.enqueue(sseDone());
}

/**
 * Streams an already-opened upstream SSE response (OpenAI-compatible, Anthropic, or Gemini)
 * as normalized OpenAI `chat.completion.chunk` SSE events, settling credits exactly once at stream end.
 */
export function buildNormalizedSseResponse(
  upstream: Response,
  mode: "openai" | "anthropic" | "gemini",
  ctx: StreamSettleContext,
  extraHeaders: Record<string, string> = {},
): Response {
  const stream = new ReadableStream<Uint8Array>({
    async start(controller) {
      let settled = false;
      const chunkId = `chatcmpl_stream_${Date.now()}`;
      try {
        if (!upstream.body) {
          throw new Error("Upstream returned empty stream body");
        }

        if (mode === "openai") {
          let lastUsage: Record<string, unknown> | null = null;
          let resolvedModel = ctx.apiModelId;
          for await (const data of iterateSseData(upstream.body)) {
            if (data === "[DONE]") break;
            let parsed: Record<string, unknown> | null = null;
            try {
              parsed = JSON.parse(data) as Record<string, unknown>;
            } catch {
              continue;
            }
            if (typeof parsed.model === "string" && parsed.model) resolvedModel = parsed.model;
            if (parsed.usage && typeof parsed.usage === "object") {
              lastUsage = parsed.usage as Record<string, unknown>;
            }
            if (Array.isArray(parsed.choices) && parsed.choices.length > 0) {
              controller.enqueue(sseEvent(parsed));
            }
          }
          settled = true;
          await finalizeStreamBilling(
            ctx,
            { model: resolvedModel, usage: lastUsage ?? { prompt_tokens: 0, completion_tokens: 0 } },
            lastUsage,
            chunkId,
            controller,
          );
        } else if (mode === "anthropic") {
          let resolvedModel = ctx.apiModelId;
          let inputTokens = 0;
          let outputTokens = 0;
          let cacheRead = 0;
          let cacheWrite = 0;
          let toolIndex = -1;
          let sawToolUse = false;

          for await (const data of iterateSseData(upstream.body)) {
            let ev: Record<string, unknown> | null = null;
            try {
              ev = JSON.parse(data) as Record<string, unknown>;
            } catch {
              continue;
            }
            const type = String(ev.type ?? "");
            if (type === "message_start" && ev.message && typeof ev.message === "object") {
              const msg = ev.message as Record<string, unknown>;
              if (typeof msg.model === "string" && msg.model) resolvedModel = msg.model;
              const u = msg.usage as Record<string, unknown> | undefined;
              if (u) {
                inputTokens = Number(u.input_tokens ?? inputTokens);
                cacheRead = Number(u.cache_read_input_tokens ?? cacheRead);
                cacheWrite = Number(u.cache_creation_input_tokens ?? cacheWrite);
              }
            } else if (type === "content_block_start" && ev.content_block && typeof ev.content_block === "object") {
              const block = ev.content_block as Record<string, unknown>;
              if (block.type === "tool_use" && typeof block.name === "string") {
                sawToolUse = true;
                toolIndex += 1;
                controller.enqueue(
                  sseEvent(
                    buildOpenAIChunk(chunkId, resolvedModel, {
                      tool_calls: [
                        {
                          index: toolIndex,
                          id: typeof block.id === "string" ? block.id : `call_${Date.now()}_${toolIndex}`,
                          type: "function",
                          function: { name: block.name, arguments: "" },
                        },
                      ],
                    }),
                  ),
                );
              }
            } else if (type === "content_block_delta" && ev.delta && typeof ev.delta === "object") {
              const delta = ev.delta as Record<string, unknown>;
              if (delta.type === "text_delta" && typeof delta.text === "string") {
                controller.enqueue(sseEvent(buildOpenAIChunk(chunkId, resolvedModel, { content: delta.text })));
              } else if (delta.type === "input_json_delta" && typeof delta.partial_json === "string" && toolIndex >= 0) {
                controller.enqueue(
                  sseEvent(
                    buildOpenAIChunk(chunkId, resolvedModel, {
                      tool_calls: [{ index: toolIndex, function: { arguments: delta.partial_json } }],
                    }),
                  ),
                );
              }
            } else if (type === "message_delta") {
              const u = ev.usage as Record<string, unknown> | undefined;
              if (u && typeof u.output_tokens === "number") outputTokens = u.output_tokens;
              const delta = ev.delta as Record<string, unknown> | undefined;
              const stopReason = typeof delta?.stop_reason === "string" ? delta.stop_reason : "stop";
              controller.enqueue(
                sseEvent(buildOpenAIChunk(chunkId, resolvedModel, {}, sawToolUse ? "tool_calls" : stopReason)),
              );
            }
          }
          settled = true;
          const rawAnthropic = {
            model: resolvedModel,
            usage: {
              input_tokens: inputTokens,
              output_tokens: outputTokens,
              cache_read_input_tokens: cacheRead,
              cache_creation_input_tokens: cacheWrite,
            },
          };
          const normalizedUsage = {
            prompt_tokens: inputTokens + cacheRead + cacheWrite,
            completion_tokens: outputTokens,
            total_tokens: inputTokens + cacheRead + cacheWrite + outputTokens,
            ...(cacheRead > 0 ? { prompt_tokens_details: { cached_tokens: cacheRead } } : {}),
          };
          await finalizeStreamBilling(ctx, rawAnthropic, normalizedUsage, chunkId, controller);
        } else {
          // Gemini `:streamGenerateContent?alt=sse`
          let resolvedModel = ctx.apiModelId;
          let lastMeta: Record<string, unknown> = {};
          let toolIndex = -1;
          let sawTool = false;

          for await (const data of iterateSseData(upstream.body)) {
            let ev: Record<string, unknown> | null = null;
            try {
              ev = JSON.parse(data) as Record<string, unknown>;
            } catch {
              continue;
            }
            if (typeof ev.modelVersion === "string" && ev.modelVersion) resolvedModel = ev.modelVersion;
            if (ev.usageMetadata && typeof ev.usageMetadata === "object") {
              lastMeta = ev.usageMetadata as Record<string, unknown>;
            }
            const candidates = Array.isArray(ev.candidates) ? ev.candidates : [];
            const first = candidates[0] as Record<string, unknown> | undefined;
            const content = first?.content as { parts?: Array<Record<string, unknown>> } | undefined;
            for (const part of content?.parts ?? []) {
              if (typeof part.text === "string" && part.text) {
                controller.enqueue(sseEvent(buildOpenAIChunk(chunkId, resolvedModel, { content: part.text })));
              } else if (part.functionCall && typeof part.functionCall === "object") {
                const fc = part.functionCall as { name?: string; args?: Record<string, unknown> };
                if (fc.name) {
                  sawTool = true;
                  toolIndex += 1;
                  controller.enqueue(
                    sseEvent(
                      buildOpenAIChunk(chunkId, resolvedModel, {
                        tool_calls: [
                          {
                            index: toolIndex,
                            id: `gem_${Date.now()}_${toolIndex}`,
                            type: "function",
                            function: { name: fc.name, arguments: JSON.stringify(fc.args ?? {}) },
                          },
                        ],
                      }),
                    ),
                  );
                }
              }
            }
            if (typeof first?.finishReason === "string" && first.finishReason) {
              controller.enqueue(
                sseEvent(buildOpenAIChunk(chunkId, resolvedModel, {}, sawTool ? "tool_calls" : first.finishReason)),
              );
            }
          }
          settled = true;
          const promptTok = Number(lastMeta.promptTokenCount ?? 0);
          const cachedTok = Number(lastMeta.cachedContentTokenCount ?? 0);
          const compTok = Number(lastMeta.candidatesTokenCount ?? 0) + Number(lastMeta.thoughtsTokenCount ?? 0);
          const normalizedUsage = {
            prompt_tokens: promptTok,
            completion_tokens: compTok,
            total_tokens: promptTok + compTok,
            ...(cachedTok > 0 ? { prompt_tokens_details: { cached_tokens: cachedTok } } : {}),
          };
          await finalizeStreamBilling(
            ctx,
            { model: resolvedModel, modelVersion: resolvedModel, usageMetadata: lastMeta },
            normalizedUsage,
            chunkId,
            controller,
          );
        }

        controller.close();
      } catch (err) {
        if (!settled) {
          const now = ctx.deps.now ?? Date.now;
          await settleHold(ctx.deps.db, ctx.holdId, 0).catch(() => undefined);
          await recordUsage(ctx.deps.db, {
            ...ctx.usageBase,
            status: 502,
            durationMs: now() - ctx.startedMs,
          }).catch(() => undefined);
          if (upstream.status === 401 || upstream.status === 403) {
            await noteProviderProblem(ctx.deps.db, ctx.connector.id, {
              route: ctx.usageBase.route,
              status: upstream.status,
              message: "provider stream failed",
            }).catch(() => false);
          }
        }
        const message = err instanceof Error ? err.message : String(err);
        try {
          controller.enqueue(sseEvent({ error: { code: "stream_error", message } }));
          controller.enqueue(sseDone());
          controller.close();
        } catch {
          // Stream already closed by client
        }
      } finally {
        ctx.onRelease();
      }
    },
    async cancel() {
      ctx.onRelease();
    },
  });

  return new Response(stream, {
    status: 200,
    headers: {
      "content-type": "text/event-stream; charset=utf-8",
      "cache-control": "no-cache, no-store",
      "x-accel-buffering": "no",
      connection: "keep-alive",
      ...extraHeaders,
    },
  });
}
